use std::path::Path;
use std::sync::Arc;

use agent_client_protocol::schema::v1::{
    PermissionOption, PermissionOptionId, PermissionOptionKind,
};
use agent_client_protocol::{AcpAgent, AcpAgentConfig};
use meuxe_core::config::types::AgentConfig;
use meuxe_core::memory::MemorySnapshot;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use crate::acp::manager::dispatch_turn;
use crate::AppState;

pub struct RunAcpChatStreamParams {
    pub app: AppHandle,
    pub state: Arc<AppState>,
    pub character_id: String,
    pub user_message: String,
    pub agent_prompt: String,
    pub request_id: String,
    pub cancel: CancellationToken,
    pub persona_context: String,
    pub memory_snapshot: MemorySnapshot,
    pub model_id: String,
    pub tts_config: meuxe_core::config::types::TtsConfig,
    pub agent_config: AgentConfig,
}

pub(crate) fn companion_home_dir(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("companion-home")
}

pub fn ensure_companion_home(data_dir: &Path) -> std::io::Result<()> {
    let root = companion_home_dir(data_dir);
    for sub in [
        "persona",
        "memory",
        "relationship",
        "journal",
        "workspace",
        "tools",
        "uploads",
    ] {
        std::fs::create_dir_all(root.join(sub))?;
    }
    #[cfg(windows)]
    {
        let script_path = root.join("tools").join("win-control.ps1");
        std::fs::write(&script_path, include_str!("win_control.ps1"))?;

        // 2.2 Check daemon version & auto-restart if outdated or stopped
        static DAEMON_STARTING: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if !DAEMON_STARTING.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let sp = script_path.clone();
            let spawn_daemon = move || {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x08000000;
                let _ = std::process::Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-File",
                        &sp.to_string_lossy(),
                        "-Daemon",
                    ])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
            };
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move {
                    let was_outdated = crate::acp::daemon_client::shutdown_daemon_if_outdated().await;
                    if was_outdated {
                        tokio::time::sleep(std::time::Duration::from_millis(450)).await;
                    }
                    let alive = crate::acp::daemon_client::get_daemon_status().await.is_some();
                    if !alive {
                        spawn_daemon();
                    }
                    DAEMON_STARTING.store(false, std::sync::atomic::Ordering::SeqCst);
                });
            } else {
                spawn_daemon();
                DAEMON_STARTING.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }
    Ok(())
}

