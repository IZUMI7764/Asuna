use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::AppState;

// 11.1 Per-App Behavior Profiles
#[derive(Debug, Clone, Serialize)]
pub struct AppBehaviorProfile {
    pub category: String, // "game" | "study" | "chat" | "browser" | "general"
    pub tone: String,
    pub overlay_scale: f32,
    pub allow_interruptions: bool,
    pub process: String,
    pub title: String,
}

pub fn classify_app_profile(process: &str, title: &str) -> AppBehaviorProfile {
    let p = process.to_lowercase();
    let t = title.to_lowercase();

    let (category, tone, overlay_scale, allow_interruptions) =
        if p.contains("genshin")
            || p.contains("hoyoplay")
            || p.contains("hyp")
            || p.contains("steam")
            || p.contains("valorant")
            || p.contains("minecraft")
        {
            ("game", "quiet_supportive", 0.72, false)
        } else if p.contains("code")
            || p.contains("notepad")
            || p.contains("notion")
            || p.contains("obsidian")
            || p.contains("word")
            || t.contains("docs")
        {
            ("study", "focused_calm", 0.85, false)
        } else if p.contains("discord")
            || p.contains("whatsapp")
            || p.contains("telegram")
            || t.contains("instagram")
            || t.contains("messenger")
        {
            ("chat", "playful_warm", 0.95, true)
        } else if p.contains("brave") || p.contains("chrome") || p.contains("msedge") || p.contains("firefox") {
            ("browser", "casual", 0.92, true)
        } else {
            ("general", "warm", 1.0, true)
        };

    AppBehaviorProfile {
        category: category.to_string(),
        tone: tone.to_string(),
        overlay_scale,
        allow_interruptions,
        process: process.to_string(),
        title: title.to_string(),
    }
}

#[tauri::command]
pub fn context_active_profile() -> Result<AppBehaviorProfile, String> {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn GetForegroundWindow() -> isize;
            fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
            fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        }
        let (proc_name, win_title) = unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd == 0 {
                (String::new(), String::new())
            } else {
                let mut buf = [0u16; 256];
                let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
                let title = if len > 0 {
                    String::from_utf16_lossy(&buf[..len as usize])
                } else {
                    String::new()
                };
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                let pname = if pid > 0 {
                    native_process_name(pid)
                } else {
                    String::new()
                };
                (pname, title)
            }
        };
        return Ok(classify_app_profile(&proc_name, &win_title));
    }
    #[cfg(not(windows))]
    {
        Ok(classify_app_profile("", ""))
    }
}

#[cfg(windows)]
fn native_process_name(pid: u32) -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(h: isize, flags: u32, name: *mut u16, size: *mut u32) -> i32;
        fn CloseHandle(h: isize) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle == 0 {
            return String::new();
        }
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
        let _ = CloseHandle(handle);
        if ok != 0 && len > 0 {
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            return std::path::Path::new(&full)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        String::new()
    }
}

#[cfg(windows)]
fn native_read_clipboard_text() -> Option<String> {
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
        let mut out = None;
        let hdata = GetClipboardData(CF_UNICODETEXT);
        if hdata != 0 {
            let ptr = GlobalLock(hdata);
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 8192 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                out = Some(String::from_utf16_lossy(slice));
                let _ = GlobalUnlock(hdata);
            }
        }
        let _ = CloseClipboard();
        out
    }
}

