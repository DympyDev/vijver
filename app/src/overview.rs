//! The workspace overview: every workspace of the screen you're working on at once, a
//! row each, its windows as live pictures in the window manager's order. Opened with
//! `[overview] hotkey` (Win+Shift+Tab by default), from the minimap's peek, or with
//! `vijver ipc overview`. Click a window to go to it, a workspace's name to switch to
//! it; Escape, the hotkey again or a click outside the rows closes it.
//!
//! A window over the screen beside the sidebar: the system's blur under the theme's
//! overlay tint, as Settings has. The pictures are Windows' own thumbnails (thumbnail.rs), live while
//! the window draws; behind each is the app's icon, which shows where there's no
//! picture (a minimised window).

use std::cell::Cell;
use std::time::Duration;

use nsh_core::desktop::{WindowAttributes, WindowKind, WindowLevel, WindowPosition};
use nsh_core::element::desktop::{current_window, displays, register_global_shortcut, window};
use nsh_core::prelude::*;
use serde_json::json;

use crate::cards::SidebarCx;
use crate::config::Config;
use crate::hub;
use crate::services::wm::{self, WindowView, WorkspaceView, WorkspacesState};
use crate::thumbnail::{self, COMPONENT, HOST_TITLE};
use crate::ui::*;

/// Space above and below the rows, and around them.
const MARGIN: f32 = 56.0;
/// The workspace names' column.
const LABEL: f32 = 170.0;
const ROW_GAP: f32 = 16.0;
const THUMB_GAP: f32 = 16.0;
/// The line under each picture: the app's icon and the window's title.
const CAPTION: f32 = 26.0;
/// A row's height, from what fits the screen: no smaller (more rows scroll), no larger.
const MIN_ROW: f32 = 120.0;
const MAX_ROW: f32 = 280.0;

#[derive(Clone, Copy)]
struct Open {
    cx: SidebarCx,
    revision: u64,
}

// Each opening is its own (its revision).
impl PartialEq for Open {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision
    }
}

