//! Settings (Pond's settings/Window.qml): a dimmed overlay over the whole screen with the
//! category cards and session buttons revealed in a shuffled stagger, the power-mode
//! selector on the right edge and the updates badge at the bottom; pages open as a
//! centred modal. Escape, the modal's corner button and a click on the dim all go back
//! a level (a sub-page to its page, a page to the cards, the cards close); a sub-page
//! shows where it came from ("Sidebar › Clock") and an arrow instead of ×. On the
//! pages that change the sidebar it shows above the blur, as a live preview.
//!
//! Pages: Appearance (the theme grid, brightness, wallpaper), Sidebar (the widget
//! manager, and a page per widget), System and
//! Information, and the theme editor (from the theme grid).

pub(crate) mod controls;
pub(crate) mod diagnostics;
mod derive;
mod editor;
mod pages;
mod displays;
mod palette;
mod recovery;
#[cfg(test)]
mod vectors;
#[cfg(test)]
mod keyboard_test;
mod sidebar;
mod welcome;
pub mod widgets;

use crate::locale::Msg;
use std::cell::Cell;
use std::time::Duration;

use nsh_core::desktop::{WindowAttributes, WindowCloseCause, WindowKind, WindowLevel, WindowPosition};
use nsh_core::element::desktop::{current_window, displays, window};
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::cards::SidebarCx;
use crate::config::Config;
use crate::hub;
use crate::services::installs::InstallsState;
use crate::services::power::BatteryState;
use crate::ui::*;
use controls::ui;

#[derive(Clone, Copy)]
struct Open {
    /// The sidebar it opened from (its screen).
    cx: SidebarCx,
    /// The window that had the focus, to give it back.
    previous: isize,
    revision: u32,
}

impl PartialEq for Open {
    fn eq(&self, other: &Self) -> bool {
        self.cx.display == other.cx.display && self.previous == other.previous && self.revision == other.revision
    }
}

thread_local! {
    static OPEN: Cell<Option<Signal<Option<Open>>>> = const { Cell::new(None) };
    static PAGE: Cell<Option<Signal<Vec<&'static str>>>> = const { Cell::new(None) };
    static REVISION: Cell<u32> = const { Cell::new(0) };
    /// The sidebar Settings last opened from, to open it again there.
    static LAST: Cell<Option<SidebarCx>> = const { Cell::new(None) };
    /// Open the next page scrolled to its end (the widget offer, after the file dialog).
    static SCROLL_END: Cell<bool> = const { Cell::new(false) };
    /// The theme editor's target: a theme of yours to edit, or None for a new one, and its base.
    static EDITING: std::cell::RefCell<(Option<String>, String)> = std::cell::RefCell::new((None, crate::theme::FALLBACK.into()));
    /// The widget the "widget" page shows (Settings → Sidebar → a widget).
    static WIDGET: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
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

/// The page stack: empty for the category cards, the open page last.
fn pages() -> Signal<Vec<&'static str>> {
    PAGE.with(|c| match c.get() {
        Some(s) => s,
        None => {
            let s = Owner::detached().run(|| signal(Vec::new()));
            c.set(Some(s));
            s
        }
    })
}

/// Whether Settings is open over `display` (the bottom controls' Settings button).
pub fn is_open_on(display: u64) -> bool {
    state().get().is_some_and(|o| o.cx.display == display)
}

pub fn sidebar_removed(cx: SidebarCx) {
    LAST.with(|last| {
        if last.get().is_some_and(|old| old.hwnd == cx.hwnd) { last.set(None); }
    });
    if state().get_untracked().is_some_and(|open| open.cx.hwnd == cx.hwnd) {
        close(false);
    }
}

/// Public routes shared by IPC, the launcher and the Settings page headings.
pub(crate) const PAGES: &[(&str, Msg, &str)] = &[
    ("", Msg::Settings, "settings preferences vijver"),
    ("displays", Msg::Displays, "displays screens monitors sidebar position brightness wallpaper"),
    ("appearance", Msg::Appearance, "appearance themes colours colors wallpaper"),
    ("sidebar", Msg::Sidebar, "sidebar widgets layout profiles"),
    ("system", Msg::System, "system shortcuts hotkeys language notifications launcher startup"),
    ("information", Msg::Information, "information about version update vijver"),
    ("welcome", Msg::Welcome, "welcome getting started"),
    ("diagnostics", Msg::Diagnostics, "diagnostics logs troubleshooting"),
    ("recovery", Msg::Recovery, "recovery backup restore transfer import export"),
    ("updates", Msg::Updates, "updates apps winget packages"),
    ("theme-editor", Msg::ThemeEditor, "theme editor customise customize"),
];

pub fn page_name(name: &str) -> Option<&'static str> {
    PAGES.iter().find(|p| p.0 == name).map(|p| p.0)
}

