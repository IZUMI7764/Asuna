# Changelog

## [2.0.2] - 2026-12-24

Real Pet Mode locomotion, living stage & chat UX overhaul (Groups 1–5), and faster/safer CDP, OCR, and UIA automation.

### Highlights
- **Real Pet Mode Locomotion**: Added shared `PetMotionState` driving a real 3D procedural VRM walk cycle (3/4 turn yaw, opposite-phase legs/knees/feet, counter-phase arms/elbows, torso counter-twist, vertical bob, dynamic 60 FPS while walking, sleep pose) and Live2D side-to-side stride & physics-friendly arm sway.
- **Stage & Presence (Group 1)**: Living time-of-day circadian backdrop, mood-synced radial rim glow, natural eye-contact shyness dwell/blush micro-reactions, phrase-paced `SubtitleBar` with replay, and GPU-animated hit-area touch ripples/particles.
- **Conversation & Chat Feel (Group 2)**: Quote-reply & pinned favorites, zero-rerender 5-bar `VoiceWaveform`, persistent emoji reactions, rich `[play_song:]` & `.txt`/`.md` file cards, flicker-free full-window drag-and-drop media overlay, 5-min smart message grouping with unread Jump-to-latest pill, and `/` slash command palette.
- **Bond, Memory & Daily Life (Group 3)**: Visual relationship timeline with day grouping & mood-colored rail, segmented filter pills & search, collapsible `TodayPill`, persisted `FocusTimerPill` Pomodoro ring, and `WardrobeStrip` preset helpers.
- **Mini Mode, Freeroam Pet & Desktop Presence (Group 4)**: DPI-aware multi-monitor position persistence, magnetic edge-dock with Auto-tuck `36px` peek tab, `MiniToolPill` v2 with friendly command labels & auto-fade, `Zzz` sleep particles, radial right-click menu, and `get_active_window_rect` window-ledge perching.
- **Studio, Polish & Delight (Group 5)**: Interactive `KeyframeTimeline` scrubber with undo/redo, `Ctrl+K` global `CommandPalette`, live custom theme preview with WCAG `contrastRatio()` guard, procedural Web Audio UI chimes (muted by default), `--ease-spring` easing, and `BondPanel` loading skeletons.
- **Native Automation Reliability**: Fast-fail dead CDP port check (`<150ms`), persistent `cdp-profile` with login detection & `cdp-status`, no retry on mutating CDP `Input.*`, cropped dark-mode OCR preprocessing & diagnostics, WinRT OCR warm-up + 5s timeout/deadline, verify-before-type DM guard, `automate` `abortOnFail`/CDP assertions, `GET /doctor` (`asuna-act --doctor`), `IUIAutomation2` 250ms OS timeout + 450ms `recv_timeout` + lean cache for Explorer `ui-find`, and 64×36 `StretchBlt` stack thumbnail hashing (`captureMs`/`hashMs`).

## [2.0.1] - 2026-12-23

Native Windows daemon performance overhaul, one-click bundled installers, and Live2D/UI polish.

### Highlights
- **One-Click Bundled Installers**: Bundled `asuna-act.exe` and `asuna-bench.exe` under `bin/` on Windows (`tauri.windows.conf.json`), automatically added to `PATH` inside Asuna (`augmented_path_env()`), and added a `windows-latest` release build matrix (`nsis`, `msi`) to GitHub Actions.
- **Native Rust Automation Daemon**: Migrated `mouse`, `hotkey`, `type`, `screen-read`, `ocr-find`, `ocr-click`, `wait-text`, `ui-find`, `ui-click`, `automate`, `skydive`, `open`, `media`, `file`, `search`, `capture-screen`, and Core Audio exact volume/mute into a dedicated STA worker thread with HTTP keep-alive, `TCP_NODELAY`, Per-Monitor DPI v2, and telemetry on `GET /status`.
- **Fast Path, CDP & Reliability**: Expanded zero-LLM fast-path commands (`scroll N reels` via batched `{DOWN}`, `snap`, HTTP 409 confirmations), added cached CDP WebSocket sessions with per-tab locks (`cdp-url`, `cdp-navigate`, `cdp-scroll`, `cdp-read-dom`, `cdp-click`, `cdp-type`), optional WinRT PNG capture, and `send-dm` double-send prevention on uncertain verification.
- **UIA & Benchmark Fixes**: Switched UIA cache scope from `TreeScope_Descendants` to `TreeScope_Element` with bounded `ControlViewWalker` BFS and diagnostics; added `hash-diff` (`<5ms`) and `ui-find` (`count > 0`, `<40ms`) regression checks to `asuna-bench`.
- **Live2D & Companion Polish**: Fixed Live2D centering with `ResizeObserver`, wired `set_watch_along` toggle, gated the 900ms avatar-command fallback timer on `seenSentenceStart`, fixed `build.rs` Common-Controls test linking, and fixed all workspace unit tests (`cargo test --workspace`).

