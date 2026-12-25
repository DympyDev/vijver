//! `config.toml` (`%APPDATA%\vijver`): read, watched, and written (keeping comments)
//! where Vijver changes a setting.

pub mod recovery;

use crate::{hub, paths};
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: crate::locale::Language,
    /// Theme id: a bundled one (unthemed, light, dark, sepia, grayscale) or a
    /// file in themes\. Used unless `[appearance] follow_windows` is on.
    pub theme: String,
    /// The window manager the minimap works with: "auto" (LeopardWM, GlazeWM or komorebi,
    /// whichever runs, else Windows desktops), or one of "leopardwm", "glazewm", "komorebi",
    /// "windows".
    pub window_manager: String,
    pub appearance: AppearanceConfig,
    pub sidebar: SidebarConfig,
    pub displays: crate::displays::Preferences,
    pub launcher: LauncherConfig,
    pub overview: OverviewConfig,
    pub notifications: NotificationsConfig,
    pub feedback: FeedbackConfig,
    pub startup: StartupConfig,
    pub updates: UpdatesConfig,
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
    /// The profile in use: `cards`, `bottom` and `hide_collapsed` above are its layout.
    pub profile: String,
    /// Every profile's layout, `[sidebar.profiles.<name>]`. The one in use may be
    /// behind (the lists above are its layout); switching saves it first.
    pub profiles: BTreeMap<String, Layout>,
    /// Workspaces that bring a profile into use when they become the focused screen's
    /// active one, `[sidebar.workspace_profiles]`: a workspace's number as the minimap
    /// shows it ("1") or its name, to a profile's name.
    pub workspace_profiles: BTreeMap<String, String>,
    /// Windows monitor device name → pinned profile. Unpinned screens follow the active one.
    pub monitor_profiles: BTreeMap<String, String>,
}

/// A sidebar profile: which widgets show, in which stack and order, and which fold
/// away while collapsed. Widget settings are shared by every profile.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub cards: Vec<String>,
    pub bottom: Vec<String>,
    pub hide_collapsed: Vec<String>,
}

impl SidebarConfig {
    /// The widget is in the sidebar, in either stack.
    pub fn shows(&self, name: &str) -> bool {
        self.cards.iter().chain(&self.bottom).any(|c| c == name)
    }

    pub fn pinned(&self, device: &str) -> Option<&String> {
        let stable = crate::ipc::stable_key(device);
        stable.and_then(|id| self.monitor_profiles.get(&id))
            .or_else(|| self.monitor_profiles.iter().find(|(d, _)| d.eq_ignore_ascii_case(device)).map(|(_, p)| p))
    }

    pub fn pin(&self, device: &str, profile: Option<&str>) -> Option<Self> {
        if device.is_empty() || profile.is_some_and(|p| !self.profile_names().iter().any(|name| name == p)) { return None; }
        let mut next = self.clone();
        next.monitor_profiles.retain(|d, _| !d.eq_ignore_ascii_case(device));
        let id = crate::ipc::stable_key(device).unwrap_or_else(|| device.into());
        next.monitor_profiles.remove(&id);
        if let Some(name) = profile { next.monitor_profiles.insert(id, name.into()); }
        Some(next)
    }

    pub fn layout_for(&self, device: &str) -> Layout {
        self.pinned(device).filter(|p| **p != self.profile).and_then(|p| self.profiles.get(p))
            .cloned().unwrap_or_else(|| self.layout())
    }

    /// Keep a shared backend running while any attached sidebar needs it.
    fn names_for(&self, devices: &[String]) -> std::collections::BTreeSet<String> {
        devices.iter().flat_map(|device| {
            let layout = self.layout_for(device);
            layout.cards.into_iter().chain(layout.bottom)
        }).collect()
    }

    pub fn visible_names(&self) -> std::collections::BTreeSet<String> {
        let devices = hub::get::<Vec<String>>("sidebar-devices").unwrap_or_else(|| {
            if self.monitor_profiles.is_empty() { vec![String::new()] } else { Vec::new() }
        });
        self.names_for(&devices)
    }

    /// The layout in use.
    pub fn layout(&self) -> Layout {
        Layout { cards: self.cards.clone(), bottom: self.bottom.clone(), hide_collapsed: self.hide_collapsed.clone() }
    }

    fn with_layout(mut self, l: Layout) -> Self {
        self.cards = l.cards;
        self.bottom = l.bottom;
        self.hide_collapsed = l.hide_collapsed;
        self
    }

    /// Every profile's name, alphabetically (the one in use among them).
    pub fn profile_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.profiles.keys().cloned().collect();
        if !names.contains(&self.profile) {
            names.push(self.profile.clone());
        }
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    /// With the layout in use saved under its profile.
    fn saved(&self) -> Self {
        let mut s = self.clone();
        s.profiles.insert(s.profile.clone(), s.layout());
        s
    }

    /// Switched to profile `to` (the current layout saved first). None if it's the one in
    /// use or there's no such profile.
    pub fn switched(&self, to: &str) -> Option<Self> {
        if to == self.profile {
            return None;
        }
        let s = self.saved();
        let layout = s.profiles.get(to)?.clone();
        let mut s = s.with_layout(layout);
        s.profile = to.to_string();
        Some(s)
    }

    /// The profile `steps` away from the one in use, alphabetically, wrapping.
    pub fn stepped(&self, steps: i64) -> Option<Self> {
        let names = self.profile_names();
        let i = names.iter().position(|n| *n == self.profile)? as i64;
        let next = &names[(i + steps).rem_euclid(names.len() as i64) as usize];
        self.switched(next)
    }

