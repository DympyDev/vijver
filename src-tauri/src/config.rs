//! `config.toml`: load, defaults, watch, and targeted writes that keep the user's comments.

use crate::{paths, state, theme};
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::sync::{mpsc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SidebarConfig {
    /// Expanded when Vijver starts.
    pub expanded: bool,
    /// Top-stack cards, in order. Unknown names are ignored.
    pub cards: Vec<String>,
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
        }
    }
}

impl Default for SidebarConfig {
    fn default() -> Self {
        Self {
            expanded: true,
            cards: ["clock", "workspaces", "media", "notifications", "installs"].map(String::from).to_vec(),
        }
    }
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self { hotkey: "Alt+Space".into(), search_url: "https://www.google.com/search?q={query}".into() }
    }
}

const DEFAULT_FILE: &str = r#"# Vijver configuration. Saved changes apply immediately.

# Bundled themes: unthemed, daylight, hazel, wisteria, north.
# Extra themes: drop a JSON file in the themes folder next to this file.
theme = "daylight"

[sidebar]
# Expanded when Vijver starts (collapse/expand any time with the bottom-right button).
expanded = true
# Cards in the top stack, in order. Remove a name to hide that card.
cards = ["clock", "workspaces", "media", "notifications", "installs"]

[launcher]
# Any combination like "Ctrl+Alt+Space" or "Super+Space" (the latter only if Windows lets go of it).
hotkey = "Alt+Space"
# Used when nothing matches: {query} is replaced with what you typed.
search_url = "https://www.google.com/search?q={query}"

[notifications]
# Show new notifications in Vijver: inline in the expanded sidebar, as a toast beside the
# collapsed one. Windows keeps showing its own banners too; turn those off in Windows
# Settings > System > Notifications (or use Do Not Disturb) if you only want Vijver's.
toasts = true

[feedback]
# Volume, brightness and keyboard-layout indicators next to the sidebar.
enabled = true

[startup]
# Start Vijver when you sign in to Windows.
autostart = false
"#;

pub struct Current(pub Mutex<Config>);

pub fn current(app: &AppHandle) -> Config {
    app.state::<Current>().0.lock().unwrap().clone()
}

fn load() -> Config {
    let path = paths::config_file();
    if !path.exists() {
        let _ = std::fs::create_dir_all(paths::config_dir());
        if let Err(e) = std::fs::write(&path, DEFAULT_FILE) {
            log::error!("could not write default config {}: {e}", path.display());
        }
    }
    match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| toml::from_str(&s).map_err(|e| e.to_string())) {
        Ok(cfg) => cfg,
        Err(e) => {
            log::error!("config {}: {e}; using defaults", path.display());
            Config::default()
        }
    }
}

fn apply(app: &AppHandle, cfg: &Config, previous: Option<&Config>) {
    state::publish(app, "config", cfg);
    if previous.map(|p| p.theme != cfg.theme).unwrap_or(true) {
        theme::reload(app);
    }
    if previous.map(|p| p.launcher.hotkey != cfg.launcher.hotkey).unwrap_or(false) {
        crate::shell::launcher::register_hotkey(app);
    }
    if previous.map(|p| p.startup != cfg.startup).unwrap_or(true) {
        let autolaunch = app.autolaunch();
        let enabled = autolaunch.is_enabled().unwrap_or(false);
        let result = match (cfg.startup.autostart, enabled) {
            (true, false) => autolaunch.enable(),
            (false, true) => autolaunch.disable(),
            _ => Ok(()),
        };
        if let Err(e) = result {
            log::warn!("autostart: {e}");
        }
    }
}

pub fn reload(app: &AppHandle) {
    let cfg = load();
    let previous = {
        let current = app.state::<Current>();
        let mut cur = current.0.lock().unwrap();
        if *cur == cfg {
            return;
        }
        std::mem::replace(&mut *cur, cfg.clone())
    };
    log::info!("config reloaded");
    apply(app, &cfg, Some(&previous));
}

/// Set one top-level string key (e.g. `theme`) without disturbing comments or layout.
pub fn set_string(app: &AppHandle, key: &str, value: &str) -> Result<(), String> {
    let path = paths::config_file();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    doc[key] = toml_edit::value(value);
    std::fs::write(&path, doc.to_string()).map_err(|e| e.to_string())?;
    reload(app);
    Ok(())
}

/// Open config.toml in the user's default editor.
#[tauri::command]
pub fn open_config() -> Result<(), String> {
    crate::services::open_uri(&paths::config_file().to_string_lossy())
}

pub fn init(app: &AppHandle) {
    let cfg = load();
    app.manage(Current(Mutex::new(cfg.clone())));
    apply(app, &cfg, None);
    watch(app.clone());
}

/// Watch the whole config dir: config.toml, user.css and themes\*.json.
fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let (tx, rx) = mpsc::channel();
        let mut watcher = match notify::recommended_watcher(tx) {
            Ok(w) => w,
            Err(e) => return log::error!("config watcher: {e}"),
        };
        if let Err(e) = watcher.watch(&paths::config_dir(), RecursiveMode::Recursive) {
            return log::error!("config watcher: {e}");
        }
        loop {
            let Ok(first) = rx.recv() else { break };
            // Editors write in bursts (temp file, rename, touch); settle before reloading.
            let mut events = vec![first];
            while let Ok(ev) = rx.recv_timeout(Duration::from_millis(150)) {
                events.push(ev);
            }
            let paths: Vec<_> = events.into_iter().filter_map(Result::ok).flat_map(|e| e.paths).collect();
            let touches = |p: &std::path::Path| paths.iter().any(|x| x == p);
            if touches(&paths::config_file()) {
                reload(&app);
            }
            if touches(&paths::user_css()) || paths.iter().any(|p| p.starts_with(paths::themes_dir())) {
                theme::reload(&app);
            }
        }
    });
}
