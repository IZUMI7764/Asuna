use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

use crate::AppState;

use super::run::{companion_home_dir, ensure_companion_home};

#[derive(Clone, serde::Serialize)]
struct FastPathDoneEvent {
    request_id: String,
    state_update: serde_json::Value,
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;

    const KEYEVENTF_KEYUP: u32 = 0x0002;

    pub const VK_TAB: u8 = 0x09;
    pub const VK_CONTROL: u8 = 0x11;
    pub const VK_MENU: u8 = 0x12; // Alt
    pub const VK_SHIFT: u8 = 0x10;
    pub const VK_LWIN: u8 = 0x5B;
    pub const VK_C: u8 = 0x43;
    pub const VK_D: u8 = 0x44;
    pub const VK_R: u8 = 0x52;
    pub const VK_S: u8 = 0x53;
    pub const VK_T: u8 = 0x54;
    pub const VK_V: u8 = 0x56;
    pub const VK_W: u8 = 0x57;
    pub const VK_Y: u8 = 0x59;
    pub const VK_Z: u8 = 0x5A;
    pub const VK_VOLUME_MUTE: u8 = 0xAD;
    pub const VK_VOLUME_DOWN: u8 = 0xAE;
    pub const VK_VOLUME_UP: u8 = 0xAF;
    pub const VK_MEDIA_NEXT_TRACK: u8 = 0xB0;
    pub const VK_MEDIA_PREV_TRACK: u8 = 0xB1;
    pub const VK_MEDIA_PLAY_PAUSE: u8 = 0xB3;

    #[link(name = "user32")]
    extern "system" {
        fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
        fn LockWorkStation() -> i32;
    }

