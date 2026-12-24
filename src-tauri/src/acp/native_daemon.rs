//! 2.1 / 4.6 Native Rust async HTTP daemon on `127.0.0.1:47891`.
//! Replaces the single-threaded PowerShell HttpListener with true async concurrency (<5ms status/events),
//! native Win32 fast paths (`idle-info`, `list-windows`), CDP-first `send-dm`, bearer-token auth,
//! Host/Origin CSRF guards, and an append-only JSONL action audit log.

use base64::Engine as _;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, Mutex, Notify};

pub const NATIVE_DAEMON_ADDR: &str = "127.0.0.1:47891";
pub const NATIVE_DAEMON_VERSION: &str = "2.1.0-native";

struct UiJob {
    payload: Value,
    started: std::time::Instant,
    reply: oneshot::Sender<Option<Result<String, String>>>,
}

#[derive(Default)]
struct DaemonTelemetry {
    native_hits: u64,
    fallback_hits: u64,
    last_fallback_reason: Option<String>,
    cmd_stats: HashMap<String, (u64, u64)>, // command -> (count, total_ms)
}

struct DaemonState {
    token: String,
    script_path: PathBuf,
    companion_home: PathBuf,
    events: Mutex<VecDeque<Value>>,
    queue: Mutex<VecDeque<Value>>,
    confirm_tokens: Mutex<HashMap<String, (String, u64)>>,
    telemetry: Mutex<DaemonTelemetry>,
    ui_tx: mpsc::Sender<UiJob>,
    shutdown: Notify,
}

async fn record_telemetry(
    state: &DaemonState,
    command: &str,
    elapsed_ms: u64,
    is_fallback: bool,
    fallback_reason: Option<&str>,
) {
    let mut t = state.telemetry.lock().await;
    if is_fallback {
        t.fallback_hits += 1;
        if let Some(reason) = fallback_reason {
            t.last_fallback_reason = Some(format!("{command}: {reason}"));
        }
    } else {
        t.native_hits += 1;
    }
    let entry = t.cmd_stats.entry(command.to_string()).or_insert((0, 0));
    entry.0 += 1;
    entry.1 += elapsed_ms;
}

fn generate_os_random_bytes(buf: &mut [u8]) {
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        extern "system" {
            fn BCryptGenRandom(
                h_algorithm: isize,
                pb_buffer: *mut u8,
                cb_buffer: u32,
                dw_flags: u32,
            ) -> i32;
        }
        const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
        let status = unsafe {
            BCryptGenRandom(0, buf.as_mut_ptr(), buf.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
        };
        if status == 0 {
            return;
        }
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(buf).is_ok() {
                return;
            }
        }
    }
    // Last-resort fallback only if OS CSPRNG call failed
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .to_le_bytes();
    for (i, b) in buf.iter_mut().enumerate() {
        *b = nanos[i % nanos.len()] ^ (i as u8).wrapping_mul(37);
    }
}

fn restrict_token_file_acl(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        if let Ok(user) = std::env::var("USERNAME") {
            let grant = format!("{user}:(R,W)");
            let _ = std::process::Command::new("icacls")
                .arg(path)
                .args(["/inheritance:r", "/grant:r", &grant])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

fn generate_and_save_token() -> String {
    // 1.5b 32 random bytes from OS CSPRNG + explicit user-only ACL
    let mut raw = [0u8; 32];
    generate_os_random_bytes(&mut raw);
    let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
    if let Ok(base) = std::env::var("LOCALAPPDATA") {
        let dir = PathBuf::from(base).join("Asuna");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("daemon.token");
        if std::fs::write(&path, &token).is_ok() {
            restrict_token_file_acl(&path);
        }
    }
    token
}

fn now_iso_approx() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{secs}")
}

fn append_audit_log(command: &str, action: &str, target: &str, ok: bool) {
    if let Ok(base) = std::env::var("LOCALAPPDATA") {
        let dir = PathBuf::from(base).join("Asuna");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("action_audit.log");
        let line = format!(
            "{}\n",
            json!({
                "ts": now_iso_approx(),
                "command": command,
                "action": action,
                "target": target,
                "ok": ok,
                "engine": "native-rust"
            })
        );
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = f.write_all(line.as_bytes());
        }
    }
}

#[cfg(windows)]
fn native_idle_seconds() -> u32 {
    #[repr(C)]
    struct LastInputInfo {
        cb_size: u32,
        dw_time: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetLastInputInfo(plii: *mut LastInputInfo) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount() -> u32;
    }
    let mut lii = LastInputInfo {
        cb_size: std::mem::size_of::<LastInputInfo>() as u32,
        dw_time: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut lii) != 0 {
            GetTickCount().wrapping_sub(lii.dw_time) / 1000
        } else {
            0
        }
    }
}

#[cfg(not(windows))]
fn native_idle_seconds() -> u32 {
    0
}

#[cfg(windows)]
fn process_exe_name_for_pid(pid: u32) -> String {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(
            handle: isize,
            flags: u32,
            exe_name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }
    if pid == 0 {
        return String::new();
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return String::new();
        }
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        let _ = CloseHandle(h);
        if ok == 0 || len == 0 {
            return String::new();
        }
        let full = OsString::from_wide(&buf[..len as usize])
            .to_string_lossy()
            .into_owned();
        Path::new(&full)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

#[cfg(windows)]
fn window_matches_target(w: &Value, needle: &str) -> bool {
    let title = w["title"].as_str().unwrap_or("").to_lowercase();
    if title.contains(needle) {
        return true;
    }
    let proc_name = w["process"].as_str().unwrap_or("").to_lowercase();
    if !proc_name.is_empty() {
        let stem = proc_name.strip_suffix(".exe").unwrap_or(&proc_name);
        if proc_name.contains(needle) || stem.contains(needle) {
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn enable_per_monitor_dpi_v2() {
    #[link(name = "user32")]
    extern "system" {
        fn SetProcessDpiAwarenessContext(value: isize) -> i32;
    }
    // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = (DPI_AWARENESS_CONTEXT)-4
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4isize);
    }
}

#[cfg(not(windows))]
fn enable_per_monitor_dpi_v2() {}

#[cfg(windows)]
fn native_list_windows() -> Value {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cb: extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn GetWindowTextLengthW(hwnd: isize) -> i32;
        fn GetWindowTextW(hwnd: isize, lpstring: *mut u16, max_count: i32) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
    }
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmGetWindowAttribute(hwnd: isize, attr: u32, val: *mut u32, size: u32) -> i32;
    }

    extern "system" fn enum_cb(hwnd: isize, lparam: isize) -> i32 {
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            // Skip cloaked UWP / virtual-desktop windows (DWMWA_CLOAKED = 14)
            let mut cloaked: u32 = 0;
            if DwmGetWindowAttribute(hwnd, 14, &mut cloaked, 4) == 0 && cloaked != 0 {
                return 1;
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return 1;
            }
            let mut buf = vec![0u16; (len as usize) + 1];
            let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if copied <= 0 {
                return 1;
            }
            let title = OsString::from_wide(&buf[..copied as usize])
                .to_string_lossy()
                .into_owned();
            if title.trim().is_empty() {
                return 1;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let process = process_exe_name_for_pid(pid);
            let mut r = Rect { left: 0, top: 0, right: 0, bottom: 0 };
            let _ = GetWindowRect(hwnd, &mut r);
            let vec = &mut *(lparam as *mut Vec<Value>);
            vec.push(json!({
                "hwnd": hwnd,
                "pid": pid,
                "process": process,
                "title": title,
                "left": r.left,
                "top": r.top,
                "width": (r.right - r.left).max(0),
                "height": (r.bottom - r.top).max(0),
            }));
        }
        1
    }

    let mut wins: Vec<Value> = Vec::new();
    unsafe {
        let _ = EnumWindows(enum_cb, (&mut wins as *mut Vec<Value>) as isize);
    }
    Value::Array(wins)
}

#[cfg(not(windows))]
fn native_list_windows() -> Value {
    json!([])
}

fn json_payload_to_ps_args(j: &Value) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(cmd) = j["command"].as_str() {
        args.push(cmd.to_string());
    }
    let string_fields = [
        ("action", "-Action"),
        ("target", "-Target"),
        ("position", "-Position"),
        ("query", "-Query"),
        ("path", "-Path"),
        ("source", "-Source"),
        ("keys", "-Keys"),
        ("service", "-Service"),
        ("mode", "-Mode"),
    ];
    for (k, flag) in string_fields {
        if let Some(v) = j[k].as_str().filter(|s| !s.is_empty()) {
            args.push(flag.into());
            args.push(v.into());
        }
    }
    // Encode multiline or non-ASCII (emoji) text as UTF-8 Base64 so powershell.exe -File never mangles or rejects it
    if let Some(v) = j["text"].as_str().filter(|s| !s.is_empty()) {
        if v.contains('\n') || v.contains('\r') || !v.is_ascii() {
            let b64 = base64::engine::general_purpose::STANDARD.encode(v.as_bytes());
            args.push("-TextB64".into());
            args.push(b64);
        } else {
            args.push("-Text".into());
            args.push(v.into());
        }
    }
    if let Some(sj) = j["stepsJson"].as_str().filter(|s| !s.is_empty()) {
        args.push("-StepsJson".into());
        args.push(sj.into());
    } else if j["steps"].is_array() {
        args.push("-StepsJson".into());
        args.push(j["steps"].to_string());
    }
    let int_fields = [
        ("amount", "-Amount"),
        ("x", "-X"),
        ("y", "-Y"),
        ("toX", "-ToX"),
        ("toY", "-ToY"),
        ("limit", "-Limit"),
    ];
    for (k, flag) in int_fields {
        if let Some(n) = j[k].as_i64() {
            args.push(flag.into());
            args.push(n.to_string());
        }
    }
    if j["pressEnter"].as_bool() == Some(true) {
        args.push("-PressEnter".into());
    }
    if j["dryRun"].as_bool() == Some(true) {
        args.push("-DryRun".into());
    }
    args
}

async fn run_ps_fallback(state: &DaemonState, j: &Value) -> Result<String, String> {
    #[cfg(windows)]
    {
        use tokio::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        if !state.script_path.exists() {
            return Err("win-control.ps1 missing".into());
        }
        let args = json_payload_to_ps_args(j);
        let mut cmd = Command::new("powershell");
        cmd.arg("-NoProfile")
            .arg("-ExecutionPolicy")
            .arg("Bypass")
            .arg("-File")
            .arg(&state.script_path);
        for a in args {
            cmd.arg(a);
        }
        cmd.current_dir(&state.companion_home)
            .creation_flags(CREATE_NO_WINDOW);
        let out = tokio::time::timeout(std::time::Duration::from_secs(60), cmd.output())
            .await
            .map_err(|_| "win-control timed out".to_string())?
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if err.is_empty() {
                "win-control failed".into()
            } else {
                err
            })
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (state, j);
        Err("Unsupported platform".into())
    }
}

async fn record_event(state: &DaemonState, ev_type: &str, message: &str) {
    let mut events = state.events.lock().await;
    events.push_back(json!({
        "timestamp": now_iso_approx(),
        "type": ev_type,
        "message": message,
    }));
    while events.len() > 50 {
        events.pop_front();
    }
}

#[cfg(windows)]
fn emergency_abort_triggered() -> Option<&'static str> {
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(pt: *mut Point) -> i32;
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }
    unsafe {
        // 4.7b Global silent panic hotkey: Ctrl + Alt + Shift + Esc
        const VK_CONTROL: i32 = 0x11;
        const VK_MENU: i32 = 0x12;
        const VK_SHIFT: i32 = 0x10;
        const VK_ESCAPE: i32 = 0x1B;
        let hotkey_down = (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0
            && (GetAsyncKeyState(VK_MENU) as u16 & 0x8000) != 0
            && (GetAsyncKeyState(VK_SHIFT) as u16 & 0x8000) != 0
            && (GetAsyncKeyState(VK_ESCAPE) as u16 & 0x8000) != 0;
        if hotkey_down {
            return Some("panic hotkey Ctrl+Alt+Shift+Esc held");
        }
        // Fail-safe corner (0, 0)
        let mut pt = Point { x: 100, y: 100 };
        if GetCursorPos(&mut pt) != 0 && pt.x <= 1 && pt.y <= 1 {
            return Some("cursor in fail-safe corner (0, 0)");
        }
    }
    None
}

#[cfg(not(windows))]
fn emergency_abort_triggered() -> Option<&'static str> {
    None
}

