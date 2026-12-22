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

/// 100% free anonymous Hugging Face Space (FLUX.1-schnell, 4-step fast inference, zero downloads/VRAM).
async fn try_hf_flux_schnell(
    client: &reqwest::Client,
    prompt: &str,
) -> Result<(Vec<u8>, String), String> {
    let base = "https://black-forest-labs-flux-1-schnell.hf.space";
    let call_url = format!("{base}/gradio_api/call/infer");
    let submit = client
        .post(&call_url)
        .json(&serde_json::json!({
            "data": [prompt, 0, true, 512, 512, 4]
        }))
        .send()
        .await
        .map_err(|e| format!("HF FLUX submit failed: {e}"))?;

    if !submit.status().is_success() {
        return Err(format!("HF FLUX returned HTTP {}", submit.status()));
    }
    let submit_json: serde_json::Value = submit
        .json()
        .await
        .map_err(|e| format!("HF FLUX invalid submit response: {e}"))?;
    let event_id = submit_json["event_id"]
        .as_str()
        .ok_or_else(|| "HF FLUX missing event_id".to_string())?;

    let stream_url = format!("{call_url}/{event_id}");
    let stream_resp = client
        .get(&stream_url)
        .timeout(std::time::Duration::from_secs(45))
        .send()
        .await
        .map_err(|e| format!("HF FLUX result failed: {e}"))?;
    if !stream_resp.status().is_success() {
        return Err(format!("HF FLUX stream returned HTTP {}", stream_resp.status()));
    }
    let body = stream_resp
        .text()
        .await
        .map_err(|e| format!("HF FLUX stream read failed: {e}"))?;

    let mut img_url: Option<String> = None;
    let mut saw_error = false;
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed == "event: error" {
            saw_error = true;
        } else if let Some(json_str) = trimmed.strip_prefix("data:") {
            if saw_error {
                return Err(format!("HF FLUX error: {}", json_str.trim()));
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str.trim()) {
                if let Some(u) = val[0]["url"].as_str() {
                    img_url = Some(u.to_string());
                    break;
                }
                if let Some(path) = val[0]["path"].as_str() {
                    img_url = Some(format!("{base}/gradio_api/file={path}"));
                    break;
                }
            }
        }
    }

    let final_url = img_url.ok_or_else(|| "HF FLUX completed without image URL".to_string())?;
    let img_resp = client
        .get(&final_url)
        .send()
        .await
        .map_err(|e| format!("HF FLUX image download failed: {e}"))?;
    if !img_resp.status().is_success() {
        return Err(format!("HF FLUX image HTTP {}", img_resp.status()));
    }
    let content_type = img_resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/webp")
        .split(';')
        .next()
        .unwrap_or("image/webp")
        .trim()
        .to_string();
    let bytes = img_resp
        .bytes()
        .await
        .map_err(|e| format!("HF FLUX image read failed: {e}"))?
        .to_vec();
    if bytes.is_empty() {
        return Err("HF FLUX returned empty image".into());
    }
    Ok((bytes, content_type))
}

/// Trim verbose prompts so Pollinations' free tier accepts them cleanly (no `model=` param).
fn shorten_prompt(prompt: &str, max_chars: usize) -> String {
    let cleaned = prompt
        .split(',')
        .map(str::trim)
        .filter(|seg| {
            let l = seg.to_lowercase();
            !l.is_empty() && !l.starts_with("not ") && !l.starts_with("no ")
        })
        .collect::<Vec<_>>()
        .join(", ");
    let base = if cleaned.is_empty() {
        prompt.trim()
    } else {
        cleaned.as_str()
    };
    base.chars().take(max_chars).collect::<String>().trim().to_string()
}

async fn fetch_pollinations_once(
    client: &reqwest::Client,
    prompt: &str,
) -> Result<(Vec<u8>, String), String> {
    let encoded = percent_encoding::utf8_percent_encode(prompt, percent_encoding::NON_ALPHANUMERIC)
        .to_string();
    let url = format!(
        "https://image.pollinations.ai/prompt/{encoded}?width=512&height=512&nologo=true"
    );
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Pollinations request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Pollinations returned HTTP {}", resp.status()));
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
        .map_err(|e| format!("Pollinations read failed: {e}"))?
        .to_vec();
    if bytes.is_empty() {
        return Err("Pollinations returned empty image".into());
    }
    Ok((bytes, content_type))
}

async fn try_pollinations(client: &reqwest::Client, prompt: &str) -> Result<(Vec<u8>, String), String> {
    let short = shorten_prompt(prompt, 160);
    match fetch_pollinations_once(client, &short).await {
        Ok(res) => Ok(res),
        Err(_) => {
            // Retry with a very concise prompt (free tier often accepts shorter prompts immediately)
            let ultra_short = shorten_prompt(prompt, 80);
            fetch_pollinations_once(client, &ultra_short).await
        }
    }
}

/// Pick the fastest active AI Horde model (preferring anime-friendly models like MeinaMix).
async fn pick_fast_horde_models(client: &reqwest::Client) -> Vec<String> {
    if let Ok(resp) = client
        .get("https://stablehorde.net/api/v2/status/models?type=image")
        .header("User-Agent", "Asuna-Desktop/2.0")
        .send()
        .await
    {
        if let Ok(models) = resp.json::<Vec<serde_json::Value>>().await {
            let mut active: Vec<(i64, String)> = models
                .into_iter()
                .filter_map(|m| {
                    let count = m["count"].as_i64().unwrap_or(0);
                    let eta = m["eta"].as_i64().unwrap_or(9999);
                    let name = m["name"].as_str()?.to_string();
                    if count >= 1 && eta < 600 {
                        // Slightly prefer anime models when ETAs are close
                        let bonus = if name.to_lowercase().contains("meina")
                            || name.to_lowercase().contains("anima")
                        {
                            -20
                        } else {
                            0
                        };
                        Some((eta + bonus, name))
                    } else {
                        None
                    }
                })
                .collect();
            active.sort_by_key(|(score, _)| *score);
            let picked: Vec<String> = active.into_iter().take(2).map(|(_, n)| n).collect();
            if !picked.is_empty() {
                return picked;
            }
        }
    }
    vec!["MeinaMix".to_string(), "majicMIX realistic".to_string()]
}

