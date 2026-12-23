use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::task::JoinHandle;

use super::run::{companion_home_dir, ensure_companion_home};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoReplyConfig {
    pub enabled: bool,
    pub platform: String,
    pub contact_filter: String,
    pub mode: String, // "reply" | "react" | "both"
    pub reply_text: String,
    pub reaction: String, // "heart" | "like" | "laugh" | "wow" | "sad"
    pub poll_interval_secs: u64,
}

impl Default for AutoReplyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            platform: "instagram".to_string(),
            contact_filter: String::new(),
            mode: "both".to_string(),
            reply_text: "Hey! I'm currently offline — Asuna is replying for me. I'll get back to you soon!".to_string(),
            reaction: "heart".to_string(),
            poll_interval_secs: 8,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoReplyLog {
    pub timestamp: u64,
    pub platform: String,
    pub target: String,
    pub action: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoReplyStatus {
    pub config: AutoReplyConfig,
    pub logs: Vec<AutoReplyLog>,
}

struct AutoReplyInner {
    config: AutoReplyConfig,
    logs: Vec<AutoReplyLog>,
    worker: Option<JoinHandle<()>>,
}

fn controller() -> &'static Arc<Mutex<AutoReplyInner>> {
    static CTRL: OnceLock<Arc<Mutex<AutoReplyInner>>> = OnceLock::new();
    CTRL.get_or_init(|| {
        Arc::new(Mutex::new(AutoReplyInner {
            config: AutoReplyConfig::default(),
            logs: Vec::new(),
            worker: None,
        }))
    })
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(windows)]
async fn run_win_control(companion_home: &Path, args: &[&str]) -> Result<String, String> {
    // 3.1 Prefer warm HTTP daemon first; fall back to PowerShell if unreachable
    if let Some(cmd_name) = args.first() {
        let mut map = serde_json::Map::new();
        map.insert("command".into(), serde_json::Value::String((*cmd_name).into()));
        let mut i = 1usize;
        while i < args.len() {
            match args[i] {
                "-PressEnter" => {
                    map.insert("pressEnter".into(), serde_json::Value::Bool(true));
                    i += 1;
                }
                "-Target" | "-Query" | "-Text" | "-Action" => {
                    if let Some(val) = args.get(i + 1) {
                        let k = args[i].trim_start_matches('-').to_lowercase();
                        map.insert(k, serde_json::Value::String((*val).into()));
                    }
                    i += 2;
                }
                _ => i += 1,
            }
        }
        let payload = serde_json::Value::Object(map);
        if let Ok(body) = crate::acp::daemon_client::call_daemon_act(&payload).await {
            return Ok(body.trim().to_string());
        }
    }

    use tokio::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let script = companion_home.join("tools").join("win-control.ps1");
    if !script.exists() {
        return Err("win-control.ps1 missing".into());
    }

    let mut cmd = Command::new("powershell");
    cmd.arg("-NoProfile")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-File")
        .arg(&script);
    for a in args {
        cmd.arg(a);
    }
    cmd.current_dir(companion_home)
        .creation_flags(CREATE_NO_WINDOW);

    let out = tokio::time::timeout(std::time::Duration::from_secs(20), cmd.output())
        .await
        .map_err(|_| "win-control timed out".to_string())?
        .map_err(|e| e.to_string())?;

    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn get_status() -> AutoReplyStatus {
    let lock = controller().lock().unwrap_or_else(|p| p.into_inner());
    AutoReplyStatus {
        config: lock.config.clone(),
        logs: lock.logs.clone(),
    }
}

pub fn set_config(
    app: AppHandle,
    data_dir: PathBuf,
    mut new_config: AutoReplyConfig,
) -> Result<AutoReplyStatus, String> {
    if new_config.poll_interval_secs < 4 {
        new_config.poll_interval_secs = 4;
    }
    if new_config.reply_text.trim().is_empty() {
        new_config.reply_text = AutoReplyConfig::default().reply_text;
    }

    let mut lock = controller().lock().unwrap_or_else(|p| p.into_inner());
    if let Some(handle) = lock.worker.take() {
        handle.abort();
    }
    lock.config = new_config.clone();

    if new_config.enabled {
        let _ = ensure_companion_home(&data_dir);
        let home = companion_home_dir(&data_dir);
        let handle = tokio::spawn(async move {
            run_auto_reply_loop(app, home).await;
        });
        lock.worker = Some(handle);
    }

    Ok(AutoReplyStatus {
        config: lock.config.clone(),
        logs: lock.logs.clone(),
    })
}

fn normalize_chat_line(line: &str) -> String {
    let trimmed = line.trim().to_lowercase();
    if trimmed.is_empty()
        || trimmed == "typing..."
        || trimmed == "typing"
        || trimmed == "seen"
        || trimmed == "delivered"
        || trimmed == "active now"
        || trimmed == "online"
        || trimmed == "today"
        || trimmed == "yesterday"
    {
        return String::new();
    }
    // Filter pure relative timestamps ("2m", "5h", "1d", "3s") or clock times ("10:42 pm")
    let is_rel_ts = trimmed.len() <= 4
        && trimmed.ends_with(['s', 'm', 'h', 'd', 'w'])
        && trimmed[..trimmed.len() - 1].chars().all(|c| c.is_ascii_digit());
    if is_rel_ts {
        return String::new();
    }
    let is_clock_ts = trimmed.contains(':')
        && trimmed.len() <= 10
        && trimmed.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false);
    if is_clock_ts {
        return String::new();
    }
    trimmed
}

