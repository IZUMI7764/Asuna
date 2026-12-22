use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::AppState;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// 15.1 Distinct Asuna Voice Identity
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceIdentity {
    pub profile_id: String,
    pub voice_id: String,
    pub base_rate: f32,
    pub base_pitch: f32,
    pub style_hint: String,
    // 15.2 Wake-Word Spoken Ack
    pub wake_ack_enabled: bool,
    pub wake_ack_phrases: Vec<String>,
}

impl Default for VoiceIdentity {
    fn default() -> Self {
        Self {
            profile_id: "asuna-signature-v1".into(),
            voice_id: "en-US-AriaNeural".into(),
            base_rate: 1.04,
            base_pitch: 1.06,
            style_hint: "warm, expressive, lightly playful, crisp diction".into(),
            wake_ack_enabled: true,
            wake_ack_phrases: vec![
                "Yes?".into(),
                "Hm? I'm here.".into(),
                "Right here, Izumi.".into(),
            ],
        }
    }
}

// 15.3 Voice Enrollment / Speaker ID (local lightweight acoustic fingerprint)
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SpeakerProfile {
    pub enrolled: bool,
    pub label: String,
    pub mean_rms: f32,
    pub mean_zcr: f32,
    pub mean_pitch_hz: f32,
    pub sample_count: u32,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpeakerVerifyResult {
    pub enrolled: bool,
    pub matched: bool,
    pub confidence: f32,
    pub label: String,
}

// 15.4 Voice Tone Sensing
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DetectedTone {
    pub tone: String, // "calm" | "tired" | "stressed" | "excited"
    pub confidence: f32,
    pub guidance: String,
    pub updated_at: u64,
}

impl Default for DetectedTone {
    fn default() -> Self {
        Self {
            tone: "calm".into(),
            confidence: 0.5,
            guidance: "Match Izumi's relaxed energy.".into(),
            updated_at: 0,
        }
    }
}

// 15.5 User Voice Style Profile (for drafting replies/emails as Izumi)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UserStyleProfile {
    pub sample_messages: Vec<String>,
    pub prefers_short: bool,
    pub casual_score: f32,
    pub default_signoff: String,
}

