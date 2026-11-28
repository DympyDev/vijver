//! The launcher (Pond: Vicinae on Mod+Space; here `[launcher] hotkey`, Alt+Space by
//! default): the Svelte port's `Launcher.svelte` and `shell/launcher.rs`.
//!
//! Start-menu apps with fuzzy search and frecency (`launcher-history.json`, shared with
//! the Tauri app), a calculator, lock / sleep / restart / shut down / sign out, Vijver
//! commands and themes, and web search. A popup window centred on the screen with the
//! focused window, a little above the middle; made fresh each time it opens (NSH
//! windows open fast enough that the Tauri app's warm hidden window isn't needed), and
//! it gives the focus back on Escape.

pub mod search;

use std::cell::Cell;

use nsh_core::desktop::{WindowAttributes, WindowCloseCause, WindowKind, WindowLevel, WindowPosition};
use nsh_core::element::desktop::{current_window, displays, register_global_shortcut, window};
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::config::Config;
use crate::hub::{self, AppHandle};
use crate::services::apps::{self, App, Use};
use crate::ui::*;
use search::{boost, calculate, format_number, score_all};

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
            if answer.await {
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
    Command,
    Calculator,
    WebSearch,
}

impl Kind {
    fn label(&self) -> &'static str {
        match self {
            Kind::Application => "Application",
            Kind::Command => "Command",
            Kind::Calculator => "Calculator",
            Kind::WebSearch => "Web search",
        }
    }
    fn verb(&self) -> &'static str {
        match self {
            Kind::Application => "Open",
            Kind::Calculator => "Copy result",
            Kind::WebSearch => "Search",
            Kind::Command => "Run",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Action {
    App(String),
    System(&'static str),
    ToggleSidebar,
    OpenConfig,
    WindowsSettings,
    Theme(String),
    Copy(String),
    Web(String),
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

fn commands(theme_id: &str) -> Vec<Item> {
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
    out
}

/// History keys: apps by their id (what `launcher_launch` records), commands by item id.
fn usage<'a>(history: &'a std::collections::HashMap<String, Use>, item: &Item) -> Option<&'a Use> {
    history.get(item.id.strip_prefix("app:").unwrap_or(&item.id))
}

fn sections(query: &str, apps: &[App], commands: &[Item], history: &std::collections::HashMap<String, Use>, search_url: &str) -> Vec<(&'static str, Vec<Item>)> {
    let app_items: Vec<Item> = apps
        .iter()
        .map(|a| Item {
            id: format!("app:{}", a.id),
            title: a.name.clone(),
            subtitle: None,
            kind: Kind::Application,
            icon_key: Some(a.icon_key.clone()),
            glyph: None,
            keywords: "",
            confirm: None,
            action: Action::App(a.id.clone()),
        })
        .collect();
    let all: Vec<Item> = app_items.iter().chain(commands).cloned().collect();
    let q = query.trim();
    if q.is_empty() {
        let mut recent: Vec<Item> = all.iter().filter(|i| usage(history, i).is_some()).cloned().collect();
        recent.sort_by(|a, b| boost(usage(history, b)).total_cmp(&boost(usage(history, a))));
        recent.truncate(5);
        return [("Recent", recent), ("Applications", app_items), ("Commands", commands.to_vec())]
            .into_iter()
            .filter(|(_, items)| !items.is_empty())
            .collect();
    }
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
    let mut results: Vec<(f32, Item)> = all
        .into_iter()
        .filter_map(|item| {
            let s = score_all(q, &[&item.title, item.keywords]);
            (s >= 0.0).then(|| (s + boost(usage(history, &item)), item))
        })
        .collect();
    results.sort_by(|a, b| b.0.total_cmp(&a.0));
    let results: Vec<Item> = results.into_iter().take(50).map(|(_, i)| i).collect();
    if !results.is_empty() {
        out.push(("Results", results));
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

fn blocking(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = f() {
            log::warn!("launcher: {e}");
        }
    });
}

fn run(item: &Item) {
    if item.kind == Kind::Command {
        let id = item.id.clone();
        std::thread::spawn(move || apps::launcher_record(id));
    }
    match item.action.clone() {
        Action::App(id) => {
            blocking(move || apps::launcher_launch(id));
            hide(false);
        }
        Action::System(action) => {
            // Lock and sleep take the screen; the focus shouldn't jump back first.
            hide(!matches!(action, "lock" | "sleep"));
            blocking(move || apps::system_action(action.to_string()));
        }
        Action::ToggleSidebar => {
            hide(true);
            crate::app::set_collapsed(None);
        }
        Action::OpenConfig => {
            hide(false);
            blocking(|| crate::services::open_uri(&crate::paths::config_file().to_string_lossy()));
        }
        Action::WindowsSettings => {
            hide(false);
            blocking(|| crate::services::open_uri("ms-settings:"));
        }
        Action::Theme(id) => {
            hide(true);
            blocking(move || crate::config::set_string(&AppHandle, "theme", &id));
        }
        Action::Copy(text) => {
            hide(true);
            blocking(move || crate::services::clipboard::set_text(&text));
        }
        Action::Web(url) => {
            hide(false);
            blocking(move || apps::open_url(url));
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
        if let Ok(list) = background(async { apps::launcher_apps() }).await {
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

    let all_sections = move || {
        let search_url = config.get().map(|c| c.launcher.search_url).unwrap_or_else(|| "https://www.google.com/search?q={query}".into());
        sections(&query.get(), &apps_list.get(), &commands(&theme().id), &history.get(), &search_url)
    };
    let rows = move || {
        let mut out = Vec::new();
        let mut index = 0;
        for (title, items) in all_sections() {
            out.push(Row::Section(title));
            for item in items {
                out.push(Row::Item(item, index, title));
                index += 1;
            }
        }
        out
    };
    let flat = move || all_sections().into_iter().flat_map(|(_, items)| items).collect::<Vec<_>>();
    let current = move || {
        let f = flat();
        let i = selected.get().min(f.len().saturating_sub(1));
        f.get(i).cloned()
    };
    // A new query selects the first result again.
    effect(move || {
        let _ = query.get();
        selected.set(0);
        confirming.set(None);
    });

    // Keep the selected row in view: rows have fixed heights, so its offset is known.
    let list = element_ref();
    let scroll_y = signal(0.0f32);
    let reveal = move || {
        let target = selected.get_untracked();
        let mut y = 6.0;
        for row in rows() {
            match row {
                Row::Section(_) => y += SECTION,
                Row::Item(_, i, _) if i == target => break,
                Row::Item(..) => y += ROW,
            }
        }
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
        let n = flat().len() as i64;
        if n == 0 {
            return;
        }
        selected.set(((selected.get_untracked() as i64 + delta).rem_euclid(n)) as usize);
        confirming.set(None);
        reveal();
    };
    let activate = move || {
        let Some(item) = current() else { return };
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
    on_key_with("ctrl+k", always(), move |_| step(-1));
    on_key_with("pagedown", always(), move |_| step(8));
    on_key_with("pageup", always(), move |_| step(-8));
    on_key_with("enter", KeyOptions { when: When::Always, ..Default::default() }, move |_| activate());
    on_key_with("escape", KeyOptions { when: When::Always, ..Default::default() }, move |_| {
        if query.get_untracked().is_empty() { hide(true) } else { query.set(String::new()) }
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
                let item = move || match row.get() {
                    Row::Item(i, ..) => i,
                    Row::Section(_) => unreachable!("keyed rows keep their kind"),
                };
                let index = move || match row.get() {
                    Row::Item(_, n, _) => n,
                    Row::Section(_) => 0,
                };
                let on = move || selected.get() == index();
                let ui = |size: f32, weight: FontWeight| move |t: Text| t.font_family(move || SharedString::from(theme().font)).text_size(px(size)).font_weight(weight).text_color(tok(|t| t.text));
                view()
                    .h(px(ROW))
                    .px(px(12.0))
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .rounded(px(10.0))
                    .bg(move || if on() { fade(theme().panel_text, 0.12) } else { Rgba { a: 0.0, ..theme().panel_text } })
                    .on_mouse_move(move |_: &MouseEvent| {
                        if !on() {
                            selected.set(index());
                            confirming.set(None);
                        }
                    })
                    .on_press(move || {
                        selected.set(index());
                        activate();
                    })
                    .child(
                        view()
                            .w(px(24.0))
                            .h(px(24.0))
                            .items_center()
                            .justify_center()
                            .child(when(
                                move || item().icon_key.as_deref().and_then(app_icon).is_some(),
                                move || image(move || SharedString::from(item().icon_key.as_deref().and_then(app_icon).unwrap_or_default())).w(px(24.0)).h(px(24.0)),
                            ))
                            .child(when(
                                move || item().icon_key.is_none() && item().glyph.is_some(),
                                move || image(move || SharedString::from(icon_path(item().glyph.unwrap_or("search")))).w(px(16.0)).h(px(16.0)).tint_color(tok(|t| t.text)),
                            ))
                            .child(when(
                                move || item().glyph.is_none() && (item().kind == Kind::Calculator || item().icon_key.as_deref().and_then(app_icon).is_none()),
                                move || {
                                    ui(14.0, FontWeight::SEMIBOLD)(text(move || {
                                        let i = item();
                                        SharedString::from(if i.kind == Kind::Calculator { "=".into() } else { i.title.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default() })
                                    }))
                                    .opacity(0.7)
                                },
                            )),
                    )
                    .child(ui(14.0, FontWeight::MEDIUM)(text(move || SharedString::from(item().title))).number_of_lines(1).flex_shrink(1.0))
                    .child(ui(13.0, FontWeight::NORMAL)(text(move || SharedString::from(item().subtitle.unwrap_or_default()))).number_of_lines(1).opacity(0.5).hide_if(move || item().subtitle.is_none()))
                    .child(view().flex_1())
                    .child(ui(12.0, FontWeight::NORMAL)(text(move || SharedString::from(item().kind.label()))).opacity(0.4))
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
                                .font_family(move || SharedString::from(theme().font))
                                .text_color(tok(|t| t.text))
                                .opacity(0.5)
                                .hide_if(move || !rows().is_empty()),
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
}