async fn run_auto_reply_loop(app: AppHandle, companion_home: PathBuf) {
    #[cfg(not(windows))]
    {
        let _ = (app, companion_home);
        return;
    }

    #[cfg(windows)]
    {
        use std::collections::HashMap;
        // 3.6b Per-contact signature & cooldown tracking (last_sig, last_reply_unix_secs)
        let mut contact_state: HashMap<String, (String, u64)> = HashMap::new();

        loop {
            let cfg = {
                let lock = controller().lock().unwrap_or_else(|p| p.into_inner());
                lock.config.clone()
            };
            if !cfg.enabled {
                break;
            }

            if let Ok(raw_json) = run_win_control(
                &companion_home,
                &["check-dm", "-Target", &cfg.platform],
            )
            .await
            {
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw_json) {
                    let chat_lines = parsed["chatLines"]
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| v.as_str())
                                .filter(|line| !line.contains(&cfg.reply_text))
                                .map(normalize_chat_line)
                                .filter(|norm| !norm.is_empty())
                                .collect::<Vec<_>>()
                                .join("|")
                        })
                        .unwrap_or_default();

                    let contact_filter = cfg.contact_filter.trim();
                    let target_contact = if contact_filter.is_empty() {
                        parsed["windowTitle"]
                            .as_str()
                            .unwrap_or(&cfg.platform)
                            .to_string()
                    } else {
                        contact_filter.to_string()
                    };
                    let state_key = format!("{}:{}", cfg.platform.to_lowercase(), target_contact.to_lowercase());
                    let now_ts = now_unix_secs();

                    let Some((last_sig, last_reply_at)) = contact_state.get(&state_key).cloned() else {
                        contact_state.insert(state_key, (chat_lines, 0));
                        tokio::time::sleep(std::time::Duration::from_secs(cfg.poll_interval_secs)).await;
                        continue;
                    };

                    let cooldown_ok = now_ts.saturating_sub(last_reply_at) >= 30;
                    if !chat_lines.is_empty() && chat_lines != last_sig && cooldown_ok {
                        let mut actions_done = Vec::new();
                        if cfg.mode == "react" || cfg.mode == "both" {
                            // Never blindly react when contact_filter is empty / recipient unverified
                            if !contact_filter.is_empty() {
                                let react_args = vec![
                                    "react-dm",
                                    "-Target",
                                    &cfg.platform,
                                    "-Query",
                                    contact_filter,
                                    "-Text",
                                    &cfg.reaction,
                                ];
                                if run_win_control(&companion_home, &react_args).await.is_ok() {
                                    actions_done.push(format!("reacted {}", cfg.reaction));
                                }
                            } else {
                                actions_done.push("skipped reaction (set contact filter to verify recipient)".to_string());
                            }
                        }

                        if cfg.mode == "reply" || cfg.mode == "both" {
                            // 3.6b Never blindly auto-type when contact_filter is empty / recipient unverified
                            if !contact_filter.is_empty() {
                                let sent_ok = run_win_control(
                                    &companion_home,
                                    &[
                                        "send-dm",
                                        "-Target",
                                        &cfg.platform,
                                        "-Query",
                                        contact_filter,
                                        "-Text",
                                        &cfg.reply_text,
                                    ],
                                )
                                .await
                                .is_ok();
                                if sent_ok {
                                    actions_done.push("replied".to_string());
                                }
                            } else {
                                actions_done.push("skipped reply (set contact filter to verify recipient)".to_string());
                            }
                        }

                        if !actions_done.is_empty() {
                            let entry = AutoReplyLog {
                                timestamp: now_unix_secs(),
                                platform: cfg.platform.clone(),
                                target: target_contact,
                                action: actions_done.join(" + "),
                                detail: cfg.reply_text.clone(),
                            };
                            {
                                let mut lock = controller().lock().unwrap_or_else(|p| p.into_inner());
                                lock.logs.insert(0, entry.clone());
                                if lock.logs.len() > 20 {
                                    lock.logs.truncate(20);
                                }
                            }
                            let _ = app.emit("auto-reply:event", entry);
                        }

                        contact_state.insert(state_key, (chat_lines, now_ts));
                    }
                }
            }

            tokio::time::sleep(std::time::Duration::from_secs(cfg.poll_interval_secs)).await;
        }
    }
}

#[tauri::command]
pub async fn auto_reply_get() -> Result<AutoReplyStatus, String> {
    Ok(get_status())
}

#[tauri::command]
pub async fn auto_reply_set(
    app: AppHandle,
    state: tauri::State<'_, Arc<crate::AppState>>,
    config: AutoReplyConfig,
) -> Result<AutoReplyStatus, String> {
    set_config(app, state.data_dir.clone(), config)
}