/// Open Settings over `cx`'s screen, at `page` ("" for the category cards).
pub fn open(cx: SidebarCx, page: &'static str) {
    open_from(cx, page, crate::win::foreground());
}

pub(crate) fn open_from(cx: SidebarCx, page: &'static str, previous: isize) {
    LAST.with(|l| l.set(Some(cx)));
    crate::popup::close(false);
    let previous = state().get_untracked().map(|o| o.previous).unwrap_or(previous);
    let revision = REVISION.with(|r| {
        r.set(r.get() + 1);
        r.get()
    });
    if page == "theme-editor" {
        // From IPC: a new theme based on the current one.
        EDITING.with(|e| *e.borrow_mut() = (None, theme().id));
    }
    pages().set(if page.is_empty() { Vec::new() } else { vec![page] });
    state().set(Some(Open { cx, previous, revision }));
}

pub fn close(give_back: bool) {
    let s = state();
    let Some(o) = s.get_untracked() else { return };
    s.set(None);
    pages().set(Vec::new());
    // A theme link's offer lasts as long as Settings: closing it is "Not now".
    crate::services::theme_install::dismiss();
    if give_back {
        spawn(async move {
            let _ = run_on_main_thread(move || crate::win::set_foreground(o.previous)).await;
        });
    }
}

pub fn toggle(cx: SidebarCx) {
    match state().get_untracked() {
        Some(o) if o.cx.display == cx.display => close(true),
        _ => open(cx, ""),
    }
}

/// Open the theme editor on `id` (a theme of yours) or a new theme based on `base`.
fn edit_theme(id: Option<String>, base: String) {
    EDITING.with(|e| *e.borrow_mut() = (id, base));
    open_page("theme-editor");
}

/// A page that changes the sidebar is open (Appearance, Sidebar and their sub-pages):
/// the sidebar shows above Settings, as a preview.
fn previewing() -> bool {
    matches!(pages().get().last().copied(), Some("displays" | "appearance" | "theme-editor" | "sidebar" | "widget"))
}

fn open_page(page: &'static str) {
    pages().update(|p| p.push(page));
}

/// A widget's own page, over the Sidebar page.
pub(crate) fn open_widget(name: String) {
    WIDGET.with(|w| *w.borrow_mut() = name);
    open_page("widget");
}

/// Open Settings over `cx`'s screen at a widget's page (Escape goes back to the
/// Sidebar page): the weather card without a place, a widget waiting for permission.
pub fn open_widget_page(cx: SidebarCx, name: &str) {
    open(cx, "sidebar");
    open_widget(name.to_string());
}

fn back() {
    let p = pages();
    if p.get_untracked().is_empty() {
        close(true);
    } else {
        p.update(|p| {
            p.pop();
        });
    }
}

/// `ms-settings:` pages and the config file: open them and close Settings.
fn navigate(uri: &'static str) {
    close(false);
    std::thread::spawn(move || {
        let target = if uri == "vijver:config" { crate::paths::config_file().to_string_lossy().to_string() } else { uri.to_string() };
        if let Err(e) = crate::services::open_uri(&target) {
            log::warn!("settings: {e}");
        }
    });
}

/// Pond's session buttons: close the overlay first, then act.
fn session(action: &'static str) {
    close(false);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        if let Err(e) = crate::services::apps::system_action(action.to_string()) {
            log::warn!("session action: {e}");
        }
    });
}

pub fn remove_autostart() {
    pages::apply_autostart(false);
}

/// Keep the Run key in step with `[startup] autostart` (in the app root).
pub fn follow_autostart(config: ReadSignal<Option<Config>>) {
    let last = std::rc::Rc::new(Cell::new(None::<bool>));
    effect(move || {
        let Some(on) = config.get().map(|c| c.startup.autostart) else { return };
        if last.replace(Some(on)) != Some(on) {
            std::thread::spawn(move || pages::apply_autostart(on));
        }
    });
}

/// Keep the user's Path in step with `[startup] path` (in the app root). Applied at
/// start too, so a moved folder takes its old entry's place.
pub fn follow_path(config: ReadSignal<Option<Config>>) {
    let last = std::rc::Rc::new(Cell::new(None::<bool>));
    effect(move || {
        let Some(on) = config.get().map(|c| c.startup.path) else { return };
        if last.replace(Some(on)) != Some(on) {
            std::thread::spawn(move || crate::services::cli_path::apply(on));
        }
    });
}

// ---------- the overlay ----------

fn attributes() -> WindowAttributes {
    let mut a = WindowAttributes::default();
    a.transparent = Some(true);
    a.taskbar = Some(false);
    a.level = Some(WindowLevel::AboveDock);
    a.close_on_blur = Some(true);
    // Escape goes back a page first (below).
    a.close_on_escape = Some(false);
    a.shadow = Some(false);
    a.resizable = Some(false);
    a.movable = Some(false);
    a
}

