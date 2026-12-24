//! 2.8 / 4.5 Chrome DevTools Protocol (CDP) browser DOM automation for Brave/Chrome/Edge.
//! Connects to `http://127.0.0.1:9222` when available to automate Instagram, WhatsApp,
//! Messenger, and Telegram via real DOM selectors instead of fragile OCR pixel ratios.
//! Falls back cleanly if no CDP debugging port is active.

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Mutex;

pub const CDP_PORT: u16 = 9222;
pub const CDP_BASE: &str = "http://127.0.0.1:9222";
const CDP_PROBE_TIMEOUT_MS: u64 = 150;
const CDP_HTTP_TIMEOUT_MS: u64 = 500;
const LOGIN_HINT: &str = "Sign in once in the Asuna CDP browser profile (%LOCALAPPDATA%\\Asuna\\cdp-profile)";

/// Fast non-retrying IPv4 loopback TCP check (avoids Windows IPv6 `localhost` delays).
pub fn cdp_port_alive(port: u16, timeout_ms: u64) -> bool {
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms)).is_ok()
}

fn cdp_inactive_json(t0: Instant) -> serde_json::Value {
    serde_json::json!({
        "ok": false,
        "portActive": false,
        "engine": "native-rust",
        "elapsedMs": t0.elapsed().as_millis(),
        "error": "CDP port 9222 not active",
        "hint": "ensure-cdp-browser"
    })
}

fn cdp_profile_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("Asuna").join("cdp-profile")
}

fn looks_like_login_url(url: &str) -> bool {
    let u = url.to_lowercase();
    u.contains("/accounts/login")
        || u.contains("/login")
        || u.contains("/signin")
        || u.contains("accounts.google.com/v3/signin")
}

fn attach_login_status(val: &mut serde_json::Value, url: &str) {
    let needs_login = looks_like_login_url(url);
    val["needsLogin"] = serde_json::json!(needs_login);
    if needs_login {
        val["hint"] = serde_json::json!(LOGIN_HINT);
    }
}

fn extract_url_host(url: &str) -> String {
    let rest = url
        .split_once("://")
        .map(|(_, after)| after)
        .unwrap_or(url);
    rest.split(&['/', '?', '#'][..])
        .next()
        .unwrap_or("")
        .to_string()
}

struct CachedWs {
    stream: TcpStream,
    next_id: u64,
}

fn ws_pool() -> &'static Mutex<HashMap<String, Arc<Mutex<CachedWs>>>> {
    static POOL: OnceLock<Mutex<HashMap<String, Arc<Mutex<CachedWs>>>>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(HashMap::new()))
}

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
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return false;
    }
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_millis(CDP_HTTP_TIMEOUT_MS))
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
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Err("CDP port 9222 not active".into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(CDP_HTTP_TIMEOUT_MS))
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

fn build_ws_frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mask = [0x37u8, 0xFA, 0x21, 0x3D];
    let mut frame = Vec::with_capacity(payload.len() + 14);
    frame.push(0x80 | (opcode & 0x0F));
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

fn build_ws_client_frame(payload: &[u8]) -> Vec<u8> {
    build_ws_frame(0x01, payload)
}

async fn read_ws_frame(stream: &mut TcpStream) -> Result<(u8, Vec<u8>), String> {
    let mut hdr = [0u8; 2];
    stream
        .read_exact(&mut hdr)
        .await
        .map_err(|e| e.to_string())?;
    let opcode = hdr[0] & 0x0F;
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
    Ok((opcode, buf))
}

async fn connect_ws(ws_url: &str) -> Result<TcpStream, String> {
    let (host_port, path) = parse_ws_host_path(ws_url)?;
    let mut stream = tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(&host_port))
        .await
        .map_err(|_| "CDP connect timeout".to_string())?
        .map_err(|e| e.to_string())?;
    let _ = stream.set_nodelay(true);

    let mut hasher = Sha256::new();
    hasher.update(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            .to_le_bytes(),
    );
    let ws_key = base64::engine::general_purpose::STANDARD.encode(&hasher.finalize()[..16]);

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {ws_key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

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
    Ok(stream)
}

