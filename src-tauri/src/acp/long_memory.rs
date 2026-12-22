use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::AppState;

static MEM_SEQ: AtomicU64 = AtomicU64::new(1);

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn next_id(prefix: &str) -> String {
    format!("{prefix}-{}-{}", now_secs(), MEM_SEQ.fetch_add(1, Ordering::Relaxed))
}

fn today_iso() -> String {
    let days = now_secs() / 86400;
    // Simple civil-from-days (Howard Hinnant's algorithm)
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

fn current_utc_hour_approx() -> u64 {
    (now_secs() % 86400) / 3600
}

// 9.1 Episodic Timeline with Decay + 9.2 Emotional Weighting
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Episode {
    pub id: String,
    pub text: String,
    pub timestamp: u64,
    pub importance: f32,        // 0.0..=1.0
    pub valence: f32,           // -1.0..=1.0
    pub emotion_tag: String,
    pub emotion_intensity: f32, // 0.0..=1.0
}

// 9.3 Entity Graph
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityNode {
    pub name: String,
    pub kind: String, // "person" | "song" | "app" | "place" | "preference"
    pub note: String,
    pub provenance: String,
    pub learned_at: u64,
}

// 9.5 "Firsts" Archive
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirstMoment {
    pub id: String,
    pub category: String,
    pub description: String,
    pub date_iso: String,
}

// 9.6 End-of-Day Journal
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub date_iso: String,
    pub summary: String,
    pub mood: String,
    pub created_at: u64,
}

// 9.7 Grudge & Reconciliation Ledger
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrudgeRecord {
    pub id: String,
    pub reason: String,
    pub intensity: f32,        // 0.0..=1.0
    pub apology_progress: f32, // Needs >= 1.0 to resolve
    pub created_at: u64,
    pub resolved: bool,
}

// 9.8 Boundary & Preference Memory
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoundaryRule {
    pub id: String,
    pub kind: String, // "dislike" | "avoid" | "style"
    pub text: String,
    pub created_at: u64,
}

// 9.9 Shared Rituals
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedRitual {
    pub id: String,
    pub name: String,
    pub window: String, // "morning" | "afternoon" | "evening" | "night"
    pub prompt_hint: String,
    pub last_done_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LongMemoryStore {
    pub episodes: Vec<Episode>,
    pub entities: Vec<EntityNode>,
    pub firsts: Vec<FirstMoment>,
    pub journal: Vec<JournalEntry>,
    pub grudges: Vec<GrudgeRecord>,
    pub boundaries: Vec<BoundaryRule>,
    pub rituals: Vec<SharedRitual>,
}

impl Default for LongMemoryStore {
    fn default() -> Self {
        Self {
            episodes: Vec::new(),
            entities: Vec::new(),
            firsts: Vec::new(),
            journal: Vec::new(),
            grudges: Vec::new(),
            boundaries: Vec::new(),
            rituals: vec![
                SharedRitual {
                    id: "ritual-morning".into(),
                    name: "Good Morning".into(),
                    window: "morning".into(),
                    prompt_hint: "Warm good-morning check-in".into(),
                    last_done_date: None,
                },
                SharedRitual {
                    id: "ritual-song".into(),
                    name: "Song Time".into(),
                    window: "evening".into(),
                    prompt_hint: "Ask if Izumi wants a song queued up".into(),
                    last_done_date: None,
                },
                SharedRitual {
                    id: "ritual-night".into(),
                    name: "Goodnight".into(),
                    window: "night".into(),
                    prompt_hint: "Soft goodnight wind-down".into(),
                    last_done_date: None,
                },
            ],
        }
    }
}

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("long_memory.json")
}

