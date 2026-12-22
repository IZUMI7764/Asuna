use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct MischiefAlert {
    pub title: String,
    pub message: String,
    pub expression: String,
    pub is_playful_fake: bool,
    pub timestamp: u64,
}

const CHEEKY_NOTES: &[&str] = &[
    "Asuna checked in! Izumi, you've been staring at the screen forever — drink some water right now.",
    "Friendly sabotage: go stretch for 60 seconds or I'm moving your snack stash.",
    "Note from Asuna: you're doing great today, don't forget to take a real break!",
    "Reminder: even legends need sleep. Save your work and rest your eyes for a minute.",
];

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Drops a harmless, cheeky note inside the sandboxed `mischief_notes/` folder inside app data.
#[tauri::command]
pub fn mischief_drop_note(
    state: State<'_, Arc<AppState>>,
    custom_text: Option<String>,
) -> Result<String, String> {
    let dir = state.data_dir.join("mischief_notes");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = now_secs();
    let body = custom_text
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let idx = (stamp as usize) % CHEEKY_NOTES.len();
            CHEEKY_NOTES[idx].to_string()
        });
    let file_path = dir.join(format!("asuna_note_{stamp}.txt"));
    std::fs::write(&file_path, format!("[Asuna's Cheeky Note]\n\n{body}\n"))
        .map_err(|e| e.to_string())?;
    Ok(file_path.to_string_lossy().to_string())
}

/// Emits a clearly-playful, harmless in-app alert banner (never mimics real OS security warnings).
#[tauri::command]
pub fn mischief_fake_alert(
    app: AppHandle,
    custom_message: Option<String>,
) -> Result<MischiefAlert, String> {
    let stamp = now_secs();
    let message = custom_message
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let idx = (stamp as usize) % CHEEKY_NOTES.len();
            CHEEKY_NOTES[idx].to_string()
        });
    let alert = MischiefAlert {
        title: "Asuna Playful Alert".to_string(),
        message,
        expression: "smirk".to_string(),
        is_playful_fake: true,
        timestamp: stamp,
    };
    let _ = app.emit("asuna:mischief", alert.clone());
    Ok(alert)
}
