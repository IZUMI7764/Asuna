//! Native Rust Win32 desktop control & physical takeover guard inspired by DeskDive.
//! Zero PowerShell cold-start overhead (<1 ms dispatch) and immediate user takeover safety.

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};

use serde::Serialize;

static OBSERVE_SEQ: AtomicU64 = AtomicU64::new(1);
static TAKEOVER_PAUSED: AtomicBool = AtomicBool::new(false);
static LAST_SYNTH_X: AtomicI32 = AtomicI32::new(i32::MIN);
static LAST_SYNTH_Y: AtomicI32 = AtomicI32::new(i32::MIN);
const TAKEOVER_DEADBAND_PX: i32 = 24;

#[derive(Debug, Clone, Serialize)]
pub struct ObserveState {
    pub observe_token: u64,
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub screen_width: i32,
    pub screen_height: i32,
    pub foreground_hwnd: isize,
    pub foreground_title: String,
    pub takeover_paused: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TakeoverStatus {
    pub paused: bool,
    pub last_synth_x: Option<i32>,
    pub last_synth_y: Option<i32>,
    pub cursor_x: i32,
    pub cursor_y: i32,
}

#[cfg(windows)]
mod win32 {
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MouseInput {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KeybdInput {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    union InputUnion {
        mi: MouseInput,
        ki: KeybdInput,
    }

    #[repr(C)]
    struct Input {
        input_type: u32,
        u: InputUnion,
    }

    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    const VK_ESCAPE: i32 = 0x1B;

    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(pt: *mut Point) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn GetForegroundWindow() -> isize;
        fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
        fn GetAsyncKeyState(v_key: i32) -> i16;
    }

    pub fn cursor_pos() -> (i32, i32) {
        let mut pt = Point { x: 0, y: 0 };
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        (pt.x, pt.y)
    }

    pub fn screen_size() -> (i32, i32) {
        unsafe { (GetSystemMetrics(0), GetSystemMetrics(1)) }
    }

    pub fn foreground_window() -> (isize, String) {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd == 0 {
                return (0, String::new());
            }
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            let title = if len > 0 {
                String::from_utf16_lossy(&buf[..len as usize])
            } else {
                String::new()
            };
            (hwnd, title)
        }
    }

    pub fn escape_pressed() -> bool {
        unsafe { (GetAsyncKeyState(VK_ESCAPE) as u16 & 0x8000) != 0 }
    }

    pub fn move_mouse(x: i32, y: i32) {
        unsafe {
            let _ = SetCursorPos(x, y);
        }
    }