#[cfg(windows)]
fn ensure_foreground_native(target: &str) -> Result<bool, String> {
    if target.trim().is_empty() {
        return Ok(false);
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    }
    let needle = target.trim().to_lowercase();
    unsafe {
        let fg = GetForegroundWindow();
        if fg != 0 {
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(fg, buf.as_mut_ptr(), buf.len() as i32);
            let title = if len > 0 {
                String::from_utf16_lossy(&buf[..len as usize]).to_lowercase()
            } else {
                String::new()
            };
            if title.contains(&needle) {
                return Ok(false);
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(fg, &mut pid);
            let proc_name = process_exe_name_for_pid(pid).to_lowercase();
            if !proc_name.is_empty() {
                let stem = proc_name.strip_suffix(".exe").unwrap_or(&proc_name);
                if proc_name.contains(&needle) || stem.contains(&needle) {
                    return Ok(false);
                }
            }
        }
    }
    let res = native_window_action(target, "focus")?;
    Ok(res["verified"].as_bool().unwrap_or(false))
}

#[cfg(windows)]
fn native_window_action(target: &str, action: &str) -> Result<Value, String> {
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, attach: i32) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn BringWindowToTop(hwnd: isize) -> i32;
        fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }
    const WM_CLOSE: u32 = 0x0010;
    let needle = target.trim().to_lowercase();
    if needle.is_empty() {
        return Err("Target is required for window action".into());
    }
    let wins = native_list_windows();
    let arr = wins.as_array().ok_or_else(|| "Failed to list windows".to_string())?;
    let found = arr
        .iter()
        .find(|w| window_matches_target(w, &needle))
        .ok_or_else(|| format!("No open window matched '{target}'"))?;
    let hwnd = found["hwnd"].as_i64().unwrap_or(0) as isize;
    let title = found["title"].as_str().unwrap_or("").to_string();
    let mut verified = true;
    unsafe {
        match action.trim().to_lowercase().as_str() {
            "minimize" => { let _ = ShowWindow(hwnd, 6); }
            "maximize" => { let _ = ShowWindow(hwnd, 3); }
            "restore"  => { let _ = ShowWindow(hwnd, 9); }
            "focus"    => {
                if IsIconic(hwnd) != 0 {
                    let _ = ShowWindow(hwnd, 9);
                }
                let fg = GetForegroundWindow();
                if fg != hwnd {
                    let cur_tid = GetCurrentThreadId();
                    let fg_tid = if fg != 0 { GetWindowThreadProcessId(fg, std::ptr::null_mut()) } else { 0 };
                    let target_tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
                    let attach_fg = fg_tid != 0 && fg_tid != cur_tid;
                    let attach_target = target_tid != 0 && target_tid != cur_tid && target_tid != fg_tid;
                    if attach_fg { let _ = AttachThreadInput(cur_tid, fg_tid, 1); }
                    if attach_target { let _ = AttachThreadInput(cur_tid, target_tid, 1); }
                    let _ = BringWindowToTop(hwnd);
                    let _ = SetForegroundWindow(hwnd);
                    if attach_target { let _ = AttachThreadInput(cur_tid, target_tid, 0); }
                    if attach_fg { let _ = AttachThreadInput(cur_tid, fg_tid, 0); }
                }
                verified = GetForegroundWindow() == hwnd;
            }
            "close"    => { let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0); }
            other      => return Err(format!("Unknown window action '{other}'")),
        }
    }
    Ok(json!({
        "window": title,
        "action": action,
        "hwnd": hwnd,
        "verified": verified,
        "engine": "native-rust",
        "status": "ok"
    }))
}

#[cfg(not(windows))]
fn native_window_action(_target: &str, _action: &str) -> Result<Value, String> {
    Err("Unsupported platform".into())
}

#[cfg(windows)]
fn native_snap_window(target: &str, position: &str) -> Result<Value, String> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn MonitorFromWindow(hwnd: isize, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(hmon: isize, lpmi: *mut MonitorInfo) -> i32;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn GetWindowRect(hwnd: isize, r: *mut Rect) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
    }
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    let needle = target.trim().to_lowercase();
    let wins = native_list_windows();
    let arr = wins.as_array().ok_or_else(|| "Failed to list windows".to_string())?;
    let found = arr
        .iter()
        .find(|w| window_matches_target(w, &needle))
        .ok_or_else(|| format!("No open window matched '{target}'"))?;
    let hwnd = found["hwnd"].as_i64().unwrap_or(0) as isize;
    let title = found["title"].as_str().unwrap_or("").to_string();
    unsafe {
        let _ = ShowWindow(hwnd, 9);
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: Rect { left: 0, top: 0, right: 1920, bottom: 1080 },
            rc_work: Rect { left: 0, top: 0, right: 1920, bottom: 1040 },
            dw_flags: 0,
        };
        let _ = GetMonitorInfoW(hmon, &mut mi);
        let wa = mi.rc_work;
        let aw = wa.right - wa.left;
        let ah = wa.bottom - wa.top;
        let (x, y, w, h) = match position.trim().to_lowercase().as_str() {
            "left" => (wa.left, wa.top, aw / 2, ah),
            "right" => (wa.left + aw / 2, wa.top, aw / 2, ah),
            "top" => (wa.left, wa.top, aw, ah / 2),
            "bottom" => (wa.left, wa.top + ah / 2, aw, ah / 2),
            "center" => {
                let cw = (aw as f64 * 0.7) as i32;
                let ch = (ah as f64 * 0.75) as i32;
                (wa.left + (aw - cw) / 2, wa.top + (ah - ch) / 2, cw, ch)
            }
            "fullscreen" => (wa.left, wa.top, aw, ah),
            other => return Err(format!("Unknown snap position '{other}'")),
        };
        let _ = SetWindowPos(hwnd, 0, x, y, w, h, 0x0040);
        let _ = SetForegroundWindow(hwnd);
        let mut chk = Rect { left: 0, top: 0, right: 0, bottom: 0 };
        let verified = GetWindowRect(hwnd, &mut chk) != 0
            && (chk.left - x).abs() <= 40
            && (chk.top - y).abs() <= 40;
        Ok(json!({
            "window": title,
            "position": position,
            "bounds": { "x": x, "y": y, "width": w, "height": h },
            "verified": verified,
            "engine": "native-rust"
        }))
    }
}

#[cfg(not(windows))]
fn native_snap_window(_target: &str, _position: &str) -> Result<Value, String> {
    Err("Unsupported platform".into())
}

fn is_trusted_contact(recipient: &str) -> bool {
    let needle = recipient.trim().to_lowercase();
    if needle.is_empty() {
        return false;
    }
    let Ok(base) = std::env::var("LOCALAPPDATA") else {
        return false;
    };
    let path = PathBuf::from(base).join("Asuna").join("trusted_contacts.json");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(list) = serde_json::from_str::<Vec<String>>(&raw) else {
        return false;
    };
    list.iter().any(|item| item.trim().to_lowercase() == needle)
}

fn destructive_action_summary(j: &Value) -> Option<(String, String)> {
    let command = j["command"].as_str().unwrap_or("").trim().to_lowercase();
    let action = j["action"].as_str().unwrap_or("").trim().to_lowercase();
    let target = j["target"].as_str().unwrap_or("").trim();
    let query = j["query"].as_str().unwrap_or("").trim();

    if command == "power"
        && matches!(action.as_str(), "shutdown" | "restart" | "signout" | "hibernate")
    {
        return Some((
            format!("power:{action}"),
            format!("Confirm power action '{action}' on this PC"),
        ));
    }
    if command == "uninstall" {
        return Some((
            "uninstall".into(),
            format!("Confirm uninstalling '{target}'"),
        ));
    }
    if command == "system" && action == "empty-recycle-bin" {
        return Some((
            "system:empty-recycle-bin".into(),
            "Confirm permanently emptying the Recycle Bin".into(),
        ));
    }
    if command == "system" && action == "wifi" && target.eq_ignore_ascii_case("off") {
        return Some((
            "system:wifi-off".into(),
            "Confirm turning off Wi-Fi".into(),
        ));
    }
    if command == "file" && action == "delete" && j["permanent"].as_bool() == Some(true) {
        let display_target = if target.is_empty() {
            j["path"].as_str().unwrap_or("").trim()
        } else {
            target
        };
        return Some((
            "file:permanent-delete".into(),
            format!("Confirm permanent deletion of '{display_target}'"),
        ));
    }
    if command == "send-dm" && !is_trusted_contact(query) {
        let q_key = query.to_ascii_lowercase();
        return Some((
            format!("send-dm:unlisted:{q_key}"),
            format!("Confirm sending DM on '{target}' to unlisted contact '{query}'"),
        ));
    }
    None
}

#[cfg(windows)]
unsafe fn win32_send_input(count: u32, inputs: *const std::ffi::c_void, size: i32) -> u32 {
    #[link(name = "user32")]
    extern "system" {
        fn SendInput(count: u32, inputs: *const std::ffi::c_void, size: i32) -> u32;
    }
    SendInput(count, inputs, size)
}

#[cfg(windows)]
fn native_mouse_action(
    action: &str,
    x: i64,
    y: i64,
    amount: i64,
    to_x: i64,
    to_y: i64,
    smooth: bool,
) -> Result<Value, String> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }
    #[repr(C)]
    struct Input {
        input_type: u32,
        mi: MouseInput,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(pt: *mut Point) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
    }

    let send_mi = |mi: MouseInput| unsafe {
        let inp = Input { input_type: 0, mi };
        win32_send_input(1, &inp as *const Input as *const std::ffi::c_void, std::mem::size_of::<Input>() as i32) == 1
    };

    let to_abs_virtual = |px: i64, py: i64| unsafe {
        let vx = GetSystemMetrics(76);
        let vy = GetSystemMetrics(77);
        let vw = GetSystemMetrics(78).max(2);
        let vh = GetSystemMetrics(79).max(2);
        let ax = (((px as f64 - vx as f64) * 65535.0) / (vw - 1) as f64)
            .round()
            .clamp(0.0, 65535.0) as i32;
        let ay = (((py as f64 - vy as f64) * 65535.0) / (vh - 1) as f64)
            .round()
            .clamp(0.0, 65535.0) as i32;
        (ax, ay)
    };

    let move_abs = |px: i64, py: i64| {
        let (ax, ay) = to_abs_virtual(px, py);
        let _ = send_mi(MouseInput {
            dx: ax, dy: ay, mouse_data: 0,
            dw_flags: 0x0001 | 0x8000 | 0x4000, // MOVE | ABSOLUTE | VIRTUALDESK
            time: 0, dw_extra_info: 0,
        });
    };

    let act = action.trim().to_lowercase();
    if act == "position" {
        let mut pt = Point { x: 0, y: 0 };
        unsafe {
            let _ = GetCursorPos(&mut pt);
            let vw = GetSystemMetrics(78);
            let vh = GetSystemMetrics(79);
            let vx = GetSystemMetrics(76);
            let vy = GetSystemMetrics(77);
            return Ok(json!({
                "x": pt.x, "y": pt.y,
                "screenWidth": vw, "screenHeight": vh,
                "virtualLeft": vx, "virtualTop": vy,
                "engine": "native-rust"
            }));
        }
    }

    if !(x == -1 && y == -1) {
        move_abs(x, y);
    }

    let click_flags = |flags: u32, data: u32| -> Result<(), String> {
        if send_mi(MouseInput { dx: 0, dy: 0, mouse_data: data, dw_flags: flags, time: 0, dw_extra_info: 0 }) {
            Ok(())
        } else {
            Err("SendInput mouse event blocked or dropped (e.g. elevated window UIPI)".into())
        }
    };
    match act.as_str() {
        "move" | "hover" => {}
        "click" => { click_flags(0x0002, 0)?; click_flags(0x0004, 0)?; }
        "double-click" => {
            click_flags(0x0002, 0)?; click_flags(0x0004, 0)?;
            std::thread::sleep(std::time::Duration::from_millis(50));
            click_flags(0x0002, 0)?; click_flags(0x0004, 0)?;
        }
        "right-click" => { click_flags(0x0008, 0)?; click_flags(0x0010, 0)?; }
        "middle-click" => { click_flags(0x0020, 0)?; click_flags(0x0040, 0)?; }
        "mouse-down" => { click_flags(0x0002, 0)?; }
        "mouse-up" => { click_flags(0x0004, 0)?; }
        "drag" => {
            if to_x == -1 && to_y == -1 {
                return Err("toX and toY are required for drag".into());
            }
            let mut start = Point { x: x as i32, y: y as i32 };
            if x == -1 && y == -1 {
                unsafe { let _ = GetCursorPos(&mut start); }
            }
            click_flags(0x0002, 0)?; // LEFTDOWN
            let steps = if smooth { 10 } else { 1 };
            for step in 1..=steps {
                let t = step as f64 / steps as f64;
                let ix = (start.x as f64 + (to_x as f64 - start.x as f64) * t).round() as i64;
                let iy = (start.y as f64 + (to_y as f64 - start.y as f64) * t).round() as i64;
                move_abs(ix, iy);
                if smooth && step < steps {
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
            }
            click_flags(0x0004, 0)?; // LEFTUP
        }
        "scroll" => {
            let delta = if amount == 0 { -480 } else { amount as i32 };
            click_flags(0x0800, delta as u32)?;
        }
        _ => return Err(format!("Delegate mouse action '{act}' to fallback")),
    }
    let mut after = Point { x: 0, y: 0 };
    unsafe { let _ = GetCursorPos(&mut after); }
    Ok(json!({ "action": act, "x": after.x, "y": after.y, "engine": "native-rust", "status": "ok" }))
}

