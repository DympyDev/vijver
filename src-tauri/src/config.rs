//! `config.toml`: load, defaults, watch, and targeted writes that keep the user's comments.

use crate::{paths, state, theme};
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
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

const DEFAULT_FILE: &str = r#"# Vijver configuration. Saved changes apply immediately.

# Bundled themes: unthemed, daylight, hazel, wisteria, north.
# Extra themes: drop a JSON file in the themes folder next to this file.
theme = "daylight"

[sidebar]
# Expanded when Vijver starts (collapse/expand any time with the bottom-right button).
expanded = true
# Cards in the top stack, in order. Remove a name to hide that card.
cards = ["clock", "workspaces", "media", "notifications", "installs"]
# Cards in the bottom stack (above the controls), in order.
bottom = []
# Cards that fold away while the sidebar is collapsed.
hide_collapsed = []
# Which screens get a sidebar: "all" or "primary" (the main screen only).
screens = "all"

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

# Per-widget settings (Settings > Appearance > Sidebar writes these), for example:
# [widgets.clock]
# hours = "24"
"#;

pub struct Current(pub Mutex<Config>);

pub fn current(app: &AppHandle) -> Config {
    app.state::<Current>().0.lock().unwrap().clone()
}

/// A number from `[widgets.<widget>]`, for widgets whose behaviour lives in Rust;
/// `default` must match the one the widget declares in src/lib/cards/widgets.ts.
pub fn widget_number(app: &AppHandle, widget: &str, key: &str, default: f64) -> f64 {
    let current = app.state::<Current>();
    let cfg = current.0.lock().unwrap();
    cfg.widgets
        .get(widget)
        .and_then(|t| t.get(key))
        .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
        .unwrap_or(default)
}

/// Widget and setting names: lowercase words with `_` or `-` (they become TOML keys).
fn plain_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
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
    set_value(app, key, toml_edit::value(value))
}

/// Set a dotted key (`sidebar.cards`) in config.toml, keeping the user's comments and
/// layout, then apply it right away (the watcher's reload becomes a no-op).
pub fn set_value(app: &AppHandle, key: &str, value: toml_edit::Item) -> Result<(), String> {
    let path = paths::config_file();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    let parts: Vec<&str> = key.split('.').collect();
    let (last, tables) = parts.split_last().ok_or("empty key")?;
    let mut table = doc.as_table_mut();
    for t in tables {
        if !table.contains_key(t) {
            // Implicit, so a new [widgets.clock] doesn't also write an empty [widgets].
            let mut new = toml_edit::Table::new();
            new.set_implicit(true);
            table.insert(t, toml_edit::Item::Table(new));
        }
        table = table[*t].as_table_mut().ok_or_else(|| format!("{t} is not a table"))?;
    }
    // Keep a trailing comment on the line if there was one.
    let decor = table.get(last).and_then(|i| i.as_value()).map(|v| v.decor().clone());
    table[*last] = value;
    if let (Some(decor), Some(v)) = (decor, table[*last].as_value_mut()) {
        *v.decor_mut() = decor;
    }
    std::fs::write(&path, doc.to_string()).map_err(|e| e.to_string())?;
    reload(app);
    Ok(())
}

/// Settings window writes. Only known keys, with the type each one needs.
#[tauri::command]
pub fn config_set(app: AppHandle, key: String, value: serde_json::Value) -> Result<(), String> {
    use serde_json::Value as J;
    let item = match (key.as_str(), &value) {
        ("sidebar.expanded" | "notifications.toasts" | "feedback.enabled" | "startup.autostart", J::Bool(b)) => {
            toml_edit::value(*b)
        }
        ("theme" | "launcher.hotkey" | "launcher.search_url", J::String(s)) => toml_edit::value(s.as_str()),
        ("sidebar.screens", J::String(s)) if s == "all" || s == "primary" => toml_edit::value(s.as_str()),
        ("sidebar.cards" | "sidebar.bottom" | "sidebar.hide_collapsed", J::Array(list)) => {
            let mut array = toml_edit::Array::new();
            for v in list {
                array.push(v.as_str().ok_or("cards must be names")?);
            }
            toml_edit::value(array)
        }
        // widgets.<widget>.<setting>: a toggle, choice, number, text or list of strings.
        (k, v) if k.starts_with("widgets.") => {
            let parts: Vec<&str> = k.split('.').collect();
            if parts.len() != 3 || !parts[1..].iter().all(|p| plain_name(p)) {
                return Err(format!("can't set {key}"));
            }
            match v {
                J::Bool(b) => toml_edit::value(*b),
                J::String(s) if s.len() <= 200 => toml_edit::value(s.as_str()),
                // A list of strings (e.g. pinned app ids).
                J::Array(list) if list.len() <= 64 => {
                    let mut array = toml_edit::Array::new();
                    for item in list {
                        match item.as_str() {
                            Some(s) if s.len() <= 300 => array.push(s),
                            _ => return Err(format!("{key} takes a list of short strings")),
                        }
                    }
                    toml_edit::value(array)
                }
                J::Number(n) => match n.as_i64() {
                    Some(i) => toml_edit::value(i),
                    None => toml_edit::value(n.as_f64().ok_or("not a number")?),
                },
                _ => return Err(format!("can't set {key} to {value}")),
            }
        }
        _ => return Err(format!("can't set {key} to {value}")),
    };
    set_value(&app, &key, item)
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

/// Watch the whole config dir: config.toml, user.css, themes\*.json and widgets\.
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
            if paths.iter().any(|p| p.starts_with(paths::widgets_dir())) {
                crate::services::plugins::reload(&app);
            }
        }
    });
}
