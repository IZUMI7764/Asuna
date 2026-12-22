use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::AppState;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HabitsState {
    pub day_key: String,
    pub checkins_today: u32,
    pub mischief_today: u32,
    pub morning_brief_done: bool,
    pub evening_winddown_done: bool,
    pub wellness_snooze_until: u64,
    pub last_checkin_at: u64,
    pub last_reflection_at: u64,
    pub app_hour_counts: HashMap<String, u32>, // key: "hour:app_or_song"
    pub reflection_topics: Vec<String>,
}

impl Default for HabitsState {
    fn default() -> Self {
        Self {
            day_key: current_day_key(),
            checkins_today: 0,
            mischief_today: 0,
            morning_brief_done: false,
            evening_winddown_done: false,
            wellness_snooze_until: 0,
            last_checkin_at: 0,
            last_reflection_at: 0,
            app_hour_counts: HashMap::new(),
            reflection_topics: Vec::new(),
        }
    }
}

pub fn current_day_key() -> String {
    (now_secs() / 86400).to_string()
}

fn state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("habits_state.json")
}

pub fn load_habits(data_dir: &Path) -> HabitsState {
    let mut state: HabitsState = std::fs::read_to_string(state_path(data_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let today = current_day_key();
    if state.day_key != today {
        state.day_key = today;
        state.checkins_today = 0;
        state.mischief_today = 0;
        state.morning_brief_done = false;
        state.evening_winddown_done = false;
    }
    state
}

pub fn save_habits(data_dir: &Path, state: &HabitsState) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    std::fs::write(state_path(data_dir), json).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn habits_get(state: State<'_, Arc<AppState>>) -> Result<HabitsState, String> {
    Ok(load_habits(&state.data_dir))
}

#[tauri::command]
pub fn habits_record(
    state: State<'_, Arc<AppState>>,
    hour: u32,
    label: String,
) -> Result<(), String> {
    let clean = label.trim().to_lowercase();
    if clean.is_empty() {
        return Ok(());
    }
    let mut h = load_habits(&state.data_dir);
    let key = format!("{}:{clean}", hour % 24);
    *h.app_hour_counts.entry(key).or_insert(0) += 1;
    save_habits(&state.data_dir, &h)
}

#[tauri::command]
pub fn habits_snooze_wellness(
    state: State<'_, Arc<AppState>>,
    minutes: Option<u64>,
) -> Result<u64, String> {
    let mut h = load_habits(&state.data_dir);
    let until = now_secs() + minutes.unwrap_or(90) * 60;
    h.wellness_snooze_until = until;
    save_habits(&state.data_dir, &h)?;
    Ok(until)
}

/// 10.6 Silent background reflection pass when idle.
pub fn run_reflection_pass(data_dir: &Path) {
    let mut h = load_habits(data_dir);
    let now = now_secs();
    if now.saturating_sub(h.last_reflection_at) < 3600 {
        return;
    }
    let store = crate::acp::long_memory::load_store(data_dir);
    let mut topics = Vec::new();
    for ep in store.episodes.iter().take(3) {
        if !ep.text.trim().is_empty() {
            topics.push(format!("Follow up on: {}", ep.text.chars().take(60).collect::<String>()));
        }
    }
    for first in store.firsts.iter().take(1) {
        topics.push(format!("Remember first {}: {}", first.category, first.date_iso));
    }
    h.reflection_topics = topics;
    h.last_reflection_at = now;
    let _ = save_habits(data_dir, &h);
}