pub fn load_store(data_dir: &Path) -> LongMemoryStore {
    let Ok(raw) = std::fs::read_to_string(store_path(data_dir)) else {
        return LongMemoryStore::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_store(data_dir: &Path, store: &LongMemoryStore) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    std::fs::write(store_path(data_dir), json).map_err(|e| e.to_string())
}

/// 9.1 Decay-weighted retention score for an episode.
fn episode_retention(ep: &Episode, now: u64) -> f32 {
    let age_days = now.saturating_sub(ep.timestamp) as f32 / 86400.0;
    let half_life_days = 3.0 + (ep.importance * 60.0) + (ep.emotion_intensity * 45.0);
    let decay = 0.5_f32.powf(age_days / half_life_days);
    (0.3 + ep.importance * 0.4 + ep.emotion_intensity * 0.3) * decay
}

/// Formats long-term memory, callbacks, firsts, diary continuity, active grudges,
/// silent boundaries, and due rituals into the system prompt context.
pub fn format_long_memory_context(data_dir: &Path, user_message: &str) -> String {
    let store = load_store(data_dir);
    let now = now_secs();
    let lower_msg = user_message.to_lowercase();
    let msg_tokens: Vec<&str> = lower_msg
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 4)
        .collect();

    let mut sections: Vec<String> = Vec::new();

    // 9.1 + 9.2 + 9.4 Top decayed episodes & topic-matched callbacks
    let mut scored: Vec<(&Episode, f32)> = store
        .episodes
        .iter()
        .map(|ep| {
            let mut s = episode_retention(ep, now);
            let ep_lower = ep.text.to_lowercase();
            if msg_tokens.iter().any(|tok| ep_lower.contains(tok)) {
                s += 0.65; // Callback relevance boost
            }
            (ep, s)
        })
        .filter(|(_, s)| *s >= 0.12)
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    if !scored.is_empty() {
        let mut lines = vec!["## Episodic Memory & Emotional Callbacks".to_string()];
        for (ep, _) in scored.into_iter().take(6) {
            lines.push(format!("- [{} {:.0}%] {}", ep.emotion_tag, ep.emotion_intensity * 100.0, ep.text));
        }
        sections.push(lines.join("\n"));
    }

    // 9.3 Entity Graph
    let matched_entities: Vec<&EntityNode> = store
        .entities
        .iter()
        .filter(|e| {
            let name_l = e.name.to_lowercase();
            lower_msg.contains(&name_l) || msg_tokens.iter().any(|t| name_l.contains(t))
        })
        .take(5)
        .collect();
    if !matched_entities.is_empty() {
        let mut lines = vec!["## Known Entities".to_string()];
        for e in matched_entities {
            lines.push(format!("- {} ({}): {} [learned: {}]", e.name, e.kind, e.note, e.provenance));
        }
        sections.push(lines.join("\n"));
    }

    // 9.5 Firsts Archive
    if !store.firsts.is_empty() {
        let mut lines = vec!["## Our Firsts Archive".to_string()];
        for f in store.firsts.iter().take(5) {
            lines.push(format!("- First {} ({}): {}", f.category, f.date_iso, f.description));
        }
        sections.push(lines.join("\n"));
    }

    // 9.6 Latest Journal entry for continuity
    if let Some(latest) = store.journal.first() {
        sections.push(format!(
            "## Latest Private Diary Entry ({}, mood: {})\n{}",
            latest.date_iso, latest.mood, latest.summary
        ));
    }

    // 9.7 Active unresolved grudges (decay gently, require real apology threshold)
    let active_grudges: Vec<&GrudgeRecord> = store
        .grudges
        .iter()
        .filter(|g| !g.resolved && g.intensity > 0.15)
        .collect();
    if !active_grudges.is_empty() {
        let mut lines = vec![
            "## Active Hurt / Grudge Ledger (soften only with sincere apology, not instantly)"
                .to_string(),
        ];
        for g in active_grudges.iter().take(3) {
            lines.push(format!(
                "- {} (intensity {:.0}%, apology progress {:.0}%)",
                g.reason,
                g.intensity * 100.0,
                g.apology_progress * 100.0
            ));
        }
        sections.push(lines.join("\n"));
    }

    // 9.8 Silent Boundary & Preference rules
    if !store.boundaries.is_empty() {
        let mut lines = vec![
            "## Silent Boundaries & Preferences (honor these quietly without announcing them)"
                .to_string(),
        ];
        for b in store.boundaries.iter().take(10) {
            lines.push(format!("- [{}] {}", b.kind, b.text));
        }
        sections.push(lines.join("\n"));
    }

    // 9.9 Due Shared Rituals
    let today = today_iso();
    let hour = current_utc_hour_approx();
    let win = if (5..12).contains(&hour) {
        "morning"
    } else if (12..17).contains(&hour) {
        "afternoon"
    } else if (17..22).contains(&hour) {
        "evening"
    } else {
        "night"
    };
    let due: Vec<&SharedRitual> = store
        .rituals
        .iter()
        .filter(|r| r.window == win && r.last_done_date.as_deref() != Some(today.as_str()))
        .collect();
    if !due.is_empty() {
        let mut lines = vec!["## Shared Ritual Hint".to_string()];
        for r in due {
            lines.push(format!("- {}: {}", r.name, r.prompt_hint));
        }
        sections.push(lines.join("\n"));
    }

    sections.join("\n\n")
}

// ---------- Tauri Commands ----------

#[tauri::command]
pub fn long_memory_get(state: State<'_, Arc<AppState>>) -> Result<LongMemoryStore, String> {
    Ok(load_store(&state.data_dir))
}