/// 7.1 Send any CDP command over a cached WebSocket session (per-tab lock, auto-reconnects once on drop for non-mutating commands).
pub async fn cdp_send_cmd(
    ws_url: &str,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let allow_retry = !method.starts_with("Input.");
    let max_attempts = if allow_retry { 2 } else { 1 };
    for attempt in 0..max_attempts {
        // Grab or create the per-tab Arc<Mutex<CachedWs>>, releasing the global map lock immediately
        let existing = {
            let pool = ws_pool().lock().await;
            pool.get(ws_url).cloned()
        };
        let ws_arc = match existing {
            Some(arc) => arc,
            None => {
                let stream = connect_ws(ws_url).await?;
                let created = Arc::new(Mutex::new(CachedWs { stream, next_id: 1 }));
                let mut pool = ws_pool().lock().await;
                pool.entry(ws_url.to_string())
                    .or_insert_with(|| created.clone())
                    .clone()
            }
        };

        let io_res: Result<serde_json::Value, String> = {
            let mut entry = ws_arc.lock().await;
            let req_id = entry.next_id;
            entry.next_id = entry.next_id.wrapping_add(1).max(1);
            let msg = serde_json::json!({
                "id": req_id,
                "method": method,
                "params": params,
            });
            let frame = build_ws_client_frame(msg.to_string().as_bytes());
            async {
                entry
                    .stream
                    .write_all(&frame)
                    .await
                    .map_err(|e| e.to_string())?;
                for _ in 0..24 {
                    let (opcode, data) =
                        tokio::time::timeout(Duration::from_secs(6), read_ws_frame(&mut entry.stream))
                            .await
                            .map_err(|_| "CDP command timeout".to_string())??;
                    if opcode == 0x09 {
                        // Ping -> Pong heartbeat reply
                        let pong = build_ws_frame(0x0A, &data);
                        let _ = entry.stream.write_all(&pong).await;
                        continue;
                    }
                    if opcode == 0x08 {
                        return Err("CDP WebSocket closed".into());
                    }
                    if opcode == 0x01 {
                        if let Ok(text) = String::from_utf8(data) {
                            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&text) {
                                if parsed["id"].as_u64() == Some(req_id) {
                                    if let Some(err) = parsed.get("error") {
                                        return Err(err["message"].as_str().unwrap_or("CDP error").to_string());
                                    }
                                    return Ok(parsed["result"].clone());
                                }
                            }
                        }
                    }
                }
                Err("No matching CDP response received".into())
            }
            .await
        };

        match io_res {
            Ok(v) => return Ok(v),
            Err(e) => {
                let mut pool = ws_pool().lock().await;
                if pool
                    .get(ws_url)
                    .is_some_and(|cur| Arc::ptr_eq(cur, &ws_arc))
                {
                    pool.remove(ws_url);
                }
                if attempt + 1 >= max_attempts {
                    return Err(e);
                }
            }
        }
    }
    Err("CDP send failed".into())
}

/// Evaluate a JavaScript expression inside a CDP target tab and return its JSON result.
pub async fn cdp_eval_on_tab(ws_url: &str, expression: &str) -> Result<serde_json::Value, String> {
    let res = cdp_send_cmd(
        ws_url,
        "Runtime.evaluate",
        serde_json::json!({
            "expression": expression,
            "returnByValue": true,
            "awaitPromise": true
        }),
    )
    .await?;
    Ok(res["result"]["value"].clone())
}

async fn resolve_page_tab(target: &str) -> Result<(CdpTab, String), String> {
    if !cdp_available().await {
        return Err("CDP port 9222 not active".into());
    }
    let tabs = cdp_list_tabs().await?;
    let needle = target.trim().to_lowercase();
    let tab = if !needle.is_empty() {
        let domain = platform_url(&needle).map(|(d, _)| d).unwrap_or(needle.as_str());
        tabs.into_iter().find(|t| {
            t.tab_type.as_deref() == Some("page")
                && t.ws_url.is_some()
                && (t.url.to_lowercase().contains(domain) || t.title.to_lowercase().contains(&needle))
        })
    } else {
        tabs.into_iter()
            .find(|t| t.tab_type.as_deref() == Some("page") && t.ws_url.is_some())
    }
    .ok_or_else(|| format!("No matching CDP page tab found for '{target}'"))?;
    let ws = tab.ws_url.clone().unwrap();
    Ok((tab, ws))
}

