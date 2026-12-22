use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::AppState;

static GUARD_ENABLED: AtomicBool = AtomicBool::new(true);

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// 18.2 Human-style Reminder with gentle follow-up
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReminderItem {
    pub id: String,
    pub message: String,
    pub due_at: u64,
    pub delivered: bool,
    pub follow_up_sent: bool,
    pub acknowledged: bool,
}

// 18.5 Quiet Alarm & Focus Timer
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuietTimer {
    pub id: String,
    pub label: String,
    pub kind: String, // "timer" | "alarm"
    pub fire_at: u64,
    pub fired: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AssistStore {
    pub reminders: Vec<ReminderItem>,
    pub timers: Vec<QuietTimer>,
    pub guard_enabled: bool,
    pub last_guard_hint: String,
    pub last_guard_at: u64,
}

impl Default for AssistStore {
    fn default() -> Self {
        Self {
            reminders: Vec::new(),
            timers: Vec::new(),
            guard_enabled: true,
            last_guard_hint: String::new(),
            last_guard_at: 0,
        }
    }
}

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("assist_store.json")
}

pub fn load_assist(data_dir: &Path) -> AssistStore {
    let s: AssistStore = std::fs::read_to_string(store_path(data_dir))
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default();
    GUARD_ENABLED.store(s.guard_enabled, Ordering::Relaxed);
    s
}

pub fn save_assist(data_dir: &Path, store: &AssistStore) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    std::fs::write(store_path(data_dir), json).map_err(|e| e.to_string())
}

/// Lightweight background loop checking due reminders, follow-ups, and quiet timers.
pub fn start_assist_monitor(app: AppHandle, data_dir: PathBuf) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            let now = now_secs();
            let mut s = load_assist(&data_dir);
            let mut dirty = false;

            // 18.2 Due reminders & gentle follow-up if ignored for 10 min
            for r in &mut s.reminders {
                if r.acknowledged {
                    continue;
                }
                if !r.delivered && now >= r.due_at {
                    r.delivered = true;
                    dirty = true;
                    let _ = app.emit(
                        "asuna:reminder",
                        serde_json::json!({
                            "id": r.id,
                            "follow_up": false,
                            "message": format!("Hey Izumi, gentle reminder: {}", r.message),
                        }),
                    );
                } else if r.delivered && !r.follow_up_sent && now >= r.due_at.saturating_add(600) {
                    r.follow_up_sent = true;
                    dirty = true;
                    let _ = app.emit(
                        "asuna:reminder",
                        serde_json::json!({
                            "id": r.id,
                            "follow_up": true,
                            "message": format!("Just checking in softly on that reminder: {} — no rush if you're busy.", r.message),
                        }),
                    );
                }
            }

            // 18.5 Quiet alarms & timers
            for t in &mut s.timers {
                if !t.fired && now >= t.fire_at {
                    t.fired = true;
                    dirty = true;
                    let msg = if t.kind == "alarm" {
                        format!("Soft wake-up, Izumi — time for {}. Take your time stretching.", t.label)
                    } else {
                        format!("Your {} timer is done. Nice focus!", t.label)
                    };
                    let _ = app.emit(
                        "asuna:quiet-timer",
                        serde_json::json!({
                            "id": t.id,
                            "label": t.label,
                            "kind": t.kind,
                            "message": msg,
                        }),
                    );
                }
            }

            if dirty {
                let _ = save_assist(&data_dir, &s);
            }
        }
    });
}

// ---------- Tauri Commands ----------

#[tauri::command]
pub fn assist_get_status(state: State<'_, Arc<AppState>>) -> Result<AssistStore, String> {
    Ok(load_assist(&state.data_dir))
}

/// 18.1 Plain one-line task handoff summary comparing before/after text.
#[tauri::command]
pub fn assist_handoff_summary(before_text: String, after_text: String) -> Result<String, String> {
    let before_lines: Vec<&str> = before_text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let after_lines: Vec<&str> = after_text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let added = after_lines.iter().filter(|l| !before_lines.contains(l)).count();
    let removed = before_lines.iter().filter(|l| !after_lines.contains(l)).count();
    if added == 0 && removed == 0 {
        return Ok("Nothing noticeably changed on screen yet.".to_string());
    }
    let hint = after_lines
        .iter()
        .find(|l| !before_lines.contains(l))
        .copied()
        .unwrap_or("")
        .chars()
        .take(72)
        .collect::<String>();
    Ok(format!(
        "Screen changed (+{} / -{} lines) — latest: \"{}\"",
        added, removed, hint
    ))
}

