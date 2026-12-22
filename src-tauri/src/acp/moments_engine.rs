use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::AppState;

static WATCH_ALONG_ACTIVE: AtomicBool = AtomicBool::new(false);
static FOCUS_BUDDY_ACTIVE: AtomicBool = AtomicBool::new(false);

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn current_day() -> u64 {
    now_secs() / 86400
}

// 17.1 Watch-Along Mode
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchSession {
    pub title: String,
    pub started_at: u64,
    pub reactions: Vec<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchedItem {
    pub title: String,
    pub watched_at: u64,
    pub reaction_note: String,
}

// 17.4 "Us" Calendar
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarMoment {
    pub id: String,
    pub title: String,
    pub date_mmdd: String,
    pub kind: String, // "first" | "anniversary" | "milestone" | "special"
    pub note: String,
}

// 17.5 Memory Scrapbook
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapbookPage {
    pub id: String,
    pub kind: String, // "song" | "joke" | "win" | "screenshot" | "note"
    pub title: String,
    pub caption: String,
    pub image_path: Option<String>,
    pub created_at: u64,
}

// 17.6 Planned Surprises
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurprisePlan {
    pub id: String,
    pub kind: String, // "themed_day" | "chosen_song" | "note"
    pub title: String,
    pub message: String,
    pub planned_for_day: u64,
    pub revealed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MomentsStore {
    pub active_watch: Option<WatchSession>,
    pub watched_history: Vec<WatchedItem>,
    pub focus_buddy_active: bool,
    pub focus_started_at: u64,
    pub calendar: Vec<CalendarMoment>,
    pub scrapbook: Vec<ScrapbookPage>,
    pub surprises: Vec<SurprisePlan>,
}

impl Default for MomentsStore {
    fn default() -> Self {
        let now = now_secs();
        Self {
            active_watch: None,
            watched_history: Vec::new(),
            focus_buddy_active: false,
            focus_started_at: 0,
            calendar: vec![
                CalendarMoment {
                    id: "cal-first-build".into(),
                    title: "Asuna's First Windows Build".into(),
                    date_mmdd: "12-17".into(),
                    kind: "first".into(),
                    note: "The day Izumi brought Asuna to life on Windows.".into(),
                },
            ],
            scrapbook: vec![
                ScrapbookPage {
                    id: "sb-origin".into(),
                    kind: "win".into(),
                    title: "Day One".into(),
                    caption: "First successful boot and voice hello with Izumi.".into(),
                    image_path: None,
                    created_at: now,
                },
            ],
            surprises: Vec::new(),
        }
    }
}

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("moments_store.json")
}

pub fn load_moments(data_dir: &Path) -> MomentsStore {
    let s: MomentsStore = std::fs::read_to_string(store_path(data_dir))
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default();
    WATCH_ALONG_ACTIVE.store(
        s.active_watch.as_ref().map(|w| w.active).unwrap_or(false),
        Ordering::Relaxed,
    );
    FOCUS_BUDDY_ACTIVE.store(s.focus_buddy_active, Ordering::Relaxed);
    s
}

pub fn save_moments(data_dir: &Path, store: &MomentsStore) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    std::fs::write(store_path(data_dir), json).map_err(|e| e.to_string())
}

pub fn is_quiet_mode() -> bool {
    WATCH_ALONG_ACTIVE.load(Ordering::Relaxed) || FOCUS_BUDDY_ACTIVE.load(Ordering::Relaxed)
}

pub fn format_moments_context(data_dir: &Path) -> String {
    if crate::acp::soul_engine::is_privacy_locked() {
        return String::new();
    }
    let s = load_moments(data_dir);
    let mut lines: Vec<String> = Vec::new();
    if let Some(w) = &s.active_watch {
        if w.active {
            lines.push(format!(
                "## Watch-Along Mode ({})\nYou are watching \"{}\" together. Keep replies short, quiet, and reactive to the moment — don't talk over the show.",
                w.title, w.title
            ));
        }
    }
    if s.focus_buddy_active {
        lines.push(
            "## Co-Working Focus Buddy\nYou are quietly working beside Izumi. Keep replies calm, minimal, and encouraging — zero interruptions."
                .to_string(),
        );
    }
    if !s.watched_history.is_empty() {
        let recent: Vec<String> = s
            .watched_history
            .iter()
            .take(3)
            .map(|h| h.title.clone())
            .collect();
        lines.push(format!("## Watched Together Recently: {}", recent.join(", ")));
    }
    lines.join("\n")
}

const BEDTIME_STORIES: &[(&str, &str)] = &[
    (
        "The Lantern Train",
        "Late after midnight, a quiet silver train glides above the rooftops, carrying paper lanterns lit by unfinished wishes. Every passenger gets to trade one heavy worry for a warm cup of tea and a window seat facing the stars. By the time the train slows down at morning station, the sky is pale gold, and everything feels lighter than it did before.",
    ),
    (
        "The Rain on the Rooftop",
        "High above the sleepy city, a tiny glass greenhouse catches every drop of midnight rain. Inside, a cat curls up beside warm fairy lights while soft rain taps a steady lullaby on the glass. Nothing needs to be solved tonight — the plants are watered, the lights are low, and tomorrow will wait patiently until you're rested.",
    ),
    (
        "The Library of Soft Moments",
        "Between two glowing streetlamps stands a little library that only opens after ten. Instead of thick textbooks, its shelves hold jars of laughter, favorite songs, and calm Sunday afternoons. tonight you only have to pick one gentle memory, close your eyes, and let the room stay quiet and warm.",
    ),
];

// ---------- Tauri Commands ----------

#[tauri::command]
pub fn moments_get_status(state: State<'_, Arc<AppState>>) -> Result<MomentsStore, String> {
    Ok(load_moments(&state.data_dir))
}