/// Free community-powered Stable Diffusion fallback via AI Horde (anonymous public key `0000000000`).
async fn try_ai_horde(client: &reqwest::Client, prompt: &str) -> Result<(Vec<u8>, String), String> {
    let models = pick_fast_horde_models(client).await;
    let concise = shorten_prompt(prompt, 240);
    let submit = client
        .post("https://stablehorde.net/api/v2/generate/async")
        .header("apikey", "0000000000")
        .header("Client-Agent", "Asuna-Desktop:2.0:https://github.com/IZUMI7764/Asuna")
        .json(&serde_json::json!({
            "prompt": concise,
            "models": models,
            "params": {
                "width": 512,
                "height": 512,
                "steps": 18,
                "n": 1
            },
            "nsfw": false,
            "censor_nsfw": true,
            "r2": true
        }))
        .send()
        .await
        .map_err(|e| format!("AI Horde submit failed: {e}"))?;

    if !submit.status().is_success() {
        return Err(format!("AI Horde returned HTTP {}", submit.status()));
    }
    let submit_json: serde_json::Value = submit
        .json()
        .await
        .map_err(|e| format!("AI Horde invalid response: {e}"))?;
    let job_id = submit_json["id"]
        .as_str()
        .ok_or_else(|| "AI Horde did not return a job id".to_string())?;

    let status_url = format!("https://stablehorde.net/api/v2/generate/status/{job_id}");
    // Poll up to ~150s so free community workers finish reliably
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        let st_resp = match client
            .get(&status_url)
            .header("Client-Agent", "Asuna-Desktop:2.0:https://github.com/IZUMI7764/Asuna")
            .send()
            .await
        {
            Ok(r) => r,
            Err(_) => continue,
        };
        let st_json: serde_json::Value = match st_resp.json().await {
            Ok(v) => v,
            Err(_) => continue,
        };
        if st_json["done"].as_bool().unwrap_or(false) {
            if let Some(img_val) = st_json["generations"][0]["img"].as_str() {
                if img_val.starts_with("http") {
                    let img_resp = client
                        .get(img_val)
                        .send()
                        .await
                        .map_err(|e| format!("AI Horde image fetch failed: {e}"))?;
                    let ct = img_resp
                        .headers()
                        .get(reqwest::header::CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("image/webp")
                        .split(';')
                        .next()
                        .unwrap_or("image/webp")
                        .trim()
                        .to_string();
                    let bytes = img_resp
                        .bytes()
                        .await
                        .map_err(|e| format!("AI Horde image read failed: {e}"))?
                        .to_vec();
                    if !bytes.is_empty() {
                        return Ok((bytes, ct));
                    }
                } else if let Ok(bytes) = STANDARD.decode(img_val.trim()) {
                    if !bytes.is_empty() {
                        return Ok((bytes, "image/webp".to_string()));
                    }
                }
            }
            return Err("AI Horde finished without an image".into());
        }
    }
    Err("AI Horde timed out waiting for free community worker".into())
}

/// Generate an image from a text prompt using 100% free providers (no API key / no payment):
/// 1) Pollinations.ai free tier (shortened prompt + retry)
/// 2) AI Horde anonymous free Stable Diffusion targeting the fastest online model
#[tauri::command]
pub async fn media_generate_image(
    state: State<'_, Arc<AppState>>,
    prompt: String,
) -> Result<serde_json::Value, String> {
    let clean = prompt.trim();
    if clean.is_empty() {
        return Err("Image prompt cannot be empty.".into());
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(45))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/120 Safari/537.36")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let (bytes, content_type, provider) = match try_hf_flux_schnell(&client, clean).await {
        Ok((b, ct)) => (b, ct, "hf-flux-schnell"),
        Err(hf_err) => {
            eprintln!("[media_generate_image] HF FLUX failed ({hf_err}), trying Pollinations...");
            match try_pollinations(&client, clean).await {
                Ok((b, ct)) => (b, ct, "pollinations"),
                Err(poll_err) => {
                    eprintln!("[media_generate_image] Pollinations failed ({poll_err}), falling back to AI Horde...");
                    let (b, ct) = try_ai_horde(&client, clean).await.map_err(|horde_err| {
                        format!(
                            "Free generators unavailable right now ({hf_err}; {poll_err}; {horde_err})"
                        )
                    })?;
                    (b, ct, "ai-horde")
                }
            }
        }
    };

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
        "provider": provider,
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
- Generate an image when asked to draw/create/imagine something: `[gen_image: short 8-16 word visual prompt]`\n\
- Send an inline image URL: `[image: https://...]`\n\
- Send an inline video URL: `[video: https://...]`\n\
- Send an inline GIF URL: `[gif: https://...]`\n\
- Send a cute reaction sticker: `[sticker: happy]` (options: happy, blush, smirk, wave, sleepy, love, hype, bonk, pat, cry, angry, gg, tea, star)\n\
- Use expressive emojis naturally like a real person."
}