    pub fn tap_key(vk: u8) {
        unsafe {
            keybd_event(vk, 0, 0, 0);
            keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    pub fn chord(mods: &[u8], key: u8) {
        unsafe {
            for &m in mods {
                keybd_event(m, 0, 0, 0);
            }
            keybd_event(key, 0, 0, 0);
            keybd_event(key, 0, KEYEVENTF_KEYUP, 0);
            for &m in mods.iter().rev() {
                keybd_event(m, 0, KEYEVENTF_KEYUP, 0);
            }
        }
    }

    pub fn lock_workstation() -> bool {
        unsafe { LockWorkStation() != 0 }
    }

    #[allow(dead_code)]
    fn _unused(_: *const c_void) {}
}

enum FastAction {
    Win32Reply {
        reply: String,
        action: Win32Action,
    },
    PsCommand {
        args: Vec<String>,
        reply: String,
    },
    AutoReplyToggle {
        enable: bool,
        platform: Option<String>,
        reply: String,
    },
}

enum Win32Action {
    Tap(u8),
    TapRepeat(u8, usize),
    Chord(Vec<u8>, u8),
    Lock,
}

fn strip_politeness(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for prefix in [
        "asuna ",
        "hey asuna ",
        "asuna, ",
        "please ",
        "can you ",
        "could you ",
        "would you ",
        "go ahead and ",
        "just ",
    ] {
        if s.to_lowercase().starts_with(prefix) {
            s = s[prefix.len()..].trim().to_string();
        }
    }
    s.trim_end_matches(['.', '!', ' ']).to_string()
}

fn is_complex_or_conversational(lower: &str) -> bool {
    if lower.is_empty() || lower.len() > 140 || lower.contains('?') {
        return true;
    }
    for marker in [
        " and ",
        " then ",
        ";",
        ",",
        "why ",
        "how ",
        "what ",
        "who ",
        "when ",
        "explain",
        "write ",
        "create ",
        "fix ",
        "debug ",
        "code ",
        "script ",
        "install ",
        "uninstall ",
        "organize ",
        "click ",
        "hover ",
        "drag ",
        "type ",
    ] {
        if lower.contains(marker) {
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn parse_dm_action(cleaned: &str) -> Option<FastAction> {
    let lower = cleaned.to_lowercase();
    if lower.contains('?') {
        return None;
    }

    // Detect platform if explicitly named
    let platform = if lower.contains("insta") {
        "instagram"
    } else if lower.contains("whatsapp") {
        "whatsapp"
    } else if lower.contains("messenger") {
        "messenger"
    } else if lower.contains("telegram") {
        "telegram"
    } else if lower.contains("discord") {
        "discord"
    } else {
        "instagram"
    };

    // Case A: "... dm [my] <person> [a] <msg> [message]" or "open <app> and dm ..."
    let dm_body = if let Some(idx) = lower.find(" dm ") {
        Some(cleaned[idx + 4..].trim())
    } else {
        lower.strip_prefix("dm ").map(|_| cleaned[3..].trim())
    };
    if let Some(mut body) = dm_body {
        let mut body_lower = body.to_lowercase();
        for lead in ["my ", "to "] {
            if body_lower.starts_with(lead) {
                body = body[lead.len()..].trim();
                body_lower = body.to_lowercase();
            }
        }
        // Strip trailing " on instagram" / " on whatsapp" etc.
        for plat_suffix in [
            " on instagram",
            " on insta",
            " on whatsapp",
            " on messenger",
            " on telegram",
            " on discord",
        ] {
            if body_lower.ends_with(plat_suffix) {
                body = body[..body.len() - plat_suffix.len()].trim();
                body_lower = body.to_lowercase();
                break;
            }
        }

        // Pattern 1: "<person> a <msg> message" / "<person> saying <msg>" / "<person> : <msg>"
        for sep in [" saying ", " : ", ": ", " a "] {
            if let Some(pos) = body_lower.find(sep) {
                let recipient = body[..pos].trim();
                let mut msg = body[pos + sep.len()..].trim();
                if msg.to_lowercase().ends_with(" message") {
                    msg = msg[..msg.len() - " message".len()].trim();
                } else if msg.to_lowercase().ends_with(" msg") {
                    msg = msg[..msg.len() - " msg".len()].trim();
                }
                if !recipient.is_empty() && !msg.is_empty() {
                    return Some(FastAction::PsCommand {
                        args: vec![
                            "send-dm".into(),
                            "-Target".into(),
                            platform.into(),
                            "-Query".into(),
                            recipient.into(),
                            "-Text".into(),
                            msg.into(),
                        ],
                        reply: format!("Sent \"{msg}\" to {recipient} on {platform}."),
                    });
                }
            }
        }
    }

    // Case B: "send <msg> to <person> on <platform>"
    if lower.starts_with("send ") {
        let rest = cleaned[5..].trim();
        let rest_lower = rest.to_lowercase();
        if let Some(to_idx) = rest_lower.rfind(" to ") {
            let mut msg = rest[..to_idx].trim();
            if msg.to_lowercase().ends_with(" message") {
                msg = msg[..msg.len() - " message".len()].trim();
            }
            if msg.to_lowercase().starts_with("a ") {
                msg = msg[2..].trim();
            }
            let mut recipient = rest[to_idx + 4..].trim();
            let rec_lower = recipient.to_lowercase();
            for plat_suffix in [
                " on instagram",
                " on insta",
                " on whatsapp",
                " on messenger",
                " on telegram",
                " on discord",
            ] {
                if rec_lower.ends_with(plat_suffix) {
                    recipient = recipient[..recipient.len() - plat_suffix.len()].trim();
                    break;
                }
            }
            if !msg.is_empty() && !recipient.is_empty() {
                return Some(FastAction::PsCommand {
                    args: vec![
                        "send-dm".into(),
                        "-Target".into(),
                        platform.into(),
                        "-Query".into(),
                        recipient.into(),
                        "-Text".into(),
                        msg.into(),
                    ],
                    reply: format!("Sent \"{msg}\" to {recipient} on {platform}."),
                });
            }
        }
    }

    None
}

fn parse_single_fast_action(raw: &str) -> Option<FastAction> {
    let cleaned = strip_politeness(raw);
    #[cfg(windows)]
    if let Some(dm) = parse_dm_action(&cleaned) {
        return Some(dm);
    }
    let lower = cleaned.to_lowercase();

    #[cfg(windows)]
    {
        // Auto-reply toggle via voice/chat ("turn on offline auto reply on instagram", "turn off auto reply")
        if lower.contains("auto reply") || lower.contains("auto-reply") || lower.contains("autoreply") {
            let enable = !(lower.contains("off") || lower.contains("disable") || lower.contains("stop"));
            let platform = if lower.contains("whatsapp") {
                Some("whatsapp".to_string())
            } else if lower.contains("discord") {
                Some("discord".to_string())
            } else if lower.contains("messenger") {
                Some("messenger".to_string())
            } else if lower.contains("telegram") {
                Some("telegram".to_string())
            } else if lower.contains("insta") {
                Some("instagram".to_string())
            } else {
                None
            };
            let reply = if enable {
                let plat_label = platform.as_deref().unwrap_or("your messaging app");
                format!("Turned on offline auto-reply for {plat_label}.")
            } else {
                "Turned off offline auto-reply.".to_string()
            };
            return Some(FastAction::AutoReplyToggle {
                enable,
                platform,
                reply,
            });
        }

        // Reaction in DM ("react heart to pyara billaaa on instagram", "react like")
        if lower.starts_with("react ") {
            let reaction = if lower.contains("like") || lower.contains("thumb") {
                "like"
            } else if lower.contains("laugh") || lower.contains("haha") {
                "laugh"
            } else if lower.contains("wow") {
                "wow"
            } else if lower.contains("sad") {
                "sad"
            } else {
                "heart"
            };
            let platform = if lower.contains("whatsapp") {
                "whatsapp"
            } else if lower.contains("discord") {
                "discord"
            } else if lower.contains("messenger") {
                "messenger"
            } else if lower.contains("telegram") {
                "telegram"
            } else {
                "instagram"
            };
            let mut args = vec![
                "react-dm".into(),
                "-Target".into(),
                platform.into(),
                "-Text".into(),
                reaction.into(),
            ];
            if let Some(to_idx) = lower.find(" to ") {
                let mut rec = cleaned[to_idx + 4..].trim();
                let rec_lower = rec.to_lowercase();
                for suffix in [" on instagram", " on insta", " on whatsapp", " on discord", " on messenger", " on telegram"] {
                    if rec_lower.ends_with(suffix) {
                        rec = rec[..rec.len() - suffix.len()].trim();
                        break;
                    }
                }
                if !rec.is_empty() && !rec.eq_ignore_ascii_case("latest message") && !rec.eq_ignore_ascii_case("message") {
                    args.push("-Query".into());
                    args.push(rec.into());
                }
            }
            return Some(FastAction::PsCommand {
                args,
                reply: format!("Sent {reaction} reaction on {platform}."),
            });
        }
    }

    if is_complex_or_conversational(&lower) {
        return None;
    }

    #[cfg(windows)]
    {
        // 1. Instant Win32 media / volume / lock / hotkeys (<10ms)
        match lower.as_str() {
            "pause" | "pause music" | "pause song" | "pause video" | "resume" | "resume music"
            | "play music" | "play pause" | "play/pause" => {
                return Some(FastAction::Win32Reply {
                    reply: "Toggled playback.".into(),
                    action: Win32Action::Tap(win32::VK_MEDIA_PLAY_PAUSE),
                });
            }
            "next" | "next song" | "next track" | "skip" | "skip song" | "skip track" => {
                return Some(FastAction::Win32Reply {
                    reply: "Skipped to the next track.".into(),
                    action: Win32Action::Tap(win32::VK_MEDIA_NEXT_TRACK),
                });
            }
            "previous" | "prev" | "previous song" | "previous track" | "prev song" => {
                return Some(FastAction::Win32Reply {
                    reply: "Went back to the previous track.".into(),
                    action: Win32Action::Tap(win32::VK_MEDIA_PREV_TRACK),
                });
            }
            "mute" | "unmute" | "mute volume" | "mute audio" => {
                return Some(FastAction::Win32Reply {
                    reply: "Toggled mute.".into(),
                    action: Win32Action::Tap(win32::VK_VOLUME_MUTE),
                });
            }
            "volume up" | "turn volume up" | "louder" | "increase volume" => {
                return Some(FastAction::Win32Reply {
                    reply: "Turned the volume up.".into(),
                    action: Win32Action::TapRepeat(win32::VK_VOLUME_UP, 5),
                });
            }
            "volume down" | "turn volume down" | "quieter" | "decrease volume" | "lower volume" => {
                return Some(FastAction::Win32Reply {
                    reply: "Turned the volume down.".into(),
                    action: Win32Action::TapRepeat(win32::VK_VOLUME_DOWN, 5),
                });
            }
            "lock" | "lock pc" | "lock screen" | "lock computer" | "lock laptop" => {
                return Some(FastAction::Win32Reply {
                    reply: "Locking your PC.".into(),
                    action: Win32Action::Lock,
                });
            }
            "show desktop" | "minimize all" | "minimize everything" => {
                return Some(FastAction::Win32Reply {
                    reply: "Minimized all windows.".into(),
                    action: Win32Action::Chord(vec![win32::VK_LWIN], win32::VK_D),
                });
            }
            "screenshot" | "take screenshot" | "take a screenshot" => {
                return Some(FastAction::PsCommand {
                    args: vec!["system".into(), "-Action".into(), "screenshot".into()],
                    reply: "Saved screenshot to your Desktop.".into(),
                });
            }
            "snipping tool" | "open snipping tool" | "snip" => {
                return Some(FastAction::Win32Reply {
                    reply: "Opened snipping tool.".into(),
                    action: Win32Action::Chord(vec![win32::VK_LWIN, win32::VK_SHIFT], win32::VK_S),
                });
            }
            "copy" => {
                return Some(FastAction::Win32Reply {
                    reply: "Copied.".into(),
                    action: Win32Action::Chord(vec![win32::VK_CONTROL], win32::VK_C),
                });
            }
            "paste" => {
                return Some(FastAction::Win32Reply {
                    reply: "Pasted.".into(),
                    action: Win32Action::Chord(vec![win32::VK_CONTROL], win32::VK_V),
                });
            }
            "undo" => {
                return Some(FastAction::Win32Reply {
                    reply: "Undid the last action.".into(),
                    action: Win32Action::Chord(vec![win32::VK_CONTROL], win32::VK_Z),
                });
            }
            "redo" => {
                return Some(FastAction::Win32Reply {
                    reply: "Redid that.".into(),
                    action: Win32Action::Chord(vec![win32::VK_CONTROL], win32::VK_Y),
                });
            }
            "save" => {
                return Some(FastAction::Win32Reply {
                    reply: "Saved.".into(),
                    action: Win32Action::Chord(vec![win32::VK_CONTROL], win32::VK_S),
                });
            }
            "refresh" | "reload" => {
                return Some(FastAction::Win32Reply {
                    reply: "Refreshed.".into(),
                    action: Win32Action::Chord(vec![win32::VK_CONTROL], win32::VK_R),
                });
            }
            "new tab" | "open new tab" => {
                return Some(FastAction::Win32Reply {
                    reply: "Opened a new tab.".into(),
                    action: Win32Action::Chord(vec![win32::VK_CONTROL], win32::VK_T),
                });
            }
            "close tab" => {
                return Some(FastAction::Win32Reply {
                    reply: "Closed the tab.".into(),
                    action: Win32Action::Chord(vec![win32::VK_CONTROL], win32::VK_W),
                });
            }
            "alt tab" | "switch window" => {
                return Some(FastAction::Win32Reply {
                    reply: "Switched windows.".into(),
                    action: Win32Action::Chord(vec![win32::VK_MENU], win32::VK_TAB),
                });
            }
            _ => {}
        }

        // 1b. Scroll reels / scroll N reels / scroll down / scroll up
        if lower == "next reel" || lower == "scroll reel" {
            return Some(FastAction::PsCommand {
                args: vec!["hotkey".into(), "-Keys".into(), "{DOWN}".into()],
                reply: "Scrolled to the next reel.".into(),
            });
        }
        if lower == "previous reel" || lower == "prev reel" {
            return Some(FastAction::PsCommand {
                args: vec!["hotkey".into(), "-Keys".into(), "{UP}".into()],
                reply: "Went back to the previous reel.".into(),
            });
        }
        if let Some(rest) = lower.strip_prefix("scroll ") {
            if let Some(num_part) = rest.strip_suffix(" reels").or_else(|| rest.strip_suffix(" reel")) {
                if let Ok(n) = num_part.trim().parse::<u32>() {
                    let count = n.clamp(1, 20);
                    return Some(FastAction::PsCommand {
                        args: vec![
                            "hotkey".into(),
                            "-Keys".into(),
                            "{DOWN}".into(),
                            "-Repeat".into(),
                            count.to_string(),
                            "-DelayMs".into(),
                            "180".into(),
                        ],
                        reply: format!("Scrolled through {count} reels."),
                    });
                }
            }
        }
        for prefix in ["volume ", "set volume ", "vol "] {
            if let Some(rest) = lower.strip_prefix(prefix) {
                let num_s = rest.trim().trim_end_matches('%');
                if let Ok(level) = num_s.parse::<i32>() {
                    let clamped = level.clamp(0, 100);
                    return Some(FastAction::PsCommand {
                        args: vec![
                            "system".into(),
                            "-Action".into(),
                            "volume".into(),
                            "-Amount".into(),
                            clamped.to_string(),
                        ],
                        reply: format!("Set volume to {clamped}%."),
                    });
                }
            }
        }
        match lower.as_str() {
            "open instagram" | "open insta" => {
                return Some(FastAction::PsCommand {
                    args: vec!["open".into(), "-Target".into(), "https://www.instagram.com/".into()],
                    reply: "Opened Instagram.".into(),
                });
            }
            "open telegram web" => {
                return Some(FastAction::PsCommand {
                    args: vec!["open".into(), "-Target".into(), "https://web.telegram.org/k/".into()],
                    reply: "Opened Telegram Web.".into(),
                });
            }
            "open whatsapp web" => {
                return Some(FastAction::PsCommand {
                    args: vec!["open".into(), "-Target".into(), "https://web.whatsapp.com/".into()],
                    reply: "Opened WhatsApp Web.".into(),
                });
            }
            "sleep" | "sleep pc" | "put pc to sleep" => {
                return Some(FastAction::PsCommand {
                    args: vec!["power".into(), "-Action".into(), "sleep".into()],
                    reply: "Putting your PC to sleep.".into(),
                });
            }
            _ => {}
        }
        if lower == "scroll" || lower == "scroll down" || lower == "scroll up" {
            let amount = if lower == "scroll up" { "600" } else { "-600" };
            let dir = if lower == "scroll up" { "up" } else { "down" };
            return Some(FastAction::PsCommand {
                args: vec![
                    "mouse".into(),
                    "-Action".into(),
                    "scroll".into(),
                    "-Amount".into(),
                    amount.into(),
                ],
                reply: format!("Scrolled {dir}."),
            });
        }
        for (prefix, amount, dir) in [
            ("scroll down on ", "-600", "down"),
            ("scroll down in ", "-600", "down"),
            ("scroll up on ", "600", "up"),
            ("scroll up in ", "600", "up"),
        ] {
            if lower.starts_with(prefix) {
                let target = cleaned[prefix.len()..].trim();
                if !target.is_empty() && target.split_whitespace().count() <= 4 {
                    return Some(FastAction::PsCommand {
                        args: vec![
                            "mouse".into(),
                            "-Target".into(),
                            target.into(),
                            "-Action".into(),
                            "scroll".into(),
                            "-Amount".into(),
                            amount.into(),
                        ],
                        reply: format!("Scrolled {dir} on {target}."),
                    });
                }
            }
        }

        // 2. Window operations -> win-control.ps1 window / snap
        for (verb, action) in [
            ("minimize ", "minimize"),
            ("minimise ", "minimize"),
            ("maximize ", "maximize"),
            ("maximise ", "maximize"),
            ("restore ", "restore"),
            ("close ", "close"),
            ("focus ", "focus"),
            ("switch to ", "focus"),
        ] {
            if let Some(rest) = lower.strip_prefix(verb) {
                let target = cleaned[verb.len()..].trim();
                if !target.is_empty() && target.split_whitespace().count() <= 4 {
                    let _ = rest;
                    return Some(FastAction::PsCommand {
                        args: vec![
                            "window".into(),
                            "-Action".into(),
                            action.into(),
                            "-Target".into(),
                            target.into(),
                        ],
                        reply: {
                            let verb = match action {
                                "minimize" => "Minimized",
                                "maximize" => "Maximized",
                                "restore" => "Restored",
                                "close" => "Closed",
                                "focus" => "Focused",
                                _ => "Updated",
                            };
                            format!("Done! {verb} {target}.")
                        },
                    });
                }
            }
        }

        if let Some(rest) = lower.strip_prefix("snap ") {
            let orig_rest = cleaned["snap ".len()..].trim();
            let parts: Vec<&str> = orig_rest.split_whitespace().collect();
            if parts.len() >= 2 {
                let last_lower = parts.last().unwrap().to_lowercase();
                if matches!(
                    last_lower.as_str(),
                    "left" | "right" | "top" | "bottom" | "center" | "fullscreen"
                ) {
                    let target = parts[..parts.len() - 1].join(" ");
                    let _ = rest;
                    if !target.is_empty() && parts.len() <= 5 {
                        return Some(FastAction::PsCommand {
                            args: vec![
                                "snap".into(),
                                "-Target".into(),
                                target.clone(),
                                "-Position".into(),
                                last_lower.clone(),
                            ],
                            reply: format!("Snapped {target} to {last_lower}."),
                        });
                    }
                }
            }
        }

        // 3. Web search: "search <query> on <site/browser>" / "google <query>" / "youtube <query>"
        if let Some(rest) = lower.strip_prefix("search ") {
            let orig_rest = cleaned["search ".len()..].trim();
            if let Some(idx) = rest.rfind(" on ") {
                let query = orig_rest[..idx].trim();
                let target = orig_rest[idx + 4..].trim();
                if !query.is_empty() && !target.is_empty() {
                    return Some(FastAction::PsCommand {
                        args: vec![
                            "web-search".into(),
                            "-Target".into(),
                            target.into(),
                            "-Query".into(),
                            query.into(),
                        ],
                        reply: format!("Searching for {query} on {target}."),
                    });
                }
            } else if !orig_rest.is_empty() {
                return Some(FastAction::PsCommand {
                    args: vec!["web-search".into(), "-Query".into(), orig_rest.into()],
                    reply: format!("Searching for {orig_rest}."),
                });
            }
        }
        if let Some(rest) = lower.strip_prefix("google ") {
            let query = cleaned["google ".len()..].trim();
            if !query.is_empty() && !rest.is_empty() {
                return Some(FastAction::PsCommand {
                    args: vec![
                        "web-search".into(),
                        "-Target".into(),
                        "google".into(),
                        "-Query".into(),
                        query.into(),
                    ],
                    reply: format!("Searching Google for {query}."),
                });
            }
        }
        if let Some(rest) = lower.strip_prefix("youtube ") {
            let query = cleaned["youtube ".len()..].trim();
            if !query.is_empty() && !rest.is_empty() {
                return Some(FastAction::PsCommand {
                    args: vec![
                        "web-search".into(),
                        "-Target".into(),
                        "youtube".into(),
                        "-Query".into(),
                        query.into(),
                    ],
                    reply: format!("Searching YouTube for {query}."),
                });
            }
        }

        // 4. Play music: "play <song> [on youtube|youtube music|spotify]"
        if let Some(rest) = lower.strip_prefix("play ") {
            let orig_rest = cleaned["play ".len()..].trim();
            let (query, service) = if let Some(idx) = rest.rfind(" on spotify") {
                (orig_rest[..idx].trim(), "spotify")
            } else if let Some(idx) = rest.rfind(" on youtube music") {
                (orig_rest[..idx].trim(), "youtube-music")
            } else if let Some(idx) = rest.rfind(" on youtube") {
                (orig_rest[..idx].trim(), "youtube")
            } else {
                (orig_rest, "youtube")
            };
            if !query.is_empty() && !matches!(query.to_lowercase().as_str(), "music" | "song") {
                return Some(FastAction::PsCommand {
                    args: vec![
                        "play-music".into(),
                        "-Service".into(),
                        service.into(),
                        "-Query".into(),
                        query.into(),
                    ],
                    reply: format!("Playing {query}."),
                });
            }
        }

        // 5. Open / Launch single app or URL
        for verb in ["open ", "launch ", "start "] {
            if lower.starts_with(verb) {
                let target = cleaned[verb.len()..].trim();
                if !target.is_empty() && target.split_whitespace().count() <= 4 {
                    return Some(FastAction::PsCommand {
                        args: vec!["open".into(), "-Target".into(), target.into()],
                        reply: format!("Opened {target}."),
                    });
                }
            }
        }
    }

    None
}

#[cfg(windows)]
fn split_outside_quotes(input: &str) -> Vec<String> {
    let separators = [", and then ", ", and ", ", then ", " and then ", " then ", " and ", ";", ","];
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quote: Option<char> = None;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(q) = in_quote {
            current.push(ch);
            if ch == q {
                in_quote = None;
            }
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_quote = Some(ch);
            current.push(ch);
            i += 1;
            continue;
        }
        let rest: String = chars[i..].iter().collect();
        let rest_lower = rest.to_lowercase();
        let mut matched_sep = None;
        for sep in separators {
            if rest_lower.starts_with(sep) {
                matched_sep = Some(sep);
                break;
            }
        }
        if let Some(sep) = matched_sep {
            let trimmed = current.trim().to_string();
            if !trimmed.is_empty() {
                parts.push(trimmed);
            }
            current.clear();
            i += sep.chars().count();
            continue;
        }
        current.push(ch);
        i += 1;
    }
    let tail = current.trim().to_string();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

#[cfg(windows)]
fn parse_fast_actions(raw: &str) -> Option<Vec<FastAction>> {
    if raw.contains("[Attached media:") || raw.contains("uploads/") {
        return None;
    }
    if let Some(single) = parse_single_fast_action(raw) {
        return Some(vec![single]);
    }
    // 3.3b Avoid splitting DM message bodies like "send hey, how are you to Sam"
    let lower = raw.trim().to_lowercase();
    if lower.starts_with("dm ")
        || lower.starts_with("send ")
        || lower.starts_with("message ")
        || lower.starts_with("text ")
    {
        return None;
    }
    let parts = split_outside_quotes(raw.trim());
    if parts.len() < 2 || parts.len() > 6 {
        return None;
    }
    let mut actions = Vec::with_capacity(parts.len());
    for part in parts {
        actions.push(parse_single_fast_action(&part)?);
    }
    Some(actions)
}

#[cfg(windows)]
fn args_to_daemon_payload(args: &[String]) -> Option<serde_json::Value> {
    let command = args.first()?.clone();
    let mut map = serde_json::Map::new();
    map.insert("command".into(), serde_json::Value::String(command));
    let mut i = 1usize;
    while i < args.len() {
        let key = args[i].as_str();
        match key {
            "-PressEnter" => {
                map.insert("pressEnter".into(), serde_json::Value::Bool(true));
                i += 1;
                continue;
            }
            "-DryRun" => {
                map.insert("dryRun".into(), serde_json::Value::Bool(true));
                i += 1;
                continue;
            }
            "-Action" | "-Target" | "-Position" | "-Query" | "-Path" | "-Source" | "-Keys"
            | "-Text" | "-StepsJson" | "-Service" | "-Mode" => {
                if let Some(val) = args.get(i + 1) {
                    let field = match key {
                        "-Action" => "action",
                        "-Target" => "target",
                        "-Position" => "position",
                        "-Query" => "query",
                        "-Path" => "path",
                        "-Source" => "source",
                        "-Keys" => "keys",
                        "-Text" => "text",
                        "-StepsJson" => "stepsJson",
                        "-Service" => "service",
                        "-Mode" => "mode",
                        _ => unreachable!(),
                    };
                    map.insert(field.into(), serde_json::Value::String(val.clone()));
                }
                i += 2;
                continue;
            }
            "-Amount" | "-X" | "-Y" | "-ToX" | "-ToY" | "-Limit" | "-Repeat" | "-DelayMs" => {
                if let Some(val) = args.get(i + 1) {
                    if let Ok(n) = val.parse::<i64>() {
                        let field = match key {
                            "-Amount" => "amount",
                            "-X" => "x",
                            "-Y" => "y",
                            "-ToX" => "toX",
                            "-ToY" => "toY",
                            "-Limit" => "limit",
                            "-Repeat" => "repeat",
                            "-DelayMs" => "delayMs",
                            _ => unreachable!(),
                        };
                        map.insert(field.into(), serde_json::Value::Number(n.into()));
                    }
                }
                i += 2;
                continue;
            }
            _ => i += 1,
        }
    }
    Some(serde_json::Value::Object(map))
}

#[cfg(windows)]
async fn execute_ps_command(companion_home: &Path, args: &[String]) -> Result<(), String> {
    // 3.1 Prefer warm HTTP daemon (~20-100ms) with JSON error check, fallback to PowerShell
    if let Some(payload) = args_to_daemon_payload(args) {
        if let Ok(body) = crate::acp::daemon_client::call_daemon_act(&payload).await {
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&body) {
                if parsed["needsConfirmation"].as_bool() == Some(true) {
                    let summary = parsed["summary"]
                        .as_str()
                        .unwrap_or("This action needs confirmation before running.");
                    return Err(format!("Please confirm first: {summary}"));
                }
                if let Some(err) = parsed["error"].as_str().filter(|s| !s.trim().is_empty()) {
                    return Err(err.to_string());
                }
            }
            return Ok(());
        }
    }

    use tokio::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let script_path = companion_home.join("tools").join("win-control.ps1");
    if !script_path.exists() {
        return Err("win-control.ps1 not found".into());
    }

    let mut cmd = Command::new("powershell");
    cmd.arg("-NoProfile")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-File")
        .arg(&script_path);
    for arg in args {
        cmd.arg(arg);
    }
    cmd.current_dir(companion_home)
        .creation_flags(CREATE_NO_WINDOW);

    let output = tokio::time::timeout(std::time::Duration::from_secs(25), cmd.output())
        .await
        .map_err(|_| "fast path timed out".to_string())?
        .map_err(|e| e.to_string())?;

    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&stdout) {
            if let Some(err) = parsed["error"].as_str().filter(|s| !s.trim().is_empty()) {
                return Err(err.to_string());
            }
        }
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            "fast path failed".into()
        } else {
            stderr
        })
    }
}

