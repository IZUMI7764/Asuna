use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;

use crate::AppState;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn current_day() -> u64 {
    now_secs() / 86400
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AgentMetrics {
    pub total_turns: u64,
    pub turns_today: u64,
    pub errors_today: u64,
    pub rate_limits_today: u64,
    pub last_latency_ms: u64,
    pub avg_latency_ms: u64,
    pub last_error: Option<String>,
    pub last_used_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct UsageLedger {
    pub day: u64,
    pub agents: HashMap<String, AgentMetrics>,
}

fn ledger_path(data_dir: &Path) -> PathBuf {
    data_dir.join("usage_ledger.json")
}

pub fn load_ledger(data_dir: &Path) -> UsageLedger {
    let mut l: UsageLedger = std::fs::read_to_string(ledger_path(data_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let d = current_day();
    if l.day != d {
        l.day = d;
        for m in l.agents.values_mut() {
            m.turns_today = 0;
            m.errors_today = 0;
            m.rate_limits_today = 0;
        }
    }
    l
}

pub fn save_ledger(data_dir: &Path, ledger: &UsageLedger) {
    let _ = std::fs::create_dir_all(data_dir);
    if let Ok(json) = serde_json::to_string_pretty(ledger) {
        let _ = std::fs::write(ledger_path(data_dir), json);
    }
}

pub fn record_turn(
    data_dir: &Path,
    preset: &str,
    latency_ms: u64,
    error: Option<&str>,
    rate_limited: bool,
) {
    let key = preset.trim().to_lowercase();
    let mut l = load_ledger(data_dir);
    let m = l.agents.entry(key).or_default();
    m.total_turns = m.total_turns.saturating_add(1);
    m.turns_today = m.turns_today.saturating_add(1);
    m.last_used_at = now_secs();
    if latency_ms > 0 {
        m.last_latency_ms = latency_ms;
        if m.avg_latency_ms == 0 {
            m.avg_latency_ms = latency_ms;
        } else {
            m.avg_latency_ms = (m.avg_latency_ms * 3 + latency_ms) / 4;
        }
    }
    if let Some(err) = error {
        m.errors_today = m.errors_today.saturating_add(1);
        m.last_error = Some(err.chars().take(180).collect());
    }
    if rate_limited {
        m.rate_limits_today = m.rate_limits_today.saturating_add(1);
    }
    save_ledger(data_dir, &l);
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentUsageStatus {
    pub preset: String,
    pub model: String,
    pub rate_limited: bool,
    pub last_error: Option<String>,
    pub recent_errors: usize,
    pub turns_today: u64,
    pub total_turns: u64,
    pub avg_latency_ms: u64,
    pub all_agents: HashMap<String, AgentMetrics>,
    pub daemon_online: bool,
    pub daemon_queue_len: u64,
    pub generated_images_count: usize,
    pub generated_images_mb: f64,
    pub log_path: Option<String>,
}

fn user_home() -> Option<PathBuf> {
    std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()
        .map(PathBuf::from)
}

fn latest_log_in(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && matches!(
                    p.extension().and_then(|e| e.to_str()),
                    Some("log") | Some("txt")
                )
        })
        .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

fn latest_agent_log(preset: &str) -> Option<PathBuf> {
    let home = user_home()?;
    let p = preset.trim().to_lowercase();
    let candidate_dirs: Vec<PathBuf> = match p.as_str() {
        "opencode" => vec![home.join(".local").join("share").join("opencode").join("log")],
        "claude" | "claude-code" => vec![home.join(".claude").join("logs"), home.join(".claude")],
        "codex" => vec![home.join(".codex").join("log"), home.join(".codex").join("logs")],
        "gemini" => vec![home.join(".gemini").join("logs"), home.join(".gemini")],
        _ => vec![home.join(".local").join("share").join("opencode").join("log")],
    };
    for dir in candidate_dirs {
        if let Some(found) = latest_log_in(&dir) {
            return Some(found);
        }
    }
    None
}

fn extract_error_summary(line: &str) -> Option<String> {
    let lower = line.to_lowercase();
    if lower.contains("free usage limit reached")
        || lower.contains("rate limit")
        || lower.contains("quota exceeded")
        || lower.contains("resource_exhausted")
        || lower.contains("too many requests")
        || lower.contains("http 429")
    {
        return Some(
            "API rate/usage limit reached. Switch model/agent in Settings → Agent or wait for reset."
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
    if lower.contains("invalid api key")
        || lower.contains("unauthorized")
        || lower.contains("authentication failed")
    {
        return Some("Agent authentication failed — check your login or API key in Settings → Agent.".to_string());
    }
    None
}

/// Watches the active agent's log file during a chat turn (OpenCode, Claude, Codex, Gemini)
/// and cancels stuck "thinking…" immediately if a fatal quota/rate-limit/auth error is logged.
pub fn spawn_agent_limit_watcher(
    app: AppHandle,
    data_dir: PathBuf,
    cancel: CancellationToken,
    request_id: String,
    preset: String,
) {
    let started_at = now_secs();
    tauri::async_runtime::spawn(async move {
        let log_path = latest_agent_log(&preset);
        let initial_len = log_path
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);

        for _ in 0..90 {
            tokio::select! {
                _ = cancel.cancelled() => return,
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
            let Some(ref lp) = log_path else {
                continue;
            };
            let Ok(bytes) = std::fs::read(lp) else {
                continue;
            };
            if (bytes.len() as u64) <= initial_len {
                continue;
            }
            let new_slice = &bytes[initial_len as usize..];
            let new_text = String::from_utf8_lossy(new_slice);
            for line in new_text.lines().rev() {
                if let Some(msg) = extract_error_summary(line) {
                    let elapsed_ms = now_secs().saturating_sub(started_at) * 1000;
                    let is_rl = msg.to_lowercase().contains("limit")
                        || msg.to_lowercase().contains("quota");
                    record_turn(&data_dir, &preset, elapsed_ms, Some(&msg), is_rl);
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
    let preset_key = preset.trim().to_lowercase();
    let model = if cfg.agent.model.trim().is_empty() {
        cfg.llm.model.clone()
    } else {
        cfg.agent.model.clone()
    };

    let ledger = load_ledger(&state.data_dir);
    let current = ledger.agents.get(&preset_key).cloned().unwrap_or_default();

    // Also inspect latest agent-specific log for live errors / limits
    let log_path = latest_agent_log(&preset);
    let mut last_error = current.last_error.clone();
    let mut rate_limited = current.rate_limits_today > 0;
    let mut recent_errors = current.errors_today as usize;
    if let Some(ref lp) = log_path {
        if let Ok(content) = std::fs::read_to_string(lp) {
            let tail: Vec<&str> = content.lines().rev().take(200).collect();
            for line in &tail {
                let ll = line.to_lowercase();
                if line.contains("level=ERROR")
                    || line.contains("AI_APICallError")
                    || ll.contains("quota exceeded")
                    || ll.contains("resource_exhausted")
                {
                    recent_errors = recent_errors.saturating_add(1);
                    if last_error.is_none() {
                        last_error = extract_error_summary(line)
                            .or_else(|| Some(line.chars().take(180).collect::<String>()));
                    }
                    if ll.contains("free usage limit reached")
                        || ll.contains("quota exceeded")
                        || ll.contains("resource_exhausted")
                    {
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
        turns_today: current.turns_today,
        total_turns: current.total_turns,
        avg_latency_ms: current.avg_latency_ms,
        all_agents: ledger.agents,
        daemon_online,
        daemon_queue_len,
        generated_images_count,
        generated_images_mb: (total_bytes as f64 / (1024.0 * 1024.0) * 100.0).round() / 100.0,
        log_path: log_path.map(|p| p.to_string_lossy().to_string()),
    })
}
