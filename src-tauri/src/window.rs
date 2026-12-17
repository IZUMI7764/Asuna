#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
#[cfg(any(target_os = "android", target_os = "ios"))]
use tauri::AppHandle;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn create_mini_widget(
    app: &AppHandle,
    selected_character_id: Option<&str>,
) -> Result<(), String> {
    if app.get_webview_window("mini").is_some() {
        return Ok(());
    }
    let mut query = "index.html?mode=mini".to_string();
    if let Some(character_id) = selected_character_id.filter(|id| !id.is_empty()) {
        let encoded =
            percent_encoding::utf8_percent_encode(character_id, percent_encoding::NON_ALPHANUMERIC)
                .to_string();
        query.push_str("&character=");
        query.push_str(&encoded);
    }

    WebviewWindowBuilder::new(app, "mini", WebviewUrl::App(query.into()))
        .title("Asuna")
        .inner_size(280.0, 420.0)
        .transparent(true)
        .shadow(false)
        .decorations(false)
        .always_on_top(true)
        .resizable(false)
        .skip_taskbar(true)
        .build()
        .map_err(|e: tauri::Error| e.to_string())?;
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn hide_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn close_mini_widget(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("mini") {
        let _ = window.close();
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Clone, serde::Serialize)]
struct ModeChangedEvent {
    mode: String,
}

#[tauri::command]
pub async fn window_toggle_mini(
    app: AppHandle,
    selected_character_id: Option<String>,
) -> Result<(), String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if app.get_webview_window("mini").is_some() {
            close_mini_widget(&app);
            show_main_window(&app);
            let _ = app.emit(
                "app:mode-changed",
                ModeChangedEvent {
                    mode: "full".to_string(),
                },
            );
        } else {
            hide_main_window(&app);
            create_mini_widget(&app, selected_character_id.as_deref())?;
            let _ = app.emit(
                "app:mode-changed",
                ModeChangedEvent {
                    mode: "mini".to_string(),
                },
            );
        }
        Ok(())
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, selected_character_id);
        Err("Mini widget mode is only supported on desktop.".to_string())
    }
}

#[tauri::command]
pub async fn window_expand(app: AppHandle) -> Result<(), String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        close_mini_widget(&app);
        show_main_window(&app);
        let _ = app.emit(
            "app:mode-changed",
            ModeChangedEvent {
                mode: "full".to_string(),
            },
        );
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = app;
    Ok(())
}