/// Execute clear single-intent Windows commands in milliseconds without waiting for OpenCode.
/// Returns `Ok(true)` if handled and emitted to the chat stream, `Ok(false)` to fall back to ACP.
#[allow(clippy::too_many_arguments)]
/// Instant built-in handlers that bypass the slow LLM/CLI agent completely so every
/// connected agent (OpenCode, Gemini Helium, Claude, Codex, etc.) executes identically in ms.
#[cfg(windows)]
async fn try_instant_builtin_reply(user_message: &str, data_dir: &Path) -> Option<(String, String)> {
    let cleaned = strip_politeness(user_message);
    let lower = cleaned.to_lowercase();
    if lower.is_empty() || lower.len() > 180 {
        return None;
    }

    // 1. Instant YouTube Song playback ("play song of the day" or "play X on youtube")
    if lower == "play song of the day" || lower == "play today's song" || lower == "play todays song" {
        let h = crate::acp::heart_engine::load_heart(data_dir);
        let q = h
            .song_of_the_day
            .as_ref()
            .map(|s| format!("{} {} official audio", s.title, s.artist))
            .unwrap_or_else(|| "Night Dancer imase official audio".to_string());
        let url = crate::acp::wake_launcher::resolve_youtube_url(&q).await;
        let _ = crate::acp::wake_launcher::open_url_in_browser(&url);
        let title = h
            .song_of_the_day
            .map(|s| format!("{} by {}", s.title, s.artist))
            .unwrap_or_else(|| "today's song".to_string());
        return Some(("happy".into(), format!("Playing {title} on YouTube for you right now!")));
    }
    if let Some(rest) = lower.strip_prefix("play ") {
        if rest.ends_with(" on youtube") {
            let song = cleaned[5..cleaned.len() - " on youtube".len()].trim();
            if !song.is_empty() {
                let url = crate::acp::wake_launcher::resolve_youtube_url(song).await;
                let _ = crate::acp::wake_launcher::open_url_in_browser(&url);
                return Some(("happy".into(), format!("Playing \"{song}\" on YouTube!")));
            }
        }
    }

    // 2. Instant inline image generation (skips LLM hop → hits HF FLUX.1-schnell directly)
    for prefix in [
        "draw me ",
        "draw ",
        "generate an image of ",
        "generate image of ",
        "make an image of ",
        "create an image of ",
    ] {
        if lower.starts_with(prefix) {
            let prompt = cleaned[prefix.len()..].trim();
            if prompt.len() >= 3 {
                return Some((
                    "happy".into(),
                    format!("Drawing that for you right here!\n[gen_image: {prompt}]"),
                ));
            }
        }
    }

    // 3. Instant mode toggles
    let mode_toggle = |msg: &str, on_words: &[&str], off_words: &[&str]| -> Option<bool> {
        if off_words.iter().any(|w| msg.contains(w)) {
            Some(false)
        } else if on_words.iter().any(|w| msg.contains(w)) {
            Some(true)
        } else {
            None
        }
    };
    let on = &["enable ", "turn on ", "start ", "activate "];
    let off = &["disable ", "turn off ", "stop ", "deactivate ", "exit "];

    if lower.contains("privacy lock") {
        if let Some(enable) = mode_toggle(&lower, on, off) {
            let mut s = crate::acp::soul_engine::load_soul(data_dir);
            s.privacy_locked = enable;
            let _ = crate::acp::soul_engine::save_soul(data_dir, &s);
            let _ = crate::acp::soul_engine::load_soul(data_dir);
            return Some((
                "neutral".into(),
                if enable {
                    "Privacy lock is ON — memories and proactive check-ins are paused.".into()
                } else {
                    "Privacy lock is OFF — welcome back.".into()
                },
            ));
        }
    }
    if lower.contains("shared silence") {
        if let Some(enable) = mode_toggle(&lower, on, off) {
            let mut h = crate::acp::heart_engine::load_heart(data_dir);
            h.shared_silence = enable;
            let _ = crate::acp::heart_engine::save_heart(data_dir, &h);
            let _ = crate::acp::heart_engine::load_heart(data_dir);
            return Some((
                "sleepy".into(),
                if enable {
                    "Okay, quiet company mode on. I'll stay right here silently until you speak.".into()
                } else {
                    "Shared silence is off — I'm back to chatting!".into()
                },
            ));
        }
    }
    if lower.contains("care mode") {
        if let Some(enable) = mode_toggle(&lower, on, off) {
            let mut h = crate::acp::heart_engine::load_heart(data_dir);
            h.care_mode = enable;
            h.care_reason = if enable { "voice/chat request".into() } else { String::new() };
            let _ = crate::acp::heart_engine::save_heart(data_dir, &h);
            return Some((
                "gentle".into(),
                if enable {
                    "Care mode is ON. I'll keep things soft and easy for you.".into()
                } else {
                    "Care mode is OFF — glad you're feeling better!".into()
                },
            ));
        }
    }
    if lower.contains("focus buddy") {
        if let Some(enable) = mode_toggle(&lower, on, off) {
            let mut m = crate::acp::moments_engine::load_moments(data_dir);
            m.focus_buddy_active = enable;
            let _ = crate::acp::moments_engine::save_moments(data_dir, &m);
            let _ = crate::acp::moments_engine::load_moments(data_dir);
            return Some((
                "neutral".into(),
                if enable {
                    "Co-working focus buddy is ON — I'll keep it quiet beside you.".into()
                } else {
                    "Focus buddy is OFF — nice session!".into()
                },
            ));
        }
    }

    // 4. Instant recap
    if lower == "recap" || lower.contains("where did we leave off") || lower == "where we left off" {
        if crate::acp::soul_engine::is_privacy_locked() {
            return Some(("neutral".into(), "Privacy lock is on — unlock memories first to recap.".into()));
        }
        let h = crate::acp::heart_engine::load_heart(data_dir);
        let msg = if let Some(u) = h.unfinished_thought {
            format!("Where we left off: \"{}\".", u.topic)
        } else if !h.last_topic.trim().is_empty() {
            format!("Where we left off: \"{}\".", h.last_topic.trim())
        } else {
            "Clean slate — tell me what we're jumping into next!".into()
        };
        return Some(("neutral".into(), msg));
    }

    None
}