async fn wait_for_tab_ready(
    ws_url: &str,
    wait_for_text: Option<&str>,
    wait_ready_ms: u64,
) -> (String, String) {
    let deadline = Instant::now() + Duration::from_millis(wait_ready_ms);
    let needle = wait_for_text
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let needle_json = needle
        .and_then(|s| serde_json::to_string(s).ok())
        .unwrap_or_else(|| "\"\"".to_string());
    let js = format!(
        r#"(() => {{
  const state = document.readyState || '';
  const bodyText = document.body ? document.body.innerText : '';
  const needle = {needle_json};
  const hasText = !needle || bodyText.includes(needle);
  return {{ ready: state === 'complete' && hasText, url: location.href, title: document.title || '' }};
}})()"#
    );
    let mut last_url = String::new();
    let mut last_title = String::new();
    loop {
        if let Ok(val) = cdp_eval_on_tab(ws_url, &js).await {
            if let Some(u) = val["url"].as_str() {
                last_url = u.to_string();
            }
            if let Some(t) = val["title"].as_str() {
                last_title = t.to_string();
            }
            if val["ready"].as_bool() == Some(true) || Instant::now() >= deadline {
                return (last_url, last_title);
            }
        } else if Instant::now() >= deadline {
            return (last_url, last_title);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Privacy-safe `cdp-status`: returns only `portActive`, `tabCount`, and `{ tabId, host, title, needsLogin }`.
pub async fn cdp_status_summary() -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Ok(serde_json::json!({
            "ok": true,
            "portActive": false,
            "tabCount": 0,
            "tabs": [],
            "engine": "native-rust",
            "elapsedMs": t0.elapsed().as_millis()
        }));
    }
    let tabs = cdp_list_tabs().await?;
    let page_tabs: Vec<serde_json::Value> = tabs
        .into_iter()
        .filter(|t| t.tab_type.as_deref() == Some("page"))
        .map(|t| {
            serde_json::json!({
                "tabId": t.id,
                "host": extract_url_host(&t.url),
                "title": t.title,
                "needsLogin": looks_like_login_url(&t.url)
            })
        })
        .collect();
    Ok(serde_json::json!({
        "ok": true,
        "portActive": true,
        "tabCount": page_tabs.len(),
        "tabs": page_tabs,
        "engine": "native-rust",
        "elapsedMs": t0.elapsed().as_millis()
    }))
}

/// Assert active CDP tab URL contains `query` (case-insensitive).
pub async fn cdp_assert_url(target: &str, query: &str) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Err("CDP port 9222 not active".into());
    }
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Err("query is required for assert-url".into());
    }
    let (tab, _) = resolve_page_tab(target).await?;
    let matched = tab.url.to_lowercase().contains(&needle);
    if matched {
        Ok(serde_json::json!({
            "ok": true,
            "engine": "native-rust",
            "method": "cdp",
            "verified": true,
            "url": tab.url,
            "elapsedMs": t0.elapsed().as_millis()
        }))
    } else {
        Err(format!("URL assertion failed: '{}' does not contain '{}'", tab.url, query))
    }
}