    pub fn click_mouse(x: i32, y: i32, right: bool, double: bool) {
        move_mouse(x, y);
        let (down, up) = if right {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
        } else {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
        };
        let clicks = if double { 2 } else { 1 };
        let mut inputs = Vec::with_capacity(clicks * 2);
        for _ in 0..clicks {
            inputs.push(Input {
                input_type: INPUT_MOUSE,
                u: InputUnion {
                    mi: MouseInput {
                        dx: 0,
                        dy: 0,
                        mouse_data: 0,
                        dw_flags: down,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            });
            inputs.push(Input {
                input_type: INPUT_MOUSE,
                u: InputUnion {
                    mi: MouseInput {
                        dx: 0,
                        dy: 0,
                        mouse_data: 0,
                        dw_flags: up,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            });
        }
        unsafe {
            let _ = SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<Input>() as i32,
            );
        }
    }

    pub fn scroll_wheel(delta_notches: i32) {
        let data = (delta_notches * 120) as u32;
        let input = Input {
            input_type: INPUT_MOUSE,
            u: InputUnion {
                mi: MouseInput {
                    dx: 0,
                    dy: 0,
                    mouse_data: data,
                    dw_flags: MOUSEEVENTF_WHEEL,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        };
        unsafe {
            let _ = SendInput(1, &input, std::mem::size_of::<Input>() as i32);
        }
    }

    pub fn type_unicode_text(text: &str) {
        let mut inputs = Vec::with_capacity(text.len() * 2);
        for unit in text.encode_utf16() {
            inputs.push(Input {
                input_type: INPUT_KEYBOARD,
                u: InputUnion {
                    ki: KeybdInput {
                        w_vk: 0,
                        w_scan: unit,
                        dw_flags: KEYEVENTF_UNICODE,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            });
            inputs.push(Input {
                input_type: INPUT_KEYBOARD,
                u: InputUnion {
                    ki: KeybdInput {
                        w_vk: 0,
                        w_scan: unit,
                        dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            });
        }
        if !inputs.is_empty() {
            unsafe {
                let _ = SendInput(
                    inputs.len() as u32,
                    inputs.as_ptr(),
                    std::mem::size_of::<Input>() as i32,
                );
            }
        }
    }
}

/// Checks if the user physically moved the mouse past deadband or hit Escape.
pub fn check_physical_takeover() -> bool {
    #[cfg(windows)]
    {
        if win32::escape_pressed() {
            TAKEOVER_PAUSED.store(true, Ordering::Relaxed);
            return true;
        }
        let lx = LAST_SYNTH_X.load(Ordering::Relaxed);
        let ly = LAST_SYNTH_Y.load(Ordering::Relaxed);
        if lx != i32::MIN && ly != i32::MIN {
            let (cx, cy) = win32::cursor_pos();
            if (cx - lx).abs() > TAKEOVER_DEADBAND_PX || (cy - ly).abs() > TAKEOVER_DEADBAND_PX {
                TAKEOVER_PAUSED.store(true, Ordering::Relaxed);
                return true;
            }
        }
    }
    TAKEOVER_PAUSED.load(Ordering::Relaxed)
}

fn record_synth_cursor(x: i32, y: i32) {
    LAST_SYNTH_X.store(x, Ordering::Relaxed);
    LAST_SYNTH_Y.store(y, Ordering::Relaxed);
}

// ---------- Tauri Commands ----------

#[tauri::command]
pub fn desktop_observe_state() -> Result<ObserveState, String> {
    let token = OBSERVE_SEQ.fetch_add(1, Ordering::Relaxed);
    #[cfg(windows)]
    {
        let (cursor_x, cursor_y) = win32::cursor_pos();
        let (screen_width, screen_height) = win32::screen_size();
        let (foreground_hwnd, foreground_title) = win32::foreground_window();
        Ok(ObserveState {
            observe_token: token,
            cursor_x,
            cursor_y,
            screen_width,
            screen_height,
            foreground_hwnd,
            foreground_title,
            takeover_paused: TAKEOVER_PAUSED.load(Ordering::Relaxed),
        })
    }
    #[cfg(not(windows))]
    {
        Ok(ObserveState {
            observe_token: token,
            cursor_x: 0,
            cursor_y: 0,
            screen_width: 0,
            screen_height: 0,
            foreground_hwnd: 0,
            foreground_title: String::new(),
            takeover_paused: TAKEOVER_PAUSED.load(Ordering::Relaxed),
        })
    }
}

#[tauri::command]
pub fn desktop_native_click(
    x: i32,
    y: i32,
    right: Option<bool>,
    double: Option<bool>,
) -> Result<bool, String> {
    if check_physical_takeover() {
        return Err("Paused: physical user takeover detected. Resume to continue.".into());
    }
    #[cfg(windows)]
    {
        record_synth_cursor(x, y);
        win32::click_mouse(x, y, right.unwrap_or(false), double.unwrap_or(false));
        return Ok(true);
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y, right, double);
        Err("Native desktop click is Windows-only.".into())
    }
}

#[tauri::command]
pub fn desktop_native_scroll(delta_notches: i32) -> Result<bool, String> {
    if check_physical_takeover() {
        return Err("Paused: physical user takeover detected. Resume to continue.".into());
    }
    #[cfg(windows)]
    {
        win32::scroll_wheel(delta_notches);
        return Ok(true);
    }
    #[cfg(not(windows))]
    {
        let _ = delta_notches;
        Err("Native desktop scroll is Windows-only.".into())
    }
}

#[tauri::command]
pub fn desktop_native_type(text: String) -> Result<bool, String> {
    if check_physical_takeover() {
        return Err("Paused: physical user takeover detected. Resume to continue.".into());
    }
    #[cfg(windows)]
    {
        win32::type_unicode_text(&text);
        return Ok(true);
    }
    #[cfg(not(windows))]
    {
        let _ = text;
        Err("Native desktop typing is Windows-only.".into())
    }
}

#[tauri::command]
pub fn desktop_takeover_status() -> Result<TakeoverStatus, String> {
    #[cfg(windows)]
    let (cursor_x, cursor_y) = win32::cursor_pos();
    #[cfg(not(windows))]
    let (cursor_x, cursor_y) = (0, 0);
    let lx = LAST_SYNTH_X.load(Ordering::Relaxed);
    let ly = LAST_SYNTH_Y.load(Ordering::Relaxed);
    Ok(TakeoverStatus {
        paused: TAKEOVER_PAUSED.load(Ordering::Relaxed),
        last_synth_x: if lx == i32::MIN { None } else { Some(lx) },
        last_synth_y: if ly == i32::MIN { None } else { Some(ly) },
        cursor_x,
        cursor_y,
    })
}

#[tauri::command]
pub fn desktop_takeover_reset() -> Result<bool, String> {
    TAKEOVER_PAUSED.store(false, Ordering::Relaxed);
    LAST_SYNTH_X.store(i32::MIN, Ordering::Relaxed);
    LAST_SYNTH_Y.store(i32::MIN, Ordering::Relaxed);
    Ok(true)
}

#[tauri::command]
pub fn desktop_emergency_stop() -> Result<bool, String> {
    TAKEOVER_PAUSED.store(true, Ordering::Relaxed);
    Ok(true)
}
