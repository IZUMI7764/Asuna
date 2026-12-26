#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod acp;
mod bundled_assets;
mod commands;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod tray;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod whisper;
mod window;

use meuxe_core::character::CharacterLoader;
use meuxe_core::config::ConfigManager;
use meuxe_core::expressions::ExpressionManager;
use meuxe_core::memory::CompanionMemory;
use meuxe_core::session::SessionStore;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::acp::AcpConnectionManager;
use tauri::Manager;

pub struct AppState {
    pub data_dir: PathBuf,
    pub resource_dir: Option<PathBuf>,
    pub config: ConfigManager,
    pub characters: CharacterLoader,
    pub sessions: SessionStore,
    pub memory: CompanionMemory,
    pub expressions: ExpressionManager,
    pub chat_cancel: std::sync::Mutex<Option<tokio_util::sync::CancellationToken>>,
    pub chat_permission_responders:
        std::sync::Mutex<HashMap<String, tokio::sync::oneshot::Sender<bool>>>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub acp: Mutex<AcpConnectionManager>,
}

// Broadcast an event to ALL windows (used by global shortcuts)
#[tauri::command]
fn broadcast_event(app: tauri::AppHandle, event: String) -> Result<(), String> {
    use tauri::Emitter;
    app.emit(&event, ()).map_err(|e| e.to_string())
}

// Command to get the app data directory path
#[tauri::command]
fn get_data_dir(state: tauri::State<Arc<AppState>>) -> String {
    state.data_dir.to_string_lossy().to_string()
}

// Command to resolve a relative asset path to a convertFileSrc-compatible URL
#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
struct ResolvedAssetPath {
    path: String,
    root: String,
}

#[tauri::command]
fn resolve_asset_path(
    app: tauri::AppHandle,
    state: tauri::State<Arc<AppState>>,
    path: String,
) -> Result<ResolvedAssetPath, String> {
    let clean = path.trim_start_matches('/');
    if clean.is_empty() {
        return Err("Asset path is empty".into());
    }
    if Path::new(clean).is_absolute() {
        return Err(format!("Absolute asset paths are not allowed: {clean}"));
    }
    if Path::new(clean)
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        return Err(format!("Asset path must not contain '..': {clean}"));
    }

    if let Some(resolved) = resolve_under_root(&state.data_dir, clean) {
        return Ok(ResolvedAssetPath {
            path: resolved.to_string_lossy().to_string(),
            root: "app_data".to_string(),
        });
    }

    if let Some(resource_dir) = &state.resource_dir {
        if let Some(resolved) = resolve_under_root(resource_dir, clean) {
            return Ok(ResolvedAssetPath {
                path: resolved.to_string_lossy().to_string(),
                root: "resources".to_string(),
            });
        }
    } else if let Ok(resource_dir) = app.path().resource_dir() {
        if let Some(resolved) = resolve_under_root(&resource_dir, clean) {
            return Ok(ResolvedAssetPath {
                path: resolved.to_string_lossy().to_string(),
                root: "resources".to_string(),
            });
        }
    }

    if cfg!(debug_assertions) {
        let dev_candidates = [PathBuf::from(clean), PathBuf::from("..").join(clean)];
        for candidate in dev_candidates {
            if candidate.is_file() {
                let resolved = std::path::absolute(&candidate).unwrap_or(candidate);
                return Ok(ResolvedAssetPath {
                    path: resolved.to_string_lossy().to_string(),
                    root: "dev".to_string(),
                });
            }
        }
    }

    Err(format!("Asset not found: {clean}"))
}

#[tauri::command]
fn read_asset_text(
    app: tauri::AppHandle,
    state: tauri::State<Arc<AppState>>,
    path: String,
) -> Result<String, String> {
    let resolved = resolve_asset_path(app, state, path)?;
    std::fs::read_to_string(&resolved.path)
        .map_err(|e| format!("Failed to read {}: {e}", resolved.path))
}