/// Poll CDP `document.body.innerText` until it contains `query` or `timeout_ms` expires.
pub async fn cdp_wait_text(
    target: &str,
    query: &str,
    timeout_ms: u64,
) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Err("CDP port 9222 not active".into());
    }
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Err("query is required for cdp-wait-text".into());
    }
    let (_, ws) = resolve_page_tab(target).await?;
    let deadline = t0 + Duration::from_millis(timeout_ms.clamp(150, 30_000));
    let needle_json = serde_json::to_string(&needle).map_err(|e| e.to_string())?;
    let js = format!(
        r#"(() => ((document.body ? document.body.innerText : '').toLowerCase().includes({needle_json})))()"#
    );
    loop {
        if cdp_eval_on_tab(&ws, &js).await.ok().and_then(|v| v.as_bool()) == Some(true) {
            return Ok(serde_json::json!({
                "ok": true,
                "engine": "native-rust",
                "method": "cdp-dom",
                "verified": true,
                "query": query,
                "elapsedMs": t0.elapsed().as_millis()
            }));
        }
        if Instant::now() >= deadline {
            return Err(format!("Timed out waiting for CDP text '{query}'"));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Poll CDP `Boolean(document.querySelector(selector))` until found or `timeout_ms` expires.
pub async fn cdp_wait_selector(
    target: &str,
    selector: &str,
    timeout_ms: u64,
) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Err("CDP port 9222 not active".into());
    }
    if selector.trim().is_empty() {
        return Err("selector is required for cdp-wait-selector".into());
    }
    let (_, ws) = resolve_page_tab(target).await?;
    let deadline = t0 + Duration::from_millis(timeout_ms.clamp(150, 30_000));
    let sel_json = serde_json::to_string(selector.trim()).map_err(|e| e.to_string())?;
    let js = format!(r#"(() => Boolean(document.querySelector({sel_json})))()"#);
    loop {
        if cdp_eval_on_tab(&ws, &js).await.ok().and_then(|v| v.as_bool()) == Some(true) {
            return Ok(serde_json::json!({
                "ok": true,
                "engine": "native-rust",
                "method": "cdp-dom",
                "verified": true,
                "selector": selector,
                "elapsedMs": t0.elapsed().as_millis()
            }));
        }
        if Instant::now() >= deadline {
            return Err(format!("Timed out waiting for CDP selector '{selector}'"));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// 7.2 `cdp-url`: Return active tab URL & title in ~3ms (no OCR of address bar).
pub async fn cdp_get_url(target: &str) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Ok(cdp_inactive_json(t0));
    }
    let (tab, _) = resolve_page_tab(target).await?;
    let mut out = serde_json::json!({
        "ok": true,
        "portActive": true,
        "engine": "native-rust",
        "method": "cdp",
        "tabId": tab.id,
        "title": tab.title,
        "url": tab.url,
        "elapsedMs": t0.elapsed().as_millis()
    });
    attach_login_status(&mut out, &tab.url);
    Ok(out)
}

/// 7.2 `cdp-navigate`: Navigate active tab directly via `Page.navigate` with optional ready/text wait.
pub async fn cdp_navigate(
    target: &str,
    url: &str,
    wait_for_text: Option<&str>,
    wait_ready_ms: u64,
) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Ok(cdp_inactive_json(t0));
    }
    if url.trim().is_empty() {
        return Err("url is required for cdp-navigate".into());
    }
    let (tab, ws) = resolve_page_tab(target).await?;
    let res = cdp_send_cmd(&ws, "Page.navigate", serde_json::json!({ "url": url })).await?;
    let (final_url, final_title) = if wait_ready_ms > 0 || wait_for_text.is_some_and(|s| !s.trim().is_empty()) {
        let timeout_ms = if wait_ready_ms == 0 { 5000 } else { wait_ready_ms };
        let (u, t) = wait_for_tab_ready(&ws, wait_for_text, timeout_ms).await;
        (if u.is_empty() { url.to_string() } else { u }, if t.is_empty() { tab.title } else { t })
    } else {
        (url.to_string(), tab.title)
    };
    let mut out = serde_json::json!({
        "ok": true,
        "portActive": true,
        "engine": "native-rust",
        "method": "cdp",
        "tabId": tab.id,
        "url": final_url,
        "title": final_title,
        "frameId": res["frameId"],
        "elapsedMs": t0.elapsed().as_millis()
    });
    attach_login_status(&mut out, &final_url);
    Ok(out)
}

/// 7.2 `cdp-scroll`: Scroll via `window.scrollBy` or `Input.dispatchKeyEvent(ArrowDown/Up)`.
pub async fn cdp_scroll(
    target: &str,
    amount: i64,
    repeat: u32,
    delay_ms: u64,
    use_keys: bool,
) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Ok(cdp_inactive_json(t0));
    }
    let (_, ws) = resolve_page_tab(target).await?;
    let repeats = repeat.clamp(1, 50);
    let dy = if amount == 0 { 600 } else { amount };
    for i in 0..repeats {
        if use_keys {
            let (key, code, vk) = if dy >= 0 {
                ("ArrowDown", "ArrowDown", 40)
            } else {
                ("ArrowUp", "ArrowUp", 38)
            };
            let _ = cdp_send_cmd(
                &ws,
                "Input.dispatchKeyEvent",
                serde_json::json!({
                    "type": "keyDown",
                    "key": key,
                    "code": code,
                    "windowsVirtualKeyCode": vk,
                }),
            )
            .await?;
            let _ = cdp_send_cmd(
                &ws,
                "Input.dispatchKeyEvent",
                serde_json::json!({
                    "type": "keyUp",
                    "key": key,
                    "code": code,
                    "windowsVirtualKeyCode": vk,
                }),
            )
            .await?;
        } else {
            let expr = format!("window.scrollBy(0, {dy}); ({{x: window.scrollX, y: window.scrollY}})");
            let _ = cdp_eval_on_tab(&ws, &expr).await?;
        }
        if i + 1 < repeats && delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        }
    }
    Ok(serde_json::json!({
        "ok": true,
        "engine": "native-rust",
        "method": "cdp",
        "amount": dy,
        "repeat": repeats,
        "useKeys": use_keys
    }))
}

