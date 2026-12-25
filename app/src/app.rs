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
    let windows_light = hub::subscribe::<bool>("windows-light");
    let active = move || cfg().active_theme(windows_light.get().unwrap_or(true)).to_string();
    register_fonts();
    let theme = install_theme(&active());
    // VIJVER_START_COLLAPSED=1 overrides config.toml (testing the collapsed layout).
    let progress = install_progress(!cfg().sidebar.expanded || std::env::var_os("VIJVER_START_COLLAPSED").is_some());
    // Theme follows config.toml (and the editor saving it) and Windows' app mode live,
    // and is loaded again when Windows' accent changes (for tokens set to "windows";
    // `set` skips the update when nothing changed).
    let accent = hub::subscribe::<crate::services::appmode::AccentPalette>("windows-accent");
    let last_accent = std::cell::RefCell::new(accent.get_untracked());
    // An import can supply a missing theme without changing the configured id.
    let themes = hub::subscribe::<u64>("themes-revision");
    let last_revision = Cell::new(themes.get_untracked());
    effect(move || {
        let id = active();
        let now = accent.get();
        let accent_changed = *last_accent.borrow() != now;
        let revision = themes.get();
        let themes_changed = last_revision.replace(revision) != revision;
        if theme.get_untracked().id != id || accent_changed || themes_changed {
            *last_accent.borrow_mut() = now;
            log::info!("theme: {id}");
            let next = crate::theme::load(&id);
            if theme.get_untracked() != next {
                theme.set(next);
            }
        }
    });
    let _ = progress;
    crate::widgets::follow_theme();
    crate::ipc::listen();
    crate::launcher::follow_hotkey(config);
    crate::overview::follow_hotkey(config);
    crate::osd::follow(config);
    crate::settings::follow_autostart(config);
    crate::settings::follow_path(config);
    let connected = computed(|| crate::displays::topology(displays().iter().map(|d| d.id.0)));
    effect(move || crate::config::connect_displays(connected.get()));
    let screens = move || {
        let all = displays();
        let screens: Vec<_> = all.iter().map(|d| (d.id.0, d.primary)).collect();
        let visible = crate::displays::visible_ids(&screens, &cfg());
        all.into_iter().filter(|d| visible.contains(&d.id.0)).collect::<Vec<_>>()
    };
    view()
        .child(each(screens, screen_key, move |d, _| sidebar(d.get_untracked(), config)))
        .child(crate::popup::popups())
        .child(crate::launcher::launcher_window())
        .child(crate::toast::toasts())
        .child(crate::peek::peek_window())
        .child(crate::osd::osd_window())
        .child(crate::settings::settings_window())
        .child(crate::overview::overview_window())

}

// A window's position and size are only read on creation. Ignore visible_bounds:
// reserving the AppBar changes that work area and would recreate it endlessly.
fn screen_key(d: &Display) -> (u64, [u32; 5]) {
    let b = d.bounds;
    (d.id.0, [b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0, d.scale_factor].map(f32::to_bits))
}

