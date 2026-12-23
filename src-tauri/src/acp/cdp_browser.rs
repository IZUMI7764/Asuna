//! 2.8 / 4.5 Chrome DevTools Protocol (CDP) browser DOM automation for Brave/Chrome/Edge.
//! Connects to `http://127.0.0.1:9222` when available to automate Instagram, WhatsApp,
//! Messenger, and Telegram via real DOM selectors instead of fragile OCR pixel ratios.
//! Falls back cleanly if no CDP debugging port is active.

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub const CDP_PORT: u16 = 9222;
pub const CDP_BASE: &str = "http://127.0.0.1:9222";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CdpTab {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(rename = "webSocketDebuggerUrl")]
    pub ws_url: Option<String>,
    #[serde(rename = "type")]
    pub tab_type: Option<String>,
}

pub fn platform_url(platform: &str) -> Option<(&'static str, &'static str)> {
    match platform.trim().to_lowercase().as_str() {
        "instagram" | "insta" | "ig" => {
            Some(("instagram.com", "https://www.instagram.com/direct/inbox/"))
        }
        "whatsapp" | "wa" => Some(("web.whatsapp.com", "https://web.whatsapp.com/")),
        "messenger" | "fb" | "facebook" => {
            Some(("messenger.com", "https://www.messenger.com/t/"))
        }
        "telegram" | "tg" => Some(("web.telegram.org", "https://web.telegram.org/k/")),
        _ => None,
    }
}

pub async fn cdp_available() -> bool {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_millis(600))
        .build()
    else {
        return false;
    };
    client
        .get(format!("{CDP_BASE}/json/version"))
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

pub async fn cdp_list_tabs() -> Result<Vec<CdpTab>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(format!("{CDP_BASE}/json/list"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("CDP HTTP {}", resp.status()));
    }
    resp.json::<Vec<CdpTab>>().await.map_err(|e| e.to_string())
}

fn parse_ws_host_path(ws_url: &str) -> Result<(String, String), String> {
    let rest = ws_url
        .strip_prefix("ws://")
        .ok_or_else(|| "Only ws:// loopback CDP URLs supported".to_string())?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    Ok((host_port.to_string(), path.to_string()))
}