/// 7.2 `cdp-read-dom`: Return clean visible text and interactive elements with bounding rects.
pub async fn cdp_read_dom(target: &str, limit: usize) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Ok(cdp_inactive_json(t0));
    }
    let (tab, ws) = resolve_page_tab(target).await?;
    let cap = if limit == 0 { 80 } else { limit.min(250) };
    let js = format!(
        r#"(() => {{
  const els = Array.from(document.querySelectorAll('a, button, input, textarea, select, [role="button"], [role="link"], [contenteditable="true"]'));
  const items = [];
  for (const el of els) {{
    const r = el.getBoundingClientRect();
    if (r.width < 2 || r.height < 2 || r.bottom < 0 || r.top > window.innerHeight) continue;
    const text = (el.innerText || el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.value || '').trim().slice(0, 120);
    if (!text) continue;
    items.push({{
      tag: el.tagName.toLowerCase(),
      role: el.getAttribute('role') || '',
      text,
      x: Math.round(r.left + r.width / 2),
      y: Math.round(r.top + r.height / 2),
      width: Math.round(r.width),
      height: Math.round(r.height)
    }});
    if (items.length >= {cap}) break;
  }}
  const snippet = (document.body ? document.body.innerText : '').replace(/\s+/g, ' ').trim().slice(0, 2000);
  return {{ ok: true, title: document.title, url: location.href, count: items.length, elements: items, textSnippet: snippet }};
}})()"#
    );
    let mut val = cdp_eval_on_tab(&ws, &js).await?;
    val["portActive"] = serde_json::json!(true);
    val["engine"] = serde_json::json!("native-rust");
    val["method"] = serde_json::json!("cdp-dom");
    val["tabId"] = serde_json::json!(tab.id);
    val["elapsedMs"] = serde_json::json!(t0.elapsed().as_millis());
    let cur_url = val["url"].as_str().unwrap_or(&tab.url).to_string();
    attach_login_status(&mut val, &cur_url);
    Ok(val)
}

/// 7.2 `cdp-click`: Click element by CSS selector or visible text via DOM rect + CDP mouse events.
pub async fn cdp_click(
    target: &str,
    selector: &str,
    text: &str,
) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Ok(cdp_inactive_json(t0));
    }
    if selector.trim().is_empty() && text.trim().is_empty() {
        return Err("selector or text is required for cdp-click".into());
    }
    let (_, ws) = resolve_page_tab(target).await?;
    let sel_json = serde_json::to_string(selector.trim()).map_err(|e| e.to_string())?;
    let txt_json = serde_json::to_string(&text.trim().to_lowercase()).map_err(|e| e.to_string())?;
    let js = format!(
        r#"(() => {{
  const sel = {sel_json};
  const txt = {txt_json};
  let el = null;
  if (sel) el = document.querySelector(sel);
  if (!el && txt) {{
    const all = Array.from(document.querySelectorAll('a, button, [role="button"], [role="link"], input[type="submit"], span, div'));
    el = all.find(n => {{
      const r = n.getBoundingClientRect();
      if (r.width < 2 || r.height < 2) return false;
      const t = (n.innerText || n.getAttribute('aria-label') || '').trim().toLowerCase();
      return t === txt;
    }}) || all.find(n => {{
      const r = n.getBoundingClientRect();
      if (r.width < 2 || r.height < 2) return false;
      const t = (n.innerText || n.getAttribute('aria-label') || '').trim().toLowerCase();
      return t.includes(txt);
    }});
  }}
  if (!el) return {{ ok: false, error: 'Element not found in DOM' }};
  el.scrollIntoView({{ block: 'center', inline: 'center' }});
  const r = el.getBoundingClientRect();
  return {{
    ok: true,
    x: r.left + r.width / 2,
    y: r.top + r.height / 2,
    text: (el.innerText || el.getAttribute('aria-label') || '').trim().slice(0, 80)
  }};
}})()"#
    );
    let rect = cdp_eval_on_tab(&ws, &js).await?;
    if rect["ok"].as_bool() != Some(true) {
        return Err(rect["error"].as_str().unwrap_or("cdp-click target not found").to_string());
    }
    let cx = rect["x"].as_f64().unwrap_or(0.0);
    let cy = rect["y"].as_f64().unwrap_or(0.0);
    let _ = cdp_send_cmd(
        &ws,
        "Input.dispatchMouseEvent",
        serde_json::json!({ "type": "mousePressed", "x": cx, "y": cy, "button": "left", "clickCount": 1 }),
    )
    .await?;
    let _ = cdp_send_cmd(
        &ws,
        "Input.dispatchMouseEvent",
        serde_json::json!({ "type": "mouseReleased", "x": cx, "y": cy, "button": "left", "clickCount": 1 }),
    )
    .await?;
    Ok(serde_json::json!({
        "ok": true,
        "engine": "native-rust",
        "method": "cdp-mouse",
        "clicked": rect["text"],
        "x": cx.round(),
        "y": cy.round()
    }))
}