thread_local! {
    static OPEN: Cell<Option<Signal<Option<Open>>>> = const { Cell::new(None) };
    static REVISION: Cell<u64> = const { Cell::new(0) };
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

/// Open it over `cx`'s screen, with that screen's workspaces.
pub fn show_on(cx: SidebarCx) {
    crate::popup::close(false);
    let revision = REVISION.with(|r| {
        r.set(r.get() + 1);
        r.get()
    });
    state().set(Some(Open { cx, revision }));
}

/// Open it on the screen you're working on.
pub fn show() {
    match crate::ipc::focused() {
        Some(cx) => show_on(cx),
        None => log::warn!("overview: no sidebar"),
    }
}

pub fn hide() {
    if state().get_untracked().is_some() {
        state().set(None);
    }
}

pub fn toggle() {
    if state().get_untracked().is_some() { hide() } else { show() }
}

/// Register `[overview] hotkey` and follow it when config.toml changes (in the app
/// root), as the launcher's: only a changed hotkey registers again.
pub fn follow_hotkey(config: ReadSignal<Option<Config>>) {
    let wanted = computed(move || config.get().map(|c| c.overview.hotkey).unwrap_or_else(|| "Win+Shift+Tab".into()).to_lowercase());
    effect(move || {
        let wanted = wanted.get();
        if wanted.trim().is_empty() {
            return;
        }
        let answer = register_global_shortcut(&wanted, toggle);
        spawn(async move {
            if answer.await {
                log::info!("overview hotkey: {wanted}");
            } else {
                log::warn!("overview hotkey {wanted} unavailable (taken by another app, or not a keystroke)");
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
    a.close_on_escape = Some(true);
    a.shadow = Some(false);
    a.resizable = Some(false);
    a.movable = Some(false);
    a
}

/// The overview window, while it's open (in the app root).
pub fn overview_window() -> impl IntoElement {
    each(
        move || state().get().into_iter().collect::<Vec<_>>(),
        |o: &Open| o.revision,
        |o, _| {
            let open = o.get_untracked();
            let Some(d) = displays().into_iter().find(|d| d.id.0 == open.cx.display) else { return view().into_element() };
            // The screen beside the sidebar (Windows keeps windows out of its strip): the
            // sidebar stays in view next to it.
            let area = d.visible_bounds;
            window()
                .id("overview")
                .kind(WindowKind::Popup)
                .title(HOST_TITLE)
                .default_position(WindowPosition::At(area.origin))
                .default_size(area.size)
                .attributes(attributes())
                .on_open_change(|_| hide())
                .content(move || overview(open.cx, area.size))
                .into_element()
        },
    )
}

fn text_in(size: f32, weight: FontWeight) -> impl Fn(Text) -> Text {
    move |t: Text| t.font_family(move || SharedString::from(theme().font)).text_size(px(size)).font_weight(weight).text_color(tok(|t| t.text))
}

/// Do a window manager action off the UI thread (it may wait for a workspace to
/// switch), then close.
fn act(what: &'static str, f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    blocking(move || {
        if let Err(e) = f() {
            log::warn!("overview: {what}: {e}");
        }
    });
    // After this press is done: it closes the window it's in.
    Owner::detached().run(|| {
        set_timeout(Duration::from_millis(30), hide);
    });
}

fn overview(cx: SidebarCx, size: Size<Points>) -> impl IntoElement {
    let workspaces = hub::subscribe::<WorkspacesState>("workspaces");
    let device = cx.monitor.get_untracked();
    let monitor = {
        let device = device.clone();
        move || {
            let s = workspaces.get()?;
            s.monitors.iter().find(|m| Some(&m.device) == device.as_ref()).or(s.monitors.first()).cloned()
        }
    };
    let desktops = move || workspaces.get().is_some_and(|s| s.manager == "windows");
    // As the minimap lists them: those with windows, those that stay while empty, and
    // the one in view.
    let rows = {
        let monitor = monitor.clone();
        move || {
            monitor()
                .map(|m| m.workspaces.into_iter().filter(|w| !w.windows.is_empty() || w.kept || w.index == m.active).collect::<Vec<_>>())
                .unwrap_or_default()
        }
    };
    let active = {
        let monitor = monitor.clone();
        move || monitor().map(|m| m.active)
    };
    let row_h = {
        let rows = rows.clone();
        move || {
            let n = rows().len().max(1) as f32;
            ((size.height.0 - 2.0 * MARGIN - (n - 1.0) * ROW_GAP) / n).clamp(MIN_ROW, MAX_ROW)
        }
    };
    let row_h = computed(row_h);

    // Take the keyboard once it's on screen (Escape closes it, a click elsewhere too):
    // opened from a hotkey, Windows often shows it inactive.
    let win = current_window();
    let focused = std::rc::Rc::new(Cell::new(false));
    effect(move || {
        if win.state().is_some_and(|s| s.visible) && !focused.replace(true) {
            spawn(async move {
                let _ = run_on_main_thread(|| {
                    if let Some(hwnd) = crate::win::find_own_window(HOST_TITLE) {
                        crate::win::force_foreground(hwnd);
                    }
                })
                .await;
            });
        }
    });

    let device = device.unwrap_or_default();
    let list = each(
        rows,
        |w: &WorkspaceView| w.index,
        move |w, _| workspace_row(w, device.clone(), active.clone(), desktops, row_h).into_element(),
    );

    view()
        .w(size.width)
        .h(size.height)
        .child(view().absolute().inset_0().pointer_events(PointerEvents::None).windows_backdrop(|| Some(nsh_core::WindowsBackdrop::default())))
        .child(view().absolute().inset_0().pointer_events(PointerEvents::None).bg(move || {
            let t = theme();
            fade(t.el.overlay_tint, t.overlay_dim)
        }))
        .child(
            scroll().absolute().inset_0().child(
                // A click outside the rows' content closes it.
                view().min_h(size.height).px(px(MARGIN)).py(px(MARGIN)).gap(px(ROW_GAP)).justify_center().on_press(hide).child(list),
            ),
        )
}

fn workspace_row(
    w: ReadSignal<WorkspaceView>,
    device: String,
    active: impl Fn() -> Option<usize> + Clone + 'static,
    desktops: impl Fn() -> bool + Copy + 'static,
    row_h: Memo<f32>,
) -> View {
    let index = w.get_untracked().index;
    let is_active = move || active() == Some(index);
    let (a1, a2) = (is_active.clone(), is_active.clone());
    let name = move || {
        let ws = w.get();
        let noun = if desktops() { "Desktop" } else { "Workspace" };
        SharedString::from(ws.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("{noun} {}", ws.index + 1)))
    };
    let count = move || {
        let n = w.get().windows.len();
        SharedString::from(match n {
            0 => "No windows".to_string(),
            1 => "1 window".to_string(),
            n => format!("{n} windows"),
        })
    };
    let windows = move || w.get().windows;
    let last = move || w.get().active_window;
    view()
        .flex_row()
        .h(move || px(row_h.get()))
        .gap(px(THUMB_GAP))
        .child(
            view()
                .w(px(LABEL))
                .flex_shrink(0.0)
                .justify_center()
                .gap(px(4.0))
                .px(px(14.0))
                .rounded(px(12.0))
                .bg(move || if a1() { fade(theme().text, 0.10) } else { Rgba { a: 0.0, ..theme().text } })
                .hover(|s| s.bg(move || fade(theme().text, 0.14)))
                .on_press(move || {
                    let device = device.clone();
                    act("switching workspace", move || wm::focus_workspace(&device, index));
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(view().w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(move || if a2() { theme().accent } else { Rgba { a: 0.0, ..theme().accent } }))
                        .child(text_in(17.0, FontWeight::MEDIUM)(text(name)).flex_shrink(1.0).number_of_lines(1)),
                )
                .child(text_in(12.0, FontWeight::NORMAL)(text(count)).pl(px(14.0)).opacity(0.6)),
        )
        .child(
            scroll().horizontal().flex_1().child(
                view()
                    .flex_row()
                    .gap(px(THUMB_GAP))
                    .child(each(windows, |v: &WindowView| v.hwnd, move |v, _| thumb(v, row_h, last).into_element())),
            ),
        )
}

fn thumb(v: ReadSignal<WindowView>, row_h: Memo<f32>, last: impl Fn() -> Option<isize> + Copy + 'static) -> View {
    let hwnd = v.get_untracked().hwnd;
    // The window's own proportions (its visible frame), within reason.
    let aspect = thumbnail::frame(hwnd).map(|(_, _, w, h)| w as f32 / h as f32).unwrap_or(1.6).clamp(0.5, 2.6);
    let pic_h = move || row_h.get() - CAPTION;
    let pic_w = move || pic_h() * aspect;
    let icon_url = move || app_icon(&v.get().icon_key);
    let icon_url2 = icon_url;
    let was_last = move || last() == Some(hwnd);
    view()
        .w(move || px(pic_w()))
        .gap(px(6.0))
        .on_press(move || act("focusing a window", move || wm::focus_window(hwnd).map(|_| ())))
        .child(
            view()
                .w(move || px(pic_w()))
                .h(move || px(pic_h()))
                .rounded(px(10.0))
                .border_2()
                .border_color(move || if was_last() { fade(theme().accent, 0.7) } else { Rgba { a: 0.0, ..theme().accent } })
                .bg(move || fade(theme().text, 0.06))
                .hover(|s| s.border_color(tok(|t| t.accent)))
                .items_center()
                .justify_center()
                // Shows where Windows has no picture (a minimised window).
                .child(when(
                    move || icon_url().is_some(),
                    move || image(move || SharedString::from(icon_url2().unwrap_or_default())).w(px(40.0)).h(px(40.0)).object_fit(ResizeMode::Contain),
                ))
                .child(native(COMPONENT).prop("hwnd", move || json!(hwnd)).absolute().inset(px(3.0))),
        )
        .child(
            view()
                .h(px(CAPTION - 6.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(when(
                    move || icon_url().is_some(),
                    move || image(move || SharedString::from(icon_url().unwrap_or_default())).w(px(16.0)).h(px(16.0)).object_fit(ResizeMode::Contain),
                ))
                .child(text_in(12.0, FontWeight::NORMAL)(text(move || SharedString::from(v.get().title))).flex_1().flex_shrink(1.0).number_of_lines(1).opacity(0.85)),
        )
}