    /// A new profile, a copy of the layout in use, switched to: "Profile 2", 3, … unless
    /// `name` is given and free.
    pub fn created(&self, name: Option<&str>) -> Self {
        let names = self.profile_names();
        let free = |n: &str| !n.trim().is_empty() && !names.iter().any(|x| x.eq_ignore_ascii_case(n.trim()));
        let name = match name.filter(|n| free(n)) {
            Some(n) => n.trim().to_string(),
            None => (2..).map(|i| format!("Profile {i}")).find(|n| free(n)).unwrap_or_default(),
        };
        let mut s = self.saved();
        s.profiles.insert(name.clone(), s.layout());
        s.profile = name;
        s
    }

    /// Profile `old` named `new`. None if `new` is empty or another profile's name.
    pub fn renamed(&self, old: &str, new: &str) -> Option<Self> {
        let new = new.trim();
        if new.is_empty() || self.profile_names().iter().any(|n| n != old && n.eq_ignore_ascii_case(new)) {
            return None;
        }
        let mut s = self.saved();
        let layout = s.profiles.remove(old)?;
        s.profiles.insert(new.to_string(), layout);
        if s.profile == old {
            s.profile = new.to_string();
        }
        for p in s.workspace_profiles.values_mut().chain(s.monitor_profiles.values_mut()).filter(|p| *p == old) {
            *p = new.to_string();
        }
        Some(s)
    }

    /// Without profile `name` (the next one taken into use if it was in use). None for
    /// the last profile.
    pub fn deleted(&self, name: &str) -> Option<Self> {
        let names = self.profile_names();
        if names.len() < 2 || !names.iter().any(|n| n == name) {
            return None;
        }
        let mut s = if self.profile == name {
            let i = names.iter().position(|n| n == name).unwrap_or(0);
            let next = names.iter().cycle().skip(i + 1).find(|n| *n != name)?.clone();
            self.switched(&next)?
        } else {
            self.saved()
        };
        s.profiles.remove(name);
        s.workspace_profiles.retain(|_, p| p != name);
        s.monitor_profiles.retain(|_, p| p != name);
        Some(s)
    }

    /// The workspaces linked to `profile`, numbers first in order, then names.
    pub fn workspaces_of(&self, profile: &str) -> Vec<String> {
        let mut keys: Vec<String> = self.workspace_profiles.iter().filter(|(_, p)| *p == profile).map(|(k, _)| k.clone()).collect();
        keys.sort_by_key(|k| (k.parse::<u64>().map_or(1, |_| 0), k.parse::<u64>().unwrap_or(0), k.to_lowercase()));
        keys
    }

    /// With exactly `workspaces` linked to `profile` (a workspace linked to another
    /// profile moves to this one). Blank entries are dropped.
    pub fn linked(&self, profile: &str, workspaces: &[String]) -> Self {
        let mut s = self.clone();
        s.workspace_profiles.retain(|_, p| p != profile);
        for w in workspaces.iter().map(|w| w.trim()).filter(|w| !w.is_empty()) {
            // One spelling per workspace: "web" replaces a "Web" linked elsewhere.
            s.workspace_profiles.retain(|k, _| !k.eq_ignore_ascii_case(w));
            s.workspace_profiles.insert(w.to_string(), profile.to_string());
        }
        s
    }

    /// The profile linked to workspace `index` (0-based; linked by its number, index + 1)
    /// or to its name. A name wins over a number.
    pub fn profile_for(&self, index: usize, name: Option<&str>) -> Option<&String> {
        let by_name = name.and_then(|n| self.workspace_profiles.iter().find(|(k, _)| k.eq_ignore_ascii_case(n.trim())).map(|(_, p)| p));
        by_name.or_else(|| self.workspace_profiles.get(&(index + 1).to_string())).filter(|p| self.profile_names().contains(p))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    /// Switch between `light` and `dark` with Windows' app mode instead of using `theme`.
    pub follow_windows: bool,
    /// The theme while Windows' apps are light, and while they're dark.
    pub light: String,
    pub dark: String,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self { follow_windows: false, light: "light".into(), dark: "dark".into() }
    }
}

impl Config {
    /// The theme to show, given Windows' app mode.
    pub fn active_theme(&self, windows_light: bool) -> &str {
        let a = &self.appearance;
        if !a.follow_windows {
            &self.theme
        } else if windows_light {
            &a.light
        } else {
            &a.dark
        }
    }

    /// The key that picking a theme writes: `theme`, or the slot of Windows' current
    /// mode while following it (so what's on screen is what was picked).
    pub fn theme_key(&self, windows_light: bool) -> &'static str {
        match (self.appearance.follow_windows, windows_light) {
            (false, _) => "theme",
            (true, true) => "appearance.light",
            (true, false) => "appearance.dark",
        }
    }
}

/// Windows' app mode as last published (light when unknown).
pub fn windows_light() -> bool {
    hub::get::<bool>("windows-light").unwrap_or(true)
}

/// The theme on screen now.
pub fn active_theme() -> String {
    let light = windows_light();
    with(|c| c.active_theme(light).to_string())
}

/// Use theme `id` (the editor saving it) in place of whichever theme is on screen.
pub fn use_theme(id: &str) -> Result<(), String> {
    let light = windows_light();
    let key = with(|c| c.theme_key(light));
    set_string(key, id)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub hotkey: String,
    /// Exact, single-word shortcuts for launcher commands.
    pub aliases: BTreeMap<String, String>,
    /// Web search fallback; `{query}` is replaced with the URL-encoded query.
    pub search_url: String,
    /// Apps left out of the launcher (their ids, as in launcher-history.json). A search
    /// that matches them lists them under Hidden, folded away.
    pub hidden: Vec<String>,
}