#[cfg(not(windows))]
fn native_mouse_action(
    _action: &str,
    _x: i64,
    _y: i64,
    _amount: i64,
    _to_x: i64,
    _to_y: i64,
    _smooth: bool,
) -> Result<Value, String> {
    Err("Unsupported platform".into())
}

#[cfg(windows)]
fn native_hotkey(keys: &str, repeat: u32, delay_ms: u64) -> Result<Value, String> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
        _pad: [u8; 8], // match union size with MOUSEINPUT (28 bytes on x64)
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Input {
        input_type: u32,
        ki: KeybdInput,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn VkKeyScanW(ch: u16) -> i16;
    }
    let read_fg = || unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd == 0 {
            return (0isize, String::new());
        }
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        let title = if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        };
        (hwnd, title)
    };
    let (hwnd_before, title_before) = read_fg();

    let mk_vk = |vk: u16, up: bool| Input {
        input_type: 1,
        ki: KeybdInput {
            w_vk: vk, w_scan: 0,
            dw_flags: if up { 0x0002 } else { 0 },
            time: 0, dw_extra_info: 0, _pad: [0u8; 8],
        },
    };

    let tokens: Vec<&str> = keys.split_whitespace().collect();
    if tokens.is_empty() {
        return Err("Keys required".into());
    }
    let repeats = repeat.clamp(1, 50);
    for r in 0..repeats {
        for (i, tok) in tokens.iter().enumerate() {
            let mut ctrl = tok.contains('^');
            let mut shift = tok.contains('+');
            let mut alt = tok.contains('%');
            let raw_clean: String = tok
                .chars()
                .filter(|c| !matches!(c, '^' | '+' | '%' | '#' | '{' | '}'))
                .collect::<String>()
                .trim()
                .to_string();
            let upper = raw_clean.to_uppercase();
            let vk = match upper.as_str() {
                "ENTER" | "RETURN" => 0x0D,
                "TAB" => 0x09,
                "ESC" | "ESCAPE" => 0x1B,
                "BACKSPACE" | "BS" => 0x08,
                "DELETE" | "DEL" => 0x2E,
                "INSERT" | "INS" => 0x2D,
                "HOME" => 0x24,
                "END" => 0x23,
                "PGUP" => 0x21,
                "PGDN" => 0x22,
                "LEFT" => 0x25,
                "UP" => 0x26,
                "RIGHT" => 0x27,
                "DOWN" => 0x28,
                "SPACE" => 0x20,
                "F1" => 0x70, "F2" => 0x71, "F3" => 0x72, "F4" => 0x73,
                "F5" => 0x74, "F6" => 0x75, "F7" => 0x76, "F8" => 0x77,
                "F9" => 0x78, "F10" => 0x79, "F11" => 0x7A, "F12" => 0x7B,
                _ if raw_clean.chars().count() == 1 => {
                    let ch = raw_clean.chars().next().unwrap();
                    let query = if ch.is_ascii_alphabetic() { ch.to_ascii_lowercase() } else { ch };
                    let mapped = unsafe { VkKeyScanW(query as u16) };
                    if mapped == -1 {
                        return Err(format!("Unsupported hotkey character '{ch}'"));
                    }
                    let mods = (mapped >> 8) & 0xFF;
                    if (mods & 1) != 0 { shift = true; }
                    if (mods & 2) != 0 { ctrl = true; }
                    if (mods & 4) != 0 { alt = true; }
                    (mapped & 0xFF) as u16
                }
                _ => return Err(format!("Unsupported hotkey token '{tok}'")),
            };

            let mut batch: Vec<Input> = Vec::with_capacity(8);
            if ctrl { batch.push(mk_vk(0x11, false)); }
            if shift { batch.push(mk_vk(0x10, false)); }
            if alt { batch.push(mk_vk(0x12, false)); }
            batch.push(mk_vk(vk, false));
            batch.push(mk_vk(vk, true));
            if alt { batch.push(mk_vk(0x12, true)); }
            if shift { batch.push(mk_vk(0x10, true)); }
            if ctrl { batch.push(mk_vk(0x11, true)); }

            let sent = unsafe {
                win32_send_input(
                    batch.len() as u32,
                    batch.as_ptr() as *const std::ffi::c_void,
                    std::mem::size_of::<Input>() as i32,
                )
            };
            if sent != batch.len() as u32 {
                return Err("SendInput keyboard event blocked or dropped (e.g. elevated window UIPI)".into());
            }
            if i + 1 < tokens.len() {
                std::thread::sleep(std::time::Duration::from_millis(35));
            }
        }
        if r + 1 < repeats && delay_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(80));
    let (hwnd_after, title_after) = read_fg();
    let focus_changed = hwnd_after != hwnd_before;
    let title_changed = title_after != title_before;
    Ok(json!({
        "keys": keys,
        "repeat": repeats,
        "engine": "native-rust",
        "status": "sent",
        "verified": focus_changed || title_changed,
        "focusChanged": focus_changed,
        "titleChanged": title_changed
    }))
}

#[cfg(not(windows))]
fn native_hotkey(_keys: &str, _repeat: u32, _delay_ms: u64) -> Result<Value, String> {
    Err("Unsupported platform".into())
}

#[cfg(windows)]
fn win32_get_clipboard_text() -> Option<String> {
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(format: u32) -> isize;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(hmem: isize) -> *const u16;
        fn GlobalUnlock(hmem: isize) -> i32;
    }
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(0) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        let result = if handle != 0 {
            let ptr = GlobalLock(handle);
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 {
                    len += 1;
                }
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
                let _ = GlobalUnlock(handle);
                Some(s)
            } else {
                None
            }
        } else {
            None
        };
        let _ = CloseClipboard();
        result
    }
}

#[cfg(windows)]
fn win32_set_clipboard_text(text: &str) -> Result<(), String> {
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, hmem: isize) -> isize;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
        fn GlobalLock(hmem: isize) -> *const u16;
        fn GlobalUnlock(hmem: isize) -> i32;
        fn GlobalFree(hmem: isize) -> isize;
    }
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;
    let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = utf16.len() * 2;
    unsafe {
        if OpenClipboard(0) == 0 {
            return Err("OpenClipboard failed".into());
        }
        if EmptyClipboard() == 0 {
            let _ = CloseClipboard();
            return Err("EmptyClipboard failed".into());
        }
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if hmem == 0 {
            let _ = CloseClipboard();
            return Err("GlobalAlloc failed".into());
        }
        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            let _ = GlobalFree(hmem);
            let _ = CloseClipboard();
            return Err("GlobalLock failed".into());
        }
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
        let _ = GlobalUnlock(hmem);
        let set_res = SetClipboardData(CF_UNICODETEXT, hmem);
        let _ = CloseClipboard();
        if set_res == 0 {
            let _ = GlobalFree(hmem);
            return Err("SetClipboardData failed".into());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn native_type(
    text: &str,
    press_enter: bool,
    paste_mode: bool,
    newline_mode: &str,
) -> Result<Value, String> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
        _pad: [u8; 8], // match union size with MOUSEINPUT (28 bytes on x64)
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Input {
        input_type: u32,
        ki: KeybdInput,
    }
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    const VK_RETURN: u16 = 0x0D;
    const VK_SHIFT: u16 = 0x10;
    const VK_CONTROL: u16 = 0x11;
    const VK_V: u16 = 0x56;

    let mk_vk = |vk: u16, up: bool| Input {
        input_type: 1,
        ki: KeybdInput {
            w_vk: vk,
            w_scan: 0,
            dw_flags: if up { KEYEVENTF_KEYUP } else { 0 },
            time: 0,
            dw_extra_info: 0,
            _pad: [0u8; 8],
        },
    };
    let mk_uni = |unit: u16, up: bool| Input {
        input_type: 1,
        ki: KeybdInput {
            w_vk: 0,
            w_scan: unit,
            dw_flags: if up {
                KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
            } else {
                KEYEVENTF_UNICODE
            },
            time: 0,
            dw_extra_info: 0,
            _pad: [0u8; 8],
        },
    };
    let flush_batch = |batch: &mut Vec<Input>| -> Result<(), String> {
        if batch.is_empty() {
            return Ok(());
        }
        let sent = unsafe {
            win32_send_input(
                batch.len() as u32,
                batch.as_ptr() as *const std::ffi::c_void,
                std::mem::size_of::<Input>() as i32,
            )
        };
        let expected = batch.len() as u32;
        batch.clear();
        if sent != expected {
            return Err("SendInput unicode event blocked or dropped (e.g. elevated window UIPI)".into());
        }
        Ok(())
    };

    let utf16_len = text.encode_utf16().count();
    let use_clipboard = paste_mode || utf16_len > 300;
    let use_shift_enter = newline_mode.eq_ignore_ascii_case("shift-enter");
    let method = if use_clipboard { "clipboard" } else { "unicode" };

    if !text.is_empty() {
        if use_clipboard {
            let prev = win32_get_clipboard_text();
            win32_set_clipboard_text(text)?;
            let mut batch = vec![
                mk_vk(VK_CONTROL, false),
                mk_vk(VK_V, false),
                mk_vk(VK_V, true),
                mk_vk(VK_CONTROL, true),
            ];
            let paste_res = flush_batch(&mut batch);
            std::thread::sleep(std::time::Duration::from_millis(40));
            if let Some(old_text) = prev {
                let _ = win32_set_clipboard_text(&old_text);
            }
            paste_res?;
        } else {
            let mut batch: Vec<Input> = Vec::with_capacity(64);
            let units: Vec<u16> = text.encode_utf16().collect();
            let mut i = 0usize;
            while i < units.len() {
                let u = units[i];
                if u == b'\r' as u16 {
                    // Collapse CRLF into a single newline key
                    if i + 1 < units.len() && units[i + 1] == b'\n' as u16 {
                        i += 1;
                    }
                    if use_shift_enter {
                        batch.push(mk_vk(VK_SHIFT, false));
                        batch.push(mk_vk(VK_RETURN, false));
                        batch.push(mk_vk(VK_RETURN, true));
                        batch.push(mk_vk(VK_SHIFT, true));
                    } else {
                        batch.push(mk_vk(VK_RETURN, false));
                        batch.push(mk_vk(VK_RETURN, true));
                    }
                } else if u == b'\n' as u16 {
                    if use_shift_enter {
                        batch.push(mk_vk(VK_SHIFT, false));
                        batch.push(mk_vk(VK_RETURN, false));
                        batch.push(mk_vk(VK_RETURN, true));
                        batch.push(mk_vk(VK_SHIFT, true));
                    } else {
                        batch.push(mk_vk(VK_RETURN, false));
                        batch.push(mk_vk(VK_RETURN, true));
                    }
                } else {
                    batch.push(mk_uni(u, false));
                    batch.push(mk_uni(u, true));
                }
                if batch.len() >= 60 && !matches!(u, 0xD800..=0xDBFF) {
                    flush_batch(&mut batch)?;
                }
                i += 1;
            }
            flush_batch(&mut batch)?;
        }
    }

    if press_enter {
        let mut enter_batch = vec![mk_vk(VK_RETURN, false), mk_vk(VK_RETURN, true)];
        flush_batch(&mut enter_batch)?;
    }

    Ok(json!({
        "engine": "native-rust",
        "method": method,
        "typedLen": utf16_len,
        "enter": press_enter,
        "status": "typed"
    }))
}

#[cfg(not(windows))]
fn native_type(
    _text: &str,
    _press_enter: bool,
    _paste_mode: bool,
    _newline_mode: &str,
) -> Result<Value, String> {
    Err("Unsupported platform".into())
}

