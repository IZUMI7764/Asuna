use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static WATCH_ALONG_ENABLED: AtomicBool = AtomicBool::new(false);

pub fn is_watch_along_enabled() -> bool {
    WATCH_ALONG_ENABLED.load(Ordering::Relaxed)
}

#[tauri::command]
pub fn set_watch_along(enabled: bool) {
    WATCH_ALONG_ENABLED.store(enabled, Ordering::Relaxed);
}

use serde::Serialize;
use tauri::{AppHandle, Emitter};

#[derive(Clone, Serialize)]
pub struct ProactiveEvent {
    pub kind: String,
    pub message: String,
    pub expression: String,
    pub idle_seconds: u64,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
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

#[cfg(windows)]
fn local_hour() -> u32 {
    #[repr(C)]
    struct SystemTimeWin {
        w_year: u16,
        w_month: u16,
        w_day_of_week: u16,
        w_day: u16,
        w_hour: u16,
        w_minute: u16,
        w_second: u16,
        w_milliseconds: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
    }
    let mut st = SystemTimeWin {
        w_year: 0,
        w_month: 0,
        w_day_of_week: 0,
        w_day: 0,
        w_hour: 0,
        w_minute: 0,
        w_second: 0,
        w_milliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    st.w_hour as u32
}

/// Phase 10 proactive monitor:
/// - Rate-limited check-ins (max 3/day, min 20 min cooldown)
/// - Suppressed during fullscreen games/apps
/// - Morning briefing & evening wind-down routines
/// - Wellness nudges with snooze ("not now") support
/// - Background idle reflection pass
/// - Rate-limited autonomous mischief (max 1/day, never during games)
pub fn start_proactive_monitor(app: AppHandle, data_dir: PathBuf) {
    #[cfg(not(windows))]
    {
        let _ = (app, data_dir);
        return;
    }

    #[cfg(windows)]
    {
        tauri::async_runtime::spawn(async move {
            const IDLE_THRESHOLD_SECS: u64 = 15 * 60;
            const MAX_CHECKINS_PER_DAY: u32 = 3;
            const CHECKIN_COOLDOWN_SECS: u64 = 20 * 60;
            let mut notified_idle = false;
            let mut active_minutes: u32 = 0;
            let mut was_long_idle = false;
            let mut late_tease_sent = false;
            let mut last_song_title = String::new();
            let mut song_repeat_count: u32 = 0;
            let mut last_song_comment_at: u64 = 0;
            let mut last_watch_track = String::new();

            loop {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                if is_fullscreen_app_active()
                    || crate::acp::soul_engine::is_privacy_locked()
                    || crate::acp::heart_engine::is_shared_silence()
                    || crate::acp::moments_engine::is_quiet_mode()
                {
                    continue;
                }

                // 5.3 Opt-in privacy-guarded Watch-Along reaction on track change
                if is_watch_along_enabled() {
                    let idle_now = get_idle_seconds();
                    if idle_now < 5 * 60 {
                        let sensitive = crate::acp::context_awareness::context_active_profile()
                            .map(|p| {
                                let t = p.title.to_lowercase();
                                ["password", "bitwarden", "1password", "bank", "incognito", "private"]
                                    .iter()
                                    .any(|kw| t.contains(kw))
                            })
                            .unwrap_or(false);
                        if !sensitive {
                            if let Ok(np) = crate::acp::context_awareness::context_now_playing() {
                                if np.active && !np.title.trim().is_empty() && np.title != last_watch_track {
                                    last_watch_track = np.title.clone();
                                    let _ = app.emit(
                                        "asuna:body-reaction",
                                        serde_json::json!({
                                            "gesture": "happy_sway",
                                            "expression": "happy",
                                            "message": format!("Ooh, \"{}\" — love this one.", np.title),
                                            "duration_ms": 4000,
                                        }),
                                    );
                                    continue;
                                }
                            }
                        }
                    }
                }

                let idle = get_idle_seconds();
                let now = now_secs();
                let hour = local_hour();
                let mut h = crate::acp::habits::load_habits(&data_dir);

                if idle >= 45 * 60 {
                    was_long_idle = true;
                } else if was_long_idle && idle < 60 {
                    was_long_idle = false;
                    let _ = app.emit(
                        "asuna:proactive",
                        ProactiveEvent {
                            kind: "welcome_back".to_string(),
                            message: "Welcome back! Missed you around here — ready to pick things back up?".to_string(),
                            expression: "happy".to_string(),
                            idle_seconds: idle,
                        },
                    );
                    continue;
                }

                // 4.4 Late-night continuous activity gentle tease (>2.5h, max once per session)
                if (hour >= 23 || hour < 5) && active_minutes >= 150 && !late_tease_sent && idle < 120 {
                    late_tease_sent = true;
                    let _ = app.emit(
                        "asuna:proactive",
                        ProactiveEvent {
                            kind: "late_night_tease".to_string(),
                            message: "Over two and a half hours going strong this late? Grab some water and stretch for a minute, hero.".to_string(),
                            expression: "smirk".to_string(),
                            idle_seconds: idle,
                        },
                    );
                    continue;
                }

                // 4.4 Long-listening track vibe comment via native SMTC (5 min threshold, 45 min cooldown)
                if idle < 180 && now.saturating_sub(last_song_comment_at) >= 45 * 60 {
                    if let Ok(np) = crate::acp::context_awareness::context_now_playing() {
                        if np.active && !np.title.trim().is_empty() {
                            if np.title == last_song_title {
                                song_repeat_count = song_repeat_count.saturating_add(1);
                                if song_repeat_count == 5 {
                                    last_song_comment_at = now;
                                    let _ = app.emit(
                                        "asuna:proactive",
                                        ProactiveEvent {
                                            kind: "music_vibe".to_string(),
                                            message: format!("Vibing to \"{}\"? That one's been on for a bit.", np.title),
                                            expression: "happy".to_string(),
                                            idle_seconds: idle,
                                        },
                                    );
                                    continue;
                                }
                            } else {
                                last_song_title = np.title;
                                song_repeat_count = 1;
                            }
                        }
                    }
                }

                if idle < 120 {
                    active_minutes = active_minutes.saturating_add(1);
                } else {
                    active_minutes = 0;
                }

                // 10.6 Silent background reflection pass when idle >= 10m
                if idle >= 10 * 60 {
                    crate::acp::habits::run_reflection_pass(&data_dir);
                }

                // 10.2 Morning briefing (07:00..11:00)
                if (7..11).contains(&hour) && !h.morning_brief_done && idle < 120 {
                    h.morning_brief_done = true;
                    let _ = crate::acp::habits::save_habits(&data_dir, &h);
                    let _ = app.emit(
                        "asuna:proactive",
                        ProactiveEvent {
                            kind: "morning_brief".to_string(),
                            message: "Good morning, Izumi! Ready for today? I can set up your workspace or queue your morning song whenever you want.".to_string(),
                            expression: "happy".to_string(),
                            idle_seconds: idle,
                        },
                    );
                    continue;
                }

                // 10.2 Evening wind-down (21:00..23:30)
                if (21..23).contains(&hour) && !h.evening_winddown_done && idle < 120 {
                    h.evening_winddown_done = true;
                    let _ = crate::acp::habits::save_habits(&data_dir, &h);
                    let _ = app.emit(
                        "asuna:proactive",
                        ProactiveEvent {
                            kind: "evening_winddown".to_string(),
                            message: "Getting late, Izumi — want me to dim things down and queue something chill to wind down?".to_string(),
                            expression: "sleepy".to_string(),
                            idle_seconds: idle,
                        },
                    );
                    continue;
                }

                // 10.4 Wellness nudge after 90 min continuous active work (respects snooze)
                if active_minutes >= 90 && now >= h.wellness_snooze_until {
                    active_minutes = 0;
                    h.wellness_snooze_until = now + 90 * 60;
                    let _ = crate::acp::habits::save_habits(&data_dir, &h);
                    let _ = app.emit(
                        "asuna:proactive",
                        ProactiveEvent {
                            kind: "wellness".to_string(),
                            message: "You've been locked in for a while — quick water and stretch break?".to_string(),
                            expression: "curious".to_string(),
                            idle_seconds: idle,
                        },
                    );
                    continue;
                }

                // 10.5 Rate-limited playful mischief (max 1/day, after 120m active, outside late night)
                if h.mischief_today < 1 && active_minutes >= 60 && (10..21).contains(&hour) {
                    h.mischief_today += 1;
                    let _ = crate::acp::habits::save_habits(&data_dir, &h);
                    let _ = app.emit(
                        "asuna:mischief",
                        crate::acp::mischief::MischiefAlert {
                            title: "Asuna Playful Alert".to_string(),
                            message: "Friendly check: I'm keeping an eye on you — don't forget to blink and hydrate!".to_string(),
                            expression: "smirk".to_string(),
                            is_playful_fake: true,
                            timestamp: now,
                        },
                    );
                    continue;
                }

                // 10.1 Rate-limited idle check-in / welcome back
                if idle >= IDLE_THRESHOLD_SECS
                    && !notified_idle
                    && h.checkins_today < MAX_CHECKINS_PER_DAY
                    && now.saturating_sub(h.last_checkin_at) >= CHECKIN_COOLDOWN_SECS
                {
                    notified_idle = true;
                    h.checkins_today += 1;
                    h.last_checkin_at = now;
                    let _ = crate::acp::habits::save_habits(&data_dir, &h);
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
