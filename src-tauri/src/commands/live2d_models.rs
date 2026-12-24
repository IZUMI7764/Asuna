use crate::bundled_assets::copy_dir_recursive;
use crate::commands::require_id;
use crate::AppState;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use rfd::FileDialog;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, State};

const BUILTIN_MODEL_IDS: &[&str] = &["haru", "utsuwa"];
const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Live2DModelEntry {
    pub id: String,
    pub display_name: String,
    pub entry_path: String,
    pub preview_image: Option<String>,
    pub expression_count: usize,
    pub has_mapping: bool,
    pub is_builtin: bool,
    pub is_active: bool,
    pub used_by: Vec<String>,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteLive2DModelResult {
    pub deleted: String,
    pub cleaned_studio_dirs: Vec<String>,
}

fn is_windows_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    WINDOWS_RESERVED_NAMES.contains(&stem.as_str())
}

fn is_valid_model_id_raw(id: &str) -> bool {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." || trimmed.contains("..") {
        return false;
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains('\0') {
        return false;
    }
    if is_windows_reserved(trimmed) {
        return false;
    }
    !trimmed
        .chars()
        .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
}

/// Sanitize a folder name for `models/live2d/` while preserving valid Unicode names.
pub(crate) fn sanitize_model_folder_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err("Model name cannot be empty.".into());
    }
    if trimmed.contains("..") || trimmed.contains('/') || trimmed.contains('\\') {
        return Err("Model name contains invalid path characters.".into());
    }
    let mut cleaned = String::with_capacity(trimmed.len());
    let mut prev_underscore = false;
    for c in trimmed.chars() {
        if c.is_alphanumeric() || c == '-' || c == '.' {
            cleaned.push(c);
            prev_underscore = false;
        } else if !prev_underscore {
            cleaned.push('_');
            prev_underscore = true;
        }
    }
    let cleaned = cleaned.trim_matches(|c| c == '_' || c == '.').to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return Err("Model name contained no valid characters.".into());
    }
    if is_windows_reserved(&cleaned) {
        return Err(format!("'{cleaned}' is a reserved Windows name."));
    }
    Ok(cleaned)
}

fn fnv1a_hex(input: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for b in input.as_bytes() {
        hash ^= *b as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

/// Matches the frontend `computeLive2DStudioId` helper for cleanup.
fn studio_id_for_entry(entry_path: &Path, fallback: &str) -> String {
    let normalized = entry_path.to_string_lossy().replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').filter(|s| !s.is_empty()).collect();
    let stem = parts
        .last()
        .copied()
        .unwrap_or(fallback)
        .strip_suffix(".model3.json")
        .or_else(|| {
            parts
                .last()
                .copied()
                .unwrap_or(fallback)
                .strip_suffix(".MODEL3.JSON")
        })
        .unwrap_or_else(|| parts.last().copied().unwrap_or(fallback));
    let folder = if parts.len() >= 2 {
        parts[parts.len() - 2]
    } else {
        ""
    };
    let raw = if folder.is_empty() {
        stem.to_string()
    } else {
        format!("{folder}_{stem}")
    };
    let sanitized: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let has_non_ascii = raw
        .chars()
        .any(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'));
    if has_non_ascii {
        let base = sanitized.trim_matches('_');
        let h = fnv1a_hex(&raw.to_lowercase());
        if base.is_empty() {
            format!("l2d_{h}")
        } else {
            format!("{base}_{h}")
        }
    } else {
        sanitized
    }
}

pub(crate) fn find_model3_json(dir: &Path, max_depth: usize) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    let mut dirs = vec![(dir.to_path_buf(), 0usize)];
    while let Some((cur, depth)) = dirs.pop() {
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        let mut subdirs = Vec::new();
        let mut files = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if path.is_file() {
                files.push((name, path));
            } else if path.is_dir() && depth < max_depth {
                subdirs.push(path);
            }
        }
        files.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        for (name, path) in files {
            if name.to_lowercase().ends_with(".model3.json") {
                return Some(path);
            }
        }
        subdirs.sort();
        for sub in subdirs {
            dirs.push((sub, depth + 1));
        }
    }
    None
}

fn validate_model3_and_moc(model3_path: &Path) -> Result<(Value, PathBuf), String> {
    let raw = fs::read_to_string(model3_path)
        .map_err(|e| format!("Could not read {}: {e}", model3_path.display()))?;
    let json: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid .model3.json file: {e}"))?;
    let moc_rel = json
        .get("FileReferences")
        .and_then(|f| f.get("Moc"))
        .and_then(|m| m.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "The .model3.json file is missing FileReferences.Moc.".to_string())?;
    if moc_rel.contains("..") || Path::new(moc_rel).is_absolute() {
        return Err("The .model3.json FileReferences.Moc path is unsafe.".into());
    }
    let parent = model3_path
        .parent()
        .ok_or_else(|| "Could not determine model directory.".to_string())?;
    let moc_path = parent.join(moc_rel);
    if !moc_path.is_file() {
        return Err(format!("Referenced .moc3 file not found: {moc_rel}"));
    }
    Ok((json, moc_path))
}

fn count_expressions(model3_json: &Value, model_dir: &Path) -> usize {
    if let Some(arr) = model3_json
        .get("FileReferences")
        .and_then(|f| f.get("Expressions"))
        .and_then(|e| e.as_array())
    {
        if !arr.is_empty() {
            return arr.len();
        }
    }
    // Fallback: count *.exp3.json in depth 0..2
    let mut count = 0usize;
    let mut stack = vec![(model_dir.to_path_buf(), 0usize)];
    while let Some((cur, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if path.is_file() && name.ends_with(".exp3.json") {
                count += 1;
            } else if path.is_dir() && depth < 2 {
                stack.push((path, depth + 1));
            }
        }
    }
    count
}

fn is_atlas_folder_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".2048")
        || lower.ends_with(".4096")
        || lower.ends_with(".8192")
        || lower.ends_with(".1024")
        || lower.contains("texture")
}