pub async fn try_fast_path(
    app: &AppHandle,
    state: &Arc<AppState>,
    character_id: &str,
    user_id: &str,
    user_message: &str,
    request_id: &str,
    cancel: &CancellationToken,
    model_id: &str,
    tts_config: &meuxe_core::config::types::TtsConfig,
    data_dir: &Path,
) -> Result<bool, String> {
    #[cfg(not(windows))]
    {
        let _ = (
            app,
            state,
            character_id,
            user_id,
            user_message,
            request_id,
            cancel,
            model_id,
            tts_config,
            data_dir,
        );
        return Ok(false);
    }

    #[cfg(windows)]
    {
        if let Some(goal) = crate::acp::goal_engine::decompose_goal(user_message) {
            ensure_companion_home(data_dir).map_err(|e| e.to_string())?;
            let home = companion_home_dir(data_dir);
            if crate::acp::goal_engine::run_skydive_plan(&home, &goal)
                .await
                .is_ok()
            {
                if cancel.is_cancelled() {
                    return Ok(true);
                }
                let mut current_expression = "happy".to_string();
                let mut sentence_index = 0u32;
                let mut buffer = format!("[expression:happy] {}", goal.label);
                crate::commands::chat::drain_buffer_sentences(
                    app,
                    state,
                    model_id,
                    &mut current_expression,
                    tts_config,
                    request_id,
                    cancel,
                    &mut sentence_index,
                    &mut buffer,
                    true,
                );
                let _ = state
                    .sessions
                    .append_message(character_id, user_id, "user", user_message, None);
                let _ = state
                    .sessions
                    .append_message(character_id, user_id, "assistant", &goal.label, None);
                let _ = app.emit(
                    "chat:done",
                    FastPathDoneEvent {
                        request_id: request_id.to_string(),
                        state_update: serde_json::Value::Null,
                    },
                );
                return Ok(true);
            }
        }

        if let Some((expr, reply)) = try_instant_builtin_reply(user_message, data_dir).await {
            if cancel.is_cancelled() {
                return Ok(true);
            }
            let mut current_expression = expr.clone();
            let mut sentence_index = 0u32;
            let mut buffer = format!("[expression:{expr}] {reply}");
            crate::commands::chat::drain_buffer_sentences(
                app,
                state,
                model_id,
                &mut current_expression,
                tts_config,
                request_id,
                cancel,
                &mut sentence_index,
                &mut buffer,
                true,
            );
            let _ = state
                .sessions
                .append_message(character_id, user_id, "user", user_message, None);
            let _ = state
                .sessions
                .append_message(character_id, user_id, "assistant", &reply, None);
            let _ = app.emit(
                "chat:done",
                FastPathDoneEvent {
                    request_id: request_id.to_string(),
                    state_update: serde_json::Value::Null,
                },
            );
            return Ok(true);
        }

        let Some(actions) = parse_fast_actions(user_message) else {
            return Ok(false);
        };

        let mut replies = Vec::with_capacity(actions.len());
        for action in actions {
            if cancel.is_cancelled() {
                return Ok(true);
            }
            let r = match action {
                FastAction::Win32Reply { reply, action } => {
                    match action {
                        Win32Action::Tap(vk) => win32::tap_key(vk),
                        Win32Action::TapRepeat(vk, count) => {
                            for _ in 0..count {
                                win32::tap_key(vk);
                            }
                        }
                        Win32Action::Chord(mods, key) => win32::chord(&mods, key),
                        Win32Action::Lock => {
                            if !win32::lock_workstation() {
                                return Ok(false);
                            }
                        }
                    }
                    reply
                }
                FastAction::PsCommand { args, reply } => {
                    ensure_companion_home(data_dir).map_err(|e| e.to_string())?;
                    let home = companion_home_dir(data_dir);
                    if execute_ps_command(&home, &args).await.is_err() {
                        return Ok(false);
                    }
                    reply
                }
                FastAction::AutoReplyToggle { enable, platform, reply } => {
                    let mut cfg = crate::acp::auto_reply::get_status().config;
                    cfg.enabled = enable;
                    if let Some(p) = platform {
                        cfg.platform = p;
                    }
                    let _ = crate::acp::auto_reply::set_config(
                        app.clone(),
                        data_dir.to_path_buf(),
                        cfg,
                    );
                    reply
                }
            };
            replies.push(r);
        }
        let reply = replies.join(" ");

        if cancel.is_cancelled() {
            return Ok(true);
        }

        let mut current_expression = "happy".to_string();
        let mut sentence_index = 0u32;
        let mut buffer = format!("[expression:happy] {reply}");

        crate::commands::chat::drain_buffer_sentences(
            app,
            state,
            model_id,
            &mut current_expression,
            tts_config,
            request_id,
            cancel,
            &mut sentence_index,
            &mut buffer,
            true,
        );

        let _ = state
            .sessions
            .append_message(character_id, user_id, "user", user_message, None);
        let _ = state
            .sessions
            .append_message(character_id, user_id, "assistant", &reply, None);

        let _ = app.emit(
            "chat:done",
            FastPathDoneEvent {
                request_id: request_id.to_string(),
                state_update: serde_json::Value::Null,
            },
        );

        Ok(true)
    }
}