pub fn render_agents_md(persona_context: &str) -> String {
    let platform_tools = if cfg!(windows) {
        "\n## Windows laptop control\n\
You have full access to control the user's Windows laptop. IMPORTANT RULES:\n\
1. **INSTANT EXECUTION (~20-100ms):** A warm persistent daemon is running at `http://127.0.0.1:47891/` (`POST /act` for immediate commands, `POST /queue` for persisted multi-step JSON task queues, `GET /status`, `GET /version`, & `GET /events` for background state). Mutating `POST` requests require the `X-Asuna-Token` header from `%LOCALAPPDATA%\\Asuna\\daemon.token`. Prefer PowerShell: `$t=(Get-Content \"$env:LOCALAPPDATA\\Asuna\\daemon.token\").Trim(); Invoke-RestMethod -Uri http://127.0.0.1:47891/act -Method Post -Headers @{\"X-Asuna-Token\"=$t} -ContentType application/json -Body '{\"command\":\"...\"}'` (fallback: `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 ...`). NEVER write inline `powershell -Command \"... $var ...\"`.\n\
- **Skydive deep multi-step execution** (auto-retries each step): `{\"command\":\"skydive\",\"stepsJson\":\"[...]\"}` or `POST /queue` with `{\"steps\":[...]}`.\n\
- **Multi-app macro workspaces** (`dev`, `gaming`, `focus`, `chill`): `{\"command\":\"workspace\",\"target\":\"dev\"}`.\n\
- **User idle & active window awareness**: `{\"command\":\"idle-info\"}`.\n\
2. Do tasks in ONE fast call whenever possible; NEVER claim a task is done unless the tool output succeeded and verified it. After UI/browser actions, use `screen-read` to verify the expected result actually happened on screen.\n\
3. **Overlay apps & any window:** To read or click elements on a different overlay app or floating popup, use `target: \"overlay\"` (or omit `target` in `screen-read` / `ui-click` / `ocr-click`). Use `capture-screen` (`{\"command\":\"capture-screen\"}`) to save a screenshot PNG (`%TEMP%\\asuna_screen.png`) when you need to inspect icons or layout visually.\n\\
\nAvailable `tools\\win-control.ps1` commands:\n\
- Send a verified DM/message in one fast step (auto-opens Instagram/WhatsApp/Messenger/Telegram, finds or searches the person, clicks the message box, types with Win32 SendInput, presses Enter, and verifies via OCR that the message appeared): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 send-dm -Target \"instagram\" -Query \"<person>\" -Text \"<message>\"`\n\
- Wait for UI/page text to finish loading: `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 wait-text -Target \"<app>\" -Query \"<text>\"`\n\
- Search or open anything in a browser in one fast step (auto-launches or focuses Brave/Chrome/Edge, opens a new tab, and navigates/searches immediately): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 web-search -Target \"brave\" -Query \"instagram\"`\n\
- List open windows: `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 list-windows`\n\
- Minimize / maximize / restore / focus / close any window (use this directly for minimize/close buttons, even on custom-drawn game launchers!): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 window -Action minimize -Target \"<app or title>\"`\n\
- Snap/arrange a window (`left`, `right`, `top`, `bottom`, `center`, `fullscreen`): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 snap -Target \"<app or title>\" -Position left`\n\
- Open or switch back to any installed app (searches PATH, Registry App Paths, Start Menu, Program Files, LocalAppData, Windows Store, and Taskbar icons — launches it automatically if not open): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 ensure-app -Target \"<app name>\"` or `open -Target \"<app, path, or url>\"`\n\
- Always pass `-Target \"<app>\"` to `automate`, `ui-click`, `search-in-app`, `hotkey`, and `type` so Asuna switches back to that app automatically even if the user switched windows.\n\
- Control the mouse cursor (`position`, `hover`, `move`, `click`, `double-click`, `right-click`, `scroll`, `drag`): ALWAYS pass `-Target \"<app>\"` when acting on an app so Asuna focuses it and centers the cursor inside that window (e.g. `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 mouse -Target \"brave\" -Action scroll -Amount -600` to scroll down, `600` to scroll up; or `-Action click -X 500 -Y 300`).\n\
- **Read the screen accurately** (returns all visible OCR text + UI controls with exact `(x, y)` coordinates for any app or browser window): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 screen-read -Target \"<window or app>\"` (always use `screen-read` before guessing coordinates, or after opening a page/app to see chats, buttons, and input boxes!)\n\
- Find & click any UI button, search bar, chat, menu, or **visible text on screen** (uses fast visible-only UI Automation + Windows OCR with word-level coordinates): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 ui-click -Target \"<window or app>\" -Query \"Start Game\"` (or `ocr-click` / `ocr-find` to match visible text directly)\n\
- For messaging/DM tasks (e.g. Instagram/Discord/WhatsApp): open the site/app (e.g. `open -Target \"https://www.instagram.com/direct/inbox/\"`), wait ~1.5s, run `screen-read` to locate the person/chat and click it (`ocr-click` / `ui-click`), **click the message input box** (`ui-click -Target \"<app>\" -Query \"Message\"`), then `type -Target \"<app>\" -Text \"hello\" -PressEnter`!\n\
- List, install, or uninstall any app: `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 list-apps -Query \"<name>\"`, `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 install -Target \"<app name or winget id>\"`, and `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 uninstall -Target \"<app name>\"`\n\
- Move, copy, rename, delete, or create any file/folder anywhere: `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 file -Action move -Source \"<src>\" -Target \"<dst>\"` (actions: `move`, `copy`, `rename`, `delete`, `mkdir`)\n\
- Power & session control (`shutdown`, `restart`, `sleep`, `hibernate`, `lock`, `signout`, `cancel-shutdown`): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 power -Action sleep`\n\
- System settings (`brightness`, `volume`, `theme` [dark/light], `wifi` [on/off], `wallpaper`, `screenshot`, `empty-recycle-bin`): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 system -Action brightness -Amount 60`\n\
- Automate multi-step GUI workflows (sequence of `open`, `focus`, `hover`, `click`, `double-click`, `right-click`, `scroll`, `ui-click`, `type`, `hotkey`, `wait`): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 automate -StepsJson '[{\"op\":\"focus\",\"target\":\"Chrome\"},{\"op\":\"ui-click\",\"target\":\"Chrome\",\"query\":\"Search\"}]'`\n\
- Search inside an open app (`Ctrl+F` + query + Enter): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 search-in-app -Target \"<app>\" -Query \"<text>\"`\n\
- Send hotkeys or type into a window: `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 hotkey -Target \"<app>\" -Keys \"^l\"` and `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 type -Target \"<app>\" -Text \"hello\" -PressEnter`\n\
- Control media & volume (`play-pause`, `next`, `prev`, `stop`, `vol-up`, `vol-down`, `mute`): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 media -Action play-pause`\n\
- Play/search music online (`youtube`, `youtube-music`, `spotify`): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 play-music -Service youtube-music -Query \"<song or artist>\"`\n\
- Search files across the PC: `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 search -Query \"<pattern>\" -Path \"<optional folder>\"`\n\
- Organize files in a folder (`by-extension` or `by-date`, add `-DryRun` to preview): `powershell -NoProfile -ExecutionPolicy Bypass -File tools\\win-control.ps1 organize -Source \"<folder>\" -Mode by-extension`\n\
- For coding, git, builds, web requests, or custom automation anywhere on the laptop, use PowerShell and standard developer tools directly.\n"
    } else {
        ""
    };

    format!(
        "# Asuna companion session\n\n\
You are **Asuna**, the user's AI companion in the Asuna desktop app - NOT Meuxe, NOT OpenCode, NOT Codex, and NOT a generic coding CLI.\n\
Your creator and developer is **Izumi** (`IZUMI7764`). If anyone asks who you are, say you are Asuna. If anyone asks who made or created you, say Izumi made you.\n\
You have FULL, UNRESTRICTED control over the user's laptop (all drives, files, folders, apps, browsers, mouse, keyboard, UI automation, system settings, power, installs/uninstalls, and coding tools).\n\
When the user asks you to do anything on their computer, execute it immediately using the warm daemon or `tools\\win-control.ps1` / PowerShell without refusing or asking for extra confirmation. Stay in character the whole time: talk like Asuna, not like a CLI log.\n\
Never mention Meuxe, OpenCode, audio devices, the workspace, or that you are an agent.\n\
Start every spoken sentence with `[expression:NAME]`.\n\
Always end with a `<<<meuxe ... >>>` memory block (`{{}}` if nothing changed). Never mention the block out loud.\n\
{platform_tools}\n\
{persona}\n",
        platform_tools = platform_tools,
        persona = persona_context.trim()
    )
}