fn stamp_response(raw: String, default_engine: &str, elapsed_ms: u64) -> String {
    if let Ok(mut v) = serde_json::from_str::<Value>(&raw) {
        if let Some(obj) = v.as_object_mut() {
            obj.entry("engine".to_string())
                .or_insert_with(|| json!(default_engine));
            obj.insert("elapsedMs".to_string(), json!(elapsed_ms));
            return v.to_string();
        }
    }
    raw
}

/// Runs all blocking Win32 / WGC / OCR / UIA commands synchronously on the dedicated STA thread.
/// Returns `Some(Ok(json))` if handled natively, `Some(Err(e))` on hard error, or `None` to fall back to PS.
fn run_native_ui_sync(j: &Value, started: std::time::Instant) -> Option<Result<String, String>> {
    let command = j["command"].as_str().unwrap_or("").to_lowercase();
    let action = j["action"].as_str().unwrap_or("");
    let target = j["target"].as_str().unwrap_or("");

    let resolve_hwnd = |explicit: i64, tgt: &str| -> isize {
        if explicit != 0 {
            return explicit as isize;
        }
        if !tgt.trim().is_empty() {
            let needle = tgt.trim().to_lowercase();
            #[cfg(windows)]
            {
                return native_list_windows()
                    .as_array()
                    .and_then(|arr| {
                        arr.iter()
                            .find(|w| window_matches_target(w, &needle))
                            .and_then(|w| w["hwnd"].as_i64())
                    })
                    .unwrap_or(0) as isize;
            }
            #[cfg(not(windows))]
            {
                let _ = needle;
            }
        }
        0
    };

    if command == "capture-window" {
        let explicit_hwnd = j["hwnd"].as_i64().unwrap_or(0);
        let hwnd = {
            let h = resolve_hwnd(explicit_hwnd, target);
            if h != 0 {
                h
            } else {
                #[cfg(windows)]
                unsafe {
                    #[link(name = "user32")]
                    extern "system" {
                        fn GetForegroundWindow() -> isize;
                    }
                    GetForegroundWindow()
                }
                #[cfg(not(windows))]
                { 0 }
            }
        };
        let out_path = j["path"].as_str();
        return Some(match crate::acp::wgc_capture::capture_window_wgc(hwnd, out_path) {
            Ok(v) => Ok(stamp_response(
                v.to_string(),
                "native-rust",
                started.elapsed().as_millis() as u64,
            )),
            Err(e) => Err(e),
        });
    }

    if command == "window" {
        if let Ok(win_res) = native_window_action(target, action) {
            return Some(Ok(stamp_response(
                win_res.to_string(),
                "native-rust",
                started.elapsed().as_millis() as u64,
            )));
        }
        return None;
    }

    if command == "snap" {
        let position = j["position"].as_str().unwrap_or("");
        if let Ok(snap_res) = native_snap_window(target, position) {
            return Some(Ok(stamp_response(
                snap_res.to_string(),
                "native-rust",
                started.elapsed().as_millis() as u64,
            )));
        }
        return None;
    }

    if command == "mouse" {
        let x = j["x"].as_i64().unwrap_or(-1);
        let y = j["y"].as_i64().unwrap_or(-1);
        let amount = j["amount"].as_i64().unwrap_or(0);
        let to_x = j["toX"].as_i64().unwrap_or(-1);
        let to_y = j["toY"].as_i64().unwrap_or(-1);
        let smooth = j["smooth"].as_bool().unwrap_or(true);
        let strict_target = j["strictTarget"].as_bool() == Some(true);
        #[cfg(windows)]
        let fg_check = ensure_foreground_native(target);
        #[cfg(not(windows))]
        let fg_check: Result<bool, String> = Ok(false);
        if strict_target && !target.trim().is_empty() {
            if let Err(e) = &fg_check {
                return Some(Err(format!("strictTarget aborted mouse: {e}")));
            }
            #[cfg(windows)]
            if !fg_check.as_ref().copied().unwrap_or(false) && ensure_foreground_native(target).is_err() {
                return Some(Err(format!("strictTarget aborted mouse: foreground changed from '{target}'")));
            }
        }
        if fg_check.is_ok() {
            let sig_hwnd = resolve_hwnd(j["hwnd"].as_i64().unwrap_or(0), target);
            let track_diff = matches!(
                action.trim().to_lowercase().as_str(),
                "click" | "double-click" | "right-click" | "middle-click" | "scroll" | "drag"
            );
            let sig_before = if track_diff {
                crate::acp::wgc_capture::hash_window_region(sig_hwnd, None)
            } else {
                None
            };
            if let Ok(mut m_res) = native_mouse_action(action, x, y, amount, to_x, to_y, smooth) {
                if let Some(before) = sig_before {
                    std::thread::sleep(std::time::Duration::from_millis(60));
                    if let Some(after) = crate::acp::wgc_capture::hash_window_region(sig_hwnd, None) {
                        let (changed, diff_pct) = before.diff(&after);
                        m_res["changed"] = json!(changed);
                        m_res["diffPct"] = json!(diff_pct);
                    }
                }
                return Some(Ok(stamp_response(
                    m_res.to_string(),
                    "native-rust",
                    started.elapsed().as_millis() as u64,
                )));
            }
        }
        return None;
    }

    if command == "hotkey" {
        let keys = j["keys"].as_str().unwrap_or("");
        let repeat = j["repeat"].as_u64().unwrap_or(1) as u32;
        let delay_ms = j["delayMs"].as_u64().unwrap_or(if repeat > 1 { 180 } else { 0 });
        let strict_target = j["strictTarget"].as_bool() == Some(true);
        #[cfg(windows)]
        let fg_check = ensure_foreground_native(target);
        #[cfg(not(windows))]
        let fg_check: Result<bool, String> = Ok(false);
        if strict_target && !target.trim().is_empty() {
            if let Err(e) = &fg_check {
                return Some(Err(format!("strictTarget aborted hotkey: {e}")));
            }
        }
        if fg_check.is_ok() {
            #[cfg(windows)]
            let fg_hwnd = unsafe {
                #[link(name = "user32")]
                extern "system" {
                    fn GetForegroundWindow() -> isize;
                }
                GetForegroundWindow()
            };
            #[cfg(not(windows))]
            let fg_hwnd: isize = 0;
            let sig_before = crate::acp::wgc_capture::hash_window_region(fg_hwnd, None);
            if let Ok(mut hk_res) = native_hotkey(keys, repeat, delay_ms) {
                if let Some(before) = sig_before {
                    if let Some(after) = crate::acp::wgc_capture::hash_window_region(fg_hwnd, None) {
                        let (changed, diff_pct) = before.diff(&after);
                        hk_res["changed"] = json!(changed);
                        hk_res["diffPct"] = json!(diff_pct);
                    }
                }
                return Some(Ok(stamp_response(
                    hk_res.to_string(),
                    "native-rust",
                    started.elapsed().as_millis() as u64,
                )));
            }
        }
        return None;
    }

    if command == "type" {
        let text = j["text"].as_str().unwrap_or("");
        let press_enter = j["pressEnter"].as_bool().unwrap_or(false);
        let paste_mode = j["pasteMode"].as_bool().unwrap_or(false);
        let newline_mode = j["newlineMode"].as_str().unwrap_or("enter");
        let strict_target = j["strictTarget"].as_bool() == Some(true);
        #[cfg(windows)]
        let fg_check = ensure_foreground_native(target);
        #[cfg(not(windows))]
        let fg_check: Result<bool, String> = Ok(false);
        if strict_target && !target.trim().is_empty() {
            if let Err(e) = &fg_check {
                return Some(Err(format!("strictTarget aborted type: {e}")));
            }
        }
        if fg_check.is_ok() {
            #[cfg(windows)]
            let fg_hwnd = unsafe {
                #[link(name = "user32")]
                extern "system" {
                    fn GetForegroundWindow() -> isize;
                }
                GetForegroundWindow()
            };
            #[cfg(not(windows))]
            let fg_hwnd: isize = 0;
            let sig_before = crate::acp::wgc_capture::hash_window_region(fg_hwnd, None);
            if let Ok(mut t_res) = native_type(text, press_enter, paste_mode, newline_mode) {
                if let Some(before) = sig_before {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    if let Some(after) = crate::acp::wgc_capture::hash_window_region(fg_hwnd, None) {
                        let (changed, diff_pct) = before.diff(&after);
                        t_res["changed"] = json!(changed);
                        t_res["diffPct"] = json!(diff_pct);
                    }
                }
                return Some(Ok(stamp_response(
                    t_res.to_string(),
                    "native-rust",
                    started.elapsed().as_millis() as u64,
                )));
            }
        }
        return None;
    }

    if matches!(
        command.as_str(),
        "screen-read" | "ocr-find" | "ocr-click" | "wait-text" | "ui-find" | "ui-click"
    ) {
        let ocr_mode = j["mode"].as_str().unwrap_or("ocr").to_lowercase();
        let hwnd = resolve_hwnd(j["hwnd"].as_i64().unwrap_or(0), target);
        let crop = crate::acp::native_ocr::parse_region_json(&j["region"]);
        let limit = j["limit"].as_u64().unwrap_or(100) as usize;
        let query = j["query"]
            .as_str()
            .or_else(|| j["text"].as_str())
            .or_else(|| j["contains"].as_str())
            .unwrap_or("");

        if command == "ui-find" {
            match crate::acp::native_uia::native_ui_find(hwnd, query, limit) {
                Ok(v) => {
                    return Some(Ok(stamp_response(
                        v.to_string(),
                        "native-rust",
                        started.elapsed().as_millis() as u64,
                    )));
                }
                Err(e) => {
                    let v = json!({
                        "engine": "native-rust",
                        "method": "uia",
                        "ok": false,
                        "count": 0,
                        "matches": [],
                        "error": e,
                    });
                    return Some(Ok(stamp_response(
                        v.to_string(),
                        "native-rust",
                        started.elapsed().as_millis() as u64,
                    )));
                }
            }
        } else if command == "ui-click" {
            if !target.trim().is_empty() {
                #[cfg(windows)]
                let _ = ensure_foreground_native(target);
            }
            let uia_hit = crate::acp::native_uia::native_ui_find(hwnd, query, 20)
                .ok()
                .and_then(|v| v["matches"].as_array().and_then(|a| a.first()).cloned());
            let (hit_opt, hit_method) = if uia_hit.is_some() {
                (uia_hit, "uia")
            } else {
                let ocr_hit = crate::acp::native_ocr::native_ocr_find(hwnd, query, crop)
                    .ok()
                    .and_then(|v| v["matches"].as_array().and_then(|a| a.first()).cloned());
                (ocr_hit, "ocr-fallback")
            };
            if let Some(best) = hit_opt {
                let cx = best["x"].as_i64().unwrap_or(-1);
                let cy = best["y"].as_i64().unwrap_or(-1);
                let clicked_text = best["name"]
                    .as_str()
                    .or_else(|| best["text"].as_str())
                    .unwrap_or("")
                    .to_string();
                if cx >= 0 && cy >= 0 {
                    let sig_before = crate::acp::wgc_capture::hash_window_region(hwnd, None);
                    if native_mouse_action("click", cx, cy, 0, -1, -1, false).is_ok() {
                        std::thread::sleep(std::time::Duration::from_millis(60));
                        let (changed, diff_pct) = match (sig_before, crate::acp::wgc_capture::hash_window_region(hwnd, None)) {
                            (Some(a), Some(b)) => a.diff(&b),
                            _ => (false, 0.0),
                        };
                        return Some(Ok(stamp_response(
                            json!({
                                "engine": "native-rust",
                                "method": hit_method,
                                "status": "clicked",
                                "clicked": clicked_text,
                                "x": cx,
                                "y": cy,
                                "changed": changed,
                                "diffPct": diff_pct,
                                "verified": changed,
                            })
                            .to_string(),
                            "native-rust",
                            started.elapsed().as_millis() as u64,
                        )));
                    }
                }
            } else {
                return Some(Ok(stamp_response(
                    json!({
                        "engine": "native-rust",
                        "status": "not_found",
                        "query": query,
                        "count": 0,
                        "matches": []
                    })
                    .to_string(),
                    "native-rust",
                    started.elapsed().as_millis() as u64,
                )));
            }
        } else if command == "screen-read" && ocr_mode == "uia" {
            if let Ok(v) = crate::acp::native_uia::native_ui_find(hwnd, j["contains"].as_str().unwrap_or(""), limit) {
                return Some(Ok(stamp_response(
                    v.to_string(),
                    "native-rust",
                    started.elapsed().as_millis() as u64,
                )));
            }
        } else if command == "screen-read" && ocr_mode == "ocr" {
            let contains = j["contains"].as_str();
            if let Ok(v) = crate::acp::native_ocr::native_screen_read(hwnd, crop, limit, contains) {
                return Some(Ok(stamp_response(
                    v.to_string(),
                    "native-rust",
                    started.elapsed().as_millis() as u64,
                )));
            }
        } else if command == "ocr-find" {
            if let Ok(v) = crate::acp::native_ocr::native_ocr_find(hwnd, query, crop) {
                return Some(Ok(stamp_response(
                    v.to_string(),
                    "native-rust",
                    started.elapsed().as_millis() as u64,
                )));
            }
        } else if command == "ocr-click" {
            if !target.trim().is_empty() {
                #[cfg(windows)]
                let _ = ensure_foreground_native(target);
            }
            if let Ok(found) = crate::acp::native_ocr::native_ocr_find(hwnd, query, crop) {
                if let Some(best) = found["matches"].as_array().and_then(|a| a.first()) {
                    let cx = best["x"].as_i64().unwrap_or(-1);
                    let cy = best["y"].as_i64().unwrap_or(-1);
                    let clicked_text = best["text"].as_str().unwrap_or("").to_string();
                    if cx >= 0 && cy >= 0 {
                        let sig_before = crate::acp::wgc_capture::hash_window_region(hwnd, None);
                        if native_mouse_action("click", cx, cy, 0, -1, -1, false).is_ok() {
                            std::thread::sleep(std::time::Duration::from_millis(60));
                            let (changed, diff_pct) = match (sig_before, crate::acp::wgc_capture::hash_window_region(hwnd, None)) {
                                (Some(a), Some(b)) => a.diff(&b),
                                _ => (false, 0.0),
                            };
                            return Some(Ok(stamp_response(
                                json!({
                                    "engine": "native-rust",
                                    "status": "clicked",
                                    "clicked": clicked_text,
                                    "x": cx,
                                    "y": cy,
                                    "changed": changed,
                                    "diffPct": diff_pct,
                                    "verified": changed,
                                })
                                .to_string(),
                                "native-rust",
                                started.elapsed().as_millis() as u64,
                            )));
                        }
                    }
                } else {
                    return Some(Ok(stamp_response(
                        json!({
                            "engine": "native-rust",
                            "status": "not_found",
                            "query": query,
                            "count": 0,
                            "matches": []
                        })
                        .to_string(),
                        "native-rust",
                        started.elapsed().as_millis() as u64,
                    )));
                }
            }
        } else if command == "wait-text" {
            let timeout_ms = j["timeoutMs"].as_u64().unwrap_or(5000);
            if let Ok(v) = crate::acp::native_ocr::native_wait_text(hwnd, query, crop, timeout_ms) {
                return Some(Ok(stamp_response(
                    v.to_string(),
                    "native-rust",
                    started.elapsed().as_millis() as u64,
                )));
            }
        }
    }

    if command == "system" && action.eq_ignore_ascii_case("volume") {
        let amount = j["amount"].as_i64().unwrap_or(-1);
        let res = if amount >= 0 {
            crate::acp::native_system::native_set_volume(amount.min(100) as u32)
        } else {
            crate::acp::native_system::native_get_volume()
        };
        if let Ok(v) = res {
            return Some(Ok(stamp_response(
                v.to_string(),
                "native-rust",
                started.elapsed().as_millis() as u64,
            )));
        }
        return None;
    }

    if command == "media" {
        let act = action.trim().to_lowercase();
        if matches!(
            act.as_str(),
            "set-volume" | "volume" | "get-volume" | "volume-get" | "mute-on" | "mute-off" | "unmute"
        ) {
            let amount = j["amount"].as_i64().unwrap_or(50);
            if let Ok(v) = crate::acp::native_system::native_media(&act, amount) {
                return Some(Ok(stamp_response(
                    v.to_string(),
                    "native-rust",
                    started.elapsed().as_millis() as u64,
                )));
            }
            return None;
        }
    }

    if command == "automate" || command == "skydive" {
        let workflow_res = run_workflow_sync(&command, j, target, started, &resolve_hwnd);
        return Some(Ok(workflow_res.to_string()));
    }

    None
}

