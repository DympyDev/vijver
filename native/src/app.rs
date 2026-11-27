//! The app root: one sidebar window per display (Pond's `Variants { model: screens }`),
//! each a transparent, click-through AppBar holding the card stacks from config.toml.

use std::cell::Cell;
use std::rc::Rc;

use nsh_core::desktop::{Display, WindowAttributes, WindowKind, WindowLevel, WindowPointerEvents, WindowPosition};
use nsh_core::element::desktop::{current_window, displays, window};
use nsh_core::prelude::*;

use crate::cards::{SidebarCx, card_for};
use crate::config::Config;
use crate::hub;
use crate::services::audio::AudioState;
use crate::ui::*;

#[component]
pub fn App() -> impl IntoElement {
    let config = hub::subscribe::<Config>("config");
    let cfg = move || config.get().unwrap_or_default();
    register_fonts();
    let theme = install_theme(&cfg().theme);
    // VIJVER_START_COLLAPSED=1 overrides config.toml (testing the collapsed layout).
    let progress = install_progress(!cfg().sidebar.expanded || std::env::var_os("VIJVER_START_COLLAPSED").is_some());
    // Theme follows config.toml (and the editor saving it) live.
    effect(move || {
        let id = cfg().theme;
        if theme.get_untracked().id != id {
            log::info!("theme: {id}");
            theme.set(crate::theme::load(&id));
        }
    });
    let _ = progress;
    crate::widgets::follow_theme();
    crate::ipc::listen();
    crate::launcher::follow_hotkey(config);
    crate::osd::follow(config);
    let screens = move || {
        let all = displays();
        if cfg().sidebar.screens == "primary" { all.into_iter().filter(|d| d.primary).collect() } else { all }
    };
    view()
        .child(each(screens, |d: &Display| d.id, move |d, _| sidebar(d.get_untracked(), config)))
        .child(crate::popup::popups())
        .child(crate::launcher::launcher_window())
        .child(crate::toast::toasts())
        .child(crate::osd::osd_window())

}

fn reserved_width(collapsed: bool) -> f32 {
    OUTER_MARGIN + if collapsed { CARD_COLLAPSED } else { CARD_EXPANDED }
}

fn sidebar(display: Display, config: ReadSignal<Option<Config>>) -> impl IntoElement {
    let title = format!("Vijver sidebar {}", display.id.0);
    let b = display.bounds;
    let content_title = title.clone();
    let width = reserved_width(progress() > 0.5);
    window()
        .id(format!("sidebar-{}", display.id.0))
        .kind(WindowKind::Popup)
        .title(title)
        .display(display.id)
        .default_position(WindowPosition::At(Point { x: b.origin.x, y: b.origin.y }))
        .default_size(Size { width: px(width), height: b.size.height })
        .attributes(sidebar_attributes())
        .content(move || sidebar_content(content_title.clone(), config, display.id.0, b.origin))
}

fn sidebar_attributes() -> WindowAttributes {
    let mut a = WindowAttributes::default();
    a.transparent = Some(true);
    a.taskbar = Some(false);
    a.focusable = Some(false);
    a.activate = Some(false);
    a.close_on_blur = Some(false);
    a.close_on_escape = Some(false);
    a.level = Some(WindowLevel::Floating);
    // Gaps between the cards pass clicks through to the windows behind (Pond's mask).
    a.pointer_events = Some(WindowPointerEvents::BoxNone);
    a.shadow = Some(false);
    a.resizable = Some(false);
    a.movable = Some(false);
    a
}

fn sidebar_content(title: String, config: ReadSignal<Option<Config>>, display: u64, origin: Point<Points>) -> impl IntoElement {
    let cx = SidebarCx { monitor: signal(None), hwnd: signal(None), display, origin: signal(origin) };
    // Reserve the strip as an AppBar once the window is on screen, and learn which
    // screen it is in LeopardWM's terms.
    let attached = Rc::new(Cell::new(false));
    let win = current_window();
    effect(move || {
        let visible = win.state().is_some_and(|s| s.visible);
        if visible && !attached.replace(true) {
            let title = title.clone();
            let width = reserved_width(progress() > 0.5);
            spawn(async move {
                let device = run_on_main_thread(move || {
                    let hwnd = crate::win::find_own_window(&title)?;
                    crate::appbar::attach(hwnd, width as f64);
                    Some((crate::win::monitor_device(hwnd), hwnd.0 as isize))
                })
                .await
                .ok()
                .flatten();
                log::info!("sidebar on {:?}", device.as_ref().map(|d| &d.0));
                cx.monitor.set(device.as_ref().map(|d| d.0.clone()));
                cx.hwnd.set(device.map(|d| d.1));
                crate::ipc::register(cx);
                // VIJVER_OPEN_POPUP=calendar|battery opens a popup from the first sidebar up (testing).
                if let Ok(name) = std::env::var("VIJVER_OPEN_POPUP") {
                    let popup = match name.as_str() { "calendar" => Some("calendar"), "battery" => Some("battery"), "audio" => Some("audio"), "wifi" => Some("wifi"), "bluetooth" => Some("bluetooth"), _ => None };
                    if let (None, Some(popup)) = (crate::popup::current(), popup) {
                        crate::popup::toggle(popup, cx);
                    }
                }
            });
        }
    });

    let cfg = move || config.get().unwrap_or_default();
    let shown = move |name: &str| !(progress() >= 0.56 && cfg().sidebar.hide_collapsed.iter().any(|h| h == name));
    let stack = move |names: fn(&Config) -> Vec<String>| {
        view().pointer_events(PointerEvents::BoxNone).mt(px(-CARD_GAP)).child(each(
            move || names(&cfg()),
            |n: &String| n.clone(),
            move |name, _| {
                let n = name.get_untracked();
                let hide = n.clone();
                view().pointer_events(PointerEvents::BoxNone).hide_if(move || !shown(&hide)).child(card_for(&n, cx))
            },
        ))
    };

    view()
        .pointer_events(PointerEvents::BoxNone)
        .flex_1()
        .pl(px(OUTER_MARGIN))
        .py(px(OUTER_MARGIN))
        .justify_between()
        .child(
            view()
                .pointer_events(PointerEvents::BoxNone)
                .child(stack(|c| c.sidebar.cards.clone()))
                // Pond KeyboardFeedback: the layouts at the end of the top stack.
                .child(card().hide_if(move || crate::osd::inline_on(cx.monitor.get().as_deref()) != Some("keyboard")).child(crate::osd::keyboard())),
        )
        .child(
            view()
                .pointer_events(PointerEvents::BoxNone)
                .child(stack(|c| c.sidebar.bottom.clone()))
                // Pond BrightnessFeedback: above the controls.
                .child(card().hide_if(move || crate::osd::inline_on(cx.monitor.get().as_deref()) != Some("brightness")).child(crate::osd::brightness()))
                .child(controls(cx)),
        )
}