fn pick_preview_image(model_dir: &Path) -> Option<String> {
    let Ok(entries) = fs::read_dir(model_dir) else {
        return None;
    };
    let mut preferred: Vec<(u8, String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            if path.is_dir() {
                let dname = entry.file_name().to_string_lossy().to_string();
                if is_atlas_folder_name(&dname) {
                    continue;
                }
            }
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        if !lower.ends_with(".png") && !lower.ends_with(".jpg") && !lower.ends_with(".webp") {
            continue;
        }
        let score = if lower.contains("avatar")
            || lower.contains("icon")
            || lower.contains("preview")
            || name.contains("头像")
        {
            0
        } else {
            1
        };
        preferred.push((score, lower, path));
    }
    preferred.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    preferred
        .into_iter()
        .next()
        .map(|(_, _, p)| p.to_string_lossy().to_string())
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    total = total.saturating_add(meta.len());
                } else if meta.is_dir() {
                    stack.push(path);
                }
            }
        }
    }
    total
}

fn extract_yaml_live2d_model(content: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("live2d_model:") {
            let val = rest.trim().trim_matches('"').trim_matches('\'').trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn extract_yaml_name(content: &str, fallback: &str) -> String {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("name:") {
            let val = rest.trim().trim_matches('"').trim_matches('\'').trim();
            if !val.is_empty() {
                return val.to_string();
            }
        }
    }
    fallback.to_string()
}

/// Returns map of `model_id -> Vec<(companion_id, companion_name)>`.
fn scan_model_usage(data_dir: &Path) -> HashMap<String, Vec<(String, String)>> {
    let mut usage: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let chars_dir = data_dir.join("characters");
    let Ok(entries) = fs::read_dir(&chars_dir) else {
        return usage;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let (comp_id, yaml_path) = if path.is_dir() {
            let id = entry.file_name().to_string_lossy().to_string();
            let yp = path.join("character.yaml");
            if !yp.is_file() {
                continue;
            }
            (id, yp)
        } else if path.is_file()
            && path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("md"))
                .unwrap_or(false)
        {
            let id = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if id.is_empty() {
                continue;
            }
            (id, path)
        } else {
            continue;
        };

        let Ok(content) = fs::read_to_string(&yaml_path) else {
            continue;
        };
        if let Some(model_id) = extract_yaml_live2d_model(&content) {
            let name = extract_yaml_name(&content, &comp_id);
            usage.entry(model_id).or_default().push((comp_id, name));
        }
    }
    usage
}

fn update_yaml_live2d_model(content: &str, new_model_id: &str) -> String {
    let formatted_value = if new_model_id.contains(':')
        || new_model_id.contains('#')
        || new_model_id.starts_with(' ')
        || new_model_id.ends_with(' ')
        || !new_model_id.is_ascii()
    {
        format!("\"{}\"", new_model_id.replace('"', "\\\""))
    } else {
        new_model_id.to_string()
    };
    let line_ending = if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut replaced = false;
    let mut out_lines: Vec<String> = Vec::new();
    for line in content.split('\n') {
        let stripped = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = stripped.trim_start();
        if !replaced && trimmed.starts_with("live2d_model:") {
            let indent = &stripped[..stripped.len() - trimmed.len()];
            out_lines.push(format!("{indent}live2d_model: {formatted_value}"));
            replaced = true;
        } else {
            out_lines.push(stripped.to_string());
        }
    }
    if !replaced {
        // Insert into frontmatter if markdown, otherwise append.
        if out_lines.first().map(|s| s.trim()) == Some("---") {
            if let Some(end_idx) = out_lines.iter().skip(1).position(|s| s.trim() == "---") {
                out_lines.insert(end_idx + 1, format!("live2d_model: {formatted_value}"));
            } else {
                out_lines.push(format!("live2d_model: {formatted_value}"));
            }
        } else {
            out_lines.push(format!("live2d_model: {formatted_value}"));
        }
    }
    out_lines.join(line_ending)
}