/// The settings window, while it's open (in the app root).
pub fn settings_window() -> impl IntoElement {
    // The sidebar on Settings' screen steps below it while it's open, so the dim covers
    // it too (appbar::set_covered); on the pages that change it, it comes back above,
    // over the blur, as a preview of the changes (`previewing`).
    let covered = std::rc::Rc::new(Cell::new(None::<(isize, bool)>));
    effect(move || {
        let now = state().get().and_then(|o| o.cx.hwnd.get()).map(|h| (h, !previewing()));
        let before = covered.replace(now);
        if before != now {
            spawn(async move {
                let _ = run_on_main_thread(move || {
                    let bar = |h: isize| windows::Win32::Foundation::HWND(h as *mut _);
                    if let Some((h, _)) = before.filter(|(h, _)| now.map(|n| n.0) != Some(*h)) {
                        crate::appbar::set_covered(bar(h), None);
                    }
                    if let Some((h, cover)) = now {
                        crate::appbar::set_covered(bar(h), Some(cover));
                    }
                })
                .await;
            });
        }
    });
    each(
        move || state().get().into_iter().collect::<Vec<_>>(),
        |o: &Open| o.revision,
        |o, _| {
            let open = o.get_untracked();
            let Some(d) = displays().into_iter().find(|d| d.id.0 == open.cx.display) else { return view().into_element() };
            window()
                .id("settings")
                .kind(WindowKind::Popup)
                .title("Vijver settings")
                .default_position(WindowPosition::At(d.bounds.origin))
                .default_size(d.bounds.size)
                .attributes(attributes())
                .on_open_change(|e| close(e.reason != WindowCloseCause::Blur))
                .content(move || overlay(open.cx, d.bounds.size))
                .into_element()
        },
    )
}

/// Pond: cards appear one by one in a random order, 28 ms apart.
fn shuffled() -> [usize; 10] {
    let mut order = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
    let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as u64).unwrap_or(7) | 1;
    for i in (1..order.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        order.swap(i, (seed % (i as u64 + 1)) as usize);
    }
    order
}

/// When a card shows: once the cards are revealed, after its turn in the shuffled
/// order (Pond's stagger, 28 ms apart).
#[derive(Clone, Copy)]
struct Reveal {
    revealed: Signal<bool>,
    rank: usize,
}

fn reveal_style(v: View, reveal: Reveal) -> View {
    let shown = move || reveal.revealed.get();
    v.opacity(move || if shown() { 1.0f32 } else { 0.0 })
        .scale(move || if shown() { 1.0f32 } else { 0.86 })
        .transition()
        .duration(180.0)
        // Staggered in; all at once out.
        .delay(move || if shown() { reveal.rank as f32 * 28.0 } else { 0.0 })
        .pointer_events(move || if shown() { PointerEvents::Auto } else { PointerEvents::None })
}

/// A category card: square, or `half` height (two stacked in one square's place, as
/// Appearance and Sidebar are), with the glyph at the top left and the name below.
fn category(name: &'static str, glyph: &'static str, size: (f32, f32), half: bool, reveal: Reveal, on_press: impl Fn() + 'static) -> View {
    let hovered = signal(false);
    let updates = crate::hub::subscribe::<crate::services::self_update::SelfUpdate>("self-update");
    // The half card's glyph and name a little smaller, so both fit its 127 px.
    let (inset, glyph_box, scale, name_size, name_bottom) = if half { (24.0, 36.0, 0.75, 28.0, 18.0) } else { (30.0, 48.0, 1.0, 32.0, 26.0) };
    reveal_style(
        view()
            .role(AccessibilityRole::Button).label(name).focusable(true)
            .focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
            .w(px(264.0))
            .h(px(if half { 127.0 } else { 264.0 }))
            .rounded(move || px(theme().panel_radius * 2.0))
            .overflow_hidden()
            .bg(move || {
                let t = theme();
                if hovered.get() { t.el.menu_card_hover } else { t.el.menu_card }
            })
            .border_1()
            .border_color(move || if hovered.get() { fade(theme().accent, 0.45) } else { theme().panel_outline })
            .transition_colors()
            .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
            .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
            .on_press(on_press)
            .child(
                view()
                    .absolute()
                    .left(px(inset))
                    .top(px(inset))
                    .w(px(glyph_box))
                    .h(px(glyph_box))
                    .items_center()
                    .justify_center()
                    // Pond's illustrations are white; on light themes they're dark.
                    .child(image(move || SharedString::from(icon_path(glyph))).w(px(size.0.max(size.1) * scale)).h(px(size.0.max(size.1) * scale)).tint_color(tok(|t| if t.light { Rgba { r: 0.1, g: 0.1, b: 0.1, a: 1.0 } } else { Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } }))),
            )
            .child(
                text(name)
                    .absolute()
                    .left(px(inset))
                    .bottom(px(name_bottom))
                    .font_family(move || SharedString::from(theme().font_display))
                    .text_size(px(name_size))
                    .letter_spacing(px(-name_size * 0.02))
                    .text_color(tok(|t| t.text)),
            )
            // Information holds Vijver's own updates: a new version shows on its card.
            .child(
                view()
                    .absolute()
                    .right(px(inset))
                    .top(px(inset))
                    .h(px(26.0))
                    .px(px(10.0))
                    .justify_center()
                    .rounded(px(13.0))
                    .bg(tok(|t| t.accent))
                    .child(ui("Update", 12.0).font_weight(FontWeight::MEDIUM).text_color(tok(|t| t.on_accent)))
                    .hide_if(move || glyph != "settings-information" || !updates.get().is_some_and(|s| s.status == "available" && s.latest.is_some())),
            ),
        reveal,
    )
}

