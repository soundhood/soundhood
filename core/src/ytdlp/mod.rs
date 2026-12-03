//! yt-dlp argument building, output parsing, error classification, sidecar pins (pure functions).
//! Zone: tools. Contract: core/CONTRACT.md. Process spawning stays in the hosts.

pub mod args;
pub mod errors;
pub mod files;
pub mod pins;
pub mod record;
pub mod refusal;
