<p align="center">
  <img src="assets/app-icon.png" alt="Asuna icon" width="112" />
</p>

<h1 align="center">Asuna</h1>

<p align="center">
  An AI companion that lives on your desktop. Remembers you, talks back, controls your Windows PC, and stays on your machine.
</p>

<p align="center">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-yellow.svg"></a>
  <a href="CONTRIBUTING.md"><img alt="PRs welcome" src="https://img.shields.io/badge/PRs-welcome-brightgreen.svg"></a>
  <a href="https://v2.tauri.app/"><img alt="Built with Tauri 2" src="https://img.shields.io/badge/built%20with-Tauri%202-24C8DB.svg"></a>
</p>

<p align="center">
  <a href="docs/DIRECTION.md">Direction</a> · <a href="docs/ROADMAP.md">Roadmap</a> · <a href="docs/DESIGN.md">Design</a> · <a href="docs/acp-agents.md">Agents</a> · <a href="CONTRIBUTING.md">Contributing</a>
</p>

## What is Asuna

Asuna is a local-first AI companion on your screen who remembers past conversations, speaks with a voice, reacts with Live2D & 3D VRM expressions, and can control your Windows laptop. Everything about the relationship (memory, persona, mood) is stored locally on your machine. Desktop chat is powered by an [ACP](https://agentclientprotocol.com) coding/system agent (`opencode`, `claude-agent-acp`, `codex-acp`, or any custom ACP agent), and standalone mobile builds use your configured LLM API directly.

## Highlights

- **Full Windows laptop control.** Open and close apps (searches `PATH`, Start Menu, and Store apps), minimize/maximize/snap windows, search inside apps, type or send hotkeys, play music online (YouTube, YouTube Music, Spotify), control media/volume keys, search and organize files, and run coding/git/terminal tasks.
- **Remembers you.** Asuna writes down what matters as you talk: facts about you, moments you shared, and how she feels about you. Moods have a cause and stick around until addressed.
- **Expressive avatars.** Live2D and 3D VRM characters with lip sync, expression tags, framing controls, and **custom Live2D / VRM model import** (click **+** / **Add Character → Pick their look → Import Live2D / Import VRM**).
- **Voice in and out.** Asuna speaks aloud with live captions (built-in Asuna TTS, system voice, ElevenLabs, or OpenAI), and listens through your microphone with optional on-device Whisper transcription.
- **Mini mode.** A transparent always-on-top desktop widget with hover-to-reveal chat, size presets, and expand to the full app.
- **Local-first privacy.** Memories, persona, sessions, and relationship state stay on your machine.

## Install

Pre-built Windows installers (`Asuna_*_x64-setup.exe` and `Asuna_*_x64_en-US.msi`) are on [GitHub Releases](https://github.com/IZUMI7764/Asuna/releases).

### Windows

1. Download `Asuna_0.1.6_x64-setup.exe` (or `.msi`) from [Releases](https://github.com/IZUMI7764/Asuna/releases).
2. Run the installer and launch **Asuna**.
3. First launch walks you through setting up your profile, Asuna's look/voice, and picking an ACP agent (`OpenCode`, `Claude Code`, `Codex`, or `Custom`).
4. In **Settings → Agent**, enable **Allow automatically** under Tool permissions if you want Asuna to control apps, windows, music, and files without asking confirmation on every step.

### Custom Live2D & VRM Models

You can import your own Live2D (`.model3.json` folder) or `.vrm` models directly in Asuna:
1. Open the character switcher and click **Add Character**.
2. On **Step 2 (Pick their look)**, click **Import Live2D** (select the folder containing `.model3.json`) or **Import VRM** (select a `.vrm` file).
3. Your imported model is copied into Asuna's local `models/` directory and ready to use immediately.

## Development

### Build from source (Windows)

- **Node.js** 22+
- **Rust** 1.88.0 (`rust-toolchain.toml`)
- **Visual Studio 2022 Build Tools** (Desktop development with C++ / MSVC)
- **CMake** and **LLVM** (`libclang.dll` for `whisper-rs-sys`)

```powershell
git clone https://github.com/IZUMI7764/Asuna.git
cd Asuna
npm ci
npm run tauri dev      # development mode
npm run tauri build    # production executable + NSIS/MSI installers
```

### Android (Standalone)

Asuna includes mobile target gating (`#[cfg(not(any(target_os = "android", target_os = "ios")))]`) and a standalone OpenAI-compatible LLM chat runner for Android. With Android Studio's **SDK Command-line Tools** and **NDK (Side by side)** installed:

```powershell
npx tauri android init
npx tauri android build
```

### Project structure

```text
Asuna/
├── src/                 # React (Vite) frontend
├── src-tauri/           # Tauri 2 shell, ACP client, Windows control toolkit, Rust commands
├── crates/meuxe-core/   # Shared Rust logic (persona, memory, sessions, characters, TTS)
├── characters/          # Local companion profiles
├── models/              # Live2D and VRM assets
└── docs/                # Product docs and architecture notes
```

## License

This project is licensed under the [MIT License](LICENSE).