## [2.0.0] - 2026-12-22

Major milestone release bringing Asuna to a full human-like Windows desktop companion with voice identity, deep memory, proactive presence, and hands-free system automation.

### Highlights
- **Automation & System Control (Phases 1–3, 5)**: CoreAudio exact volume control, OCR bounding-box refinement, exponential-backoff chat polling, autonomous error recovery, window handle caching, OCR-verified clicking, clipboard fallback typing, persistent HTTP daemon (`/queue`, `/status`, `/events`), goal decomposition (`skydive`), and multi-app workspace presets (`dev`, `gaming`, `focus`, `chill`).
- **Live2D & Presence (Phases 4, 7, 16)**: Cubism parameter mapping bridge, natural asymmetric breathing & randomized blinks, cursor/focus gaze, smooth expression blending, additive micro-expressions, idle fidgets (including occasional `glance_camera`), sleep/wake stretch cycle, multi-monitor awareness, drag velocity/repeat reactions, wardrobe/outfit presets with auto time-of-day styling, screen-event reactions, and victory cheers.
- **Voice & Audio (Phases 8, 15)**: Barge-in playback cancel, audio-energy lip sync, vocal texture cues & TTS cleanup, mood-mapped voice tone/rate, quiet hours, ambiguity repair, persistent `asuna-signature-v1` voice identity, instant `"Yes?"` wake-word spoken acknowledgment, local speaker enrollment/verification, voice tone sensing (`calm` / `tired` / `stressed` / `excited`), and user-voice reply drafting.
- **Memory & Emotional Life (Phases 6, 9, 12, 13)**: Dynamic mood-based UI themes, Private Banter Vault, sandboxed mischief alerts, decaying episodic timeline, entity graph, callbacks, firsts archive, end-of-day journal, grudge & reconciliation ledger, silent boundaries, shared rituals, evolving opinions, daily mood seed, disagreement budget, XOR+base64 encrypted Private Vault, relationship milestones, session snapshot & daemon watchdog, Privacy Lock, Hold That Thought, One Real Question a Day, natural photo/image reactions, Care Mode, Homecoming detection, Song of the Day & shared playlist, Keepsake Shelf, Nickname Evolution, Conversation Repair Flow, work comments, and Shared Silence.
- **Proactive Awareness & Shared Moments (Phases 10, 11, 14, 17, 18)**: Rate-limited check-ins, morning briefing & evening wind-down, habit learning, wellness nudges with snooze, per-app behavior profiles, media awareness, safe clipboard context, `.ics` schedule import, wake-word custom nicknames, tray-first living, opt-in summon-anywhere floating overlay, global hotkey summon (`Alt+Shift+A`), Windows login auto-start (`--tray`), Watch-Along Mode, Co-Working Focus Buddy, Bedtime Story reader, `"Us"` Calendar, Memory Scrapbook, Planned Surprises, one-line task handoff summary, human reminders with 10-min follow-up, Silent Guard Mode, conversation recap, and quiet alarms/timers.
- **Media & Self-Identity**: Image/video attachment support with frame extraction and consistent Asuna / creator Izumi self-identity.