fn build_model_entry(
    data_dir: &Path,
    model_id: &str,
    model_dir: &Path,
    is_builtin: bool,
    active_companion_id: Option<&str>,
    usage: &HashMap<String, Vec<(String, String)>>,
) -> Option<Live2DModelEntry> {
    let model3_path = find_model3_json(model_dir, 2)?;
    let model3_json = fs::read_to_string(&model3_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or(Value::Null);
    let expression_count = count_expressions(&model3_json, model_dir);
    let has_mapping = data_dir
        .join("models")
        .join("expression_mappings")
        .join(format!("{model_id}.json"))
        .is_file()
        || model_dir.join("mapping.json").is_file();
    let users = usage.get(model_id).cloned().unwrap_or_default();
    let is_active = active_companion_id
        .map(|cid| users.iter().any(|(uid, _)| uid == cid))
        .unwrap_or(false);
    let used_by: Vec<String> = users.into_iter().map(|(uid, _)| uid).collect();
    let display_name = if !model_id.trim().is_empty() {
        model_id.to_string()
    } else {
        model3_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(model_id)
            .replace(".model3", "")
    };
    Some(Live2DModelEntry {
        id: model_id.to_string(),
        display_name,
        entry_path: model3_path.to_string_lossy().to_string(),
        preview_image: pick_preview_image(model_dir),
        expression_count,
        has_mapping,
        is_builtin,
        is_active,
        used_by,
        size_bytes: dir_size_bytes(model_dir),
    })
}

pub(crate) fn list_live2d_models_impl(
    data_dir: &Path,
    resource_dir: Option<&Path>,
    active_companion_id: Option<&str>,
) -> Vec<Live2DModelEntry> {
    let usage = scan_model_usage(data_dir);
    let mut seen = HashSet::new();
    let mut entries = Vec::new();

    let mut roots: Vec<(PathBuf, bool)> = vec![(data_dir.join("models").join("live2d"), false)];
    if let Some(res) = resource_dir {
        roots.push((res.join("models").join("live2d"), true));
    }

    for (root, from_resource) in roots {
        let Ok(read_dir) = fs::read_dir(&root) else {
            continue;
        };
        for item in read_dir.flatten() {
            let path = item.path();
            if !path.is_dir() {
                continue;
            }
            let id = item.file_name().to_string_lossy().to_string();
            if id.starts_with('.') || seen.contains(&id) {
                continue;
            }
            let is_builtin = from_resource || BUILTIN_MODEL_IDS.contains(&id.as_str());
            if let Some(entry) =
                build_model_entry(data_dir, &id, &path, is_builtin, active_companion_id, &usage)
            {
                seen.insert(id);
                entries.push(entry);
            }
        }
    }

    entries.sort_by(|a, b| {
        b.is_active
            .cmp(&a.is_active)
            .then_with(|| b.is_builtin.cmp(&a.is_builtin))
            .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
    });
    entries
}

fn unique_hyphen_dir(root: &Path, base_name: &str) -> (String, PathBuf) {
    let first = root.join(base_name);
    if !first.exists() {
        return (base_name.to_string(), first);
    }
    let mut n = 2usize;
    loop {
        let name = format!("{base_name}-{n}");
        let candidate = root.join(&name);
        if !candidate.exists() {
            return (name, candidate);
        }
        n += 1;
    }
}

/// Language-agnostic `.exp3.json` auto-mapper: inspects actual Cubism facial
/// parameter values/deltas (eye open/smile, brow Y/angle, mouth form/open, cheek)
/// so models in ANY language (or numbered `F01`/`E03` names) map automatically.
fn auto_generate_expression_mapping(
    data_dir: &Path,
    model_id: &str,
    model_dir: &Path,
) -> Option<HashMap<String, String>> {
    auto_generate_expression_mapping_with_opts(data_dir, model_id, model_dir, false)
}

fn auto_generate_expression_mapping_with_opts(
    data_dir: &Path,
    model_id: &str,
    model_dir: &Path,
    overwrite: bool,
) -> Option<HashMap<String, String>> {
    let mapping_path = data_dir
        .join("models")
        .join("expression_mappings")
        .join(format!("{model_id}.json"));
    if !overwrite && mapping_path.is_file() {
        return None; // Never overwrite an existing user mapping unless explicitly requested
    }

    // Read directly from the model bundle so we ALWAYS see model3.json,
    // .vtube.json hotkey expressions, loose .exp3.json files, and cdi3.json labels.
    let bundle = crate::commands::live2d_bundle::inspect_live2d_model_bundle_impl(data_dir, model_id).ok()?;
    let cdi_names: HashMap<String, String> = bundle
        .cdi
        .as_ref()
        .map(|cdi| {
            cdi.parameters
                .iter()
                .map(|p| (p.id.clone(), p.name.clone()))
                .collect()
        })
        .unwrap_or_default();

    let expr_files: Vec<(String, PathBuf)> = bundle
        .expressions
        .iter()
        .filter_map(|e| {
            let p = model_dir.join(&e.file);
            p.is_file().then(|| (e.name.clone(), p))
        })
        .collect();
    if expr_files.is_empty() {
        return None;
    }

    #[derive(Default)]
    struct FaceVec {
        eye_open_l_delta: Option<f64>,
        eye_open_r_delta: Option<f64>,
        eye_smile: f64,
        brow_y: f64,
        brow_angle: f64,
        brow_asym: f64,
        mouth_form: f64,
        mouth_open: f64,
        cheek: f64,
        magnitude: f64,
        active_labels: Vec<String>,
    }

    let mut profiles: Vec<(String, FaceVec)> = Vec::new();
    for (name, path) in expr_files {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        let Ok(json) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let Some(params) = json.get("Parameters").and_then(|v| v.as_array()) else {
            continue;
        };
        let mut fv = FaceVec::default();
        let mut eye_ls = 0.0;
        let mut eye_rs = 0.0;
        let mut brow_ly = None::<f64>;
        let mut brow_ry = None::<f64>;
        let mut brow_la = 0.0;
        let mut brow_ra = 0.0;
        for p in params {
            let Some(pid) = p.get("Id").and_then(|v| v.as_str()) else {
                continue;
            };
            let Some(val) = p.get("Value").and_then(|v| v.as_f64()) else {
                continue;
            };
            let blend = p.get("Blend").and_then(|v| v.as_str()).unwrap_or("Add");
            let is_overwrite = blend.eq_ignore_ascii_case("Overwrite");
            let is_multiply = blend.eq_ignore_ascii_case("Multiply");
            let id_lower = pid.to_ascii_lowercase();

            // Track real delta for BOTH Add and Overwrite; ignore Multiply=1.0 no-ops and Multiply=0.0 off states
            let delta = if is_overwrite && id_lower.contains("eye") && id_lower.contains("open") {
                val - 1.0
            } else if is_multiply {
                if (val - 1.0).abs() < 1e-4 {
                    0.0
                } else {
                    val
                }
            } else {
                val
            };
            fv.magnitude += if is_multiply { (val - 1.0).abs() } else { delta.abs() };

            // Capture cdi3.json display label for any activated custom parameter (no hardcoded word lists)
            if !is_multiply && delta > 0.45 {
                if let Some(label) = cdi_names.get(pid) {
                    if !label.trim().is_empty() {
                        fv.active_labels.push(label.trim().to_lowercase());
                    }
                }
            }

            match pid {
                "ParamEyeLOpen" => fv.eye_open_l_delta = Some(delta),
                "ParamEyeROpen" => fv.eye_open_r_delta = Some(delta),
                "ParamEyeLSmile" => eye_ls = val,
                "ParamEyeRSmile" => eye_rs = val,
                "ParamBrowLY" => brow_ly = Some(val),
                "ParamBrowRY" => brow_ry = Some(val),
                "ParamBrowLAngle" => brow_la = val,
                "ParamBrowRAngle" => brow_ra = val,
                "ParamMouthForm" => fv.mouth_form = val,
                "ParamMouthOpenY" => fv.mouth_open = val,
                "ParamCheek" if !is_multiply => fv.cheek = val.max(fv.cheek),
                _ => {
                    if !is_multiply && (id_lower.contains("cheek") || id_lower.contains("blush")) {
                        fv.cheek = val.max(fv.cheek);
                    }
                }
            }
        }
        fv.eye_smile = (eye_ls + eye_rs) * 0.5;
        let bly = brow_ly.unwrap_or(0.0);
        let bry = brow_ry.unwrap_or(0.0);
        fv.brow_y = (bly + bry) * 0.5;
        fv.brow_asym = (bly - bry).abs();
        fv.brow_angle = (brow_la + brow_ra) * 0.5;
        profiles.push((name, fv));
    }
    if profiles.is_empty() {
        return None;
    }

    let mut mapping: HashMap<String, String> = HashMap::new();
    let pick_best = |score_fn: &dyn Fn(&FaceVec) -> f64, min_score: f64| -> Option<String> {
        profiles
            .iter()
            .map(|(n, fv)| (n, score_fn(fv)))
            .filter(|(_, s)| *s >= min_score)
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(n, _)| n.clone())
    };

    // BUG-1 FIX: Guard neutral with magnitude <= 0.25 so active/toggled faces are NEVER mapped to neutral.
    if let Some((n, _)) = profiles
        .iter()
        .filter(|(_, f)| f.magnitude <= 0.25)
        .min_by(|a, b| a.1.magnitude.partial_cmp(&b.1.magnitude).unwrap_or(std::cmp::Ordering::Equal))
    {
        mapping.insert("neutral".into(), n.clone());
    }
    if let Some(n) = pick_best(
        &|f| f.eye_smile * 2.0 + f.mouth_form.max(0.0) * 1.5 - f.brow_y.min(0.0).abs(),
        0.35,
    ) {
        mapping.insert("happy".into(), n.clone());
        mapping.insert("excited".into(), n);
    }
    if let Some(n) = pick_best(&|f| f.cheek * 2.5 - f.brow_angle.min(0.0).abs() * 0.3, 0.25) {
        mapping.insert("blush".into(), n.clone());
        mapping.insert("embarrassed".into(), n);
    }
    if let Some(n) = pick_best(
        &|f| (-f.brow_y).max(0.0) * 1.5 + (-f.brow_angle).max(0.0) * 1.5 + (-f.mouth_form).max(0.0),
        0.35,
    ) {
        mapping.insert("angry".into(), n);
    }
    if let Some(n) = pick_best(
        &|f| (-f.mouth_form).max(0.0) * 1.4 + f.brow_angle.max(0.0) * 1.6 + (-f.brow_y).max(0.0) * 0.8,
        0.30,
    ) {
        mapping.insert("sad".into(), n);
    }
    // BUG-2 FIX: Surprised works for BOTH Add and Overwrite eye-open deltas.
    if let Some(n) = pick_best(
        &|f| {
            let l = f.eye_open_l_delta.unwrap_or(0.0);
            let r = f.eye_open_r_delta.unwrap_or(0.0);
            let eye_wide = ((l + r) * 0.5).max(0.0);
            eye_wide * 2.0 + f.brow_y.max(0.0) * 1.5 + f.mouth_open.max(0.0) * 1.5
        },
        0.35,
    ) {
        mapping.insert("surprised".into(), n);
    }
    // BUG-2 FIX: Smirk works for single-eye winks (missing side defaults to delta 0.0).
    if let Some(n) = pick_best(
        &|f| {
            let eye_asym = (f.eye_open_l_delta.unwrap_or(0.0) - f.eye_open_r_delta.unwrap_or(0.0)).abs();
            eye_asym * 2.0 + f.brow_asym * 1.2 + f.mouth_form.max(0.0) * 0.6
        },
        0.35,
    ) {
        mapping.insert("smirk".into(), n);
    }
    if let Some(n) = pick_best(
        &|f| f.brow_asym * 1.5 + f.brow_y.abs() * 0.4 - f.mouth_open * 0.5,
        0.25,
    ) {
        mapping.insert("thinking".into(), n);
    }

    // Dynamic fallback matching canonical English emotion names against file/cdi3 labels (zero hardcoded foreign word lists)
    for emotion in [
        "happy",
        "sad",
        "angry",
        "surprised",
        "excited",
        "embarrassed",
        "thinking",
        "blush",
        "smirk",
        "scared",
        "disgusted",
    ] {
        if mapping.contains_key(emotion) {
            continue;
        }
        if let Some((n, _)) = profiles.iter().find(|(name, f)| {
            let hay = format!("{} {}", name.to_lowercase(), f.active_labels.join(" "));
            hay.contains(emotion)
        }) {
            mapping.insert(emotion.to_string(), n.clone());
        }
    }

    if mapping.is_empty() {
        if overwrite && mapping_path.is_file() {
            let _ = fs::remove_file(&mapping_path);
        }
        return None;
    }
    if let Some(parent) = mapping_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(body) = serde_json::to_string_pretty(&mapping) {
        let _ = fs::write(&mapping_path, body);
    }
    Some(mapping)
}

