//! The launcher (Pond: Vicinae on Mod+Space; here `[launcher] hotkey`, Alt+Space by
//! default).
//!
//! Start-menu apps with fuzzy search and frecency (`launcher-history.json`), a calculator, lock / sleep / restart / shut down / sign out, Vijver
//! commands and themes, and web search. A popup window centred on the screen with the
//! focused window, a little above the middle; made fresh each time it opens (NSH
//! windows open fast enough that no warm hidden window is needed), and it gives the
//! focus back on Escape.
//!
//! Each result has an action panel (Ctrl+K, a right click, or Actions in the footer):
//! its own action, then run as administrator (Ctrl+Shift+Enter) and open file location
//! for desktop apps, pin to the Shortcuts widget, remove from recent (Ctrl+Del), hide
//! (Ctrl+H) and uninstall. Ctrl+N / Ctrl+P (and Ctrl+J) move through the list.

pub mod search;
mod windows_list;
mod widget_commands;
mod quick;
mod aliases;
pub(crate) mod extensions;

use std::cell::Cell;

use nsh_core::desktop::{WindowAttributes, WindowCloseCause, WindowKind, WindowLevel, WindowPosition};
use nsh_core::element::desktop::{current_window, displays, register_global_shortcut, window};
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::config::Config;
use crate::hub;
use crate::services::apps::{self, App, Use};
use crate::ui::*;
use search::{boost_at, calculate, format_number, now_secs, score_all};

const WIDTH: f32 = 750.0;
const HEIGHT: f32 = 474.0;
const ROW: f32 = 44.0;
const SECTION: f32 = 28.0;

#[derive(Clone, Copy, PartialEq)]
struct Open {
    /// Its top left corner, in screen points.
    at: Point<Points>,
    /// The window that had the focus, to give it back.
    previous: isize,
    /// Bumps each time it opens (a fresh window, a fresh query).
    revision: u32,
}

thread_local! {
    static OPEN: Cell<Option<Signal<Option<Open>>>> = const { Cell::new(None) };
    static REVISION: Cell<u32> = const { Cell::new(0) };
}

fn state() -> Signal<Option<Open>> {
    OPEN.with(|c| match c.get() {
        Some(s) => s,
        None => {
            let s = Owner::detached().run(|| signal(None));
            c.set(Some(s));
            s
        }
    })
}

// ---------- opening and closing ----------

/// Centred on the screen with the focused window, 2/5 of the way down (Vicinae, Raycast).
fn position() -> Point<Points> {
    let fg = crate::win::foreground();
    let device = crate::win::monitor_device(windows::Win32::Foundation::HWND(fg as *mut _));
    let all = displays();
    // VIJVER_LAUNCHER_PRIMARY=1 keeps it on the primary screen (testing).
    let primary_only = std::env::var_os("VIJVER_LAUNCHER_PRIMARY").is_some();
    let display = (!primary_only).then(|| crate::ipc::display_of(&device)).flatten()
        .and_then(|id| all.iter().find(|d| d.id.0 == id).cloned())
        .or_else(|| all.iter().find(|d| d.primary).cloned())
        .or_else(|| all.first().cloned());
    let Some(d) = display else { return Point { x: px(0.0), y: px(0.0) } };
    let b = d.visible_bounds;
    Point { x: px(b.origin.x.0 + (b.size.width.0 - WIDTH) / 2.0), y: px(b.origin.y.0 + (b.size.height.0 - HEIGHT) * 2.0 / 5.0) }
}

pub fn show() {
    let s = state();
    if s.get_untracked().is_some() {
        return;
    }
    let revision = REVISION.with(|r| {
        r.set(r.get() + 1);
        r.get()
    });
    s.set(Some(Open { at: position(), previous: crate::win::foreground(), revision }));
}

/// `restore_focus`: false after launching something (the new app should keep the focus).
pub fn hide(restore_focus: bool) {
    let s = state();
    let Some(o) = s.get_untracked() else { return };
    s.set(None);
    if restore_focus {
        spawn(async move {
            let _ = run_on_main_thread(move || crate::win::set_foreground(o.previous)).await;
        });
    }
}

pub fn toggle() {
    if state().get_untracked().is_some() { hide(true) } else { show() }
}

/// Register `[launcher] hotkey` and follow it when config.toml changes (in the app root).
///
/// The registration belongs to the effect's run and goes when the run is replaced, so
/// the effect may only run again when the hotkey changes: a memo of it, not every
/// config.toml write (a theme switch used to drop the hotkey that way).
pub fn follow_hotkey(config: ReadSignal<Option<Config>>) {
    let wanted = computed(move || config.get().map(|c| c.launcher.hotkey).unwrap_or_else(|| "Alt+Space".into()).to_lowercase());
    effect(move || {
        let wanted = wanted.get();
        let answer = register_global_shortcut(&wanted, toggle);
        spawn(async move {
            let registered = answer.await;
            hub::publish("launcher-hotkey", &(wanted.clone(), registered));
            if registered {
                log::info!("launcher hotkey: {wanted}");
            } else {
                log::warn!("launcher hotkey {wanted} unavailable (taken by another app, or not a keystroke)");
            }
        });
    });
}

fn attributes() -> WindowAttributes {
    let mut a = WindowAttributes::default();
    a.transparent = Some(true);
    a.taskbar = Some(false);
    a.level = Some(WindowLevel::AboveDock);
    a.close_on_blur = Some(true);
    // Escape clears the query first (below).
    a.close_on_escape = Some(false);
    a.shadow = Some(false);
    a.resizable = Some(false);
    a.movable = Some(false);
    a
}

/// The launcher window, while it's open (in the app root).
pub fn launcher_window() -> impl IntoElement {
    each(
        move || state().get().into_iter().collect::<Vec<_>>(),
        |o: &Open| o.revision,
        |o, _| {
            let open = o.get_untracked();
            window()
                .id("launcher")
                .kind(WindowKind::Popup)
                .title("Vijver launcher")
                .default_position(WindowPosition::At(open.at))
                .default_size(Size { width: px(WIDTH), height: px(HEIGHT) })
                .attributes(attributes())
                .on_open_change(|e| hide(e.reason != WindowCloseCause::Blur))
                .content(launcher)
        },
    )
}

// ---------- items ----------

#[derive(Clone, PartialEq, Debug)]
enum Kind {
    Application,
    Window,
    Widget,
    Quick,
    Settings,
    Extension,
    Command,
    Calculator,
    WebSearch,
    /// The folded Hidden section: Enter shows the hidden apps that match.
    More,
    File,
    Folder,
}

