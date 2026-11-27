//! `config.toml`, the same file the Tauri app uses (`%APPDATA%\vijver`), read and
//! watched. The native experiment only reads it: Settings still edits it.

use crate::{hub, hub::AppHandle, paths};
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Theme id: a bundled one (unthemed, daylight, hazel, wisteria, north) or a file in themes\.
    pub theme: String,
    pub sidebar: SidebarConfig,
    pub launcher: LauncherConfig,
    pub notifications: NotificationsConfig,
    pub feedback: FeedbackConfig,
    pub startup: StartupConfig,
    /// Per-widget settings, `[widgets.<name>]`. Each widget declares its own (with
    /// defaults) in src/lib/cards/widgets.ts; Vijver stores them without knowing them, so
    /// a new widget needs no change here.
    pub widgets: BTreeMap<String, toml::Table>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SidebarConfig {
    /// Expanded when Vijver starts.
    pub expanded: bool,
    /// Top-stack cards, in order. Unknown names are ignored.
    pub cards: Vec<String>,
    /// Bottom-stack cards (above the screenshot and the controls), in order.
    pub bottom: Vec<String>,
    /// Cards that fold away while the sidebar is collapsed.
    pub hide_collapsed: Vec<String>,
    /// Which screens get a sidebar: "all" or "primary" (the main screen only).
    pub screens: String,
}

impl SidebarConfig {
    /// The widget is in the sidebar, in either stack.
    pub fn shows(&self, name: &str) -> bool {
        self.cards.iter().chain(&self.bottom).any(|c| c == name)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub hotkey: String,
    /// Web search fallback; `{query}` is replaced with the URL-encoded query.
    pub search_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationsConfig {
    /// Show new notifications in Vijver (inline in the expanded sidebar, as a toast
    /// beside the collapsed one). Windows still shows its own banners unless they're off.
    pub toasts: bool,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self { toasts: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FeedbackConfig {
    /// Volume, brightness and keyboard-layout indicators (Pond's OSDs).
    pub enabled: bool,
}

impl Default for FeedbackConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StartupConfig {
    pub autostart: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "daylight".into(),
            sidebar: SidebarConfig::default(),
            launcher: LauncherConfig::default(),
            notifications: NotificationsConfig::default(),
            feedback: FeedbackConfig::default(),
            startup: StartupConfig::default(),
            widgets: BTreeMap::new(),
        }
    }
}

impl Default for SidebarConfig {
    fn default() -> Self {
        Self {
            expanded: true,
            cards: ["clock", "workspaces", "media", "notifications", "installs"].map(String::from).to_vec(),
            bottom: Vec::new(),
            hide_collapsed: Vec::new(),
            screens: "all".into(),
        }
    }
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self { hotkey: "Alt+Space".into(), search_url: "https://www.google.com/search?q={query}".into() }
    }
}

pub fn current(_app: &AppHandle) -> Config {
    hub::get::<Config>("config").unwrap_or_default()
}

/// A number from `[widgets.<widget>]`; `default` must match the widget's own.
pub fn widget_number(app: &AppHandle, widget: &str, key: &str, default: f64) -> f64 {
    current(app)
        .widgets
        .get(widget)
        .and_then(|t| t.get(key))
        .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
        .unwrap_or(default)
}

fn load() -> Config {
    let path = paths::config_file();
    match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| toml::from_str(&s).map_err(|e| e.to_string())) {
        Ok(cfg) => cfg,
        Err(e) => {
            log::warn!("config {}: {e}; using defaults", path.display());
            Config::default()
        }
    }
}

pub fn init(app: &AppHandle) {
    hub::publish(app, "config", &load());
    let app = *app;
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let Ok(mut watcher) = notify::recommended_watcher(tx) else { return };
        if watcher.watch(&paths::config_dir(), RecursiveMode::NonRecursive).is_err() {
            return;
        }
        while let Ok(event) = rx.recv() {
            let Ok(event) = event else { continue };
            if !event.paths.iter().any(|p| p.file_name().is_some_and(|n| n == "config.toml")) {
                continue;
            }
            // Editors save in several steps: settle first.
            std::thread::sleep(Duration::from_millis(120));
            while rx.try_recv().is_ok() {}
            let next = load();
            if hub::get::<Config>("config").as_ref() != Some(&next) {
                log::info!("config reloaded");
                hub::publish(&app, "config", &next);
            }
        }
    });
}