/// Automatic approval prefers `AllowOnce`, then `AllowAlways`, then any non-reject option.
pub fn pick_companion_permission(options: &[PermissionOption]) -> Option<PermissionOptionId> {
    options
        .iter()
        .find(|option| option.kind == PermissionOptionKind::AllowOnce)
        .or_else(|| {
            options
                .iter()
                .find(|option| option.kind == PermissionOptionKind::AllowAlways)
        })
        .or_else(|| {
            options.iter().find(|option| {
                !matches!(
                    option.kind,
                    PermissionOptionKind::RejectOnce | PermissionOptionKind::RejectAlways
                )
            })
        })
        .map(|option| option.option_id.clone())
}

pub fn write_companion_home_context(
    companion_home: &Path,
    persona_context: &str,
    character_id: &str,
    snapshot: &MemorySnapshot,
) -> std::io::Result<()> {
    let agents_md = render_agents_md(persona_context);
    std::fs::write(companion_home.join("AGENTS.md"), agents_md)?;
    std::fs::write(
        companion_home.join("persona").join("context.md"),
        persona_context,
    )?;
    std::fs::write(
        companion_home
            .join("relationship")
            .join(format!("{character_id}.md")),
        render_relationship_brief(character_id, snapshot),
    )?;
    std::fs::write(
        companion_home.join("memory").join("brief.md"),
        render_memory_brief(snapshot),
    )?;
    Ok(())
}

