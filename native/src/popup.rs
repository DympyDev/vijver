//! Popups next to the sidebar (Pond's Calendar.Window / Battery.Window / panels).
//!
//! At most one is open, beside the sidebar that asked for it. Each is an NSH `popup`
//! window: frameless, out of the taskbar, it takes the focus when it opens (so it
//! gets keys) and closes on Escape or when it loses the focus. It sizes itself to
//! its content (`sizeToContent`), so panels don't report their size as the WebView
//! ones do. On glass themes the panel draws the system's blur under its own rounded
//! box (`windows_backdrop`) instead of DWM acrylic over the whole window.

use std::cell::Cell;

use nsh_core::desktop::{SizeToContent, WindowAttributes, WindowCloseCause, WindowKind, WindowLevel, WindowPosition};
use nsh_core::desktop::WindowFrame;
use nsh_core::element::desktop::{current_window, window};
use nsh_core::prelude::*;

use crate::cards::SidebarCx;
use crate::ui::*;

#[derive(Clone, Copy, PartialEq)]
pub struct Open {
    pub name: &'static str,
    /// The display whose sidebar opened it.
    pub display: u64,
    /// The popup's top left corner, in screen points.
    pub at: Point<Points>,
    /// The window that had the focus before, to give it back on Escape / toggle.
    pub previous: isize,
    /// The bottom edge it keeps while it sizes itself (bottom-anchored panels).
    pub bottom: Option<f32>,
}

/// The open popup's name, for the services (any thread).
static OPEN_NAME: std::sync::Mutex<Option<&'static str>> = std::sync::Mutex::new(None);

pub fn open_name() -> Option<&'static str> {
    *OPEN_NAME.lock().unwrap()
}

