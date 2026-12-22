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
                    std::process::Command::new("powershell")
                        .args(["-NoProfile", "-Command", &format!("(Get-Process -Id {pid} -ErrorAction SilentlyContinue).ProcessName")])
                        .output()
                        .ok()
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                        .unwrap_or_default()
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
        let script = r#"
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
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "Get-Clipboard -Format Text -ErrorAction SilentlyContinue"])
            .output()
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            return Ok(None);
        }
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
        for secret in secret_markers {
            if lower.contains(secret) {
                return Ok(Some("[Redacted: clipboard appears to contain sensitive credentials]".into()));
            }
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