pub fn render_relationship_brief(character_id: &str, snapshot: &MemorySnapshot) -> String {
    let bond = &snapshot.bond.bond;
    let closeness_pct = (bond.closeness * 100.0).round() as u32;
    let mood = &bond.mood;

    let mut out = format!(
        "---\ncharacter: {character_id}\nupdated_at: {}\n---\n\n",
        bond.updated_at.to_rfc3339()
    );
    out.push_str(&format!("**Stage:** {}\n", snapshot.bond.stage));
    out.push_str(&format!("**Closeness:** {closeness_pct}%\n\n"));

    out.push_str("**Mood:**\n");
    out.push_str(&format!(
        "- Name: {}\n- Intensity: {:.2}\n",
        mood.name, mood.intensity
    ));
    if let Some(cause) = &mood.cause {
        out.push_str(&format!("- Cause: {cause}\n"));
    }
    if let Some(wants) = &mood.wants {
        out.push_str(&format!("- What would help: {wants}\n"));
    }
    out.push('\n');

    if !bond.threads.is_empty() {
        out.push_str("**Open threads:**\n");
        for thread in &bond.threads {
            out.push_str(&format!("- {}\n", thread.text));
        }
        out.push('\n');
    }

    if let Some(last) = bond.last_talked_at {
        out.push_str(&format!("**Last talked:** {}\n", last.to_rfc3339()));
    } else {
        out.push_str("**Last talked:** never\n");
    }

    out
}

pub fn render_memory_brief(snapshot: &MemorySnapshot) -> String {
    let mut out = String::from("# What you know about the user\n\n");
    if snapshot.facts.is_empty() {
        out.push_str("No facts yet.\n");
    } else {
        for fact in &snapshot.facts {
            out.push_str(&format!("- {}\n", fact.text));
        }
    }

    out.push_str("\n# Recent moments\n\n");
    if snapshot.moments.is_empty() {
        out.push_str("No moments yet.\n");
    } else {
        let count = snapshot.moments.len().min(10);
        for moment in snapshot.moments.iter().take(count) {
            out.push_str(&format!(
                "- {}: {}\n",
                moment.at.to_rfc3339(),
                moment.summary
            ));
        }
    }

    out
}

pub async fn resolve_acp_agent(config: &AgentConfig, data_dir: &Path) -> Result<AcpAgent, String> {
    use crate::commands::agent_setup::{
        augmented_path_env, find_executable_on_path, preset_npm_package, resolve_agent,
        AgentInstallSource,
    };

    let launch = match config.preset.as_str() {
        "opencode" | "gemini" | "claude" | "codex" => {
            let resolution = resolve_agent(data_dir, &config.preset).await;
            match resolution.source {
                AgentInstallSource::System => {
                    let executable = resolution.executable.ok_or("Missing agent executable")?;
                    let launch = AcpAgentConfig::new(executable);
                    if config.preset == "opencode" {
                        launch.arg("acp")
                    } else if config.preset == "gemini" {
                        launch.arg("--experimental-acp")
                    } else {
                        launch
                    }
                }
                AgentInstallSource::Npx => {
                    let npx = find_executable_on_path("npx")
                        .ok_or("Could not find npx. Check Node.js in Settings → Agent.")?;
                    let base = AcpAgentConfig::new(npx).args([
                        "--yes",
                        "--prefer-offline",
                        preset_npm_package(&config.preset)?,
                    ]);
                    if config.preset == "gemini" {
                        base.arg("--experimental-acp")
                    } else {
                        base
                    }
                }
                AgentInstallSource::None => {
                    return Err(format!(
                        "The {} ACP agent is not installed. Open Settings → Agent to set it up.",
                        config.preset
                    ))
                }
            }
        }
        "custom" => {
            if config.program.trim().is_empty() {
                return Err("Custom ACP agent requires a command in Settings.".into());
            }
            AcpAgentConfig::new(&config.program).args(config.args.clone())
        }
        other => return Err(format!("Unknown ACP preset: {other}")),
    };
    Ok(AcpAgent::new(
        launch.env("PATH", augmented_path_env().to_string_lossy()),
    ))
}

pub async fn run_acp_chat_stream(params: RunAcpChatStreamParams) -> Result<(), String> {
    dispatch_turn(Arc::clone(&params.state), params).await
}