/// 18.2 Human-style reminders.
#[tauri::command]
pub fn assist_add_reminder(
    state: State<'_, Arc<AppState>>,
    message: String,
    delay_seconds: u64,
) -> Result<ReminderItem, String> {
    let mut s = load_assist(&state.data_dir);
    let item = ReminderItem {
        id: format!("rem-{}", now_secs()),
        message: message.trim().to_string(),
        due_at: now_secs().saturating_add(delay_seconds.max(1)),
        delivered: false,
        follow_up_sent: false,
        acknowledged: false,
    };
    s.reminders.insert(0, item.clone());
    s.reminders.truncate(50);
    save_assist(&state.data_dir, &s)?;
    Ok(item)
}

#[tauri::command]
pub fn assist_ack_reminder(state: State<'_, Arc<AppState>>, id: String) -> Result<bool, String> {
    let mut s = load_assist(&state.data_dir);
    let mut hit = false;
    for r in &mut s.reminders {
        if r.id == id {
            r.acknowledged = true;
            hit = true;
            break;
        }
    }
    save_assist(&state.data_dir, &s)?;
    Ok(hit)
}

#[tauri::command]
pub fn assist_list_reminders(state: State<'_, Arc<AppState>>) -> Result<Vec<ReminderItem>, String> {
    Ok(load_assist(&state.data_dir).reminders)
}

/// 18.3 Silent Guard Mode toggle & non-intrusive error detector.
#[tauri::command]
pub fn assist_set_guard_mode(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<bool, String> {
    let mut s = load_assist(&state.data_dir);
    s.guard_enabled = enabled;
    GUARD_ENABLED.store(enabled, Ordering::Relaxed);
    save_assist(&state.data_dir, &s)?;
    Ok(enabled)
}

#[tauri::command]
pub fn assist_check_error_text(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    screen_text: String,
) -> Result<Option<String>, String> {
    if !GUARD_ENABLED.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let lower = screen_text.to_lowercase();
    let markers = [
        "error[e",
        "build failed",
        "command failed",
        "unhandled exception",
        "traceback",
        "panic",
        "syntaxerror",
        "typeerror",
        "exit code 1",
    ];
    let hit = screen_text.lines().find(|line| {
        let ll = line.to_lowercase();
        markers.iter().any(|m| ll.contains(m))
    });
    if let Some(err_line) = hit {
        let snippet: String = err_line.trim().chars().take(120).collect();
        let hint = format!("Quiet heads-up: I spotted \"{snippet}\" on screen.");
        let mut s = load_assist(&state.data_dir);
        s.last_guard_hint = hint.clone();
        s.last_guard_at = now_secs();
        let _ = save_assist(&state.data_dir, &s);
        let _ = app.emit(
            "asuna:guard-alert",
            serde_json::json!({ "message": hint, "raw": snippet }),
        );
        return Ok(Some(hint));
    }
    let _ = lower;
    Ok(None)
}

/// 18.4 One-line "where we left off" conversation recap.
#[tauri::command]
pub fn assist_conversation_recap(state: State<'_, Arc<AppState>>) -> Result<String, String> {
    if crate::acp::soul_engine::is_privacy_locked() {
        return Ok("Privacy lock is on — I'll wait until you unlock memories to recap.".into());
    }
    let h = crate::acp::heart_engine::load_heart(&state.data_dir);
    if let Some(u) = h.unfinished_thought {
        return Ok(format!("Where we left off: \"{}\".", u.topic));
    }
    if !h.last_topic.trim().is_empty() {
        return Ok(format!("Where we left off: \"{}\".", h.last_topic.trim()));
    }
    Ok("Clean slate — tell me what we're jumping into next!".into())
}

/// 18.5 Quiet alarm & focus timer commands.
#[tauri::command]
pub fn assist_set_timer(
    state: State<'_, Arc<AppState>>,
    label: String,
    duration_seconds: u64,
    kind: Option<String>,
) -> Result<QuietTimer, String> {
    let mut s = load_assist(&state.data_dir);
    let timer = QuietTimer {
        id: format!("tmr-{}", now_secs()),
        label: label.trim().to_string(),
        kind: kind.unwrap_or_else(|| "timer".to_string()),
        fire_at: now_secs().saturating_add(duration_seconds.max(1)),
        fired: false,
    };
    s.timers.insert(0, timer.clone());
    s.timers.truncate(30);
    save_assist(&state.data_dir, &s)?;
    Ok(timer)
}

#[tauri::command]
pub fn assist_cancel_timer(state: State<'_, Arc<AppState>>, id: String) -> Result<bool, String> {
    let mut s = load_assist(&state.data_dir);
    let before = s.timers.len();
    s.timers.retain(|t| t.id != id);
    let removed = s.timers.len() != before;
    save_assist(&state.data_dir, &s)?;
    Ok(removed)
}

#[tauri::command]
pub fn assist_list_timers(state: State<'_, Arc<AppState>>) -> Result<Vec<QuietTimer>, String> {
    Ok(load_assist(&state.data_dir).timers)
}