fn ocr_snippet_for_hwnd(hwnd: isize, crop: Option<crate::acp::wgc_capture::CropRect>) -> Value {
    match crate::acp::native_ocr::native_screen_read(hwnd, crop, 8, None) {
        Ok(v) => v["elements"]
            .as_array()
            .map(|arr| {
                let lines: Vec<Value> = arr
                    .iter()
                    .filter_map(|e| e["text"].as_str())
                    .take(8)
                    .map(|s| json!(s.chars().take(100).collect::<String>()))
                    .collect();
                Value::Array(lines)
            })
            .unwrap_or_else(|| json!([])),
        Err(_) => json!([]),
    }
}

fn run_workflow_sync(
    command: &str,
    j: &Value,
    default_target: &str,
    started: std::time::Instant,
    resolve_hwnd: &dyn Fn(i64, &str) -> isize,
) -> Value {
    let is_skydive = command == "skydive";
    let steps_vec: Vec<Value> = if let Some(arr) = j["steps"].as_array() {
        arr.clone()
    } else if let Some(raw) = j["stepsJson"].as_str() {
        serde_json::from_str::<Vec<Value>>(raw).unwrap_or_default()
    } else {
        Vec::new()
    };
    if steps_vec.is_empty() {
        return json!({
            "engine": "native-rust",
            "command": command,
            "status": "failed",
            "error": "No steps provided",
            "failedStepIndex": 0,
            "totalElapsedMs": started.elapsed().as_millis() as u64,
            "elapsedMs": started.elapsed().as_millis() as u64,
            "steps": []
        });
    }

    let global_stop_on_error = j["abortOnFail"]
        .as_bool()
        .or_else(|| j["stopOnError"].as_bool())
        .unwrap_or(true);
    let mut step_results: Vec<Value> = Vec::with_capacity(steps_vec.len());

    for (idx, step) in steps_vec.iter().enumerate() {
        // Emergency abort check before every single step
        if let Some(reason) = emergency_abort_triggered() {
            let total_ms = started.elapsed().as_millis() as u64;
            return json!({
                "engine": "native-rust",
                "command": command,
                "status": "aborted",
                "reason": reason,
                "failedStepIndex": idx,
                "totalElapsedMs": total_ms,
                "elapsedMs": total_ms,
                "steps": step_results
            });
        }

        let op = step["op"]
            .as_str()
            .or_else(|| step["command"].as_str())
            .or_else(|| step["action"].as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let step_target = step["target"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(default_target);
        let hwnd = resolve_hwnd(step["hwnd"].as_i64().unwrap_or(0), step_target);
        let crop = crate::acp::native_ocr::parse_region_json(&step["region"]);
        let retries = step["retries"]
            .as_u64()
            .unwrap_or(if is_skydive { 1 } else { 0 })
            .min(5) as u32;
        let stop_on_error = step["stopOnError"].as_bool().unwrap_or(global_stop_on_error);
        let step_start = std::time::Instant::now();

        let mut last_err = String::new();
        let mut ok_val: Option<Value> = None;
        let mut attempts = 0u32;

        for attempt in 0..=retries {
            attempts = attempt + 1;
            let res: Result<Value, String> = match op.as_str() {
                "focus" => {
                    #[cfg(windows)]
                    {
                        if step_target.trim().is_empty() {
                            Err("target is required for focus".into())
                        } else {
                            native_window_action(step_target, "focus")
                        }
                    }
                    #[cfg(not(windows))]
                    { Err("Unsupported platform".into()) }
                }
                "click" | "double-click" | "right-click" => {
                    let x = step["x"].as_i64().unwrap_or(-1);
                    let y = step["y"].as_i64().unwrap_or(-1);
                    let verify_diff = step["verifyDiff"].as_bool().unwrap_or(true);
                    #[cfg(windows)]
                    if let Err(e) = ensure_foreground_native(step_target) {
                        last_err = e;
                        if attempt < retries {
                            std::thread::sleep(std::time::Duration::from_millis(120));
                            continue;
                        }
                        break;
                    }
                    let sig_before = if verify_diff {
                        crate::acp::wgc_capture::hash_window_region(hwnd, None)
                    } else {
                        None
                    };
                    native_mouse_action(&op, x, y, 0, -1, -1, false).map(|mut v| {
                        if let Some(before) = sig_before {
                            std::thread::sleep(std::time::Duration::from_millis(60));
                            if let Some(after) = crate::acp::wgc_capture::hash_window_region(hwnd, None) {
                                let (changed, diff_pct) = before.diff(&after);
                                v["changed"] = json!(changed);
                                v["diffPct"] = json!(diff_pct);
                            }
                        }
                        v
                    })
                }
                "scroll" => {
                    let x = step["x"].as_i64().unwrap_or(-1);
                    let y = step["y"].as_i64().unwrap_or(-1);
                    let amount = step["amount"].as_i64().unwrap_or(-480);
                    let repeat = step["repeat"].as_u64().unwrap_or(1).clamp(1, 30) as u32;
                    let delay_ms = step["delayMs"].as_u64().unwrap_or(if repeat > 1 { 140 } else { 0 });
                    #[cfg(windows)]
                    if !step_target.trim().is_empty() {
                        let _ = ensure_foreground_native(step_target);
                    }
                    let sig_before = crate::acp::wgc_capture::hash_window_region(hwnd, None);
                    let mut last_res = Ok(json!({ "action": "scroll" }));
                    for r in 0..repeat {
                        let cur_x = if r == 0 { x } else { -1 };
                        let cur_y = if r == 0 { y } else { -1 };
                        last_res = native_mouse_action("scroll", cur_x, cur_y, amount, -1, -1, false);
                        if last_res.is_err() {
                            break;
                        }
                        if r + 1 < repeat && delay_ms > 0 {
                            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                        }
                    }
                    last_res.map(|mut v| {
                        v["repeat"] = json!(repeat);
                        if let Some(before) = sig_before {
                            std::thread::sleep(std::time::Duration::from_millis(40));
                            if let Some(after) = crate::acp::wgc_capture::hash_window_region(hwnd, None) {
                                let (changed, diff_pct) = before.diff(&after);
                                v["changed"] = json!(changed);
                                v["diffPct"] = json!(diff_pct);
                            }
                        }
                        v
                    })
                }
                "hotkey" => {
                    let keys = step["keys"].as_str().unwrap_or("");
                    let repeat = step["repeat"].as_u64().unwrap_or(1) as u32;
                    let delay_ms = step["delayMs"].as_u64().unwrap_or(if repeat > 1 { 180 } else { 0 });
                    #[cfg(windows)]
                    if !step_target.trim().is_empty() {
                        let _ = ensure_foreground_native(step_target);
                    }
                    native_hotkey(keys, repeat, delay_ms)
                }
                "type" => {
                    let text = step["text"].as_str().unwrap_or("");
                    let press_enter = step["pressEnter"].as_bool().unwrap_or(false);
                    let paste_mode = step["pasteMode"].as_bool().unwrap_or(false);
                    let newline_mode = step["newlineMode"].as_str().unwrap_or("enter");
                    #[cfg(windows)]
                    if !step_target.trim().is_empty() {
                        let _ = ensure_foreground_native(step_target);
                    }
                    native_type(text, press_enter, paste_mode, newline_mode)
                }
                "wait" => {
                    let ms = step["ms"].as_u64().unwrap_or(200).min(15_000);
                    std::thread::sleep(std::time::Duration::from_millis(ms));
                    Ok(json!({ "waitedMs": ms }))
                }
                "wait-text" => {
                    let query = step["query"]
                        .as_str()
                        .or_else(|| step["text"].as_str())
                        .unwrap_or("");
                    let timeout_ms = step["timeoutMs"].as_u64().unwrap_or(5000);
                    match crate::acp::native_ocr::native_wait_text(hwnd, query, crop, timeout_ms) {
                        Ok(v) if v["found"].as_bool() == Some(true) => Ok(v),
                        Ok(_) => Err(format!("Timed out waiting for text '{query}'")),
                        Err(e) => Err(e),
                    }
                }
                "ocr-click" => {
                    let query = step["query"]
                        .as_str()
                        .or_else(|| step["text"].as_str())
                        .unwrap_or("");
                    let timeout_ms = step["timeoutMs"].as_u64().unwrap_or(0);
                    #[cfg(windows)]
                    if !step_target.trim().is_empty() {
                        let _ = ensure_foreground_native(step_target);
                    }
                    let find_res = if timeout_ms > 0 {
                        crate::acp::native_ocr::native_wait_text(hwnd, query, crop, timeout_ms)
                    } else {
                        crate::acp::native_ocr::native_ocr_find(hwnd, query, crop)
                    };
                    match find_res {
                        Ok(found) => {
                            if let Some(best) = found["matches"].as_array().and_then(|a| a.first()) {
                                let cx = best["x"].as_i64().unwrap_or(-1);
                                let cy = best["y"].as_i64().unwrap_or(-1);
                                let clicked = best["text"].as_str().unwrap_or("").to_string();
                                let sig_before = crate::acp::wgc_capture::hash_window_region(hwnd, None);
                                native_mouse_action("click", cx, cy, 0, -1, -1, false).map(|_| {
                                    std::thread::sleep(std::time::Duration::from_millis(60));
                                    let (changed, diff_pct) = match (sig_before, crate::acp::wgc_capture::hash_window_region(hwnd, None)) {
                                        (Some(a), Some(b)) => a.diff(&b),
                                        _ => (false, 0.0),
                                    };
                                    json!({
                                        "clicked": clicked,
                                        "x": cx,
                                        "y": cy,
                                        "changed": changed,
                                        "diffPct": diff_pct
                                    })
                                })
                            } else {
                                Err(format!("OCR text '{query}' not found"))
                            }
                        }
                        Err(e) => Err(e),
                    }
                }
                "ui-click" => {
                    let query = step["query"]
                        .as_str()
                        .or_else(|| step["text"].as_str())
                        .unwrap_or("");
                    let timeout_ms = step["timeoutMs"].as_u64().unwrap_or(0);
                    #[cfg(windows)]
                    if !step_target.trim().is_empty() {
                        let _ = ensure_foreground_native(step_target);
                    }
                    let uia_hit = crate::acp::native_uia::native_ui_find(hwnd, query, 20)
                        .ok()
                        .and_then(|v| v["matches"].as_array().and_then(|a| a.first()).cloned());
                    let (hit_opt, method) = if uia_hit.is_some() {
                        (uia_hit, "uia")
                    } else {
                        let ocr_res = if timeout_ms > 0 {
                            crate::acp::native_ocr::native_wait_text(hwnd, query, crop, timeout_ms)
                        } else {
                            crate::acp::native_ocr::native_ocr_find(hwnd, query, crop)
                        };
                        let ocr_hit = ocr_res
                            .ok()
                            .and_then(|v| v["matches"].as_array().and_then(|a| a.first()).cloned());
                        (ocr_hit, "ocr-fallback")
                    };
                    if let Some(best) = hit_opt {
                        let cx = best["x"].as_i64().unwrap_or(-1);
                        let cy = best["y"].as_i64().unwrap_or(-1);
                        let clicked = best["name"]
                            .as_str()
                            .or_else(|| best["text"].as_str())
                            .unwrap_or("")
                            .to_string();
                        let sig_before = crate::acp::wgc_capture::hash_window_region(hwnd, None);
                        native_mouse_action("click", cx, cy, 0, -1, -1, false).map(|_| {
                            std::thread::sleep(std::time::Duration::from_millis(60));
                            let (changed, diff_pct) = match (sig_before, crate::acp::wgc_capture::hash_window_region(hwnd, None)) {
                                (Some(a), Some(b)) => a.diff(&b),
                                _ => (false, 0.0),
                            };
                            json!({
                                "method": method,
                                "clicked": clicked,
                                "x": cx,
                                "y": cy,
                                "changed": changed,
                                "diffPct": diff_pct
                            })
                        })
                    } else {
                        Err(format!("UI element '{query}' not found (UIA + OCR)"))
                    }
                }
                "assert-text" => {
                    let query = step["query"]
                        .as_str()
                        .or_else(|| step["text"].as_str())
                        .unwrap_or("");
                    match crate::acp::native_ocr::native_ocr_find(hwnd, query, crop) {
                        Ok(v) if v["count"].as_u64().unwrap_or(0) > 0 => Ok(v),
                        Ok(_) => Err(format!("Assertion failed: text '{query}' not visible")),
                        Err(e) => Err(e),
                    }
                }
                "assert-url" => {
                    let query = step["query"]
                        .as_str()
                        .or_else(|| step["url"].as_str())
                        .unwrap_or("");
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| e.to_string())
                        .and_then(|rt| rt.block_on(crate::acp::cdp_browser::cdp_assert_url(step_target, query)))
                }
                "cdp-wait-text" => {
                    let query = step["query"]
                        .as_str()
                        .or_else(|| step["text"].as_str())
                        .unwrap_or("");
                    let timeout_ms = step["timeoutMs"].as_u64().unwrap_or(3000);
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| e.to_string())
                        .and_then(|rt| {
                            rt.block_on(crate::acp::cdp_browser::cdp_wait_text(
                                step_target,
                                query,
                                timeout_ms,
                            ))
                        })
                }
                "cdp-wait-selector" => {
                    let selector = step["selector"]
                        .as_str()
                        .or_else(|| step["query"].as_str())
                        .unwrap_or("");
                    let timeout_ms = step["timeoutMs"].as_u64().unwrap_or(3000);
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| e.to_string())
                        .and_then(|rt| {
                            rt.block_on(crate::acp::cdp_browser::cdp_wait_selector(
                                step_target,
                                selector,
                                timeout_ms,
                            ))
                        })
                }
                "cdp-navigate" => {
                    let url = step["url"]
                        .as_str()
                        .or_else(|| step["query"].as_str())
                        .unwrap_or("");
                    let wait_for_text = step["waitForText"].as_str();
                    let wait_ready_ms = step["waitReadyMs"].as_u64().unwrap_or(0);
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| e.to_string())
                        .and_then(|rt| {
                            rt.block_on(crate::acp::cdp_browser::cdp_navigate(
                                step_target,
                                url,
                                wait_for_text,
                                wait_ready_ms,
                            ))
                        })
                }
                "cdp-read-dom" => {
                    let limit = step["limit"].as_u64().unwrap_or(80) as usize;
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| e.to_string())
                        .and_then(|rt| {
                            rt.block_on(crate::acp::cdp_browser::cdp_read_dom(step_target, limit))
                        })
                }
                "wait-title" => {
                    let query = step["query"]
                        .as_str()
                        .or_else(|| step["title"].as_str())
                        .unwrap_or("");
                    let needle = query.trim().to_lowercase();
                    if needle.is_empty() {
                        Err("query is required for wait-title".into())
                    } else {
                        #[cfg(windows)]
                        {
                            #[link(name = "user32")]
                            extern "system" {
                                fn GetForegroundWindow() -> isize;
                                fn GetWindowTextW(hwnd: isize, buf: *mut u16, max: i32) -> i32;
                            }
                            let timeout_ms = step["timeoutMs"].as_u64().unwrap_or(3000).clamp(100, 30_000);
                            let wait_start = std::time::Instant::now();
                            loop {
                                let cur_title = unsafe {
                                    let fg = GetForegroundWindow();
                                    let mut buf = [0u16; 512];
                                    let len = if fg != 0 { GetWindowTextW(fg, buf.as_mut_ptr(), 512) } else { 0 };
                                    if len > 0 { String::from_utf16_lossy(&buf[..len as usize]) } else { String::new() }
                                };
                                if cur_title.to_lowercase().contains(&needle) {
                                    break Ok(json!({
                                        "ok": true,
                                        "engine": "native-rust",
                                        "method": "win32",
                                        "verified": true,
                                        "title": cur_title,
                                        "elapsedMs": wait_start.elapsed().as_millis() as u64
                                    }));
                                }
                                if wait_start.elapsed().as_millis() as u64 >= timeout_ms {
                                    break Err(format!(
                                        "Timed out waiting for window title containing '{query}' (last: '{cur_title}')"
                                    ));
                                }
                                std::thread::sleep(std::time::Duration::from_millis(100));
                            }
                        }
                        #[cfg(not(windows))]
                        {
                            Err("wait-title is only supported on Windows".into())
                        }
                    }
                }
                "screen-read" => {
                    let mode = step["mode"].as_str().unwrap_or("ocr").to_lowercase();
                    let limit = step["limit"].as_u64().unwrap_or(50) as usize;
                    let contains = step["contains"].as_str();
                    if mode == "uia" {
                        crate::acp::native_uia::native_ui_find(hwnd, contains.unwrap_or(""), limit)
                    } else {
                        crate::acp::native_ocr::native_screen_read(hwnd, crop, limit, contains)
                    }
                }
                other => Err(format!("Unsupported workflow op '{other}'")),
            };

            match res {
                Ok(v) => {
                    ok_val = Some(v);
                    break;
                }
                Err(e) => {
                    last_err = e;
                    if attempt < retries {
                        std::thread::sleep(std::time::Duration::from_millis(180));
                    }
                }
            }
        }

        let step_ms = step_start.elapsed().as_millis() as u64;
        if let Some(val) = ok_val {
            step_results.push(json!({
                "index": idx,
                "op": op,
                "ok": true,
                "attempts": attempts,
                "stepElapsedMs": step_ms,
                "result": val
            }));
        } else {
            step_results.push(json!({
                "index": idx,
                "op": op,
                "ok": false,
                "attempts": attempts,
                "stepElapsedMs": step_ms,
                "error": last_err
            }));
            if stop_on_error {
                let snippet = ocr_snippet_for_hwnd(hwnd, crop);
                let total_ms = started.elapsed().as_millis() as u64;
                return json!({
                    "engine": "native-rust",
                    "command": command,
                    "status": "aborted",
                    "verified": false,
                    "failedStepIndex": idx,
                    "error": last_err,
                    "ocrSnippet": snippet,
                    "totalElapsedMs": total_ms,
                    "elapsedMs": total_ms,
                    "steps": step_results
                });
            }
        }
    }

    let total_ms = started.elapsed().as_millis() as u64;
    let all_ok = step_results.iter().all(|s| s["ok"].as_bool() == Some(true));
    json!({
        "engine": "native-rust",
        "command": command,
        "status": if all_ok { "ok" } else { "partial" },
        "count": step_results.len(),
        "totalElapsedMs": total_ms,
        "elapsedMs": total_ms,
        "steps": step_results
    })
}

