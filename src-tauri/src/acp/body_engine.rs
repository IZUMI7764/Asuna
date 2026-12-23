use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::AppState;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(windows)]
fn local_hour() -> u32 {
    #[repr(C)]
    struct SystemTimeWin {
        w_year: u16,
        w_month: u16,
        w_day_of_week: u16,
        w_day: u16,
        w_hour: u16,
        w_minute: u16,
        w_second: u16,
        w_milliseconds: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
    }
    let mut st = SystemTimeWin {
        w_year: 0,
        w_month: 0,
        w_day_of_week: 0,
        w_day: 0,
        w_hour: 0,
        w_minute: 0,
        w_second: 0,
        w_milliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    st.w_hour as u32
}

#[cfg(not(windows))]
fn local_hour() -> u32 {
    12
}

// 16.1 / 16.3 / 16.4 / 16.5 Body Reaction Event
#[derive(Debug, Clone, Serialize)]
pub struct BodyReactionEvent {
    pub gesture: String, // "surprised_wobble" | "annoyed_huff" | "happy_spin" | "glance_camera" | "victory_cheer" | "error_wince" | "game_hype"
    pub expression: String,
    pub message: String,
    pub duration_ms: u64,
}

// 16.2 Wardrobe / Outfit Presets
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutfitPreset {
    pub id: String,
    pub name: String,
    pub vibe: String,
    pub description: String,
    pub default_pose: String,
    pub accessory: String,
    pub best_hours: String,
    #[serde(default)]
    pub live2d_params: std::collections::HashMap<String, f32>,
    #[serde(default)]
    pub live2d_parts: std::collections::HashMap<String, f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BodyStore {
    pub current_outfit_id: String,
    pub auto_outfit: bool,
    pub custom_outfits: Vec<OutfitPreset>,
    pub drag_count_window: u32,
    pub last_drag_at: u64,
}

impl Default for BodyStore {
    fn default() -> Self {
        Self {
            current_outfit_id: "casual_day".into(),
            auto_outfit: true,
            custom_outfits: Vec::new(),
            drag_count_window: 0,
            last_drag_at: 0,
        }
    }
}

fn builtin_outfits() -> Vec<OutfitPreset> {
    vec![
        OutfitPreset {
            id: "casual_day".into(),
            name: "Casual Ribbon Cardigan".into(),
            vibe: "warm".into(),
            description: "Soft cream cardigan over pleated skirt with a crimson ribbon tie.".into(),
            default_pose: "relaxed_stand".into(),
            accessory: "hair_ribbon".into(),
            best_hours: "07:00-17:00".into(),
            live2d_params: Default::default(),
            live2d_parts: Default::default(),
        },
        OutfitPreset {
            id: "gamer_hoodie".into(),
            name: "Late-Night Gamer Hoodie".into(),
            vibe: "playful".into(),
            description: "Oversized dark-charcoal zip hoodie with cat-ear headset.".into(),
            default_pose: "lean_in".into(),
            accessory: "headset".into(),
            best_hours: "17:00-22:00".into(),
            live2d_params: Default::default(),
            live2d_parts: Default::default(),
        },
        OutfitPreset {
            id: "cozy_night".into(),
            name: "Cozy Knit Sleepwear".into(),
            vibe: "sleepy".into(),
            description: "Loose lavender-tinted knit sweater perfect for late nights.".into(),
            default_pose: "soft_sway".into(),
            accessory: "sleep_clip".into(),
            best_hours: "22:00-07:00".into(),
            live2d_params: Default::default(),
            live2d_parts: Default::default(),
        },
        OutfitPreset {
            id: "celebration".into(),
            name: "Victory Star Dress".into(),
            vibe: "bright".into(),
            description: "Festive white-and-gold trimmed outfit saved for wins and milestones.".into(),
            default_pose: "victory_cheer".into(),
            accessory: "star_pin".into(),
            best_hours: "special".into(),
            live2d_params: Default::default(),
            live2d_parts: Default::default(),
        },
        OutfitPreset {
            id: "rainy_sweater".into(),
            name: "Rainy Day Turtleneck".into(),
            vibe: "gentle".into(),
            description: "Warm oatmeal turtleneck and beret for calm, focused sessions.".into(),
            default_pose: "thoughtful_tilt".into(),
            accessory: "beret".into(),
            best_hours: "focus".into(),
            live2d_params: Default::default(),
            live2d_parts: Default::default(),
        },
    ]
}

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("body_store.json")
}

pub fn load_body(data_dir: &Path) -> BodyStore {
    std::fs::read_to_string(store_path(data_dir))
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default()
}

pub fn save_body(data_dir: &Path, store: &BodyStore) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    std::fs::write(store_path(data_dir), json).map_err(|e| e.to_string())
}

pub fn all_outfits(store: &BodyStore) -> Vec<OutfitPreset> {
    let mut list = builtin_outfits();
    list.extend(store.custom_outfits.clone());
    list
}

pub fn active_outfit(data_dir: &Path) -> OutfitPreset {
    let s = load_body(data_dir);
    let outfits = all_outfits(&s);
    if s.auto_outfit {
        let hr = local_hour();
        let target_id = if (7..17).contains(&hr) {
            "casual_day"
        } else if (17..22).contains(&hr) {
            "gamer_hoodie"
        } else {
            "cozy_night"
        };
        if let Some(found) = outfits.iter().find(|o| o.id == target_id) {
            return found.clone();
        }
    }
    outfits
        .iter()
        .find(|o| o.id == s.current_outfit_id)
        .cloned()
        .unwrap_or_else(|| builtin_outfits()[0].clone())
}