/// 7.2 `cdp-type`: Focus optional selector + `Input.insertText` + optional Enter.
pub async fn cdp_type(
    target: &str,
    selector: &str,
    text: &str,
    press_enter: bool,
) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Ok(cdp_inactive_json(t0));
    }
    let (_, ws) = resolve_page_tab(target).await?;
    if !selector.trim().is_empty() {
        let sel_json = serde_json::to_string(selector.trim()).map_err(|e| e.to_string())?;
        let focus_js = format!(
            r#"(() => {{ const el = document.querySelector({sel_json}); if (!el) return false; el.focus(); return true; }})()"#
        );
        let ok = cdp_eval_on_tab(&ws, &focus_js).await?;
        if ok.as_bool() != Some(true) {
            return Err(format!("Selector '{selector}' not found in DOM"));
        }
    }
    if !text.is_empty() {
        let _ = cdp_send_cmd(&ws, "Input.insertText", serde_json::json!({ "text": text })).await?;
    }
    if press_enter {
        let _ = cdp_send_cmd(
            &ws,
            "Input.dispatchKeyEvent",
            serde_json::json!({ "type": "keyDown", "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13 }),
        )
        .await?;
        let _ = cdp_send_cmd(
            &ws,
            "Input.dispatchKeyEvent",
            serde_json::json!({ "type": "keyUp", "key": "Enter", "code": "Enter", "windowsVirtualKeyCode": 13 }),
        )
        .await?;
    }
    Ok(serde_json::json!({
        "ok": true,
        "engine": "native-rust",
        "method": "cdp-input",
        "typedLen": text.chars().count(),
        "enter": press_enter
    }))
}

/// 7.1 Ensure a loopback-only CDP browser is running on port 9222 using the persistent profile.
pub async fn ensure_cdp_browser(
    url: Option<&str>,
    wait_for_text: Option<&str>,
    wait_ready_ms: u64,
) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    let max_wait = if wait_ready_ms == 0 { 5000 } else { wait_ready_ms };
    let requested_url = url.map(str::trim).filter(|s| !s.is_empty());

    if cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        if let Some(nav_url) = requested_url {
            if let Ok((tab, ws)) = resolve_page_tab("").await {
                let _ = cdp_send_cmd(&ws, "Page.navigate", serde_json::json!({ "url": nav_url })).await;
                let remaining = max_wait.saturating_sub(t0.elapsed().as_millis() as u64);
                let (final_url, final_title) = wait_for_tab_ready(&ws, wait_for_text, remaining).await;
                let eff_url = if final_url.is_empty() { nav_url.to_string() } else { final_url };
                let eff_title = if final_title.is_empty() { tab.title } else { final_title };
                let mut out = serde_json::json!({
                    "ok": true,
                    "portActive": true,
                    "status": "already_running",
                    "port": CDP_PORT,
                    "tabId": tab.id,
                    "url": eff_url,
                    "title": eff_title,
                    "elapsedMs": t0.elapsed().as_millis()
                });
                attach_login_status(&mut out, &eff_url);
                return Ok(out);
            }
        }
        if let Ok((tab, _)) = resolve_page_tab("").await {
            let mut out = serde_json::json!({
                "ok": true,
                "portActive": true,
                "status": "already_running",
                "port": CDP_PORT,
                "tabId": tab.id,
                "url": tab.url,
                "title": tab.title,
                "elapsedMs": t0.elapsed().as_millis()
            });
            attach_login_status(&mut out, &tab.url);
            return Ok(out);
        }
        return Ok(serde_json::json!({
            "ok": true,
            "portActive": true,
            "status": "already_running",
            "port": CDP_PORT,
            "elapsedMs": t0.elapsed().as_millis()
        }));
    }

    #[cfg(windows)]
    {
        let start_url = requested_url.unwrap_or("https://www.instagram.com/direct/inbox/");
        launch_browser_with_cdp(start_url)?;
        let deadline = t0 + Duration::from_millis(max_wait);
        while Instant::now() < deadline {
            if cdp_port_alive(CDP_PORT, 100) {
                let remaining = deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis() as u64;
                if let Ok((tab, ws)) = resolve_page_tab("").await {
                    let (final_url, final_title) =
                        wait_for_tab_ready(&ws, wait_for_text, remaining).await;
                    let eff_url = if final_url.is_empty() { tab.url } else { final_url };
                    let eff_title = if final_title.is_empty() { tab.title } else { final_title };
                    let mut out = serde_json::json!({
                        "ok": true,
                        "portActive": true,
                        "status": "launched",
                        "port": CDP_PORT,
                        "tabId": tab.id,
                        "url": eff_url,
                        "title": eff_title,
                        "elapsedMs": t0.elapsed().as_millis()
                    });
                    attach_login_status(&mut out, &eff_url);
                    return Ok(out);
                }
                return Ok(serde_json::json!({
                    "ok": true,
                    "portActive": true,
                    "status": "launched",
                    "port": CDP_PORT,
                    "url": start_url,
                    "elapsedMs": t0.elapsed().as_millis()
                }));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Err("Launched browser but CDP port 9222 did not come online in time".into())
    }
    #[cfg(not(windows))]
    {
        let _ = (requested_url, wait_for_text, max_wait);
        Err("CDP browser launch is only supported on Windows".into())
    }
}

/// Attempt to send a DM directly via CDP DOM automation using an explicit verify-before-type state machine.
/// Returns `Ok(json)` if CDP verified the send, detected `recipient_mismatch`, or already fired `Enter`
/// (so `native_daemon` NEVER falls back to PowerShell/OCR and double-sends or messages the wrong contact).
pub async fn try_cdp_send_dm(
    platform: &str,
    recipient: &str,
    message: &str,
) -> Result<serde_json::Value, String> {
    let t0 = Instant::now();
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Err("CDP port 9222 not active".into());
    }
    let (domain, _default_url) =
        platform_url(platform).ok_or_else(|| format!("Unsupported CDP platform: {platform}"))?;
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
  const snippet = msg.trim().toLowerCase().slice(0, 20);
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  let sentKey = false;

  if (rec) {{
    const candidates = Array.from(document.querySelectorAll('a, div[role="button"], div[role="listitem"], span'));
    const match = candidates.find(el => el.innerText && el.innerText.trim().toLowerCase().includes(rec) && el.getBoundingClientRect().height > 12);
    if (match) {{
      match.click();
      await sleep(700);
    }}
    // Hard verify-before-type gate: confirm active thread header / title / URL matches recipient.
    const headerNodes = Array.from(document.querySelectorAll('header, [role="banner"], h1, h2, h3, [aria-label]'));
    const headerText = headerNodes
      .slice(0, 24)
      .map(n => ((n.innerText || '') + ' ' + (n.getAttribute('aria-label') || '')).toLowerCase())
      .join(' ');
    const contextText = headerText + ' ' + (document.title || '').toLowerCase() + ' ' + (location.href || '').toLowerCase();
    if (!contextText.includes(rec)) {{
      return {{
        ok: false,
        method: 'cdp',
        sentKey: false,
        enterFired: false,
        verified: false,
        uncertain: false,
        reason: 'recipient_mismatch'
      }};
    }}
  }}

  const box = document.querySelector('div[contenteditable="true"][role="textbox"], div[contenteditable="true"], textarea');
  if (!box) {{
    return {{
      ok: false,
      method: 'cdp',
      sentKey: false,
      enterFired: false,
      verified: false,
      uncertain: false,
      reason: 'input_not_found'
    }};
  }}

  box.focus();
  await sleep(120);
  document.execCommand('insertText', false, msg);
  box.dispatchEvent(new InputEvent('input', {{ bubbles: true, data: msg, inputType: 'insertText' }}));
  await sleep(150);

  // Flip sentKey immediately before dispatching Enter — NEVER retry after this point!
  sentKey = true;
  box.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true }}));
  box.dispatchEvent(new KeyboardEvent('keypress', {{ key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true }}));
  box.dispatchEvent(new KeyboardEvent('keyup', {{ key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true }}));

  // Post-send verification: poll up to 2000ms every 150ms.
  const deadline = Date.now() + 2000;
  let inputCleared = false;
  let snippetSeen = false;
  while (Date.now() < deadline) {{
    await sleep(150);
    const boxText = (box.value !== undefined ? box.value : box.innerText || '').trim().toLowerCase();
    inputCleared = boxText.length === 0 || (snippet.length > 0 && !boxText.includes(snippet));
    const bodyText = (document.body ? document.body.innerText : '').toLowerCase();
    snippetSeen = snippet.length === 0 || bodyText.includes(snippet);
    if (inputCleared && snippetSeen) {{
      return {{
        ok: true,
        method: 'cdp',
        sentKey,
        enterFired: true,
        verified: true,
        uncertain: false,
        inputCleared,
        reason: null
      }};
    }}
  }}
  return {{
    ok: false,
    method: 'cdp',
    sentKey,
    enterFired: true,
    verified: false,
    uncertain: true,
    inputCleared,
    reason: 'post_send_verify_timeout',
    note: 'Enter was already sent; skipping retry to avoid duplicate message.'
  }};
}})()"#
    );

    let mut val = cdp_eval_on_tab(&ws_url, &js).await?;
    val["engine"] = serde_json::json!("native-rust");
    val["elapsedMs"] = serde_json::json!(t0.elapsed().as_millis());
    let reason = val["reason"].as_str().unwrap_or("");
    if val["ok"].as_bool() == Some(true)
        || val["sentKey"].as_bool() == Some(true)
        || val["enterFired"].as_bool() == Some(true)
        || reason == "recipient_mismatch"
    {
        // Return Ok even on mismatch or uncertain timeout so native_daemon NEVER falls back and sends wrongly/twice.
        Ok(val)
    } else {
        Err(reason
            .is_empty()
            .then_some("CDP DOM send not verified before Enter")
            .unwrap_or(reason)
            .to_string())
    }
}