/// Shared import helper reused by both Studio and Add Companion.
pub(crate) fn import_live2d_model_impl(
    data_dir: &Path,
    source_path: &Path,
    preferred_name: Option<&str>,
) -> Result<Live2DModelEntry, String> {
    if !source_path.exists() {
        return Err("Selected model path does not exist.".into());
    }

    let source_dir = if source_path.is_file() {
        let fname = source_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !fname.ends_with(".model3.json") {
            return Err("Select a Live2D folder or a .model3.json file.".into());
        }
        source_path
            .parent()
            .ok_or_else(|| "Could not determine parent folder of .model3.json.".to_string())?
            .to_path_buf()
    } else if source_path.is_dir() {
        source_path.to_path_buf()
    } else {
        return Err("Unsupported source path.".into());
    };

    let src_model3 = find_model3_json(&source_dir, 2)
        .ok_or_else(|| "Selected folder does not contain a Live2D .model3.json file.".to_string())?;
    validate_model3_and_moc(&src_model3)?;

    let raw_name = preferred_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            source_dir
                .file_name()
                .and_then(|s| s.to_str())
                .map(ToString::to_string)
        })
        .unwrap_or_else(|| "live2d_model".to_string());
    let base_name = sanitize_model_folder_name(&raw_name)?;

    let live2d_root = data_dir.join("models").join("live2d");
    fs::create_dir_all(&live2d_root).map_err(|e| format!("Failed to prepare models directory: {e}"))?;

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging_dir = live2d_root.join(format!(".importing_{nonce}_{}", std::process::id()));

    let copy_res = (|| -> Result<(String, PathBuf), String> {
        copy_dir_recursive(&source_dir, &staging_dir)
            .map_err(|e| format!("Failed to copy model files: {e}"))?;
        let staged_model3 = find_model3_json(&staging_dir, 2)
            .ok_or_else(|| "Copied model is missing its .model3.json file.".to_string())?;
        validate_model3_and_moc(&staged_model3)?;

        let (final_id, final_dir) = unique_hyphen_dir(&live2d_root, &base_name);
        fs::rename(&staging_dir, &final_dir)
            .map_err(|e| format!("Failed to finalize imported model: {e}"))?;
        Ok((final_id, final_dir))
    })();

    let (final_id, final_dir) = match copy_res {
        Ok(ok) => ok,
        Err(err) => {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(err);
        }
    };

    // Language-agnostic auto-mapping from actual .exp3.json parameter geometry
    let _ = auto_generate_expression_mapping(data_dir, &final_id, &final_dir);

    let usage = scan_model_usage(data_dir);
    build_model_entry(
        data_dir,
        &final_id,
        &final_dir,
        BUILTIN_MODEL_IDS.contains(&final_id.as_str()),
        None,
        &usage,
    )
    .ok_or_else(|| "Imported model could not be indexed.".into())
}

