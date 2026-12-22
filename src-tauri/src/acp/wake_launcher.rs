use std::path::{Path, PathBuf};
use std::sync::Arc;

use regex::Regex;
use tauri::State;

use crate::AppState;

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const WATCHER_VALUE_NAME: &str = "AsunaWakeWatcher";

fn watcher_script_path(data_dir: &Path) -> PathBuf {
    data_dir.join("wake_watcher.ps1")
}

fn build_watcher_script(exe_path: &Path, wake_names: &[String]) -> String {
    let mut phrases: Vec<String> = vec![
        "Asuna".into(),
        "Hey Asuna".into(),
        "Hi Asuna".into(),
        "Ok Asuna".into(),
        "Wake up Asuna".into(),
    ];
    for n in wake_names {
        let trimmed = n.trim();
        if !trimmed.is_empty() && !phrases.iter().any(|p| p.eq_ignore_ascii_case(trimmed)) {
            phrases.push(trimmed.to_string());
        }
    }
    let quoted_phrases = phrases
        .iter()
        .map(|p| format!("'{}'", p.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(", ");
    let escaped_exe = exe_path.to_string_lossy().replace('\'', "''");

    format!(
        r#"# Asuna OS-level Wake-Word Launcher (runs even when Asuna is completely closed)
$ErrorActionPreference = 'SilentlyContinue'
$exePath = '{escaped_exe}'
$phrases = @({quoted_phrases})

Add-Type -AssemblyName System.Speech
$engine = New-Object System.Speech.Recognition.SpeechRecognitionEngine
$engine.SetInputToDefaultAudioDevice()

$choices = New-Object System.Speech.Recognition.Choices
foreach ($p in $phrases) {{ $choices.Add($p) }}
$gb = New-Object System.Speech.Recognition.GrammarBuilder
$gb.Append($choices)
$grammar = New-Object System.Speech.Recognition.Grammar($gb)
$engine.LoadGrammar($grammar)

$lastLaunch = [DateTime]::MinValue
$engine.add_SpeechRecognized({{
    param($sender, $e)
    if ($e.Result.Confidence -lt 0.55) {{ return }}
    $now = [DateTime]::UtcNow
    if (($now - $script:lastLaunch).TotalSeconds -lt 4) {{ return }}
    $script:lastLaunch = $now
    $running = Get-Process -Name 'asuna-desktop' -ErrorAction SilentlyContinue
    if (-not $running) {{
        Start-Process -FilePath $exePath
    }} else {{
        Start-Process -FilePath $exePath
    }}
}})

$engine.RecognizeAsync([System.Speech.Recognition.RecognizeMode]::Multiple)
while ($true) {{
    Start-Sleep -Seconds 30
}}
"#
    )
}

#[cfg(windows)]
pub fn remove_wake_watcher_registry() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let _ = std::process::Command::new("reg")
        .args(["delete", RUN_KEY, "/v", WATCHER_VALUE_NAME, "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

#[cfg(windows)]
fn is_wake_watcher_enabled() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    std::process::Command::new("reg")
        .args(["query", RUN_KEY, "/v", WATCHER_VALUE_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(not(windows))]
fn is_wake_watcher_enabled() -> bool {
    false
}

#[cfg(windows)]
fn stop_running_watchers() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let _ = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-Command",
            "Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like '*wake_watcher.ps1*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

#[cfg(windows)]
fn set_wake_watcher(data_dir: &Path, enabled: bool) -> Result<bool, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    stop_running_watchers();
    if !enabled {
        remove_wake_watcher_registry();
        let script = watcher_script_path(data_dir);
        if script.exists() {
            let _ = std::fs::remove_file(script);
        }
        return Ok(false);
    }

    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let presence = crate::acp::presence_engine::load_presence(data_dir);
    let script_path = watcher_script_path(data_dir);
    let content = build_watcher_script(&exe, &presence.wake_names);
    std::fs::write(&script_path, content).map_err(|e| e.to_string())?;

    let launch_cmd = format!(
        "powershell.exe -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File \"{}\"",
        script_path.to_string_lossy()
    );
    let status = std::process::Command::new("reg")
        .args([
            "add",
            RUN_KEY,
            "/v",
            WATCHER_VALUE_NAME,
            "/t",
            "REG_SZ",
            "/d",
            &launch_cmd,
            "/f",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("Failed to register OS wake-word launcher in Windows Startup.".into());
    }

    // Start immediately in the background so it works even if Asuna is closed right after
    let _ = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &script_path.to_string_lossy(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();

    Ok(true)
}

#[cfg(not(windows))]
fn set_wake_watcher(_data_dir: &Path, _enabled: bool) -> Result<bool, String> {
    Err("OS wake-word launcher is only supported on Windows.".into())
}

/// Resolve the first playable YouTube video URL for a query (falls back to search results page).
pub async fn resolve_youtube_url(query: &str) -> String {
    let encoded = percent_encoding::utf8_percent_encode(
        query.trim(),
        percent_encoding::NON_ALPHANUMERIC,
    )
    .to_string();
    let search_url = format!("https://www.youtube.com/results?search_query={encoded}");

    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .build()
    {
        Ok(c) => c,
        Err(_) => return search_url,
    };

    if let Ok(resp) = client.get(&search_url).send().await {
        if let Ok(body) = resp.text().await {
            if let Ok(re) = Regex::new(r#""videoId":"([a-zA-Z0-9_-]{11})""#) {
                if let Some(caps) = re.captures(&body) {
                    if let Some(vid) = caps.get(1) {
                        return format!("https://www.youtube.com/watch?v={}", vid.as_str());
                    }
                }
            }
        }
    }
    search_url
}

/// Open a URL silently in the user's default browser.
pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("Browser launch is only configured for Windows here.".into())
    }
}

/// Detect `[play_song: ...]` tags inside an assistant reply and launch YouTube automatically.
pub fn spawn_song_tag_player(reply: &str) {
    if let Ok(re) = Regex::new(r"(?i)\[play_song:\s*([^\]]+)\]") {
        if let Some(caps) = re.captures(reply) {
            if let Some(m) = caps.get(1) {
                let query = m.as_str().trim().to_string();
                if !query.is_empty() {
                    tauri::async_runtime::spawn(async move {
                        let url = resolve_youtube_url(&query).await;
                        let _ = open_url_in_browser(&url);
                    });
                }
            }
        }
    }
}

// ---------- Tauri Commands ----------

#[tauri::command]
pub fn presence_get_wake_launcher() -> Result<bool, String> {
    Ok(is_wake_watcher_enabled())
}

#[tauri::command]
pub fn presence_set_wake_launcher(
    state: State<'_, Arc<AppState>>,
    enabled: bool,
) -> Result<bool, String> {
    set_wake_watcher(&state.data_dir, enabled)
}

#[tauri::command]
pub async fn media_play_song(
    state: State<'_, Arc<AppState>>,
    query: Option<String>,
) -> Result<String, String> {
    let resolved_query = query
        .map(|q| q.trim().to_string())
        .filter(|q| !q.is_empty())
        .unwrap_or_else(|| {
            let h = crate::acp::heart_engine::load_heart(&state.data_dir);
            if let Some(song) = h.song_of_the_day {
                format!("{} {} official audio", song.title, song.artist)
            } else {
                "Night Dancer imase official audio".to_string()
            }
        });
    let url = resolve_youtube_url(&resolved_query).await;
    open_url_in_browser(&url)?;
    Ok(url)
}
