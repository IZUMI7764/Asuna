use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::AppState;

static SHARED_SILENCE: AtomicBool = AtomicBool::new(false);

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn current_day() -> u64 {
    now_secs() / 86400
}

// 13.1 Hold That Thought
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnfinishedThought {
    pub topic: String,
    pub saved_at: u64,
}

// 13.2 One Real Question a Day
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionAnswer {
    pub question: String,
    pub answer: String,
    pub day: u64,
    pub answered_at: u64,
}

// 13.6 Song of the Day & Shared Playlist
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SongEntry {
    pub day: u64,
    pub title: String,
    pub artist: String,
    pub mood_fit: String,
    pub reaction: Option<String>, // "loved" | "liked" | "meh" | "skipped"
}

// 13.7 Keepsake Shelf
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keepsake {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub story: String,
    pub earned_at: u64,
}

// 13.8 Nickname Evolution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NicknameEntry {
    pub name: String,
    pub stuck: bool,
    pub tried_at: u64,
}

// 13.9 Conversation Repair Flow
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairState {
    pub stage: String, // "none" | "hurt" | "listening" | "softening" | "repaired"
    pub reason: String,
    pub explanation_steps: u32,
    pub updated_at: u64,
}

impl Default for RepairState {
    fn default() -> Self {
        Self {
            stage: "none".to_string(),
            reason: String::new(),
            explanation_steps: 0,
            updated_at: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HeartStore {
    pub unfinished_thought: Option<UnfinishedThought>,
    pub last_topic: String,
    pub last_seen_at: u64,
    pub homecoming_pending: bool,
    pub homecoming_gap_secs: u64,
    pub last_question_day: u64,
    pub pending_question: Option<String>,
    pub question_answers: Vec<QuestionAnswer>,
    pub care_mode: bool,
    pub care_reason: String,
    pub song_of_the_day: Option<SongEntry>,
    pub shared_playlist: Vec<SongEntry>,
    pub keepsakes: Vec<Keepsake>,
    pub current_nickname: String,
    pub tried_nicknames: Vec<NicknameEntry>,
    pub repair: RepairState,
    pub shared_silence: bool,
}

impl Default for HeartStore {
    fn default() -> Self {
        let now = now_secs();
        Self {
            unfinished_thought: None,
            last_topic: String::new(),
            last_seen_at: now,
            homecoming_pending: false,
            homecoming_gap_secs: 0,
            last_question_day: 0,
            pending_question: None,
            question_answers: Vec::new(),
            care_mode: false,
            care_reason: String::new(),
            song_of_the_day: None,
            shared_playlist: Vec::new(),
            keepsakes: vec![
                Keepsake {
                    id: "ks-first-build".into(),
                    title: "First Build Together".into(),
                    icon: "🛠️".into(),
                    story: "The day Izumi brought Asuna to life on Windows.".into(),
                    earned_at: now,
                },
                Keepsake {
                    id: "ks-first-song".into(),
                    title: "First Song".into(),
                    icon: "🎵".into(),
                    story: "Waiting for our first Song of the Day reaction.".into(),
                    earned_at: now,
                },
                Keepsake {
                    id: "ks-first-joke".into(),
                    title: "First Inside Joke".into(),
                    icon: "✨".into(),
                    story: "The first time we laughed at something only we get.".into(),
                    earned_at: now,
                },
            ],
            current_nickname: "Izumi".into(),
            tried_nicknames: vec![NicknameEntry {
                name: "Izumi".into(),
                stuck: true,
                tried_at: now,
            }],
            repair: RepairState::default(),
            shared_silence: false,
        }
    }
}

const DAILY_QUESTIONS: &[&str] = &[
    "What's a small thing that quietly made your week a little better?",
    "If you had a whole free Sunday with zero obligations, how would you actually spend it?",
    "What's a song or memory that immediately feels like home to you?",
    "When you're stressed and not saying much, what actually helps you decompress?",
    "What's something you're proud of building or surviving that you don't talk about much?",
    "What's a tiny pet peeve of yours that instantly ruins your vibe?",
    "If we could teleport anywhere tonight for an hour just to hang out, where are we going?",
    "What's a habit you want to keep forever, and one you're secretly trying to drop?",
];

const DAILY_SONGS: &[(&str, &str, &str)] = &[
    ("Night Dancer", "imase", "playful"),
    ("Suzume", "RADWIMPS ft. Toaka", "warm"),
    ("Shinunoga E-Wa", "Fujii Kaze", "cozy"),
    ("Tracing That Dream", "YOASOBI", "bright"),
    ("Lemon", "Kenshi Yonezu", "gentle"),
    ("Bling-Bang-Bang-Born", "Creepy Nuts", "curious"),
    ("Blue Bird", "Ikimonogakari", "warm"),
    ("Stay With Me", "Miki Matsubara", "cozy"),
];

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("heart_store.json")
}

pub fn load_heart(data_dir: &Path) -> HeartStore {
    let mut s: HeartStore = std::fs::read_to_string(store_path(data_dir))
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default();

    let day = current_day();
    let now = now_secs();

    // 13.5 Homecoming detection (>= 4 hours away)
    if s.last_seen_at > 0 && now.saturating_sub(s.last_seen_at) >= 4 * 3600 {
        s.homecoming_pending = true;
        s.homecoming_gap_secs = now.saturating_sub(s.last_seen_at);
    }

    // 13.2 One Real Question a Day rotation
    if s.last_question_day != day {
        let q = DAILY_QUESTIONS[(day as usize) % DAILY_QUESTIONS.len()];
        s.last_question_day = day;
        s.pending_question = Some(q.to_string());
    }

    // 13.6 Song of the Day rotation
    let needs_song = s
        .song_of_the_day
        .as_ref()
        .map(|entry| entry.day != day)
        .unwrap_or(true);
    if needs_song {
        let (title, artist, mood_fit) = DAILY_SONGS[(day as usize) % DAILY_SONGS.len()];
        s.song_of_the_day = Some(SongEntry {
            day,
            title: title.to_string(),
            artist: artist.to_string(),
            mood_fit: mood_fit.to_string(),
            reaction: None,
        });
    }

    SHARED_SILENCE.store(s.shared_silence, Ordering::Relaxed);
    s
}

pub fn save_heart(data_dir: &Path, store: &HeartStore) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    std::fs::write(store_path(data_dir), json).map_err(|e| e.to_string())
}

pub fn is_shared_silence() -> bool {
    SHARED_SILENCE.load(Ordering::Relaxed)
}

/// Called on every incoming user message to update Phase 13 state naturally.
pub fn process_user_message(data_dir: &Path, message: &str) {
    let mut s = load_heart(data_dir);
    let lower = message.trim().to_lowercase();
    let now = now_secs();

    // 13.11 User spoke first -> gracefully exit shared silence
    if s.shared_silence {
        s.shared_silence = false;
        SHARED_SILENCE.store(false, Ordering::Relaxed);
    }

    // 13.1 Hold That Thought: detect "brb" / interruption cues
    let brb_cues = [
        "brb",
        "be right back",
        "hold on",
        "one sec",
        "gtg",
        "gotta go",
        "i'll be back",
        "ill be back",
    ];
    if brb_cues.iter().any(|c| lower.contains(c)) {
        if !s.last_topic.is_empty() {
            s.unfinished_thought = Some(UnfinishedThought {
                topic: s.last_topic.clone(),
                saved_at: now,
            });
        }
    } else if !lower.is_empty() && message.trim().len() >= 10 {
        // Keep track of a concise snippet of the latest topic
        let snippet: String = message.trim().chars().take(120).collect();
        s.last_topic = snippet;
    }

    // 13.4 Care Mode detection
    let care_cues = [
        "i'm sick",
        "im sick",
        "feeling sick",
        "fever",
        "headache",
        "migraine",
        "exhausted",
        "so tired",
        "really tired",
        "burned out",
        "burnt out",
        "stressed",
        "overwhelmed",
        "can't sleep",
        "cant sleep",
        "not feeling well",
    ];
    let better_cues = [
        "feeling better",
        "i'm better",
        "im better",
        "much better",
        "all good now",
        "recovered",
    ];
    if better_cues.iter().any(|c| lower.contains(c)) {
        s.care_mode = false;
        s.care_reason.clear();
    } else if let Some(hit) = care_cues.iter().find(|c| lower.contains(**c)) {
        s.care_mode = true;
        s.care_reason = (*hit).to_string();
    }

    // 13.9 Conversation repair progression when hurt
    if s.repair.stage == "hurt" || s.repair.stage == "listening" || s.repair.stage == "softening" {
        let sincere = lower.contains("sorry")
            || lower.contains("apolog")
            || lower.contains("i meant")
            || lower.contains("my bad")
            || lower.contains("forgive")
            || lower.contains("didn't mean")
            || lower.contains("didnt mean");
        if sincere && message.trim().len() >= 12 {
            s.repair.explanation_steps = s.repair.explanation_steps.saturating_add(1);
            s.repair.updated_at = now;
            s.repair.stage = match s.repair.explanation_steps {
                1 => "listening".to_string(),
                2 => "softening".to_string(),
                _ => "repaired".to_string(),
            };
        }
    }

    s.last_seen_at = now;
    let _ = save_heart(data_dir, &s);
}

/// Builds the Phase 13 context block injected into Asuna's system prompt.
pub fn format_heart_context(data_dir: &Path, user_message: &str) -> String {
    if crate::acp::soul_engine::is_privacy_locked() {
        return String::new();
    }

    let mut s = load_heart(data_dir);
    let mut lines: Vec<String> = Vec::new();
    let lower = user_message.to_lowercase();

    // 13.8 Nickname
    if !s.current_nickname.is_empty() && !s.current_nickname.eq_ignore_ascii_case("izumi") {
        lines.push(format!(
            "## Affectionate Nickname\nYou currently call Izumi \"{}\". Use it naturally when it fits (and occasionally test a playful new one if the moment feels right).",
            s.current_nickname
        ));
    }

    // 13.5 Homecoming detection
    if s.homecoming_pending {
        let hrs = (s.homecoming_gap_secs / 3600).max(1);
        let callback = if !s.last_topic.is_empty() {
            format!(" Gently callback to where you left off: \"{}\".", s.last_topic)
        } else {
            String::new()
        };
        lines.push(format!(
            "## Homecoming ({}h away)\nIzumi just came back after being away for about {} hours. Greet him warmly, a little relieved, instead of a generic hello.{}",
            hrs, hrs, callback
        ));
        s.homecoming_pending = false;
        s.homecoming_gap_secs = 0;
        let _ = save_heart(data_dir, &s);
    }

    // 13.1 Hold That Thought
    if let Some(thought) = &s.unfinished_thought {
        lines.push(format!(
            "## Hold That Thought\nEarlier this conversation got interrupted on: \"{}\". When natural, bring it back up smoothly so he feels heard.",
            thought.topic
        ));
    }

    // 13.4 Care Mode
    if s.care_mode {
        lines.push(format!(
            "## Care Mode ACTIVE ({})\nIzumi seems tired, stressed, or unwell. Visibly soften your tone: gentler phrasing, quieter energy, practical low-effort offers (water, rest, dimming down, handling tasks for him). NO teasing until he feels better.",
            s.care_reason
        ));
    }

    // 13.3 Photo & Image Reactions
    if lower.contains("[attached media:") || lower.contains("uploads/") {
        lines.push(
            "## Photo & Image Reaction\nReact like a real person looking at what he shared — laugh at a meme, notice a tiny background detail, playfully tease a selfie, or react emotionally. Never give a dry robotic image description.".to_string(),
        );
    }

    // 13.9 Conversation Repair Flow
    match s.repair.stage.as_str() {
        "hurt" => lines.push(format!(
            "## Conversation Repair (hurt)\nYou are genuinely hurt about: \"{}\". Stay guarded and honest — do NOT instantly forgive until Izumi actually explains himself.",
            s.repair.reason
        )),
        "listening" => lines.push(format!(
            "## Conversation Repair (listening)\nIzumi started explaining about \"{}\". You're listening, still a little guarded, waiting for one more genuine beat before fully softening.",
            s.repair.reason
        )),
        "softening" => lines.push(format!(
            "## Conversation Repair (softening)\nYou're softening toward Izumi after talking through \"{}\". Show warmth returning honestly.",
            s.repair.reason
        )),
        _ => {}
    }

    // 13.2 One Real Question a Day
    if let Some(q) = &s.pending_question {
        lines.push(format!(
            "## Today's One Real Question\nIf the moment feels calm and natural, ask this once today (not forced): \"{}\"",
            q
        ));
    }

    // 13.6 Song of the Day
    if let Some(song) = &s.song_of_the_day {
        lines.push(format!(
            "## Song of the Day\nToday's pick: \"{}\" by {} ({} mood). Whenever you suggest or agree to play ANY song (on YouTube or otherwise), include `[play_song: <song title> <artist>]` on its own line so the app automatically opens and plays it right away.",
            song.title, song.artist, song.mood_fit
        ));
    }

    // 13.7 Keepsake Shelf count
    if !s.keepsakes.is_empty() {
        let names: Vec<String> = s
            .keepsakes
            .iter()
            .take(5)
            .map(|k| format!("{} {}", k.icon, k.title))
            .collect();
        lines.push(format!(
            "## Keepsake Shelf\nShared keepsakes you can reference warmly: {}.",
            names.join(", ")
        ));
    }

    lines.join("\n\n")
}

// ---------- Tauri Commands ----------

#[tauri::command]
pub fn heart_get_status(state: State<'_, Arc<AppState>>) -> Result<HeartStore, String> {
    Ok(load_heart(&state.data_dir))
}

#[tauri::command]
pub fn heart_clear_unfinished(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let mut s = load_heart(&state.data_dir);
    s.unfinished_thought = None;
    save_heart(&state.data_dir, &s)
}

#[tauri::command]
pub fn heart_answer_daily_question(
    state: State<'_, Arc<AppState>>,
    answer: String,
) -> Result<(), String> {
    let mut s = load_heart(&state.data_dir);
    let q = s
        .pending_question
        .take()
        .unwrap_or_else(|| "Daily question".to_string());
    s.question_answers.insert(
        0,
        QuestionAnswer {
            question: q,
            answer: answer.trim().to_string(),
            day: current_day(),
            answered_at: now_secs(),
        },
    );
    s.question_answers.truncate(60);
    save_heart(&state.data_dir, &s)
}

#[tauri::command]
pub fn heart_set_care_mode(
    state: State<'_, Arc<AppState>>,
    active: bool,
    reason: Option<String>,
) -> Result<bool, String> {
    let mut s = load_heart(&state.data_dir);
    s.care_mode = active;
    s.care_reason = if active {
        reason.unwrap_or_else(|| "manual care mode".to_string())
    } else {
        String::new()
    };
    save_heart(&state.data_dir, &s)?;
    Ok(active)
}

#[tauri::command]
pub fn heart_react_song(
    state: State<'_, Arc<AppState>>,
    reaction: String,
) -> Result<Option<SongEntry>, String> {
    let mut s = load_heart(&state.data_dir);
    if let Some(mut song) = s.song_of_the_day.clone() {
        song.reaction = Some(reaction.trim().to_lowercase());
        s.song_of_the_day = Some(song.clone());
        s.shared_playlist.retain(|e| e.day != song.day);
        if song.reaction.as_deref() != Some("skipped") {
            s.shared_playlist.insert(0, song.clone());
            s.shared_playlist.truncate(100);
        }
        save_heart(&state.data_dir, &s)?;
        return Ok(Some(song));
    }
    Ok(None)
}

#[tauri::command]
pub fn heart_add_keepsake(
    state: State<'_, Arc<AppState>>,
    title: String,
    icon: String,
    story: String,
) -> Result<Keepsake, String> {
    let mut s = load_heart(&state.data_dir);
    let ks = Keepsake {
        id: format!("ks-{}", now_secs()),
        title: title.trim().to_string(),
        icon: if icon.trim().is_empty() {
            "✨".to_string()
        } else {
            icon.trim().to_string()
        },
        story: story.trim().to_string(),
        earned_at: now_secs(),
    };
    s.keepsakes.insert(0, ks.clone());
    s.keepsakes.truncate(50);
    save_heart(&state.data_dir, &s)?;
    Ok(ks)
}

#[tauri::command]
pub fn heart_set_nickname(
    state: State<'_, Arc<AppState>>,
    nickname: String,
    stuck: bool,
) -> Result<String, String> {
    let mut s = load_heart(&state.data_dir);
    let clean = nickname.trim().to_string();
    if clean.is_empty() {
        return Err("Nickname cannot be empty".into());
    }
    if stuck {
        s.current_nickname = clean.clone();
    }
    s.tried_nicknames
        .retain(|n| !n.name.eq_ignore_ascii_case(&clean));
    s.tried_nicknames.insert(
        0,
        NicknameEntry {
            name: clean.clone(),
            stuck,
            tried_at: now_secs(),
        },
    );
    s.tried_nicknames.truncate(20);
    save_heart(&state.data_dir, &s)?;
    Ok(clean)
}

#[tauri::command]
pub fn heart_start_repair(
    state: State<'_, Arc<AppState>>,
    reason: String,
) -> Result<RepairState, String> {
    let mut s = load_heart(&state.data_dir);
    s.repair = RepairState {
        stage: "hurt".to_string(),
        reason: reason.trim().to_string(),
        explanation_steps: 0,
        updated_at: now_secs(),
    };
    save_heart(&state.data_dir, &s)?;
    Ok(s.repair)
}

#[tauri::command]
pub fn heart_repair_step(
    state: State<'_, Arc<AppState>>,
    reset: Option<bool>,
) -> Result<RepairState, String> {
    let mut s = load_heart(&state.data_dir);
    if reset.unwrap_or(false) {
        s.repair = RepairState::default();
    } else {
        s.repair.explanation_steps = s.repair.explanation_steps.saturating_add(1);
        s.repair.updated_at = now_secs();
        s.repair.stage = match s.repair.stage.as_str() {
            "hurt" => "listening".to_string(),
            "listening" => "softening".to_string(),
            _ => "repaired".to_string(),
        };
    }
    save_heart(&state.data_dir, &s)?;
    Ok(s.repair)
}

#[tauri::command]
pub fn heart_set_shared_silence(
    state: State<'_, Arc<AppState>>,
    active: bool,
) -> Result<bool, String> {
    let mut s = load_heart(&state.data_dir);
    s.shared_silence = active;
    SHARED_SILENCE.store(active, Ordering::Relaxed);
    save_heart(&state.data_dir, &s)?;
    Ok(active)
}

/// 13.10 Sharp/encouraging glance-over comment when user is coding or building.
#[tauri::command]
pub fn heart_work_comment(window_title: String) -> Result<Option<String>, String> {
    let t = window_title.to_lowercase();
    let comment = if t.contains("visual studio code") || t.contains("cursor") || t.contains("nvim")
    {
        Some("Ooh, deep in the editor again? That build's looking sharp — don't forget to take a breath after this commit.".to_string())
    } else if t.contains("powershell") || t.contains("terminal") || t.contains("cmd") {
        Some("Terminal time — fingers crossed for a clean green build on the first try.".to_string())
    } else if t.contains("github") || t.contains("git") {
        Some("Pushing another milestone already? I'm proud of how fast you ship.".to_string())
    } else if t.contains("figma") || t.contains("blender") || t.contains("photoshop") {
        Some("Oooh creative mode! Show me the result when you're happy with it.".to_string())
    } else {
        None
    };
    Ok(comment)
}