fn luhn_check(digits: &str) -> bool {
    let mut sum = 0u32;
    let mut double = false;
    for ch in digits.chars().rev() {
        let Some(mut d) = ch.to_digit(10) else {
            return false;
        };
        if double {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
        double = !double;
    }
    sum % 10 == 0
}

fn contains_sensitive_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    let secret_markers = [
        "sk-",
        "sk_live_",
        "sk_test_",
        "ghp_",
        "gho_",
        "github_pat_",
        "aiza",
        "akia",
        "xoxb-",
        "xoxp-",
        "bearer ",
        "api_key",
        "apikey",
        "access_token",
        "client_secret",
        "password=",
        "passwd",
        "secret=",
        "private key",
        "begin rsa",
        "begin openssh",
        "eyj",
    ];
    if secret_markers.iter().any(|s| lower.contains(s)) {
        return true;
    }
    // 3.5b Regex checks for OTPs, .env/KEY=VALUE secrets, and Luhn-valid credit card numbers
    if let Ok(re_otp) = regex::Regex::new(r"(?i)\b(?:otp|code|pin|passcode|verification)\D{0,10}\d{4,8}\b") {
        if re_otp.is_match(text) {
            return true;
        }
    }
    if let Ok(re_env) = regex::Regex::new(r"(?i)(?:api_key|token|secret|password|passwd|auth|db_pass|private_key)\s*[:=]\s*\S{6,}") {
        if re_env.is_match(text) {
            return true;
        }
    }
    if let Ok(re_cc) = regex::Regex::new(r"\b(?:\d[ -]*?){13,19}\b") {
        for m in re_cc.find_iter(text) {
            let digits: String = m.as_str().chars().filter(|c| c.is_ascii_digit()).collect();
            if (13..=19).contains(&digits.len()) && luhn_check(&digits) {
                return true;
            }
        }
    }
    false
}

// 11.2 Media Awareness
#[derive(Debug, Clone, Serialize)]
pub struct NowPlayingInfo {
    pub active: bool,
    pub source: String,
    pub title: String,
}

#[tauri::command]
pub fn context_now_playing() -> Result<NowPlayingInfo, String> {
    #[cfg(windows)]
    {
        // 1. Query Windows SMTC (GlobalSystemMediaTransportControlsSessionManager) first, fall back to window titles
        let script = r#"
try {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType=WindowsRuntime] | Out-Null
    $asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 })[0]
    function Await-Op($op, [Type]$t) {
        $task = $asTask.MakeGenericMethod($t).Invoke($null, @($op))
        $task.Wait()
        $task.Result
    }
    $mgr = Await-Op ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])
    $sess = $mgr.GetCurrentSession()
    if ($null -ne $sess) {
        $props = Await-Op ($sess.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties])
        $src = [string]$sess.SourceAppUserModelId
        $title = [string]$props.Title
        $artist = [string]$props.Artist
        if (-not [string]::IsNullOrWhiteSpace($title)) {
            $display = if (-not [string]::IsNullOrWhiteSpace($artist)) { "$artist - $title" } else { $title }
            "$src|||$display"
            exit 0
        }
    }
} catch { }
$hits = Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and $_.MainWindowTitle } | Where-Object {
    $_.ProcessName -match 'spotify|vlc|wmplayer' -or $_.MainWindowTitle -match 'YouTube Music|Spotify| - YouTube'
} | Select-Object -First 1
if ($hits) { "$($hits.ProcessName)|||$($hits.MainWindowTitle)" }
"#;
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            return Ok(NowPlayingInfo {
                active: false,
                source: String::new(),
                title: String::new(),
            });
        }
        let mut parts = text.splitn(2, "|||");
        let source = parts.next().unwrap_or("").to_string();
        let title = parts.next().unwrap_or("").to_string();
        return Ok(NowPlayingInfo {
            active: true,
            source,
            title,
        });
    }
    #[cfg(not(windows))]
    {
        Ok(NowPlayingInfo {
            active: false,
            source: String::new(),
            title: String::new(),
        })
    }
}

// 11.3 Scene Understanding (on-request only — zero background snooping)
#[tauri::command]
pub async fn context_describe_scene(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    #[cfg(windows)]
    {
        // 3.1b Prefer warm native HTTP daemon first; fall back to PowerShell if unreachable
        let payload = serde_json::json!({
            "command": "screen-read",
            "limit": 30
        });
        if let Ok(body) = crate::acp::daemon_client::call_daemon_act(&payload).await {
            return Ok(body.trim().to_string());
        }
        let script = crate::acp::run::companion_home_dir(&state.data_dir)
            .join("tools")
            .join("win-control.ps1");
        if !script.exists() {
            return Err("win-control.ps1 not found".into());
        }
        use tokio::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let out = Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                &script.to_string_lossy(),
                "screen-read",
                "-Limit",
                "30",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .await
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = state;
        Err("Scene reading is only supported on Windows.".into())
    }
}