/// The workspace overview (overview.rs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverviewConfig {
    /// Opens and closes it; empty for none. Win+Tab is Windows' Task View, so
    /// Win+Shift+Tab by default.
    pub hotkey: String,
}

impl Default for OverviewConfig {
    fn default() -> Self {
        Self { hotkey: "Win+Shift+Tab".into() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationsConfig {
    /// Show new notifications in Vijver (inline in the expanded sidebar, as a toast
    /// beside the collapsed one). Windows still shows its own banners unless they're off.
    pub toasts: bool,
    /// Apps whose notifications Vijver leaves out (no card, toast or count): each an
    /// app's name as notifications show it ("Discord") or its AUMID. Windows still
    /// keeps them in its own notification center.
    pub ignore: Vec<String>,
}

impl NotificationsConfig {
    /// Whether a notification from this app (display name, AUMID) is left out.
    pub fn ignores(&self, app: &str, aumid: &str) -> bool {
        self.ignore.iter().any(|i| {
            let i = i.trim();
            !i.is_empty() && (i.eq_ignore_ascii_case(app.trim()) || i.eq_ignore_ascii_case(aumid))
        })
    }
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self { toasts: true, ignore: Vec::new() }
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
    /// Vijver's folder in the user's Path (services/cli_path.rs).
    pub path: bool,
}

/// Updates for Vijver itself (services/self_update.rs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatesConfig {
    /// Look for a new release on GitHub at start and every few hours.
    pub check: bool,
    /// Offer pre-releases (0.3.0-beta.1) too.
    pub prerelease: bool,
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        Self { check: true, prerelease: false }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: crate::locale::Language::default(),
            theme: "unthemed".into(),
            window_manager: "auto".into(),
            appearance: AppearanceConfig::default(),
            sidebar: SidebarConfig::default(),
            displays: Default::default(),
            launcher: LauncherConfig::default(),
            overview: OverviewConfig::default(),
            notifications: NotificationsConfig::default(),
            feedback: FeedbackConfig::default(),
            startup: StartupConfig::default(),
            updates: UpdatesConfig::default(),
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
            profile: "Default".into(),
            profiles: BTreeMap::new(),
            workspace_profiles: BTreeMap::new(),
            monitor_profiles: BTreeMap::new(),
        }
    }
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self { hotkey: "Alt+Space".into(), search_url: "https://www.google.com/search?q={query}".into(), hidden: Vec::new(), aliases: BTreeMap::new() }
    }
}

/// Read the current config in place without cloning it.
pub fn with<R>(f: impl FnOnce(&Config) -> R) -> R {
    hub::with::<Config, _>("config", |c| match c {
        Some(c) => f(c),
        None => f(&Config::default()),
    })
}

pub fn current() -> Config {
    hub::get::<Config>("config").unwrap_or_default()
}

/// Whether `name` is currently shown in either sidebar stack (without cloning `Config`).
pub fn sidebar_shows(name: &str) -> bool {
    with(|c| c.sidebar.visible_names().contains(name))
}

/// A number from `[widgets.<widget>]`; `default` must match the widget's own.
pub fn widget_number(widget: &str, key: &str, default: f64) -> f64 {
    with(|c| {
        c.widgets
            .get(widget)
            .and_then(|t| t.get(key))
            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
            .unwrap_or(default)
    })
}

fn apply_extra_cards(cfg: &mut Config) {
    // VIJVER_EXTRA_CARDS=docker,weather adds cards to the top stack in memory only
    // (testing a card without touching config.toml).
    if let Some(extra) = std::env::var_os("VIJVER_EXTRA_CARDS") {
        for name in extra.to_string_lossy().split(',').map(str::trim).filter(|n| !n.is_empty()) {
            if !cfg.sidebar.shows(name) {
                cfg.sidebar.cards.push(name.to_string());
            }
        }
    }
}

