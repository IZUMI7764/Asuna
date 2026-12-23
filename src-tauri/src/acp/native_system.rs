//! 8.1–8.5 Native Win32/WinRT system commands replacing slow PowerShell spawns:
//! - `open`: `ShellExecuteW` (apps, folders, URLs in ~5–15ms)
//! - `media`: WinRT SMTC transport + `SendInput` media/volume VK codes
//! - `file`: `std::fs` (`list`, `mkdir`, `copy`, `move`, `rename`) + `SHFileOperationW` Recycle Bin delete
//! - `search`: bounded fast `std::fs` walker over user folders
//! - `capture-screen`: fast in-memory GDI/PrintWindow/WGC capture saved to `%TEMP%\asuna_screen.bmp`

use crate::acp::wgc_capture::{capture_region_bgra, CropRect};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// 8.1 Launch apps, folders, files, or URLs via `ShellExecuteW`.
#[cfg(windows)]
pub fn native_open(target: &str) -> Result<Value, String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("target is required for open".into());
    }
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> isize;
    }
    let op_w = to_wide_null("open");
    let target_w = to_wide_null(trimmed);
    let rc = unsafe {
        ShellExecuteW(
            0,
            op_w.as_ptr(),
            target_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1, // SW_SHOWNORMAL
        )
    };
    if rc > 32 {
        Ok(json!({
            "engine": "native-rust",
            "status": "opened",
            "target": trimmed,
            "code": rc
        }))
    } else {
        Err(format!("ShellExecuteW failed for '{trimmed}' (code {rc})"))
    }
}

#[cfg(not(windows))]
pub fn native_open(_target: &str) -> Result<Value, String> {
    Err("Unsupported platform".into())
}

#[cfg(windows)]
fn send_vk_tap(vk: u16, times: u32) -> Result<(), String> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
        _pad: [u8; 8],
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Input {
        input_type: u32,
        ki: KeybdInput,
    }
    #[link(name = "user32")]
    extern "system" {
        fn SendInput(count: u32, inputs: *const std::ffi::c_void, size: i32) -> u32;
    }
    let mut batch = Vec::with_capacity((times as usize) * 2);
    for _ in 0..times.clamp(1, 50) {
        batch.push(Input {
            input_type: 1,
            ki: KeybdInput { w_vk: vk, w_scan: 0, dw_flags: 0, time: 0, dw_extra_info: 0, _pad: [0u8; 8] },
        });
        batch.push(Input {
            input_type: 1,
            ki: KeybdInput { w_vk: vk, w_scan: 0, dw_flags: 0x0002, time: 0, dw_extra_info: 0, _pad: [0u8; 8] },
        });
    }
    let sent = unsafe {
        SendInput(
            batch.len() as u32,
            batch.as_ptr() as *const std::ffi::c_void,
            std::mem::size_of::<Input>() as i32,
        )
    };
    if sent == batch.len() as u32 {
        Ok(())
    } else {
        Err("SendInput media key blocked".into())
    }
}

/// 8.2b Native Core Audio (`IAudioEndpointVolume`) exact volume & mute (~2ms).
#[cfg(windows)]
fn with_endpoint_volume<F, R>(f: F) -> Result<R, String>
where
    F: FnOnce(&windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume) -> Result<R, String>,
{
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    };
    unsafe {
        // Safe to call if already initialized on this thread (returns S_FALSE)
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("CoCreateInstance(MMDeviceEnumerator): {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("GetDefaultAudioEndpoint: {e}"))?;
        let vol: IAudioEndpointVolume = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Activate(IAudioEndpointVolume): {e}"))?;
        f(&vol)
    }
}

