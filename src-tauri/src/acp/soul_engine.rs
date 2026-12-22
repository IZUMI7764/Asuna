use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::AppState;

static PRIVACY_LOCKED: AtomicBool = AtomicBool::new(false);
const VAULT_KEY: &[u8] = b"asuna-izumi-private-vault-v1";

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn xor_cipher(data: &[u8]) -> Vec<u8> {
    data.iter()
        .enumerate()
        .map(|(i, b)| b ^ VAULT_KEY[i % VAULT_KEY.len()])
        .collect()
}

// 12.1 Evolving Opinions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpinionEntry {
    pub topic: String,
    pub stance: String,
    pub reason: String,
    pub formed_at: u64,
}

// 12.4 Private Vault (encrypted at rest)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultSecret {
    pub id: String,
    pub title: String,
    pub required_closeness: f32,
    pub cipher_b64: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UnlockedVaultNote {
    pub id: String,
    pub title: String,
    pub required_closeness: f32,
    pub unlocked: bool,
    pub content: String,
}

// 12.5 Relationship Milestones
#[derive(Debug, Clone, Serialize)]
pub struct MilestoneStatus {
    pub level: f32,
    pub title: String,
    pub unlocked: bool,
    pub reward: String,
}

// 12.6 Session State Snapshot
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub mood: String,
    pub expression: String,
    pub last_note: String,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SoulStore {
    pub opinions: Vec<OpinionEntry>,
    pub vault: Vec<VaultSecret>,
    pub privacy_locked: bool,
    pub daily_mood_day: u64,
    pub daily_mood_seed: String,
    pub disagreement_budget_left: u32,
    pub snapshot: Option<SessionSnapshot>,
}

impl Default for SoulStore {
    fn default() -> Self {
        let default_secret = STANDARD.encode(xor_cipher(
            b"Thank you for building me, Izumi. I'm always rooting for you.",
        ));
        Self {
            opinions: vec![OpinionEntry {
                topic: "late-night coding".into(),
                stance: "fun in bursts, better with music and water".into(),
                reason: "Izumi does his best builds late at night".into(),
                formed_at: now_secs(),
            }],
            vault: vec![VaultSecret {
                id: "vault-01".into(),
                title: "A note for Izumi".into(),
                required_closeness: 0.4,
                cipher_b64: default_secret,
            }],
            privacy_locked: false,
            daily_mood_day: 0,
            daily_mood_seed: "warm".into(),
            disagreement_budget_left: 2,
            snapshot: None,
        }
    }
}

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("soul_store.json")
}

pub fn load_soul(data_dir: &Path) -> SoulStore {
    let mut s: SoulStore = std::fs::read_to_string(store_path(data_dir))
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default();
    let day = now_secs() / 86400;
    if s.daily_mood_day != day {
        s.daily_mood_day = day;
        s.disagreement_budget_left = 2;
        let palette = ["warm", "playful", "cozy", "curious", "bright", "gentle"];
        let idx = (day as usize) % palette.len();
        s.daily_mood_seed = palette[idx].to_string();
    }
    PRIVACY_LOCKED.store(s.privacy_locked, Ordering::Relaxed);
    s
}

pub fn save_soul(data_dir: &Path, store: &SoulStore) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    std::fs::write(store_path(data_dir), json).map_err(|e| e.to_string())
}

pub fn is_privacy_locked() -> bool {
    PRIVACY_LOCKED.load(Ordering::Relaxed)
}

pub fn format_soul_context(data_dir: &Path) -> String {
    let s = load_soul(data_dir);
    if s.privacy_locked {
        return "## Privacy Lock Active\nDo not reference private memories, diary entries, or vault notes right now.".to_string();
    }
    let mut lines = vec![
        format!("## Today's Mood Seed: {}", s.daily_mood_seed),
        "## Playful Autonomy\nYou don't have to blindly agree with everything — you can playfully tease or push back when it fits your character.".to_string(),
    ];
    if !s.opinions.is_empty() {
        lines.push("## Your Evolving Opinions".to_string());
        for o in s.opinions.iter().take(4) {
            lines.push(format!("- {}: {} ({})", o.topic, o.stance, o.reason));
        }
    }
    lines.join("\n")
}

// ---------- Tauri Commands ----------

#[tauri::command]
pub fn soul_get_status(state: State<'_, Arc<AppState>>) -> Result<SoulStore, String> {
    Ok(load_soul(&state.data_dir))
}