/// Pond's BottomControls.qml: Wi-Fi (its icon the connection state) and Sound open
/// their panels and stay selected while they're open; Collapse. (Settings isn't
/// ported yet.) A row expanded, a column collapsed.
fn controls(cx: crate::cards::SidebarCx) -> impl IntoElement {
    let audio = hub::subscribe::<AudioState>("audio");
    let wifi = hub::subscribe::<crate::services::wifi::WifiState>("wifi");
    let muted = move || audio.get().is_some_and(|a| a.output.muted);
    let collapsed = move || progress() >= 0.56;
    // Pond wifi/State.qml statusIcon.
    let network_icon = move || match wifi.get() {
        None => "wifi",
        Some(w) if w.wired.is_some() => if w.internet { "ethernet" } else { "ethernet-no-internet" },
        Some(w) if w.connected.is_some() => if w.internet { "wifi" } else { "no-internet" },
        Some(_) => "disconnected",
    };
    let panel_button = move |name: &'static str, glyph: Box<dyn Fn() -> &'static str>, size: f32| {
        view()
            .w(px(32.0))
            .h(px(32.0))
            .items_center()
            .justify_center()
            .rounded(move || px(16.0 * theme().control_roundness.max(0.25)))
            .bg(move || {
                let open = crate::popup::current().is_some_and(|o| o.name == name && o.display == cx.display);
                if open { theme().card_control_selected } else { theme().card_control }
            })
            .transition_colors()
            .hover(|s| s.bg(tok(|t| t.card_control_hover)))
            .on_press(move || crate::popup::toggle(name, cx))
            .child(image(move || SharedString::from(icon_path(glyph()))).w(px(size)).h(px(size)).tint_color(tok(|t| t.card_text)))
    };
    // Pond: a volume change reveals the slider above the buttons (expanded only).
    let volume_feedback = move || crate::osd::inline_on(cx.monitor.get().as_deref()) == Some("volume");
    card()
        .h(move || px(lerp(48.0, 128.0, collapse_height(progress())) + if volume_feedback() { 32.0 } else { 0.0 }))
        .p(px(8.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(view().w(px(140.0)).h(px(24.0)).pl(px(4.0)).hide_if(move || !volume_feedback()).child(crate::osd::volume(132.0)))
        .child(panel_button("wifi", Box::new(network_icon), 16.0))
        .child(panel_button("audio", Box::new(move || if muted() { "volume-mute" } else { "sound" }), 18.0))
        .child(
            view()
                .w(px(32.0))
                .h(px(32.0))
                .items_center()
                .justify_center()
                .rounded(move || px(16.0 * theme().control_roundness.max(0.25)))
                .transition_colors()
                .hover(|s| s.bg(tok(|t| t.card_control_hover)))
                .on_press(toggle_collapse)
                .child(icon("collapse", 12.0, tok(|t| t.card_text)).rotate(move || nsh_core::geometry::deg(if collapsed() { -90.0 } else { 90.0 }))),
        )
}


fn toggle_collapse() {
    set_collapsed(None);
}

/// Collapse (`Some(true)`), expand (`Some(false)`) or toggle (`None`) every sidebar.
pub fn set_collapsed(to: Option<bool>) {
    let Some(p) = progress_signal() else { return };
    let collapse = to.unwrap_or(p.get_untracked() < 0.5);
    if collapse == (p.get_untracked() >= 0.5) {
        return;
    }
    let set_width = move |collapsed: bool| {
        let w = reserved_width(collapsed) as f64;
        spawn(async move {
            let _ = run_on_main_thread(move || crate::appbar::set_width_all(w)).await;
        });
    };
    if collapse {
        animate_progress(p, 1.0);
        // The strip shrinks once the cards have (Pond's order).
        set_timeout(std::time::Duration::from_millis(320), move || set_width(true));
    } else {
        set_width(false);
        animate_progress(p, 0.0);
    }
}