fn session_button(name: &'static str, glyph: &'static str, color: fn(&crate::theme::Theme) -> Rgba, dot: bool, reveal: Reveal, action: &'static str) -> View {
    let hovered = signal(false);
    let deep = |c: Rgba| {
        let l = crate::theme::luminance(c);
        if l > 0.3 { mix(c, Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, 0.3) } else { mix(c, Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, 0.22) }
    };
    reveal_style(
        view()
            .w(px(127.0))
            .h(px(127.0))
            .child(
                view()
                    .absolute()
                    .inset_0()
                    .rounded(move || px(theme().panel_radius * 1.5))
                    .items_center()
                    .justify_center()
                    .bg(move || {
                        let t = theme();
                        if hovered.get() { color(&t) } else { t.el.menu_card }
                    })
                    .border_1()
                    .border_color(tok(|t| t.panel_outline))
                    .transition_colors()
                    .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
                    .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
                    .role(AccessibilityRole::Button).label(name).focusable(true)
                    .focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
                    .on_press(move || session(action))
                    .child(
                        view()
                            .w(px(80.0))
                            .h(px(80.0))
                            .rounded(move || px(40.0 * theme().control_roundness))
                            .items_center()
                            .justify_center()
                            .bg(move || {
                                let t = theme();
                                if hovered.get() { deep(color(&t)) } else { fade(t.panel_text, if t.light { 0.07 } else { 0.15 }) }
                            })
                            .child(image(move || SharedString::from(icon_path(glyph))).w(px(32.0)).h(px(32.0)).tint_color(move || {
                                let t = theme();
                                if hovered.get() {
                                    if crate::theme::luminance(deep(t.status_good)) > 0.4 { Rgba { r: 0.11, g: 0.11, b: 0.1, a: 1.0 } } else { Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } }
                                } else {
                                    t.panel_text
                                }
                            })),
                    )
                    .child(view().absolute().left(px(110.0)).top(px(11.0)).w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(tok(|t| t.status_danger)).hide_if(move || !dot)),
            )
            .child(
                // The name, beside it while hovered.
                text(name)
                    .absolute()
                    .left(px(143.0))
                    .top(px(45.0))
                    .font_family(move || SharedString::from(theme().font_display))
                    .text_size(px(32.0))
                    .line_height(px(36.0))
                    .letter_spacing(px(-0.64))
                    .text_color(move || color(&theme()))
                    .opacity(move || if hovered.get() { 0.7f32 } else { 0.0 })
                    .transition_opacity()
                    .pointer_events(PointerEvents::None),
            ),
        reveal,
    )
}

/// Pond's power-mode selector on the right edge.
fn profiles() -> View {
    let battery = hub::subscribe::<BatteryState>("battery");
    let current = move || battery.get().and_then(|b| b.profile);
    let modes: [(&'static str, &'static str, fn(&crate::theme::Theme) -> Rgba); 3] =
        [("eco", "Eco", |t| t.el.power_eco), ("balanced", "Balanced", |t| t.el.power_balanced), ("performance", "Performance", |t| t.el.power_performance)];
    let mut body = view().w(px(56.0)).h(px(136.0)).rounded(px(12.0)).bg(tok(|t| fade(t.panel_text, 0.14))).items_center().justify_center();
    for (id, name, accent) in modes {
        let hovered = signal(false);
        let selected = move || current().as_deref() == Some(id);
        let lit = move || selected() || hovered.get();
        body = body.child(
            view()
                .w(px(40.0))
                .h(px(40.0))
                .rounded(px(20.0))
                .items_center()
                .justify_center()
                .bg(move || {
                    let t = theme();
                    if selected() { fade(accent(&t), 0.1) } else if hovered.get() { fade(t.panel_text, 0.06) } else { Rgba { a: 0.0, ..t.panel_text } }
                })
                .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
                .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
                .role(AccessibilityRole::Button).label(name).focusable(true)
                .focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
                .on_press(move || {
                    std::thread::spawn(move || {
                        if let Err(e) = crate::services::power::power_set_profile(id.to_string()) {
                            log::warn!("power mode: {e}");
                        }
                    });
                })
                .child(
                    image(move || SharedString::from(icon_path(&if lit() { format!("{id}-active") } else { id.to_string() })))
                        .w(px(20.0))
                        .h(px(20.0))
                        .tint_color(move || if lit() { accent(&theme()) } else { theme().panel_text })
                        .opacity(move || if lit() { 1.0f32 } else { 0.5 }),
                )
                .child(
                    text(name)
                        .absolute()
                        .right(px(56.0))
                        .font_family(move || SharedString::from(theme().font_display))
                        .text_size(px(20.0))
                        .text_color(move || accent(&theme()))
                        .opacity(move || if hovered.get() { 0.7f32 } else { 0.0 })
                        .pointer_events(PointerEvents::None),
                ),
        );
    }
    view()
        .w(px(56.0))
        .h(px(143.0))
        .hide_if(move || current().is_none())
        .child(view().absolute().left(px(20.0)).top(px(0.0)).w(px(16.0)).h(px(5.0)).rounded(px(2.0)).bg(tok(|t| fade(t.panel_text, 0.14))))
        .child(body.absolute().top(px(7.0)))
}