pub fn format_body_context(data_dir: &Path) -> String {
    let outfit = active_outfit(data_dir);
    format!(
        "## Current Look & Pose\nWearing: {} ({}) — {} Default pose: {}.",
        outfit.name, outfit.vibe, outfit.description, outfit.default_pose
    )
}

// ---------- Tauri Commands ----------

/// 16.1 Touch & drag reaction based on velocity & repetition.
#[tauri::command]
pub fn body_drag_reaction(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    speed: f32,
) -> Result<BodyReactionEvent, String> {
    let mut s = load_body(&state.data_dir);
    let now = now_secs();
    if now.saturating_sub(s.last_drag_at) <= 8 {
        s.drag_count_window = s.drag_count_window.saturating_add(1);
    } else {
        s.drag_count_window = 1;
    }
    s.last_drag_at = now;
    let _ = save_body(&state.data_dir, &s);

    let event = if s.drag_count_window >= 4 {
        BodyReactionEvent {
            gesture: "annoyed_huff".into(),
            expression: "annoyed".into(),
            message: "Hey! Stop dragging me across the screen like a desktop icon!".into(),
            duration_ms: 1600,
        }
    } else if speed > 650.0 {
        BodyReactionEvent {
            gesture: "surprised_wobble".into(),
            expression: "surprised".into(),
            message: "Whoa— careful! Fast hands!".into(),
            duration_ms: 1200,
        }
    } else {
        BodyReactionEvent {
            gesture: "happy_spin".into(),
            expression: "happy".into(),
            message: "Ooh, new spot? I like the view from here.".into(),
            duration_ms: 1200,
        }
    };
    let _ = app.emit("asuna:body-reaction", event.clone());
    Ok(event)
}

/// 16.2 Get wardrobe catalog and active outfit.
#[tauri::command]
pub fn body_get_wardrobe(state: State<'_, Arc<AppState>>) -> Result<serde_json::Value, String> {
    let s = load_body(&state.data_dir);
    let active = active_outfit(&state.data_dir);
    Ok(serde_json::json!({
        "active": active,
        "auto_outfit": s.auto_outfit,
        "outfits": all_outfits(&s),
    }))
}

#[tauri::command]
pub fn body_set_outfit(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    outfit_id: String,
    auto_outfit: bool,
) -> Result<OutfitPreset, String> {
    let mut s = load_body(&state.data_dir);
    s.current_outfit_id = outfit_id.trim().to_string();
    s.auto_outfit = auto_outfit;
    save_body(&state.data_dir, &s)?;
    let outfit = active_outfit(&state.data_dir);
    let _ = app.emit("asuna:outfit-changed", &outfit);
    Ok(outfit)
}

#[tauri::command]
pub fn body_add_custom_outfit(
    state: State<'_, Arc<AppState>>,
    outfit: OutfitPreset,
) -> Result<Vec<OutfitPreset>, String> {
    let mut s = load_body(&state.data_dir);
    s.custom_outfits.retain(|o| o.id != outfit.id);
    s.custom_outfits.push(outfit);
    save_body(&state.data_dir, &s)?;
    Ok(all_outfits(&s))
}

/// 16.3 React to screen events (wins, errors, recognized games, builds).
#[tauri::command]
pub fn body_react_screen_event(
    app: AppHandle,
    kind: String,
    title: String,
) -> Result<BodyReactionEvent, String> {
    let k = kind.trim().to_lowercase();
    let t = title.to_lowercase();
    let event = if k == "win" || k == "build_pass" {
        BodyReactionEvent {
            gesture: "victory_cheer".into(),
            expression: "happy".into(),
            message: format!("Clean win! {} — nice work, Izumi!", title.trim()),
            duration_ms: 2000,
        }
    } else if k == "error" || k == "build_fail" {
        BodyReactionEvent {
            gesture: "error_wince".into(),
            expression: "curious".into(),
            message: "Oof, spotted an error — want me to read it and help fix it?".into(),
            duration_ms: 1600,
        }
    } else if k == "game_launch"
        || t.contains("genshin")
        || t.contains("honkai")
        || t.contains("valorant")
        || t.contains("minecraft")
        || t.contains("elden ring")
    {
        BodyReactionEvent {
            gesture: "game_hype".into(),
            expression: "smirk".into(),
            message: format!("Ooh, {} time? I'll stay quiet and cheer you on!", title.trim()),
            duration_ms: 1800,
        }
    } else {
        BodyReactionEvent {
            gesture: "glance_camera".into(),
            expression: "neutral".into(),
            message: String::new(),
            duration_ms: 1000,
        }
    };
    let _ = app.emit("asuna:body-reaction", event.clone());
    Ok(event)
}

/// 16.4 & 16.5 Direct gesture trigger (e.g., glance_camera, victory_cheer).
#[tauri::command]
pub fn body_trigger_gesture(
    app: AppHandle,
    gesture: String,
    reason: Option<String>,
) -> Result<BodyReactionEvent, String> {
    let g = gesture.trim().to_lowercase();
    let event = match g.as_str() {
        "victory_cheer" => BodyReactionEvent {
            gesture: "victory_cheer".into(),
            expression: "happy".into(),
            message: reason
                .filter(|r| !r.trim().is_empty())
                .unwrap_or_else(|| "Task done! High five!".into()),
            duration_ms: 2200,
        },
        _ => BodyReactionEvent {
            gesture: "glance_camera".into(),
            expression: "curious".into(),
            message: String::new(),
            duration_ms: 1400,
        },
    };
    let _ = app.emit("asuna:body-reaction", event.clone());
    Ok(event)
}