// 11.4 Notification Triage
#[tauri::command]
pub fn context_notification_digest(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    let auto_logs = crate::acp::auto_reply::get_status().logs;
    let habits = crate::acp::habits::load_habits(&state.data_dir);
    let mut lines = Vec::new();
    if !auto_logs.is_empty() {
        lines.push(format!("Recent auto-handled messages: {}", auto_logs.len()));
        for l in auto_logs.iter().take(4) {
            lines.push(format!("- [{}] {}: {}", l.platform, l.target, l.action));
        }
    }
    if !habits.reflection_topics.is_empty() {
        lines.push("Pending follow-ups:".to_string());
        for t in habits.reflection_topics.iter().take(3) {
            lines.push(format!("- {t}"));
        }
    }
    if lines.is_empty() {
        Ok("All quiet — no missed notifications or pending follow-ups.".to_string())
    } else {
        Ok(lines.join("\n"))
    }
}

// 11.5 File & Clipboard Context (on-request only, redacts sensitive strings)
#[tauri::command]
pub fn context_clipboard_safe() -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        // 3.5b Native Win32 clipboard read + regex/Luhn secret redaction
        let text = native_read_clipboard_text().unwrap_or_default().trim().to_string();
        if text.is_empty() {
            return Ok(None);
        }
        if contains_sensitive_secret(&text) {
            return Ok(Some("[Redacted: clipboard appears to contain sensitive credentials]".into()));
        }
        let capped: String = text.chars().take(500).collect();
        return Ok(Some(capped));
    }
    #[cfg(not(windows))]
    {
        Ok(None)
    }
}

// 11.6 Schedule Awareness (.ics import & storage)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleEvent {
    pub summary: String,
    pub start: String,
    pub end: String,
}

fn schedule_path(data_dir: &Path) -> PathBuf {
    data_dir.join("schedule.json")
}

#[tauri::command]
pub fn context_schedule_list(state: State<'_, Arc<AppState>>) -> Result<Vec<ScheduleEvent>, String> {
    let raw = std::fs::read_to_string(schedule_path(&state.data_dir)).unwrap_or_default();
    Ok(serde_json::from_str(&raw).unwrap_or_default())
}

#[tauri::command]
pub fn context_schedule_import_ics(
    state: State<'_, Arc<AppState>>,
    ics_text: String,
) -> Result<usize, String> {
    let mut events = Vec::new();
    let mut summary = String::new();
    let mut start = String::new();
    let mut end = String::new();
    let mut in_event = false;

    for line in ics_text.lines() {
        let l = line.trim();
        if l == "BEGIN:VEVENT" {
            in_event = true;
            summary.clear();
            start.clear();
            end.clear();
        } else if l == "END:VEVENT" && in_event {
            in_event = false;
            if !summary.is_empty() {
                events.push(ScheduleEvent {
                    summary: summary.clone(),
                    start: start.clone(),
                    end: end.clone(),
                });
            }
        } else if in_event {
            if let Some(rest) = l.strip_prefix("SUMMARY:") {
                summary = rest.trim().to_string();
            } else if l.starts_with("DTSTART") {
                if let Some((_, val)) = l.split_once(':') {
                    start = val.trim().to_string();
                }
            } else if l.starts_with("DTEND") {
                if let Some((_, val)) = l.split_once(':') {
                    end = val.trim().to_string();
                }
            }
        }
    }

    let count = events.len();
    std::fs::create_dir_all(&state.data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&events).map_err(|e| e.to_string())?;
    std::fs::write(schedule_path(&state.data_dir), json).map_err(|e| e.to_string())?;
    Ok(count)
}