pub(crate) fn set_companion_live2d_model_impl(
    data_dir: &Path,
    resource_dir: Option<&Path>,
    companion_id: &str,
    model_id: &str,
) -> Result<Live2DModelEntry, String> {
    if !is_valid_model_id_raw(model_id) {
        return Err(format!("Invalid model id: '{model_id}'."));
    }
    let models = list_live2d_models_impl(data_dir, resource_dir, Some(companion_id));
    let target_entry = models
        .into_iter()
        .find(|m| m.id == model_id)
        .ok_or_else(|| format!("Live2D model '{model_id}' was not found."))?;
    validate_model3_and_moc(Path::new(&target_entry.entry_path))?;

    let dir_yaml = data_dir
        .join("characters")
        .join(companion_id)
        .join("character.yaml");
    let md_file = data_dir.join("characters").join(format!("{companion_id}.md"));
    let target_yaml = if dir_yaml.is_file() {
        dir_yaml
    } else if md_file.is_file() {
        md_file
    } else {
        return Err(format!("Companion '{companion_id}' was not found."));
    };

    let original = fs::read_to_string(&target_yaml)
        .map_err(|e| format!("Failed to read companion config: {e}"))?;
    let updated = update_yaml_live2d_model(&original, model_id);

    let tmp_path = target_yaml.with_file_name(format!(
        "{}.tmp",
        target_yaml.file_name().unwrap().to_string_lossy()
    ));
    fs::write(&tmp_path, updated).map_err(|e| format!("Failed to write temp config: {e}"))?;
    fs::rename(&tmp_path, &target_yaml).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to save companion config: {e}")
    })?;

    let mut result = target_entry;
    result.is_active = true;
    if !result.used_by.iter().any(|u| u == companion_id) {
        result.used_by.push(companion_id.to_string());
    }
    Ok(result)
}

