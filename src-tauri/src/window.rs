#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
#[cfg(any(target_os = "android", target_os = "ios"))]
use tauri::{AppHandle, State};
use std::sync::Arc;
use crate::AppState;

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

    let window = WebviewWindowBuilder::new(app, "mini", WebviewUrl::App(query.into()))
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
    #[cfg(windows)]
    exclude_window_from_capture(&window);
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
pub fn toggle_main_visibility(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

/// 4.4 Exclude Asuna's floating overlay windows from screen capture & OCR so she never clicks herself.
#[cfg(windows)]
fn exclude_window_from_capture(window: &tauri::WebviewWindow) {
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowDisplayAffinity(hwnd: isize, dw_affinity: u32) -> i32;
    }
    const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;
    if let Ok(hwnd) = window.hwnd() {
        unsafe {
            let _ = SetWindowDisplayAffinity(hwnd.0 as isize, WDA_EXCLUDEFROMCAPTURE);
        }
    }
}

/// 14.3 / 14.4 Summon floating avatar overlay over any app or game WITHOUT stealing focus.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn summon_overlay_no_focus(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("mini") {
        let _ = win.show();
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(
        app,
        "mini",
        WebviewUrl::App("index.html?mode=mini".into()),
    )
    .title("Asuna")
    .inner_size(240.0, 360.0)
    .transparent(true)
    .shadow(false)
    .decorations(false)
    .always_on_top(true)
    .focused(false)
    .resizable(false)
    .skip_taskbar(true)
    .build()
    .map_err(|e: tauri::Error| e.to_string())?;

    #[cfg(windows)]
    exclude_window_from_capture(&window);

    if let Ok(Some(monitor)) = window.current_monitor() {
        let size = monitor.size();
        let scale = monitor.scale_factor();
        let x = ((size.width as f64 / scale) - 270.0).max(20.0);
        let y = ((size.height as f64 / scale) - 410.0).max(20.0);
        let _ = window.set_position(tauri::LogicalPosition::new(x, y));
    }
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn toggle_summon_overlay(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("mini") {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
        } else {
            let _ = win.show();
        }
    } else {
        let _ = summon_overlay_no_focus(app);
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn close_mini_widget(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("mini") {
        let _ = window.close();
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn close_freeroam_widget(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("freeroam") {
        let _ = window.close();
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn create_freeroam_widget(
    app: &AppHandle,
    selected_character_id: Option<&str>,
) -> Result<(), String> {
    if app.get_webview_window("freeroam").is_some() {
        return Ok(());
    }
    let mut query = "index.html?mode=freeroam".to_string();
    if let Some(character_id) = selected_character_id.filter(|id| !id.is_empty()) {
        let encoded =
            percent_encoding::utf8_percent_encode(character_id, percent_encoding::NON_ALPHANUMERIC)
                .to_string();
        query.push_str("&character=");
        query.push_str(&encoded);
    }

    let window = WebviewWindowBuilder::new(app, "freeroam", WebviewUrl::App(query.into()))
        .title("Asuna")
        .inner_size(240.0, 320.0)
        .transparent(true)
        .shadow(false)
        .decorations(false)
        .always_on_top(true)
        .resizable(false)
        .skip_taskbar(true)
        .build()
        .map_err(|e: tauri::Error| e.to_string())?;

    #[cfg(windows)]
    exclude_window_from_capture(&window);

    if let Ok(Some(monitor)) = window.current_monitor() {
        let size = monitor.size();
        let scale = monitor.scale_factor();
        let x = ((size.width as f64 / scale) - 280.0).max(20.0);
        let y = ((size.height as f64 / scale) - 370.0).max(20.0);
        let _ = window.set_position(tauri::LogicalPosition::new(x, y));
    }

    Ok(())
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
        close_freeroam_widget(&app);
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

#[tauri::command]
pub async fn window_toggle_freeroam(
    app: AppHandle,
    selected_character_id: Option<String>,
) -> Result<(), String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if app.get_webview_window("freeroam").is_some() {
            close_freeroam_widget(&app);
            show_main_window(&app);
            let _ = app.emit(
                "app:mode-changed",
                ModeChangedEvent {
                    mode: "full".to_string(),
                },
            );
        } else {
            close_mini_widget(&app);
            hide_main_window(&app);
            create_freeroam_widget(&app, selected_character_id.as_deref())?;
            let _ = app.emit(
                "app:mode-changed",
                ModeChangedEvent {
                    mode: "freeroam".to_string(),
                },
            );
        }
        Ok(())
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, selected_character_id);
        Err("Free-roam mode is only supported on desktop.".to_string())
    }
}

#[tauri::command]
pub async fn window_set_always_on_top(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<(), String> {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if let Some(window) = app.get_webview_window("main") {
            window
                .set_always_on_top(enabled)
                .map_err(|e| e.to_string())?;
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = app;

    let mut cfg = state.config.load().map_err(|e| e.to_string())?;
    cfg.always_on_top = enabled;
    state.config.save(&cfg).map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Clone, serde::Serialize)]
pub struct DesktopItem {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

#[tauri::command]
pub async fn desktop_list_items() -> Result<Vec<DesktopItem>, String> {
    #[cfg(windows)]
    {
        let mut items = Vec::new();
        let mut roots = Vec::new();
        if let Ok(profile) = std::env::var("USERPROFILE") {
            roots.push(std::path::PathBuf::from(profile).join("Desktop"));
        }
        if let Ok(pub_dir) = std::env::var("PUBLIC") {
            roots.push(std::path::PathBuf::from(pub_dir).join("Desktop"));
        }
        for root in roots {
            if let Ok(entries) = std::fs::read_dir(&root) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let raw_name = entry.file_name().to_string_lossy().to_string();
                    if raw_name.starts_with('.') || raw_name.eq_ignore_ascii_case("desktop.ini") {
                        continue;
                    }
                    let display = raw_name
                        .strip_suffix(".lnk")
                        .or_else(|| raw_name.strip_suffix(".url"))
                        .unwrap_or(&raw_name)
                        .to_string();
                    items.push(DesktopItem {
                        name: display,
                        path: path.to_string_lossy().to_string(),
                        is_dir: path.is_dir(),
                    });
                }
            }
        }
        Ok(items)
    }
    #[cfg(not(windows))]
    {
        Ok(Vec::new())
    }
}

#[tauri::command]
pub async fn desktop_open_item(path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &path])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to open {path}: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Opening desktop items is only supported on Windows.".to_string())
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct MonitorInfo {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub fn window_list_monitors(app: AppHandle) -> Result<Vec<MonitorInfo>, String> {
    let win = app
        .get_webview_window("main")
        .ok_or("Main window not found")?;
    let monitors = win.available_monitors().map_err(|e| e.to_string())?;
    Ok(monitors
        .into_iter()
        .map(|m| MonitorInfo {
            name: m.name().cloned().unwrap_or_else(|| "Display".to_string()),
            x: m.position().x,
            y: m.position().y,
            width: m.size().width,
            height: m.size().height,
        })
        .collect())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub fn window_list_monitors(_app: AppHandle) -> Result<Vec<MonitorInfo>, String> {
    Ok(Vec::new())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub fn window_remember_monitor(
    app: AppHandle,
    state: tauri::State<'_, std::sync::Arc<crate::AppState>>,
) -> Result<Option<MonitorInfo>, String> {
    let win = app
        .get_webview_window("main")
        .ok_or("Main window not found")?;
    let Some(m) = win.current_monitor().map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let info = MonitorInfo {
        name: m.name().cloned().unwrap_or_else(|| "Display".to_string()),
        x: m.position().x,
        y: m.position().y,
        width: m.size().width,
        height: m.size().height,
    };
    let pref_path = state.data_dir.join("monitor_pref.json");
    let _ = std::fs::write(&pref_path, serde_json::to_string_pretty(&info).unwrap_or_default());
    Ok(Some(info))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub fn window_remember_monitor(
    _app: AppHandle,
    _state: tauri::State<'_, std::sync::Arc<crate::AppState>>,
) -> Result<Option<MonitorInfo>, String> {
    Ok(None)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tauri::command]
pub fn window_move_to_monitor(app: AppHandle, monitor_name: String) -> Result<bool, String> {
    let win = app
        .get_webview_window("main")
        .ok_or("Main window not found")?;
    let monitors = win.available_monitors().map_err(|e| e.to_string())?;
    let target = monitors.into_iter().find(|m| {
        m.name()
            .map(|n| n.eq_ignore_ascii_case(&monitor_name) || n.contains(&monitor_name))
            .unwrap_or(false)
    });
    if let Some(m) = target {
        let pos = m.position();
        win.set_position(tauri::PhysicalPosition::new(pos.x + 40, pos.y + 40))
            .map_err(|e| e.to_string())?;
        Ok(true)
    } else {
        Ok(false)
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[tauri::command]
pub fn window_move_to_monitor(_app: AppHandle, _monitor_name: String) -> Result<bool, String> {
    Ok(false)
}