fn build_ws_client_frame(payload: &[u8]) -> Vec<u8> {
    let mask = [0x37u8, 0xFA, 0x21, 0x3D];
    let mut frame = Vec::with_capacity(payload.len() + 14);
    frame.push(0x81); // FIN + text frame
    let len = payload.len();
    if len <= 125 {
        frame.push(0x80 | (len as u8));
    } else if len <= 65535 {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    for (i, b) in payload.iter().enumerate() {
        frame.push(b ^ mask[i % 4]);
    }
    frame
}

async fn read_ws_text_frame(stream: &mut TcpStream) -> Result<String, String> {
    let mut hdr = [0u8; 2];
    stream
        .read_exact(&mut hdr)
        .await
        .map_err(|e| e.to_string())?;
    let masked = (hdr[1] & 0x80) != 0;
    let mut len = (hdr[1] & 0x7F) as u64;
    if len == 126 {
        let mut ext = [0u8; 2];
        stream
            .read_exact(&mut ext)
            .await
            .map_err(|e| e.to_string())?;
        len = u16::from_be_bytes(ext) as u64;
    } else if len == 127 {
        let mut ext = [0u8; 8];
        stream
            .read_exact(&mut ext)
            .await
            .map_err(|e| e.to_string())?;
        len = u64::from_be_bytes(ext);
    }
    let mask = if masked {
        let mut m = [0u8; 4];
        stream.read_exact(&mut m).await.map_err(|e| e.to_string())?;
        Some(m)
    } else {
        None
    };
    if len > 4 * 1024 * 1024 {
        return Err("CDP frame too large".into());
    }
    let mut buf = vec![0u8; len as usize];
    stream
        .read_exact(&mut buf)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(m) = mask {
        for (i, b) in buf.iter_mut().enumerate() {
            *b ^= m[i % 4];
        }
    }
    String::from_utf8(buf).map_err(|e| e.to_string())
}

/// Evaluate a JavaScript expression inside a CDP target tab and return its JSON result.
pub async fn cdp_eval_on_tab(ws_url: &str, expression: &str) -> Result<serde_json::Value, String> {
    let (host_port, path) = parse_ws_host_path(ws_url)?;
    let mut stream = tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(&host_port))
        .await
        .map_err(|_| "CDP connect timeout".to_string())?
        .map_err(|e| e.to_string())?;

    let mut hasher = Sha256::new();
    hasher.update(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos().to_le_bytes());
    let ws_key = base64::engine::general_purpose::STANDARD.encode(&hasher.finalize()[..16]);

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {ws_key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

    // Read HTTP 101 response headers
    let mut resp_buf = vec![0u8; 4096];
    let mut filled = 0usize;
    loop {
        let n = stream
            .read(&mut resp_buf[filled..])
            .await
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("CDP closed during handshake".into());
        }
        filled += n;
        if let Some(pos) = resp_buf[..filled].windows(4).position(|w| w == b"\r\n\r\n") {
            let hdr_str = String::from_utf8_lossy(&resp_buf[..pos]);
            if !hdr_str.contains("101") {
                return Err(format!("CDP handshake failed: {hdr_str}"));
            }
            break;
        }
        if filled >= resp_buf.len() {
            return Err("CDP handshake headers too large".into());
        }
    }

    let msg = serde_json::json!({
        "id": 1,
        "method": "Runtime.evaluate",
        "params": {
            "expression": expression,
            "returnByValue": true,
            "awaitPromise": true
        }
    });
    let frame = build_ws_client_frame(msg.to_string().as_bytes());
    stream
        .write_all(&frame)
        .await
        .map_err(|e| e.to_string())?;

    for _ in 0..8 {
        let text = tokio::time::timeout(Duration::from_secs(6), read_ws_text_frame(&mut stream))
            .await
            .map_err(|_| "CDP eval timeout".to_string())??;
        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&text) {
            if parsed["id"].as_u64() == Some(1) {
                return Ok(parsed["result"]["result"]["value"].clone());
            }
        }
    }
    Err("No matching CDP response received".into())
}

/// Attempt to send a DM directly via CDP DOM automation.
/// Returns `Ok(json)` if CDP handled and verified the send, or `Err(reason)` to fall back to OCR.
pub async fn try_cdp_send_dm(
    platform: &str,
    recipient: &str,
    message: &str,
) -> Result<serde_json::Value, String> {
    let (domain, _default_url) =
        platform_url(platform).ok_or_else(|| format!("Unsupported CDP platform: {platform}"))?;
    if !cdp_available().await {
        return Err("CDP port 9222 not active".into());
    }
    let tabs = cdp_list_tabs().await?;
    let tab = tabs
        .into_iter()
        .find(|t| {
            t.tab_type.as_deref() == Some("page")
                && t.url.to_lowercase().contains(domain)
                && t.ws_url.is_some()
        })
        .ok_or_else(|| format!("No open CDP tab found for {domain}"))?;
    let ws_url = tab.ws_url.unwrap();

    let rec_json = serde_json::to_string(recipient).map_err(|e| e.to_string())?;
    let msg_json = serde_json::to_string(message).map_err(|e| e.to_string())?;

    let js = format!(
        r#"(async () => {{
  const rec = {rec_json}.trim().toLowerCase();
  const msg = {msg_json};
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  if (rec) {{
    const candidates = Array.from(document.querySelectorAll('a, div[role="button"], div[role="listitem"], span'));
    const match = candidates.find(el => el.innerText && el.innerText.trim().toLowerCase().includes(rec) && el.getBoundingClientRect().height > 12);
    if (match) {{
      match.click();
      await sleep(700);
    }}
  }}
  const box = document.querySelector('div[contenteditable="true"][role="textbox"], div[contenteditable="true"], textarea');
  if (!box) return {{ ok: false, error: 'Message input box not found in DOM' }};
  box.focus();
  await sleep(120);
  document.execCommand('insertText', false, msg);
  box.dispatchEvent(new InputEvent('input', {{ bubbles: true, data: msg, inputType: 'insertText' }}));
  await sleep(150);
  box.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true }}));
  box.dispatchEvent(new KeyboardEvent('keypress', {{ key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true }}));
  box.dispatchEvent(new KeyboardEvent('keyup', {{ key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true }}));
  await sleep(600);
  const verified = document.body.innerText.includes(msg);
  return {{ ok: verified, method: 'cdp-dom', verified }};
}})()"#
    );

    let val = cdp_eval_on_tab(&ws_url, &js).await?;
    if val["ok"].as_bool() == Some(true) {
        Ok(val)
    } else {
        Err(val["error"]
            .as_str()
            .unwrap_or("CDP DOM send not verified")
            .to_string())
    }
}