pub(crate) fn delete_live2d_model_impl(
    data_dir: &Path,
    model_id: &str,
    delete_studio_data: bool,
) -> Result<DeleteLive2DModelResult, String> {
    if !is_valid_model_id_raw(model_id) {
        return Err(format!("Invalid model id: '{model_id}'."));
    }
    if BUILTIN_MODEL_IDS.contains(&model_id) {
        return Err("Built-in default models cannot be deleted.".into());
    }

    let usage = scan_model_usage(data_dir);
    if let Some(users) = usage.get(model_id) {
        if !users.is_empty() {
            let names: Vec<String> = users.iter().map(|(_, n)| n.clone()).collect();
            return Err(format!(
                "Currently used by {}. Switch to another model first.",
                names.join(", ")
            ));
        }
    }

    let live2d_root = data_dir.join("models").join("live2d");
    let canonical_root = fs::canonicalize(&live2d_root)
        .map_err(|_| "Local Live2D models folder does not exist.".to_string())?;
    let target = live2d_root.join(model_id);
    if !target.exists() {
        return Err(format!("Model '{model_id}' not found."));
    }
    let meta = fs::symlink_metadata(&target)
        .map_err(|e| format!("Could not inspect model folder: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("Refusing to delete a symlinked model directory.".into());
    }
    let canonical_target = fs::canonicalize(&target)
        .map_err(|e| format!("Could not resolve model path: {e}"))?;
    if canonical_target.parent() != Some(canonical_root.as_path()) {
        return Err("Refusing to delete a path outside models/live2d.".into());
    }

    let computed_studio_id = find_model3_json(&canonical_target, 2)
        .map(|p| studio_id_for_entry(&p, model_id));

    fs::remove_dir_all(&canonical_target).map_err(|e| {
        #[cfg(windows)]
        if matches!(e.raw_os_error(), Some(32) | Some(33) | Some(5)) {
            return "Model files are currently in use. Switch models or restart Asuna and try again.".to_string();
        }
        format!("Failed to delete model folder: {e}")
    })?;

    let mut cleaned_studio_dirs = Vec::new();
    if delete_studio_data {
        let mapping_file = data_dir
            .join("models")
            .join("expression_mappings")
            .join(format!("{model_id}.json"));
        if mapping_file.is_file() && fs::remove_file(&mapping_file).is_ok() {
            cleaned_studio_dirs.push(mapping_file.to_string_lossy().to_string());
        }
        let studio_root = data_dir.join("live2d_studio");
        let mut candidates: HashSet<String> = HashSet::new();
        candidates.insert(model_id.to_string());
        if let Some(sid) = computed_studio_id {
            candidates.insert(sid);
        }
        for cand in candidates {
            if !is_valid_model_id_raw(&cand) {
                continue;
            }
            let sdir = studio_root.join(&cand);
            if sdir.is_dir() && fs::remove_dir_all(&sdir).is_ok() {
                cleaned_studio_dirs.push(sdir.to_string_lossy().to_string());
            }
        }
    }

    Ok(DeleteLive2DModelResult {
        deleted: model_id.to_string(),
        cleaned_studio_dirs,
    })
}

#[tauri::command]
pub fn list_live2d_models(
    state: State<Arc<AppState>>,
    active_companion_id: Option<String>,
) -> Result<Vec<Live2DModelEntry>, String> {
    Ok(list_live2d_models_impl(
        &state.data_dir,
        state.resource_dir.as_deref(),
        active_companion_id.as_deref(),
    ))
}

#[tauri::command]
pub async fn import_live2d_model(
    state: State<'_, Arc<AppState>>,
    source_path: String,
    preferred_name: Option<String>,
) -> Result<Live2DModelEntry, String> {
    let data_dir = state.data_dir.clone();
    tokio::task::spawn_blocking(move || {
        import_live2d_model_impl(&data_dir, Path::new(&source_path), preferred_name.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn set_companion_live2d_model(
    app: AppHandle,
    state: State<Arc<AppState>>,
    companion_id: String,
    model_id: String,
) -> Result<Live2DModelEntry, String> {
    require_id(&companion_id)?;
    let entry = set_companion_live2d_model_impl(
        &state.data_dir,
        state.resource_dir.as_deref(),
        &companion_id,
        &model_id,
    )?;
    state.characters.clear_cache();
    let _ = app.emit(
        "asuna:model-changed",
        serde_json::json!({
            "companionId": companion_id,
            "modelId": entry.id,
            "entryPath": entry.entry_path,
        }),
    );
    Ok(entry)
}

#[tauri::command]
pub fn delete_live2d_model(
    state: State<Arc<AppState>>,
    model_id: String,
    delete_studio_data: Option<bool>,
) -> Result<DeleteLive2DModelResult, String> {
    delete_live2d_model_impl(
        &state.data_dir,
        &model_id,
        delete_studio_data.unwrap_or(true),
    )
}

#[tauri::command]
pub async fn pick_live2d_model_source(mode: Option<String>) -> Result<Option<String>, String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = mode;
        return Err("File picker is not available on mobile.".into());
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        tokio::task::spawn_blocking(move || {
            let picked = if mode.as_deref() == Some("file") {
                FileDialog::new()
                    .set_title("Select Live2D .model3.json File")
                    .add_filter("Live2D Model", &["json"])
                    .pick_file()
            } else {
                FileDialog::new()
                    .set_title("Select Live2D Model Folder")
                    .pick_folder()
            };
            Ok(picked.map(|p| p.to_string_lossy().to_string()))
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

#[tauri::command]
pub fn auto_map_live2d_model(
    state: State<Arc<AppState>>,
    model_id: String,
    overwrite: Option<bool>,
) -> Result<HashMap<String, String>, String> {
    require_id(&model_id)?;
    let model_dir = state.data_dir.join("models").join("live2d").join(&model_id);
    if !model_dir.is_dir() {
        return Err(format!("Model folder not found: {model_id}"));
    }
    Ok(auto_generate_expression_mapping_with_opts(
        &state.data_dir,
        &model_id,
        &model_dir,
        overwrite.unwrap_or(true),
    )
    .unwrap_or_default())
}

#[tauri::command]
pub fn open_live2d_models_folder(state: State<Arc<AppState>>) -> Result<(), String> {
    let dir = state.data_dir.join("models").join("live2d");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_sample_model(dir: &Path, stem: &str, moc_name: &str) {
        fs::create_dir_all(dir).unwrap();
        let json = serde_json::json!({
            "Version": 3,
            "FileReferences": {
                "Moc": moc_name,
                "Expressions": [
                    { "Name": "happy", "File": "happy.exp3.json" },
                    { "Name": "blush", "File": "blush.exp3.json" }
                ]
            }
        });
        fs::write(dir.join(format!("{stem}.model3.json")), serde_json::to_string(&json).unwrap()).unwrap();
        fs::write(dir.join(moc_name), b"MOC3").unwrap();
    }

    #[test]
    fn sanitize_preserves_unicode_and_rejects_reserved() {
        assert_eq!(
            sanitize_model_folder_name("雪熊企划_八千代辉夜姬").unwrap(),
            "雪熊企划_八千代辉夜姬"
        );
        assert_eq!(sanitize_model_folder_name("My Cool Model").unwrap(), "My_Cool_Model");
        assert!(meuxe_core::ids::validate_id("My_Cool_Model").is_ok());
        assert_eq!(sanitize_model_folder_name("Model (v2) [CN]").unwrap(), "Model_v2_CN");
        assert!(meuxe_core::ids::validate_id("Model_v2_CN").is_ok());
        assert!(sanitize_model_folder_name("CON").is_err());
        assert!(sanitize_model_folder_name("../evil").is_err());
        assert!(sanitize_model_folder_name("").is_err());
        assert_eq!(sanitize_model_folder_name("my:cool*model").unwrap(), "my_cool_model");
    }

    #[test]
    fn import_switch_list_delete_lifecycle() {
        let tmp = std::env::temp_dir().join(format!("asuna_l2d_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data_dir = tmp.join("data");
        let src = tmp.join("src").join("雪熊企划_八千代辉夜姬");
        create_sample_model(&src, "kaguya", "kaguya.moc3");
        fs::write(src.join("avatar.png"), b"PNG").unwrap();

        // Import twice -> collision adds -2
        let m1 = import_live2d_model_impl(&data_dir, &src, None).unwrap();
        assert_eq!(m1.id, "雪熊企划_八千代辉夜姬");
        assert_eq!(m1.expression_count, 2);
        assert!(m1.preview_image.as_deref().unwrap().ends_with("avatar.png"));

        let m2 = import_live2d_model_impl(&data_dir, &src, None).unwrap();
        assert_eq!(m2.id, "雪熊企划_八千代辉夜姬-2");

        // Create companion referencing m1
        let comp_dir = data_dir.join("characters").join("asuna");
        fs::create_dir_all(&comp_dir).unwrap();
        fs::write(
            comp_dir.join("character.yaml"),
            "name: Asuna\nlive2d_model: haru\nvoice: default\ndefault_emotion: warm\n",
        )
        .unwrap();

        // Switch companion to m1 (preserves name/voice/default_emotion)
        let switched = set_companion_live2d_model_impl(&data_dir, None, "asuna", &m1.id).unwrap();
        assert!(switched.is_active);
        let yaml = fs::read_to_string(comp_dir.join("character.yaml")).unwrap();
        assert!(yaml.contains("name: Asuna"));
        assert!(yaml.contains("voice: default"));
        assert!(yaml.contains("default_emotion: warm"));
        assert!(yaml.contains(&format!("live2d_model: \"{}\"", m1.id)));

        // Create second companion referencing m2 -> deleting m2 must also be blocked
        let other_dir = data_dir.join("characters").join("mira");
        fs::create_dir_all(&other_dir).unwrap();
        fs::write(
            other_dir.join("character.yaml"),
            format!("name: Mira\nlive2d_model: \"{}\"\n", m2.id),
        )
        .unwrap();
        assert!(delete_live2d_model_impl(&data_dir, &m2.id, true).is_err());

        // Free m2 from other companion so cleanup test can delete it
        create_sample_model(&data_dir.join("models/live2d/haru"), "haru", "haru.moc3");
        set_companion_live2d_model_impl(&data_dir, None, "mira", "haru").unwrap();

        // Delete m1 while active -> blocked
        assert!(delete_live2d_model_impl(&data_dir, &m1.id, true).is_err());

        // Delete builtin haru -> blocked
        assert!(delete_live2d_model_impl(&data_dir, "haru", true).is_err());

        // Delete path traversal -> blocked
        assert!(delete_live2d_model_impl(&data_dir, "../x", true).is_err());

        // Delete unused m2 + mapping -> succeeds
        let map_path = data_dir.join("models").join("expression_mappings").join(format!("{}.json", m2.id));
        fs::create_dir_all(map_path.parent().unwrap()).unwrap();
        fs::write(&map_path, "{}").unwrap();
        let del = delete_live2d_model_impl(&data_dir, &m2.id, true).unwrap();
        assert_eq!(del.deleted, m2.id);
        assert!(!map_path.exists());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn list_sorts_active_then_builtin_then_alpha() {
        let tmp = std::env::temp_dir().join(format!("asuna_l2d_sort_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data_dir = tmp.join("data");
        create_sample_model(&data_dir.join("models/live2d/zeta"), "zeta", "zeta.moc3");
        create_sample_model(&data_dir.join("models/live2d/haru"), "haru", "haru.moc3");
        create_sample_model(&data_dir.join("models/live2d/alpha"), "alpha", "alpha.moc3");
        let comp = data_dir.join("characters/asuna");
        fs::create_dir_all(&comp).unwrap();
        fs::write(comp.join("character.yaml"), "name: Asuna\nlive2d_model: zeta\n").unwrap();

        let list = list_live2d_models_impl(&data_dir, None, Some("asuna"));
        let ids: Vec<&str> = list.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["zeta", "haru", "alpha"]);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn auto_maps_any_language_by_exp3_parameters() {
        let tmp = std::env::temp_dir().join(format!("asuna_l2d_automap_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data_dir = tmp.join("data");
        let src = tmp.join("src").join("任意模型");
        fs::create_dir_all(&src).unwrap();

        let write_exp = |fname: &str, params: Value| {
            let j = serde_json::json!({ "Type": "Live2D Expression", "Parameters": params });
            fs::write(src.join(fname), serde_json::to_string(&j).unwrap()).unwrap();
        };
        write_exp("00.exp3.json", serde_json::json!([]));
        write_exp("笑顔.exp3.json", serde_json::json!([
            { "Id": "ParamEyeLSmile", "Value": 1.0, "Blend": "Overwrite" },
            { "Id": "ParamEyeRSmile", "Value": 1.0, "Blend": "Overwrite" },
            { "Id": "ParamMouthForm", "Value": 1.0, "Blend": "Overwrite" }
        ]));
        write_exp("泪珠.exp3.json", serde_json::json!([
            { "Id": "ParamBrowLAngle", "Value": 0.6, "Blend": "Add" },
            { "Id": "ParamBrowRAngle", "Value": 0.6, "Blend": "Add" },
            { "Id": "ParamMouthForm", "Value": -0.8, "Blend": "Add" }
        ]));
        write_exp("기쁨_cheek.exp3.json", serde_json::json!([
            { "Id": "ParamCheek", "Value": 1.0, "Blend": "Overwrite" }
        ]));
        write_exp("удивление.exp3.json", serde_json::json!([
            { "Id": "ParamEyeLOpen", "Value": 1.3, "Blend": "Overwrite" },
            { "Id": "ParamEyeROpen", "Value": 1.3, "Blend": "Overwrite" },
            { "Id": "ParamBrowLY", "Value": 0.8, "Blend": "Add" },
            { "Id": "ParamBrowRY", "Value": 0.8, "Blend": "Add" },
            { "Id": "ParamMouthOpenY", "Value": 0.9, "Blend": "Overwrite" }
        ]));
        let m3 = serde_json::json!({
            "Version": 3,
            "FileReferences": {
                "Moc": "model.moc3",
                "Expressions": [
                    { "Name": "00", "File": "00.exp3.json" },
                    { "Name": "笑顔", "File": "笑顔.exp3.json" },
                    { "Name": "泪珠", "File": "泪珠.exp3.json" },
                    { "Name": "기쁨_cheek", "File": "기쁨_cheek.exp3.json" },
                    { "Name": "удивление", "File": "удивление.exp3.json" }
                ]
            }
        });
        fs::write(src.join("model.model3.json"), serde_json::to_string(&m3).unwrap()).unwrap();
        fs::write(src.join("model.moc3"), b"MOC3").unwrap();

        let entry = import_live2d_model_impl(&data_dir, &src, None).unwrap();
        assert!(entry.has_mapping);
        let map_json: HashMap<String, String> = serde_json::from_str(
            &fs::read_to_string(data_dir.join("models/expression_mappings").join(format!("{}.json", entry.id))).unwrap()
        ).unwrap();
        assert_eq!(map_json.get("neutral").map(String::as_str), Some("00"));
        assert_eq!(map_json.get("happy").map(String::as_str), Some("笑顔"));
        assert_eq!(map_json.get("sad").map(String::as_str), Some("泪珠"));
        assert_eq!(map_json.get("blush").map(String::as_str), Some("기쁨_cheek"));
        assert_eq!(map_json.get("surprised").map(String::as_str), Some("удивление"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn auto_map_bug1_bug2_and_multiply_guards() {
        let tmp = std::env::temp_dir().join(format!("asuna_l2d_bug12_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data_dir = tmp.join("data");
        let src = tmp.join("src").join("kaguya_test");
        fs::create_dir_all(&src).unwrap();

        let write_exp = |fname: &str, params: Value| {
            let j = serde_json::json!({ "Type": "Live2D Expression", "Parameters": params });
            fs::write(src.join(fname), serde_json::to_string(&j).unwrap()).unwrap();
        };
        // Loose custom toggle with magnitude 1.0 -> must NOT be mapped to neutral
        write_exp("泪珠.exp3.json", serde_json::json!([
            { "Id": "ParamExpression_2", "Value": 1.0, "Blend": "Add" }
        ]));
        // Add-blend wide eyes -> must map to surprised
        write_exp("wide_add.exp3.json", serde_json::json!([
            { "Id": "ParamEyeLOpen", "Value": 0.35, "Blend": "Add" },
            { "Id": "ParamEyeROpen", "Value": 0.35, "Blend": "Add" }
        ]));
        // Single-eye wink (missing R eye) -> must map to smirk
        write_exp("wink_l.exp3.json", serde_json::json!([
            { "Id": "ParamEyeLOpen", "Value": 0.0, "Blend": "Overwrite" }
        ]));
        // Multiply=0.0 cheek -> must NOT map to blush
        write_exp("cheek_off.exp3.json", serde_json::json!([
            { "Id": "ParamCheek", "Value": 0.0, "Blend": "Multiply" }
        ]));
        // cdi3.json present in bundle
        fs::write(
            src.join("model.cdi3.json"),
            serde_json::json!({
                "Version": 3,
                "Parameters": [{ "Id": "ParamExpression_2", "GroupId": "", "Name": "泪珠" }],
                "ParameterGroups": [],
                "Parts": []
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            src.join("model.model3.json"),
            serde_json::json!({
                "Version": 3,
                "FileReferences": {
                    "Moc": "model.moc3",
                    "DisplayInfo": "model.cdi3.json"
                }
            })
            .to_string(),
        )
        .unwrap();
        fs::write(src.join("model.moc3"), b"MOC3").unwrap();

        let entry = import_live2d_model_impl(&data_dir, &src, None).unwrap();
        let map_json: HashMap<String, String> = serde_json::from_str(
            &fs::read_to_string(
                data_dir
                    .join("models/expression_mappings")
                    .join(format!("{}.json", entry.id)),
            )
            .unwrap(),
        )
        .unwrap();

        // BUG-1: active crying toggle never mis-mapped to neutral
        assert_ne!(map_json.get("neutral").map(String::as_str), Some("泪珠"));
        // BUG-2: Add-blend eye open -> surprised; single-eye wink -> smirk
        assert_eq!(map_json.get("surprised").map(String::as_str), Some("wide_add"));
        assert_eq!(map_json.get("smirk").map(String::as_str), Some("wink_l"));
        // Multiply=0.0 cheek never mapped to blush
        assert_eq!(map_json.get("blush"), None);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn auto_map_overwrite_clears_stale_file() {
        let tmp = std::env::temp_dir().join(format!("asuna_l2d_stale_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let data_dir = tmp.join("data");
        let model_dir = data_dir.join("models/live2d/custom_only");
        fs::create_dir_all(&model_dir).unwrap();

        fs::write(
            model_dir.join("toggle.exp3.json"),
            serde_json::json!({
                "Type": "Live2D Expression",
                "Parameters": [{ "Id": "ParamCustomToggle", "Value": 1.0, "Blend": "Add" }]
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            model_dir.join("model.model3.json"),
            serde_json::json!({
                "Version": 3,
                "FileReferences": { "Moc": "model.moc3" }
            })
            .to_string(),
        )
        .unwrap();
        fs::write(model_dir.join("model.moc3"), b"MOC3").unwrap();

        let map_path = data_dir.join("models/expression_mappings/custom_only.json");
        fs::create_dir_all(map_path.parent().unwrap()).unwrap();
        fs::write(&map_path, r#"{ "neutral": "toggle" }"#).unwrap();
        assert!(map_path.is_file());

        let result = auto_generate_expression_mapping_with_opts(
            &data_dir,
            "custom_only",
            &model_dir,
            true,
        );
        assert!(result.is_none());
        assert!(!map_path.exists());

        let _ = fs::remove_dir_all(&tmp);
    }
}
