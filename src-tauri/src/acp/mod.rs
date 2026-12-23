//! Agent Client Protocol (ACP) integration - companion shell as ACP *client*.
//!
//! See `docs/DIRECTION.md` and `docs/ROADMAP.md`. Phase 2 will spawn the user's
//! CLI agent (Claude Code, Codex, etc.) and bridge session events to the React UI.

pub mod assist_engine;
pub mod auto_reply;
pub mod banter_vault;
pub mod body_engine;
pub mod cdp_browser;
pub mod context_awareness;
pub mod daemon_client;
pub mod fast_path;
pub mod goal_engine;
pub mod habits;
pub mod heart_engine;
pub mod long_memory;
mod manager;
pub mod media_engine;
pub mod mischief;
mod models;
pub mod moments_engine;
pub mod native_daemon;
pub mod native_ocr;
pub mod native_system;
pub mod native_uia;
pub mod presence_engine;
pub mod proactive;
pub(crate) mod run;
pub mod soul_engine;
mod tools;
pub mod usage_monitor;
pub mod voice_identity;
pub mod wake_launcher;
pub mod wgc_capture;

pub use manager::{invalidate_acp, invalidate_acp_if_agent_changed, AcpConnectionManager};
pub use run::{ensure_companion_home, run_acp_chat_stream, RunAcpChatStreamParams};

pub use models::{discover_models, AgentModels};