/// Validate saved data identically on startup, reload, edit, import and recovery.
/// Missing optional assets are diagnosed separately so users can reinstall them.
pub fn validate(text: &str) -> Result<Config, String> {
    let c: Config = toml::from_str(text).map_err(|e| e.to_string())?;
    if c.window_manager != "auto" && crate::services::wm::Kind::from_id(&c.window_manager).is_none() {
        return Err("window_manager must be auto, windows, leopardwm, glazewm or komorebi.".into());
    }
    let s = &c.sidebar;
    if !matches!(s.screens.as_str(), "all" | "primary") {
        return Err("sidebar.screens must be all or primary.".into());
    }
    let safe_name = |n: &str| !n.trim().is_empty() && n != "." && n != ".." && !n.contains(['/', '\\', ':', '\0']);
    for (key, id) in [("theme", &c.theme), ("appearance.light", &c.appearance.light), ("appearance.dark", &c.appearance.dark)] {
        if !safe_name(id) { return Err(format!("{key} must name a theme, without a path.")); }
    }
    for (id, setup) in &c.displays.setups {
        let keys: Vec<_> = setup.monitors.keys().cloned().collect();
        if setup.name.trim().is_empty() || setup.name.chars().count() > 64 || keys.is_empty()
            || keys.iter().any(|k| k.len() != 16 || u64::from_str_radix(k, 16).is_err())
            || keys.join("-") != *id
            || setup.pins.iter().any(|(key, name)| !setup.monitors.contains_key(key) || !s.profile_names().contains(name)) {
            return Err(format!("Check display layout {id}, its monitor IDs and sidebar profiles."));
        }
    }
    if c.displays.monitors.keys().any(|k| k.len() != 16 || u64::from_str_radix(k, 16).is_err()) {
        return Err("Check the monitor IDs in displays.monitors.".into());
    }
    for (_, m) in c.displays.all_monitors() {
        if m.theme.as_ref().is_some_and(|id| !safe_name(id)) { return Err("Choose a display theme without a path.".into()); }
        if m.width.is_some_and(|w| !(156..=240).contains(&w)) { return Err("Display widths must be 156–240.".into()); }
    }
    let names = s.profile_names();
    let mut seen = std::collections::BTreeSet::new();
    for name in &names {
        if name.trim().is_empty() || !seen.insert(name.to_ascii_lowercase()) {
            return Err("Sidebar profile names must be nonempty and unique.".into());
        }
    }
    for (key, links) in [("workspace_profiles", &s.workspace_profiles), ("monitor_profiles", &s.monitor_profiles)] {
        let mut keys = std::collections::BTreeSet::new();
        for (target, profile) in links {
            if target.trim().is_empty() || !keys.insert(target.trim().to_ascii_lowercase()) || !names.contains(profile) {
                return Err(format!("Check sidebar.{key}. Each target must be unique and refer to an existing profile ({target} → {profile})."));
            }
        }
    }
    for (profile, layout) in s.profiles.iter().chain(std::iter::once((&s.profile, &s.layout()))) {
        let mut cards = std::collections::BTreeSet::new();
        for id in layout.cards.iter().chain(&layout.bottom) {
            if !safe_name(id) || !cards.insert(id.to_ascii_lowercase()) {
                return Err(format!("Check profile {profile}. Widget names must be unique and contain no paths ({id})."));
            }
        }
    }
    for (name, target) in &c.launcher.aliases {
        if !name.starts_with(|c: char| c.is_ascii_lowercase()) || name.len() > 40 || name == "widget"
            || !name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-')) {
            return Err(format!("Invalid launcher alias '{name}'. Use a lowercase letter followed by lowercase letters, digits, - or _ (40 characters total). The name widget is reserved."));
        }
        if target.trim().is_empty() || target.len() > 512 || target.contains(char::is_control) {
            return Err(format!("Give launcher alias '{name}' a single-line command of up to 512 bytes."));
        }
    }
    let url = &c.launcher.search_url;
    if !url.contains("{query}") || url.contains(char::is_whitespace) || url.contains('\\')
        || !url.split_once("://").is_some_and(|(_, tail)| {
            let host = tail.split(['/', '?', '#']).next().unwrap_or_default();
            !host.is_empty() && !host.contains("{query}")
        })
        || !url::Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host()) {
        return Err("launcher.search_url must be an HTTP or HTTPS address containing {query} after the host.".into());
    }
    // Use the same parser as the Windows global shortcut registration,
    // including equivalent modifiers (e.g. Win and Super).
    let shortcut = |key: &str, value: &str| {
        nsh_core::keymap::Keystroke::parse_with(value, false).map_err(|e| format!("{key}: {e}"))
    };
    let launch = shortcut("launcher.hotkey", &c.launcher.hotkey)?;
    if !c.overview.hotkey.is_empty() && shortcut("overview.hotkey", &c.overview.hotkey)? == launch {
        return Err("Choose distinct launcher and overview shortcuts, or leave the overview shortcut empty.".into());
    }
    Ok(c)
}

fn parse(text: &str) -> Result<Config, String> {
    let mut cfg = validate(text)?;
    apply_extra_cards(&mut cfg);
    Ok(cfg)
}

const INITIAL: &str = "# Vijver settings. Changes apply when you save this file.\n\
                       # https://vijver-shell.app/reference/configuration/\n";

/// Only the process that actually creates the settings file welcomes the user.
fn prepare(dir: &Path) -> std::io::Result<bool> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join("config.toml");
    let mut created = false;
    if !path.try_exists()? {
        match paths::write_atomic(&path, INITIAL.as_bytes(), false) {
            Ok(()) => created = true,
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    }
    for folder in ["widgets", "themes", "widget-data"] {
        std::fs::create_dir_all(dir.join(folder))?;
    }
    Ok(created)
}

static WELCOME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn take_welcome() -> bool {
    WELCOME.swap(false, std::sync::atomic::Ordering::Relaxed)
}

pub fn init() {
    let dir = paths::config_dir();
    match prepare(&dir) {
        Ok(created) => WELCOME.store(created, std::sync::atomic::Ordering::Relaxed),
        Err(e) => log::warn!("can't prepare {}: {e}", dir.display()),
    }
    // Subscribe before reading so even a save during startup is observed.
    let (tx, rx) = std::sync::mpsc::channel();
    let watcher = notify::recommended_watcher(tx).and_then(|mut w| {
        w.watch(&dir, RecursiveMode::NonRecursive)?;
        Ok(w)
    });
    reload();
    let watcher = match watcher {
        Ok(w) => w,
        Err(e) => {
            log::warn!("can't watch {}: {e}", dir.display());
            return;
        }
    };
    std::thread::spawn(move || {
        let _watcher = watcher;
        while let Ok(event) = rx.recv() {
            let Ok(event) = event else { continue };
            // Widget consent (another Vijver, a debug build, may change it too).
            if event.paths.iter().any(|p| p.file_name().is_some_and(|n| n == "widget-consent.json")) {
                crate::widgets::publish_consents();
                continue;
            }
            if !event.paths.iter().any(|p| p.file_name().is_some_and(|n| n == "config.toml")) {
                continue;
            }
            // Editors save in several steps: settle first.
            std::thread::sleep(Duration::from_millis(120));
            if rx.try_iter().flatten().any(|e| e.paths.iter().any(|p| p.file_name().is_some_and(|n| n == "widget-consent.json"))) {
                crate::widgets::publish_consents();
            }
            reload();
        }
    });
}