#[cfg(windows)]
pub fn native_get_volume() -> Result<Value, String> {
    with_endpoint_volume(|vol| unsafe {
        let level = vol
            .GetMasterVolumeLevelScalar()
            .map_err(|e| format!("GetMasterVolumeLevelScalar: {e}"))?;
        let muted = vol
            .GetMute()
            .map(|b| b.as_bool())
            .unwrap_or(false);
        let pct = (level * 100.0).round().clamp(0.0, 100.0) as u32;
        Ok(json!({
            "engine": "native-rust",
            "method": "core-audio",
            "volume": pct,
            "muted": muted,
            "status": "ok"
        }))
    })
}

#[cfg(windows)]
pub fn native_set_volume(percent: u32) -> Result<Value, String> {
    let pct = percent.min(100);
    let scalar = (pct as f32) / 100.0;
    with_endpoint_volume(|vol| unsafe {
        vol.SetMasterVolumeLevelScalar(scalar, std::ptr::null())
            .map_err(|e| format!("SetMasterVolumeLevelScalar: {e}"))?;
        let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        Ok(json!({
            "engine": "native-rust",
            "method": "core-audio",
            "volume": pct,
            "muted": muted,
            "status": "ok"
        }))
    })
}

#[cfg(windows)]
pub fn native_set_mute(mute: bool) -> Result<Value, String> {
    with_endpoint_volume(|vol| unsafe {
        vol.SetMute(mute, std::ptr::null())
            .map_err(|e| format!("SetMute: {e}"))?;
        let level = vol.GetMasterVolumeLevelScalar().unwrap_or(0.0);
        let pct = (level * 100.0).round().clamp(0.0, 100.0) as u32;
        Ok(json!({
            "engine": "native-rust",
            "method": "core-audio",
            "volume": pct,
            "muted": mute,
            "status": "ok"
        }))
    })
}

#[cfg(not(windows))]
pub fn native_get_volume() -> Result<Value, String> {
    Err("Unsupported platform".into())
}

#[cfg(not(windows))]
pub fn native_set_volume(_percent: u32) -> Result<Value, String> {
    Err("Unsupported platform".into())
}

#[cfg(not(windows))]
pub fn native_set_mute(_mute: bool) -> Result<Value, String> {
    Err("Unsupported platform".into())
}

/// 8.2 Native media & volume control via WinRT SMTC (fallback to media VK codes).
#[cfg(windows)]
pub fn native_media(action: &str, amount: i64) -> Result<Value, String> {
    let act = action.trim().to_lowercase();
    match act.as_str() {
        "get-volume" | "volume-get" => return native_get_volume(),
        "set-volume" | "volume" => return native_set_volume(amount.clamp(0, 100) as u32),
        "mute-on" => return native_set_mute(true),
        "mute-off" | "unmute" => return native_set_mute(false),
        _ => {}
    }
    let smtc_try = |a: &str| -> Result<bool, String> {
        use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager;
        let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .map_err(|e| e.to_string())?
            .get()
            .map_err(|e| e.to_string())?;
        let sess = mgr.GetCurrentSession().map_err(|e| e.to_string())?;
        let ok = match a {
            "play" | "resume" => sess.TryPlayAsync().map_err(|e| e.to_string())?.get().unwrap_or(false),
            "pause" => sess.TryPauseAsync().map_err(|e| e.to_string())?.get().unwrap_or(false),
            "toggle" | "play-pause" | "playpause" => {
                sess.TryTogglePlayPauseAsync().map_err(|e| e.to_string())?.get().unwrap_or(false)
            }
            "next" | "skip" => sess.TrySkipNextAsync().map_err(|e| e.to_string())?.get().unwrap_or(false),
            "prev" | "previous" | "back" => {
                sess.TrySkipPreviousAsync().map_err(|e| e.to_string())?.get().unwrap_or(false)
            }
            "stop" => sess.TryStopAsync().map_err(|e| e.to_string())?.get().unwrap_or(false),
            _ => return Err("not_smtc".into()),
        };
        Ok(ok)
    };

    if matches!(
        act.as_str(),
        "play" | "resume" | "pause" | "toggle" | "play-pause" | "playpause" | "next" | "skip" | "prev" | "previous" | "back" | "stop"
    ) {
        if let Ok(true) = smtc_try(&act) {
            return Ok(json!({
                "engine": "native-rust",
                "method": "smtc",
                "action": act,
                "status": "ok"
            }));
        }
    }

    let steps = amount.unsigned_abs().clamp(1, 25) as u32;
    let (vk, count) = match act.as_str() {
        "play" | "resume" | "pause" | "toggle" | "play-pause" | "playpause" => (0xB3, 1),
        "next" | "skip" => (0xB0, 1),
        "prev" | "previous" | "back" => (0xB1, 1),
        "stop" => (0xB2, 1),
        "mute" | "unmute" | "toggle-mute" => (0xAD, 1),
        "vol-up" | "volume-up" | "up" => (0xAF, steps),
        "vol-down" | "volume-down" | "down" => (0xAE, steps),
        other => return Err(format!("Unsupported native media action '{other}'")),
    };
    send_vk_tap(vk, count)?;
    Ok(json!({
        "engine": "native-rust",
        "method": "media-vk",
        "action": act,
        "steps": count,
        "status": "ok"
    }))
}

