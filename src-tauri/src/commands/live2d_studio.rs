use crate::AppState;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::State;

fn active_model_slot() -> &'static Mutex<String> {
    static SLOT: OnceLock<Mutex<String>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(String::new()))
}

#[tauri::command]
pub fn live2d_set_active_model(model_id: String) -> Result<(), String> {
    if let Ok(mut guard) = active_model_slot().lock() {
        *guard = model_id;
    }
    Ok(())
}

pub fn get_active_model_id() -> Option<String> {
    active_model_slot()
        .lock()
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn get_choreography_mode(data_dir: &Path, model_id: &str) -> String {
    let Ok(dir) = studio_model_dir(data_dir, model_id) else {
        return "auto".into();
    };
    let path = dir.join("overrides.json");
    let Ok(raw) = fs::read_to_string(&path) else {
        return "auto".into();
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return "auto".into();
    };
    match val
        .get("choreographyMode")
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
    {
        "subtle" => "subtle".into(),
        "manual" => "manual".into(),
        _ => "auto".into(),
    }
}

pub fn save_custom_motion_raw(
    data_dir: &Path,
    model_id: &str,
    name: &str,
    json: &Value,
) -> Result<(), String> {
    let version = json.get("Version").and_then(|v| v.as_i64()).unwrap_or(0);
    if version != 3 {
        return Err("Custom motion must have Version == 3".into());
    }
    if !json.get("Curves").is_some_and(|v| v.is_array()) {
        return Err("Custom motion must include a Curves array".into());
    }
    let duration = json
        .get("Meta")
        .and_then(|m| m.get("Duration"))
        .and_then(|d| d.as_f64())
        .unwrap_or(0.0);
    if !(duration > 0.0 && duration <= 30.0) {
        return Err("Custom motion Duration must be between 0 and 30 seconds".into());
    }
    let safe_name = sanitize_segment(name)?;
    let dir = studio_model_dir(data_dir, model_id)?.join("motions");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let body = serde_json::to_string_pretty(json).map_err(|e| e.to_string())?;
    fs::write(dir.join(format!("{safe_name}.motion3.json")), body).map_err(|e| e.to_string())
}

fn sanitize_segment(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Identifier cannot be empty".into());
    }
    if trimmed.contains("..") || trimmed.contains('/') || trimmed.contains('\\') {
        return Err("Invalid path segment".into());
    }
    let clean: String = trimmed
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.trim_matches('_').to_string();
    if clean.is_empty() {
        return Err("Identifier contained no valid characters".into());
    }
    Ok(clean)
}