/// Read config.toml again and publish it if it changed (the watcher, and `ipc config
/// reload` for when a change didn't reach it, as on some network drives). Everything that
/// depends on it follows the published config: the theme, the launcher hotkey, autostart.
pub fn reload() {
    let _guard = EDIT_LOCK.lock().unwrap();
    let result = std::fs::read_to_string(paths::config_file()).map_err(|e| e.to_string()).and_then(|text| {
        let next = parse(&text)?;
        recovery::remember(&paths::config_dir(), &text);
        Ok(next)
    });
    let _ = publish_result(result);
}

fn connected() -> String { hub::get::<String>("display-set").unwrap_or_default() }

fn publish_active(base: Config) {
    let next = crate::displays::activate(base, &connected());
    if hub::get::<Config>("config").as_ref() != Some(&next) {
        hub::publish("config", &next);
    }
}

/// Display events only change the effective snapshot. No config file rewrite,
/// no filesystem watcher feedback and no loss of the last valid configuration.
pub fn connect_displays(ids: String) {
    let _guard = EDIT_LOCK.lock().unwrap();
    if connected() == ids { return; }
    hub::publish("display-set", &ids);
    if let Some(base) = hub::get::<Config>("base-config") { publish_active(base); }
}

/// An unreadable or invalid file never replaces the last good snapshot. With no
/// snapshot yet the UI has defaults, but PATH and autostart wait for a valid file.
fn publish_result(result: Result<Config, String>) -> Result<(), String> {
    match result {
        Ok(next) => {
            hub::publish("base-config", &next);
            publish_active(next);
            hub::publish("config-error", &String::new());
            Ok(())
        }
        Err(e) => {
            log::warn!("config.toml: {e}");
            hub::publish("config-error", &e);
            Err(e)
        }
    }
}

/// Set one top-level string key (e.g. `theme`) without disturbing comments or layout.
pub fn set_string(key: &str, value: &str) -> Result<(), String> {
    set_value(key, toml_edit::value(value))
}

/// Set a dotted key (`sidebar.cards`) in config.toml, keeping the user's comments and
/// layout, then publish it at once (the watcher's reload is then
/// a no-op).
pub fn set_value(key: &str, value: toml_edit::Item) -> Result<(), String> {
    edit(|doc| put(doc, key, value))
}

/// Serializes concurrent read-modify-write edits to config.toml.
static EDIT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Change config.toml in one read and one write (changes made apart, at once, would
/// each write the whole file and lose the other's), then publish it.
pub fn edit(f: impl FnOnce(&mut toml_edit::DocumentMut) -> Result<(), String>) -> Result<(), String> {
    let _guard = EDIT_LOCK.lock().unwrap();
    publish_result(edit_file(&paths::config_file(), f))
}

fn edit_file(path: &Path, f: impl FnOnce(&mut toml_edit::DocumentMut) -> Result<(), String>) -> Result<Config, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    f(&mut doc)?;
    let out = doc.to_string();
    let next = parse(&out)?;
    if out != text {
        let folder = path.parent().ok_or("Missing settings directory")?;
        paths::write_atomic(path, out.as_bytes(), true).map_err(|e| e.to_string())?;
        // Keep the old bytes in memory through the swap so a blocked write
        // changes neither history nor the user's file.
        if validate(&text).is_ok() { recovery::remember(folder, &text); }
        recovery::remember(folder, &out);
    }
    Ok(next)
}

/// Set a dotted key in `doc`, keeping a trailing comment on its line.
pub(crate) fn put(doc: &mut toml_edit::DocumentMut, key: &str, value: toml_edit::Item) -> Result<(), String> {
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
    let decor = table.get(last).and_then(|i| i.as_value()).map(|v| v.decor().clone());
    table[*last] = value;
    if let (Some(decor), Some(v)) = (decor, table[*last].as_value_mut()) {
        *v.decor_mut() = decor;
    }
    Ok(())
}

fn strings(list: &[String]) -> toml_edit::Item {
    toml_edit::value(list.iter().map(String::as_str).collect::<toml_edit::Array>())
}

// ---------- sidebar profiles ----------

/// Write a changed `[sidebar]` profile set: the layout in use, which profile that is,
/// and every profile under `[sidebar.profiles.<name>]`, in one write.
pub fn change_profiles(f: impl FnOnce(&SidebarConfig) -> Option<SidebarConfig>) -> Result<(), String> {
    edit(|doc| {
        // Compute the change from the same file snapshot we will overwrite,
        // under EDIT_LOCK, including edits the watcher hasn't delivered yet.
        let base = toml::from_str::<Config>(&doc.to_string()).map_err(|e| e.to_string())?;
        let effective = crate::displays::activate(base.clone(), &connected());
        let now = effective.sidebar;
        let Some(mut s) = f(&now) else { return Ok(()) };
        let (before, after) = (now.profile_names(), s.profile_names());
        for (id, setup) in &base.displays.setups {
            let mut revised = setup.clone();
            if effective.displays.active.as_ref() == Some(id) {
                revised.pins = s.monitor_profiles.clone();
                s.monitor_profiles = base.sidebar.monitor_profiles.clone();
                crate::displays::relink(&mut s.monitor_profiles, &before, &after);
            }
            crate::displays::relink(&mut revised.pins, &before, &after);
            if revised != *setup { crate::displays::write_setup(doc, id, &revised)?; }
        }
        if s.profile != now.profile {
            log::info!("sidebar profile: {}", s.profile);
        }
        put(doc, "sidebar.cards", strings(&s.cards))?;
        put(doc, "sidebar.bottom", strings(&s.bottom))?;
        put(doc, "sidebar.hide_collapsed", strings(&s.hide_collapsed))?;
        put(doc, "sidebar.profile", toml_edit::value(s.profile.as_str()))?;
        let mut all = toml_edit::Table::new();
        all.set_implicit(true);
        for (name, l) in &s.profiles {
            let mut t = toml_edit::Table::new();
            t.insert("cards", strings(&l.cards));
            t.insert("bottom", strings(&l.bottom));
            t.insert("hide_collapsed", strings(&l.hide_collapsed));
            all.insert(name, toml_edit::Item::Table(t));
        }
        let sidebar = doc["sidebar"].as_table_mut().ok_or("sidebar is not a table")?;
        sidebar.insert("profiles", toml_edit::Item::Table(all));
        if s.monitor_profiles.is_empty() {
            sidebar.remove("monitor_profiles");
        } else {
            let mut pins = toml_edit::Table::new();
            for (device, profile) in &s.monitor_profiles {
                pins.insert(device, toml_edit::value(profile.as_str()));
            }
            sidebar.insert("monitor_profiles", toml_edit::Item::Table(pins));
        }
        if s.workspace_profiles.is_empty() {
            sidebar.remove("workspace_profiles");
        } else {
            let mut links = toml_edit::Table::new();
            for (workspace, profile) in &s.workspace_profiles {
                links.insert(workspace, toml_edit::value(profile.as_str()));
            }
            sidebar.insert("workspace_profiles", toml_edit::Item::Table(links));
        }
        Ok(())
    })
}