fn resolve_under_root(root: &Path, relative: &str) -> Option<PathBuf> {
    let rel = Path::new(relative);
    if rel.is_absolute() {
        return None;
    }
    if rel
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        return None;
    }

    let candidate = root.join(rel);
    if !candidate.is_file() {
        return None;
    }

    let canonical_root = root.canonicalize().ok()?;
    let canonical_file = candidate.canonicalize().ok()?;
    // Canonical paths are only for the containment check; return the plain join so
    // Windows callers don't get a `\\?\` UNC prefix that breaks asset-scope matching.
    if canonical_file.starts_with(&canonical_root) {
        Some(candidate)
    } else {
        None
    }
}

fn allow_webview_autoplay(app: &mut tauri::App) {
    #[cfg(target_os = "linux")]
    {
        use tauri::Manager;
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.with_webview(|webview| {
                use webkit2gtk::{SettingsExt, WebViewExt};
                if let Some(settings) = webview.inner().settings() {
                    settings.set_media_playback_requires_user_gesture(false);
                }
            });
        }
    }
    let _ = app;
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    std::env::set_var("PATH", commands::agent_setup::augmented_path_env());

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_shell::init());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build());

    builder
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("Failed to get app data directory");
            std::fs::create_dir_all(&data_dir).expect("Failed to create data directory");
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if let Err(err) = acp::ensure_companion_home(&data_dir) {
                eprintln!("[acp] failed to create companion-home: {err}");
            }

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            whisper::load_whisper_model(&data_dir);

            let resource_dir = app.path().resource_dir().ok();
            if let Some(resource_dir) = resource_dir.as_ref() {
                if let Err(err) = bundled_assets::seed_bundled_models(resource_dir, &data_dir) {
                    eprintln!("[bundled_assets] failed to seed bundled models: {err}");
                }
            }

            let bundled_expression_root = resource_dir.as_ref().map(|dir| dir.join("models"));

            let state = AppState {
                data_dir: data_dir.clone(),
                resource_dir,
                config: ConfigManager::new(&data_dir),
                characters: CharacterLoader::new(&data_dir),
                sessions: SessionStore::new(&data_dir),
                memory: CompanionMemory::new(&data_dir),
                expressions: ExpressionManager::new_with_bundled_root(
                    &data_dir,
                    bundled_expression_root,
                ),
                chat_cancel: std::sync::Mutex::new(None),
                chat_permission_responders: std::sync::Mutex::new(HashMap::new()),
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                acp: Mutex::new(AcpConnectionManager::default()),
            };

            let initial_always_on_top = state
                .config
                .load()
                .map(|c| c.always_on_top)
                .unwrap_or(false);

            app.manage(Arc::new(state));

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if initial_always_on_top {
                if let Some(main_win) = app.get_webview_window("main") {
                    let _ = main_win.set_always_on_top(true);
                }
            }

            // Setup system tray
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if let Err(err) = tray::setup_tray(app.handle()) {
                eprintln!("[tray] disabled: {err}");
            }

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                let presence = acp::presence_engine::load_presence(&data_dir);
                let launched_tray = std::env::args().any(|a| a == "--tray");
                if presence.tray_first || launched_tray {
                    window::hide_main_window(app.handle());
                }
                if let Err(err) =
                    acp::presence_engine::register_summon_hotkey(app.handle(), &presence.global_hotkey)
                {
                    eprintln!("[presence] hotkey disabled: {err}");
                }
            }

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            acp::proactive::start_proactive_monitor(app.handle().clone(), data_dir.clone());

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            acp::assist_engine::start_assist_monitor(app.handle().clone(), data_dir.clone());

            allow_webview_autoplay(app);

            Ok(())
        })
        .invoke_handler(build_invoke_handler())
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if matches!(
                event,
                tauri::RunEvent::Exit | tauri::RunEvent::ExitRequested { .. }
            ) {
                if let Some(state) = app.try_state::<Arc<AppState>>() {
                    acp::invalidate_acp(state.inner());
                }
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let _ = (app, event);
        });
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn build_invoke_handler() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        commands::config::config_get,
        commands::config::config_save,
        commands::config::config_set_active_character,
        commands::config::config_reset_all,
        commands::config::llm_detect_models,
        commands::config::config_reset_onboarding,
        commands::characters::characters_list,
        commands::characters::characters_get,
        commands::characters::characters_create,
        commands::characters::characters_delete,
        commands::characters::models_list,
        commands::characters::models_import_live2d_dialog,
        commands::characters::models_import_vrm_dialog,
        commands::characters::models_install_from_url,
        commands::characters::models_delete,
        commands::chat::chat_send,
        commands::chat::chat_save_attachment,
        commands::chat::chat_cancel,
        commands::chat::chat_tool_confirm,
        commands::chat::chat_history,
        commands::chat::chat_clear,
        commands::agent_setup::agent_setup_status,
        commands::agent_setup::agent_setup_install,
        commands::agent_setup::agent_models_list,
        commands::memory::memory_snapshot,
        commands::memory::memory_add_fact,
        commands::memory::memory_update_fact,
        commands::memory::memory_forget_fact,
        commands::memory::memory_forget_moment,
        commands::memory::memory_reset,
        commands::expressions::expressions_supported,
        commands::expressions::expressions_model_list,
        commands::expressions::expressions_get,
        commands::expressions::expressions_save,
        commands::tts::tts_voices,
        commands::tts::tts_preview,
        commands::voice::voice_transcribe,
        commands::voice::voice_transcribe_local,
        commands::voice::voice_whisper_status,
        commands::voice::voice_whisper_download,
        window::window_toggle_mini,
        window::window_toggle_freeroam,
        window::window_set_always_on_top,
        window::window_expand,
        window::desktop_list_items,
        window::desktop_open_item,
        window::window_list_monitors,
        window::window_remember_monitor,
        window::window_move_to_monitor,
        acp::auto_reply::auto_reply_get,
        acp::auto_reply::auto_reply_set,
        acp::cdp_browser::cdp_get_status,
        acp::cdp_browser::cdp_launch_browser,
        acp::banter_vault::banter_list,
        acp::banter_vault::banter_add,
        acp::banter_vault::banter_delete,
        acp::mischief::mischief_drop_note,
        acp::mischief::mischief_fake_alert,
        acp::long_memory::long_memory_get,
        acp::long_memory::long_memory_add_episode,
        acp::long_memory::long_memory_upsert_entity,
        acp::long_memory::long_memory_add_first,
        acp::long_memory::long_memory_write_journal,
        acp::long_memory::long_memory_add_grudge,
        acp::long_memory::long_memory_apologize,
        acp::long_memory::long_memory_add_boundary,
        acp::long_memory::long_memory_complete_ritual,
        acp::habits::habits_get,
        acp::habits::habits_record,
        acp::habits::habits_snooze_wellness,
        acp::context_awareness::context_active_profile,
        acp::context_awareness::context_now_playing,
        acp::context_awareness::context_describe_scene,
        acp::context_awareness::context_notification_digest,
        acp::context_awareness::context_clipboard_safe,
        acp::context_awareness::context_schedule_list,
        acp::context_awareness::context_schedule_import_ics,
        acp::soul_engine::soul_get_status,
        acp::soul_engine::soul_set_opinion,
        acp::soul_engine::soul_privacy_lock,
        acp::soul_engine::soul_vault_list,
        acp::soul_engine::soul_vault_add,
        acp::soul_engine::soul_milestones,
        acp::soul_engine::soul_save_snapshot,
        acp::soul_engine::soul_ensure_daemon,
        acp::heart_engine::heart_get_status,
        acp::heart_engine::heart_clear_unfinished,
        acp::heart_engine::heart_answer_daily_question,
        acp::heart_engine::heart_set_care_mode,
        acp::heart_engine::heart_react_song,
        acp::heart_engine::heart_add_keepsake,
        acp::heart_engine::heart_set_nickname,
        acp::heart_engine::heart_start_repair,
        acp::heart_engine::heart_repair_step,
        acp::heart_engine::heart_set_shared_silence,
        acp::heart_engine::heart_work_comment,
        acp::presence_engine::presence_get_config,
        acp::presence_engine::presence_set_wake_names,
        acp::presence_engine::presence_set_tray_first,
        acp::presence_engine::presence_set_overlay_enabled,
        acp::presence_engine::presence_set_hotkey,
        acp::presence_engine::presence_set_autostart,
        acp::presence_engine::presence_wake_summon,
        acp::voice_identity::voice_identity_get,
        acp::voice_identity::voice_identity_set,
        acp::voice_identity::voice_identity_ack_phrase,
        acp::voice_identity::voice_speaker_enroll,
        acp::voice_identity::voice_speaker_verify,
        acp::voice_identity::voice_tone_analyze,
        acp::voice_identity::voice_style_learn,
        acp::voice_identity::voice_draft_reply,
        acp::body_engine::body_drag_reaction,
        acp::body_engine::body_get_wardrobe,
        acp::body_engine::body_set_outfit,
        acp::body_engine::body_add_custom_outfit,
        acp::body_engine::body_react_screen_event,
        acp::body_engine::body_trigger_gesture,
        acp::moments_engine::moments_get_status,
        acp::moments_engine::moments_start_watch,
        acp::moments_engine::moments_watch_react,
        acp::moments_engine::moments_end_watch,
        acp::moments_engine::moments_set_focus_buddy,
        acp::moments_engine::moments_tell_story,
        acp::moments_engine::moments_calendar_list,
        acp::moments_engine::moments_calendar_add,
        acp::moments_engine::moments_scrapbook_list,
        acp::moments_engine::moments_scrapbook_add,
        acp::moments_engine::moments_surprise_plan,
        acp::moments_engine::moments_surprise_reveal,
        acp::assist_engine::assist_get_status,
        acp::assist_engine::assist_handoff_summary,
        acp::assist_engine::assist_add_reminder,
        acp::assist_engine::assist_ack_reminder,
        acp::assist_engine::assist_list_reminders,
        acp::assist_engine::assist_set_guard_mode,
        acp::assist_engine::assist_check_error_text,
        acp::assist_engine::assist_conversation_recap,
        acp::assist_engine::assist_set_timer,
        acp::assist_engine::assist_cancel_timer,
        acp::assist_engine::assist_list_timers,
        acp::wake_launcher::presence_get_wake_launcher,
        acp::wake_launcher::presence_set_wake_launcher,
        acp::wake_launcher::media_play_song,
        acp::media_engine::media_generate_image,
        acp::media_engine::media_proxy_url,
        acp::usage_monitor::agent_usage_status,
        commands::live2d_studio::live2d_save_catalog,
        commands::live2d_studio::live2d_get_catalog,
        commands::live2d_studio::live2d_save_overrides,
        commands::live2d_studio::live2d_get_overrides,
        commands::live2d_studio::live2d_list_custom_assets,
        commands::live2d_studio::live2d_save_custom_motion,
        commands::live2d_studio::live2d_save_custom_expression,
        commands::live2d_studio::live2d_delete_custom_asset,
        commands::live2d_studio::live2d_set_active_model,
        commands::live2d_models::list_live2d_models,
        commands::live2d_models::import_live2d_model,
        commands::live2d_models::set_companion_live2d_model,
        commands::live2d_models::delete_live2d_model,
        commands::live2d_models::pick_live2d_model_source,
        commands::live2d_models::open_live2d_models_folder,
        commands::live2d_bundle::inspect_live2d_model_bundle,
        commands::live2d_models::auto_map_live2d_model,
        acp::proactive::set_watch_along,
        acp::native_daemon::get_active_window_rect,
        get_data_dir,
        broadcast_event,
        resolve_asset_path,
        read_asset_text,
    ]
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn build_invoke_handler() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        commands::config::config_get,
        commands::config::config_save,
        commands::config::config_set_active_character,
        commands::config::config_reset_all,
        commands::config::llm_detect_models,
        commands::config::config_reset_onboarding,
        commands::characters::characters_list,
        commands::characters::characters_get,
        commands::characters::characters_create,
        commands::characters::characters_delete,
        commands::characters::models_list,
        commands::characters::models_import_live2d_dialog,
        commands::characters::models_import_vrm_dialog,
        commands::characters::models_install_from_url,
        commands::characters::models_delete,
        commands::chat::chat_send,
        commands::chat::chat_save_attachment,
        commands::chat::chat_cancel,
        commands::chat::chat_tool_confirm,
        commands::chat::chat_history,
        commands::chat::chat_clear,
        commands::agent_setup::agent_setup_status,
        commands::agent_setup::agent_setup_install,
        commands::agent_setup::agent_models_list,
        commands::memory::memory_snapshot,
        commands::memory::memory_add_fact,
        commands::memory::memory_update_fact,
        commands::memory::memory_forget_fact,
        commands::memory::memory_forget_moment,
        commands::memory::memory_reset,
        commands::expressions::expressions_supported,
        commands::expressions::expressions_model_list,
        commands::expressions::expressions_get,
        commands::expressions::expressions_save,
        commands::tts::tts_voices,
        commands::tts::tts_preview,
        commands::voice::voice_transcribe,
        commands::voice::voice_transcribe_local,
        commands::voice::voice_whisper_status,
        commands::voice::voice_whisper_download,
        window::window_toggle_mini,
        window::window_toggle_freeroam,
        window::window_set_always_on_top,
        window::window_expand,
        window::desktop_list_items,
        window::desktop_open_item,
        window::window_list_monitors,
        window::window_remember_monitor,
        window::window_move_to_monitor,
        commands::live2d_studio::live2d_save_catalog,
        commands::live2d_studio::live2d_get_catalog,
        commands::live2d_studio::live2d_save_overrides,
        commands::live2d_studio::live2d_get_overrides,
        commands::live2d_studio::live2d_list_custom_assets,
        commands::live2d_studio::live2d_save_custom_motion,
        commands::live2d_studio::live2d_save_custom_expression,
        commands::live2d_studio::live2d_delete_custom_asset,
        commands::live2d_studio::live2d_set_active_model,
        commands::live2d_models::list_live2d_models,
        commands::live2d_models::import_live2d_model,
        commands::live2d_models::set_companion_live2d_model,
        commands::live2d_models::delete_live2d_model,
        commands::live2d_models::pick_live2d_model_source,
        commands::live2d_models::open_live2d_models_folder,
        commands::live2d_bundle::inspect_live2d_model_bundle,
        commands::live2d_models::auto_map_live2d_model,
        commands::android_control::android_check_root,
        commands::android_control::android_get_notif_config,
        commands::android_control::android_set_notif_config,
        commands::android_control::android_open_permission,
        commands::android_control::android_grant_all_root_permissions,
        commands::android_control::android_read_notifications,
        commands::android_control::android_request_root,
        commands::android_control::android_set_root_enabled,
        commands::android_control::android_set_controls_enabled,
        commands::android_control::android_shell,
        commands::android_control::android_open_url,
        commands::android_control::android_open_app,
        commands::android_control::android_media,
        commands::android_control::android_tap,
        commands::android_control::android_swipe,
        commands::android_control::android_type,
        commands::android_control::android_key,
        commands::android_control::android_screenshot,
        commands::android_control::android_device_info,
        get_data_dir,
        broadcast_event,
        resolve_asset_path,
        read_asset_text,
    ]
}
