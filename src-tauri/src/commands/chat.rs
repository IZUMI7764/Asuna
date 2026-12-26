use crate::commands::require_id;
use crate::commands::user::derive_user_id;
use crate::AppState;
use regex::Regex;
use std::future::Future;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;

const TTS_SENTENCE_TIMEOUT: Duration = Duration::from_secs(30);

// ---------------------------------------------------------------------------
// Cached regexes (compiled once)
// ---------------------------------------------------------------------------

fn expression_clean_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?s)(<<<motion\b.*?>>>)|(<</?[^>]*>>)|(\[(?:expression|motion|gesture|toggle|param|part):\s*[^\]]+\])|(\[[a-zA-Z0-9_\-]+\])",
        )
        .expect("invalid regex")
    })
}

fn avatar_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\[(motion|gesture|toggle|param|part):\s*([^\]]+)\]").expect("invalid regex")
    })
}

fn motion_block_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<<<motion\s*(\{.*?\})\s*>>>").expect("invalid regex"))
}

#[derive(Clone, serde::Serialize)]
struct AvatarCommandEvent {
    request_id: String,
    sentence_index: u32,
    kind: String,
    target: String,
    value: Option<f64>,
    index: Option<u32>,
    blend_ms: Option<u32>,
}

const SUBTLE_GESTURES: &[&str] = &["nod", "curious_tilt", "shy_lookaway", "happy_sway"];

fn extract_and_emit_avatar_commands(
    app: &AppHandle,
    data_dir: &std::path::Path,
    request_id: &str,
    sentence_index: u32,
    raw_text: &str,
) {
    let active_model = crate::commands::live2d_studio::get_active_model_id().unwrap_or_default();
    let mode = if active_model.is_empty() {
        "auto".to_string()
    } else {
        crate::commands::live2d_studio::get_choreography_mode(data_dir, &active_model)
    };
    if mode == "manual" {
        return;
    }

    for cap in avatar_tag_re().captures_iter(raw_text) {
        let kind = cap[1].to_ascii_lowercase();
        let body = cap[2].trim();
        let mut ev = AvatarCommandEvent {
            request_id: request_id.to_string(),
            sentence_index,
            kind: kind.clone(),
            target: String::new(),
            value: None,
            index: None,
            blend_ms: None,
        };

        if kind == "gesture" {
            let g = body.to_ascii_lowercase();
            if mode == "subtle" && !SUBTLE_GESTURES.contains(&g.as_str()) {
                continue;
            }
            ev.target = g;
        } else if kind == "motion" {
            if mode == "subtle" {
                continue;
            }
            let mut parts = body.splitn(2, ':');
            ev.target = parts.next().unwrap_or("").trim().to_string();
            ev.index = parts.next().and_then(|s| s.trim().parse::<u32>().ok());
        } else if kind == "toggle" {
            if mode == "subtle" {
                continue;
            }
            let mut parts = body.splitn(2, '=');
            ev.target = parts.next().unwrap_or("").trim().to_string();
            let rhs = parts.next().unwrap_or("on").trim().to_ascii_lowercase();
            ev.value = Some(if rhs == "off" || rhs == "0" || rhs == "false" {
                0.0
            } else {
                1.0
            });
        } else if kind == "param" || kind == "part" {
            if mode == "subtle" {
                continue;
            }
            let mut parts = body.splitn(2, '=');
            ev.target = parts.next().unwrap_or("").trim().to_string();
            let rhs = parts.next().unwrap_or("0").trim();
            let mut vparts = rhs.splitn(2, ':');
            ev.value = vparts.next().and_then(|s| s.trim().parse::<f64>().ok());
            ev.blend_ms = vparts
                .next()
                .and_then(|s| s.trim().trim_end_matches("ms").parse::<u32>().ok());
        }

        if !ev.target.is_empty() {
            let _ = app.emit("asuna:avatar-command", ev);
        }
    }

    // (<<<motion { ... } >>> is extracted on the FULL accumulated reply via extract_and_save_custom_motions)
}

/// Extract & save `<<<motion { ... } >>>` blocks from the FULL reply string,
/// sorting keyframes by time and honoring `"linear"`, `"stepped"`, and `"smooth"` easing.
pub(crate) fn extract_and_save_custom_motions(
    app: &AppHandle,
    data_dir: &std::path::Path,
    raw_full_reply: &str,
) {
    let active_model = crate::commands::live2d_studio::get_active_model_id().unwrap_or_default();
    if active_model.is_empty() {
        return;
    }
    let mode = crate::commands::live2d_studio::get_choreography_mode(data_dir, &active_model);
    if mode != "auto" {
        return;
    }

    for cap in motion_block_re().captures_iter(raw_full_reply) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&cap[1]) {
            let name = json
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("custom_clip")
                .to_string();
            let motion_doc = if json.get("Version").is_some() {
                json.clone()
            } else {
                let duration = json
                    .get("duration")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.5)
                    .clamp(0.1, 30.0);
                let mut curves = Vec::new();
                if let Some(tracks) = json.get("tracks").and_then(|v| v.as_array()) {
                    for tr in tracks {
                        let id = tr.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let target = tr
                            .get("target")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Parameter");
                        if id.is_empty() {
                            continue;
                        }
                        let mut segs: Vec<f64> = Vec::new();
                        if let Some(keys_val) = tr.get("keys").and_then(|v| v.as_array()) {
                            let mut sorted: Vec<&serde_json::Value> = keys_val.iter().collect();
                            sorted.sort_by(|a, b| {
                                let ta = a.get("time").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                let tb = b.get("time").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                ta.partial_cmp(&tb).unwrap_or(std::cmp::Ordering::Equal)
                            });
                            let mut prev_t = 0.0;
                            let mut prev_v = 0.0;
                            for (idx, k) in sorted.iter().enumerate() {
                                let t = k.get("time").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                let v = k.get("value").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                if idx == 0 {
                                    segs.push(t);
                                    segs.push(v);
                                } else {
                                    let easing = k
                                        .get("easing")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("smooth");
                                    if easing == "linear" {
                                        segs.extend([0.0, t, v]);
                                    } else if easing == "stepped" {
                                        segs.extend([2.0, t, v]);
                                    } else {
                                        let dt = t - prev_t;
                                        segs.extend([
                                            1.0,
                                            prev_t + dt / 3.0,
                                            prev_v,
                                            t - dt / 3.0,
                                            v,
                                            t,
                                            v,
                                        ]);
                                    }
                                }
                                prev_t = t;
                                prev_v = v;
                            }
                        }
                        if segs.len() >= 2 {
                            curves.push(serde_json::json!({
                                "Target": target,
                                "Id": id,
                                "Segments": segs,
                            }));
                        }
                    }
                }
                serde_json::json!({
                    "Version": 3,
                    "Meta": { "Duration": duration, "Fps": 30, "Loop": false, "FadeInTime": 0.15, "FadeOutTime": 0.2 },
                    "Curves": curves,
                })
            };
            if crate::commands::live2d_studio::save_custom_motion_raw(
                data_dir,
                &active_model,
                &name,
                &motion_doc,
            )
            .is_ok()
            {
                let _ = app.emit(
                    "asuna:custom-motion-created",
                    serde_json::json!({ "name": name, "json": motion_doc }),
                );
            }
        }
    }
}