#[cfg(not(windows))]
pub fn native_media(_action: &str, _amount: i64) -> Result<Value, String> {
    Err("Unsupported platform".into())
}

#[cfg(windows)]
fn delete_to_recycle_bin(path: &Path) -> Result<(), String> {
    #[repr(C)]
    struct ShFileOpStructW {
        hwnd: isize,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: isize,
        lpsz_progress_title: *const u16,
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(lp_file_op: *mut ShFileOpStructW) -> i32;
    }
    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;

    use std::os::windows::ffi::OsStrExt;
    let mut from_w: Vec<u16> = path.as_os_str().encode_wide().collect();
    from_w.push(0);
    from_w.push(0); // double-null terminated

    let mut op = ShFileOpStructW {
        hwnd: 0,
        w_func: FO_DELETE,
        p_from: from_w.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI,
        f_any_operations_aborted: 0,
        h_name_mappings: 0,
        lpsz_progress_title: std::ptr::null(),
    };
    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc == 0 && op.f_any_operations_aborted == 0 {
        Ok(())
    } else {
        Err(format!("SHFileOperationW recycle delete failed (code {rc})"))
    }
}

/// 8.3 Native file operations (`list`, `mkdir`, `copy`, `move`, `rename`, Recycle Bin `delete`).
pub fn native_file_op(action: &str, path: &str, dest: &str, permanent: bool) -> Result<Value, String> {
    let act = action.trim().to_lowercase();
    if path.trim().is_empty() {
        return Err("path/target is required for file command".into());
    }
    let src = PathBuf::from(path);
    match act.as_str() {
        "list" | "ls" => {
            let entries = std::fs::read_dir(&src).map_err(|e| e.to_string())?;
            let mut items = Vec::new();
            for entry in entries.flatten().take(250) {
                let meta = entry.metadata().ok();
                items.push(json!({
                    "name": entry.file_name().to_string_lossy(),
                    "path": entry.path().to_string_lossy(),
                    "isDir": meta.as_ref().map(|m| m.is_dir()).unwrap_or(false),
                    "size": meta.as_ref().map(|m| m.len()).unwrap_or(0),
                }));
            }
            Ok(json!({ "engine": "native-rust", "action": "list", "count": items.len(), "items": items }))
        }
        "mkdir" | "create-dir" => {
            std::fs::create_dir_all(&src).map_err(|e| e.to_string())?;
            Ok(json!({ "engine": "native-rust", "action": "mkdir", "path": src.to_string_lossy(), "status": "ok" }))
        }
        "copy" => {
            if dest.trim().is_empty() {
                return Err("destination is required for copy".into());
            }
            let dst = PathBuf::from(dest);
            if let Some(p) = dst.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            std::fs::copy(&src, &dst).map_err(|e| e.to_string())?;
            Ok(json!({ "engine": "native-rust", "action": "copy", "from": src.to_string_lossy(), "to": dst.to_string_lossy(), "status": "ok" }))
        }
        "move" | "rename" => {
            if dest.trim().is_empty() {
                return Err("destination is required for move/rename".into());
            }
            let dst = PathBuf::from(dest);
            if let Some(p) = dst.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            std::fs::rename(&src, &dst).map_err(|e| e.to_string())?;
            Ok(json!({ "engine": "native-rust", "action": act, "from": src.to_string_lossy(), "to": dst.to_string_lossy(), "status": "ok" }))
        }
        "delete" | "rm" => {
            if permanent {
                if src.is_dir() {
                    std::fs::remove_dir_all(&src).map_err(|e| e.to_string())?;
                } else {
                    std::fs::remove_file(&src).map_err(|e| e.to_string())?;
                }
                Ok(json!({ "engine": "native-rust", "action": "delete", "permanent": true, "path": src.to_string_lossy(), "status": "deleted" }))
            } else {
                #[cfg(windows)]
                {
                    delete_to_recycle_bin(&src)?;
                    Ok(json!({ "engine": "native-rust", "action": "delete", "recycleBin": true, "path": src.to_string_lossy(), "status": "recycled" }))
                }
                #[cfg(not(windows))]
                {
                    Err("Recycle Bin delete only supported on Windows".into())
                }
            }
        }
        other => Err(format!("Unsupported native file action '{other}'")),
    }
}