/// The sidebar profiles on the overlay's left edge, as the power modes are on its right,
/// in a block like the category cards:
/// each one's initials, the one in use lit, its name on hover. Hidden with one profile.
fn sidebar_profiles() -> View {
    let config = hub::subscribe::<Config>("config");
    let sidebar = move || config.get().unwrap_or_default().sidebar;
    let names = move || sidebar().profile_names();
    let item = move |name: ReadSignal<String>| {
        let name = name.get_untracked();
        let hovered = signal(false);
        let n1 = name.clone();
        let selected = computed(move || sidebar().profile == n1);
        let lit = move || selected.get() || hovered.get();
        let to = name.clone();
        view()
            .w(px(40.0))
            .h(px(40.0))
            .rounded(px(20.0))
            .items_center()
            .justify_center()
            .bg(move || {
                let t = theme();
                if selected.get() { fade(t.accent, 0.14) } else if hovered.get() { fade(t.panel_text, 0.06) } else { Rgba { a: 0.0, ..t.panel_text } }
            })
            .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
            .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
            .role(AccessibilityRole::Button).label(format!("{} · {name}", Msg::Sidebar.text())).focusable(true)
            .focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
            .on_press(move || {
                let to = to.clone();
                std::thread::spawn(move || {
                    if let Err(e) = crate::config::use_profile(&to) {
                        log::warn!("sidebar profile: {e}");
                    }
                });
            })
            .child(
                text(crate::cards::profiles::initials(&name))
                    .font_family(move || SharedString::from(theme().font))
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || if lit() { theme().accent } else { theme().panel_text })
                    .opacity(move || if lit() { 1.0f32 } else { 0.55 }),
            )
            .child(
                text(name.clone())
                    .absolute()
                    .left(px(56.0))
                    // Its own width: on this side it would otherwise shrink to nothing.
                    .w(px(320.0))
                    .number_of_lines(1)
                    .font_family(move || SharedString::from(theme().font_display))
                    .text_size(px(20.0))
                    .text_color(tok(|t| t.accent))
                    .opacity(move || if hovered.get() { 0.7f32 } else { 0.0 })
                    .pointer_events(PointerEvents::None),
            )
    };
    // A plain block, as the category cards are.
    view()
        .w(px(56.0))
        .py(px(8.0))
        .rounded(move || px(theme().panel_radius * 2.0))
        .bg(tok(|t| t.el.menu_card))
        .border_1()
        .border_color(tok(|t| t.panel_outline))
        .items_center()
        .hide_if(move || names().len() < 2)
        .child(each(names, |n: &String| n.clone(), move |n, _| item(n)))
}

