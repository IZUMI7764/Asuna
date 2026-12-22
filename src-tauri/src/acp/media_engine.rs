use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use tauri::State;

use crate::AppState;

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn uploads_dir(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("uploads")
}

/// Generate an image from a text prompt using Pollinations.ai (no API key required),
/// save it locally into `<data_dir>/uploads/`, and return a `data:image/jpeg;base64,...` URI
/// so it renders directly inside chat without opening a new window or hitting CSP limits.
#[tauri::command]
pub async fn media_generate_image(
    state: State<'_, Arc<AppState>>,
    prompt: String,
) -> Result<serde_json::Value, String> {
    let clean = prompt.trim();
    if clean.is_empty() {
        return Err("Image prompt cannot be empty.".into());
    }

    let encoded = percent_encoding::utf8_percent_encode(clean, percent_encoding::NON_ALPHANUMERIC)
        .to_string();
    let url = format!(
        "https://image.pollinations.ai/prompt/{encoded}?nologo=true&width=768&height=768"
    );

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(45))
        .user_agent("Asuna-Desktop/2.0")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Image generation request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Image generator returned HTTP {}", resp.status()));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .split(';')
        .next()
        .unwrap_or("image/jpeg")
        .trim()
        .to_string();

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading generated image: {e}"))?;
    if bytes.is_empty() {
        return Err("Image generator returned empty data.".into());
    }

    let ext = if content_type.contains("png") {
        "png"
    } else if content_type.contains("webp") {
        "webp"
    } else {
        "jpg"
    };
    let dir = uploads_dir(&state.data_dir);
    let _ = std::fs::create_dir_all(&dir);
    let filename = format!("gen_{}.{ext}", now_millis());
    let file_path = dir.join(&filename);
    let _ = std::fs::write(&file_path, &bytes);

    let data_uri = format!("data:{content_type};base64,{}", STANDARD.encode(&bytes));
    Ok(serde_json::json!({
        "prompt": clean,
        "path": file_path.to_string_lossy(),
        "filename": filename,
        "data_uri": data_uri,
    }))
}

/// Fetch an external image or GIF via Rust reqwest and return a `data:<mime>;base64,...` URI
/// so inline chat media renders reliably regardless of WebView CSP or hotlink restrictions.
#[tauri::command]
pub async fn media_proxy_url(url: String) -> Result<String, String> {
    let clean = url.trim();
    if !(clean.starts_with("http://") || clean.starts_with("https://")) {
        return Err("Only http/https URLs can be proxied.".into());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/120 Safari/537.36")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(clean)
        .send()
        .await
        .map_err(|e| format!("Failed fetching media: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Media host returned HTTP {}", resp.status()));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .split(';')
        .next()
        .unwrap_or("image/jpeg")
        .trim()
        .to_string();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading media bytes: {e}"))?;
    if bytes.is_empty() {
        return Err("Media response was empty.".into());
    }
    Ok(format!("data:{content_type};base64,{}", STANDARD.encode(&bytes)))
}

pub fn format_media_capabilities_prompt() -> &'static str {
    "## Inline Rich Chat Media (Inside Chat Bubbles)\n\
You can send rich media right inside chat without opening any new window:\n\
- Generate an image when asked to draw/create/imagine something: `[gen_image: detailed visual prompt]`\n\
- Send an inline image URL: `[image: https://...]`\n\
- Send an inline video URL: `[video: https://...]`\n\
- Send an inline GIF URL: `[gif: https://...]`\n\
- Send a cute reaction sticker: `[sticker: happy]` (options: happy, blush, smirk, wave, sleepy, love, hype, bonk, pat, cry, angry, gg, tea, star)\n\
- Use expressive emojis naturally like a real person."
}