/// 4.5b Read recent chat messages directly from DOM via CDP for auto-reply monitoring.
pub async fn try_cdp_check_dm(platform: &str) -> Result<serde_json::Value, String> {
    let (domain, _) =
        platform_url(platform).ok_or_else(|| format!("Unsupported CDP platform: {platform}"))?;
    if !cdp_available().await {
        return Err("CDP port 9222 not active".into());
    }
    let tabs = cdp_list_tabs().await?;
    let tab = tabs
        .into_iter()
        .find(|t| {
            t.tab_type.as_deref() == Some("page")
                && t.url.to_lowercase().contains(domain)
                && t.ws_url.is_some()
        })
        .ok_or_else(|| format!("No open CDP tab found for {domain}"))?;
    let ws_url = tab.ws_url.unwrap();

    let js = r#"(() => {
  const title = document.title || '';
  const nodes = Array.from(document.querySelectorAll('div[dir="auto"], span[dir="auto"], p'));
  const lines = nodes
    .map(n => (n.innerText || '').trim())
    .filter(t => t.length > 0 && t.length < 280)
    .slice(-40);
  return { ok: true, method: 'cdp-dom', windowTitle: title, chatLines: lines, sidebarLines: [] };
})()"#;
    let val = cdp_eval_on_tab(&ws_url, js).await?;
    if val["ok"].as_bool() == Some(true) {
        Ok(val)
    } else {
        Err("CDP DOM check-dm failed".into())
    }
}

