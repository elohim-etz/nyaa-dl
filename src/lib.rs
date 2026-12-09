//! tui-downloader: a multi-source, keyboard-driven TUI download manager.
//!
//! Layering: `ui`/`app` (presentation) → `downloads` (management) →
//! `providers` (backends) → `core` (shared types). `config`, `storage`,
//! and `utils` are cross-cutting. Nothing outside `providers::yt_dlp`
//! may reference yt-dlp specifics.

pub mod app;
pub mod cli;
pub mod config;
pub mod core;
pub mod downloads;
pub mod providers;
pub mod storage;
pub mod ui;
pub mod utils;
