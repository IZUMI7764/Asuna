//! Shared warm HTTP daemon client for `http://127.0.0.1:47891/`
//! Supports bearer token auth (`X-Asuna-Token`), version checks, and clean shutdown/reload.

use std::path::PathBuf;
use std::time::Duration;

pub const DAEMON_URL: &str = "http://127.0.0.1:47891";
pub const EXPECTED_DAEMON_VERSION: &str = "2.1.0-native";

pub fn read_daemon_token() -> Option<String> {
    let base = std::env::var("LOCALAPPDATA").ok()?;
    let path = PathBuf::from(base).join("Asuna").join("daemon.token");
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub async fn get_daemon_status() -> Option<serde_json::Value> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .ok()?;
    let resp = client.get(format!("{DAEMON_URL}/status")).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<serde_json::Value>().await.ok()
}

pub async fn call_daemon_act(payload: &serde_json::Value) -> Result<String, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let mut req = client.post(format!("{DAEMON_URL}/act")).json(payload);
    if let Some(tok) = read_daemon_token() {
        req = req.header("X-Asuna-Token", tok);
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!("Daemon HTTP {status}: {text}"));
    }
    Ok(text)
}

pub async fn shutdown_daemon_if_outdated() -> bool {
    let Some(st) = get_daemon_status().await else {
        return false;
    };
    let ver = st["version"].as_str().unwrap_or("");
    if ver == EXPECTED_DAEMON_VERSION {
        return false;
    }
    if let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
    {
        let mut req = client.post(format!("{DAEMON_URL}/shutdown"));
        if let Some(tok) = read_daemon_token() {
            req = req.header("X-Asuna-Token", tok);
        }
        let _ = req.send().await;
    }
    true
}
