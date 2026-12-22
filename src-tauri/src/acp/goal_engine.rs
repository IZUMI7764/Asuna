use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalStep {
    pub command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecomposedGoal {
    pub label: String,
    pub steps: Vec<GoalStep>,
}

fn step(command: &str, description: &str) -> GoalStep {
    GoalStep {
        command: command.to_string(),
        action: None,
        target: None,
        position: None,
        query: None,
        text: None,
        amount: None,
        service: None,
        description: description.to_string(),
    }
}

/// Decompose high-level natural language wishes into ordered, verifiable tool steps
/// (workspaces, skydive macros, volume/brightness presets).
pub fn decompose_goal(raw: &str) -> Option<DecomposedGoal> {
    let lower = raw.trim().to_lowercase();
    if lower.is_empty() || lower.contains('?') {
        return None;
    }

    // 1. Multi-app macro workspaces (3.5)
    if lower.contains("coding workspace")
        || lower.contains("dev workspace")
        || lower.contains("coding setup")
        || lower.contains("dev setup")
        || lower == "start coding"
        || lower == "coding mode"
        || lower == "work mode"
    {
        let mut s = step("workspace", "Launched coding workspace (VS Code + Brave + Terminal).");
        s.target = Some("dev".to_string());
        return Some(DecomposedGoal {
            label: "Launched your coding workspace — VS Code on the left, Brave on the right, and Terminal ready.".to_string(),
            steps: vec![s],
        });
    }

    if lower.contains("gaming workspace")
        || lower.contains("gaming setup")
        || lower.contains("game setup")
        || lower == "gaming mode"
        || lower == "game mode"
    {
        let mut s = step("workspace", "Launched gaming setup (Discord + HoYoPlay + volume 65%).");
        s.target = Some("gaming".to_string());
        return Some(DecomposedGoal {
            label: "Gaming mode activated — Discord and HoYoPlay are arranged and volume is set to 65%.".to_string(),
            steps: vec![s],
        });
    }

    if lower.contains("study workspace")
        || lower.contains("focus workspace")
        || lower.contains("study setup")
        || lower == "focus mode"
        || lower == "study mode"
    {
        let mut s = step("workspace", "Launched focus/study workspace (volume 25%).");
        s.target = Some("focus".to_string());
        return Some(DecomposedGoal {
            label: "Focus mode ready — notes and browser are open and volume is lowered to 25%.".to_string(),
            steps: vec![s],
        });
    }

    if lower.contains("chill mode")
        || lower.contains("media setup")
        || lower.contains("movie mode")
        || lower.contains("relax mode")
    {
        let mut s = step("workspace", "Launched chill/media workspace.");
        s.target = Some("chill".to_string());
        return Some(DecomposedGoal {
            label: "Chill mode ready — YouTube is open and volume is set to 45%.".to_string(),
            steps: vec![s],
        });
    }

    // 2. Exact CoreAudio volume setting ("set volume to 50", "volume 30%")
    if let Some(pct) = parse_percent_command(&lower, &["set volume to ", "volume to ", "volume "]) {
        let mut s = step("system", &format!("Set volume to {pct}%."));
        s.action = Some("volume".to_string());
        s.amount = Some(pct);
        return Some(DecomposedGoal {
            label: format!("Set volume to {pct}%."),
            steps: vec![s],
        });
    }

    // 3. Exact brightness setting ("set brightness to 60", "brightness 40%")
    if let Some(pct) = parse_percent_command(&lower, &["set brightness to ", "brightness to ", "brightness "]) {
        let mut s = step("system", &format!("Set brightness to {pct}%."));
        s.action = Some("brightness".to_string());
        s.amount = Some(pct);
        return Some(DecomposedGoal {
            label: format!("Set brightness to {pct}%."),
            steps: vec![s],
        });
    }

    // 4. Night / dark / light theme toggle
    if lower == "dark mode" || lower == "switch to dark mode" || lower == "enable dark mode" {
        let mut s = step("system", "Switched Windows to dark mode.");
        s.action = Some("theme".to_string());
        s.target = Some("dark".to_string());
        return Some(DecomposedGoal {
            label: "Switched Windows to dark mode.".to_string(),
            steps: vec![s],
        });
    }
    if lower == "light mode" || lower == "switch to light mode" || lower == "enable light mode" {
        let mut s = step("system", "Switched Windows to light mode.");
        s.action = Some("theme".to_string());
        s.target = Some("light".to_string());
        return Some(DecomposedGoal {
            label: "Switched Windows to light mode.".to_string(),
            steps: vec![s],
        });
    }

    // 5. Skydive deep trigger ("skydive <workspace/goal>")
    if lower.starts_with("skydive ") {
        let rest = lower.trim_start_matches("skydive ").trim();
        return decompose_goal(rest);
    }

    None
}

fn parse_percent_command(lower: &str, prefixes: &[&str]) -> Option<i32> {
    for p in prefixes {
        if let Some(rest) = lower.strip_prefix(p) {
            let digits: String = rest
                .trim()
                .trim_end_matches('%')
                .trim_end_matches("percent")
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(val) = digits.parse::<i32>() {
                if (0..=100).contains(&val) {
                    return Some(val);
                }
            }
        }
    }
    None
}

#[cfg(windows)]
pub async fn run_skydive_plan(
    companion_home: &std::path::Path,
    goal: &DecomposedGoal,
) -> Result<(), String> {
    let steps_json = serde_json::to_string(&goal.steps).map_err(|e| e.to_string())?;

    // 3.1 Prefer warm HTTP daemon first; fall back to PowerShell if unreachable
    let daemon_payload = serde_json::json!({
        "command": "skydive",
        "stepsJson": steps_json,
    });
    let stdout = match crate::acp::daemon_client::call_daemon_act(&daemon_payload).await {
        Ok(body) => body.trim().to_string(),
        Err(_) => {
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
                .arg(&script_path)
                .arg("skydive")
                .arg("-StepsJson")
                .arg(&steps_json)
                .current_dir(companion_home)
                .creation_flags(CREATE_NO_WINDOW);

            let timeout_secs = (20u64 + (goal.steps.len() as u64).saturating_mul(10)).min(180);
            let out = tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), cmd.output())
                .await
                .map_err(|_| "skydive timed out".to_string())?
                .map_err(|e| e.to_string())?;

            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
            }
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        }
    };

    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&stdout) {
        let total = parsed["total"].as_u64().unwrap_or(0);
        let passed = parsed["passed"].as_u64().unwrap_or(0);
        if total > 0 && passed < total {
            let err_detail = parsed["results"]
                .as_array()
                .and_then(|arr| arr.iter().find(|r| !r["ok"].as_bool().unwrap_or(true)))
                .map(|r| {
                    format!(
                        "step {} ({}) failed: {}",
                        r["step"].as_u64().unwrap_or(0),
                        r["command"].as_str().unwrap_or("?"),
                        r["error"].as_str().unwrap_or("unknown error")
                    )
                })
                .unwrap_or_else(|| format!("{passed}/{total} steps succeeded"));
            return Err(format!("skydive incomplete: {err_detail}"));
        }
    }
    Ok(())
}