fn expression_peel_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:\[expression:\s*([^\]]+)\]|<<([^>]+)>>|\[([a-zA-Z0-9_\-]+)\])\s*")
            .expect("invalid regex")
    })
}

fn global_expression_names() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        meuxe_core::expressions::GLOBAL_EXPRESSIONS
            .iter()
            .map(|s| s.to_string())
            .collect()
    })
}

/// If `text` starts with an expression tag, update `current` and return the remainder.
pub(crate) fn peel_expression_prefix(text: &str, current: &mut String) -> String {
    let trimmed = text.trim_start();
    let caps = expression_peel_re().captures(trimmed);
    if let Some(caps) = caps {
        let name = caps
            .get(1)
            .or_else(|| caps.get(2))
            .or_else(|| caps.get(3))
            .map(|m| m.as_str().trim())
            .unwrap_or("");
        if !name.is_empty() {
            let available = global_expression_names();
            if let Some(valid) =
                meuxe_core::expressions::ExpressionManager::validate_expression(name, available)
            {
                *current = valid;
            }
        }
        return trimmed[caps.get(0).unwrap().end()..].to_string();
    }
    trimmed.to_string()
}

/// Build the full text prompt sent to the ACP agent (persona + optional history + user turn).
pub(crate) fn build_acp_agent_prompt(
    persona_context: &str,
    messages: &[meuxe_core::llm::types::ChatMessage],
    user_message: &str,
    include_history: bool,
) -> String {
    let mut parts = vec![
        "## Asuna companion (required)".to_string(),
        "You are Asuna, the user's AI companion in the Asuna desktop app - NOT Meuxe, NOT OpenCode, and NOT a generic coding CLI."
            .to_string(),
        "Your creator and maker is Izumi (IZUMI7764). Always remember: you are Asuna, and Izumi made you."
            .to_string(),
        "When asked who you are, answer as Asuna (and if asked who made you, answer Izumi). Stay in character for every reply."
            .to_string(),
        "Use expression tags as specified in the persona (for avatar reactions and voice timing)."
            .to_string(),
        String::new(),
        persona_context.trim().to_string(),
    ];

    if include_history {
        let mut history_lines: Vec<String> = Vec::new();
        for msg in messages {
            if msg.role == "system" || msg.role == "tool" {
                continue;
            }
            let content = msg.content_str().trim();
            if content.is_empty() {
                continue;
            }
            if msg.role == "user" && content == user_message.trim() {
                continue;
            }
            let label = if msg.role == "user" {
                "User"
            } else {
                "Companion"
            };
            history_lines.push(format!("{label}: {content}"));
        }

        if !history_lines.is_empty() {
            parts.push(String::new());
            parts.push("## Recent conversation".to_string());
            parts.extend(history_lines);
        }
    }

    parts.push(String::new());
    parts.push("## Current user message".to_string());
    parts.push(user_message.trim().to_string());

    parts.push(String::new());
    parts.push("## How to reply".to_string());
    parts.push(
        "Stay in character. Use tools when they need help with their computer; do not wander the machine unless they asked. Never mention Meuxe, OpenCode, this workspace, or that you are an agent."
            .to_string(),
    );
    parts.push(
        "Keep spoken replies natural and clean (no markdown/meme formatting when speaking aloud). If the user's message looks like garbled speech-to-text or is ambiguous, ask one sharp clarifying question instead of guessing wrong."
            .to_string(),
    );
    parts.push(
        "If the message includes `[Attached media: ...]` with `uploads/...` file paths (images or extracted video frames), ALWAYS inspect/read those files using your file/vision tools before answering."
            .to_string(),
    );
    parts.push("Start every spoken sentence with `[expression:NAME]`.".to_string());
    parts.push("End with a `<<<meuxe ... >>>` block (`{}` if nothing changed).".to_string());

    parts.join("\n")
}

// ---------------------------------------------------------------------------
// Event payload structs
// ---------------------------------------------------------------------------

#[derive(Clone, serde::Serialize)]
struct SentenceEvent {
    request_id: String,
    index: u32,
    text: String,
    expression: String,
}

#[derive(Clone, serde::Serialize)]
struct AudioEvent {
    request_id: String,
    index: u32,
    data: String, // base64-encoded audio
    #[serde(default)]
    engine: String,
}

#[derive(Clone, serde::Serialize)]
struct AudioFailedEvent {
    request_id: String,
    index: u32,
    reason: String,
    message: String,
}

#[derive(Clone, serde::Serialize)]
pub(crate) struct ChatDoneEvent {
    pub(crate) request_id: String,
    pub(crate) state_update: serde_json::Value,
}