/// 8.4 Fast bounded file search across user home folders (or explicit `root`).
pub fn native_search_files(query: &str, root: Option<&str>, limit: usize) -> Result<Value, String> {
    use std::time::{Duration, Instant};
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Err("query is required for search".into());
    }
    let cap = if limit == 0 { 40 } else { limit.min(200) };
    let roots: Vec<PathBuf> = if let Some(r) = root.filter(|s| !s.trim().is_empty()) {
        vec![PathBuf::from(r)]
    } else if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        let base = PathBuf::from(home);
        ["Desktop", "Documents", "Downloads", "Pictures", "Music", "Videos"]
            .iter()
            .map(|d| base.join(d))
            .filter(|p| p.exists())
            .collect()
    } else {
        return Err("Could not determine user home directory".into());
    };

    let deadline = Instant::now() + Duration::from_millis(800);
    let mut stack: Vec<(PathBuf, usize)> = roots.into_iter().map(|r| (r, 0)).collect();
    let mut matches = Vec::new();
    let mut visited = 0usize;

    while let Some((dir, depth)) = stack.pop() {
        if matches.len() >= cap || visited >= 15_000 || Instant::now() >= deadline {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            let name = entry.file_name().to_string_lossy().into_owned();
            let lower = name.to_lowercase();
            let path = entry.path();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);

            if lower.contains(&needle) {
                let size = if is_dir {
                    0
                } else {
                    entry.metadata().map(|m| m.len()).unwrap_or(0)
                };
                matches.push(json!({
                    "name": name,
                    "path": path.to_string_lossy(),
                    "isDir": is_dir,
                    "size": size
                }));
                if matches.len() >= cap {
                    break;
                }
            }
            if is_dir
                && depth < 5
                && !matches!(
                    lower.as_str(),
                    "node_modules" | ".git" | "target" | "appdata" | "$recycle.bin" | "dist" | "build"
                )
            {
                stack.push((path, depth + 1));
            }
        }
    }

    Ok(json!({
        "engine": "native-rust",
        "query": query,
        "count": matches.len(),
        "visited": visited,
        "matches": matches
    }))
}

