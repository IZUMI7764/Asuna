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

/// Starts a lightweight background monitor that notices extended user inactivity
/// and emits gentle proactive companion notices via `asuna:proactive`.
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