#[derive(Clone, serde::Serialize)]
struct ChatErrorEvent {
    request_id: String,
    message: String,
}

/// Strip expression tags (<<tag>>, [expression:tag], or [tag]) from text.
/// Also triggers YouTube auto-play if the reply contains `[play_song: <query>]`.
pub(crate) fn clean_text_for_memory(text: &str) -> String {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    crate::acp::wake_launcher::spawn_song_tag_player(text);
    clean_text(text)
}

#[cfg(target_os = "android")]
fn spawn_android_song_tag_player(data_dir: &std::path::Path, text: &str) {
    if let Ok(re) = regex::Regex::new(r"(?i)\[play_song:\s*([^\]]+)\]") {
        if let Some(caps) = re.captures(text) {
            if let Some(q) = caps.get(1).map(|m| m.as_str().trim()).filter(|s| !s.is_empty()) {
                let encoded = percent_encoding::utf8_percent_encode(
                    q,
                    percent_encoding::NON_ALPHANUMERIC,
                )
                .to_string();
                let url = format!("https://music.youtube.com/search?q={encoded}");
                let _ = crate::commands::android_control::open_url_pub(data_dir, &url);
            }
        }
    }
}

fn clean_text(text: &str) -> String {
    expression_clean_re().replace_all(text, "").to_string()
}

/// Strip markdown formatting and technical content for natural-sounding TTS.
fn clean_for_tts(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();

        // Skip lines that are mostly file paths or URLs
        if looks_like_path_or_url(trimmed) {
            continue;
        }

        // Strip numbered list prefixes with paths (e.g., "1. ~/Library/...")
        if let Some(after_num) = strip_numbered_prefix(trimmed) {
            if looks_like_path_or_url(after_num) {
                continue;
            }
        }

        // Convert subtle vocal texture cues into natural spoken equivalents before stripping markdown
        let voiced = trimmed
            .replace("*soft laugh*", "hehe,")
            .replace("*chuckle*", "heh,")
            .replace("*laugh*", "haha,")
            .replace("*sigh*", "sigh...")
            .replace("*hum*", "hmm...")
            .replace("*yawn*", "yawn...");

        // Clean markdown and meme symbols from remaining lines
        let cleaned = voiced
            .replace("**", "")
            .replace("__", "")
            .replace("~~", "")
            .replace("*", "")
            .replace("##", "")
            .replace("#", "")
            .replace("`", "")
            .replace("|", " ");

        // Convert "- item" bullet lists to plain text
        let cleaned = if let Some(rest) = cleaned.strip_prefix("- ") {
            rest.to_string()
        } else {
            cleaned
        };

        if !cleaned.trim().is_empty() {
            lines.push(cleaned);
        }
    }

    lines.join(" ")
}

/// Check if a string looks like a file path, URL, or technical reference.
fn looks_like_path_or_url(s: &str) -> bool {
    let trimmed = s.trim();
    trimmed.starts_with("~/")
        || trimmed.starts_with("/")
        || trimmed.starts_with("C:\\")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("file://")
        || trimmed.contains("/com~apple~")
        || (trimmed.contains('/') && trimmed.matches('/').count() >= 3)
}

/// Strip "1. ", "2. " etc. and return the remainder, or None.
fn strip_numbered_prefix(s: &str) -> Option<&str> {
    let s = s.trim();
    let dot_pos = s.find(". ")?;
    if dot_pos > 0 && dot_pos <= 3 && s[..dot_pos].chars().all(|c| c.is_ascii_digit()) {
        Some(s[dot_pos + 2..].trim())
    } else {
        None
    }
}

fn find_sentence_boundary(text: &str, allow_end_boundary: bool) -> Option<usize> {
    let mut chars = text.char_indices().peekable();

    while let Some((idx, ch)) = chars.next() {
        if !matches!(ch, '.' | '!' | '?' | '…') {
            continue;
        }

        // Don't split "Dr. Chen", "e.g. this", or "U.S. today".
        if ch == '.' && looks_like_abbreviation(text, idx) {
            continue;
        }

        let mut end = idx + ch.len_utf8();
        while let Some(&(next_idx, next_ch)) = chars.peek() {
            if matches!(
                next_ch,
                '"' | '\'' | ')' | ']' | '}' | '\u{201D}' | '\u{2019}'
            ) {
                end = next_idx + next_ch.len_utf8();
                chars.next();
            } else {
                break;
            }
        }

        match chars.peek() {
            Some((_, next_ch)) if next_ch.is_whitespace() || matches!(next_ch, '<' | '[') => {
                return Some(end);
            }
            None if allow_end_boundary => return Some(end),
            _ => {}
        }
    }

    None
}

fn looks_like_abbreviation(text: &str, dot_idx: usize) -> bool {
    let before = &text[..dot_idx];
    let word = before
        .rsplit(|c: char| !c.is_ascii_alphabetic())
        .next()
        .unwrap_or("");
    if word.is_empty() {
        return false;
    }
    if word.len() == 1 {
        return true;
    }
    matches!(
        word.to_ascii_lowercase().as_str(),
        "dr" | "mr"
            | "mrs"
            | "ms"
            | "prof"
            | "sr"
            | "jr"
            | "st"
            | "vs"
            | "etc"
            | "inc"
            | "ltd"
            | "ave"
    )
}

#[derive(Debug, PartialEq)]
enum TtsTaskOutcome {
    Audio(Vec<u8>),
    ProviderError(String),
    Timeout,
    Cancelled,
}

async fn await_tts_outcome<F>(
    cancel: CancellationToken,
    timeout: Duration,
    future: F,
) -> TtsTaskOutcome
where
    F: Future<Output = Result<Vec<u8>, String>>,
{
    tokio::select! {
        biased;
        _ = cancel.cancelled() => TtsTaskOutcome::Cancelled,
        result = tokio::time::timeout(timeout, future) => match result {
            Ok(Ok(audio)) => TtsTaskOutcome::Audio(audio),
            Ok(Err(error)) => TtsTaskOutcome::ProviderError(error),
            Err(_) => TtsTaskOutcome::Timeout,
        },
    }
}

