//! Popups next to the sidebar (Pond's Calendar.Window / Battery.Window / panels).
//!
//! At most one is open, beside the sidebar that asked for it. Each is an NSH `popup`
//! window: frameless, out of the taskbar, it takes the focus when it opens (so it
//! gets keys) and closes on Escape or when it loses the focus. It sizes itself to
//! its content (`sizeToContent`). On glass themes the panel draws the system's blur under its own rounded
//! box (`windows_backdrop`) instead of DWM acrylic over the whole window.

use std::cell::Cell;
use std::time::Duration;

use nsh_core::desktop::{SizeToContent, WindowAttributes, WindowCloseCause, WindowKind, WindowLevel, WindowPosition};
use nsh_core::desktop::WindowFrame;
use nsh_core::element::desktop::{current_window, window};
use nsh_core::prelude::*;

use crate::cards::SidebarCx;
use crate::ui::*;

/// How a popup keeps its place while it sizes itself to its content.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anchor {
    /// Its top edge stays (calendar, battery).
    Top,
    /// Its bottom edge stays at this y (the control panels).
    Bottom(f32),
    /// Centred on `y`, kept between `top` and `bottom` (the notification center on its card).
    Center { y: f32, top: f32, bottom: f32 },
}

impl Anchor {
    /// The top edge for a popup `height` tall, or `None` to leave it.
    fn top_for(self, height: f32) -> Option<f32> {
        match self {
            Anchor::Top => None,
            Anchor::Bottom(bottom) => Some(bottom - height),
            Anchor::Center { y, top, bottom } => Some((y - height / 2.0).min(bottom - height).max(top)),
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct WidgetPanel {
    pub name: String,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, PartialEq)]
pub struct Open {
    pub name: &'static str,
    /// Set when `name == "widget"`: the third-party widget whose panel is open.
    pub widget: Option<WidgetPanel>,
    /// The display whose sidebar opened it.
    pub display: u64,
    /// The popup's top left corner, in screen points.
    pub at: Point<Points>,
    /// The window that had the focus before, to give it back on Escape / toggle.
    pub previous: isize,
    pub anchor: Anchor,
    pub right: bool,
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

/// What a panel will measure, so an anchored one opens in place (it corrects itself
/// on layout if this was off).
fn expected_height(name: &str) -> f32 {
    match name {
        "audio" => crate::popups::audio::height(crate::hub::get::<crate::services::audio::AudioState>("audio").as_ref(), false) + 2.0,
        "wifi" => crate::popups::wifi::height() + 2.0,
        "bluetooth" => crate::popups::bluetooth::height(crate::hub::get::<crate::services::bluetooth::BluetoothState>("bluetooth").as_ref()) + 2.0,
        "notifications" => crate::popups::notifications::height(crate::hub::get::<crate::services::notifications::NotificationsState>("notifications").as_ref()) + 2.0,
        _ => 300.0,
    }
}

/// The sidebar strip's top left corner (where Windows put it on its screen, beside any
/// other AppBar) and its height, in screen points: from the window itself, as NSH
/// reports moves only once they settle.
pub fn strip_origin(cx: SidebarCx) -> (Point<Points>, f32) {
    let mut o = cx.origin.get_untracked();
    let mut height = 0.0;
    if let Some(h) = cx.hwnd.get_untracked() {
        let (dx, dy, hh) = crate::win::offset_on_monitor(h);
        o = Point { x: px(o.x.0 + dx), y: px(o.y.0 + dy) };
        height = hh;
    }
    (o, height)
}

/// Pond: panels open 10 px beside the cards, level with the top or bottom margin, or
/// centred on `center` (a y in the sidebar window, points). Returns the top left corner
/// and how it keeps its place.
fn position(name: &str, cx: SidebarCx, center: Option<f32>, expected_h: f32, width: f32) -> (Point<Points>, Anchor) {
    let (o, height) = strip_origin(cx);
    let x = px(crate::displays::beside(cx.right.get(), o.x.0, cx.reserved.get(), width, 10.0));
    let (top, bottom) = (o.y.0 + OUTER_MARGIN, o.y.0 + height - OUTER_MARGIN);
    let anchor = match center {
        Some(y) if height > 0.0 => Anchor::Center { y: o.y.0 + y, top, bottom },
        _ if anchored_bottom(name) && height > 0.0 => Anchor::Bottom(bottom),
        _ => Anchor::Top,
    };
    let y = anchor.top_for(expected_h).unwrap_or(top);
    (Point { x, y: px(y) }, anchor)
}

/// Open `name` beside this sidebar, or close it if it's open there already.
pub fn toggle(name: &'static str, cx: SidebarCx) {
    toggle_at(name, cx, None);
}

/// [`toggle`], centred on `center` (a y in the sidebar window, in points).
pub fn toggle_at(name: &'static str, cx: SidebarCx, center: Option<f32>) {
    let s = state();
    match s.get_untracked() {
        Some(o) if o.name == name && o.display == cx.display => close(true),
        open => {
            // Switching popups keeps the window the first one took the focus from.
            let previous = open.map(|o| o.previous).unwrap_or_else(crate::win::foreground);
            let (at, anchor) = position(name, cx, center, expected_height(name), 264.0);
            s.set(Some(Open { name, widget: None, display: cx.display, right: cx.right.get_untracked(), at, previous, anchor }));
            *OPEN_NAME.lock().unwrap() = Some(name);
            take_focus(0);
        }
    }
}

/// Open a third-party widget's panel beside `cx`, or close it if already open there.
pub fn toggle_widget(name: String, width: f32, height: f32, cx: SidebarCx, center: Option<f32>) {
    let s = state();
    match s.get_untracked() {
        Some(o) if o.widget.as_ref().is_some_and(|w| w.name == name) && o.display == cx.display => close(true),
        _ => open_widget(name, width, height, cx, center),
    }
}

/// Open a third-party widget's panel beside `cx`.
pub fn open_widget(name: String, width: f32, height: f32, cx: SidebarCx, center: Option<f32>) {
    let s = state();
    let previous = s.get_untracked().map(|o| o.previous).unwrap_or_else(crate::win::foreground);
    let (at, anchor) = position("widget", cx, center, height + 2.0, width + 2.0);
    s.set(Some(Open {
        name: "widget",
        widget: Some(WidgetPanel { name, width, height }),
        display: cx.display, right: cx.right.get_untracked(),
        at,
        previous,
        anchor,
    }));
    *OPEN_NAME.lock().unwrap() = Some("widget");
    take_focus(0);
}

/// Close the popup if it's currently showing widget `name`'s panel.
pub fn close_widget(name: &str) {
    if state().get_untracked().is_some_and(|o| o.widget.as_ref().is_some_and(|w| w.name == name)) {
        close(true);
    }
}

/// Give the new popup the focus: the sidebar never has it, so
/// Windows refuses the window's own activation, and a popup without the focus never
/// loses it either, so a click elsewhere wouldn't close it. Retried for a moment until
/// the window shows.
fn take_focus(attempt: u32) {
    spawn(async move {
        let done = run_on_main_thread(|| {
            let Some(h) = crate::win::find_own_window("Vijver popup") else { return false };
            // SAFETY: a plain query of a window of this process.
            if !unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(h) }.as_bool() {
                return false;
            }
            crate::services::win::foreground(h.0 as isize)
        })
        .await
        .unwrap_or(false);
        if !done && attempt < 10 && state().get_untracked().is_some() {
            set_timeout(Duration::from_millis(30), move || take_focus(attempt + 1));
        }
    });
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
        |o: &Open| (o.name, o.widget.as_ref().map(|w| w.name.clone()), o.display),
        |o, _| {
            let open = o.get_untracked();
            let id = match &open.widget {
                Some(w) => format!("popup-widget-{}", w.name),
                None => format!("popup-{}", open.name),
            };
            let size = match &open.widget {
                Some(w) => Size { width: px(w.width + 2.0), height: px(w.height + 2.0) },
                None => Size { width: px(264.0), height: px(300.0) },
            };
            let widget = open.widget.clone();
            window()
                .id(id)
                .kind(WindowKind::Popup)
                .title("Vijver popup")
                .default_position(WindowPosition::At(open.at))
                .default_size(size)
                .attributes(attributes())
                .on_open_change(|e| close(e.reason != WindowCloseCause::Blur))
                .content(move || panel(open.name, widget.clone(), open.anchor, open.right.then_some(open.at.x.0 + size.width.0)))
        },
    )
}

/// Pond's PanelBackground: the theme's panel gradient or fill, a 1 px outline, the
/// panel radius; the system blur behind it on glass themes.
fn panel(name: &'static str, widget: Option<WidgetPanel>, anchor: Anchor, right: Option<f32>) -> impl IntoElement {
    let is_widget = widget.is_some();
    let content = match widget {
        Some(w) => crate::widgets::widget_panel(w.name, w.width, w.height),
        None => match name {
            "calendar" => crate::popups::calendar::calendar().into_element(),
            "battery" => crate::popups::battery::battery().into_element(),
            "audio" => crate::popups::audio::audio().into_element(),
            "wifi" => crate::popups::wifi::wifi().into_element(),
            "bluetooth" => crate::popups::bluetooth::bluetooth().into_element(),
            "installs" => crate::popups::installs::installs().into_element(),
            "notifications" => crate::popups::notifications::center().into_element(),
            other => label(format!("No panel \"{other}\"")).p(px(16.0)).into_element(),
        },
    };
    let clear = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    view()
        .rounded(move || px(theme().panel_radius.min(8.0)))
        // An anchored panel keeps its bottom edge (or its centre) as its height changes
        // (switching tabs, a device or a notification coming or going): the window sizes
        // itself to the content, so only its top moves.
        .on_layout({
            let win = current_window();
            move |b: &Bounds<Points>| {
                let y = anchor.top_for(b.size.height.0).map(px);
                let x = right.map(|r| px(r - b.size.width.0));
                if x.is_some() || y.is_some() {
                    win.set_bounds(WindowFrame { x, y, ..Default::default() });
                }
            }
        })
        .overflow_hidden()
        .border_1()
        .border_color(tok(|t| t.panel_outline))
        .windows_backdrop(move || (!is_widget && theme().glass).then(|| nsh_core::WindowsBackdrop::default()))
        .bg(move || {
            if is_widget {
                return clear;
            }
            let t = theme();
            // A gradient theme paints its gradient over this (below).
            if t.panel_gradient.is_empty() { t.panel_fill } else { Rgba { a: 0.0, ..t.panel_fill } }
        })
        .child(
            view()
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None)
                .hide_if(move || is_widget)
                .bg_linear_to_b()
                .gradient_from(tok(|t| t.panel_gradient.first().copied().unwrap_or(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })))
                .gradient_via(tok(|t| t.panel_gradient.get(t.panel_gradient.len() / 2).copied().unwrap_or(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })))
                .gradient_to(tok(|t| t.panel_gradient.last().copied().unwrap_or(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }))),
        )
        .child(content)
}