impl Kind {
    fn label(&self) -> &'static str {
        match self {
            Kind::Application => "Application",
            Kind::Window => "Window",
            Kind::Widget => "Widget command",
            Kind::Quick => "Quick command",
            Kind::Settings => crate::locale::Msg::Settings.text(),
            Kind::Extension => "Widget result",
            Kind::Command => "Command",
            Kind::Calculator => "Calculator",
            Kind::WebSearch => "Web search",
            Kind::More => "Hidden",
            Kind::File => "File",
            Kind::Folder => "Folder",
        }
    }
    fn verb(&self) -> &'static str {
        match self {
            Kind::Application | Kind::File | Kind::Folder | Kind::Settings => "Open",
            Kind::Window => "Switch to window",
            Kind::Calculator => "Copy result",
            Kind::WebSearch => "Search",
            Kind::Command | Kind::Widget | Kind::Quick | Kind::Extension => "Run",
            Kind::More => "Show",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Action {
    App(String),
    Window(isize),
    Widget { id: String, command: String, args: Vec<String> },
    Volume(u8),
    Settings(&'static str, Option<String>),
    Extension { key: String, id: String },
    System(&'static str),
    ToggleSidebar,
    OpenConfig,
    WindowsSettings,
    Theme(String),
    Profile(String),
    Copy(String),
    Web(String),
    ShowHidden,
    /// A file or folder from file search: open it.
    File(String),
}

#[derive(Clone, PartialEq, Debug)]
struct Item {
    id: String,
    title: String,
    subtitle: Option<String>,
    kind: Kind,
    icon_key: Option<String>,
    glyph: Option<&'static str>,
    keywords: &'static str,
    /// Destructive: Enter asks once more.
    confirm: Option<&'static str>,
    action: Action,
}

/// A row of the list: a section title or an item (with its index among the items and
/// its section). An item can be in two sections (Recent and Applications), so a Recent
/// row's key differs: NSH's `each` leaks a row whose key comes twice. Other rows keep
/// their item's key across sections (an app from Applications into Results stays the
/// same row), which also sidesteps NSH's "a kept row is gone" on fast typing that
/// keys per section brought out.
#[derive(Clone, PartialEq)]
enum Row {
    Section(&'static str),
    Item(Item, usize, &'static str),
}

fn settings_items(widgets: Vec<crate::settings::widgets::Info>) -> Vec<Item> {
    let label = crate::locale::Msg::Settings.text();
    let mut items: Vec<_> = crate::settings::PAGES.iter().map(|&(page, msg, keywords)| Item {
        id: format!("settings:{page}"),
        title: if page.is_empty() { label.into() } else { format!("{label} · {}", msg.text()) },
        subtitle: None, kind: Kind::Settings, icon_key: None, glyph: Some("settings"),
        keywords, confirm: None, action: Action::Settings(page, None),
    }).collect();
    items.extend(widgets.into_iter().filter(|w| !w.missing).map(|w| Item {
        id: format!("settings:widget:{}", w.name),
        title: format!("{label} · {}", w.title),
        subtitle: Some(crate::locale::Msg::Sidebar.text().into()),
        kind: Kind::Settings, icon_key: None, glyph: Some("settings"),
        keywords: "widget settings", confirm: None, action: Action::Settings("sidebar", Some(w.name)),
    }));
    items
}

fn commands(theme_id: &str, sidebar: &crate::config::SidebarConfig) -> Vec<Item> {
    let sys = |id: &str, title: &str, glyph: &'static str, action: &'static str, confirm: Option<&'static str>, keywords: &'static str| Item {
        id: format!("cmd:{id}"),
        title: title.into(),
        subtitle: None,
        kind: Kind::Command,
        icon_key: None,
        glyph: Some(glyph),
        keywords,
        confirm,
        action: Action::System(action),
    };
    let cmd = |id: &str, title: &str, glyph: &'static str, keywords: &'static str, action: Action| Item {
        id: format!("cmd:{id}"),
        title: title.into(),
        subtitle: None,
        kind: Kind::Command,
        icon_key: None,
        glyph: Some(glyph),
        keywords,
        confirm: None,
        action,
    };
    let mut out = vec![
        sys("lock", "Lock screen", "session-lock", "lock", None, "lock"),
        sys("sleep", "Sleep", "session-sleep", "sleep", None, "suspend"),
        sys("restart", "Restart", "session-restart", "restart", Some("Press ↵ again to restart"), "reboot"),
        sys("shutdown", "Shut down", "session-power", "shutdown", Some("Press ↵ again to shut down"), "power off"),
        sys("signout", "Sign out", "session-power", "signout", Some("Press ↵ again to sign out"), "log out logoff"),
        cmd("sidebar", "Toggle sidebar", "collapse", "collapse expand", Action::ToggleSidebar),
        cmd("config", "Open Vijver config", "settings", "settings preferences toml", Action::OpenConfig),
        cmd("winsettings", "Windows Settings", "session-system", "control panel", Action::WindowsSettings),
    ];
    for (id, label) in crate::theme::available() {
        out.push(Item {
            id: format!("theme:{id}"),
            title: format!("Theme: {label}"),
            subtitle: (id == theme_id).then(|| "Current theme".into()),
            kind: Kind::Command,
            icon_key: None,
            glyph: Some("session-appearance"),
            keywords: "appearance colours colors",
            confirm: None,
            action: Action::Theme(id),
        });
    }
    // Sidebar profiles, once there's more than one to choose from.
    let names = sidebar.profile_names();
    if names.len() > 1 {
        for name in names {
            out.push(Item {
                id: format!("profile:{name}"),
                title: format!("Profile: {name}"),
                subtitle: (name == sidebar.profile).then(|| "Current profile".into()),
                kind: Kind::Command,
                icon_key: None,
                glyph: Some("session-sidebar"),
                keywords: "sidebar widgets layout",
                confirm: None,
                action: Action::Profile(name),
            });
        }
    }
    out
}

/// History keys: apps by their id (what `launcher_launch` records), commands by item id.
fn usage<'a>(history: &'a std::collections::HashMap<String, Use>, item: &Item) -> Option<&'a Use> {
    history.get(item.id.strip_prefix("app:").unwrap_or(&item.id))
}

/// What the sections are built from besides the query.
struct Sources<'a> {
    apps: &'a [App],
    windows: &'a [Item],
    contributions: &'a [Item],
    commands: &'a [Item],
    history: &'a std::collections::HashMap<String, Use>,
    search_url: &'a str,
    /// `[launcher] hidden`: app ids.
    hidden: &'a [String],
    /// The Hidden section unfolded.
    show_hidden: bool,
    /// File search's hits for this query (`file_query`).
    files: &'a [crate::services::files::FileHit],
}

/// What file search looks for, for this query: after a "/", whatever follows; else the
/// query itself from three characters on (not a sum the calculator answers). None:
/// no file search.
fn file_query(query: &str) -> Option<String> {
    let q = query.trim();
    if q.starts_with('@') || widget_commands::explicit(q) || quick::parse(q).is_some() {
        return None;
    }
    if let Some(rest) = q.strip_prefix('/') {
        let rest = rest.trim();
        return (!rest.is_empty()).then(|| rest.to_string());
    }
    (q.chars().count() >= 3 && calculate(q).is_none()).then(|| q.to_string())
}

/// A file search hit as a launcher row: its name, the folder it's in, its own icon.
fn file_item(hit: &crate::services::files::FileHit) -> Item {
    let folder = hit.path.rsplit_once('\\').map(|(p, _)| p.to_string());
    Item {
        id: format!("file:{}", hit.path),
        title: hit.name.clone(),
        subtitle: folder,
        kind: if hit.folder { Kind::Folder } else { Kind::File },
        icon_key: Some(format!("exe:{}", hit.path)),
        glyph: None,
        keywords: "",
        confirm: None,
        action: Action::File(hit.path.clone()),
    }
}

fn sections(query: &str, src: &Sources) -> Vec<(&'static str, Vec<Item>)> {
    let Sources { apps, windows, contributions, commands, history, search_url, hidden, show_hidden, files } = *src;
    let q = query.trim();
    if let Some(item) = quick::parse(q) {
        return vec![("Quick commands", vec![item])];
    }
    if widget_commands::explicit(q) {
        let hits = widget_commands::matching(commands, q);
        return if hits.is_empty() { Vec::new() } else { vec![("Widget commands", hits)] };
    }
    if let Some(term) = q.strip_prefix('@') {
        let hits = windows_list::matches(windows, term);
        return if hits.is_empty() { Vec::new() } else { vec![("Windows", hits)] };
    }
    let file_items = || -> Vec<Item> { files.iter().map(file_item).collect() };
    // "/" first: files only (avoid building/cloning app and command lists).
    if q.starts_with('/') {
        let found = file_items();
        return if found.is_empty() { Vec::new() } else { vec![("Files", found)] };
    }
    let now = now_secs();
    let (hidden_apps, apps): (Vec<&App>, Vec<&App>) = apps.iter().partition(|a| hidden.contains(&a.id));
    let app_item = |a: &App| Item {
        id: format!("app:{}", a.id),
        title: a.name.clone(),
        subtitle: None,
        kind: Kind::Application,
        icon_key: Some(a.icon_key.clone()),
        glyph: None,
        keywords: "",
        confirm: None,
        action: Action::App(a.id.clone()),
    };
    let app_items: Vec<Item> = apps.into_iter().map(app_item).collect();
    if q.is_empty() {
        let mut recent: Vec<(f32, Item)> = app_items
            .iter()
            .chain(commands)
            .filter_map(|i| usage(history, i).map(|u| (boost_at(Some(u), now), i.clone())))
            .collect();
        recent.sort_by(|a, b| b.0.total_cmp(&a.0));
        let recent: Vec<Item> = recent.into_iter().take(5).map(|(_, i)| i).collect();
        return [("Recent", recent), ("Applications", app_items), ("Windows", windows.to_vec()), ("Commands", commands.to_vec())]
            .into_iter()
            .filter(|(_, items)| !items.is_empty())
            .collect();
    }
    let all: Vec<Item> = app_items.into_iter().chain(commands.iter().cloned()).collect();
    let mut out = Vec::new();
    if let Some(v) = calculate(q) {
        let text = format_number(v);
        out.push((
            "Calculator",
            vec![Item {
                id: "calc".into(),
                title: text.clone(),
                subtitle: Some(format!("{q} =")),
                kind: Kind::Calculator,
                icon_key: None,
                glyph: None,
                keywords: "",
                confirm: None,
                action: Action::Copy(text),
            }],
        ));
    }
    let ranked = |items: Vec<Item>| -> Vec<Item> {
        let mut scored: Vec<(f32, Item)> = items
            .into_iter()
            .filter_map(|item| {
                let s = score_all(q, &[&item.title, item.keywords]);
                (s >= 0.0).then(|| (s + boost_at(usage(history, &item), now), item))
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        scored.into_iter().take(50).map(|(_, i)| i).collect()
    };
    let results = ranked(all);
    if !results.is_empty() {
        out.push(("Results", results));
    }
    let open = windows_list::matches(windows, q);
    if !open.is_empty() {
        out.push(("Windows", open));
    }
    if !contributions.is_empty() {
        out.push(("From widgets", contributions.to_vec()));
    }
    // Below the results, folded until asked for.
    let matched_hidden = ranked(hidden_apps.into_iter().map(app_item).collect());
    if !matched_hidden.is_empty() {
        let n = matched_hidden.len();
        out.push((
            "Hidden",
            if show_hidden {
                matched_hidden
            } else {
                vec![Item {
                    id: "hidden".into(),
                    title: if n == 1 { "1 hidden app matches".into() } else { format!("{n} hidden apps match") },
                    subtitle: None,
                    kind: Kind::More,
                    icon_key: None,
                    glyph: Some("chevron-down"),
                    keywords: "",
                    confirm: None,
                    action: Action::ShowHidden,
                }]
            },
        ));
    }
    let found = file_items();
    if !found.is_empty() {
        out.push(("Files", found));
    }
    let encoded: String = q
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    out.push((
        "Web",
        vec![Item {
            id: "web".into(),
            title: format!("Search the web for “{q}”"),
            subtitle: None,
            kind: Kind::WebSearch,
            icon_key: None,
            glyph: Some("search"),
            keywords: "",
            confirm: None,
            action: Action::Web(search_url.replace("{query}", &encoded)),
        }],
    ));
    out
}

// ---------- the action panel ----------

/// What an action panel entry does.
#[derive(Clone, PartialEq, Debug)]
enum Act {
    /// The item's own action (Enter).
    Run,
    /// Start the app's executable elevated.
    RunAsAdmin(String),
    /// Show the app's executable in Explorer.
    Reveal(String),
    /// Pin to (true) or unpin from the Shortcuts widget.
    Pin(bool),
    /// Hide (true) or unhide the app.
    Hide(bool),
    Forget,
    /// Installed apps in Windows Settings.
    Uninstall,
    /// Copy a file's full path.
    CopyPath(String),
    /// Windows' "Open with" for a file.
    OpenWith(String),
}

#[derive(Clone, PartialEq, Debug)]
struct Entry {
    label: String,
    keys: &'static str,
    act: Act,
}

/// The panel open over the list: for which row, and its selected entry.
#[derive(Clone, PartialEq)]
struct Panel {
    section: &'static str,
    item: Item,
    selected: usize,
}

/// An item's actions, its own first. `exe`: the app's executable once known (Store apps
/// have none); `pinned`: whether it's on the Shortcuts widget, None while that widget
/// isn't in the sidebar.
fn actions(section: &str, item: &Item, exe: Option<&str>, pinned: Option<bool>) -> Vec<Entry> {
    let entry = |label: &str, keys: &'static str, act: Act| Entry { label: label.into(), keys, act };
    let mut out = vec![entry(item.kind.verb(), "↵", Act::Run)];
    let app = matches!(item.action, Action::App(_));
    if app {
        if let Some(exe) = exe {
            out.push(entry("Run as administrator", "Ctrl+Shift+↵", Act::RunAsAdmin(exe.into())));
            out.push(entry("Open file location", "", Act::Reveal(exe.into())));
        }
        match pinned {
            Some(true) => out.push(entry("Remove from Shortcuts", "", Act::Pin(false))),
            Some(false) => out.push(entry("Add to Shortcuts", "", Act::Pin(true))),
            None => {}
        }
    }
    if let Action::File(path) = &item.action {
        out.push(entry("Open file location", "", Act::Reveal(path.clone())));
        out.push(entry("Copy path", "", Act::CopyPath(path.clone())));
        if item.kind == Kind::File {
            out.push(entry("Open with…", "", Act::OpenWith(path.clone())));
        }
    }
    if section == "Recent" {
        out.push(entry("Remove from recent", "Ctrl+Del", Act::Forget));
    }
    if app {
        let hidden = section == "Hidden";
        out.push(entry(if hidden { "Unhide app" } else { "Hide app" }, "Ctrl+H", Act::Hide(!hidden)));
        out.push(entry("Uninstall…", "", Act::Uninstall));
    }
    out
}

/// The Shortcuts widget's pinned app ids (`[widgets.shortcuts] apps`).
fn shortcut_pins(config: &Config) -> Vec<String> {
    config
        .widgets
        .get("shortcuts")
        .and_then(|t| t.get("apps"))
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

fn set_pinned(app_id: String, pin: bool) {
    act(move || {
        let mut pins = shortcut_pins(&crate::config::current());
        pins.retain(|id| *id != app_id);
        if pin {
            pins.push(app_id);
        }
        crate::config::set_value("widgets.shortcuts.apps", toml_edit::value(pins.into_iter().collect::<toml_edit::Array>()))
    });
}

/// Hide an app from the launcher, or show it again (`[launcher] hidden`).
fn set_hidden(app_id: String, hide: bool) {
    act(move || {
        let mut list = crate::config::current().launcher.hidden;
        list.retain(|id| *id != app_id);
        if hide {
            list.push(app_id);
        }
        crate::config::set_value("launcher.hidden", toml_edit::value(list.into_iter().collect::<toml_edit::Array>()))
    });
}

/// Windows' "Open with" for a file: pick an app (and keep it as the default, if asked).
fn open_with(path: &str) -> Result<(), String> {
    use windows::Win32::UI::Shell::{SHOpenWithDialog, OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OAIF_REGISTER_EXT, OPENASINFO};
    let file = windows::core::HSTRING::from(path);
    let info = OPENASINFO { pcszFile: windows::core::PCWSTR(file.as_ptr()), pcszClass: windows::core::PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_REGISTER_EXT | OAIF_EXEC };
    unsafe { SHOpenWithDialog(None, &info) }.map_err(|e| e.to_string())
}

fn act(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    crate::ui::act("launcher", f);
}

fn run(item: &Item) {
    if item.kind == Kind::Command {
        let id = item.id.clone();
        std::thread::spawn(move || apps::launcher_record(id));
    }
    match item.action.clone() {
        Action::Extension { key, id } => {
            if extensions::current(&key, &id) && crate::widgets::select_launcher_result(&key, &id) {
                hide(true);
            }
        }
        Action::Settings(page, widget) => {
            let Some(cx) = crate::ipc::focused_sidebar() else { return };
            let previous = state().get_untracked().map_or(0, |open| open.previous);
            hide(false);
            crate::settings::open_from(cx, page, previous);
            if let Some(name) = widget {
                crate::settings::open_widget(name);
            }
        }
        Action::Volume(percent) => {
            hide(true);
            act(move || crate::services::audio::audio_set_volume("output".into(), f32::from(percent) / 100.0));
        }
        Action::Widget { id, command, args } => {
            let words: Vec<_> = args.iter().map(String::as_str).collect();
            if let Err(e) = crate::ipc::run_widget_command(&id, &command, &words) {
                log::warn!("launcher: {e}");
                return;
            }
            hide(true);
        }
        Action::Window(hwnd) => {
            hide(false);
            act(move || crate::services::wm::focus_window(hwnd)?.then_some(()).ok_or_else(|| "Couldn't switch to this window".into()));
        }
        Action::App(id) => {
            act(move || apps::launcher_launch(id));
            hide(false);
        }
        Action::System(action) => {
            // Lock and sleep take the screen; the focus shouldn't jump back first.
            hide(!matches!(action, "lock" | "sleep"));
            act(move || apps::system_action(action.to_string()));
        }
        Action::ToggleSidebar => {
            hide(true);
            crate::app::set_collapsed(None);
        }
        Action::OpenConfig => {
            hide(false);
            act(|| crate::services::open_uri(&crate::paths::config_file().to_string_lossy()));
        }
        Action::WindowsSettings => {
            hide(false);
            act(|| crate::services::open_uri("ms-settings:"));
        }
        Action::Profile(name) => {
            hide(true);
            act(move || crate::config::use_profile(&name));
        }
        Action::Theme(id) => {
            hide(true);
            act(move || crate::config::use_theme(&id));
        }
        Action::Copy(text) => {
            hide(true);
            act(move || crate::services::clipboard::set_text(&text));
        }
        Action::Web(url) => {
            hide(false);
            act(move || apps::open_url(url));
        }
        // Unfolded by the launcher itself (it owns the state).
        Action::ShowHidden => {}
        Action::File(path) => {
            hide(false);
            act(move || crate::services::open_uri(&path));
        }
    }
}

// ---------- the window's content ----------

fn launcher() -> impl IntoElement {
    let config = hub::subscribe::<Config>("config");
    let query = signal(String::new());
    let selected = signal(0usize);
    let confirming = signal(None::<String>);
    let apps_list = signal(Vec::<App>::new());
    let history = signal(apps::launcher_history());
    // The app index waits for its first scan: off the UI thread.
    spawn(async move {
        if let Ok(list) = blocking(apps::launcher_apps).await {
            apps_list.set(list);
        }
    });
    // Take the keyboard once it's on screen: opened from the hotkey, Windows often
    // shows it inactive (the caret blinks here, the typing goes to the app behind).
    let win = current_window();
    let focused = std::rc::Rc::new(Cell::new(false));
    effect(move || {
        if win.state().is_some_and(|s| s.visible) && !focused.replace(true) {
            spawn(async move {
                let _ = run_on_main_thread(|| {
                    if let Some(hwnd) = crate::win::find_own_window("Vijver launcher") {
                        crate::win::force_foreground(hwnd);
                    }
                })
                .await;
            });
        }
    });

    let show_hidden = signal(false);
    let field = element_ref();
    // File search: asked once typing pauses; its answer counts for the query it was for.
    let file_results = hub::subscribe::<crate::services::files::FileResults>("file-search");
    let alias = computed(move || {
        let q = query.get();
        config.with(|c| c.as_ref().and_then(|c| aliases::lookup(&c.launcher, &q)).map(str::to_owned))
    });
    effect(move || {
        if alias.get().is_some() { return; }
        let q = query.get();
        if let Some(fq) = file_query(&q) {
            set_timeout(std::time::Duration::from_millis(120), move || {
                if query.get_untracked() == q && alias.get_untracked().is_none() {
                    crate::services::files::search(&fq);
                }
            });
        }
    });
    // Memoize commands (avoids scanning the themes folder from disk on every keystroke
    // and arrow-key move), sections, rows and flat list so selection changes are O(1).
    let revision = hub::subscribe::<u64>("widgets-revision");
    let files_changed = hub::subscribe::<crate::services::widget_watch::WidgetFiles>("widget-files");
    let widget_items = computed(move || {
        revision.get();
        files_changed.get();
        let mut items = widget_commands::catalog();
        let widgets = config.with(|c| c.as_ref().map(crate::settings::widgets::all).unwrap_or_default());
        items.extend(settings_items(widgets));
        items
    });
    let commands_list = computed(move || {
        let theme_id = with_theme(|t| t.id.clone());
        let mut items = config.with(|c| match c {
            Some(c) => commands(&theme_id, &c.sidebar),
            None => commands(&theme_id, &crate::config::SidebarConfig::default()),
        });
        items.extend(widget_items.get());
        items
    });
    let workspaces = hub::subscribe::<crate::services::wm::WorkspacesState>("workspaces");
    let windows = computed(move || workspaces.with(|s| s.as_ref().map(windows_list::items).unwrap_or_default()));
    let published = hub::subscribe::<u64>("launcher-results");
    let sidebar = crate::ipc::focused_sidebar().and_then(|cx| cx.hwnd.get_untracked());
    let contributions = computed(move || {
        let q = query.get();
        let q = q.trim();
        if q.is_empty() || q.starts_with(['/', '@']) || widget_commands::explicit(q) || quick::parse(q).is_some() {
            return Vec::new();
        }
        published.get();
        extensions::results(q, sidebar)
    });
    let all_sections = computed(move || {
        if let Some(target) = alias.get() {
            return commands_list.with(|items| match aliases::resolve(&target, items) {
                Some(item) => vec![("Alias", vec![item])],
                None => Vec::new(),
            });
        }
        let q = query.get();
        let show_hidden = show_hidden.get();
        let files = match file_query(&q) {
            Some(fq) => file_results.with(|r| match r {
                Some(r) if r.query == fq => r.hits.clone(),
                _ => Vec::new(),
            }),
            None => Vec::new(),
        };
        let (search_url, hidden) = config.with(|c| match c {
            Some(c) => (c.launcher.search_url.clone(), c.launcher.hidden.clone()),
            None => {
                let d = crate::config::LauncherConfig::default();
                (d.search_url, d.hidden)
            }
        });
        apps_list.with(|apps| {
            commands_list.with(|cmds| {
                history.with(|hist| {
                    sections(
                        &q,
                        &Sources {
                            apps,
                            windows: &windows.get(),
                            contributions: &contributions.get(),
                            commands: cmds,
                            history: hist,
                            search_url: &search_url,
                            hidden: &hidden,
                            show_hidden,
                            files: &files,
                        },
                    )
                })
            })
        })
    });
    let rows_memo = computed(move || {
        all_sections.with(|secs| {
            let mut out = Vec::new();
            let mut index = 0;
            for (title, items) in secs {
                out.push(Row::Section(title));
                for item in items {
                    out.push(Row::Item(item.clone(), index, title));
                    index += 1;
                }
            }
            out
        })
    });
    // Items with their section, in list order.
    let flat_memo = computed(move || {
        all_sections.with(|secs| {
            secs.iter().flat_map(|(title, items)| items.iter().cloned().map(move |i| (*title, i))).collect::<Vec<_>>()
        })
    });
    let rows = move || rows_memo.get();
    let current_in = move || {
        let sel = selected.get();
        flat_memo.with(|f| {
            let i = sel.min(f.len().saturating_sub(1));
            f.get(i).cloned()
        })
    };
    let current = move || current_in().map(|(_, i)| i);
    // The selected row's extra actions, for the footer and their shortcuts.
    let hideable = move || current_in().and_then(|(section, i)| match i.action {
        Action::App(id) => Some((id, section != "Hidden")),
        _ => None,
    });
    let forget = move || {
        let Some((_, item)) = current_in().filter(|(s, _)| *s == "Recent") else { return };
        apps::launcher_forget(item.id.strip_prefix("app:").unwrap_or(&item.id));
        history.set(apps::launcher_history());
    };
    let toggle_hidden = move || {
        if let Some((id, hide)) = hideable() {
            set_hidden(id, hide);
        }
    };

    // The action panel (Ctrl+K, a right click, or Actions in the footer).
    let panel = signal(None::<Panel>);
    // App id → its executable, looked up off the UI thread when first needed.
    let targets = signal(std::collections::HashMap::<String, Option<String>>::new());
    let look_up = move |id: String, then: Box<dyn FnOnce(Option<String>)>| {
        if let Some(known) = targets.get_untracked().get(&id).cloned() {
            return then(known);
        }
        spawn(async move {
            let key = id.clone();
            let exe = blocking(move || apps::launcher_target(&key)).await.ok().flatten();
            targets.update(|t| {
                t.insert(id, exe.clone());
            });
            then(exe);
        });
    };
    let entries = move || {
        let Some(p) = panel.get() else { return Vec::new() };
        let (exe, pinned) = match &p.item.action {
            Action::App(id) => {
                let exe = targets.get().get(id).cloned().flatten();
                let shown = config.get().is_some_and(|c| c.sidebar.visible_names().contains("shortcuts"));
                let pinned = shown.then(|| config.get().is_some_and(|c| shortcut_pins(&c).contains(id)));
                (exe, pinned)
            }
            _ => (None, None),
        };
        actions(p.section, &p.item, exe.as_deref(), pinned)
    };
    let open_panel = move || {
        let Some((section, item)) = current_in() else { return };
        if let Action::App(id) = &item.action {
            look_up(id.clone(), Box::new(|_| {}));
        }
        confirming.set(None);
        panel.set(Some(Panel { section, item, selected: 0 }));
    };
    let toggle_panel = move || if panel.get_untracked().is_some() { panel.set(None) } else { open_panel() };
    let run_as_admin = move |id: String| {
        look_up(
            id.clone(),
            Box::new(move |exe| match exe {
                Some(exe) => {
                    blocking(move || apps::launcher_run_as_admin(id, exe));
                    hide(false);
                }
                None => log::info!("launcher: {id} has no executable to run as administrator"),
            }),
        );
    };
    let perform = move |entry: Entry| {
        let Some(p) = panel.get_untracked() else { return };
        panel.set(None);
        let app_id = match &p.item.action {
            Action::App(id) => Some(id.clone()),
            _ => None,
        };
        match (entry.act, app_id) {
            (Act::Run, _) => {
                // As Enter would (a restart still asks once more); the row is still selected.
                if p.item.confirm.is_some() {
                    confirming.set(Some(p.item.id.clone()));
                } else {
                    run(&p.item);
                }
            }
            (Act::RunAsAdmin(exe), Some(id)) => {
                blocking(move || apps::launcher_run_as_admin(id, exe));
                hide(false);
            }
            (Act::Reveal(exe), _) => {
                blocking(move || apps::reveal(exe));
                hide(false);
            }
            (Act::Pin(pin), Some(id)) => set_pinned(id, pin),
            (Act::Hide(h), Some(id)) => set_hidden(id, h),
            (Act::Forget, _) => {
                apps::launcher_forget(p.item.id.strip_prefix("app:").unwrap_or(&p.item.id));
                history.set(apps::launcher_history());
            }
            (Act::Uninstall, _) => {
                blocking(|| crate::services::open_uri("ms-settings:appsfeatures"));
                hide(false);
            }
            (Act::CopyPath(path), _) => {
                hide(true);
                blocking(move || crate::services::clipboard::set_text(&path));
            }
            (Act::OpenWith(path), _) => {
                hide(false);
                blocking(move || open_with(&path));
            }
            _ => {}
        }
        field.focus();
    };
    // A new query selects the first result again.
    effect(move || {
        let _ = query.get();
        selected.set(0);
        confirming.set(None);
        panel.set(None);
    });

    // Keep the selected row in view: rows have fixed heights, so its offset is known.
    let list = element_ref();
    let scroll_y = signal(0.0f32);
    let reveal = move || {
        let target = selected.get_untracked();
        let y = rows_memo.with_untracked(|rows| {
            let mut y = 6.0;
            for row in rows {
                match row {
                    Row::Section(_) => y += SECTION,
                    Row::Item(_, i, _) if *i == target => break,
                    Row::Item(..) => y += ROW,
                }
            }
            y
        });
        let viewport = HEIGHT - 56.0 - 40.0;
        let top = scroll_y.get_untracked();
        let next = if y < top { y - SECTION } else if y + ROW > top + viewport { y + ROW + 8.0 - viewport } else { top };
        let next = next.max(0.0);
        if next != top {
            scroll_y.set(next);
            list.scroll_to(Point { x: px(0.0), y: px(next) }, false);
        }
    };
    let step = move |delta: i64| {
        if let Some(p) = panel.get_untracked() {
            let n = entries().len() as i64;
            if n > 0 {
                panel.set(Some(Panel { selected: ((p.selected as i64 + delta.signum()).rem_euclid(n)) as usize, ..p }));
            }
            return;
        }
        let n = flat_memo.with_untracked(|f| f.len() as i64);
        if n == 0 {
            return;
        }
        selected.set(((selected.get_untracked() as i64 + delta).rem_euclid(n)) as usize);
        confirming.set(None);
        reveal();
    };
    let activate = move || {
        if let Some(p) = panel.get_untracked() {
            if let Some(entry) = entries().get(p.selected).cloned() {
                perform(entry);
            }
            return;
        }
        let Some(item) = current() else { return };
        if item.action == Action::ShowHidden {
            // The first hidden app takes the folded row's place, selected.
            show_hidden.set(true);
            return;
        }
        if let Some(_) = item.confirm {
            if confirming.get_untracked().as_deref() != Some(item.id.as_str()) {
                confirming.set(Some(item.id.clone()));
                return;
            }
        }
        run(&item);
    };
    let always = || KeyOptions { when: When::Always, repeat: true, ..Default::default() };
    on_key_with("down", always(), move |_| step(1));
    on_key_with("ctrl+n", always(), move |_| step(1));
    on_key_with("ctrl+j", always(), move |_| step(1));
    on_key_with("up", always(), move |_| step(-1));
    on_key_with("ctrl+p", always(), move |_| step(-1));
    on_key_with("pagedown", always(), move |_| step(8));
    on_key_with("pageup", always(), move |_| step(-8));
    on_key_with("enter", KeyOptions { when: When::Always, ..Default::default() }, move |_| activate());
    on_key_with("ctrl+k", KeyOptions { when: When::Always, ..Default::default() }, move |_| toggle_panel());
    on_key_with("ctrl+shift+enter", KeyOptions { when: When::Always, ..Default::default() }, move |_| {
        if let Some(Action::App(id)) = current().map(|i| i.action) {
            panel.set(None);
            run_as_admin(id);
        }
    });
    // Recent shows only with an empty query, so the field loses nothing to Ctrl+Delete
    // here; elsewhere the key goes on to it.
    on_key_with("ctrl+delete", KeyOptions { when: When::Always, pass_through: true, ..Default::default() }, move |_| forget());
    on_key_with("ctrl+h", KeyOptions { when: When::Always, ..Default::default() }, move |_| toggle_hidden());
    on_key_with("escape", KeyOptions { when: When::Always, ..Default::default() }, move |_| {
        if panel.get_untracked().is_some() {
            panel.set(None);
        } else if query.get_untracked().is_empty() {
            hide(true)
        } else {
            query.set(String::new())
        }
    });

    let row_view = move |row: ReadSignal<Row>| -> AnyElement {
        match row.get_untracked() {
            Row::Section(title) => text(title)
                .h(px(SECTION))
                .px(px(12.0))
                .pt(px(10.0))
                .font_family(move || SharedString::from(theme().font))
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tok(|t| t.text))
                .opacity(0.45)
                .into_element(),
            Row::Item(..) => {
                let with_item = move |f: fn(&Item) -> SharedString| {
                    row.with(|r| match r {
                        Row::Item(i, ..) => f(i),
                        Row::Section(_) => SharedString::from(""),
                    })
                };
                let index = move || {
                    row.with(|r| match r {
                        Row::Item(_, n, _) => *n,
                        Row::Section(_) => 0,
                    })
                };
                let icon_url = computed(move || {
                    row.with(|r| match r {
                        Row::Item(i, ..) => i.icon_key.as_deref().and_then(app_icon),
                        Row::Section(_) => None,
                    })
                });
                let on = move || selected.get() == index();
                let ui = |size: f32, weight: FontWeight| move |t: Text| t.font_family(move || with_theme(|t| SharedString::from(t.font.clone()))).text_size(px(size)).font_weight(weight).text_color(tok(|t| t.text));
                view()
                    .h(px(ROW))
                    .px(px(12.0))
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .rounded(px(10.0))
                    .bg(move || if on() { with_theme(|t| t.el.launcher_selected) } else { with_theme(|t| Rgba { a: 0.0, ..t.panel_text }) })
                    .on_mouse_move(move |_: &MouseEvent| {
                        let i = index();
                        if selected.get_untracked() != i {
                            selected.set(i);
                            confirming.set(None);
                        }
                    })
                    .on_press(move || {
                        selected.set(index());
                        activate();
                    })
                    // A right click opens the row's actions.
                    .on_context_menu(move |_: &ContextMenuEvent| {
                        selected.set(index());
                        open_panel();
                    })
                    .child(
                        view()
                            .w(px(24.0))
                            .h(px(24.0))
                            .items_center()
                            .justify_center()
                            .child(when(
                                move || icon_url.with(|u| u.is_some()),
                                move || image(move || icon_url.get().unwrap_or_default()).w(px(24.0)).h(px(24.0)),
                            ))
                            .child(when(
                                move || row.with(|r| matches!(r, Row::Item(i, ..) if i.icon_key.is_none() && i.glyph.is_some())),
                                move || {
                                    image(move || {
                                        let g = row.with(|r| match r {
                                            Row::Item(i, ..) => i.glyph.unwrap_or("search"),
                                            Row::Section(_) => "search",
                                        });
                                        icon_path(g)
                                    })
                                    .w(px(16.0))
                                    .h(px(16.0))
                                    .tint_color(tok(|t| t.text))
                                },
                            ))
                            .child(when(
                                move || {
                                    row.with(|r| match r {
                                        Row::Item(i, ..) => i.glyph.is_none() && (i.kind == Kind::Calculator || icon_url.with(|u| u.is_none())),
                                        Row::Section(_) => false,
                                    })
                                },
                                move || {
                                    ui(14.0, FontWeight::SEMIBOLD)(text(move || {
                                        with_item(|i| {
                                            SharedString::from(if i.kind == Kind::Calculator {
                                                "=".into()
                                            } else {
                                                i.title.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()
                                            })
                                        })
                                    }))
                                    .opacity(0.7)
                                },
                            )),
                    )
                    .child(ui(14.0, FontWeight::MEDIUM)(text(move || with_item(|i| SharedString::from(i.title.clone())))).number_of_lines(1).flex_shrink(1.0))
                    .child(
                        ui(13.0, FontWeight::NORMAL)(text(move || with_item(|i| SharedString::from(i.subtitle.clone().unwrap_or_default()))))
                            .number_of_lines(1)
                            .opacity(0.5)
                            .hide_if(move || row.with(|r| matches!(r, Row::Item(i, ..) if i.subtitle.is_none()))),
                    )
                    .child(view().flex_1())
                    .child(ui(12.0, FontWeight::NORMAL)(text(move || with_item(|i| SharedString::from(i.kind.label())))).opacity(0.4))
                    .into_element()
            }
        }
    };

    view()
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .rounded(px(8.0))
        .overflow_hidden()
        .border_1()
        .border_color(tok(|t| t.panel_outline))
        .windows_backdrop(move || theme().glass.then(nsh_core::WindowsBackdrop::default))
        .bg(move || {
            let t = theme();
            if t.panel_gradient.is_empty() { t.panel_fill } else { t.panel_gradient[t.panel_gradient.len() / 2] }
        })
        .child(
            view()
                .h(px(56.0))
                .border_b(px(1.0))
                .border_color(tok(|t| t.outline))
                .child(icon("search", 18.0, tok(|t| t.text)).absolute().left(px(20.0)).top(px(19.0)).opacity(0.5))
                .child(
                    input()
                        .element_ref(&field)
                        .absolute()
                        .left(px(0.0))
                        .top(px(0.0))
                        .right(px(0.0))
                        .bottom(px(0.0))
                        .pl(px(50.0))
                        .pr(px(20.0))
                        .value(move || query.get())
                        .on_change(move |s: &str| query.set(s.to_string()))
                        .placeholder("Search for apps and commands…")
                        .placeholder_color(move || Hsla::from(fade(theme().text, 0.4)))
                        .caret_color(move || Hsla::from(theme().accent))
                        .font_family(move || SharedString::from(theme().font))
                        .text_size(px(17.0))
                        .text_color(tok(|t| t.text))
                        .auto_focus(true),
                ),
        )
        .child(
            scroll()
                .element_ref(&list)
                .flex_1()
                .child(
                    view()
                        .pt(px(6.0))
                        .px(px(8.0))
                        .pb(px(8.0))
                        .child(each(
                            rows,
                            |r: &Row| match r {
                                Row::Section(t) => format!("s:{t}"),
                                Row::Item(i, _, "Recent") => format!("r:{}", i.id),
                                Row::Item(i, ..) => format!("i:{}", i.id),
                            },
                            move |r, _| row_view(r),
                        ))
                        .child(
                            text("No results")
                                .m(px(24.0))
                                .text_center()
                                .font_family(move || with_theme(|t| SharedString::from(t.font.clone())))
                                .text_color(tok(|t| t.text))
                                .opacity(0.5)
                                .hide_if(move || rows_memo.with(|r| !r.is_empty())),
                        ),
                ),
        )
        .child(
            view()
                .h(px(40.0))
                .flex_row()
                .items_center()
                .px(px(16.0))
                .border_t(px(1.0))
                .border_color(tok(|t| t.outline))
                .child(
                    text("Vijver")
                        .font_family(move || SharedString::from(theme().font_display))
                        .text_size(px(15.0))
                        .text_color(tok(|t| t.text))
                        .opacity(0.6),
                )
                .child(view().flex_1())
                .child(hint(|| "Actions".into(), "Ctrl+K", move || current().is_none(), move || {
                    toggle_panel();
                    field.focus();
                }))
                .child(
                    text(move || {
                        let Some(item) = current() else { return SharedString::from("") };
                        let warn = confirming.get().as_deref() == Some(item.id.as_str());
                        SharedString::from(if warn { item.confirm.unwrap_or("").to_string() } else { item.kind.verb().to_string() } + "  ↵")
                    })
                    .font_family(move || SharedString::from(theme().font))
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || {
                        let warn = current().is_some_and(|i| confirming.get().as_deref() == Some(i.id.as_str()));
                        if warn { theme().accent } else { theme().text }
                    })
                    .opacity(0.8),
                ),
        )
        // The action panel over the list: a click outside it closes it.
        .child(view().absolute().inset_0().on_press(move || panel.set(None)).hide_if(move || panel.get().is_none()))
        .child(action_panel(panel, entries, perform))
}

/// Raycast's action panel: the row's name, then its actions with their shortcuts, above
/// the footer's right end.
fn action_panel(panel: Signal<Option<Panel>>, entries: impl Fn() -> Vec<Entry> + Copy + 'static, perform: impl Fn(Entry) + Copy + 'static) -> View {
    let font = |t: Text, size: f32, weight: FontWeight| t.font_family(move || SharedString::from(theme().font)).text_size(px(size)).font_weight(weight).text_color(tok(|t| t.text));
    let rows = move || entries().into_iter().enumerate().collect::<Vec<_>>();
    view()
        .absolute()
        .right(px(10.0))
        .bottom(px(46.0))
        .w(px(300.0))
        .p(px(6.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(tok(|t| t.panel_outline))
        .bg(move || {
            let t = theme();
            // Opaque over the list, whatever the panel's own alpha.
            let base = if t.panel_gradient.is_empty() { t.panel_fill } else { t.panel_gradient[t.panel_gradient.len() / 2] };
            Rgba { a: 1.0, ..base }
        })
        .hide_if(move || panel.get().is_none())
        .child(
            font(text(move || SharedString::from(panel.get().map(|p| p.item.title).unwrap_or_default())), 12.0, FontWeight::MEDIUM)
                .number_of_lines(1)
                .px(px(10.0))
                .pt(px(4.0))
                .pb(px(6.0))
                .opacity(0.5),
        )
        .child(each(
            rows,
            |(_, e): &(usize, Entry)| e.label.clone(),
            move |row, _| {
                let index = move || row.get().0;
                let entry = move || row.get().1;
                let on = move || panel.get().is_some_and(|p| p.selected == index());
                view()
                    .h(px(34.0))
                    .px(px(10.0))
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(6.0))
                    .bg(move || if on() { theme().el.launcher_selected } else { Rgba { a: 0.0, ..theme().panel_text } })
                    .on_mouse_move(move |_: &MouseEvent| {
                        if !on() {
                            panel.update(|p| {
                                if let Some(p) = p {
                                    p.selected = index();
                                }
                            });
                        }
                    })
                    .on_press(move || perform(entry()))
                    .child(font(text(move || SharedString::from(entry().label)), 13.0, FontWeight::MEDIUM).flex_1().number_of_lines(1))
                    .child(font(text(move || SharedString::from(entry().keys)), 11.0, FontWeight::NORMAL).opacity(0.45))
            },
        ))
}

/// A footer action for the selected row: its name and shortcut, pressable.
fn hint(label: impl Fn() -> String + 'static, keys: &'static str, hidden: impl Fn() -> bool + 'static, on_press: impl Fn() + 'static) -> View {
    let small = |t: Text, size: f32| t.font_family(move || SharedString::from(theme().font)).text_size(px(size)).text_color(tok(|t| t.text));
    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .h(px(26.0))
        .px(px(8.0))
        .mr(px(8.0))
        .rounded(px(6.0))
        .bg(move || Rgba { a: 0.0, ..theme().text })
        .hover(|s| s.bg(move || fade(theme().text, 0.08)))
        // The search field keeps the keyboard.
        .focusable(false)
        .on_press(on_press)
        .hide_if(hidden)
        .child(small(text(move || SharedString::from(label())), 12.0).font_weight(FontWeight::MEDIUM).opacity(0.8))
        .child(small(text(keys), 11.0).opacity(0.45))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(s: &[(&'static str, Vec<Item>)]) -> Vec<(&'static str, Vec<String>)> {
        s.iter().map(|(t, items)| (*t, items.iter().map(|i| i.title.clone()).collect())).collect()
    }

    #[test]
    fn settings_results_open_known_pages_and_individual_widgets() {
        let items = settings_items(vec![crate::settings::widgets::Info {
            name: "test".into(), title: "Test card".into(), description: String::new(),
            settings: vec![], third_party: true, missing: false,
        }]);
        let mut seen = std::collections::HashSet::new();
        for item in &items {
            assert!(seen.insert(&item.id));
            let Action::Settings(page, _) = &item.action else { panic!() };
            assert_eq!(crate::settings::page_name(page), Some(*page));
        }
        assert!(items.iter().any(|i| i.action == Action::Settings("recovery", None) && score_all("backup", &[i.keywords]) > 0.0));
        assert!(items.iter().any(|i| i.action == Action::Settings("sidebar", Some("test".into()))));
    }

    #[test]
    fn hidden_apps_fold_away() {
        let app = |id: &str, name: &str| App { id: id.into(), name: name.into(), icon_key: String::new() };
        let apps = [app("paint", "Paint"), app("photos", "Photos"), app("tips", "Tips")];
        let mut history = std::collections::HashMap::new();
        history.insert("tips".to_string(), Use { count: 3, last: 0 });
        let hidden = ["tips".to_string(), "photos".to_string()];
        let src = |show_hidden| Sources { apps: &apps, windows: &[], contributions: &[], commands: &[], history: &history, search_url: "{query}", hidden: &hidden, show_hidden, files: &[] };

        // Not in Recent or Applications.
        assert_eq!(titles(&sections("", &src(false))), vec![("Applications", vec!["Paint".to_string()])]);
        // A search lists them folded under Hidden, below the results.
        let found = titles(&sections("p", &src(false)));
        assert_eq!(found[0], ("Results", vec!["Paint".to_string()]));
        assert_eq!(found[1], ("Hidden", vec!["2 hidden apps match".to_string()]));
        assert_eq!(titles(&sections("pho", &src(false)))[0], ("Hidden", vec!["1 hidden app matches".to_string()]));
        assert_eq!(titles(&sections("pho", &src(true)))[0], ("Hidden", vec!["Photos".to_string()]));
        assert!(titles(&sections("paint", &src(false))).iter().all(|(t, _)| *t != "Hidden"));
    }

    #[test]
    fn files_follow_the_results_or_stand_alone() {
        use crate::services::files::FileHit;
        assert_eq!(file_query("ro"), None);
        assert_eq!(file_query("road"), Some("road".into()));
        assert_eq!(file_query("12*3"), None);
        assert_eq!(file_query("/ ro "), Some("ro".into()));
        assert_eq!(file_query("/"), None);
        let apps = [App { id: "road".into(), name: "Roadtrip".into(), icon_key: String::new() }];
        let history = std::collections::HashMap::new();
        let files = [FileHit::for_test(r"C:\Users\me\Documents\roadmap.md", false), FileHit::for_test(r"C:\Users\me\Roads", true)];
        let src = Sources { apps: &apps, windows: &[], contributions: &[], commands: &[], history: &history, search_url: "{query}", hidden: &[], show_hidden: false, files: &files };
        let found = titles(&sections("road", &src));
        assert_eq!(found.iter().map(|(t, _)| *t).collect::<Vec<_>>(), ["Results", "Files", "Web"]);
        assert_eq!(found[1].1, ["roadmap.md", "Roads"]);
        // "/" leaves only the files.
        assert_eq!(titles(&sections("/road", &src)), vec![("Files", vec!["roadmap.md".to_string(), "Roads".to_string()])]);
        let item = sections("/road", &src)[0].1[0].clone();
        assert_eq!((item.subtitle.as_deref(), item.kind.clone()), (Some(r"C:\Users\me\Documents"), Kind::File));
        let labels = |v: Vec<Entry>| v.into_iter().map(|e| e.label).collect::<Vec<_>>();
        assert_eq!(labels(actions("Files", &item, None, None)), ["Open", "Open file location", "Copy path", "Open with…"]);
        let folder = sections("/road", &src)[0].1[1].clone();
        assert_eq!(labels(actions("Files", &folder, None, None)), ["Open", "Open file location", "Copy path"]);
    }

    #[test]
    fn actions_fit_the_row() {
        let app = |id: &str| Item { id: format!("app:{id}"), title: id.into(), subtitle: None, kind: Kind::Application, icon_key: None, glyph: None, keywords: "", confirm: None, action: Action::App(id.into()) };
        let labels = |v: Vec<Entry>| v.into_iter().map(|e| e.label).collect::<Vec<_>>();
        assert_eq!(
            labels(actions("Recent", &app("code"), Some(r"C:\Code.exe"), Some(false))),
            ["Open", "Run as administrator", "Open file location", "Add to Shortcuts", "Remove from recent", "Hide app", "Uninstall…"]
        );
        // A Store app (no executable), hidden, with no Shortcuts widget in the sidebar.
        assert_eq!(labels(actions("Hidden", &app("photos"), None, None)), ["Open", "Unhide app", "Uninstall…"]);
        assert_eq!(labels(actions("Results", &app("code"), None, Some(true))), ["Open", "Remove from Shortcuts", "Hide app", "Uninstall…"]);
        let lock = commands("", &Default::default()).into_iter().find(|i| i.id == "cmd:lock").unwrap();
        assert_eq!(labels(actions("Recent", &lock, None, None)), ["Run", "Remove from recent"]);
    }
}