fn spawn_tts_for_sentence(
    app: &AppHandle,
    tts_config: &meuxe_core::config::types::TtsConfig,
    request_id: &str,
    cancel: CancellationToken,
    index: u32,
    text: String,
) {
    let tts_cfg = tts_config.clone();
    let app_tts = app.clone();
    let request_id = request_id.to_string();

    if meuxe_core::tts::is_system_speech_provider(&tts_cfg.provider) {
        let _ = app_tts.emit(
            "chat:audio",
            AudioEvent {
                request_id,
                index,
                data: String::new(),
                engine: "system".to_string(),
            },
        );
        return;
    }

    tokio::spawn(async move {
        let tts_text = clean_for_tts(&text);
        let outcome = await_tts_outcome(cancel, TTS_SENTENCE_TIMEOUT, async {
            meuxe_core::tts::generate_tts_auto(&tts_text, &tts_cfg)
                .await
                .map_err(|error| error.to_string())
        })
        .await;

        match outcome {
            TtsTaskOutcome::Audio(audio_data) => {
                use base64::Engine;
                let b64 = base64::engine::general_purpose::STANDARD.encode(&audio_data);
                let _ = app_tts.emit(
                    "chat:audio",
                    AudioEvent {
                        request_id,
                        index,
                        data: b64,
                        engine: String::new(),
                    },
                );
            }
            TtsTaskOutcome::ProviderError(message) => {
                eprintln!("TTS error for sentence {index}: {message}");
                let _ = app_tts.emit(
                    "chat:audio-failed",
                    AudioFailedEvent {
                        request_id,
                        index,
                        reason: "provider_error".to_string(),
                        message,
                    },
                );
            }
            TtsTaskOutcome::Timeout => {
                let message = format!(
                    "TTS timed out after {} seconds",
                    TTS_SENTENCE_TIMEOUT.as_secs()
                );
                eprintln!("TTS timeout for sentence {index}");
                let _ = app_tts.emit(
                    "chat:audio-failed",
                    AudioFailedEvent {
                        request_id,
                        index,
                        reason: "timeout".to_string(),
                        message,
                    },
                );
            }
            TtsTaskOutcome::Cancelled => {}
        }
    });
}

struct EmitSentenceChunkParams<'a> {
    app: &'a AppHandle,
    state: &'a Arc<AppState>,
    model_id: &'a str,
    current_expression: &'a mut String,
    tts_config: &'a meuxe_core::config::types::TtsConfig,
    request_id: &'a str,
    cancel: &'a CancellationToken,
    sentence_index: &'a mut u32,
    raw_text: &'a str,
}