fn studio_model_dir(data_dir: &Path, model_id: &str) -> Result<PathBuf, String> {
    let safe_id = sanitize_segment(model_id)?;
    Ok(data_dir.join("live2d_studio").join(safe_id))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomAssetEntry {
    pub name: String,
    pub json: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomAssetsList {
    pub motions: Vec<CustomAssetEntry>,
    pub expressions: Vec<CustomAssetEntry>,
}

#[tauri::command]
pub fn live2d_save_catalog(
    state: State<Arc<AppState>>,
    model_id: String,
    catalog_json: Value,
) -> Result<(), String> {
    let dir = studio_model_dir(&state.data_dir, &model_id)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let body = serde_json::to_string_pretty(&catalog_json).map_err(|e| e.to_string())?;
    fs::write(dir.join("catalog.json"), body).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn live2d_get_catalog(
    state: State<Arc<AppState>>,
    model_id: String,
) -> Result<Option<Value>, String> {
    let path = studio_model_dir(&state.data_dir, &model_id)?.join("catalog.json");
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(Some(val))
}

#[tauri::command]
pub fn live2d_save_overrides(
    state: State<Arc<AppState>>,
    model_id: String,
    overrides_json: Value,
) -> Result<(), String> {
    let dir = studio_model_dir(&state.data_dir, &model_id)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("overrides.json");
    let merged = if let (Some(new_obj), Ok(raw)) = (
        overrides_json.as_object(),
        fs::read_to_string(&path),
    ) {
        if let Ok(mut existing) = serde_json::from_str::<Value>(&raw) {
            if let Some(ex_obj) = existing.as_object_mut() {
                for (k, v) in new_obj {
                    ex_obj.insert(k.clone(), v.clone());
                }
                existing
            } else {
                overrides_json
            }
        } else {
            overrides_json
        }
    } else {
        overrides_json
    };
    let body = serde_json::to_string_pretty(&merged).map_err(|e| e.to_string())?;
    fs::write(path, body).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn live2d_get_overrides(
    state: State<Arc<AppState>>,
    model_id: String,
) -> Result<Option<Value>, String> {
    let path = studio_model_dir(&state.data_dir, &model_id)?.join("overrides.json");
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(Some(val))
}

fn read_asset_folder(dir: &Path, suffix: &str) -> Vec<CustomAssetEntry> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !fname.ends_with(suffix) {
            continue;
        }
        let stem = fname.trim_end_matches(suffix).to_string();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(json) = serde_json::from_str::<Value>(&raw) {
                out.push(CustomAssetEntry { name: stem, json });
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

#[tauri::command]
pub fn live2d_list_custom_assets(
    state: State<Arc<AppState>>,
    model_id: String,
) -> Result<CustomAssetsList, String> {
    let dir = studio_model_dir(&state.data_dir, &model_id)?;
    let motions = read_asset_folder(&dir.join("motions"), ".motion3.json");
    let expressions = read_asset_folder(&dir.join("expressions"), ".exp3.json");
    Ok(CustomAssetsList {
        motions,
        expressions,
    })
}

#[tauri::command]
pub fn live2d_save_custom_motion(
    state: State<Arc<AppState>>,
    model_id: String,
    name: String,
    json: Value,
) -> Result<(), String> {
    let version = json.get("Version").and_then(|v| v.as_i64()).unwrap_or(0);
    if version != 3 {
        return Err("Custom motion must have Version == 3".into());
    }
    if !json.get("Curves").is_some_and(|v| v.is_array()) {
        return Err("Custom motion must include a Curves array".into());
    }
    let duration = json
        .get("Meta")
        .and_then(|m| m.get("Duration"))
        .and_then(|d| d.as_f64())
        .unwrap_or(0.0);
    if !(duration > 0.0 && duration <= 30.0) {
        return Err("Custom motion Duration must be between 0 and 30 seconds".into());
    }

    let safe_name = sanitize_segment(&name)?;
    let dir = studio_model_dir(&state.data_dir, &model_id)?.join("motions");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let body = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
    fs::write(dir.join(format!("{safe_name}.motion3.json")), body).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn live2d_save_custom_expression(
    state: State<Arc<AppState>>,
    model_id: String,
    name: String,
    json: Value,
) -> Result<(), String> {
    let kind = json.get("Type").and_then(|v| v.as_str()).unwrap_or("");
    if kind != "Live2D Expression" {
        return Err("Custom expression must have Type == 'Live2D Expression'".into());
    }
    if !json.get("Parameters").is_some_and(|v| v.is_array()) {
        return Err("Custom expression must include a Parameters array".into());
    }

    let safe_name = sanitize_segment(&name)?;
    let dir = studio_model_dir(&state.data_dir, &model_id)?.join("expressions");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let body = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
    fs::write(dir.join(format!("{safe_name}.exp3.json")), body).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn live2d_delete_custom_asset(
    state: State<Arc<AppState>>,
    model_id: String,
    kind: String,
    name: String,
) -> Result<(), String> {
    let safe_name = sanitize_segment(&name)?;
    let dir = studio_model_dir(&state.data_dir, &model_id)?;
    let path = match kind.as_str() {
        "motion" => dir.join("motions").join(format!("{safe_name}.motion3.json")),
        "expression" => dir
            .join("expressions")
            .join(format!("{safe_name}.exp3.json")),
        _ => return Err("Asset kind must be 'motion' or 'expression'".into()),
    };
    if path.exists() {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Compact token-friendly Live2D context string for `chat.rs` system prompt injection.
pub fn format_live2d_context(data_dir: &Path, active_model_id: &str) -> String {
    let mode = get_choreography_mode(data_dir, active_model_id);
    if mode == "manual" {
        return String::new();
    }
    let Ok(dir) = studio_model_dir(data_dir, active_model_id) else {
        return String::new();
    };
    let catalog_path = dir.join("catalog.json");
    let Ok(raw) = fs::read_to_string(&catalog_path) else {
        return String::new();
    };
    let Ok(cat) = serde_json::from_str::<Value>(&raw) else {
        return String::new();
    };

    let model_name = cat
        .get("modelName")
        .and_then(|v| v.as_str())
        .unwrap_or(active_model_id);
    let mut lines = vec![format!("## Live2D Body Controls (active model: {model_name}, mode: {mode})")];
    if let Some(exprs) = cat.get("expressions").and_then(|v| v.as_array()) {
        let names: Vec<&str> = exprs
            .iter()
            .filter_map(|e| e.get("name").and_then(|s| s.as_str()))
            .take(24)
            .collect();
        if !names.is_empty() {
            lines.push(format!("Expressions: {}", names.join(", ")));
        }
    }
    if let Some(groups) = cat.get("motionGroups").and_then(|v| v.as_object()) {
        let parts: Vec<String> = groups
            .iter()
            .take(16)
            .map(|(k, v)| format!("{k}({})", v.as_u64().unwrap_or(0)))
            .collect();
        if !parts.is_empty() {
            lines.push(format!("Motions: {}", parts.join(", ")));
        }
    }
    lines.push("Built-in gestures: wave, nod, double_nod, head_shake, curious_tilt, shy_lookaway, pout, smirk_lean, laugh_bounce, excited_jump, sleepy_droop, yawn_stretch, surprised_jump, headpat_melt, angry_huff, happy_sway, victory_cheer, error_wince, glance_camera, thinking_chin".into());
    let custom_motions = read_asset_folder(&dir.join("motions"), ".motion3.json");
    if !custom_motions.is_empty() {
        let names: Vec<&str> = custom_motions.iter().map(|m| m.name.as_str()).take(16).collect();
        lines.push(format!("Custom motions you saved: {}", names.join(", ")));
    }
    if let Some(props) = cat.get("detectedProps").and_then(|v| v.as_array()) {
        let ids: Vec<String> = props
            .iter()
            .filter_map(|p| {
                let id = p.get("id").and_then(|s| s.as_str())?;
                let min = p.get("min").and_then(|n| n.as_f64()).unwrap_or(0.0);
                let max = p.get("max").and_then(|n| n.as_f64()).unwrap_or(1.0);
                Some(format!("{id} ({min}..{max})"))
            })
            .take(16)
            .collect();
        if !ids.is_empty() {
            lines.push(format!("Toggleable props: {}", ids.join(", ")));
        }
    }
    lines.push("Control tags (hidden from voice/chat): [gesture: name]  [motion: group] or [motion: group:idx]  [toggle: paramId=on|off]  [param: paramId=value]  [part: partId=0..1]".into());
    if mode == "auto" {
        lines.push("To invent a brand-new animation, append <<<motion {json} >>> at the end. Keep choreography natural: 0-2 gestures per reply, match emotional beats, do not spam every sentence.".into());
    } else {
        lines.push("Subtle mode is active: use only gentle gestures (nod, curious_tilt, shy_lookaway, happy_sway) and avoid prop toggles.".into());
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sanitize_segment_rejects_traversal_and_empty() {
        assert!(sanitize_segment("").is_err());
        assert!(sanitize_segment("../evil").is_err());
        assert!(sanitize_segment("a/b").is_err());
        assert!(sanitize_segment("a\\b").is_err());
        assert_eq!(sanitize_segment("haru_v2-test").unwrap(), "haru_v2-test");
        assert_eq!(sanitize_segment("雪熊企划_八千代辉夜姬").unwrap(), "雪熊企划_八千代辉夜姬");
    }

    #[test]
    fn save_custom_motion_raw_validates_version_and_duration() {
        let tmp = tempfile::TempDir::new().unwrap();
        let bad_ver = json!({
            "Version": 2,
            "Meta": { "Duration": 1.0 },
            "Curves": []
        });
        assert!(save_custom_motion_raw(tmp.path(), "haru", "clip", &bad_ver).is_err());

        let too_long = json!({
            "Version": 3,
            "Meta": { "Duration": 45.0 },
            "Curves": []
        });
        assert!(save_custom_motion_raw(tmp.path(), "haru", "clip", &too_long).is_err());

        let ok_doc = json!({
            "Version": 3,
            "Meta": { "Duration": 2.0 },
            "Curves": []
        });
        assert!(save_custom_motion_raw(tmp.path(), "haru", "clip", &ok_doc).is_ok());
    }
}