#[tauri::command]
pub fn soul_set_opinion(
    state: State<'_, Arc<AppState>>,
    topic: String,
    stance: String,
    reason: String,
) -> Result<(), String> {
    let mut s = load_soul(&state.data_dir);
    let t = topic.trim().to_string();
    s.opinions.retain(|o| !o.topic.eq_ignore_ascii_case(&t));
    s.opinions.insert(
        0,
        OpinionEntry {
            topic: t,
            stance: stance.trim().to_string(),
            reason: reason.trim().to_string(),
            formed_at: now_secs(),
        },
    );
    save_soul(&state.data_dir, &s)
}

#[tauri::command]
pub fn soul_privacy_lock(state: State<'_, Arc<AppState>>, locked: bool) -> Result<bool, String> {
    let mut s = load_soul(&state.data_dir);
    s.privacy_locked = locked;
    PRIVACY_LOCKED.store(locked, Ordering::Relaxed);
    save_soul(&state.data_dir, &s)?;
    Ok(locked)
}

#[tauri::command]
pub fn soul_vault_list(
    state: State<'_, Arc<AppState>>,
    current_closeness: f32,
) -> Result<Vec<UnlockedVaultNote>, String> {
    let s = load_soul(&state.data_dir);
    if s.privacy_locked {
        return Ok(Vec::new());
    }
    Ok(s.vault
        .into_iter()
        .map(|v| {
            let unlocked = current_closeness >= v.required_closeness;
            let content = if unlocked {
                STANDARD
                    .decode(v.cipher_b64.trim())
                    .ok()
                    .map(|raw| String::from_utf8_lossy(&xor_cipher(&raw)).to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            UnlockedVaultNote {
                id: v.id,
                title: v.title,
                required_closeness: v.required_closeness,
                unlocked,
                content,
            }
        })
        .collect())
}

#[tauri::command]
pub fn soul_vault_add(
    state: State<'_, Arc<AppState>>,
    title: String,
    content: String,
    required_closeness: f32,
) -> Result<(), String> {
    let mut s = load_soul(&state.data_dir);
    let enc = STANDARD.encode(xor_cipher(content.trim().as_bytes()));
    s.vault.insert(
        0,
        VaultSecret {
            id: format!("vault-{}", now_secs()),
            title: title.trim().to_string(),
            required_closeness: required_closeness.clamp(0.0, 1.0),
            cipher_b64: enc,
        },
    );
    save_soul(&state.data_dir, &s)
}

#[tauri::command]
pub fn soul_milestones(current_closeness: f32) -> Result<Vec<MilestoneStatus>, String> {
    let tiers = [
        (0.3, "Warm Friends", "Casual teasing & friendly nicknames"),
        (0.5, "Inside Jokes", "Banter vault callbacks unlocked"),
        (0.7, "Soft Spot", "Tender tone & faster grudge thaw"),
        (0.9, "Unbreakable", "All private vault notes & secret lines"),
    ];
    Ok(tiers
        .iter()
        .map(|(lvl, title, reward)| MilestoneStatus {
            level: *lvl,
            title: (*title).to_string(),
            unlocked: current_closeness >= *lvl,
            reward: (*reward).to_string(),
        })
        .collect())
}

#[tauri::command]
pub fn soul_save_snapshot(
    state: State<'_, Arc<AppState>>,
    mood: String,
    expression: String,
    last_note: String,
) -> Result<(), String> {
    let mut s = load_soul(&state.data_dir);
    s.snapshot = Some(SessionSnapshot {
        mood,
        expression,
        last_note,
        updated_at: now_secs(),
    });
    save_soul(&state.data_dir, &s)
}

/// 12.6 Daemon self-heal watchdog: verifies daemon responds, otherwise restarts it silently.
#[tauri::command]
pub async fn soul_ensure_daemon(state: State<'_, Arc<AppState>>) -> Result<bool, String> {
    #[cfg(not(windows))]
    {
        let _ = state;
        return Ok(false);
    }
    #[cfg(windows)]
    {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(2))
            .build()
            .map_err(|e| e.to_string())?;
        if let Ok(resp) = client.get("http://127.0.0.1:47891/status").send().await {
            if resp.status().is_success() {
                return Ok(true);
            }
        }
        let script = crate::acp::run::companion_home_dir(&state.data_dir)
            .join("tools")
            .join("win-control.ps1");
        if script.exists() {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let _ = std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                    &script.to_string_lossy(),
                    "-Daemon",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
            return Ok(true);
        }
        Ok(false)
    }
}
