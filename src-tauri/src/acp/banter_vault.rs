use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::State;

use crate::AppState;

static BANTER_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BanterEntry {
    pub id: String,
    pub kind: String, // "joke" | "milestone" | "tease"
    pub text: String,
    pub created_at: u64,
    pub times_recalled: u32,
}

fn vault_path(data_dir: &Path) -> PathBuf {
    data_dir.join("banter_vault.json")
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn load_vault(data_dir: &Path) -> Vec<BanterEntry> {
    let path = vault_path(data_dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_vault(data_dir: &Path, entries: &[BanterEntry]) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(entries).map_err(|e| e.to_string())?;
    std::fs::write(vault_path(data_dir), json).map_err(|e| e.to_string())
}

pub fn format_banter_context(data_dir: &Path, limit: usize) -> String {
    let mut entries = load_vault(data_dir);
    if entries.is_empty() {
        return String::new();
    }
    let slice = if entries.len() > limit {
        &mut entries[..limit]
    } else {
        &mut entries[..]
    };
    let mut lines = vec![
        "## Private Banter Vault (inside jokes, milestones & teases)".to_string(),
        "Reference these naturally for playful callbacks when the moment fits:".to_string(),
    ];
    for e in slice.iter_mut() {
        e.times_recalled = e.times_recalled.saturating_add(1);
        lines.push(format!("- [{}] {}", e.kind, e.text));
    }
    lines.join("\n")
}

#[tauri::command]
pub fn banter_list(state: State<'_, Arc<AppState>>) -> Result<Vec<BanterEntry>, String> {
    Ok(load_vault(&state.data_dir))
}

#[tauri::command]
pub fn banter_add(
    state: State<'_, Arc<AppState>>,
    kind: String,
    text: String,
) -> Result<BanterEntry, String> {
    let cleaned = text.trim();
    if cleaned.is_empty() {
        return Err("Banter text cannot be empty.".into());
    }
    let norm_kind = match kind.trim().to_lowercase().as_str() {
        "milestone" => "milestone",
        "tease" => "tease",
        _ => "joke",
    };
    let mut entries = load_vault(&state.data_dir);
    let ts = now_secs();
    let seq = BANTER_COUNTER.fetch_add(1, Ordering::Relaxed);
    let entry = BanterEntry {
        id: format!("b-{ts}-{seq}"),
        kind: norm_kind.to_string(),
        text: cleaned.to_string(),
        created_at: ts,
        times_recalled: 0,
    };
    entries.insert(0, entry.clone());
    if entries.len() > 200 {
        entries.truncate(200);
    }
    save_vault(&state.data_dir, &entries)?;
    Ok(entry)
}

#[tauri::command]
pub fn banter_delete(state: State<'_, Arc<AppState>>, id: String) -> Result<bool, String> {
    let mut entries = load_vault(&state.data_dir);
    let before = entries.len();
    entries.retain(|e| e.id != id);
    let removed = entries.len() < before;
    if removed {
        save_vault(&state.data_dir, &entries)?;
    }
    Ok(removed)
}
