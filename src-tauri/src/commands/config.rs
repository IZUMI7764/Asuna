#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::acp::{invalidate_acp, invalidate_acp_if_agent_changed};
use crate::bundled_assets::seed_bundled_models;
use crate::commands::require_id;
use crate::AppState;
use meuxe_core::config::types::AppConfig;
use meuxe_core::reset;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub fn config_get(state: State<Arc<AppState>>) -> Result<AppConfig, String> {
    let config = state.config.load().map_err(|e| e.to_string())?;
    Ok(meuxe_core::config::ConfigManager::mask_config(&config))
}

#[tauri::command]
pub fn config_save(state: State<Arc<AppState>>, config: AppConfig) -> Result<(), String> {
    let previous = state.config.load().map_err(|e| e.to_string())?;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    invalidate_acp_if_agent_changed(&state, &previous.agent, &config.agent);
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = &previous;
    state.config.save(&config).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn config_set_active_character(
    state: State<Arc<AppState>>,
    character_id: String,
) -> Result<(), String> {
    require_id(&character_id)?;

    state
        .config
        .set_active_character(&character_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn config_reset_all(state: State<Arc<AppState>>) -> Result<(), String> {
    {
        let mut lock = state.chat_cancel.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(token) = lock.take() {
            token.cancel();
        }
    }

    reset::reset_app_data(&state.data_dir).map_err(|e| e.to_string())?;
    state.characters.clear_cache();
    state.memory.invalidate_all();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        // Reset in-memory companion engine flags and Windows auto-start entry
        let _ = crate::acp::soul_engine::load_soul(&state.data_dir);
        let _ = crate::acp::heart_engine::load_heart(&state.data_dir);
        let _ = crate::acp::moments_engine::load_moments(&state.data_dir);
        let _ = crate::acp::assist_engine::load_assist(&state.data_dir);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let _ = std::process::Command::new("reg")
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "Asuna",
                    "/f",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            crate::acp::wake_launcher::remove_wake_watcher_registry();
        }
    }
    state.config.reset_to_default().map_err(|e| e.to_string())?;
    if let Some(resource_dir) = &state.resource_dir {
        if let Err(err) = seed_bundled_models(resource_dir, &state.data_dir) {
            eprintln!("[bundled_assets] failed to re-seed bundled models: {err}");
        }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    invalidate_acp(&state);
    Ok(())
}

#[tauri::command]
pub fn config_reset_onboarding(state: State<Arc<AppState>>) -> Result<(), String> {
    state.config.reset_onboarding().map_err(|e| e.to_string())
}
