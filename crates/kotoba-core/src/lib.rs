//! kotoba-core: everything that does not need a window.
//!
//! The speech models and the microphone (`dictate`), the post-processing
//! that rewrites what they wrote (`clean`), what was said turned into
//! steps on the Mac (`control`), what the person tells dictation, kept
//! as files (`told`), the settings and the folders under
//! `~/.alkaline/kotoba` (`config`, `paths`), and the newest release
//! (`update`).

pub mod clean;
pub mod config;
pub mod control;
pub mod dictate;
pub mod merge;
pub mod paths;
pub mod sound;
pub mod told;
pub mod update;

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
