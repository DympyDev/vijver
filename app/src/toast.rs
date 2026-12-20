//! Pond's notifications/ToastWindow.qml: the arrival surface beside the *collapsed* sidebar
//! (the expanded one previews new notifications inline in its card).
//!
//! A window that never takes the focus, 10 px right of the collapsed strip at the top of
//! the screen the notification arrived on, while there's a new notification (the
//! service's 8 s "transient") for a collapsed sidebar (or an expanded one without the
//! notifications card, beside it), no fullscreen app on that screen
//! and the notification center closed. It stays while the pointer is on it, and goes
//! 3 s after the pointer leaves. It sizes itself to its card (`sizeToContent`).

use nsh_core::desktop::{SizeToContent, WindowAttributes, WindowKind, WindowLevel, WindowPosition};
use nsh_core::element::desktop::window;
use nsh_core::prelude::*;

use crate::hub;
use crate::services::notifications::{Item, NotificationsState};
use crate::ui::*;

/// Pond Notifications.Style: 280 wide.
const WIDTH: f32 = 280.0;

#[derive(Clone, PartialEq)]
struct Toast {
    item: Item,
    at: Point<Points>,
}

fn attributes() -> WindowAttributes {
    let mut a = WindowAttributes::default();
    a.transparent = Some(true);
    a.taskbar = Some(false);
    a.level = Some(WindowLevel::AboveDock);
    a.size_to_content = Some(SizeToContent::Both);
    // An arrival must not take the keyboard from what the user is doing.
    a.focusable = Some(false);
    a.activate = Some(false);
    a.close_on_blur = Some(false);
    a.close_on_escape = Some(false);
    a.shadow = Some(false);
    a.resizable = Some(false);
    a.movable = Some(false);
    a
}

/// The toast window, while there's one to show (in the app root).
pub fn toasts() -> impl IntoElement {
    let state = hub::subscribe::<NotificationsState>("notifications");
    let config = hub::subscribe::<crate::config::Config>("config");
    let collapsed = computed(move || progress() >= 0.56);
    let current = move || {
        let collapsed = collapsed.get();
        let (id, device, item) = state.with(|s| {
            let s = s.as_ref()?;
            let id = s.transient?;
            let device = s.transient_monitor.clone()?;
            let item = s.items.iter().find(|i| i.id == id)?.clone();
            Some((id, device, item))
        })?;
        let _ = id;
        let card = config.with(|c| c.as_ref().is_none_or(|c| {
            let layout = c.sidebar.layout_for(&device);
            layout.cards.iter().chain(&layout.bottom).any(|n| n == "notifications")
        }));
        // With the center closed and no fullscreen app.
        if (!collapsed && card) || crate::popup::current().is_some_and(|o| o.name == "notifications") || crate::appbar::is_fullscreen_on(&device) {
            return None;
        }
        let cx = crate::ipc::sidebar_on(&device)?;
        let (o, _) = crate::popup::strip_origin(cx);
        // Pond: x = outer margin + collapsed card + 10, y = 10; past the expanded sidebar
        // the same way.
        let x = if collapsed { o.x.0 + OUTER_MARGIN + CARD_COLLAPSED + 10.0 } else { o.x.0 + crate::app::reserved_width(false) + 10.0 };
        Some(Toast { item, at: Point { x: px(x), y: px(o.y.0 + OUTER_MARGIN) } })
    };
    each(
        move || current().into_iter().collect::<Vec<_>>(),
        |t: &Toast| t.item.id,
        move |t, _| {
            let toast = t.get_untracked();
            window()
                .id("toast")
                .kind(WindowKind::Popup)
                .title("Vijver notification")
                .default_position(WindowPosition::At(toast.at))
                .default_size(Size { width: px(WIDTH), height: px(76.0) })
                .attributes(attributes())
                .content(move || {
                    let item = signal(toast.item.clone());
                    // Pond's solid notification card: the panel's fill and outline, the
                    // window's corner radius; the system blur behind it on glass themes.
                    view()
                        .w(px(WIDTH))
                        // It stays while the pointer is on it, and goes a moment after.
                        .on_mouse_enter(|_: &MouseEvent| crate::services::notifications::hold_transient(true))
                        .on_mouse_leave(|_: &MouseEvent| crate::services::notifications::hold_transient(false))
                        .rounded(move || px(theme().panel_radius.min(8.0)))
                        .overflow_hidden()
                        .border_1()
                        .border_color(tok(|t| t.panel_outline))
                        .windows_backdrop(move || theme().glass.then(nsh_core::WindowsBackdrop::default))
                        .bg(move || {
                            let t = theme();
                            if t.panel_gradient.is_empty() { t.panel_fill } else { t.panel_gradient[0] }
                        })
                        .child(crate::popups::notifications::card(item.read_only(), state, || false))
                })
        },
    )
}