impl Default for UserStyleProfile {
    fn default() -> Self {
        Self {
            sample_messages: Vec::new(),
            prefers_short: true,
            casual_score: 0.8,
            default_signoff: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct VoiceIdentityStore {
    pub identity: VoiceIdentity,
    pub speaker: SpeakerProfile,
    pub last_tone: DetectedTone,
    pub user_style: UserStyleProfile,
}

fn store_path(data_dir: &Path) -> PathBuf {
    data_dir.join("voice_identity.json")
}

pub fn load_voice_store(data_dir: &Path) -> VoiceIdentityStore {
    std::fs::read_to_string(store_path(data_dir))
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default()
}

pub fn save_voice_store(data_dir: &Path, store: &VoiceIdentityStore) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    std::fs::write(store_path(data_dir), json).map_err(|e| e.to_string())
}

pub fn format_voice_context(data_dir: &Path) -> String {
    let s = load_voice_store(data_dir);
    let mut lines = vec![format!(
        "## Voice Identity ({})\nSpeak with a {} voice feel (rate {:.2}, pitch {:.2}).",
        s.identity.profile_id, s.identity.style_hint, s.identity.base_rate, s.identity.base_pitch
    )];
    // Only include recent tone cue if updated within the last 10 minutes
    if s.last_tone.updated_at > 0 && now_secs().saturating_sub(s.last_tone.updated_at) <= 600 {
        lines.push(format!(
            "## Sensed Voice Tone: {} ({:.0}%)\n{}",
            s.last_tone.tone,
            s.last_tone.confidence * 100.0,
            s.last_tone.guidance
        ));
    }
    lines.join("\n")
}

fn classify_tone(rms: f32, zcr: f32, pitch_hz: f32, wpm: f32) -> DetectedTone {
    let (tone, confidence, guidance) = if rms > 0.16 && (wpm > 155.0 || pitch_hz > 220.0) {
        (
            "excited",
            0.82,
            "Izumi sounds hyped/excited — match the sparkle and energy!",
        )
    } else if rms < 0.045 && (wpm > 0.0 && wpm < 105.0) {
        (
            "tired",
            0.78,
            "Izumi's voice sounds tired/low-energy — soften your voice, keep replies shorter and gentler.",
        )
    } else if zcr > 0.13 || (wpm > 165.0 && rms > 0.10) {
        (
            "stressed",
            0.72,
            "Izumi's voice sounds tense or rushed — stay calm, reassuring, and practical.",
        )
    } else {
        (
            "calm",
            0.65,
            "Izumi sounds calm and comfortable — keep your natural warm banter.",
        )
    };
    DetectedTone {
        tone: tone.into(),
        confidence,
        guidance: guidance.into(),
        updated_at: now_secs(),
    }
}

// ---------- Tauri Commands ----------

#[tauri::command]
pub fn voice_identity_get(state: State<'_, Arc<AppState>>) -> Result<VoiceIdentityStore, String> {
    Ok(load_voice_store(&state.data_dir))
}

#[tauri::command]
pub fn voice_identity_set(
    state: State<'_, Arc<AppState>>,
    identity: VoiceIdentity,
) -> Result<VoiceIdentity, String> {
    let mut s = load_voice_store(&state.data_dir);
    s.identity = identity.clone();
    save_voice_store(&state.data_dir, &s)?;
    Ok(identity)
}

#[tauri::command]
pub fn voice_identity_ack_phrase(state: State<'_, Arc<AppState>>) -> Result<Option<String>, String> {
    let s = load_voice_store(&state.data_dir);
    if !s.identity.wake_ack_enabled || s.identity.wake_ack_phrases.is_empty() {
        return Ok(None);
    }
    let idx = (now_secs() as usize) % s.identity.wake_ack_phrases.len();
    Ok(Some(s.identity.wake_ack_phrases[idx].clone()))
}

#[tauri::command]
pub fn voice_speaker_enroll(
    state: State<'_, Arc<AppState>>,
    label: Option<String>,
    rms: f32,
    zcr: f32,
    pitch_hz: f32,
) -> Result<SpeakerProfile, String> {
    let mut s = load_voice_store(&state.data_dir);
    let n = s.speaker.sample_count as f32;
    let new_n = s.speaker.sample_count.saturating_add(1);
    s.speaker.mean_rms = (s.speaker.mean_rms * n + rms) / new_n as f32;
    s.speaker.mean_zcr = (s.speaker.mean_zcr * n + zcr) / new_n as f32;
    s.speaker.mean_pitch_hz = (s.speaker.mean_pitch_hz * n + pitch_hz) / new_n as f32;
    s.speaker.sample_count = new_n;
    s.speaker.enrolled = new_n >= 2;
    s.speaker.label = label.unwrap_or_else(|| {
        if s.speaker.label.is_empty() {
            "Izumi".into()
        } else {
            s.speaker.label.clone()
        }
    });
    s.speaker.updated_at = now_secs();
    save_voice_store(&state.data_dir, &s)?;
    Ok(s.speaker)
}

#[tauri::command]
pub fn voice_speaker_verify(
    state: State<'_, Arc<AppState>>,
    rms: f32,
    zcr: f32,
    pitch_hz: f32,
) -> Result<SpeakerVerifyResult, String> {
    let s = load_voice_store(&state.data_dir);
    if !s.speaker.enrolled {
        return Ok(SpeakerVerifyResult {
            enrolled: false,
            matched: true,
            confidence: 0.5,
            label: "un-enrolled".into(),
        });
    }
    let pitch_diff = ((pitch_hz - s.speaker.mean_pitch_hz).abs() / s.speaker.mean_pitch_hz.max(60.0)).min(1.0);
    let zcr_diff = ((zcr - s.speaker.mean_zcr).abs() / 0.12).min(1.0);
    let rms_diff = ((rms - s.speaker.mean_rms).abs() / 0.25).min(1.0);
    let dist = pitch_diff * 0.55 + zcr_diff * 0.30 + rms_diff * 0.15;
    let confidence = (1.0 - dist).clamp(0.0, 1.0);
    let matched = confidence >= 0.58;
    Ok(SpeakerVerifyResult {
        enrolled: true,
        matched,
        confidence,
        label: if matched {
            s.speaker.label.clone()
        } else {
            "other".into()
        },
    })
}

#[tauri::command]
pub fn voice_tone_analyze(
    state: State<'_, Arc<AppState>>,
    rms: f32,
    zcr: f32,
    pitch_hz: f32,
    wpm: f32,
) -> Result<DetectedTone, String> {
    let tone = classify_tone(rms, zcr, pitch_hz, wpm);
    let mut s = load_voice_store(&state.data_dir);
    s.last_tone = tone.clone();
    save_voice_store(&state.data_dir, &s)?;
    Ok(tone)
}

#[tauri::command]
pub fn voice_style_learn(
    state: State<'_, Arc<AppState>>,
    sample: String,
    default_signoff: Option<String>,
) -> Result<UserStyleProfile, String> {
    let mut s = load_voice_store(&state.data_dir);
    let clean = sample.trim().to_string();
    if !clean.is_empty() {
        s.user_style.sample_messages.insert(0, clean.clone());
        s.user_style.sample_messages.truncate(20);
        let avg_len: f32 = s
            .user_style
            .sample_messages
            .iter()
            .map(|m| m.len() as f32)
            .sum::<f32>()
            / s.user_style.sample_messages.len().max(1) as f32;
        s.user_style.prefers_short = avg_len < 120.0;
    }
    if let Some(sign) = default_signoff {
        s.user_style.default_signoff = sign.trim().to_string();
    }
    save_voice_store(&state.data_dir, &s)?;
    Ok(s.user_style)
}

#[tauri::command]
pub fn voice_draft_reply(
    state: State<'_, Arc<AppState>>,
    recipient_kind: String,
    incoming_message: String,
    intent: String,
) -> Result<String, String> {
    let s = load_voice_store(&state.data_dir);
    let rk = recipient_kind.trim().to_lowercase();
    let base = intent.trim();
    let draft = match rk.as_str() {
        "formal" | "coworker" | "boss" | "teacher" => {
            let sign = if s.user_style.default_signoff.is_empty() {
                "Best,\nIzumi".to_string()
            } else {
                s.user_style.default_signoff.clone()
            };
            format!("Hi,\n\nThanks for reaching out about \"{}\". {}\n\n{}", incoming_message.trim(), base, sign)
        }
        "crush" | "partner" | "close_friend" => {
            if s.user_style.prefers_short {
                format!("hey! {} — also lmk whenever you're free", base.to_lowercase())
            } else {
                format!("hey! just saw your message. {} hope your day's going okay too.", base.to_lowercase())
            }
        }
        _ => {
            if s.user_style.prefers_short {
                format!("yo, {}", base.to_lowercase())
            } else {
                format!("Hey! Got your message — {}. Talk soon.", base)
            }
        }
    };
    Ok(draft)
}
