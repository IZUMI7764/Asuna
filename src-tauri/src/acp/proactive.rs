use serde::Serialize;
use tauri::{AppHandle, Emitter};

#[derive(Clone, Serialize)]
pub struct ProactiveEvent {
    pub kind: String,
    pub message: String,
    pub expression: String,
    pub idle_seconds: u64,
}

#[cfg(windows)]
fn get_idle_seconds() -> u64 {
    #[repr(C)]
    struct LastInputInfo {
        cb_size: u32,
        dw_time: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetLastInputInfo(plii: *mut LastInputInfo) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount() -> u32;
    }

    let mut lii = LastInputInfo {
        cb_size: std::mem::size_of::<LastInputInfo>() as u32,
        dw_time: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut lii) == 0 {
            return 0;
        }
        let elapsed_ms = GetTickCount().wrapping_sub(lii.dw_time);
        (elapsed_ms / 1000) as u64
    }
}

#[cfg(windows)]
fn is_fullscreen_app_active() -> bool {
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetDesktopWindow() -> isize;
        fn GetShellWindow() -> isize;
        fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
    }

    unsafe {
        let fg = GetForegroundWindow();
        if fg == 0 || fg == GetDesktopWindow() || fg == GetShellWindow() {
            return false;
        }
        let mut r = Rect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(fg, &mut r) == 0 {
            return false;
        }
        let sw = GetSystemMetrics(0);
        let sh = GetSystemMetrics(1);
        sw > 0 && sh > 0 && r.left <= 0 && r.top <= 0 && r.right >= sw && r.bottom >= sh
    }
}

/// Starts a lightweight background monitor that notices extended user inactivity
/// and emits gentle proactive companion notices via `asuna:proactive`.
/// Automatically stays quiet during fullscreen games/apps (7.7).
pub fn start_proactive_monitor(app: AppHandle) {
    #[cfg(not(windows))]
    {
        let _ = app;
        return;
    }

    #[cfg(windows)]
    {
        tauri::async_runtime::spawn(async move {
            const IDLE_THRESHOLD_SECS: u64 = 15 * 60; // 15 minutes
            let mut notified_idle = false;

            loop {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                if is_fullscreen_app_active() {
                    continue;
                }
                let idle = get_idle_seconds();

                if idle >= IDLE_THRESHOLD_SECS && !notified_idle {
                    notified_idle = true;
                    let _ = app.emit(
                        "asuna:proactive",
                        ProactiveEvent {
                            kind: "idle".to_string(),
                            message: "Still there, Izumi? Let me know if you want me to pause anything or take a quick break together.".to_string(),
                            expression: "sleepy".to_string(),
                            idle_seconds: idle,
                        },
                    );
                } else if idle < 30 && notified_idle {
                    notified_idle = false;
                    let _ = app.emit(
                        "asuna:proactive",
                        ProactiveEvent {
                            kind: "welcome_back".to_string(),
                            message: "Welcome back! Ready to jump right back in?".to_string(),
                            expression: "happy".to_string(),
                            idle_seconds: idle,
                        },
                    );
                }
            }
        });
    }
}