pub fn reserved_width(collapsed: bool) -> f32 {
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
    let monitor = computed(move || config.with(|c| c.as_ref().map(|c| c.displays.monitor(display)).unwrap_or_default()));
    let initial = move || monitor.get().expanded.unwrap_or_else(|| config.with(|c| c.as_ref().is_none_or(|c| c.sidebar.expanded)));
    let local = SidebarStyle {
        theme: signal(None),
        width: signal(monitor.get_untracked().width()),
        progress: signal(if initial() && std::env::var_os("VIJVER_START_COLLAPSED").is_none() { 0. } else { 1. }),
    };
    provide_context(local);
    let start = computed(move || (initial(), config.with(|c| c.as_ref().and_then(|c| c.displays.active.clone()))));
    let last = std::cell::RefCell::new(start.get_untracked());
    effect(move || {
        let state = start.get();
        if last.replace(state.clone()) != state { animate_progress(local.progress, if state.0 { 0. } else { 1. }); }
    });
    let themes = hub::subscribe::<u64>("themes-revision");
    let accent = hub::subscribe::<crate::services::appmode::AccentPalette>("windows-accent");
    let theme_id = computed(move || monitor.get().theme);
    effect(move || {
        let _ = (themes.get(), accent.get());
        local.theme.set(theme_id.get().map(|id| crate::theme::load(&id)));
    });
    effect(move || local.width.set(monitor.get().width()));
    let right = signal(false);
    let reserved = signal(reserved_width(progress() > 0.5));
    let cx = SidebarCx { monitor: signal(None), hwnd: signal(None), display, origin: signal(origin), right, reserved, progress: local.progress };
    let placement = signal(0u64);
    effect(move || {
        right.set(config.with(|c| c.as_ref().is_some_and(|c| c.displays.right(display))));
    });
    crate::widgets::follow_sidebar(cx.hwnd);
    let folded = computed(move || local.progress.get() >= 1.0);
    effect(move || reserved.set(if folded.get() { reserved_width(true) } else { OUTER_MARGIN + local.width.get() }));
    effect(move || {
        let Some(hwnd) = cx.hwnd.get() else { return };
        let (width, edge) = (reserved.get(), right.get());
        spawn(async move {
            let _ = run_on_main_thread(move || {
                crate::appbar::configure(windows::Win32::Foundation::HWND(hwnd as *mut _), width as f64, edge);
            }).await;
            placement.update(|n| *n += 1);
        });
    });
    let removed = Rc::new(Cell::new(false));
    let disposed = removed.clone();
    cleanup(move || {
        disposed.set(true);
        crate::ipc::unregister(cx);
    });
    // The wallpaper strip glass cards in this sidebar show (`card-backdrop: "wallpaper"`).
    provide_context(crate::backdrop::follow(cx.hwnd, placement, display));
    // Reserve the strip as an AppBar once the window is on screen, and learn which
    // screen it is in LeopardWM's terms.
    let attached = Rc::new(Cell::new(false));
    let win = current_window();
    effect(move || {
        let visible = win.state().is_some_and(|s| s.visible);
        if visible && !attached.replace(true) {
            let removed = removed.clone();
            let title = title.clone();
            let (width, edge) = (reserved.get_untracked(), right.get_untracked());
            spawn(async move {
                let device = run_on_main_thread(move || {
                    let hwnd = crate::win::find_own_window(&title)?;
                    crate::appbar::attach(hwnd, width as f64, edge);
                    Some((crate::win::monitor_device(hwnd), hwnd.0 as isize))
                })
                .await
                .ok()
                .flatten();
                if removed.get() || device.is_none() { return; }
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

    let layout = computed(move || {
        let device = cx.monitor.get().unwrap_or_default();
        config.with(|c| c.as_ref().map(|c| c.sidebar.layout_for(&device)).unwrap_or_else(|| Config::default().sidebar.layout()))
    });
    let hide_collapsed = computed(move || layout.with(|l| l.hide_collapsed.clone()));
    let collapsed = computed(move || progress() >= 0.56);
    let shown = move |name: &str| !(collapsed.get() && hide_collapsed.with(|h| h.iter().any(|x| x == name)));
    // A widget installed, updated or removed, or its files edited: only third-party
    // widget cards build again (built-in cards keep their state and history).
    let widgets_revision = hub::subscribe::<u64>("widgets-revision");
    let widget_files = hub::subscribe::<crate::services::widget_watch::WidgetFiles>("widget-files");
    // Widgets linked for development (`vijver widget dev`) head the top stack, unless
    // a stack shows them already.
    let dev_widgets = hub::subscribe::<crate::services::widget_dev::DevWidgets>("dev-widgets");
    let stack = move |with_dev: bool| {
        view().pointer_events(PointerEvents::BoxNone).mt(px(-CARD_GAP)).child(each(
            move || {
                let revision = widgets_revision.get().unwrap_or(0);
                let files = widget_files.get().unwrap_or_default();
                let (mut list, shown_set) = layout.with(|l| {
                    let names = if with_dev { &l.cards } else { &l.bottom };
                    (names.clone(), (l.cards.clone(), l.bottom.clone()))
                });
                if with_dev {
                    let in_sidebar = |n: &String| shown_set.0.contains(n) || shown_set.1.contains(n);
                    let dev: Vec<String> = dev_widgets.get().unwrap_or_default().0.into_iter().filter(|n| !in_sidebar(n)).collect();
                    list.splice(0..0, dev);
                }
                list.into_iter()
                    .map(|n| {
                        if crate::cards::is_builtin(&n) {
                            (n, 0, 0)
                        } else {
                            let generation = files.of(&n);
                            (n, revision, generation)
                        }
                    })
                    .collect::<Vec<_>>()
            },
            |(n, revision, generation): &(String, u64, u64)| {
                if *revision == 0 && *generation == 0 && crate::cards::is_builtin(n) {
                    n.clone()
                } else {
                    format!("{n}#{revision}.{generation}")
                }
            },
            move |name, _| {
                let n = name.get_untracked().0;
                let hide = n.clone();
                view().pointer_events(PointerEvents::BoxNone).hide_if(move || !shown(&hide)).child(card_for(&n, cx))
            },
        ))
    };

    // Only the space left by the controls scrolls. A flexible spacer keeps
    // short layouts bottom-aligned without shrinking tall cards to fit.
    let viewport = signal(0.0f32);
    let top = signal(0.0f32);
    let bottom = signal(0.0f32);
    let stacks = view().pointer_events(PointerEvents::BoxNone).flex_shrink(0.0)
        .child(view().pointer_events(PointerEvents::BoxNone).flex_shrink(0.0)
            .on_layout(move |b: &Bounds<Points>| top.set(b.size.height.0))
            .child(stack(true))
            .child(card().hide_if(move || crate::osd::inline_on(cx.monitor.get().as_deref()) != Some("keyboard")).child(crate::osd::keyboard())))
        .child(view().pointer_events(PointerEvents::BoxNone)
            .h(move || px(stack_gap(viewport.get(), top.get(), bottom.get()))))
        .child(view().pointer_events(PointerEvents::BoxNone).flex_shrink(0.0)
            .on_layout(move |b: &Bounds<Points>| bottom.set(b.size.height.0))
            .child(stack(false))
            .child(crate::screenshot::preview(cx))
            .child(card().hide_if(move || crate::osd::inline_on(cx.monitor.get().as_deref()) != Some("brightness")).child(crate::osd::brightness())));
    view()
        .pointer_events(PointerEvents::BoxNone)
        .flex_1()
        .pl(move || px(if right.get() { 0.0 } else { OUTER_MARGIN }))
        .pr(move || px(if right.get() { OUTER_MARGIN } else { 0.0 }))
        .py(px(OUTER_MARGIN))
        .child(scroll().flex_1().min_h(px(0.0)).pointer_events(PointerEvents::BoxNone)
            .on_layout(move |b: &Bounds<Points>| viewport.set(b.size.height.0))
            .child(stacks))
        .child(view().pointer_events(PointerEvents::BoxNone).flex_shrink(0.0).child(controls(cx)))
}

fn stack_gap(viewport: f32, top: f32, bottom: f32) -> f32 {
    let minimum = if top > 0.0 && bottom > 0.0 { CARD_GAP } else { 0.0 };
    (viewport - top.max(0.0) - bottom.max(0.0)).max(minimum)
}

/// Pond's BottomControls.qml: Wi-Fi (its icon the connection state) and Sound open
/// their panels and stay selected while they're open; Settings opens the overlay over
/// this screen; Collapse. A joined row expanded, a column collapsed.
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
    let open_here = move |name: &str| crate::popup::current().is_some_and(|o| o.name == name && o.display == cx.display);
    // Pond's segmented buttons: 38/36/36/38 wide in a row (joined, the outer corners
    // round), 40 wide in a column while collapsed (the top and bottom ones round).
    let segment = move |slot: usize, selected: Box<dyn Fn() -> bool>, on_press: Box<dyn Fn()>, glyph: View| {
        let selected = std::rc::Rc::new(selected);
        let lit = selected.clone();
        let corner = move |expanded: f32, folded: f32| move || px(lerp(expanded, folded, progress()) * theme().control_roundness.max(0.25).min(1.0));
        let (tl, tr, br, bl) = match slot {
            0 => ((12.0, 12.0), (4.0, 12.0), (4.0, 4.0), (12.0, 4.0)),
            3 => ((4.0, 4.0), (12.0, 4.0), (12.0, 12.0), (4.0, 12.0)),
            _ => ((4.0, 4.0), (4.0, 4.0), (4.0, 4.0), (4.0, 4.0)),
        };
        view()
            .role(AccessibilityRole::Button).label(["Network", "Sound", "Settings", "Collapse or expand sidebar"][slot])
            .focusable(true).focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
            // 38/36/36/38 fill the 148 px row exactly; growing from 36 avoids a
            // rounding wrap.
            .w(move || px(if collapsed() { 40.0 } else { 36.0 }))
            .flex_grow(1.0)
            .h(px(40.0))
            .items_center()
            .justify_center()
            .rounded_tl(corner(tl.0, tl.1))
            .rounded_tr(corner(tr.0, tr.1))
            .rounded_br(corner(br.0, br.1))
            .rounded_bl(corner(bl.0, bl.1))
            .bg(move || if selected() { theme().card_control_selected } else { theme().card_control })
            .transition_colors()
            .hover(|s| s.bg(tok(|t| t.card_control_hover)))
            .group()
            .on_press(move || on_press())
            // Pond: the glyph at 60 % on solid themes until hovered or selected.
            .child(glyph.opacity(move || if lit() || theme().glass { 1.0f32 } else { 0.6 }).group_hover(|s| s.opacity(1.0)))
    };
    let glyph = |name: Box<dyn Fn() -> &'static str>| image(move || SharedString::from(icon_path(name()))).w(px(16.0)).h(px(16.0)).tint_color(tok(|t| t.card_text));
    // Pond: a volume change reveals the slider above the buttons (expanded only).
    let volume_feedback = move || crate::osd::inline_on(cx.monitor.get().as_deref()) == Some("volume");
    // Pond: resting on the network button reveals the download and upload rates there
    // (expanded and connected only), after a moment so passing over it doesn't.
    let rates = hub::subscribe::<Option<crate::services::sysmon::NetRates>>("net-rates");
    let network_hovered = signal(false);
    let show_rates = signal(false);
    let connected = move || wifi.get().is_some_and(|w| w.wired.is_some() || w.connected.is_some());
    let rates_shown = move || show_rates.get() && !collapsed() && !volume_feedback() && connected();
    let rate_text = move |down: bool| {
        let r = rates.get().flatten();
        let arrow = if down { "↓" } else { "↑" };
        SharedString::from(match r {
            Some(r) => format!("{arrow} {}", crate::cards::system::rate(if down { r.down } else { r.up })),
            None => format!("{arrow} …"),
        })
    };
    let rate_label = move |down: bool| {
        text(move || rate_text(down))
            .font_family(move || SharedString::from(theme().font))
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(tok(|t| t.card_text))
            .opacity(0.8)
    };
    card()
        .h(move || px(lerp(48.0, 168.0, collapse_height(progress())) + if volume_feedback() || rates_shown() { 32.0 } else { 0.0 }))
        .p(px(4.0))
        .flex_row()
        .flex_wrap()
        .content_end()
        .items_center()
        .child(view().w(move || px(expanded_width() - 8.0)).h(px(32.0)).pl(px(8.0)).justify_center().hide_if(move || !volume_feedback()).child(crate::osd::volume(132.0)))
        .child(
            view()
                .w(move || px(expanded_width() - 8.0))
                .h(px(32.0))
                .flex_row()
                .items_center()
                .justify_center()
                .gap(px(14.0))
                .hide_if(move || !rates_shown())
                .child(rate_label(true))
                .child(rate_label(false)),
        )
        .child(
            segment(
                0,
                Box::new(move || open_here("wifi")),
                Box::new(move || crate::popup::toggle("wifi", cx)),
                view().child(glyph(Box::new(network_icon))),
            )
            .on_mouse_enter(move |_: &MouseEvent| {
                network_hovered.set(true);
                crate::services::sysmon::want_rates(true);
                set_timeout(std::time::Duration::from_millis(400), move || {
                    if network_hovered.get_untracked() {
                        show_rates.set(true);
                    }
                });
            })
            .on_mouse_leave(move |_: &MouseEvent| {
                network_hovered.set(false);
                show_rates.set(false);
                crate::services::sysmon::want_rates(false);
            }),
        )
        .child(segment(
            1,
            Box::new(move || open_here("audio")),
            Box::new(move || crate::popup::toggle("audio", cx)),
            view().child(glyph(Box::new(move || if muted() { "volume-mute" } else { "sound" }))),
        ))
        .child(segment(
            2,
            Box::new(move || crate::settings::is_open_on(cx.display)),
            Box::new(move || crate::settings::toggle(cx)),
            view().child(glyph(Box::new(|| "settings"))),
        ))
        .child(segment(
            3,
            Box::new(|| false),
            Box::new(move || toggle_collapse(cx.progress, None)),
            view().child(glyph(Box::new(|| "collapse")).rotate(move || nsh_core::geometry::deg(if collapsed() != cx.right.get() { -90.0 } else { 90.0 }))),
        ))
}



fn toggle_collapse(p: Signal<f32>, to: Option<bool>) {
    let collapse = to.unwrap_or(p.get_untracked() < 0.5);
    animate_progress(p, if collapse { 1.0 } else { 0.0 });
}

/// Collapse (`Some(true)`), expand (`Some(false)`) or toggle (`None`) every sidebar.
pub fn set_collapsed(to: Option<bool>) {
    if let Some(p) = progress_signal() { toggle_collapse(p, to); }
    for cx in crate::ipc::sidebars() { toggle_collapse(cx.progress, to); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_style_is_scoped_to_its_window_owner() {
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let (_owner, ()) = nsh_core::element::create_root(|| {
            install_theme("light");
            let (_bar, ()) = nsh_core::element::create_root(|| {
                let p = signal(0.0);
                provide_context(SidebarStyle { theme: signal(Some(crate::theme::load("dark"))), width: signal(200.), progress: p });
                assert_eq!(theme().id, "dark");
                assert_eq!(card_width(), 200.);
                p.set(1.);
                assert_eq!(card_width(), CARD_COLLAPSED);
            });
            assert_eq!(theme().id, "light");
            assert_eq!(card_width(), CARD_EXPANDED);
        });
    }

    #[test]
    fn short_stacks_align_and_tall_stacks_scroll_without_shrinking() {
        assert_eq!(stack_gap(600.0, 100.0, 200.0), 300.0);
        assert_eq!(stack_gap(300.0, 200.0, 180.0), CARD_GAP);
        assert_eq!(stack_gap(100.0, 0.0, 200.0), 0.0);
        assert_eq!(stack_gap(0.0, 0.0, 0.0), 0.0);
    }

    #[test]
    fn moving_or_rescaling_a_monitor_rebuilds_only_its_sidebar() {
        let mut display = Display::default();
        display.scale_factor = 1.0;
        let initial = screen_key(&display);
        display.visible_bounds.origin.x = px(72.0);
        assert_eq!(screen_key(&display), initial, "reserving an AppBar must not recreate it");
        display.bounds.origin.x = px(-1920.0);
        let left = screen_key(&display);
        assert_ne!(left, initial);
        display.scale_factor = 1.5;
        assert_ne!(screen_key(&display), left);
        let scaled = screen_key(&display);
        display.bounds.size.height = px(1080.0);
        assert_ne!(screen_key(&display), scaled);
    }
}