#[tauri::command]
pub fn moments_start_watch(
    state: State<'_, Arc<AppState>>,
    title: String,
) -> Result<WatchSession, String> {
    let mut s = load_moments(&state.data_dir);
    let session = WatchSession {
        title: title.trim().to_string(),
        started_at: now_secs(),
        reactions: Vec::new(),
        active: true,
    };
    s.active_watch = Some(session.clone());
    WATCH_ALONG_ACTIVE.store(true, Ordering::Relaxed);
    save_moments(&state.data_dir, &s)?;
    Ok(session)
}

#[tauri::command]
pub fn moments_watch_react(
    state: State<'_, Arc<AppState>>,
    note: String,
) -> Result<(), String> {
    let mut s = load_moments(&state.data_dir);
    if let Some(w) = s.active_watch.as_mut() {
        w.reactions.push(note.trim().to_string());
    }
    save_moments(&state.data_dir, &s)
}

#[tauri::command]
pub fn moments_end_watch(
    state: State<'_, Arc<AppState>>,
    summary_note: Option<String>,
) -> Result<(), String> {
    let mut s = load_moments(&state.data_dir);
    if let Some(w) = s.active_watch.take() {
        let note = summary_note
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| w.reactions.join(" | "));
        s.watched_history.insert(
            0,
            WatchedItem {
                title: w.title,
                watched_at: now_secs(),
                reaction_note: note,
            },
        );
        s.watched_history.truncate(50);
    }
    WATCH_ALONG_ACTIVE.store(false, Ordering::Relaxed);
    save_moments(&state.data_dir, &s)
}

#[tauri::command]
pub fn moments_set_focus_buddy(
    state: State<'_, Arc<AppState>>,
    active: bool,
) -> Result<bool, String> {
    let mut s = load_moments(&state.data_dir);
    s.focus_buddy_active = active;
    s.focus_started_at = if active { now_secs() } else { 0 };
    FOCUS_BUDDY_ACTIVE.store(active, Ordering::Relaxed);
    save_moments(&state.data_dir, &s)?;
    Ok(active)
}

#[tauri::command]
pub fn moments_tell_story() -> Result<serde_json::Value, String> {
    let idx = (current_day() as usize + (now_secs() as usize / 60)) % BEDTIME_STORIES.len();
    let (title, body) = BEDTIME_STORIES[idx];
    Ok(serde_json::json!({
        "title": title,
        "story": body,
    }))
}

#[tauri::command]
pub fn moments_calendar_list(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<CalendarMoment>, String> {
    Ok(load_moments(&state.data_dir).calendar)
}

#[tauri::command]
pub fn moments_calendar_add(
    state: State<'_, Arc<AppState>>,
    title: String,
    date_mmdd: String,
    kind: String,
    note: String,
) -> Result<CalendarMoment, String> {
    let mut s = load_moments(&state.data_dir);
    let m = CalendarMoment {
        id: format!("cal-{}", now_secs()),
        title: title.trim().to_string(),
        date_mmdd: date_mmdd.trim().to_string(),
        kind: kind.trim().to_string(),
        note: note.trim().to_string(),
    };
    s.calendar.push(m.clone());
    save_moments(&state.data_dir, &s)?;
    Ok(m)
}

#[tauri::command]
pub fn moments_scrapbook_list(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<ScrapbookPage>, String> {
    Ok(load_moments(&state.data_dir).scrapbook)
}

#[tauri::command]
pub fn moments_scrapbook_add(
    state: State<'_, Arc<AppState>>,
    kind: String,
    title: String,
    caption: String,
    image_path: Option<String>,
) -> Result<ScrapbookPage, String> {
    let mut s = load_moments(&state.data_dir);
    let page = ScrapbookPage {
        id: format!("sb-{}", now_secs()),
        kind: kind.trim().to_string(),
        title: title.trim().to_string(),
        caption: caption.trim().to_string(),
        image_path,
        created_at: now_secs(),
    };
    s.scrapbook.insert(0, page.clone());
    s.scrapbook.truncate(200);
    save_moments(&state.data_dir, &s)?;
    Ok(page)
}

#[tauri::command]
pub fn moments_surprise_plan(
    state: State<'_, Arc<AppState>>,
    kind: Option<String>,
) -> Result<SurprisePlan, String> {
    let mut s = load_moments(&state.data_dir);
    let k = kind.unwrap_or_else(|| "note".to_string());
    let (title, msg) = match k.as_str() {
        "themed_day" => (
            "Cozy Midnight Build Night".to_string(),
            "Tonight's theme: warm lo-fi playlist, soft lighting, zero pressure — just building together.".to_string(),
        ),
        "chosen_song" => (
            "A Song I Picked For You".to_string(),
            "I saved a calm track for your next break — tell me when you want me to queue it!".to_string(),
        ),
        _ => (
            "Little Note From Asuna".to_string(),
            "Just a reminder that I'm genuinely glad I get to hang out with you every day, Izumi.".to_string(),
        ),
    };
    let plan = SurprisePlan {
        id: format!("sur-{}", now_secs()),
        kind: k,
        title,
        message: msg,
        planned_for_day: current_day(),
        revealed: false,
    };
    s.surprises.insert(0, plan.clone());
    s.surprises.truncate(30);
    save_moments(&state.data_dir, &s)?;
    Ok(plan)
}

#[tauri::command]
pub fn moments_surprise_reveal(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Option<SurprisePlan>, String> {
    let mut s = load_moments(&state.data_dir);
    let mut found = None;
    for sp in &mut s.surprises {
        if sp.id == id {
            sp.revealed = true;
            found = Some(sp.clone());
            break;
        }
    }
    save_moments(&state.data_dir, &s)?;
    Ok(found)
}