/// 4.5b React to the latest message via CDP DOM hover/button lookup.
pub async fn try_cdp_react_dm(
    platform: &str,
    recipient: &str,
    reaction: &str,
) -> Result<serde_json::Value, String> {
    let (domain, _) =
        platform_url(platform).ok_or_else(|| format!("Unsupported CDP platform: {platform}"))?;
    if !cdp_available().await {
        return Err("CDP port 9222 not active".into());
    }
    let tabs = cdp_list_tabs().await?;
    let tab = tabs
        .into_iter()
        .find(|t| {
            t.tab_type.as_deref() == Some("page")
                && t.url.to_lowercase().contains(domain)
                && t.ws_url.is_some()
        })
        .ok_or_else(|| format!("No open CDP tab found for {domain}"))?;
    let ws_url = tab.ws_url.unwrap();
    let rec_json = serde_json::to_string(recipient).map_err(|e| e.to_string())?;
    let react_json = serde_json::to_string(reaction).map_err(|e| e.to_string())?;

    let js = format!(
        r#"(async () => {{
  const rec = {rec_json}.trim().toLowerCase();
  const reaction = {react_json}.trim().toLowerCase();
  const emojiMap = {{
    heart: '❤️', love: '❤️', like: '👍', thumb: '👍',
    laugh: '😂', haha: '😂', wow: '😮', sad: '😢', cry: '😢', angry: '😡'
  }};
  const targetEmoji = emojiMap[reaction] || {react_json}.trim() || '❤️';
  const isHeart = (reaction === 'heart' || reaction === 'love' || targetEmoji === '❤️');
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  if (rec) {{
    const match = Array.from(document.querySelectorAll('a, div[role="button"], span'))
      .find(el => el.innerText && el.innerText.trim().toLowerCase().includes(rec));
    if (match) {{ match.click(); await sleep(500); }}
  }}
  const msgs = Array.from(document.querySelectorAll('div[dir="auto"], div[role="row"]'));
  const last = msgs[msgs.length - 1];
  if (!last) return {{ ok: false, error: 'No message element found in DOM' }};
  // Hover message to reveal reaction picker button
  last.dispatchEvent(new MouseEvent('mouseenter', {{ bubbles: true }}));
  last.dispatchEvent(new MouseEvent('mouseover', {{ bubbles: true }}));
  await sleep(300);
  const reactBtn = document.querySelector('[aria-label*="React" i], [aria-label*="Add reaction" i], [aria-label*="reaction" i]');
  if (reactBtn) {{
    reactBtn.click();
    await sleep(300);
    const emojiEl = Array.from(document.querySelectorAll('button, div[role="button"], span'))
      .find(el => (el.innerText || '').trim() === targetEmoji || (el.getAttribute('aria-label') || '').includes(targetEmoji));
    if (emojiEl) {{
      emojiEl.click();
      return {{ ok: true, method: 'cdp-dom-picker', status: 'reacted', emoji: targetEmoji }};
    }}
  }}
  if (isHeart) {{
    last.dispatchEvent(new MouseEvent('dblclick', {{ bubbles: true }}));
    return {{ ok: true, method: 'cdp-dom-dblclick', status: 'reacted', emoji: '❤️' }};
  }}
  return {{ ok: false, error: 'Reaction picker not found for requested emoji: ' + targetEmoji }};
}})()"#
    );
    let val = cdp_eval_on_tab(&ws_url, &js).await?;
    if val["ok"].as_bool() == Some(true) {
        Ok(val)
    } else {
        Err(val["error"].as_str().unwrap_or("CDP react-dm failed").to_string())
    }
}

/// Launch Brave/Chrome/Edge with remote debugging enabled on port 9222 and a dedicated user-data-dir
/// (required by modern Chromium versions for CDP remote debugging).
#[cfg(windows)]
pub fn launch_browser_with_cdp(url: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let profile_dir = std::env::var("LOCALAPPDATA")
        .map(|base| std::path::PathBuf::from(base).join("Asuna").join("cdp-profile"))
        .map_err(|_| "LOCALAPPDATA not set".to_string())?;
    let _ = std::fs::create_dir_all(&profile_dir);
    let user_data_arg = format!("--user-data-dir={}", profile_dir.to_string_lossy());
    let candidates = [
        r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    ];
    for bin in candidates {
        if std::path::Path::new(bin).exists() {
            std::process::Command::new(bin)
                .args([
                    &format!("--remote-debugging-port={CDP_PORT}"),
                    &user_data_arg,
                    url,
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| e.to_string())?;
            return Ok(());
        }
    }
    Err("No Chromium browser (Brave/Chrome/Edge) found".into())
}

#[tauri::command]
pub async fn cdp_get_status() -> Result<bool, String> {
    Ok(cdp_available().await)
}

#[tauri::command]
pub async fn cdp_launch_browser(url: Option<String>) -> Result<bool, String> {
    #[cfg(windows)]
    {
        let target_url = url
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "https://www.instagram.com/direct/inbox/".to_string());
        launch_browser_with_cdp(&target_url)?;
        Ok(true)
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("CDP browser launch is only supported on Windows.".into())
    }
}