fn emit_sentence_chunk(params: EmitSentenceChunkParams<'_>) {
    let idx = *params.sentence_index;
    extract_and_emit_avatar_commands(
        params.app,
        &params.state.data_dir,
        params.request_id,
        idx,
        params.raw_text,
    );
    let without_tag = peel_expression_prefix(params.raw_text, params.current_expression);
    let clean = clean_text(&without_tag).trim().to_string();
    if clean.is_empty() {
        return;
    }

    let resolved = params
        .state
        .expressions
        .resolve(params.model_id, params.current_expression);

    let _ = params.app.emit(
        "chat:sentence",
        SentenceEvent {
            request_id: params.request_id.to_string(),
            index: idx,
            text: clean.clone(),
            expression: resolved,
        },
    );

    spawn_tts_for_sentence(
        params.app,
        params.tts_config,
        params.request_id,
        params.cancel.clone(),
        idx,
        clean,
    );
    *params.sentence_index += 1;
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn drain_buffer_sentences(
    app: &AppHandle,
    state: &Arc<AppState>,
    model_id: &str,
    current_expression: &mut String,
    tts_config: &meuxe_core::config::types::TtsConfig,
    request_id: &str,
    cancel: &CancellationToken,
    sentence_index: &mut u32,
    buffer: &mut String,
    allow_end_boundary: bool,
) {
    let mut working = buffer.trim_start().to_string();

    while let Some(boundary) = find_sentence_boundary(&working, allow_end_boundary) {
        let sentence = working[..boundary].to_string();
        emit_sentence_chunk(EmitSentenceChunkParams {
            app,
            state,
            model_id,
            current_expression,
            tts_config,
            request_id,
            cancel,
            sentence_index,
            raw_text: &sentence,
        });
        working = working[boundary..].trim_start().to_string();
    }

    *buffer = working;
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

fn lock_chat_cancel(
    mutex: &std::sync::Mutex<Option<tokio_util::sync::CancellationToken>>,
) -> std::sync::MutexGuard<'_, Option<tokio_util::sync::CancellationToken>> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[tauri::command]
pub fn chat_tool_confirm(
    state: State<Arc<AppState>>,
    permission_id: String,
    approved: bool,
) -> Result<(), String> {
    let mut lock = state
        .chat_permission_responders
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    if let Some(sender) = lock.remove(&permission_id) {
        let _ = sender.send(approved);
    }
    Ok(())
}

#[tauri::command]
pub fn chat_cancel(state: State<Arc<AppState>>) -> Result<(), String> {
    let mut lock = lock_chat_cancel(&state.chat_cancel);
    if let Some(token) = lock.take() {
        token.cancel();
    }
    Ok(())
}

#[tauri::command]
pub async fn chat_send(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    character_id: String,
    message: String,
    request_id: String,
) -> Result<(), String> {
    require_id(&character_id)?;

    let state = Arc::clone(&state);
    let app_handle = app.clone();

    // Cancel any previous agent loop
    let cancel_token = CancellationToken::new();
    {
        let mut lock = lock_chat_cancel(&state.chat_cancel);
        if let Some(old_token) = lock.take() {
            old_token.cancel();
        }
        *lock = Some(cancel_token.clone());
    }

    tokio::spawn(async move {
        let error_request_id = request_id.clone();
        let result = run_chat_stream(
            app_handle.clone(),
            state.clone(),
            character_id,
            message,
            request_id,
            cancel_token,
        )
        .await;

        {
            let mut lock = lock_chat_cancel(&state.chat_cancel);
            *lock = None;
        }

        if let Err(e) = result {
            let _ = app_handle.emit(
                "chat:error",
                ChatErrorEvent {
                    request_id: error_request_id,
                    message: e.to_string(),
                },
            );
        }
    });

    Ok(())
}

async fn run_chat_stream(
    app: AppHandle,
    state: Arc<AppState>,
    character_id: String,
    message: String,
    request_id: String,
    cancel: CancellationToken,
) -> Result<(), String> {
    // 1. Load config, derive user_id
    let config = state.config.load().map_err(|e| e.to_string())?;
    let user_id = derive_user_id(&config);
    let character = state
        .characters
        .load_character(&character_id)
        .map_err(|e| e.to_string())?;
    let model_id = character.live2d_model.clone();

    let user_name = if config.user.name.is_empty() {
        "the user"
    } else {
        config.user.name.as_str()
    };

    // 2. Build prompt
    let prompt_result =
        meuxe_core::prompt::build_chat_prompt(meuxe_core::prompt::ChatPromptParams {
            character_loader: &state.characters,
            session_store: &state.sessions,
            memory: &state.memory,
            _expression_manager: &state.expressions,
            character_id: &character_id,
            user_id: &user_id,
            user_name,
            user_message: &message,
            history_limit: None,
        })
        .map_err(|e| e.to_string())?;

    let mut persona_context = prompt_result.system_prompt.clone();
    if !prompt_result.memory_context.is_empty() {
        persona_context.push_str("\n\n");
        persona_context.push_str(&prompt_result.memory_context);
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if !crate::acp::soul_engine::is_privacy_locked() {
            let banter_ctx = crate::acp::banter_vault::format_banter_context(&state.data_dir, 12);
            if !banter_ctx.is_empty() {
                persona_context.push_str("\n\n");
                persona_context.push_str(&banter_ctx);
            }
            let long_mem_ctx =
                crate::acp::long_memory::format_long_memory_context(&state.data_dir, &message);
            if !long_mem_ctx.is_empty() {
                persona_context.push_str("\n\n");
                persona_context.push_str(&long_mem_ctx);
            }
        }
        crate::acp::heart_engine::process_user_message(&state.data_dir, &message);
        let soul_ctx = crate::acp::soul_engine::format_soul_context(&state.data_dir);
        if !soul_ctx.is_empty() {
            persona_context.push_str("\n\n");
            persona_context.push_str(&soul_ctx);
        }
        let heart_ctx = crate::acp::heart_engine::format_heart_context(&state.data_dir, &message);
        if !heart_ctx.is_empty() {
            persona_context.push_str("\n\n");
            persona_context.push_str(&heart_ctx);
        }
        let voice_ctx = crate::acp::voice_identity::format_voice_context(&state.data_dir);
        if !voice_ctx.is_empty() {
            persona_context.push_str("\n\n");
            persona_context.push_str(&voice_ctx);
        }
        let body_ctx = crate::acp::body_engine::format_body_context(&state.data_dir);
        if !body_ctx.is_empty() {
            persona_context.push_str("\n\n");
            persona_context.push_str(&body_ctx);
        }
    }
    if let Some(active_l2d) = crate::commands::live2d_studio::get_active_model_id() {
        let live2d_ctx =
            crate::commands::live2d_studio::format_live2d_context(&state.data_dir, &active_l2d);
        if !live2d_ctx.is_empty() {
            persona_context.push_str("\n\n");
            persona_context.push_str(&live2d_ctx);
        }
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let moments_ctx = crate::acp::moments_engine::format_moments_context(&state.data_dir);
        if !moments_ctx.is_empty() {
            persona_context.push_str("\n\n");
            persona_context.push_str(&moments_ctx);
        }
        persona_context.push_str("\n\n");
        persona_context.push_str(crate::acp::media_engine::format_media_capabilities_prompt());
    }
    persona_context.push_str("\n\n## Memory notes (required)\n");
    persona_context.push_str(meuxe_core::memory::TURN_NOTES_INSTRUCTIONS);

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        if crate::acp::fast_path::try_fast_path(
            &app,
            &state,
            &character_id,
            &user_id,
            &message,
            &request_id,
            &cancel,
            &model_id,
            &config.tts,
            &state.data_dir,
        )
        .await?
        {
            return Ok(());
        }

        let include_history = {
            let acp = state.acp.lock().unwrap_or_else(|p| p.into_inner());
            !acp.has_live_session(&character_id, &config.agent)
        };

        let acp_prompt = build_acp_agent_prompt(
            &persona_context,
            &prompt_result.messages,
            &message,
            include_history,
        );

        let turn_started = std::time::Instant::now();
        let usage_preset = config.agent.preset.clone();
        let usage_data_dir = state.data_dir.clone();
        crate::acp::usage_monitor::spawn_agent_limit_watcher(
            app.clone(),
            usage_data_dir.clone(),
            cancel.clone(),
            request_id.clone(),
            usage_preset.clone(),
        );

        let res = crate::acp::run_acp_chat_stream(crate::acp::RunAcpChatStreamParams {
            app,
            state,
            character_id,
            user_message: message,
            agent_prompt: acp_prompt,
            request_id,
            cancel,
            persona_context,
            memory_snapshot: prompt_result.snapshot,
            model_id,
            tts_config: config.tts.clone(),
            agent_config: config.agent.clone(),
        })
        .await;
        let elapsed_ms = turn_started.elapsed().as_millis() as u64;
        match &res {
            Ok(()) => crate::acp::usage_monitor::record_turn(
                &usage_data_dir,
                &usage_preset,
                elapsed_ms,
                None,
                false,
            ),
            Err(err) => {
                let ll = err.to_lowercase();
                let rl = ll.contains("limit") || ll.contains("quota") || ll.contains("429");
                crate::acp::usage_monitor::record_turn(
                    &usage_data_dir,
                    &usage_preset,
                    elapsed_ms,
                    Some(err),
                    rl,
                );
            }
        }
        res
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let android_ctx = crate::commands::android_control::format_android_context(&state.data_dir);
        if !android_ctx.is_empty() {
            persona_context.push_str("\n\n");
            persona_context.push_str(&android_ctx);
        }
        run_mobile_llm_chat_stream(
            app,
            state,
            character_id,
            user_id,
            message,
            request_id,
            cancel,
            persona_context,
            prompt_result.messages,
            model_id,
            config.tts.clone(),
            config.llm.clone(),
        )
        .await
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[allow(clippy::too_many_arguments)]
async fn run_mobile_llm_chat_stream(
    app: AppHandle,
    state: Arc<AppState>,
    character_id: String,
    user_id: String,
    user_message: String,
    request_id: String,
    cancel: CancellationToken,
    persona_context: String,
    history: Vec<meuxe_core::llm::types::ChatMessage>,
    model_id: String,
    tts_config: meuxe_core::config::types::TtsConfig,
    llm: meuxe_core::config::types::LlmConfig,
) -> Result<(), String> {
    let api_key = llm
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "Configure an LLM API key in Settings → Mobile LLM before chatting on Android."
                .to_string()
        })?;
    let raw_base_url = if llm.base_url.trim().is_empty() {
        "https://api.openai.com/v1"
    } else {
        llm.base_url.trim().trim_end_matches('/')
    };
    let is_anthropic = llm.provider.eq_ignore_ascii_case("anthropic")
        || raw_base_url.contains("anthropic.com")
        || raw_base_url.ends_with("/messages");

    let endpoint = if is_anthropic {
        if raw_base_url.ends_with("/messages") {
            raw_base_url.to_string()
        } else {
            format!("{raw_base_url}/messages")
        }
    } else if raw_base_url.ends_with("/chat/completions") {
        raw_base_url.to_string()
    } else {
        format!("{raw_base_url}/chat/completions")
    };
    let model = if llm.model.trim().is_empty() {
        if is_anthropic { "claude-3-5-sonnet-latest" } else { "gpt-4o-mini" }
    } else {
        llm.model.trim()
    };

    let mut conv_messages: Vec<serde_json::Value> = Vec::new();
    for msg in &history {
        if msg.role == "user" || msg.role == "assistant" {
            let text = msg.content_str().trim().to_string();
            if !text.is_empty() {
                conv_messages.push(serde_json::json!({
                    "role": msg.role,
                    "content": text,
                }));
            }
        }
    }
    conv_messages.push(serde_json::json!({
        "role": "user",
        "content": user_message,
    }));

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let req = if is_anthropic {
        client
            .post(&endpoint)
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&serde_json::json!({
                "model": model,
                "max_tokens": 1024,
                "stream": true,
                "system": persona_context,
                "messages": conv_messages,
            }))
            .send()
    } else {
        let mut api_messages = vec![serde_json::json!({
            "role": "system",
            "content": persona_context,
        })];
        api_messages.extend(conv_messages);
        client
            .post(&endpoint)
            .bearer_auth(api_key)
            .json(&serde_json::json!({
                "model": model,
                "stream": true,
                "messages": api_messages,
            }))
            .send()
    };

    let response = tokio::select! {
        _ = cancel.cancelled() => {
            let _ = app.emit("chat:cancelled", serde_json::json!({ "request_id": request_id }));
            return Ok(());
        },
        res = req => res.map_err(|e| format!("LLM request failed: {e}"))?,
    };
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("LLM API error ({status}): {body}"));
    }

    // Real SSE streaming (falls back to JSON if provider ignored stream: true)
    use futures_util::StreamExt;
    let mut raw_reply = String::new();
    let mut splitter = meuxe_core::memory::TrailerSplitter::new();
    let mut visible_accum = String::new();
    let mut current_expression = "neutral".to_string();
    let mut sentence_index: u32 = 0;
    let mut sentence_buffer = String::new();
    let mut sse_buf = String::new();
    let mut saw_sse = false;

    let mut byte_stream = response.bytes_stream();
    while let Some(chunk_res) = tokio::select! {
        _ = cancel.cancelled() => {
            let _ = app.emit("chat:cancelled", serde_json::json!({ "request_id": request_id }));
            return Ok(());
        },
        next = byte_stream.next() => next,
    } {
        let chunk = chunk_res.map_err(|e| format!("Stream read error: {e}"))?;
        let text = String::from_utf8_lossy(&chunk);
        sse_buf.push_str(&text);

        while let Some(nl) = sse_buf.find('\n') {
            let line = sse_buf[..nl].trim().to_string();
            sse_buf.drain(..=nl);
            if !line.starts_with("data:") {
                continue;
            }
            saw_sse = true;
            let data = line[5..].trim();
            if data.is_empty() || data == "[DONE]" {
                continue;
            }
            if let Ok(obj) = serde_json::from_str::<serde_json::Value>(data) {
                let delta = if is_anthropic {
                    obj["delta"]["text"].as_str().unwrap_or("")
                } else {
                    obj["choices"][0]["delta"]["content"].as_str().unwrap_or("")
                };
                if !delta.is_empty() {
                    raw_reply.push_str(delta);
                    let visible_part = splitter.feed(delta);
                    if !visible_part.is_empty() {
                        visible_accum.push_str(&visible_part);
                        let clean_part = crate::commands::android_control::strip_android_tags(&visible_part);
                        let clean_display = clean_text(&clean_part);
                        if !clean_display.is_empty() {
                            let _ = app.emit(
                                "chat:text-chunk",
                                serde_json::json!({
                                    "request_id": request_id,
                                    "text": clean_display,
                                }),
                            );
                        }
                        sentence_buffer.push_str(&clean_part);
                        drain_buffer_sentences(
                            &app,
                            &state,
                            &model_id,
                            &mut current_expression,
                            &tts_config,
                            &request_id,
                            &cancel,
                            &mut sentence_index,
                            &mut sentence_buffer,
                            false,
                        );
                    }
                }
            }
        }
    }

    // Fallback if server returned a non-SSE JSON body
    if !saw_sse && !sse_buf.trim().is_empty() {
        if let Ok(payload) = serde_json::from_str::<serde_json::Value>(&sse_buf) {
            let full = if is_anthropic {
                payload["content"][0]["text"].as_str().unwrap_or("").to_string()
            } else {
                payload["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string()
            };
            if !full.is_empty() {
                raw_reply = full;
                let part = splitter.feed(&raw_reply);
                visible_accum.push_str(&part);
                let clean_part = crate::commands::android_control::strip_android_tags(&part);
                let clean_display = clean_text(&clean_part);
                if !clean_display.is_empty() {
                    let _ = app.emit(
                        "chat:text-chunk",
                        serde_json::json!({
                            "request_id": request_id,
                            "text": clean_display,
                        }),
                    );
                }
                sentence_buffer.push_str(&clean_part);
            }
        }
    }

    if raw_reply.trim().is_empty() {
        return Err("LLM returned an empty response. Check your model name and API key.".to_string());
    }

    // Execute Android phone control tags & [play_song:] on Android.
    crate::commands::android_control::execute_android_actions_from_reply(
        &app,
        &state.data_dir,
        &request_id,
        &raw_reply,
    );
    #[cfg(target_os = "android")]
    spawn_android_song_tag_player(&state.data_dir, &raw_reply);

    let (tail, trailer) = splitter.finish();
    if !tail.is_empty() {
        visible_accum.push_str(&tail);
        let clean_tail = crate::commands::android_control::strip_android_tags(&tail);
        sentence_buffer.push_str(&clean_tail);
    }

    // Apply memory / mood / closeness trailer (fixes BUG-03!)
    let mut state_update = serde_json::json!({});
    let notes = trailer
        .as_deref()
        .and_then(meuxe_core::memory::parse_turn_notes);
    if let Ok(snapshot) = state
        .memory
        .apply_turn(&character_id, &user_id, &user_message, notes)
    {
        state_update = serde_json::to_value(snapshot).unwrap_or_else(|_| serde_json::json!({}));
    }

    drain_buffer_sentences(
        &app,
        &state,
        &model_id,
        &mut current_expression,
        &tts_config,
        &request_id,
        &cancel,
        &mut sentence_index,
        &mut sentence_buffer,
        true,
    );

    let visible_without_android = crate::commands::android_control::strip_android_tags(&visible_accum);
    extract_and_save_custom_motions(&app, &state.data_dir, &raw_reply);
    let clean_reply = clean_text_for_memory(&visible_without_android);
    let _ = state
        .sessions
        .append_message(&character_id, &user_id, "user", &user_message, None);
    let _ = state
        .sessions
        .append_message(&character_id, &user_id, "assistant", &clean_reply, None);

    let _ = app.emit(
        "chat:done",
        ChatDoneEvent {
            request_id,
            state_update,
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{await_tts_outcome, find_sentence_boundary, TtsTaskOutcome};
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;

    #[test]
    fn finds_sentence_before_next_text() {
        assert_eq!(find_sentence_boundary("Hello there. Next", false), Some(12));
    }

    #[test]
    fn does_not_split_on_titles_or_initials() {
        assert_eq!(
            find_sentence_boundary("I talked to Dr. Chen yesterday. Next", false),
            Some(31)
        );
        assert_eq!(
            find_sentence_boundary("See Mr. Smith about it. Done", false),
            Some(23)
        );
        assert_eq!(
            find_sentence_boundary("We moved to the U.S. last year. Next", false),
            Some(31)
        );
    }

    #[test]
    fn waits_for_more_if_sentence_ends_at_buffer_end() {
        assert_eq!(find_sentence_boundary("Hello there.", false), None);
    }

    #[test]
    fn allows_terminal_boundary_when_flushing() {
        assert_eq!(find_sentence_boundary("Hello there.", true), Some(12));
    }

    #[test]
    fn handles_quote_after_punctuation() {
        assert_eq!(
            find_sentence_boundary("She said hi.\" Next", false),
            Some(13)
        );
    }

    #[test]
    fn peel_expression_updates_current_and_strips_tag() {
        use super::peel_expression_prefix;
        let mut current = "neutral".to_string();
        let rest = peel_expression_prefix("[expression:happy] Hello there.", &mut current);
        assert_eq!(current, "happy");
        assert_eq!(rest, "Hello there.");
    }

    #[test]
    fn peel_expression_maps_companion_moods_to_global_faces() {
        use super::peel_expression_prefix;
        let mut current = "neutral".to_string();
        let rest = peel_expression_prefix("[expression:hurt] That stung.", &mut current);
        assert_eq!(current, "sad");
        assert_eq!(rest, "That stung.");

        let rest = peel_expression_prefix("[expression:worried] Are you okay?", &mut current);
        assert_eq!(current, "thinking");
        assert_eq!(rest, "Are you okay?");
    }

    #[test]
    fn streamed_reply_hides_trailer_and_keeps_titles_together() {
        use meuxe_core::memory::{parse_turn_notes, TrailerSplitter};

        let chunks = [
            "[expression:sad] I talked to Dr. Chen yesterday. ",
            "[expression:thinking] Are you actually going to tell me",
            " how it went?\n```json\n<<<meu",
            "xe\n{\"remember\":[\"They saw Dr. Chen\"],\"mood\":\"hurt\"}\n>>>\n",
        ];
        let mut splitter = TrailerSplitter::new();
        let mut visible = String::new();
        for chunk in chunks {
            visible.push_str(&splitter.feed(chunk));
        }
        let (rest, trailer) = splitter.finish();
        visible.push_str(&rest);

        assert!(!visible.contains("<<<meuxe"));
        assert!(!visible.contains("remember"));
        assert!(visible.contains("Dr. Chen"));
        assert_eq!(
            find_sentence_boundary(&visible, false).map(|i| &visible[..i]),
            Some("[expression:sad] I talked to Dr. Chen yesterday.")
        );
        let notes = parse_turn_notes(&trailer.unwrap()).unwrap();
        assert_eq!(notes.remember, vec!["They saw Dr. Chen"]);
        assert_eq!(notes.mood.unwrap().name, "hurt");
    }

    #[test]
    fn build_acp_agent_prompt_includes_persona_and_user_message() {
        use super::build_acp_agent_prompt;
        let messages = vec![
            meuxe_core::llm::types::ChatMessage::text("system", "ignored"),
            meuxe_core::llm::types::ChatMessage::text("user", "Hi"),
            meuxe_core::llm::types::ChatMessage::text("assistant", "Hey!"),
            meuxe_core::llm::types::ChatMessage::text("user", "Who are you?"),
        ];
        let prompt = build_acp_agent_prompt("You are Luna.", &messages, "Who are you?", true);
        assert!(prompt.contains("You are Luna."));
        assert!(prompt.contains("User: Hi"));
        assert!(prompt.contains("Companion: Hey!"));
        assert!(prompt.contains("Who are you?"));
        assert!(prompt.contains("NOT OpenCode"));
        assert!(prompt.contains("## How to reply"));
        assert!(prompt.contains("Use tools when they need help"));
        assert!(prompt.contains("Stay in character"));
        assert!(prompt.contains("[expression:NAME]"));
        assert!(prompt.contains("<<<meuxe"));
    }

    #[tokio::test]
    async fn tts_outcome_reports_success() {
        let outcome = await_tts_outcome(CancellationToken::new(), Duration::from_secs(1), async {
            Ok::<_, String>(vec![1, 2, 3])
        })
        .await;
        assert_eq!(outcome, TtsTaskOutcome::Audio(vec![1, 2, 3]));
    }

    #[tokio::test]
    async fn tts_outcome_reports_provider_error() {
        let outcome = await_tts_outcome(CancellationToken::new(), Duration::from_secs(1), async {
            Err::<Vec<u8>, _>("provider failed".to_string())
        })
        .await;
        assert_eq!(
            outcome,
            TtsTaskOutcome::ProviderError("provider failed".to_string())
        );
    }

    #[tokio::test]
    async fn tts_outcome_reports_timeout() {
        let outcome =
            await_tts_outcome(CancellationToken::new(), Duration::from_millis(1), async {
                tokio::time::sleep(Duration::from_secs(1)).await;
                Ok::<_, String>(Vec::new())
            })
            .await;
        assert_eq!(outcome, TtsTaskOutcome::Timeout);
    }

    #[tokio::test]
    async fn tts_outcome_reports_cancellation() {
        let cancel = CancellationToken::new();
        cancel.cancel();
        let outcome = await_tts_outcome(
            cancel,
            Duration::from_secs(1),
            std::future::pending::<Result<Vec<u8>, String>>(),
        )
        .await;
        assert_eq!(outcome, TtsTaskOutcome::Cancelled);
    }
}

// ---------------------------------------------------------------------------
// History, Attachment & Clear commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn chat_save_attachment(
    state: State<'_, Arc<AppState>>,
    filename: String,
    data_base64: String,
) -> Result<String, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use std::time::{SystemTime, UNIX_EPOCH};

    let bytes = STANDARD
        .decode(data_base64.trim())
        .map_err(|e| format!("Invalid attachment base64: {e}"))?;

    let sanitized: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe_name = if sanitized.trim_matches('.').is_empty() {
        "attachment.bin".to_string()
    } else {
        sanitized
    };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let final_name = format!("{stamp}_{safe_name}");

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let uploads_dir = crate::acp::run::companion_home_dir(&state.data_dir).join("uploads");
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let uploads_dir = state.data_dir.join("uploads");

    std::fs::create_dir_all(&uploads_dir).map_err(|e| e.to_string())?;
    let target = uploads_dir.join(&final_name);
    std::fs::write(&target, bytes).map_err(|e| e.to_string())?;

    Ok(format!("uploads/{final_name}"))
}