/// Take profile `name` into use (from the overlay, the widget, the launcher, IPC).
pub fn use_profile(name: &str) -> Result<(), String> {
    change_profiles(|s| s.switched(name))
}

#[cfg(test)]
// The watcher runs for the life of the process. Give each test a private
// hub and APPDATA without changing the environment of any concurrent test.
pub(crate) fn in_private_process() -> bool {
    const CHILD: &str = "VIJVER_TEST_CONFIG_DIR";
    if let Some(dir) = std::env::var_os(CHILD) {
        assert_eq!(Some(dir), std::env::var_os("APPDATA"));
        assert!(!paths::config_dir().exists());
        return true;
    }
    let temp = paths::TestDir::new();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
        .env(CHILD, temp.as_os_str())
        .env("APPDATA", temp.as_os_str())
        .env("LOCALAPPDATA", temp.as_os_str())
        .env_remove("VIJVER_EXTRA_CARDS")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(temp.join("vijver/config.toml").is_file());
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_startup_does_not_publish_default_registry_settings() {
        if !in_private_process() {
            return;
        }
        std::fs::create_dir_all(paths::config_dir()).unwrap();
        let invalid = "theme = 123\n[startup]\npath = true\n";
        std::fs::write(paths::config_file(), invalid).unwrap();
        init();
        assert_eq!(std::fs::read_to_string(paths::config_file()).unwrap(), invalid);
        assert!(hub::get::<Config>("config").is_none());
        assert!(hub::get::<String>("config-error").is_some_and(|e| !e.is_empty()));
        std::fs::write(paths::config_file(), "[startup]\npath = true\n").unwrap();
        reload();
        assert!(current().startup.path);
        assert_eq!(hub::get::<String>("config-error").as_deref(), Some(""));
    }

    #[test]
    fn first_run_watches_edits_and_preserves_last_good_settings() {
        if !in_private_process() {
            return;
        }
        let path = paths::config_file();
        init();
        assert!(take_welcome());
        assert!(!take_welcome(), "a second screen must not reopen setup");
        assert!(paths::widgets_dir().is_dir());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), INITIAL);
        assert_eq!(hub::get::<Config>("config"), Some(Config::default()));
        set_string("theme", "sepia").unwrap();
        assert!(!prepare(&paths::config_dir()).unwrap());
        assert_eq!(parse(&std::fs::read_to_string(&path).unwrap()).unwrap().theme, "sepia");

        let wait_for = |condition: fn() -> bool| {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while !condition() {
                assert!(std::time::Instant::now() < deadline, "config watcher timed out");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let good = "theme = 'dark'\n[startup]\nautostart = true\npath = true\n";
        std::fs::write(&path, good).unwrap();
        wait_for(|| current().theme == "dark");
        let before = current();
        assert!(before.startup.autostart && before.startup.path);
        std::fs::write(&path, format!("{good}[feedback]\nenabled = 'bad'\n")).unwrap();
        wait_for(|| hub::get::<String>("config-error").is_some_and(|e| !e.is_empty()));
        assert_eq!(current(), before);
        assert!(set_string("theme", "light").is_err());
        assert_eq!(current(), before);
        std::fs::write(&path, "[").unwrap();
        reload();
        assert_eq!(current(), before);
        std::fs::remove_file(&path).unwrap();
        reload();
        assert_eq!(current(), before);
        std::fs::write(&path, "theme = 'light'\n").unwrap();
        wait_for(|| current().theme == "light" && hub::get::<String>("config-error").is_some_and(|e| e.is_empty()));
    }

    #[test]
    fn validates_before_replacing_and_never_treats_a_read_error_as_empty() {
        let dir = paths::TestDir::new();
        let path = dir.join("config.toml");
        let original = "theme = 'light' # keep this\n";
        std::fs::write(&path, original).unwrap();
        assert!(paths::write_atomic(&path, INITIAL.as_bytes(), false).is_err());
        assert!(edit_file(&path, |doc| put(doc, "startup.path", toml_edit::value("oops"))).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        let next = edit_file(&path, |doc| put(doc, "theme", toml_edit::value("dark"))).unwrap();
        assert_eq!(next.theme, "dark");
        assert!(std::fs::read_to_string(&path).unwrap().contains("# keep this"));
        std::fs::write(&path, [0xff]).unwrap();
        assert!(edit_file(&path, |_| panic!("edit ran after a read error")).is_err());
        assert_eq!(std::fs::read(path).unwrap(), [0xff]);
    }

    #[test]
    fn blocked_atomic_replace_preserves_original_and_cleans_up() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};
        let dir = paths::TestDir::new();
        let path = dir.join("config.toml");
        let original = "theme = 'sepia'\n";
        std::fs::write(&path, original).unwrap();
        // Allow direct writes but prevent the final rename.
        let _lock = std::fs::OpenOptions::new().read(true).share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0).open(&path).unwrap();
        assert!(edit_file(&path, |doc| put(doc, "theme", toml_edit::value("light"))).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), 1);
    }

    #[test]
    fn concurrent_profile_edits_preserve_unpublished_changes() {
        if !in_private_process() { return; }
        prepare(&paths::config_dir()).unwrap();
        reload();
        std::fs::write(paths::config_file(), "[sidebar]\ncards = ['clock']\n").unwrap();
        let edits: Vec<_> = (0..5).map(|_| std::thread::spawn(|| change_profiles(|s| Some(s.created(None))).unwrap())).collect();
        for edit in edits { edit.join().unwrap(); }
        let sidebar = current().sidebar;
        assert_eq!(sidebar.profile_names().len(), 6);
        assert_eq!(sidebar.cards, ["clock"]);
    }

    #[test]
    fn rejects_invalid_semantics_and_retains_last_good_state() {
        if !in_private_process() { return; }
        prepare(&paths::config_dir()).unwrap();
        reload();
        let good = current();
        for bad in ["window_manager='typo'", "[sidebar]\nscreens='left'", "theme='../x'",
            "[sidebar]\ncards=['clock']\nbottom=['clock']", "[sidebar.profiles.Work]\ncards=['../widget']",
            "[sidebar.monitor_profiles]\nleft='Oops'", "[sidebar.workspace_profiles]\n'1'='Unknown'",
            "[launcher]\nsearch_url='bad'", "[launcher]\nsearch_url='https://?q={query}'",
            "[launcher]\nsearch_url='https://example.com:invalid/{query}'", "[launcher]\nhotkey='Ctrl+Ctrl+A'",
            "[overview]\nhotkey='Space+Alt'", "[overview]\nhotkey='Option+Space'"] {
            std::fs::write(paths::config_file(), bad).unwrap();
            reload();
            assert_eq!(current(), good, "{bad}");
            assert!(!hub::get::<String>("config-error").unwrap().is_empty(), "{bad}");
        }
        std::fs::write(paths::config_file(), INITIAL).unwrap();
        reload();
        assert!(set_string("launcher.hotkey", "NoSuchKey").is_err());
        assert_eq!(std::fs::read_to_string(paths::config_file()).unwrap(), INITIAL);
        assert_eq!(current(), good);
        assert!(validate("theme='missing-but-installable'\n[overview]\nhotkey=''").is_ok());
    }

    #[test]
    fn switching_display_sets_is_read_only_and_profile_edits_stay_scoped() {
        use crate::displays::{key, save_setup};
        if !in_private_process() { return; }
        prepare(&paths::config_dir()).unwrap();
        reload();
        let id = key(1);
        connect_displays(id.clone());
        change_profiles(|s| Some(s.created(Some("Work")))).unwrap();
        change_profiles(|s| s.pin(&id, Some("Work"))).unwrap();
        save_setup("Desk".into(), vec![(1, true, id.clone())]).unwrap();
        assert_eq!(current().displays.active.as_ref(), Some(&id));
        change_profiles(|s| s.pin(&id, Some("Default"))).unwrap();
        let edge = format!("displays.setups.{id}.monitors.{id}.edge");
        set_string(&edge, "right").unwrap();
        assert!(current().displays.right(1));
        assert_eq!(current().sidebar.pinned(&id).unwrap(), "Default");
        let text = std::fs::read_to_string(paths::config_file()).unwrap();
        connect_displays(format!("{id}-{}", key(2)));
        assert!(!current().displays.right(1));
        assert_eq!(current().sidebar.pinned(&id).unwrap(), "Work");
        assert_eq!(std::fs::read_to_string(paths::config_file()).unwrap(), text);
        change_profiles(|s| s.renamed("Default", "Home")).unwrap();
        connect_displays(id.clone());
        assert_eq!(current().sidebar.pinned(&id).unwrap(), "Home");
        set_value(&edge, toml_edit::Item::None).unwrap();
        assert!(!current().displays.right(1));
        set_value(&format!("displays.setups.{id}"), toml_edit::Item::None).unwrap();
        assert!(current().displays.active.is_none());
        assert_eq!(current().sidebar.pinned(&id).unwrap(), "Work");
    }

    #[test]
    fn pinned_screens_keep_their_own_stacks_and_follow_profile_edits() {
        if !in_private_process() { return; }
        prepare(&paths::config_dir()).unwrap();
        reload();
        let left = r"\\.\DISPLAY1";
        change_profiles(|s| Some(s.created(Some("Work")))).unwrap();
        change_profiles(|s| s.pin(left, Some("Work"))).unwrap();
        set_value("sidebar.cards", strings(&["weather".into()])).unwrap();
        assert_eq!(current().sidebar.layout_for(left).cards, ["weather"]);
        use_profile("Default").unwrap();
        reload();
        let s = current().sidebar;
        assert!(s.layout_for("right").cards.contains(&"clock".into()));
        assert_eq!(s.layout_for(&left.to_lowercase()).cards, ["weather"]);
        assert!(s.names_for(&[left.into(), "right".into()]).contains("weather"));
        assert!(!s.names_for(&["right".into()]).contains("weather"));
        let renamed = s.renamed("Work", "Focus").unwrap();
        assert_eq!(renamed.pinned(left).unwrap(), "Focus");
        assert!(renamed.deleted("Focus").unwrap().pinned(left).is_none());
        assert_eq!(s.pin(left, None).unwrap().layout_for(left), s.layout());
    }

    #[test]
    fn links_workspaces_to_profiles() {
        let v = |names: &[&str]| names.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let s = SidebarConfig::default().created(Some("Work")).created(Some("Home"));
        let s = s.linked("Work", &v(&["3", "1", " Code ", ""])).linked("Home", &v(&["2", "code"]));
        // "code" moved to Home (one spelling per workspace); numbers sort first.
        assert_eq!(s.workspaces_of("Work"), v(&["1", "3"]));
        assert_eq!(s.workspaces_of("Home"), v(&["2", "code"]));
        // By number (index + 1), or by name, which wins.
        assert_eq!(s.profile_for(0, None).map(String::as_str), Some("Work"));
        assert_eq!(s.profile_for(2, Some("Code")).map(String::as_str), Some("Home"));
        assert_eq!(s.profile_for(4, None), None);
        // Links follow a rename and go with a deleted profile.
        let renamed = s.renamed("Work", "Office").unwrap();
        assert_eq!(renamed.workspaces_of("Office"), v(&["1", "3"]));
        let deleted = renamed.deleted("Office").unwrap();
        assert!(deleted.workspaces_of("Office").is_empty() && deleted.profile_for(0, None).is_none());
        assert_eq!(deleted.workspaces_of("Home"), v(&["2", "code"]));
    }

    #[test]
    fn profiles_switch_create_rename_and_delete() {
        let v = |names: &[&str]| names.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let s = SidebarConfig { cards: v(&["clock", "media"]), ..Default::default() };
        assert_eq!(s.profile_names(), v(&["Default"]));
        // A new profile copies the layout in use and takes over.
        let mut work = s.created(Some("Work"));
        assert_eq!(work.profile, "Work");
        assert_eq!(work.profile_names(), v(&["Default", "Work"]));
        work.cards = v(&["clock", "docker"]);
        // Switching saves the layout in use first, then loads the other.
        let home = work.switched("Default").unwrap();
        assert_eq!(home.cards, v(&["clock", "media"]));
        assert_eq!(home.profiles["Work"].cards, v(&["clock", "docker"]));
        assert_eq!(home.switched("Work").unwrap().cards, v(&["clock", "docker"]));
        assert!(home.switched("Default").is_none());
        assert!(home.switched("Nope").is_none());
        assert_eq!(home.stepped(1).unwrap().profile, "Work");
        assert_eq!(home.stepped(-1).unwrap().profile, "Work");
        // Unnamed new profiles count up; names stay unique.
        assert_eq!(home.created(None).profile, "Profile 2");
        assert_eq!(home.created(Some("work")).profile, "Profile 2");
        // Renaming the one in use keeps it in use.
        let renamed = home.renamed("Default", "Home").unwrap();
        assert_eq!((renamed.profile.as_str(), renamed.profile_names()), ("Home", v(&["Home", "Work"])));
        assert!(home.renamed("Default", "work").is_none());
        assert!(home.renamed("Default", " ").is_none());
        // Deleting the one in use takes the next into use; the last one stays.
        let left = home.deleted("Default").unwrap();
        assert_eq!((left.profile.as_str(), left.cards.clone()), ("Work", v(&["clock", "docker"])));
        assert_eq!(left.profile_names(), v(&["Work"]));
        assert!(left.deleted("Work").is_none());
    }

    #[test]
    fn ignores_apps_by_name_or_aumid() {
        let c: Config = toml::from_str("[notifications]\nignore = [\"Discord\", \"Microsoft.Office.OUTLOOK.EXE.15\", \"\"]").unwrap();
        let n = c.notifications;
        assert!(n.ignores("discord", "com.squirrel.Discord.Discord"));
        assert!(n.ignores("Outlook", "Microsoft.Office.OUTLOOK.EXE.15"));
        assert!(!n.ignores("Teams", "MSTeams_8wekyb3d8bbwe!MSTeams"));
        assert!(!n.ignores("", ""));
        assert!(n.toasts);
    }

    #[test]
    fn choosing_a_theme_writes_only_the_active_mode() {
        if !in_private_process() { return; }
        prepare(&paths::config_dir()).unwrap();
        std::fs::write(paths::config_file(), "theme='sepia'\n[appearance]\nfollow_windows=true\nlight='light'\ndark='dark'").unwrap();
        reload();
        hub::publish("windows-light", &false);
        use_theme("grayscale").unwrap();
        assert_eq!(current().appearance.dark, "grayscale");
        assert_eq!(current().appearance.light, "light");
        assert_eq!(current().theme, "sepia");
    }

    #[test]
    fn picks_the_theme_for_windows_mode() {
        let mut c: Config = toml::from_str("theme = \"hazel\"").unwrap();
        assert_eq!(c.active_theme(true), "hazel");
        assert_eq!(c.theme_key(false), "theme");
        c = toml::from_str("theme = \"hazel\"\n[appearance]\nfollow_windows = true\ndark = \"north\"").unwrap();
        assert_eq!(c.active_theme(true), "light");
        assert_eq!(c.active_theme(false), "north");
        assert_eq!(c.theme_key(true), "appearance.light");
        assert_eq!(c.theme_key(false), "appearance.dark");
    }
}