/// Pond's updates badge: what winget found, Updating with the dots, Update complete,
/// Restart recommended; click to act.
fn updates_badge() -> View {
    let installs = hub::subscribe::<InstallsState>("installs");
    let u = move || installs.get().map(|s| s.updates).unwrap_or_default();
    let status = move || {
        let updates = u();
        if updates.check == crate::services::installs::Check::Checking { "checking".into() } else { updates.status }
    };
    let hovered = signal(false);
    let frame = signal(0usize);
    set_interval(Duration::from_millis(500), move || {
        if status() == "updating" {
            frame.update(|f| *f = (*f + 1) % 5)
        }
    });
    let accent = move || if status() == "complete" { theme().status_good } else { theme().el.update_available };
    let restart_hovered = move || status() == "restart" && hovered.get();
    let label = move || {
        SharedString::from(match status().as_str() {
            "available" if u().packages.len() > 1 => format!("{} updates available", u().packages.len()),
            "available" => "Update available".into(),
            "checking" => "Checking app updates…".into(),
            "check-failed" => "App update check failed".into(),
            "updating" => "Updating".into(),
            "complete" => "Update complete".into(),
            "restart" => if hovered.get() { "Click to restart".into() } else { "Restart recommended".into() },
            _ => String::new(),
        })
    };
    let dot_colors: [fn(&crate::theme::Theme) -> Rgba; 5] = [|t| t.accent, |t| t.status_caution, |t| t.status_special, |t| t.status_warning, |t| t.status_good];
    let mut dots = view().w(px(16.0)).h(px(16.0)).hide_if(move || status() != "updating");
    for (i, (x, y)) in [(6.0, 0.0), (12.0, 6.0), (6.0, 12.0), (0.0, 6.0), (6.0, 6.0)].into_iter().enumerate() {
        let color = dot_colors[i];
        dots = dots.child(view().absolute().left(px(x)).top(px(y)).w(px(4.0)).h(px(4.0)).rounded(px(2.0)).bg(move || if frame.get() == i { color(&theme()) } else { fade(theme().panel_text, 0.2) }));
    }
    view()
        .h(px(36.0))
        .px(px(14.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .rounded(px(18.0))
        .bg(move || if restart_hovered() { accent() } else { fade(accent(), 0.1) })
        .hide_if(move || status().is_empty())
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .role(AccessibilityRole::Button).focusable(move || status() != "updating")
        .focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
        .on_press(move || match status().as_str() {
            // The list first: choose which apps to update there.
            "available" | "checking" | "check-failed" => open_page("updates"),
            "complete" => crate::services::installs::updates_acknowledge(),
            "restart" => session("restart"),
            _ => {}
        })
        .child(icon("updates-complete", 16.0, tok(|t| t.status_good)).hide_if(move || status() != "complete"))
        .child(image(|| SharedString::from(icon_path("updates-restart"))).w(px(16.0)).h(px(16.0)).tint_color(move || if restart_hovered() { theme().on_accent } else { accent() }).hide_if(move || status() != "restart"))
        .child(dots)
        .child(ui(label, 14.0).font_weight(FontWeight::MEDIUM).text_color(move || if restart_hovered() { theme().on_accent } else { accent() }))
        .child(icon("updates-available", 16.0, tok(|t| t.el.update_available)).hide_if(move || status() != "available"))
}

/// Pond's modal: the page's title, its content (scrolling), the close button at its
/// top right corner.
fn modal(page: &'static str, height: f32, cx: SidebarCx) -> View {
    let widget = WIDGET.with(|w| w.borrow().clone());
    let title = if page == "widget" {
        sidebar::widget_title(&widget)
    } else {
        PAGES.iter().find(|p| p.0 == page).map(|p| p.1.text()).unwrap_or(page).to_string()
    };
    // A sub-page names the page it came from, which goes back to it.
    let parent = match page {
        "widget" => Some(Msg::Sidebar.text()),
        "theme-editor" => Some(Msg::Appearance.text()),
        "diagnostics" => Some(Msg::Information.text()),
        "recovery" => Some(Msg::Diagnostics.text()),
        _ => None,
    };
    let full_height = (height - 70.0).max(200.0);
    let content: AnyElement = match page {
        "displays" => displays::page(cx.display).into_element(),
        "appearance" => pages::appearance(navigate, edit_theme).into_element(),
        "theme-editor" => {
            let (id, base) = EDITING.with(|e| e.borrow().clone());
            editor::editor(id, base, back).into_element()
        }
        "system" => pages::system(navigate).into_element(),
        "information" => pages::information().into_element(),
        "welcome" => welcome::page().into_element(),
        "diagnostics" => diagnostics::page().into_element(),
        "recovery" => recovery::controls(None).into_element(),
        "updates" => pages::app_updates(|| close(false)).into_element(),
        // Below the title (82) and above the bottom padding (30).
        "sidebar" => sidebar::sidebar_page(open_widget, full_height - 112.0).into_element(),
        "widget" => sidebar::widget_page(widget).into_element(),
        other => ui(format!("No page \"{other}\""), 14.0).px(px(30.0)).into_element(),
    };
    let _ = cx;
    let scroller = element_ref();
    if SCROLL_END.with(|s| s.replace(false)) {
        // Past the end: the scroll view stops at its last content.
        set_timeout(Duration::from_millis(150), move || scroller.scroll_to(Point { x: px(0.0), y: px(100_000.0) }, true));
    }
    let font = move |t: Text| {
        t.font_family(move || SharedString::from(theme().font_display))
            .text_size(px(32.0))
            .line_height(px(42.0))
            .letter_spacing(px(-0.64))
            .text_color(tok(|t| t.text))
    };
    let mut heading = view().h(px(82.0)).px(px(30.0)).pt(px(20.0)).flex_row().items_start();
    if let Some(parent) = parent {
        // The breadcrumb: "Sidebar › Clock", the parent fainter and a way back.
        heading = heading
            .child(font(text(parent)).opacity(0.45).hover(|s| s.opacity(0.75)).on_press(back))
            .child(font(text(" › ")).opacity(0.3));
    }
    let heading = heading.child(font(text(SharedString::from(title))).flex_shrink(1.0).number_of_lines(1));
    let error = hub::subscribe::<String>("config-error");
    let warning = ui(move || {
        let message = error.get().unwrap_or_default();
        SharedString::from(format!("Couldn't apply config.toml. Click to open the file.\n{}", message.lines().next().unwrap_or("")))
    }, 13.0)
    .text_color(tok(|t| t.status_danger))
    .px(px(30.0))
    .pb(px(10.0))
    .number_of_lines(2)
    .on_press(|| navigate("vijver:config"))
    .hide_if(move || error.get().is_none_or(|e| e.is_empty()));
    view()
        .w(px(if matches!(page, "theme-editor" | "sidebar") { 900.0 } else { 580.0 }))
        .max_h(px(full_height))
        // The Sidebar page at its full height, so filtering its widgets doesn't shrink
        // the modal and move the search field while you type.
        .h(move || if page == "sidebar" { px(full_height).into() } else { Length::Auto })
        .rounded(move || px(theme().panel_radius * 4.0))
        .windows_backdrop(move || theme().glass.then(nsh_core::WindowsBackdrop::default))
        .bg(move || {
            let t = theme();
            if t.panel_gradient.is_empty() { t.panel_fill } else { t.panel_gradient[t.panel_gradient.len() / 2] }
        })
        // Clicks inside the modal don't reach the dim (which closes).
        .focusable(false)
        .on_press(|| {})
        .child(heading)
        .child(warning)
        .child(scroll().element_ref(&scroller).flex_shrink(1.0).child(view().pb(px(30.0)).child(content)))
        // The outline, a layer of its own under the close button (a view's own border
        // draws over its children, so it ran through the button).
        .child(
            view()
                .absolute()
                .inset_0()
                .rounded(move || px(theme().panel_radius * 4.0))
                .border_1()
                .border_color(tok(|t| t.panel_outline))
                .pointer_events(PointerEvents::None),
        )
        .child(
            view()
                .absolute()
                .right(px(-20.0))
                .top(px(-13.0))
                .w(px(40.0))
                .h(px(40.0))
                .rounded(px(12.0))
                .items_center()
                .justify_center()
                .bg(tok(|t| t.panel_control))
                .border_1()
                .border_color(tok(|t| t.panel_outline))
                .hover(|s| s.bg(tok(|t| t.accent)))
                .role(AccessibilityRole::Button).label(if parent.is_some() { Msg::Back.text() } else { Msg::ClosePage.text() })
                .focusable(true).focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
                .on_press(back)
                // What it does, as Escape and a click outside do too: a sub-page goes back
                // (an arrow), a page closes (×) to the category cards.
                .child(if parent.is_some() {
                    icon("accordion-chevron", 18.0, tok(|t| t.panel_text)).rotate(nsh_core::geometry::deg(90.0))
                } else {
                    icon("close", 20.0, tok(|t| t.panel_text))
                }),
        )
}

fn bind_back() {
    on_key_with("escape", KeyOptions { when: When::Always, ..Default::default() }, move |_| back());
}

fn overlay(cx: SidebarCx, size: Size<Points>) -> impl IntoElement {
    let ranks = shuffled();
    let revealed = signal(false);
    let page = move || pages().get().last().copied();
    // The stagger runs each time the cards show: hidden, then revealed on the next
    // frame, so their transitions run (each after its rank's delay).
    effect(move || {
        if page().is_none() {
            revealed.set(false);
            request_animation_frame(move |_| revealed.set(true));
        }
    });
    let shown = move |slot: usize| Reveal { revealed, rank: ranks[slot] };
    // The whole screen, the sidebar's strip included (its dim covers the sidebar): NSH
    // opens it in the work area beside the strip, so it moves itself out once it's open.
    let win = current_window();
    let covered = std::rc::Rc::new(Cell::new(false));
    effect(move || {
        if win.state().is_some_and(|s| s.visible) && !covered.replace(true) {
            spawn(async move {
                let _ = run_on_main_thread(|| {
                    if let Some(hwnd) = crate::win::find_own_window("Vijver settings") {
                        crate::win::cover_monitor(hwnd);
                    }
                })
                .await;
            });
        }
    });
    bind_back();

    let categories = view()
        .w(px(675.0))
        .h(px(538.0))
        // Appearance and Sidebar share the first square, one above the other.
        .child(view().absolute().left(px(0.0)).top(px(0.0)).child(category(Msg::Appearance.text(), "session-appearance", (48.0, 48.0), true, shown(0), || open_page("appearance"))))
        .child(view().absolute().left(px(0.0)).top(px(137.0)).child(category(Msg::Sidebar.text(), "session-sidebar", (48.0, 48.0), true, shown(8), || open_page("sidebar"))))
        .child(view().absolute().left(px(274.0)).top(px(0.0)).child(category("Bluetooth", "settings-bluetooth", (30.0, 48.0), true, shown(1), move || {
            close(false);
            crate::popup::toggle("bluetooth", cx);
        })))
        .child(view().absolute().left(px(274.0)).top(px(137.0)).child(category(Msg::Displays.text(), "session-system", (42.0, 36.0), true, shown(9), || open_page("displays"))))
        .child(view().absolute().left(px(0.0)).top(px(274.0)).child(category(Msg::System.text(), "session-system", (42.0, 36.0), false, shown(2), || open_page("system"))))
        .child(view().absolute().left(px(274.0)).top(px(274.0)).child(category(Msg::Information.text(), "settings-information", (48.0, 48.0), false, shown(3), || open_page("information"))))
        .child(view().absolute().left(px(548.0)).top(px(0.0)).child(session_button("Lock screen", "session-lock", |t| t.el.session_lock, false, shown(4), "lock")))
        .child(view().absolute().left(px(548.0)).top(px(137.0)).child(session_button("Sleep", "session-sleep", |t| t.el.session_sleep, false, shown(5), "sleep")))
        .child(view().absolute().left(px(548.0)).top(px(274.0)).child(session_button("Restart", "session-restart", |t| t.el.session_restart, false, shown(6), "restart")))
        .child(view().absolute().left(px(548.0)).top(px(411.0)).child(session_button("Power off", "session-power", |t| t.el.session_power, true, shown(7), "shutdown")));

    // On the pages that change the sidebar (Appearance, Sidebar and theirs) the sidebar
    // shows above this window, over the blur (settings_window): the pages centre in the
    // rest of the screen.
    let strip = move || px(if previewing() { cx.reserved.get() } else { 0.0 });

    view()
        .w(size.width)
        .h(size.height)
        .child(
            // The dim: Pond's tint at the theme's overlay-dim over the system blur, so the
            // translucent cards blur what's underneath. A click on it goes back a level,
            // as Escape and the modal's corner button do.
            view()
                .absolute()
                .inset_0()
                .child(view().absolute().inset_0().pointer_events(PointerEvents::None).windows_backdrop(|| Some(nsh_core::WindowsBackdrop::default())))
                .child(view().absolute().inset_0().pointer_events(PointerEvents::None).bg(move || {
                    let t = theme();
                    let tint = t.el.overlay_tint;
                    fade(tint, t.overlay_dim)
                }))
                .on_press(back),
        )
        .child(
            view()
                .absolute()
                .top(px(0.0))
                .right(move || if cx.right.get() { strip() } else { px(0.) })
                .bottom(px(0.0))
                .left(move || if cx.right.get() { px(0.) } else { strip() })
                .items_center()
                .justify_center()
                .pointer_events(PointerEvents::BoxNone)
                .child(when(move || page().is_none(), move || categories.clone()))
                .child(each(move || page().into_iter().collect::<Vec<_>>(), |p: &&'static str| *p, move |p, _| modal(p.get_untracked(), size.height.0, cx))),
        )
        .child(view().absolute().right(px(10.0)).top(px(size.height.0 / 2.0 - 72.0)).hide_if(move || page().is_some()).child(profiles()))
        // The sidebar profiles on the left edge (the sidebar is under the dim here).
        .child(
            view()
                .absolute()
                .top(px(0.0))
                .bottom(px(0.0))
                .left(px(10.0))
                .justify_center()
                .pointer_events(PointerEvents::BoxNone)
                .hide_if(move || page().is_some())
                .child(sidebar_profiles()),
        )
        .child(view().absolute().left(px(0.0)).right(px(0.0)).bottom(px(15.0)).items_center().pointer_events(PointerEvents::BoxNone).hide_if(move || page().is_some()).child(updates_badge()))
}

/// Install a widget from a .zip: Windows' file dialog would take the focus and close
/// Settings, so Settings closes first and opens again on the Sidebar page, offering
/// what was picked (services/widget_install.rs).
fn pick_widget_zip() {
    let Some(cx) = LAST.with(|l| l.get()) else { return };
    close(false);
    // The dialog on a thread of its own: it sets COM up as it needs (single-threaded),
    // which a pooled thread that already has COM another way can't.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        match crate::services::widget_install::pick_zip() {
            Ok(Some(path)) => crate::services::widget_install::offer_zip(&path),
            Ok(None) => {}
            Err(e) => log::warn!("widget install: {e}"),
        }
        let _ = tx.send(());
    });
    // A task ends with its owner, and closing Settings drops this button's: wait under
    // the shared app-lifetime owner.
    detached_run(|| {
        spawn(async move {
            let _ = blocking(move || rx.recv()).await;
            SCROLL_END.with(|s| s.set(true));
            open(cx, "sidebar");
        })
    });
}