fn spawn_ui_worker() -> mpsc::Sender<UiJob> {
    crate::acp::native_ocr::warm_up_ocr_worker();
    let (tx, mut rx) = mpsc::channel::<UiJob>(64);
    std::thread::Builder::new()
        .name("asuna-ui-worker".into())
        .spawn(move || {
            enable_per_monitor_dpi_v2();
            #[cfg(windows)]
            unsafe {
                use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            while let Some(job) = rx.blocking_recv() {
                let res = run_native_ui_sync(&job.payload, job.started);
                let _ = job.reply.send(res);
            }
        })
        .expect("spawn asuna-ui-worker thread");
    tx
}

async fn execute_payload(state: &DaemonState, j: &Value) -> Result<String, String> {
    let started = std::time::Instant::now();
    let command = j["command"].as_str().unwrap_or("").to_lowercase();
    let action = j["action"].as_str().unwrap_or("");
    let target = j["target"].as_str().unwrap_or("");

    // Destructive-action confirmation gate with single-use 60s TTL confirmToken (prevents replay)
    if let Some((act_key, summary)) = destructive_action_summary(j) {
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let confirmed = j["confirmed"].as_bool() == Some(true);
        let provided_nonce = j["confirmToken"].as_str().unwrap_or("");
        let mut nonce_valid = false;
        {
            let mut map = state.confirm_tokens.lock().await;
            map.retain(|_, (_, exp)| *exp > now_secs);
            if confirmed && !provided_nonce.is_empty() {
                if let Some((bound_key, exp)) = map.remove(provided_nonce) {
                    nonce_valid = bound_key == act_key && exp > now_secs;
                }
            }
        }
        if !nonce_valid {
            let mut raw = [0u8; 16];
            generate_os_random_bytes(&mut raw);
            let nonce = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
            {
                let mut map = state.confirm_tokens.lock().await;
                map.insert(nonce.clone(), (act_key.clone(), now_secs + 60));
            }
            append_audit_log(&command, action, target, false);
            record_event(state, "confirmation_required", &summary).await;
            let body = json!({
                "ok": false,
                "needsConfirmation": true,
                "action": act_key,
                "summary": summary,
                "confirmToken": nonce,
                "expiresInSecs": 60
            })
            .to_string();
            return Err(format!("__CONFIRM_409__:{body}"));
        }
    }

    // Fast lock-free read-only Win32 paths (<2ms)
    if command == "idle-info" {
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let out = stamp_response(
            json!({ "idleSeconds": native_idle_seconds(), "engine": "native-rust" }).to_string(),
            "native-rust",
            elapsed_ms,
        );
        record_telemetry(state, &command, elapsed_ms, false, None).await;
        append_audit_log(&command, action, target, true);
        return Ok(out);
    }
    if command == "list-windows" {
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let out = stamp_response(
            json!({ "windows": native_list_windows(), "engine": "native-rust" }).to_string(),
            "native-rust",
            elapsed_ms,
        );
        record_telemetry(state, &command, elapsed_ms, false, None).await;
        append_audit_log(&command, action, target, true);
        return Ok(out);
    }
    if command == "hash-diff" {
        let crop = crate::acp::native_ocr::parse_region_json(&j["region"]);
        let sig = crate::acp::wgc_capture::hash_window_region(0, crop);
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let body = match sig {
            Some(s) => json!({
                "engine": "native-rust",
                "ok": true,
                "hash": s.hash,
                "captureMs": s.capture_ms,
                "hashMs": s.hash_ms,
                "meanLuma": (s.mean_luma * 100.0).round() / 100.0
            }),
            None => json!({ "engine": "native-rust", "ok": false, "error": "hash_window_region failed" }),
        };
        let out = stamp_response(body.to_string(), "native-rust", elapsed_ms);
        record_telemetry(state, &command, elapsed_ms, false, None).await;
        append_audit_log(&command, action, target, true);
        return Ok(out);
    }

    // 4.7b Silent emergency abort BEFORE window moves, snaps, mouse, or keyboard actions
    let is_gui_cmd = matches!(
        command.as_str(),
        "window" | "snap" | "mouse" | "type" | "hotkey" | "automate" | "skydive" | "ui-click" | "ocr-click" | "send-dm" | "react-dm"
    );
    if is_gui_cmd {
        if let Some(reason) = emergency_abort_triggered() {
            record_event(state, "failsafe_abort", &format!("aborted {command}: {reason}")).await;
            append_audit_log(&command, action, target, false);
            return Err(format!("Automation aborted: {reason}."));
        }
    }

    // Keep mouse position read lock-free (<1ms)
    if command == "mouse" && target.trim().is_empty() && action.eq_ignore_ascii_case("position") {
        if let Ok(m_res) = native_mouse_action(action, -1, -1, 0, -1, -1, false) {
            let elapsed_ms = started.elapsed().as_millis() as u64;
            let out = stamp_response(m_res.to_string(), "native-rust", elapsed_ms);
            record_telemetry(state, &command, elapsed_ms, false, None).await;
            append_audit_log(&command, action, target, true);
            return Ok(out);
        }
    }

    // 5.1 Dispatch blocking Win32/WGC/OCR/UIA work onto the single dedicated STA worker thread
    let is_native_ui_cmd = matches!(
        command.as_str(),
        "capture-window"
            | "window"
            | "snap"
            | "mouse"
            | "hotkey"
            | "type"
            | "screen-read"
            | "ocr-find"
            | "ocr-click"
            | "wait-text"
            | "ui-find"
            | "ui-click"
            | "automate"
            | "skydive"
            | "system"
            | "media"
    );
    if is_native_ui_cmd {
        let (reply_tx, reply_rx) = oneshot::channel();
        if state
            .ui_tx
            .send(UiJob {
                payload: j.clone(),
                started,
                reply: reply_tx,
            })
            .await
            .is_ok()
        {
            if let Ok(Some(native_res)) = reply_rx.await {
                let elapsed_ms = started.elapsed().as_millis() as u64;
                record_telemetry(state, &command, elapsed_ms, false, None).await;
                match &native_res {
                    Ok(s) => {
                        let ok = !s.contains("\"status\":\"not_found\"")
                            && !s.contains("\"found\":false");
                        append_audit_log(&command, action, target, ok);
                    }
                    Err(_) => append_audit_log(&command, action, target, false),
                }
                return native_res;
            }
        }
    }

    // 8.1–8.5 Native system commands (ShellExecuteW open, SMTC/VK media, std::fs/SHFileOperationW file, search, capture-screen)
    if command == "open" {
        if let Ok(v) = crate::acp::native_system::native_open(target) {
            let out = stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64);
            append_audit_log(&command, action, target, true);
            return Ok(out);
        }
    } else if command == "media" {
        let amount = j["amount"].as_i64().unwrap_or(1);
        if let Ok(v) = crate::acp::native_system::native_media(action, amount) {
            let out = stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64);
            append_audit_log(&command, action, target, true);
            return Ok(out);
        }
    } else if command == "file" {
        let path = j["path"].as_str().filter(|s| !s.is_empty()).unwrap_or(target);
        let dest = j["to"]
            .as_str()
            .or_else(|| j["dest"].as_str())
            .or_else(|| j["destination"].as_str())
            .or_else(|| j["query"].as_str())
            .unwrap_or("");
        let permanent = j["permanent"].as_bool() == Some(true);
        if let Ok(v) = crate::acp::native_system::native_file_op(action, path, dest, permanent) {
            let out = stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64);
            append_audit_log(&command, action, target, true);
            return Ok(out);
        }
    } else if command == "search" {
        let query = j["query"].as_str().or_else(|| j["text"].as_str()).unwrap_or(target);
        let root = j["path"].as_str().filter(|s| !s.trim().is_empty());
        let limit = j["limit"].as_u64().unwrap_or(40) as usize;
        if let Ok(v) = crate::acp::native_system::native_search_files(query, root, limit) {
            let out = stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64);
            append_audit_log(&command, action, target, true);
            return Ok(out);
        }
    } else if command == "capture-screen" {
        let explicit_hwnd = j["hwnd"].as_i64().unwrap_or(0) as isize;
        let crop = crate::acp::native_ocr::parse_region_json(&j["region"]);
        let out_path = j["path"].as_str();
        let format = j["format"].as_str();
        if let Ok(v) = crate::acp::native_system::native_capture_screen(explicit_hwnd, crop, out_path, format) {
            let out = stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64);
            append_audit_log(&command, action, target, true);
            return Ok(out);
        }
    }

    // 7.1 + 7.2 Expanded CDP commands (cached WebSocket sessions, loopback-only)
    if command == "cdp-status" {
        let res = crate::acp::cdp_browser::cdp_status_summary().await;
        append_audit_log(&command, action, target, res.is_ok());
        return res.map(|v| stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64));
    } else if command == "ensure-cdp-browser" {
        let url = j["url"].as_str().or_else(|| j["query"].as_str());
        let wait_for_text = j["waitForText"].as_str();
        let wait_ready_ms = j["waitReadyMs"].as_u64().unwrap_or(5000);
        let res = crate::acp::cdp_browser::ensure_cdp_browser(url, wait_for_text, wait_ready_ms).await;
        append_audit_log(&command, action, target, res.is_ok());
        return res.map(|v| stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64));
    } else if command == "cdp-url" {
        let res = crate::acp::cdp_browser::cdp_get_url(target).await;
        append_audit_log(&command, action, target, res.is_ok());
        return res.map(|v| stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64));
    } else if command == "cdp-navigate" {
        let url = j["url"].as_str().or_else(|| j["query"].as_str()).unwrap_or("");
        let wait_for_text = j["waitForText"].as_str();
        let wait_ready_ms = j["waitReadyMs"].as_u64().unwrap_or(0);
        let res = crate::acp::cdp_browser::cdp_navigate(target, url, wait_for_text, wait_ready_ms).await;
        append_audit_log(&command, action, target, res.is_ok());
        return res.map(|v| stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64));
    } else if command == "cdp-scroll" {
        let amount = j["amount"].as_i64().unwrap_or(600);
        let repeat = j["repeat"].as_u64().unwrap_or(1) as u32;
        let delay_ms = j["delayMs"].as_u64().unwrap_or(if repeat > 1 { 180 } else { 0 });
        let use_keys = j["useKeys"].as_bool().unwrap_or(false);
        let res = crate::acp::cdp_browser::cdp_scroll(target, amount, repeat, delay_ms, use_keys).await;
        append_audit_log(&command, action, target, res.is_ok());
        return res.map(|v| stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64));
    } else if command == "cdp-read-dom" {
        let limit = j["limit"].as_u64().unwrap_or(80) as usize;
        let res = crate::acp::cdp_browser::cdp_read_dom(target, limit).await;
        append_audit_log(&command, action, target, res.is_ok());
        return res.map(|v| stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64));
    } else if command == "cdp-click" {
        let selector = j["selector"].as_str().unwrap_or("");
        let text = j["text"].as_str().or_else(|| j["query"].as_str()).unwrap_or("");
        let res = crate::acp::cdp_browser::cdp_click(target, selector, text).await;
        append_audit_log(&command, action, target, res.is_ok());
        return res.map(|v| stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64));
    } else if command == "cdp-type" {
        let selector = j["selector"].as_str().unwrap_or("");
        let text = j["text"].as_str().unwrap_or("");
        let press_enter = j["pressEnter"].as_bool().unwrap_or(false);
        let res = crate::acp::cdp_browser::cdp_type(target, selector, text, press_enter).await;
        append_audit_log(&command, action, target, res.is_ok());
        return res.map(|v| stamp_response(v.to_string(), "native-rust", started.elapsed().as_millis() as u64));
    }

    // 2.8 / 4.5b CDP-first DOM automation for DMs (send-dm, check-dm, react-dm)
    if command == "send-dm" {
        let query = j["query"].as_str().unwrap_or("");
        let text = j["text"].as_str().unwrap_or("");
        if let Ok(cdp_res) = crate::acp::cdp_browser::try_cdp_send_dm(target, query, text).await {
            let out = stamp_response(
                cdp_res.to_string(),
                "native-rust",
                started.elapsed().as_millis() as u64,
            );
            append_audit_log(&command, action, target, true);
            record_event(state, "cdp_send_dm", &format!("sent via CDP to {target}:{query}")).await;
            return Ok(out);
        }
    } else if command == "check-dm" {
        if let Ok(cdp_res) = crate::acp::cdp_browser::try_cdp_check_dm(target).await {
            let out = stamp_response(
                cdp_res.to_string(),
                "native-rust",
                started.elapsed().as_millis() as u64,
            );
            append_audit_log(&command, action, target, true);
            return Ok(out);
        }
    } else if command == "react-dm" {
        let query = j["query"].as_str().unwrap_or("");
        let text = j["text"].as_str().unwrap_or("heart");
        if let Ok(cdp_res) = crate::acp::cdp_browser::try_cdp_react_dm(target, query, text).await {
            let out = stamp_response(
                cdp_res.to_string(),
                "native-rust",
                started.elapsed().as_millis() as u64,
            );
            append_audit_log(&command, action, target, true);
            return Ok(out);
        }
    }

    let res = run_ps_fallback(state, j).await;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let ok = match &res {
        Ok(s) => !s.contains("\"error\""),
        Err(_) => false,
    };
    let fb_reason = match &res {
        Ok(_) => "native path unavailable or declined",
        Err(e) => e.as_str(),
    };
    record_telemetry(state, &command, elapsed_ms, true, Some(fb_reason)).await;
    append_audit_log(&command, action, target, ok);
    res.map(|s| stamp_response(s, "ps-fallback", elapsed_ms))
}

