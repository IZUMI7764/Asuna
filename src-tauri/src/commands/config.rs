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

#[derive(serde::Serialize)]
pub struct DetectedLlmModels {
    pub provider: String,
    pub base_url: String,
    pub models: Vec<String>,
    pub recommended: String,
}

fn infer_provider_and_base_url(api_key: &str, override_url: Option<&str>) -> (&'static str, String) {
    let key = api_key.trim();
    if let Some(u) = override_url.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = u.to_ascii_lowercase();
        let prov = if lower.contains("anthropic.com") {
            "anthropic"
        } else if lower.contains("generativelanguage.googleapis.com") {
            "gemini"
        } else if lower.contains("openrouter.ai") {
            "openrouter"
        } else if lower.contains("groq.com") {
            "groq"
        } else {
            "openai"
        };
        return (prov, u.trim_end_matches('/').to_string());
    }
    if key.starts_with("AIza") {
        ("gemini", "https://generativelanguage.googleapis.com/v1beta/openai".to_string())
    } else if key.starts_with("sk-ant-") {
        ("anthropic", "https://api.anthropic.com/v1".to_string())
    } else if key.starts_with("sk-or-") {
        ("openrouter", "https://openrouter.ai/api/v1".to_string())
    } else if key.starts_with("gsk_") {
        ("groq", "https://api.groq.com/openai/v1".to_string())
    } else {
        ("openai", "https://api.openai.com/v1".to_string())
    }
}

#[tauri::command]
pub async fn llm_detect_models(
    api_key: String,
    base_url: Option<String>,
) -> Result<DetectedLlmModels, String> {
    let key = api_key.trim().to_string();
    if key.is_empty() {
        return Err("Paste an API key first.".to_string());
    }
    let (provider, resolved_base) = infer_provider_and_base_url(&key, base_url.as_deref());
    let models_url = format!("{}/models", resolved_base.trim_end_matches('/'));

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let req = if provider == "anthropic" {
        client
            .get(&models_url)
            .header("x-api-key", &key)
            .header("anthropic-version", "2023-06-01")
    } else {
        client.get(&models_url).bearer_auth(&key)
    };

    let res = req
        .send()
        .await
        .map_err(|e| format!("Could not reach {provider}: {e}"))?;
    let status = res.status();
    let raw = res.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("{provider} returned HTTP {status}"));
    }

    let json: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid model list JSON: {e}"))?;

    let mut models: Vec<String> = json["data"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item["id"].as_str().map(|s| s.trim_start_matches("models/").to_string()))
                .filter(|id| !id.is_empty())
                .collect()
        })
        .unwrap_or_default();

    models.sort();
    models.dedup();

    let recommended = models
        .iter()
        .find(|m| {
            let l = m.to_ascii_lowercase();
            l.contains("gemini-2.5-flash")
                || l.contains("gpt-4o-mini")
                || l.contains("claude-3-5-sonnet")
                || l.contains("llama-3.3-70b")
        })
        .cloned()
        .or_else(|| models.first().cloned())
        .unwrap_or_default();

    Ok(DetectedLlmModels {
        provider: provider.to_string(),
        base_url: resolved_base,
        models,
        recommended,
    })
}