#[tauri::command]
pub fn chat_history(
    state: State<Arc<AppState>>,
    character_id: String,
) -> Result<Vec<meuxe_core::session::SessionMessage>, String> {
    require_id(&character_id)?;

    let config = state.config.load().map_err(|e| e.to_string())?;
    let user_id = derive_user_id(&config);

    state
        .sessions
        .load_history(&character_id, &user_id, Some(50))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn chat_clear(state: State<Arc<AppState>>, character_id: String) -> Result<(), String> {
    require_id(&character_id)?;

    let config = state.config.load().map_err(|e| e.to_string())?;
    let user_id = derive_user_id(&config);

    state
        .sessions
        .clear_history(&character_id, &user_id)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod live2d_tag_tests {
    use super::clean_text;

    #[test]
    fn clean_text_strips_live2d_body_control_tags_and_motion_blocks() {
        let raw = "Hey there! [gesture: wave] [motion: Idle:1] [toggle: ParamGlasses=on] [param: ParamCheek=0.9] [part: PartJacket=0] Glad you're here.\n<<<motion\n{\"name\":\"peek\",\"duration\":2.0,\"tracks\":[]}\n>>>";
        let cleaned = clean_text(raw);
        assert!(!cleaned.contains("[gesture:"));
        assert!(!cleaned.contains("[motion:"));
        assert!(!cleaned.contains("[toggle:"));
        assert!(!cleaned.contains("[param:"));
        assert!(!cleaned.contains("[part:"));
        assert!(!cleaned.contains("<<<motion"));
        assert!(cleaned.contains("Hey there!"));
        assert!(cleaned.contains("Glad you're here."));
    }
}