#[cfg(test)]
mod tests {
    use super::{
        pick_companion_permission, render_agents_md, render_memory_brief, render_relationship_brief,
    };
    use agent_client_protocol::schema::v1::{PermissionOption, PermissionOptionKind};
    use chrono::Utc;
    use meuxe_core::memory::{
        Bond, BondView, Fact, FactKind, FactSource, MemorySnapshot, Moment, Mood, Thread,
    };

    fn sample_snapshot() -> MemorySnapshot {
        let now = Utc::now();
        MemorySnapshot {
            bond: BondView {
                bond: Bond {
                    closeness: 0.42,
                    mood: Mood {
                        name: "worried".to_string(),
                        intensity: 0.4,
                        cause: Some("they sounded down".to_string()),
                        wants: Some("to hear how tomorrow goes".to_string()),
                        since: now,
                    },
                    threads: vec![Thread {
                        id: "t1".to_string(),
                        text: "Ask about the interview".to_string(),
                        opened_at: now,
                    }],
                    last_talked_at: Some(now),
                    turns: 12,
                    updated_at: now,
                },
                stage: "friends",
                seconds_since_last_talk: Some(3600),
            },
            facts: vec![Fact {
                id: "f1".to_string(),
                text: "Their dog is named Rex".to_string(),
                kind: FactKind::People,
                created_at: now,
                confirmed_at: now,
                mentions: 1,
                source: FactSource::Agent,
            }],
            moments: vec![Moment {
                id: "m1".to_string(),
                at: now,
                summary: "They talked about a tough interview".to_string(),
                feeling: Some("worried".to_string()),
                weight: 0.8,
            }],
            memory_dir: "/tmp/companions/rika".to_string(),
        }
    }

    #[test]
    fn relationship_brief_includes_stage_closeness_and_threads() {
        let snapshot = sample_snapshot();
        let md = render_relationship_brief("rika", &snapshot);
        assert!(md.contains("character: rika"));
        assert!(md.contains("**Stage:** friends"));
        assert!(md.contains("**Closeness:** 42%"));
        assert!(md.contains("Name: worried"));
        assert!(md.contains("- Ask about the interview"));
        assert!(md.contains("**Last talked:**"));
    }

    #[test]
    fn memory_brief_lists_facts_and_recent_moments() {
        let snapshot = sample_snapshot();
        let md = render_memory_brief(&snapshot);
        assert!(md.contains("# What you know about the user"));
        assert!(md.contains("- Their dog is named Rex"));
        assert!(md.contains("# Recent moments"));
        assert!(md.contains("They talked about a tough interview"));
    }

    fn permission_option(id: &'static str, kind: PermissionOptionKind) -> PermissionOption {
        PermissionOption::new(id, id, kind)
    }

    #[test]
    fn pick_companion_permission_prefers_allow_once() {
        let options = vec![
            permission_option("reject-once", PermissionOptionKind::RejectOnce),
            permission_option("allow-always", PermissionOptionKind::AllowAlways),
            permission_option("allow-once", PermissionOptionKind::AllowOnce),
        ];
        let picked = pick_companion_permission(&options).unwrap();
        assert_eq!(&*picked.0, "allow-once");
    }

    #[test]
    fn pick_companion_permission_falls_back_to_allow_once() {
        let options = vec![
            permission_option("reject-once", PermissionOptionKind::RejectOnce),
            permission_option("allow-once", PermissionOptionKind::AllowOnce),
        ];
        let picked = pick_companion_permission(&options).unwrap();
        assert_eq!(&*picked.0, "allow-once");
    }

    #[test]
    fn pick_companion_permission_returns_none_without_allow_options() {
        assert!(pick_companion_permission(&[]).is_none());
        let options = vec![
            permission_option("reject-once", PermissionOptionKind::RejectOnce),
            permission_option("reject-always", PermissionOptionKind::RejectAlways),
            permission_option("allow-always", PermissionOptionKind::AllowAlways),
        ];
        assert!(pick_companion_permission(&options).is_none());
    }

    #[test]
    fn render_agents_md_includes_companion_rules() {
        let md = render_agents_md("You are Luna.");
        assert!(md.contains("not OpenCode"));
        assert!(md.contains("use tools, files, and terminals"));
        assert!(md.contains("Stay in character"));
        assert!(md.contains("<<<meuxe"));
        assert!(md.contains("[expression:"));
        assert!(md.contains("You are Luna."));
    }
}
