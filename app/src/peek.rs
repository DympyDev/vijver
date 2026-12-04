//! Workspace peek: resting on a workspace in the minimap (expanded or collapsed) shows
//! every window on it, where the minimap has room for three icons. A window of its own
//! beside the sidebar, level with the row, as the toast is (it never takes the focus):
//! the workspace's name or number, then each window's icon, title and app, the one
//! focused last marked; click one to focus it. "All workspaces" in its header opens the
//! overview (overview.rs) on that screen. It stays while the pointer is on the row or on
//! it, and goes a moment after the pointer leaves both.

use std::cell::Cell;
use std::time::Duration;

use nsh_core::desktop::{SizeToContent, WindowAttributes, WindowKind, WindowLevel, WindowPosition};
use nsh_core::element::desktop::window;
use nsh_core::prelude::*;

use crate::cards::SidebarCx;
use crate::hub;
use crate::services::wm::{self, WindowView, WorkspacesState};
use crate::ui::*;

const WIDTH: f32 = 300.0;
/// How long the pointer rests on a row before the peek shows.
const DELAY: Duration = Duration::from_millis(450);
/// How long it stays after the pointer left the row and the peek.
const GRACE: Duration = Duration::from_millis(220);

#[derive(Clone, PartialEq)]
struct Peek {
    /// The screen (its device name, as the workspaces state names it).
    device: String,
    index: usize,
    at: Point<Points>,
}

