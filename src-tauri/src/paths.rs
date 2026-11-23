//! User-editable files live in `%APPDATA%\vijver`:
//!   config.toml   settings (file-watched)
//!   themes\*.json extra themes, optionally `"extends": "<theme id>"`
//!   user.css      CSS appended to every Vijver window
//!   widgets\<folder>\widget.json   third-party widgets (services/plugins.rs)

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

pub fn user_css() -> PathBuf {
    config_dir().join("user.css")
}
