//! User-editable files live in `%APPDATA%\vijver`:
//!   config.toml   settings (file-watched)
//!   themes\*.json extra themes, optionally `"extends": "<theme id>"`
//!   widgets\<folder>\widget.json   third-party widgets (widgets.rs)
//!
//! The Tauri app's `user.css` (CSS appended to its windows) has no native counterpart:
//! nothing here is CSS, so the native app ignores the file.

use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("vijver")
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn themes_dir() -> PathBuf {
    config_dir().join("themes")
}

pub fn widgets_dir() -> PathBuf {
    config_dir().join("widgets")
}

/// Machine-local files the user doesn't edit: `%LOCALAPPDATA%\vijver` (the log, the
/// widget staging folder).
pub fn local_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("vijver")
}

/// The log: `%LOCALAPPDATA%\vijver\logs\vijver-native.log` (the Tauri app's is
/// `%LOCALAPPDATA%\dev.vijver.shell\logs\vijver.log`).
pub fn log_file() -> PathBuf {
    local_dir().join("logs").join("vijver-native.log")
}