thread_local! {
    static OPEN: Cell<Option<Signal<Option<Open>>>> = const { Cell::new(None) };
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

pub fn current() -> Option<Open> {
    state().get()
}

/// Pond: calendar and battery hang from the top of the sidebar; the control panels
/// (Wi-Fi, Sound, Bluetooth) sit on its bottom edge, beside the bottom controls.
fn anchored_bottom(name: &str) -> bool {
    matches!(name, "wifi" | "audio" | "bluetooth")
}

/// What a panel will measure, so a bottom-anchored one opens in place (it corrects
/// itself on layout if this was off).
fn expected_height(name: &str) -> f32 {
    match name {
        "audio" => crate::popups::audio::height(crate::hub::get::<crate::services::audio::AudioState>("audio").as_ref(), false) + 2.0,
        "wifi" => crate::popups::wifi::height() + 2.0,
        "bluetooth" => crate::popups::bluetooth::height(crate::hub::get::<crate::services::bluetooth::BluetoothState>("bluetooth").as_ref()) + 2.0,
        _ => 300.0,
    }
}

/// Pond: panels open 10 px right of the cards, level with the top or bottom margin.
/// Returns the top left corner and, for bottom-anchored panels, the bottom edge.
fn position(name: &str, cx: SidebarCx) -> (Point<Points>, Option<f32>) {
    let mut o = cx.origin.get_untracked();
    let mut height = 0.0;
    // Where Windows put the strip on its screen (beside any other AppBar), from the
    // window itself: NSH reports moves only once they settle.
    if let Some(h) = cx.hwnd.get_untracked() {
        let (dx, dy, hh) = crate::win::offset_on_monitor(h);
        o = Point { x: px(o.x.0 + dx), y: px(o.y.0 + dy) };
        height = hh;
    }
    let x = px(o.x.0 + OUTER_MARGIN + card_width() + 10.0);
    if anchored_bottom(name) && height > 0.0 {
        let bottom = o.y.0 + height - OUTER_MARGIN;
        (Point { x, y: px(bottom - expected_height(name)) }, Some(bottom))
    } else {
        (Point { x, y: px(o.y.0 + OUTER_MARGIN) }, None)
    }
}

/// Open `name` beside this sidebar, or close it if it's open there already.
pub fn toggle(name: &'static str, cx: SidebarCx) {
    let s = state();
    match s.get_untracked() {
        Some(o) if o.name == name && o.display == cx.display => close(true),
        open => {
            // Switching popups keeps the window the first one took the focus from.
            let previous = open.map(|o| o.previous).unwrap_or_else(crate::win::foreground);
            let (at, bottom) = position(name, cx);
            s.set(Some(Open { name, display: cx.display, at, previous, bottom }));
            *OPEN_NAME.lock().unwrap() = Some(name);
        }
    }
}

/// Close the open popup; `give_back` returns the focus to the window that had it
/// (not when the popup closed because the user clicked another window).
pub fn close(give_back: bool) {
    let s = state();
    let Some(o) = s.get_untracked() else { return };
    s.set(None);
    *OPEN_NAME.lock().unwrap() = None;
    if give_back {
        spawn(async move {
            let _ = run_on_main_thread(move || crate::win::set_foreground(o.previous)).await;
        });
    }
}

fn attributes() -> WindowAttributes {
    let mut a = WindowAttributes::default();
    a.transparent = Some(true);
    a.taskbar = Some(false);
    // Above the sidebars, which are topmost themselves.
    a.level = Some(WindowLevel::AboveDock);
    a.size_to_content = Some(SizeToContent::Both);
    a.close_on_blur = Some(true);
    a.close_on_escape = Some(true);
    a.shadow = Some(false);
    a.resizable = Some(false);
    a.movable = Some(false);
    a
}

/// The popup window, while one is open (in the app root).
pub fn popups() -> impl IntoElement {
    each(
        move || current().into_iter().collect::<Vec<_>>(),
        |o: &Open| (o.name, o.display),
        |o, _| {
            let open = o.get_untracked();
            window()
                .id(format!("popup-{}", open.name))
                .kind(WindowKind::Popup)
                .title("Vijver popup")
                .default_position(WindowPosition::At(open.at))
                .default_size(Size { width: px(264.0), height: px(300.0) })
                .attributes(attributes())
                .on_open_change(|e| close(e.reason != WindowCloseCause::Blur))
                .content(move || panel(open.name, open.bottom))
        },
    )
}

/// Pond's PanelBackground: the theme's panel gradient or fill, a 1 px outline, the
/// panel radius; the system blur behind it on glass themes.
fn panel(name: &'static str, bottom: Option<f32>) -> impl IntoElement {
    let content = match name {
        "calendar" => crate::popups::calendar::calendar().into_element(),
        "battery" => crate::popups::battery::battery().into_element(),
        "audio" => crate::popups::audio::audio().into_element(),
        "wifi" => crate::popups::wifi::wifi().into_element(),
        "bluetooth" => crate::popups::bluetooth::bluetooth().into_element(),
        "notifications" => crate::popups::notifications::center().into_element(),
        other => label(format!("{other}: not ported yet")).p(px(16.0)).into_element(),
    };
    view()
        .rounded(move || px(theme().panel_radius.min(8.0)))
        // A bottom-anchored panel keeps its bottom edge as its height changes
        // (switching tabs, a device coming or going): the window sizes itself to
        // the content, so only its top moves.
        .on_layout({
            let win = current_window();
            move |b: &Bounds<Points>| {
                if let Some(bottom) = bottom {
                    win.set_bounds(WindowFrame { y: Some(px(bottom - b.size.height.0)), ..Default::default() });
                }
            }
        })
        .overflow_hidden()
        .border_1()
        .border_color(tok(|t| t.panel_outline))
        .windows_backdrop(move || theme().glass.then(|| nsh_core::WindowsBackdrop::default()))
        .bg(move || {
            let t = theme();
            // A gradient theme paints its gradient over this (below).
            if t.panel_gradient.is_empty() { t.panel_fill } else { Rgba { a: 0.0, ..t.panel_fill } }
        })
        .child(
            view()
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None)
                .bg_linear_to_b()
                .gradient_from(tok(|t| t.panel_gradient.first().copied().unwrap_or(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })))
                .gradient_via(tok(|t| t.panel_gradient.get(t.panel_gradient.len() / 2).copied().unwrap_or(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })))
                .gradient_to(tok(|t| t.panel_gradient.last().copied().unwrap_or(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }))),
        )
        .child(content)
}
