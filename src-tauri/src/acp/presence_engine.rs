use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PresenceConfig {
    /// 14.1 Wake words & nicknames that summon Asuna
    pub wake_names: Vec<String>,
    /// 14.2 Start silently in system tray with overlay hidden
    pub tray_first: bool,
    /// 14.3 Opt-in floating avatar overlay over any app or game
    pub overlay_enabled: bool,
    /// 14.4 Global hotkey combo to summon Asuna without stealing focus
    pub global_hotkey: String,
    /// 14.5 Auto-start quietly on Windows login
    pub auto_start: bool,
}

impl Default for PresenceConfig {
    fn default() -> Self {
        Self {
            wake_names: vec![
                "asuna".into(),
                "hey asuna".into(),
                "hi asuna".into(),
                "ok asuna".into(),
            ],
            tray_first: false,
            overlay_enabled: true,
            global_hotkey: "Alt+Shift+A".into(),
            auto_start: false,
        }
    }
}

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("presence_config.json")
}

pub fn load_presence(data_dir: &Path) -> PresenceConfig {
    std::fs::read_to_string(store_path(data_dir))
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default()
}

pub fn save_presence(data_dir: &Path, cfg: &PresenceConfig) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(store_path(data_dir), json).map_err(|e| e.to_string())
}

/// 14.4 Register (or re-register) the global summon hotkey on desktop.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn register_summon_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
    let clean = hotkey.trim();
    if clean.is_empty() {
        return Ok(());
    }
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    gs.on_shortcut(clean, |app_handle, _shortcut, event| {
        if event.state() == ShortcutState::Pressed {
            let data_dir = app_handle
                .try_state::<Arc<AppState>>()
                .map(|s| s.data_dir.clone());
            let use_overlay = data_dir
                .as_deref()
                .map(|d| load_presence(d).overlay_enabled)
                .unwrap_or(true);
            if use_overlay {
                crate::window::toggle_summon_overlay(app_handle);
            } else {
                crate::window::toggle_main_visibility(app_handle);
            }
        }
    })
    .map_err(|e| format!("Failed to register hotkey '{clean}': {e}"))?;
    Ok(())
}

/// 14.5 Set/remove Windows HKCU Run registry entry for quiet login auto-start.
#[cfg(windows)]
fn apply_windows_autostart(enabled: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "Asuna";

    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let launch_cmd = format!("\"{}\" --tray", exe.to_string_lossy());
        let status = std::process::Command::new("reg")
            .args([
                "add",
                RUN_KEY,
                "/v",
                VALUE_NAME,
                "/t",
                "REG_SZ",
                "/d",
                &launch_cmd,
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("Failed to add Asuna auto-start registry entry".into());
        }
    } else {
        let _ = std::process::Command::new("reg")
            .args(["delete", RUN_KEY, "/v", VALUE_NAME, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    Ok(())
}

// ---------- Tauri Commands ----------

#[tauri::command]
pub fn presence_get_config(state: State<'_, Arc<AppState>>) -> Result<PresenceConfig, String> {
    Ok(load_presence(&state.data_dir))
}

#[tauri::command]
pub fn presence_set_wake_names(
    state: State<'_, Arc<AppState>>,
    names: Vec<String>,
) -> Result<PresenceConfig, String> {
    let mut cfg = load_presence(&state.data_dir);
    let mut cleaned: Vec<String> = names
        .into_iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if !cleaned.iter().any(|s| s == "asuna") {
        cleaned.insert(0, "asuna".to_string());
    }
    cleaned.dedup();
    cfg.wake_names = cleaned;
    save_presence(&state.data_dir, &cfg)?;
    Ok(cfg)
}

#[tauri::command]
pub fn presence_set_tray_first(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<PresenceConfig, String> {
    let mut cfg = load_presence(&state.data_dir);
    cfg.tray_first = enabled;
    save_presence(&state.data_dir, &cfg)?;
    Ok(cfg)
}

#[tauri::command]
pub fn presence_set_overlay_enabled(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<PresenceConfig, String> {
    let mut cfg = load_presence(&state.data_dir);
    cfg.overlay_enabled = enabled;
    save_presence(&state.data_dir, &cfg)?;
    Ok(cfg)
}

#[tauri::command]
pub fn presence_set_hotkey(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    hotkey: String,
) -> Result<PresenceConfig, String> {
    let mut cfg = load_presence(&state.data_dir);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    register_summon_hotkey(&app, &hotkey)?;
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = app;
    cfg.global_hotkey = hotkey.trim().to_string();
    save_presence(&state.data_dir, &cfg)?;
    Ok(cfg)
}

#[tauri::command]
pub fn presence_set_autostart(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<PresenceConfig, String> {
    #[cfg(windows)]
    apply_windows_autostart(enabled)?;
    let mut cfg = load_presence(&state.data_dir);
    cfg.auto_start = enabled;
    save_presence(&state.data_dir, &cfg)?;
    Ok(cfg)
}

#[tauri::command]
pub fn presence_wake_summon(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let cfg = load_presence(&state.data_dir);
        if cfg.overlay_enabled {
            crate::window::summon_overlay_no_focus(&app)?;
        } else {
            crate::window::show_main_window(&app);
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = (app, state);
    Ok(())
}
