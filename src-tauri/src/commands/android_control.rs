use crate::AppState;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AndroidControlConfig {
    pub controls_enabled: bool,
    pub root_enabled: bool,
    pub root_granted: bool,
}

impl Default for AndroidControlConfig {
    fn default() -> Self {
        Self {
            controls_enabled: true,
            root_enabled: false,
            root_granted: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RootStatus {
    pub available: bool,
    pub granted: bool,
    pub root_enabled: bool,
    pub controls_enabled: bool,
    pub su_path: Option<String>,
    pub method: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellResult {
    pub ok: bool,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub used_root: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroidDeviceInfo {
    pub model: String,
    pub android_version: String,
    pub battery_percent: Option<i32>,
    pub battery_charging: Option<bool>,
    pub screen_size: Option<String>,
    pub foreground_app: Option<String>,
    pub root_available: bool,
    pub root_enabled: bool,
}

fn config_path(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("android_control.json")
}

pub(crate) fn load_config(data_dir: &Path) -> AndroidControlConfig {
    let path = config_path(data_dir);
    let Ok(raw) = std::fs::read_to_string(path) else {
        return AndroidControlConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub(crate) fn save_config(data_dir: &Path, cfg: &AndroidControlConfig) -> Result<(), String> {
    let path = config_path(data_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

fn android_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[android:([^\]]+)\]").expect("invalid android regex"))
}

pub(crate) fn strip_android_tags(text: &str) -> String {
    android_tag_re().replace_all(text, "").to_string()
}

fn is_dangerous_shell_command(cmd: &str) -> bool {
    let lower = cmd.to_ascii_lowercase();
    let blocked = [
        "rm -rf /",
        "rm -rf /*",
        "rm -rf /data",
        "mkfs",
        "wipe data",
        "fastboot",
        "dd if=",
        "format /",
        "> /dev/block",
        "reboot bootloader",
        "reboot recovery",
        "recovery --wipe_data",
        "pm clear",
        "pm disable",
        "chmod -r 777",
        "chown -r",
        "mount -o rw",
        "insmod",
        "setprop persist.",
    ];
    blocked.iter().any(|b| lower.contains(b))
}

#[allow(dead_code)]
fn is_blocked_privacy_package(pkg: &str) -> bool {
    let lower = pkg.trim().to_ascii_lowercase();
    let fragments = [
        "bank", "upi", "paytm", "phonepe", "gpay", "tez", "bhim", "paypal",
        "stripe", "revolut", "robinhood", "coinbase", "binance", "zerodha",
        "groww", "cred", "bitwarden", "1password", "keepass", "lastpass",
        "dashlane", "authenticator", "authy", "duo", "yubico",
        "com.android.settings.password",
    ];
    fragments.iter().any(|f| lower.contains(f))
}

#[cfg(target_os = "android")]
fn detect_su_path() -> Option<String> {
    for candidate in [
        "/system/bin/su",
        "/system/xbin/su",
        "/sbin/su",
        "/vendor/bin/su",
        "/debug_ramdisk/su",
    ] {
        if std::path::Path::new(candidate).exists() {
            return Some(candidate.to_string());
        }
    }
    if let Ok(out) = std::process::Command::new("sh")
        .arg("-c")
        .arg("which su 2>/dev/null")
        .output()
    {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !p.is_empty() {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(not(target_os = "android"))]
fn detect_su_path() -> Option<String> {
    None
}

#[cfg(target_os = "android")]
fn run_cmd(cmd: &str, use_root: bool) -> ShellResult {
    use std::process::Command;

    if is_dangerous_shell_command(cmd) {
        return ShellResult {
            ok: false,
            exit_code: -1,
            stdout: String::new(),
            stderr: "Blocked potentially destructive command for device safety.".to_string(),
            used_root: false,
        };
    }

    let su_path = if use_root { detect_su_path() } else { None };
    let actual_root = su_path.is_some();

    let output = if let Some(su) = su_path {
        Command::new(su).arg("-c").arg(cmd).output()
    } else {
        Command::new("sh").arg("-c").arg(cmd).output()
    };

    match output {
        Ok(out) => ShellResult {
            ok: out.status.success(),
            exit_code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).trim().to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
            used_root: actual_root,
        },
        Err(e) => ShellResult {
            ok: false,
            exit_code: -1,
            stdout: String::new(),
            stderr: format!("Failed to execute command: {e}"),
            used_root: actual_root,
        },
    }
}

#[cfg(not(target_os = "android"))]
fn run_cmd(cmd: &str, _use_root: bool) -> ShellResult {
    let _ = cmd;
    ShellResult {
        ok: false,
        exit_code: -1,
        stdout: String::new(),
        stderr: "Android phone controls are only available on Android devices.".to_string(),
        used_root: false,
    }
}

fn check_root_impl(data_dir: &Path) -> RootStatus {
    let cfg = load_config(data_dir);
    let su_path = detect_su_path();
    let available = su_path.is_some();

    let method = if available {
        "su".to_string()
    } else {
        "none".to_string()
    };

    let message = if !available {
        "No root binary detected. Standard Android controls are still available.".to_string()
    } else if cfg.root_granted && cfg.root_enabled {
        "Root access granted and enabled for full phone control.".to_string()
    } else if cfg.root_granted {
        "Root access was granted, currently toggled off.".to_string()
    } else {
        "Root detected! Tap Request Root Access to allow full phone control.".to_string()
    };

    RootStatus {
        available,
        granted: cfg.root_granted && available,
        root_enabled: cfg.root_enabled && cfg.root_granted && available,
        controls_enabled: cfg.controls_enabled,
        su_path,
        method,
        message,
    }
}

#[tauri::command]
pub fn android_check_root(state: State<'_, Arc<AppState>>) -> Result<RootStatus, String> {
    Ok(check_root_impl(&state.data_dir))
}

#[tauri::command]
pub async fn android_request_root(state: State<'_, Arc<AppState>>) -> Result<RootStatus, String> {
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || {
        let mut cfg = load_config(&data_dir);
        let Some(su_path) = detect_su_path() else {
            cfg.root_granted = false;
            cfg.root_enabled = false;
            let _ = save_config(&data_dir, &cfg);
            return Ok(RootStatus {
                available: false,
                granted: false,
                root_enabled: false,
                controls_enabled: cfg.controls_enabled,
                su_path: None,
                method: "none".to_string(),
                message: "No root (su) binary found on this device.".to_string(),
            });
        };

        let res = run_cmd("id", true);
        let granted = res.ok && res.stdout.contains("uid=0");
        cfg.root_granted = granted;
        cfg.root_enabled = granted;
        save_config(&data_dir, &cfg)?;

        Ok(RootStatus {
            available: true,
            granted,
            root_enabled: granted,
            controls_enabled: cfg.controls_enabled,
            su_path: Some(su_path),
            method: "su".to_string(),
            message: if granted {
                "Root granted! Asuna now has full phone control.".to_string()
            } else {
                let err = if res.stderr.is_empty() {
                    "Superuser prompt was denied or timed out.".to_string()
                } else {
                    res.stderr
                };
                format!("Root not granted: {err}")
            },
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn android_set_root_enabled(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<RootStatus, String> {
    let mut cfg = load_config(&state.data_dir);
    let available = detect_su_path().is_some();
    if enabled && !available {
        return Err("No root binary detected on this device.".to_string());
    }
    if enabled && !cfg.root_granted {
        return Err("Tap Request Root Access first to grant permission.".to_string());
    }
    cfg.root_enabled = enabled;
    save_config(&state.data_dir, &cfg)?;
    Ok(check_root_impl(&state.data_dir))
}

#[tauri::command]
pub fn android_set_controls_enabled(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<RootStatus, String> {
    let mut cfg = load_config(&state.data_dir);
    cfg.controls_enabled = enabled;
    save_config(&state.data_dir, &cfg)?;
    Ok(check_root_impl(&state.data_dir))
}

#[tauri::command]
pub async fn android_shell(
    state: State<'_, Arc<AppState>>,
    command: String,
    use_root: bool,
) -> Result<ShellResult, String> {
    let cfg = load_config(&state.data_dir);
    if !cfg.controls_enabled {
        return Err("Phone controls are disabled in Settings.".to_string());
    }
    let want_root = use_root && cfg.root_enabled && cfg.root_granted;
    if use_root && !want_root {
        return Err("Root control is not enabled. Grant and enable root in Settings → Phone Controls.".to_string());
    }
    tokio::task::spawn_blocking(move || run_cmd(&command, want_root))
        .await
        .map_err(|e| e.to_string())
}

fn sanitize_single_quoted(s: &str) -> String {
    s.replace('\'', "'\\''")
}

pub(crate) fn open_url_pub(data_dir: &Path, url: &str) -> ShellResult {
    open_url_impl(data_dir, url)
}

fn open_url_impl(data_dir: &Path, url: &str) -> ShellResult {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return ShellResult {
            ok: false,
            exit_code: -1,
            stdout: String::new(),
            stderr: "URL is empty.".to_string(),
            used_root: false,
        };
    }
    let safe_url = if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("tel:")
        || trimmed.starts_with("mailto:")
        || trimmed.starts_with("geo:")
    {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let cfg = load_config(data_dir);
    let use_root = cfg.root_enabled && cfg.root_granted;
    let q = sanitize_single_quoted(&safe_url);
    run_cmd(
        &format!("am start -a android.intent.action.VIEW -d '{q}'"),
        use_root,
    )
}

fn resolve_known_app_package(target: &str) -> Option<&'static str> {
    match target.trim().to_ascii_lowercase().as_str() {
        "youtube" | "yt" => Some("com.google.android.youtube"),
        "chrome" | "browser" => Some("com.android.chrome"),
        "spotify" => Some("com.spotify.music"),
        "instagram" | "ig" => Some("com.instagram.android"),
        "whatsapp" => Some("com.whatsapp"),
        "discord" => Some("com.discord"),
        "telegram" => Some("org.telegram.messenger"),
        "settings" => Some("com.android.settings"),
        "camera" => Some("com.android.camera"),
        "maps" | "google maps" => Some("com.google.android.apps.maps"),
        "gmail" => Some("com.google.android.gm"),
        "clock" | "alarm" => Some("com.google.android.deskclock"),
        "calculator" => Some("com.google.android.calculator"),
        _ => None,
    }
}

fn open_app_impl(data_dir: &Path, target: &str) -> ShellResult {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return ShellResult {
            ok: false,
            exit_code: -1,
            stdout: String::new(),
            stderr: "App name or package is empty.".to_string(),
            used_root: false,
        };
    }
    let pkg = resolve_known_app_package(trimmed)
        .map(str::to_string)
        .unwrap_or_else(|| trimmed.to_string());
    let cfg = load_config(data_dir);
    let use_root = cfg.root_enabled && cfg.root_granted;
    let q = sanitize_single_quoted(&pkg);
    // Prefer `am start` over `monkey` (non-root `monkey` fails with "Unable to connect to window manager")
    let am_res = run_cmd(
        &format!("am start -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -p '{q}'"),
        use_root,
    );
    if am_res.ok {
        return am_res;
    }
    let deep_link = match pkg.as_str() {
        "com.google.android.youtube" => Some("https://www.youtube.com"),
        "com.spotify.music" => Some("spotify://"),
        "com.instagram.android" => Some("https://www.instagram.com"),
        "com.whatsapp" => Some("whatsapp://"),
        _ => None,
    };
    if let Some(url) = deep_link {
        let uq = sanitize_single_quoted(url);
        let url_res = run_cmd(&format!("am start -a android.intent.action.VIEW -d '{uq}'"), use_root);
        if url_res.ok {
            return url_res;
        }
    }
    if use_root {
        let monkey_res = run_cmd(
            &format!("monkey -p '{q}' -c android.intent.category.LAUNCHER 1"),
            true,
        );
        if monkey_res.ok {
            return monkey_res;
        }
    }
    ShellResult {
        ok: false,
        exit_code: am_res.exit_code,
        stdout: String::new(),
        stderr: if use_root {
            am_res.stderr
        } else {
            format!("Could not launch {pkg} without root. Enable Root Power Mode in Settings → Phone.")
        },
        used_root: use_root,
    }
}

fn media_action_keycode(action: &str) -> Option<i32> {
    match action.trim().to_ascii_lowercase().as_str() {
        "play_pause" | "playpause" | "toggle" | "play" | "pause" | "resume" => Some(85),
        "next" | "skip" | "next_track" | "next_song" | "change_track" | "change_song" | "skip_song" => Some(87),
        "prev" | "previous" | "previous_track" | "prev_song" | "last_song" | "last_track" => Some(88),
        "stop" => Some(86),
        "vol_up" | "volume_up" | "louder" => Some(24),
        "vol_down" | "volume_down" | "quieter" => Some(25),
        "mute" => Some(164),
        "home" => Some(3),
        "back" => Some(4),
        "recents" | "overview" => Some(187),
        "power" => Some(26),
        "wake" => Some(224),
        _ => None,
    }
}

fn media_impl(data_dir: &Path, action: &str) -> ShellResult {
    let Some(code) = media_action_keycode(action) else {
        return ShellResult {
            ok: false,
            exit_code: -1,
            stdout: String::new(),
            stderr: format!("Unknown media/nav action: {action}"),
            used_root: false,
        };
    };
    let cfg = load_config(data_dir);
    let use_root = cfg.root_enabled && cfg.root_granted;
    run_cmd(&format!("input keyevent {code}"), use_root)
}

fn device_info_impl(data_dir: &Path) -> AndroidDeviceInfo {
    let cfg = load_config(data_dir);
    let root_available = detect_su_path().is_some();
    let use_root = cfg.root_enabled && cfg.root_granted && root_available;

    let model = run_cmd("getprop ro.product.model", false).stdout;
    let android_version = run_cmd("getprop ro.build.version.release", false).stdout;

    let battery_raw = run_cmd(
        "cat /sys/class/power_supply/battery/capacity 2>/dev/null || true",
        use_root,
    )
    .stdout;
    let mut battery_percent = battery_raw.trim().parse::<i32>().ok();
    let mut battery_charging = None;

    if battery_percent.is_none() || use_root {
        let dump = run_cmd("dumpsys battery 2>/dev/null | head -n 30", use_root).stdout;
        for line in dump.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("level:") {
                battery_percent = rest.trim().parse::<i32>().ok();
            } else if let Some(rest) = trimmed.strip_prefix("status:") {
                battery_charging = Some(rest.trim() == "2" || rest.trim() == "5");
            }
        }
    }

    let screen_raw = run_cmd("wm size 2>/dev/null || true", use_root).stdout;
    let screen_size = screen_raw
        .lines()
        .last()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let foreground_app = if use_root {
        let out = run_cmd(
            "dumpsys activity activities 2>/dev/null | grep -E 'mResumedActivity|topResumedActivity' | head -n 1",
            true,
        )
        .stdout;
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    } else {
        None
    };

    AndroidDeviceInfo {
        model: if model.is_empty() {
            "Android Device".to_string()
        } else {
            model
        },
        android_version: if android_version.is_empty() {
            "unknown".to_string()
        } else {
            android_version
        },
        battery_percent,
        battery_charging,
        screen_size,
        foreground_app,
        root_available,
        root_enabled: use_root,
    }
}

#[tauri::command]
pub async fn android_open_url(
    state: State<'_, Arc<AppState>>,
    url: String,
) -> Result<ShellResult, String> {
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || open_url_impl(&data_dir, &url))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn android_open_app(
    state: State<'_, Arc<AppState>>,
    target: String,
) -> Result<ShellResult, String> {
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || open_app_impl(&data_dir, &target))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn android_media(
    state: State<'_, Arc<AppState>>,
    action: String,
) -> Result<ShellResult, String> {
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || media_impl(&data_dir, &action))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn android_tap(
    state: State<'_, Arc<AppState>>,
    x: i32,
    y: i32,
) -> Result<ShellResult, String> {
    let cfg = load_config(&state.data_dir);
    let use_root = cfg.root_enabled && cfg.root_granted;
    tokio::task::spawn_blocking(move || run_cmd(&format!("input tap {x} {y}"), use_root))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn android_swipe(
    state: State<'_, Arc<AppState>>,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    duration_ms: Option<i32>,
) -> Result<ShellResult, String> {
    let cfg = load_config(&state.data_dir);
    let use_root = cfg.root_enabled && cfg.root_granted;
    let ms = duration_ms.unwrap_or(300).clamp(50, 5000);
    tokio::task::spawn_blocking(move || {
        run_cmd(&format!("input swipe {x1} {y1} {x2} {y2} {ms}"), use_root)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn android_type(
    state: State<'_, Arc<AppState>>,
    text: String,
) -> Result<ShellResult, String> {
    let cfg = load_config(&state.data_dir);
    let use_root = cfg.root_enabled && cfg.root_granted;
    let encoded = text.replace(' ', "%s");
    let q = sanitize_single_quoted(&encoded);
    tokio::task::spawn_blocking(move || run_cmd(&format!("input text '{q}'"), use_root))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn android_key(
    state: State<'_, Arc<AppState>>,
    keycode: i32,
) -> Result<ShellResult, String> {
    let cfg = load_config(&state.data_dir);
    let use_root = cfg.root_enabled && cfg.root_granted;
    tokio::task::spawn_blocking(move || run_cmd(&format!("input keyevent {keycode}"), use_root))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn android_screenshot(state: State<'_, Arc<AppState>>) -> Result<ShellResult, String> {
    let data_dir = state.data_dir.clone();
    let cfg = load_config(&data_dir);
    let use_root = cfg.root_enabled && cfg.root_granted;
    tokio::task::spawn_blocking(move || {
        let uploads = data_dir.join("uploads");
        let _ = std::fs::create_dir_all(&uploads);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let target = uploads.join(format!("android_screen_{stamp}.png"));
        let q = sanitize_single_quoted(&target.to_string_lossy());
        let mut res = run_cmd(&format!("screencap -p '{q}'"), use_root);
        if res.ok && res.stdout.is_empty() {
            res.stdout = target.to_string_lossy().to_string();
        }
        res
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn android_device_info(
    state: State<'_, Arc<AppState>>,
) -> Result<AndroidDeviceInfo, String> {
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || device_info_impl(&data_dir))
        .await
        .map_err(|e| e.to_string())
}

/// Format concise system-prompt instructions for Android phone control + optional root.
pub(crate) fn format_android_context(data_dir: &Path) -> String {
    let status = check_root_impl(data_dir);
    if !status.controls_enabled {
        return String::new();
    }

    let root_line = if status.root_enabled {
        "Root access is ENABLED and granted — you have full control over this Android phone (tap, swipe, type, screenshots, media, apps, and safe shell commands)."
    } else if status.available {
        "Root (su) is DETECTED on this phone, but NOT enabled yet. If the user asks for something that needs root (tapping/swiping UI, system tweaks, screenshots, shell commands), warmly ask them to open Settings → Phone Controls and tap \"Request Root Access\"."
    } else {
        "Root is not detected. Standard controls (opening apps/URLs, reading basic device info) are available."
    };

    format!(
        "## Android Phone Controls\n\
         You are running natively inside the Asuna Android app.\n\
         {root_line}\n\
         When the user explicitly asks you to perform a phone action, include hidden action tag(s) in your reply (they are automatically stripped from chat bubbles and voice):\n\
         - `[android:open_url=https://...]`\n\
         - `[android:search=query]` (web search in browser)\n\
         - `[android:youtube_search=query]` (search YouTube)\n\
         - `[android:play_song=title artist]` (search YouTube Music)\n\
         - `[android:open_app=youtube]` (or any app package name)\n\
         - `[android:media=play_pause|next|prev|vol_up|vol_down|mute|home|back|recents]`\n\
         - `[android:device_info]`\n\
         - `[android:tap=X,Y]` (root)\n\
         - `[android:swipe=X1,Y1,X2,Y2,MS]` (root)\n\
         - `[android:type=text here]` (root)\n\
         - `[android:key=KEYCODE]` (root)\n\
         - `[android:screenshot]` (root)\n\
         - `[android:shell=command]` (root only; never run destructive wipes)\n\
         Only emit action tags when the user asks you to control the phone."
    )
}

/// Parse and execute `[android:...]` tags from the full LLM reply, emitting tool pill events.
pub(crate) fn execute_android_actions_from_reply(
    app: &AppHandle,
    data_dir: &Path,
    request_id: &str,
    raw_reply: &str,
) {
    let cfg = load_config(data_dir);
    if !cfg.controls_enabled {
        return;
    }
    let use_root = cfg.root_enabled && cfg.root_granted;

    for (idx, cap) in android_tag_re().captures_iter(raw_reply).enumerate() {
        let body = cap[1].trim();
        let (action, arg) = match body.split_once('=') {
            Some((k, v)) => (k.trim().to_ascii_lowercase(), v.trim().to_string()),
            None => (body.to_ascii_lowercase(), String::new()),
        };

        let tool_call_id = format!("android-{request_id}-{idx}");
        let tool_name = format!("android_{action}");
        let _ = app.emit(
            "chat:tool-call-start",
            serde_json::json!({
                "request_id": request_id,
                "tool_call_id": tool_call_id,
                "tool_name": tool_name,
                "arguments": { "arg": arg },
            }),
        );

        let (success, result_text) = match action.as_str() {
            "open_url" => {
                let r = open_url_impl(data_dir, &arg);
                (r.ok, if r.ok { format!("Opened {arg}") } else { r.stderr })
            }
            "search" | "web_search" | "google" => {
                let encoded = percent_encoding::utf8_percent_encode(
                    &arg,
                    percent_encoding::NON_ALPHANUMERIC,
                )
                .to_string();
                let url = format!("https://www.google.com/search?q={encoded}");
                let r = open_url_impl(data_dir, &url);
                (r.ok, if r.ok { format!("Searching: {arg}") } else { r.stderr })
            }
            "youtube_search" | "yt_search" => {
                let encoded = percent_encoding::utf8_percent_encode(
                    &arg,
                    percent_encoding::NON_ALPHANUMERIC,
                )
                .to_string();
                let url = format!("https://www.youtube.com/results?search_query={encoded}");
                let r = open_url_impl(data_dir, &url);
                (r.ok, if r.ok { format!("Searching YouTube: {arg}") } else { r.stderr })
            }
            "play_song" | "music_search" => {
                let encoded = percent_encoding::utf8_percent_encode(
                    &arg,
                    percent_encoding::NON_ALPHANUMERIC,
                )
                .to_string();
                let url = format!("https://music.youtube.com/search?q={encoded}");
                let r = open_url_impl(data_dir, &url);
                (r.ok, if r.ok { format!("Playing: {arg}") } else { r.stderr })
            }
            "open_app" => {
                let r = open_app_impl(data_dir, &arg);
                (r.ok, if r.ok { format!("Launched {arg}") } else { r.stderr })
            }
            "media" => {
                let r = media_impl(data_dir, &arg);
                (r.ok, if r.ok { format!("Sent media action: {arg}") } else { r.stderr })
            }
            "device_info" => {
                let info = device_info_impl(data_dir);
                let txt = format!(
                    "{} (Android {}), battery: {}%, screen: {}",
                    info.model,
                    info.android_version,
                    info.battery_percent
                        .map(|b| b.to_string())
                        .unwrap_or_else(|| "?".to_string()),
                    info.screen_size.unwrap_or_else(|| "unknown".to_string())
                );
                (true, txt)
            }
            "tap" => {
                let parts: Vec<i32> = arg.split(',').filter_map(|p| p.trim().parse().ok()).collect();
                if parts.len() == 2 {
                    let r = run_cmd(&format!("input tap {} {}", parts[0], parts[1]), use_root);
                    (r.ok, if r.ok { format!("Tapped ({}, {})", parts[0], parts[1]) } else { r.stderr })
                } else {
                    (false, "Expected tap=x,y".to_string())
                }
            }
            "swipe" => {
                let parts: Vec<i32> = arg.split(',').filter_map(|p| p.trim().parse().ok()).collect();
                if parts.len() >= 4 {
                    let ms = parts.get(4).copied().unwrap_or(300).clamp(50, 5000);
                    let r = run_cmd(
                        &format!("input swipe {} {} {} {} {}", parts[0], parts[1], parts[2], parts[3], ms),
                        use_root,
                    );
                    (r.ok, if r.ok { "Swiped screen".to_string() } else { r.stderr })
                } else {
                    (false, "Expected swipe=x1,y1,x2,y2,ms".to_string())
                }
            }
            "type" => {
                let encoded = arg.replace(' ', "%s");
                let q = sanitize_single_quoted(&encoded);
                let r = run_cmd(&format!("input text '{q}'"), use_root);
                (r.ok, if r.ok { format!("Typed text") } else { r.stderr })
            }
            "key" => {
                if let Ok(code) = arg.parse::<i32>() {
                    let r = run_cmd(&format!("input keyevent {code}"), use_root);
                    (r.ok, if r.ok { format!("Sent keyevent {code}") } else { r.stderr })
                } else {
                    (false, "Expected numeric keycode".to_string())
                }
            }
            "screenshot" => {
                let uploads = data_dir.join("uploads");
                let _ = std::fs::create_dir_all(&uploads);
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let target = uploads.join(format!("android_screen_{stamp}.png"));
                let q = sanitize_single_quoted(&target.to_string_lossy());
                let r = run_cmd(&format!("screencap -p '{q}'"), use_root);
                (r.ok, if r.ok { format!("Saved screenshot: {}", target.display()) } else { r.stderr })
            }
            "shell" => {
                if !use_root {
                    (false, "Root access is not enabled yet. Open Settings → Phone Controls to grant root.".to_string())
                } else {
                    let r = run_cmd(&arg, true);
                    let out = if r.ok {
                        if r.stdout.is_empty() { "Done".to_string() } else { r.stdout }
                    } else {
                        r.stderr
                    };
                    (r.ok, out)
                }
            }
            other => (false, format!("Unsupported Android action: {other}")),
        };

        let _ = app.emit(
            "chat:tool-call-result",
            serde_json::json!({
                "request_id": request_id,
                "tool_call_id": tool_call_id,
                "tool_name": tool_name,
                "result": result_text,
                "success": success,
            }),
        );
    }
}