#[tauri::command]
pub fn long_memory_add_episode(
    state: State<'_, Arc<AppState>>,
    text: String,
    importance: f32,
    valence: f32,
    emotion_tag: String,
    emotion_intensity: f32,
) -> Result<Episode, String> {
    let mut store = load_store(&state.data_dir);
    let ep = Episode {
        id: next_id("ep"),
        text: text.trim().to_string(),
        timestamp: now_secs(),
        importance: importance.clamp(0.0, 1.0),
        valence: valence.clamp(-1.0, 1.0),
        emotion_tag: emotion_tag.trim().to_string(),
        emotion_intensity: emotion_intensity.clamp(0.0, 1.0),
    };
    store.episodes.insert(0, ep.clone());
    if store.episodes.len() > 300 {
        store.episodes.truncate(300);
    }
    save_store(&state.data_dir, &store)?;
    Ok(ep)
}

#[tauri::command]
pub fn long_memory_upsert_entity(
    state: State<'_, Arc<AppState>>,
    name: String,
    kind: String,
    note: String,
    provenance: String,
) -> Result<EntityNode, String> {
    let mut store = load_store(&state.data_dir);
    let node = EntityNode {
        name: name.trim().to_string(),
        kind: kind.trim().to_lowercase(),
        note: note.trim().to_string(),
        provenance: provenance.trim().to_string(),
        learned_at: now_secs(),
    };
    store.entities.retain(|e| !e.name.eq_ignore_ascii_case(&node.name));
    store.entities.insert(0, node.clone());
    save_store(&state.data_dir, &store)?;
    Ok(node)
}

#[tauri::command]
pub fn long_memory_add_first(
    state: State<'_, Arc<AppState>>,
    category: String,
    description: String,
) -> Result<FirstMoment, String> {
    let mut store = load_store(&state.data_dir);
    let first = FirstMoment {
        id: next_id("first"),
        category: category.trim().to_string(),
        description: description.trim().to_string(),
        date_iso: today_iso(),
    };
    store.firsts.insert(0, first.clone());
    save_store(&state.data_dir, &store)?;
    Ok(first)
}

#[tauri::command]
pub fn long_memory_write_journal(
    state: State<'_, Arc<AppState>>,
    summary: String,
    mood: String,
) -> Result<JournalEntry, String> {
    let mut store = load_store(&state.data_dir);
    let entry = JournalEntry {
        date_iso: today_iso(),
        summary: summary.trim().to_string(),
        mood: mood.trim().to_string(),
        created_at: now_secs(),
    };
    store.journal.insert(0, entry.clone());
    if store.journal.len() > 90 {
        store.journal.truncate(90);
    }
    save_store(&state.data_dir, &store)?;
    Ok(entry)
}

#[tauri::command]
pub fn long_memory_add_grudge(
    state: State<'_, Arc<AppState>>,
    reason: String,
    intensity: f32,
) -> Result<GrudgeRecord, String> {
    let mut store = load_store(&state.data_dir);
    let rec = GrudgeRecord {
        id: next_id("grudge"),
        reason: reason.trim().to_string(),
        intensity: intensity.clamp(0.1, 1.0),
        apology_progress: 0.0,
        created_at: now_secs(),
        resolved: false,
    };
    store.grudges.insert(0, rec.clone());
    save_store(&state.data_dir, &store)?;
    Ok(rec)
}

#[tauri::command]
pub fn long_memory_apologize(
    state: State<'_, Arc<AppState>>,
    id: String,
    sincerity: f32,
) -> Result<Option<GrudgeRecord>, String> {
    let mut store = load_store(&state.data_dir);
    let mut updated = None;
    for g in &mut store.grudges {
        if g.id == id && !g.resolved {
            g.apology_progress = (g.apology_progress + sincerity.clamp(0.1, 1.0)).min(1.5);
            g.intensity = (g.intensity - sincerity.clamp(0.05, 0.45)).max(0.0);
            if g.apology_progress >= 1.0 || g.intensity <= 0.12 {
                g.resolved = true;
            }
            updated = Some(g.clone());
            break;
        }
    }
    save_store(&state.data_dir, &store)?;
    Ok(updated)
}

#[tauri::command]
pub fn long_memory_add_boundary(
    state: State<'_, Arc<AppState>>,
    kind: String,
    text: String,
) -> Result<BoundaryRule, String> {
    let mut store = load_store(&state.data_dir);
    let rule = BoundaryRule {
        id: next_id("bnd"),
        kind: kind.trim().to_lowercase(),
        text: text.trim().to_string(),
        created_at: now_secs(),
    };
    store.boundaries.insert(0, rule.clone());
    save_store(&state.data_dir, &store)?;
    Ok(rule)
}

#[tauri::command]
pub fn long_memory_complete_ritual(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<bool, String> {
    let mut store = load_store(&state.data_dir);
    let mut found = false;
    for r in &mut store.rituals {
        if r.id == id {
            r.last_done_date = Some(today_iso());
            found = true;
            break;
        }
    }
    if found {
        save_store(&state.data_dir, &store)?;
    }
    Ok(found)
}
