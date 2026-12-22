use std::fs;
use std::path::Path;

use crate::Result;

/// Remove all user-generated app data (memories, journals, screenshots, uploads,
/// companion stores, notes, reminders, timers, outfits, vault, and configs) while
/// keeping imported/bundled Live2D and VRM model assets.
pub fn reset_app_data(data_dir: &Path) -> Result<()> {
    let dirs = [
        "companion-home",
        "characters",
        "data",
        "uploads",
        "screenshots",
        "journal",
        "journals",
        "notes",
        "logs",
        "cache",
        "sessions",
        "scrapbook",
    ];
    for dir in dirs {
        remove_dir_if_exists(&data_dir.join(dir))?;
    }
    remove_dir_if_exists(&data_dir.join("models").join("expression_mappings"))?;

    let files = [
        "auto_reply.json",
        "banter_vault.json",
        "long_memory.json",
        "habits_store.json",
        "soul_store.json",
        "heart_store.json",
        "presence_config.json",
        "voice_identity.json",
        "body_store.json",
        "moments_store.json",
        "assist_store.json",
        "schedule.ics",
        "task_queue.json",
        "mischief_notes.json",
        "config.json",
    ];
    for file in files {
        remove_file_if_exists(&data_dir.join(file))?;
    }

    // Also remove any leftover .png / .jpg / .jpeg / .webp / .json / .ics / .log / .txt files in data_dir root
    if let Ok(entries) = fs::read_dir(data_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    let ext_l = ext.to_lowercase();
                    if matches!(
                        ext_l.as_str(),
                        "json" | "ics" | "log" | "txt" | "png" | "jpg" | "jpeg" | "webp" | "md"
                    ) {
                        let _ = fs::remove_file(path);
                    }
                }
            }
        }
    }
    Ok(())
}

fn remove_file_if_exists(path: &Path) -> Result<()> {
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn remove_dir_if_exists(path: &Path) -> Result<()> {
    if path.exists() {
        fs::remove_dir_all(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn reset_removes_characters_and_data_but_not_models_root() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("characters/rika")).unwrap();
        fs::create_dir_all(root.join("data/users/u1/sessions")).unwrap();
        fs::create_dir_all(root.join("models/live2d/demo")).unwrap();
        fs::create_dir_all(root.join("models/expression_mappings")).unwrap();
        fs::write(root.join("models/live2d/demo/model.json"), "{}").unwrap();

        reset_app_data(root).unwrap();

        assert!(!root.join("characters").exists());
        assert!(!root.join("data").exists());
        assert!(!root.join("models/expression_mappings").exists());
        assert!(root.join("models/live2d/demo/model.json").exists());
    }
}