/// 4.5b Read recent chat messages directly from DOM via CDP for auto-reply monitoring.
pub async fn try_cdp_check_dm(platform: &str) -> Result<serde_json::Value, String> {
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Err("CDP port 9222 not active".into());
    }
    let (domain, _) =
        platform_url(platform).ok_or_else(|| format!("Unsupported CDP platform: {platform}"))?;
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
    if !cdp_port_alive(CDP_PORT, CDP_PROBE_TIMEOUT_MS) {
        return Err("CDP port 9222 not active".into());
    }
    let (domain, _) =
        platform_url(platform).ok_or_else(|| format!("Unsupported CDP platform: {platform}"))?;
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
    let profile_dir = cdp_profile_dir();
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
                    "--remote-debugging-address=127.0.0.1",
                    &format!("--remote-debugging-port={CDP_PORT}"),
                    &user_data_arg,
                    "--no-first-run",
                    "--no-default-browser-check",
                    "--restore-last-session",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_url_detection_works() {
        assert!(looks_like_login_url("https://www.instagram.com/accounts/login/?next=/direct/inbox/"));
        assert!(looks_like_login_url("https://accounts.google.com/v3/signin/identifier"));
        assert!(looks_like_login_url("https://example.com/login"));
        assert!(looks_like_login_url("https://example.com/signin"));
        assert!(!looks_like_login_url("https://www.instagram.com/direct/inbox/"));
        assert!(!looks_like_login_url("https://web.telegram.org/k/"));
    }

    #[test]
    fn extract_host_strips_path_and_query() {
        assert_eq!(
            extract_url_host("https://www.instagram.com/direct/inbox/?token=secret#frag"),
            "www.instagram.com"
        );
        assert_eq!(extract_url_host("http://127.0.0.1:9222/json/list"), "127.0.0.1:9222");
    }

    #[test]
    fn dead_port_check_fast_fails() {
        let t0 = Instant::now();
        // Port 1 on loopback is guaranteed closed on standard Windows dev machines.
        let alive = cdp_port_alive(1, 150);
        assert!(!alive);
        assert!(t0.elapsed() < Duration::from_millis(250));
    }
}
