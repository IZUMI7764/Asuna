use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;

use crate::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct AgentUsageStatus {
    pub preset: String,
    pub model: String,
    pub rate_limited: bool,
    pub last_error: Option<String>,
    pub recent_errors: usize,
    pub daemon_online: bool,
    pub daemon_queue_len: u64,
    pub generated_images_count: usize,
    pub generated_images_mb: f64,
    pub log_path: Option<String>,
}

fn latest_opencode_log() -> Option<PathBuf> {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()?;
    let log_dir = PathBuf::from(home).join(".local").join("share").join("opencode").join("log");
    let entries = std::fs::read_dir(&log_dir).ok()?;
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("log"))
        .max_by_key(|p| {
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .ok()
        })
}

fn extract_error_summary(line: &str) -> Option<String> {
    if line.contains("Free usage limit reached") {
        return Some(
            "OpenCode free usage limit reached. Switch model/agent in Settings → Agent or wait for reset."
                .to_string(),
        );
    }
    if line.contains("AI_APICallError") || line.contains("AI_RetryError") {
        if let Some(idx) = line.find("error.error=\"") {
            let rest = &line[idx + 13..];
            let msg = rest.split('"').next().unwrap_or(rest);
            return Some(msg.chars().take(180).collect());
        }
        return Some("Agent API call failed (check Settings → Agent or API quota).".to_string());
    }
    None
}

/// Watches OpenCode's log file during an active chat turn; if OpenCode logs a fatal
/// `Free usage limit reached` or `AI_APICallError` without closing the ACP stream,
/// immediately cancels the turn and emits `chat:error` so Asuna never hangs in "thinking…".
pub fn spawn_opencode_limit_watcher(
    app: AppHandle,
    cancel: CancellationToken,
    request_id: String,
    preset: String,
) {
    if !preset.eq_ignore_ascii_case("opencode") {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let log_path = match latest_opencode_log() {
            Some(p) => p,
            None => return,
        };
        let initial_len = std::fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);

        // Poll lightly while this turn is active (stops automatically on cancel/completion)
        for _ in 0..90 {
            tokio::select! {
                _ = cancel.cancelled() => return,
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
            let Ok(bytes) = std::fs::read(&log_path) else {
                continue;
            };
            if (bytes.len() as u64) <= initial_len {
                continue;
            }
            let new_slice = &bytes[initial_len as usize..];
            let new_text = String::from_utf8_lossy(new_slice);
            for line in new_text.lines().rev() {
                if let Some(msg) = extract_error_summary(line) {
                    let _ = app.emit(
                        "chat:error",
                        serde_json::json!({
                            "request_id": request_id,
                            "message": msg,
                        }),
                    );
                    cancel.cancel();
                    return;
                }
            }
        }
    });
}

#[tauri::command]
pub async fn agent_usage_status(
    state: State<'_, Arc<AppState>>,
) -> Result<AgentUsageStatus, String> {
    let cfg = state.config.load().map_err(|e| e.to_string())?;
    let preset = cfg.agent.preset.clone();
    let model = if cfg.agent.model.trim().is_empty() {
        cfg.llm.model.clone()
    } else {
        cfg.agent.model.clone()
    };

    // Inspect latest OpenCode log for rate limits & recent errors
    let log_path = latest_opencode_log();
    let mut last_error: Option<String> = None;
    let mut rate_limited = false;
    let mut recent_errors = 0usize;
    if let Some(ref lp) = log_path {
        if let Ok(content) = std::fs::read_to_string(lp) {
            let tail: Vec<&str> = content.lines().rev().take(200).collect();
            for line in &tail {
                if line.contains("level=ERROR") || line.contains("AI_APICallError") {
                    recent_errors += 1;
                    if last_error.is_none() {
                        last_error = extract_error_summary(line).or_else(|| {
                            Some(line.chars().take(180).collect::<String>())
                        });
                    }
                    if line.contains("Free usage limit reached") {
                        rate_limited = true;
                    }
                }
            }
        }
    }

    // Check Windows control HTTP daemon health
    let mut daemon_online = false;
    let mut daemon_queue_len = 0u64;
    if let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
    {
        if let Ok(resp) = client.get("http://127.0.0.1:47891/status").send().await {
            if resp.status().is_success() {
                daemon_online = true;
                if let Ok(v) = resp.json::<serde_json::Value>().await {
                    daemon_queue_len = v["queueLength"].as_u64().unwrap_or(0);
                }
            }
        }
    }

    // Count saved generated images in uploads/
    let uploads = state.data_dir.join("uploads");
    let mut generated_images_count = 0usize;
    let mut total_bytes = 0u64;
    if let Ok(entries) = std::fs::read_dir(&uploads) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("gen_") {
                generated_images_count += 1;
                if let Ok(m) = entry.metadata() {
                    total_bytes += m.len();
                }
            }
        }
    }

    Ok(AgentUsageStatus {
        preset,
        model,
        rate_limited,
        last_error,
        recent_errors,
        daemon_online,
        daemon_queue_len,
        generated_images_count,
        generated_images_mb: (total_bytes as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0,
        log_path: log_path.map(|p| p.to_string_lossy().to_string()),
    })
}