async fn write_response(stream: &mut TcpStream, status: u16, reason: &str, body: &str, keep_alive: bool) {
    let conn = if keep_alive { "keep-alive" } else { "close" };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: {conn}\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
}

async fn handle_client(mut stream: TcpStream, state: Arc<DaemonState>) {
    let _ = stream.set_nodelay(true);
    let mut leftover: Vec<u8> = Vec::new();

    loop {
        let mut buf = leftover;
        leftover = Vec::new();
        let header_end = loop {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos;
            }
            if buf.len() >= 65536 {
                write_response(&mut stream, 413, "Payload Too Large", r#"{"error":"Headers too large"}"#, false).await;
                return;
            }
            let mut tmp = [0u8; 4096];
            let read_res = tokio::time::timeout(
                std::time::Duration::from_secs(30),
                stream.read(&mut tmp),
            )
            .await;
            let Ok(Ok(n)) = read_res else {
                return;
            };
            if n == 0 {
                return;
            }
            buf.extend_from_slice(&tmp[..n]);
        };

        let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
        let mut lines = head.lines();
        let req_line = lines.next().unwrap_or("");
        let mut parts = req_line.split_whitespace();
        let method = parts.next().unwrap_or("").to_uppercase();
        let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/").to_lowercase();

        let mut host_hdr = String::new();
        let mut origin_hdr = String::new();
        let mut token_hdr = String::new();
        let mut content_len: usize = 0;
        let mut keep_alive = true;

        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                let kl = k.trim().to_lowercase();
                let vt = v.trim();
                match kl.as_str() {
                    "host" => host_hdr = vt.to_string(),
                    "origin" => origin_hdr = vt.to_string(),
                    "x-asuna-token" => token_hdr = vt.to_string(),
                    "content-length" => content_len = vt.parse().unwrap_or(0),
                    "connection" => {
                        if vt.eq_ignore_ascii_case("close") {
                            keep_alive = false;
                        }
                    }
                    _ => {}
                }
            }
        }

        // Security guard: Host check + block browser Origin headers
        let host_ok = host_hdr.is_empty() || host_hdr == "127.0.0.1:47891" || host_hdr == "localhost:47891";
        if !host_ok || !origin_hdr.is_empty() {
            write_response(&mut stream, 403, "Forbidden", r#"{"error":"Forbidden origin or host"}"#, false).await;
            return;
        }

        // Read full request body, preserving pipelined bytes in `leftover`
        let body_start = header_end + 4;
        let mut body_bytes = buf[body_start..].to_vec();
        while body_bytes.len() < content_len && body_bytes.len() < 1024 * 1024 {
            let mut tmp = [0u8; 8192];
            let Ok(n) = stream.read(&mut tmp).await else {
                return;
            };
            if n == 0 {
                return;
            }
            body_bytes.extend_from_slice(&tmp[..n]);
        }
        if body_bytes.len() > content_len {
            leftover = body_bytes.split_off(content_len);
        }
        let body = String::from_utf8_lossy(&body_bytes).into_owned();

        if method == "GET" && path == "/version" {
            let out = json!({ "version": NATIVE_DAEMON_VERSION, "daemon": "asuna-win-control", "engine": "native-rust" }).to_string();
            write_response(&mut stream, 200, "OK", &out, keep_alive).await;
        } else if method == "GET" && path == "/doctor" {
            let t0 = std::time::Instant::now();
            let (native_hits, fallback_hits) = {
                let t = state.telemetry.lock().await;
                (t.native_hits, t.fallback_hits)
            };
            let cdp_summary = crate::acp::cdp_browser::cdp_status_summary()
                .await
                .unwrap_or_else(|_| json!({ "portActive": false, "tabCount": 0, "tabs": [] }));
            let cdp_port_active = cdp_summary["portActive"].as_bool().unwrap_or(false);
            let cdp_tab_count = cdp_summary["tabCount"].as_u64().unwrap_or(0);
            let cdp_hosts: Vec<String> = cdp_summary["tabs"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| t["host"].as_str().map(String::from))
                        .filter(|h| !h.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            #[cfg(windows)]
            let (mon_w, mon_h, dpi_scale) = {
                #[link(name = "user32")]
                extern "system" {
                    fn GetSystemMetrics(index: i32) -> i32;
                    fn GetDpiForSystem() -> u32;
                }
                unsafe {
                    let w = GetSystemMetrics(0); // SM_CXSCREEN
                    let h = GetSystemMetrics(1); // SM_CYSCREEN
                    let dpi = GetDpiForSystem();
                    let scale = if dpi > 0 { (dpi as f64 / 96.0 * 100.0).round() / 100.0 } else { 1.0 };
                    (w, h, scale)
                }
            };
            #[cfg(not(windows))]
            let (mon_w, mon_h, dpi_scale) = (0i32, 0i32, 1.0f64);
            let out = json!({
                "ok": true,
                "version": NATIVE_DAEMON_VERSION,
                "engine": "native-rust",
                "nativeHits": native_hits,
                "fallbackHits": fallback_hits,
                "cdpPortActive": cdp_port_active,
                "cdpTabCount": cdp_tab_count,
                "cdpHosts": cdp_hosts,
                "ocrReady": cfg!(windows),
                "monitor": { "width": mon_w, "height": mon_h, "dpiScale": dpi_scale },
                "elapsedMs": t0.elapsed().as_millis() as u64
            })
            .to_string();
            write_response(&mut stream, 200, "OK", &out, keep_alive).await;
        } else if path == "/status" || (method == "GET" && path == "/") {
            let (pending, completed, history) = {
                let q = state.queue.lock().await;
                let p = q.iter().filter(|e| e["status"] == "running" || e["status"] == "pending").count();
                let c = q.iter().filter(|e| e["status"] == "completed").count();
                (p, c, q.len())
            };
            let events_len = state.events.lock().await.len();
            let (native_hits, fallback_hits, last_fb, avg_ms) = {
                let t = state.telemetry.lock().await;
                let mut map = serde_json::Map::new();
                for (k, (cnt, total)) in &t.cmd_stats {
                    if *cnt > 0 {
                        let avg = (*total as f64 / *cnt as f64 * 100.0).round() / 100.0;
                        map.insert(k.clone(), json!(avg));
                    }
                }
                (
                    t.native_hits,
                    t.fallback_hits,
                    t.last_fallback_reason.clone(),
                    Value::Object(map),
                )
            };
            let out = json!({
                "status": "ok",
                "daemon": "asuna-win-control",
                "engine": "native-rust",
                "version": NATIVE_DAEMON_VERSION,
                "queueLength": pending,
                "pendingCount": pending,
                "completedCount": completed,
                "historyCount": history,
                "idleSeconds": native_idle_seconds(),
                "events": events_len,
                "nativeHits": native_hits,
                "fallbackHits": fallback_hits,
                "lastFallbackReason": last_fb,
                "avgMsByCommand": avg_ms
            })
            .to_string();
            write_response(&mut stream, 200, "OK", &out, keep_alive).await;
        } else if method == "GET" && path == "/events" {
            let list: Vec<Value> = state.events.lock().await.iter().cloned().collect();
            write_response(&mut stream, 200, "OK", &Value::Array(list).to_string(), keep_alive).await;
        } else if method == "GET" && path == "/queue" {
            let list: Vec<Value> = state.queue.lock().await.iter().cloned().collect();
            write_response(&mut stream, 200, "OK", &Value::Array(list).to_string(), keep_alive).await;
        } else if method == "POST" {
            if token_hdr != state.token {
                write_response(&mut stream, 401, "Unauthorized", r#"{"error":"Unauthorized: missing or invalid X-Asuna-Token"}"#, keep_alive).await;
            } else if path == "/shutdown" {
                record_event(&state, "daemon", "shutdown requested").await;
                write_response(&mut stream, 200, "OK", r#"{"status":"shutting_down"}"#, false).await;
                state.shutdown.notify_waiters();
                return;
            } else if path == "/events" {
                if let Ok(ev) = serde_json::from_str::<Value>(&body) {
                    record_event(&state, ev["type"].as_str().unwrap_or("event"), ev["message"].as_str().unwrap_or("")).await;
                }
                write_response(&mut stream, 200, "OK", r#"{"status":"recorded"}"#, keep_alive).await;
            } else if path == "/queue" {
                let Ok(j) = serde_json::from_str::<Value>(&body) else {
                    write_response(&mut stream, 400, "Bad Request", r#"{"error":"Invalid JSON"}"#, keep_alive).await;
                    if !keep_alive { return; }
                    continue;
                };
                let task_id = format!("{:x}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() & 0xFFFF_FFFF);
                let mut entry = json!({
                    "id": task_id,
                    "status": "running",
                    "createdAt": now_iso_approx(),
                    "payload": j,
                    "result": "",
                    "error": ""
                });
                match execute_payload(&state, &j).await {
                    Ok(res) => {
                        entry["status"] = json!("completed");
                        entry["result"] = json!(res);
                        record_event(&state, "task_completed", &format!("task {task_id} finished")).await;
                    }
                    Err(e) => {
                        entry["status"] = json!("failed");
                        entry["error"] = json!(e);
                        record_event(&state, "task_failed", &format!("task {task_id} failed: {e}")).await;
                    }
                }
                {
                    let mut q = state.queue.lock().await;
                    q.push_back(entry.clone());
                    while q.len() > 50 {
                        q.pop_front();
                    }
                }
                write_response(&mut stream, 200, "OK", &entry.to_string(), keep_alive).await;
            } else if path == "/act" || path == "/" {
                if body.trim().is_empty() {
                    write_response(&mut stream, 200, "OK", r#"{"status":"ok","daemon":"asuna-win-control","engine":"native-rust"}"#, keep_alive).await;
                } else if let Ok(j) = serde_json::from_str::<Value>(&body) {
                    match execute_payload(&state, &j).await {
                        Ok(res) => {
                            record_event(&state, "act", &format!("command={}", j["command"].as_str().unwrap_or(""))).await;
                            write_response(&mut stream, 200, "OK", &res, keep_alive).await;
                        }
                        Err(e) if e.starts_with("__CONFIRM_409__:") => {
                            let payload_body = e.trim_start_matches("__CONFIRM_409__:");
                            write_response(&mut stream, 409, "Conflict", payload_body, keep_alive).await;
                        }
                        Err(e) => {
                            record_event(&state, "error", &e).await;
                            write_response(&mut stream, 500, "Internal Server Error", &json!({ "error": e }).to_string(), keep_alive).await;
                        }
                    }
                } else {
                    write_response(&mut stream, 400, "Bad Request", r#"{"error":"Invalid JSON"}"#, keep_alive).await;
                }
            } else {
                write_response(&mut stream, 404, "Not Found", r#"{"error":"Not found"}"#, keep_alive).await;
            }
        } else {
            write_response(&mut stream, 404, "Not Found", r#"{"error":"Not found"}"#, keep_alive).await;
        }

        if !keep_alive {
            return;
        }
    }
}

/// Lightweight foreground window bounds for FreeroamPet window-ledge perching (<0.1ms).
#[tauri::command]
pub fn get_active_window_rect() -> Option<Value> {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Rect {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }
        #[link(name = "user32")]
        extern "system" {
            fn GetForegroundWindow() -> isize;
            fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
            fn IsIconic(hwnd: isize) -> i32;
        }
        unsafe {
            let fg = GetForegroundWindow();
            if fg == 0 || IsIconic(fg) != 0 {
                return None;
            }
            let mut r = Rect { left: 0, top: 0, right: 0, bottom: 0 };
            if GetWindowRect(fg, &mut r) == 0 {
                return None;
            }
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            if w < 120 || h < 80 {
                return None;
            }
            Some(json!({ "left": r.left, "top": r.top, "width": w, "height": h }))
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// 2.2b Start the native async Rust daemon on `127.0.0.1:47891`.
/// Uses an AtomicBool guard so if binding fails or the daemon exits later, it can self-heal.
pub fn ensure_native_daemon_started(companion_home: &Path, script_path: &Path) {
    static DAEMON_RUNNING: AtomicBool = AtomicBool::new(false);
    if DAEMON_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        DAEMON_RUNNING.store(false, Ordering::SeqCst);
        return;
    };
    let home = companion_home.to_path_buf();
    let script = script_path.to_path_buf();
    enable_per_monitor_dpi_v2();

    handle.spawn(async move {
        // Shut down any outdated daemon on 47891 if present
        let _ = crate::acp::daemon_client::shutdown_daemon_if_outdated().await;
        let listener = match TcpListener::bind(NATIVE_DAEMON_ADDR).await {
            Ok(l) => l,
            Err(_) => {
                // Retry once after brief wait in case old daemon was shutting down
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                match TcpListener::bind(NATIVE_DAEMON_ADDR).await {
                    Ok(l) => l,
                    Err(_) => {
                        DAEMON_RUNNING.store(false, Ordering::SeqCst);
                        return;
                    }
                }
            }
        };

        let state = Arc::new(DaemonState {
            token: generate_and_save_token(),
            script_path: script,
            companion_home: home,
            events: Mutex::new(VecDeque::new()),
            queue: Mutex::new(VecDeque::new()),
            confirm_tokens: Mutex::new(HashMap::new()),
            telemetry: Mutex::new(DaemonTelemetry::default()),
            ui_tx: spawn_ui_worker(),
            shutdown: Notify::new(),
        });
        record_event(&state, "daemon", &format!("started v{NATIVE_DAEMON_VERSION}")).await;

        loop {
            tokio::select! {
                _ = state.shutdown.notified() => break,
                accepted = listener.accept() => {
                    if let Ok((stream, _)) = accepted {
                        let st = Arc::clone(&state);
                        tokio::spawn(async move {
                            handle_client(stream, st).await;
                        });
                    }
                }
            }
        }
        DAEMON_RUNNING.store(false, Ordering::SeqCst);
    });
}