#[cfg(windows)]
fn encode_bgra_png(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapEncoder, BitmapPixelFormat, SoftwareBitmap,
    };
    use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let writer = DataWriter::new().map_err(|e| format!("DataWriter::new: {e}"))?;
    writer.WriteBytes(bgra).map_err(|e| format!("WriteBytes: {e}"))?;
    let buf = writer.DetachBuffer().map_err(|e| format!("DetachBuffer: {e}"))?;
    let bmp = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buf,
        BitmapPixelFormat::Bgra8,
        width as i32,
        height as i32,
        BitmapAlphaMode::Ignore,
    )
    .map_err(|e| format!("CreateCopyWithAlphaFromBuffer: {e}"))?;

    let stream = InMemoryRandomAccessStream::new()
        .map_err(|e| format!("InMemoryRandomAccessStream::new: {e}"))?;
    let enc_id = BitmapEncoder::PngEncoderId().map_err(|e| format!("PngEncoderId: {e}"))?;
    let encoder = BitmapEncoder::CreateAsync(enc_id, &stream)
        .map_err(|e| format!("BitmapEncoder::CreateAsync: {e}"))?
        .get()
        .map_err(|e| format!("BitmapEncoder::CreateAsync.get: {e}"))?;
    encoder
        .SetSoftwareBitmap(&bmp)
        .map_err(|e| format!("SetSoftwareBitmap: {e}"))?;
    encoder
        .FlushAsync()
        .map_err(|e| format!("FlushAsync: {e}"))?
        .get()
        .map_err(|e| format!("FlushAsync.get: {e}"))?;

    let size = stream.Size().map_err(|e| format!("stream.Size: {e}"))? as usize;
    stream.Seek(0).map_err(|e| format!("stream.Seek: {e}"))?;
    let reader = DataReader::CreateDataReader(&stream)
        .map_err(|e| format!("CreateDataReader: {e}"))?;
    reader
        .LoadAsync(size as u32)
        .map_err(|e| format!("LoadAsync: {e}"))?
        .get()
        .map_err(|e| format!("LoadAsync.get: {e}"))?;
    let mut out = vec![0u8; size];
    reader
        .ReadBytes(&mut out)
        .map_err(|e| format!("ReadBytes: {e}"))?;
    Ok(out)
}

/// 8.5 Fast native `capture-screen` using in-memory GDI BitBlt / PrintWindow / WGC.
/// Defaults to BMP (~5–10ms); pass `format: "png"` (or a `.png` path) to encode via WinRT `BitmapEncoder`.
#[cfg(windows)]
pub fn native_capture_screen(
    hwnd: isize,
    crop: Option<CropRect>,
    out_path: Option<&str>,
    format: Option<&str>,
) -> Result<Value, String> {
    let frame = capture_region_bgra(hwnd, crop)?;
    let path_is_png = out_path
        .map(|s| s.trim().to_lowercase().ends_with(".png"))
        .unwrap_or(false);
    let want_png = format
        .map(|f| f.trim().eq_ignore_ascii_case("png"))
        .unwrap_or(path_is_png);
    let default_name = if want_png {
        "asuna_screen.png"
    } else {
        "asuna_screen.bmp"
    };
    let dest = out_path
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(default_name));

    let bytes = if want_png {
        encode_bgra_png(frame.width, frame.height, &frame.data)?
    } else {
        let pixel_bytes = (frame.width as usize) * (frame.height as usize) * 4;
        let file_size = 54 + pixel_bytes;
        let mut out = Vec::with_capacity(file_size);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(file_size as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(frame.width as i32).to_le_bytes());
        out.extend_from_slice(&(-(frame.height as i32)).to_le_bytes()); // top-down
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&frame.data);
        out
    };
    let byte_len = bytes.len();
    std::fs::write(&dest, bytes).map_err(|e| e.to_string())?;
    Ok(json!({
        "engine": "native-rust",
        "method": frame.method,
        "format": if want_png { "png" } else { "bmp" },
        "bytes": byte_len,
        "path": dest.to_string_lossy(),
        "width": frame.width,
        "height": frame.height,
        "status": "saved"
    }))
}

#[cfg(not(windows))]
pub fn native_capture_screen(
    _hwnd: isize,
    _crop: Option<CropRect>,
    _out_path: Option<&str>,
    _format: Option<&str>,
) -> Result<Value, String> {
    Err("Unsupported platform".into())
}