thread_local! {
    static PEEK: Cell<Option<Signal<Option<Peek>>>> = const { Cell::new(None) };
    /// Where the pointer is: on a row, on the peek.
    static ON_ROW: Cell<bool> = const { Cell::new(false) };
    static ON_PEEK: Cell<bool> = const { Cell::new(false) };
    /// Bumps on every enter and leave, so a timer from before does nothing.
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

fn state() -> Signal<Option<Peek>> {
    PEEK.with(|c| match c.get() {
        Some(s) => s,
        None => {
            let s = Owner::detached().run(|| signal(None));
            c.set(Some(s));
            s
        }
    })
}

fn bump() -> u64 {
    GENERATION.with(|g| {
        g.set(g.get() + 1);
        g.get()
    })
}

/// The pointer came onto workspace `index`'s row, whose top is `row_top` in the sidebar
/// window (points). Shows its peek after a moment, or at once while one is up.
pub fn row_enter(cx: SidebarCx, device: String, index: usize, row_top: f32) {
    ON_ROW.with(|r| r.set(true));
    let generation = bump();
    let (origin, _) = crate::popup::strip_origin(cx);
    let collapsed = progress() > 0.5;
    let at = Point { x: px(origin.x.0 + crate::app::reserved_width(collapsed) + 10.0), y: px(origin.y.0 + row_top - 8.0) };
    let peek = Peek { device, index, at };
    let s = state();
    if s.get_untracked().is_some() {
        s.set(Some(peek));
        return;
    }
    Owner::detached().run(|| {
        set_timeout(DELAY, move || {
            if GENERATION.with(|g| g.get()) == generation && ON_ROW.with(|r| r.get()) {
                state().set(Some(peek));
            }
        });
    });
}

/// The pointer left a row.
pub fn row_leave() {
    ON_ROW.with(|r| r.set(false));
    close_later();
}

/// Gone at once (a drag started, a click on the row).
pub fn close() {
    bump();
    ON_PEEK.with(|p| p.set(false));
    state().set(None);
}

fn close_later() {
    let generation = bump();
    Owner::detached().run(|| {
        set_timeout(GRACE, move || {
            if GENERATION.with(|g| g.get()) == generation && !ON_ROW.with(|r| r.get()) && !ON_PEEK.with(|p| p.get()) {
                state().set(None);
            }
        });
    });
}

fn attributes() -> WindowAttributes {
    let mut a = WindowAttributes::default();
    a.transparent = Some(true);
    a.taskbar = Some(false);
    a.level = Some(WindowLevel::AboveDock);
    a.size_to_content = Some(SizeToContent::Both);
    // A look, not a place to type: it never takes the keyboard.
    a.focusable = Some(false);
    a.activate = Some(false);
    a.close_on_blur = Some(false);
    a.close_on_escape = Some(false);
    a.shadow = Some(false);
    a.resizable = Some(false);
    a.movable = Some(false);
    a
}

fn text_in(size: f32, weight: FontWeight) -> impl Fn(Text) -> Text {
    move |t: Text| t.font_family(move || SharedString::from(theme().font)).text_size(px(size)).font_weight(weight).text_color(tok(|t| t.panel_text))
}

/// Focus a window through the window manager, off the UI thread (it may wait a moment
/// for the workspace to switch).
fn focus(hwnd: isize) {
    blocking(move || {
        if let Err(e) = wm::focus_window(hwnd) {
            log::warn!("window {hwnd}: {e}");
        }
    });
}

fn window_row(w: ReadSignal<WindowView>, focused: impl Fn() -> Option<isize> + Copy + 'static) -> View {
    let hwnd = move || w.get().hwnd;
    let on = move || focused() == Some(hwnd());
    let icon_url = move || app_icon(&w.get().icon_key);
    view()
        .h(px(40.0))
        .px(px(10.0))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .rounded(px(8.0))
        .bg(move || if on() { fade(theme().panel_text, 0.08) } else { Rgba { a: 0.0, ..theme().panel_text } })
        .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
        .on_press(move || {
            focus(hwnd());
            // After this press is done: it closes the window it's in.
            Owner::detached().run(|| {
                set_timeout(Duration::from_millis(30), close);
            });
        })
        .child(
            view().w(px(22.0)).h(px(22.0)).items_center().justify_center().child(when(
                move || icon_url().is_some(),
                move || image(move || SharedString::from(icon_url().unwrap_or_default())).w(px(22.0)).h(px(22.0)).object_fit(ResizeMode::Contain),
            )),
        )
        .child(
            view()
                .flex_1()
                .gap(px(1.0))
                .child(text_in(13.0, FontWeight::MEDIUM)(text(move || SharedString::from(w.get().title))).number_of_lines(1))
                .child(text_in(11.0, FontWeight::NORMAL)(text(move || SharedString::from(w.get().app))).number_of_lines(1).opacity(0.5)),
        )
        .child(view().w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(move || if on() { theme().accent } else { Rgba { a: 0.0, ..theme().accent } }))
}

/// The peek window, while there's one to show (in the app root).
pub fn peek_window() -> impl IntoElement {
    let workspaces = hub::subscribe::<WorkspacesState>("workspaces");
    each(
        move || state().get().into_iter().collect::<Vec<_>>(),
        // A window per row (a window opens where it's told and stays there).
        |p: &Peek| format!("{}#{}", p.device, p.index),
        move |p, _| {
            let first = p.get_untracked();
            let ws = move || {
                let peek = p.get();
                workspaces.get().and_then(|s| {
                    let m = s.monitors.iter().find(|m| m.device == peek.device).or(s.monitors.first())?.clone();
                    m.workspaces.iter().find(|w| w.index == peek.index).cloned()
                })
            };
            let windows = move || ws().map(|w| w.windows).unwrap_or_default();
            let focused = move || ws().and_then(|w| w.active_window);
            let title = move || {
                let w = ws();
                let n = windows().len();
                let noun = if workspaces.get().is_some_and(|s| s.manager == "windows") { "Desktop" } else { "Workspace" };
                let name = w.as_ref().and_then(|w| w.name.clone()).unwrap_or_else(|| format!("{noun} {}", p.get().index + 1));
                SharedString::from(if n == 1 { format!("{name} · 1 window") } else { format!("{name} · {n} windows") })
            };
            window()
                .id("workspace-peek")
                .kind(WindowKind::Popup)
                .title("Vijver workspace")
                .default_position(WindowPosition::At(first.at))
                .default_size(Size { width: px(WIDTH), height: px(120.0) })
                .attributes(attributes())
                .content(move || {
                    view()
                        .w(px(WIDTH))
                        .p(px(6.0))
                        .rounded(move || px(theme().panel_radius.min(10.0)))
                        .overflow_hidden()
                        .border_1()
                        .border_color(tok(|t| t.panel_outline))
                        .windows_backdrop(move || theme().glass.then(nsh_core::WindowsBackdrop::default))
                        .bg(move || {
                            let t = theme();
                            if t.panel_gradient.is_empty() { t.panel_fill } else { t.panel_gradient[0] }
                        })
                        .on_mouse_enter(|_: &MouseEvent| {
                            ON_PEEK.with(|p| p.set(true));
                            bump();
                        })
                        .on_mouse_leave(|_: &MouseEvent| {
                            ON_PEEK.with(|p| p.set(false));
                            close_later();
                        })
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .px(px(10.0))
                                .pt(px(6.0))
                                .pb(px(6.0))
                                .child(text_in(12.0, FontWeight::MEDIUM)(text(title)).flex_1().flex_shrink(1.0).number_of_lines(1).opacity(0.55))
                                .child(
                                    text_in(12.0, FontWeight::MEDIUM)(text("All workspaces"))
                                        .text_color(tok(|t| t.accent))
                                        .opacity(0.9)
                                        .hover(|s| s.opacity(1.0))
                                        .on_press(move || {
                                            let device = p.get_untracked().device;
                                            state().set(None);
                                            match crate::ipc::sidebar_on(&device) {
                                                Some(cx) => crate::overview::show_on(cx),
                                                None => crate::overview::show(),
                                            }
                                        }),
                                ),
                        )
                        .child(each(windows, |w: &WindowView| w.hwnd, move |w, _| window_row(w, focused)))
                        .child(text_in(13.0, FontWeight::NORMAL)(text("No windows")).px(px(10.0)).pb(px(8.0)).opacity(0.5).hide_if(move || !windows().is_empty()))
                })
        },
    )
}
