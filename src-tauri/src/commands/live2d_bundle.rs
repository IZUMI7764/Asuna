use crate::commands::require_id;
use crate::AppState;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleFileInfo {
    pub relative_path: String,
    pub kind: String,   // model3 | moc3 | texture | expression | motion | physics | pose | cdi | userdata | vtube | icon | mapping | plugin | pinned_items | other
    pub size_bytes: u64,
    pub status: String, // active | merged | display | metadata | unsupported | unused
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleExpression {
    pub name: String,
    pub file: String,        // relative to model dir (forward slashes)
    pub source: String,      // model3 | vtube | loose
    pub hotkey: Option<String>,
    pub fade_sec: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleMotion {
    pub group: String,
    pub file: String,        // relative to model dir (forward slashes)
    pub source: String,      // model3 | loose
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleCdiEntry {
    pub id: String,
    pub group_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleCdiGroup {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleDisplayInfo {
    pub parameters: Vec<BundleCdiEntry>,
    pub parameter_groups: Vec<BundleCdiGroup>,
    pub parts: Vec<BundleCdiEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleVTubeHotkey {
    pub id: String,
    pub name: String,
    pub action: String,
    pub file: String,
    pub trigger: String,
    pub fade_sec: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleVTubePhysics {
    pub enabled: bool,
    pub fps: Option<i64>,
    pub strength: Option<f64>,
    pub wind: Option<f64>,
    pub drag_strength: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleVTubePosition {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub scale: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleVTubeConfig {
    pub name: String,
    pub icon_file: Option<String>,
    pub position: Option<BundleVTubePosition>,
    pub physics: Option<BundleVTubePhysics>,
    pub hotkeys: Vec<BundleVTubeHotkey>,
    pub lip_sync_outputs: Vec<String>,
    pub eye_blink_outputs: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live2DModelBundle {
    pub model_id: String,
    pub root_dir: String,
    pub model3_file: String,
    pub display_name: String,
    pub icon_file: Option<String>,
    pub is_vts_bundle: bool,
    pub files: Vec<BundleFileInfo>,
    pub expressions: Vec<BundleExpression>,
    pub motions: Vec<BundleMotion>,
    pub cdi: Option<BundleDisplayInfo>,
    pub vtube: Option<BundleVTubeConfig>,
    pub physics_file: Option<String>,
    pub pose_file: Option<String>,
    pub cdi_file: Option<String>,
    pub userdata_file: Option<String>,
    pub textures: Vec<String>,
    pub lip_sync_params: Vec<String>,
    pub eye_blink_params: Vec<String>,
}

fn is_safe_rel(rel: &str) -> bool {
    if rel.trim().is_empty() {
        return false;
    }
    let p = Path::new(rel);
    if p.is_absolute() {
        return false;
    }
    !p.components().any(|c| matches!(c, Component::ParentDir))
}

fn rel_posix(root: &Path, full: &Path) -> String {
    full.strip_prefix(root)
        .unwrap_or(full)
        .to_string_lossy()
        .replace('\\', "/")
}

fn read_json_file(path: &Path) -> Option<Value> {
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    serde_json::from_str(trimmed).ok()
}

fn stem_without_ext(file_name: &str, suffix: &str) -> String {
    let lower = file_name.to_lowercase();
    if lower.ends_with(suffix) {
        file_name[..file_name.len() - suffix.len()].to_string()
    } else {
        file_name.to_string()
    }
}

fn collect_all_files(root: &Path, cur: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(cur) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_all_files(root, &p, out, depth + 1);
        } else if meta.is_file() {
            out.push(p);
        }
    }
}

fn parse_cdi3(path: &Path) -> Option<BundleDisplayInfo> {
    let json = read_json_file(path)?;
    let parse_entries = |key: &str| -> Vec<BundleCdiEntry> {
        json.get(key)
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let id = item.get("Id")?.as_str()?.trim().to_string();
                        if id.is_empty() {
                            return None;
                        }
                        let group_id = item
                            .get("GroupId")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let name = item
                            .get("Name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        Some(BundleCdiEntry { id, group_id, name })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let parameter_groups = json
        .get("ParameterGroups")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let id = item.get("Id")?.as_str()?.trim().to_string();
                    let name = item
                        .get("Name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    Some(BundleCdiGroup { id, name })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(BundleDisplayInfo {
        parameters: parse_entries("Parameters"),
        parameter_groups,
        parts: parse_entries("Parts"),
    })
}

fn parse_vtube(path: &Path, root_dir: &Path) -> Option<BundleVTubeConfig> {
    let json = read_json_file(path)?;
    let vtube_dir = path.parent()?;
    let name = json
        .get("Name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let icon_file = json
        .get("FileReferences")
        .and_then(|f| f.get("Icon"))
        .and_then(|v| v.as_str())
        .filter(|s| is_safe_rel(s))
        .and_then(|rel| {
            let p = vtube_dir.join(rel);
            p.is_file().then(|| rel_posix(root_dir, &p))
        });

    let position = json.get("SavedModelPosition").and_then(|sp| {
        let pos = sp.get("Position")?;
        let scale = sp
            .get("Scale")
            .and_then(|s| s.get("x"))
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0);
        Some(BundleVTubePosition {
            x: pos.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0),
            y: pos.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0),
            z: pos.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0),
            scale,
        })
    });

    let physics = json.get("PhysicsSettings").map(|ps| BundleVTubePhysics {
        enabled: ps.get("Use").and_then(|v| v.as_bool()).unwrap_or(true),
        fps: ps.get("Live2DPhysicsFPS").and_then(|v| v.as_i64()),
        strength: ps.get("PhysicsStrength").and_then(|v| v.as_f64()),
        wind: ps.get("WindStrength").and_then(|v| v.as_f64()),
        drag_strength: ps.get("DraggingPhysicsStrength").and_then(|v| v.as_f64()),
    });

    let mut lip_sync_outputs = Vec::new();
    let mut eye_blink_outputs = Vec::new();
    if let Some(params) = json.get("ParameterSettings").and_then(|v| v.as_array()) {
        for ps in params {
            let input = ps
                .get("Input")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let output = ps
                .get("OutputLive2D")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if output.is_empty() {
                continue;
            }
            if matches!(input.as_str(), "mouthopen" | "voicevolume" | "voicevolumeplusmouthopen")
                && !lip_sync_outputs.contains(&output)
            {
                lip_sync_outputs.push(output.clone());
            }
            if ps.get("UseBlinking").and_then(|v| v.as_bool()).unwrap_or(false)
                && !eye_blink_outputs.contains(&output)
            {
                eye_blink_outputs.push(output);
            }
        }
    }

    let hotkeys = json
        .get("Hotkeys")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|hk| {
                    let file_raw = hk.get("File").and_then(|v| v.as_str()).unwrap_or("");
                    let file = if is_safe_rel(file_raw) {
                        let p = vtube_dir.join(file_raw);
                        if p.is_file() {
                            rel_posix(root_dir, &p)
                        } else {
                            file_raw.replace('\\', "/")
                        }
                    } else {
                        String::new()
                    };
                    let triggers = hk.get("Triggers");
                    let t1 = triggers
                        .and_then(|t| t.get("Trigger1"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let t2 = triggers
                        .and_then(|t| t.get("Trigger2"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let trigger = [t1, t2]
                        .iter()
                        .filter(|s| !s.is_empty())
                        .copied()
                        .collect::<Vec<_>>()
                        .join("+");
                    BundleVTubeHotkey {
                        id: hk.get("HotkeyID").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        name: hk.get("Name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        action: hk.get("Action").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        file,
                        trigger,
                        fade_sec: hk.get("FadeSecondsAmount").and_then(|v| v.as_f64()).unwrap_or(0.5),
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    Some(BundleVTubeConfig {
        name,
        icon_file,
        position,
        physics,
        hotkeys,
        lip_sync_outputs,
        eye_blink_outputs,
    })
}

pub(crate) fn inspect_live2d_model_bundle_impl(
    data_dir: &Path,
    model_id: &str,
) -> Result<Live2DModelBundle, String> {
    require_id(model_id)?;
    let models_root = data_dir.join("models").join("live2d");
    let root_dir = models_root.join(model_id);
    if !root_dir.is_dir() {
        return Err(format!("Model folder not found: {model_id}"));
    }
    let canon_root = models_root
        .canonicalize()
        .map_err(|e| format!("Models dir error: {e}"))?;
    let canon_model = root_dir
        .canonicalize()
        .map_err(|e| format!("Model dir error: {e}"))?;
    if !canon_model.starts_with(&canon_root) {
        return Err("Model path escapes models directory.".into());
    }

    let model3_path = crate::commands::live2d_models::find_model3_json(&root_dir, 3)
        .ok_or_else(|| format!("No .model3.json found in {model_id}"))?;
    let model3_dir = model3_path.parent().unwrap_or(&root_dir);
    let model3_rel = rel_posix(&root_dir, &model3_path);
    let model3_json = read_json_file(&model3_path).unwrap_or(Value::Null);
    let refs = model3_json.get("FileReferences");

    let mut all_paths = Vec::new();
    collect_all_files(&root_dir, &root_dir, &mut all_paths, 0);
    all_paths.sort();

    // Helper to resolve a FileReferences entry relative to model3_dir
    let resolve_ref = |key: &str| -> Option<String> {
        let rel = refs?.get(key)?.as_str()?;
        if !is_safe_rel(rel) {
            return None;
        }
        let p = model3_dir.join(rel);
        p.is_file().then(|| rel_posix(&root_dir, &p))
    };

    let find_first_suffix = |suffix: &str| -> Option<String> {
        all_paths.iter().find_map(|p| {
            let name = p.file_name()?.to_string_lossy().to_lowercase();
            name.ends_with(suffix).then(|| rel_posix(&root_dir, p))
        })
    };

    let physics_file = resolve_ref("Physics").or_else(|| find_first_suffix(".physics3.json"));
    let pose_file = resolve_ref("Pose").or_else(|| find_first_suffix(".pose3.json"));
    let cdi_file = resolve_ref("DisplayInfo").or_else(|| find_first_suffix(".cdi3.json"));
    let userdata_file = resolve_ref("UserData").or_else(|| find_first_suffix(".userdata3.json"));
    let vtube_rel = find_first_suffix(".vtube.json");

    let cdi = cdi_file.as_ref().and_then(|r| parse_cdi3(&root_dir.join(r)));
    let vtube = vtube_rel.as_ref().and_then(|r| parse_vtube(&root_dir.join(r), &root_dir));

    let textures: Vec<String> = refs
        .and_then(|r| r.get("Textures"))
        .and_then(|t| t.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .filter(|s| is_safe_rel(s))
                .filter_map(|rel| {
                    let p = model3_dir.join(rel);
                    p.is_file().then(|| rel_posix(&root_dir, &p))
                })
                .collect()
        })
        .unwrap_or_default();

    // Expressions: model3 -> vtube hotkeys -> remaining loose *.exp3.json
    let mut expressions: Vec<BundleExpression> = Vec::new();
    let mut expr_seen: HashSet<String> = HashSet::new();
    let mut hotkey_by_file: HashMap<String, (String, String, f64)> = HashMap::new();
    if let Some(v) = &vtube {
        for hk in &v.hotkeys {
            if hk.action.eq_ignore_ascii_case("ToggleExpression") && !hk.file.is_empty() {
                hotkey_by_file.insert(
                    hk.file.to_lowercase(),
                    (hk.name.clone(), hk.trigger.clone(), hk.fade_sec),
                );
            }
        }
    }

    if let Some(arr) = refs.and_then(|r| r.get("Expressions")).and_then(|e| e.as_array()) {
        for item in arr {
            let Some(rel) = item.get("File").and_then(|v| v.as_str()) else {
                continue;
            };
            if !is_safe_rel(rel) {
                continue;
            }
            let p = model3_dir.join(rel);
            if !p.is_file() {
                continue;
            }
            let norm_rel = rel_posix(&root_dir, &p);
            let key = norm_rel.to_lowercase();
            if !expr_seen.insert(key.clone()) {
                continue;
            }
            let hk = hotkey_by_file.get(&key);
            let fallback_name = p
                .file_name()
                .map(|s| stem_without_ext(&s.to_string_lossy(), ".exp3.json"))
                .unwrap_or_default();
            let name = item
                .get("Name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.to_string())
                .or_else(|| hk.map(|h| h.0.clone()).filter(|s| !s.is_empty()))
                .unwrap_or(fallback_name);
            expressions.push(BundleExpression {
                name,
                file: norm_rel,
                source: "model3".into(),
                hotkey: hk.map(|h| h.1.clone()).filter(|s| !s.is_empty()),
                fade_sec: hk.map(|h| h.2),
            });
        }
    }

    if let Some(v) = &vtube {
        for hk in &v.hotkeys {
            if !hk.action.eq_ignore_ascii_case("ToggleExpression") || hk.file.is_empty() {
                continue;
            }
            let p = root_dir.join(&hk.file);
            if !p.is_file() {
                continue;
            }
            let key = hk.file.to_lowercase();
            if !expr_seen.insert(key) {
                continue;
            }
            let fallback_name = p
                .file_name()
                .map(|s| stem_without_ext(&s.to_string_lossy(), ".exp3.json"))
                .unwrap_or_default();
            let name = if !hk.name.trim().is_empty() {
                hk.name.trim().to_string()
            } else {
                fallback_name
            };
            expressions.push(BundleExpression {
                name,
                file: hk.file.clone(),
                source: "vtube".into(),
                hotkey: (!hk.trigger.is_empty()).then(|| hk.trigger.clone()),
                fade_sec: Some(hk.fade_sec),
            });
        }
    }

    for p in &all_paths {
        let fname = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if !fname.to_lowercase().ends_with(".exp3.json") {
            continue;
        }
        let norm_rel = rel_posix(&root_dir, p);
        if !expr_seen.insert(norm_rel.to_lowercase()) {
            continue;
        }
        expressions.push(BundleExpression {
            name: stem_without_ext(&fname, ".exp3.json"),
            file: norm_rel,
            source: "loose".into(),
            hotkey: None,
            fade_sec: None,
        });
    }

    // Motions: model3 groups -> remaining loose *.motion3.json under "Imported"
    let mut motions: Vec<BundleMotion> = Vec::new();
    let mut motion_seen: HashSet<String> = HashSet::new();
    if let Some(obj) = refs.and_then(|r| r.get("Motions")).and_then(|m| m.as_object()) {
        for (group, list) in obj {
            let Some(arr) = list.as_array() else {
                continue;
            };
            for item in arr {
                let Some(rel) = item.get("File").and_then(|v| v.as_str()) else {
                    continue;
                };
                if !is_safe_rel(rel) {
                    continue;
                }
                let p = model3_dir.join(rel);
                if !p.is_file() {
                    continue;
                }
                let norm_rel = rel_posix(&root_dir, &p);
                motion_seen.insert(norm_rel.to_lowercase());
                motions.push(BundleMotion {
                    group: group.clone(),
                    file: norm_rel,
                    source: "model3".into(),
                });
            }
        }
    }
    for p in &all_paths {
        let fname = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if !fname.to_lowercase().ends_with(".motion3.json") {
            continue;
        }
        let norm_rel = rel_posix(&root_dir, p);
        if !motion_seen.insert(norm_rel.to_lowercase()) {
            continue;
        }
        motions.push(BundleMotion {
            group: "Imported".into(),
            file: norm_rel,
            source: "loose".into(),
        });
    }

    // Groups: LipSync & EyeBlink (fallback to vtube.json when model3.json leaves them empty!)
    let read_group = |target_name: &str| -> Vec<String> {
        model3_json
            .get("Groups")
            .and_then(|g| g.as_array())
            .and_then(|arr| {
                arr.iter().find(|g| {
                    g.get("Name")
                        .and_then(|v| v.as_str())
                        .map(|s| s.eq_ignore_ascii_case(target_name))
                        .unwrap_or(false)
                })
            })
            .and_then(|g| g.get("Ids"))
            .and_then(|ids| ids.as_array())
            .map(|ids| {
                ids.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let mut lip_sync_params = read_group("LipSync");
    if lip_sync_params.is_empty() {
        if let Some(v) = &vtube {
            lip_sync_params = v.lip_sync_outputs.clone();
        }
    }
    let mut eye_blink_params = read_group("EyeBlink");
    if eye_blink_params.is_empty() {
        if let Some(v) = &vtube {
            eye_blink_params = v.eye_blink_outputs.clone();
        }
    }

    // Icon PNG fallback: vtube.json Icon -> any root PNG matching icon / 头像
    let icon_file = vtube
        .as_ref()
        .and_then(|v| v.icon_file.clone())
        .or_else(|| {
            all_paths.iter().find_map(|p| {
                if p.parent() != Some(&root_dir) {
                    return None;
                }
                let lower = p.file_name()?.to_string_lossy().to_lowercase();
                (lower.ends_with(".png") && (lower.contains("icon") || lower.contains("头像")))
                    .then(|| rel_posix(&root_dir, p))
            })
        });

    let display_name = vtube
        .as_ref()
        .map(|v| v.name.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| model_id.to_string());

    // Inventory EVERY single file in the folder with an honest status
    let texture_set: HashSet<String> = textures.iter().map(|s| s.to_lowercase()).collect();
    let files: Vec<BundleFileInfo> = all_paths
        .iter()
        .map(|p| {
            let rel = rel_posix(&root_dir, p);
            let lower = rel.to_lowercase();
            let size_bytes = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            let (kind, status, note) = if rel == model3_rel {
                ("model3", "active", "Primary Cubism model manifest")
            } else if lower.ends_with(".moc3") {
                ("moc3", "active", "Rig geometry & deformers")
            } else if texture_set.contains(&lower) {
                ("texture", "active", "Texture atlas")
            } else if lower.ends_with(".physics3.json") {
                ("physics", "active", "Hair & cloth physics")
            } else if lower.ends_with(".pose3.json") {
                ("pose", "active", "Part group exclusivity rules")
            } else if lower.ends_with(".exp3.json") {
                if let Some(ex) = expressions.iter().find(|e| e.file.eq_ignore_ascii_case(&rel)) {
                    let st = if ex.source == "model3" { "active" } else { "merged" };
                    let nt = match ex.source.as_str() {
                        "model3" => "Listed in model3.json",
                        "vtube" => "Merged from .vtube.json hotkey",
                        _ => "Auto-discovered loose expression",
                    };
                    ("expression", st, nt)
                } else {
                    ("expression", "unused", "Expression file")
                }
            } else if lower.ends_with(".motion3.json") {
                if let Some(mo) = motions.iter().find(|m| m.file.eq_ignore_ascii_case(&rel)) {
                    let st = if mo.source == "model3" { "active" } else { "merged" };
                    let nt = if mo.source == "model3" {
                        "Listed in model3.json"
                    } else {
                        "Auto-discovered loose motion"
                    };
                    ("motion", st, nt)
                } else {
                    ("motion", "unused", "Motion file")
                }
            } else if lower.ends_with(".cdi3.json") {
                ("cdi", "display", "Parameter/part human names & groups")
            } else if lower.ends_with(".vtube.json") {
                ("vtube", "merged", "VTS name, icon, hotkeys, lip-sync & physics")
            } else if lower.ends_with(".userdata3.json") {
                ("userdata", "metadata", "Author custom metadata")
            } else if icon_file.as_deref().map(|i| i.eq_ignore_ascii_case(&rel)).unwrap_or(false) {
                ("icon", "display", "Model portrait thumbnail")
            } else if lower.ends_with("mapping.json") {
                ("mapping", "metadata", "Legacy bundled expression map")
            } else if lower.ends_with(".xyplugin.json") {
                let is_empty = read_json_file(p)
                    .map(|j| {
                        let acts = j
                            .get("TriggerActionData")
                            .and_then(|v| v.as_array())
                            .map(|a| a.is_empty())
                            .unwrap_or(true);
                        let drops = j
                            .get("OverrideDropItemDataBase")
                            .and_then(|d| d.get("DropItems"))
                            .and_then(|v| v.as_array())
                            .map(|a| a.is_empty())
                            .unwrap_or(true);
                        acts && drops
                    })
                    .unwrap_or(false);
                if is_empty {
                    ("plugin", "metadata", "Empty VTS plugin sidecar (safe to ignore)")
                } else {
                    ("plugin", "unsupported", "VTube Studio third-party plugin sidecar")
                }
            } else if lower.ends_with("items_pinned_to_model.json") {
                let is_empty = read_json_file(p)
                    .and_then(|j| j.get("Items").and_then(|v| v.as_array()).map(|a| a.is_empty()))
                    .unwrap_or(false);
                if is_empty {
                    ("pinned_items", "metadata", "Empty VTS pinned-items sidecar (safe to ignore)")
                } else {
                    ("pinned_items", "unsupported", "VTube Studio pinned-items sidecar")
                }
            } else if lower.ends_with("license") || lower.ends_with("readme.txt") || lower.ends_with("readme.md") {
                ("metadata", "metadata", "License / readme")
            } else {
                ("other", "unused", "Unreferenced sidecar file")
            };
            BundleFileInfo {
                relative_path: rel,
                kind: kind.into(),
                size_bytes,
                status: status.into(),
                note: note.into(),
            }
        })
        .collect();

    Ok(Live2DModelBundle {
        model_id: model_id.to_string(),
        root_dir: root_dir.to_string_lossy().to_string(),
        model3_file: model3_rel,
        display_name,
        icon_file,
        is_vts_bundle: vtube.is_some(),
        files,
        expressions,
        motions,
        cdi,
        vtube,
        physics_file,
        pose_file,
        cdi_file,
        userdata_file,
        textures,
        lip_sync_params,
        eye_blink_params,
    })
}

#[tauri::command]
pub fn inspect_live2d_model_bundle(
    state: tauri::State<'_, Arc<AppState>>,
    model_id: String,
) -> Result<Live2DModelBundle, String> {
    inspect_live2d_model_bundle_impl(&state.data_dir, &model_id)
}
