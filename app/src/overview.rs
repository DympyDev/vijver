//! The workspace overview: workspaces from all monitors in one window, a
//! row each, its windows as live pictures in the window manager's order. Opened with
//! `[overview] hotkey` (Win+Shift+Tab by default), from the minimap's peek, or with
//! `vijver ipc overview`. Click a window to go to it, a workspace's name to switch to
//! it; Escape, the hotkey again or a click outside the rows closes it. The arrow keys
//! move a selection (starting on the window you were in) and Enter goes there. Drag a
//! window to another place or workspace to move it there, where the window manager can
//! (`VIJVER_DRY_MOVES=1` logs the move instead, for testing).
//!
//! A window over the screen beside the sidebar: the system's blur under the theme's
//! overlay tint, as Settings has. The pictures are Windows' own thumbnails (thumbnail.rs), live while
//! the window draws; behind each is the app's icon, which shows where there's no
//! picture (a minimised window).

mod actions;
mod rows;
use rows::{Row, RowKey};

use std::cell::Cell;
use std::time::Duration;

use nsh_core::desktop::{WindowAttributes, WindowKind, WindowLevel, WindowPosition};
use nsh_core::element::desktop::{current_window, displays, register_global_shortcut, window};
use nsh_core::keymap::When;
use nsh_core::{TouchEvent, TouchPhase};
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
            crate::hub::publish("overview-hotkey", &(String::new(), false));
            return;
        }
        let answer = register_global_shortcut(&wanted, toggle);
        spawn(async move {
            let registered = answer.await;
            crate::hub::publish("overview-hotkey", &(wanted.clone(), registered));
            if registered {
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
    detached_run(|| {
        set_timeout(Duration::from_millis(30), hide);
    });
}

// ---------- keyboard and drag state ----------

/// What the keyboard has selected: a window, or (`win: None`) a workspace's name.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Sel {
    ws: RowKey,
    win: Option<isize>,
}

/// A press on a window that may become a drag: the window, its workspace, where it
/// went down (page points).
#[derive(Clone, Copy, PartialEq)]
struct Press {
    hwnd: isize,
    ws: RowKey,
    x: f32,
    y: f32,
}

/// Where a dragged window would land: the workspace, the slot among its tiled windows
/// (without the dragged one), and the drop marker (page points).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Dest {
    ws: RowKey,
    slot: usize,
    x: f32,
    top: f32,
    height: f32,
}

#[derive(Clone, PartialEq)]
struct Drag {
    hwnd: isize,
    from: RowKey,
    dest: Option<Dest>,
}

/// The rows and the tiled windows' pictures where they are on the page, measured when a
/// drag starts (the rows centre and scroll, so they're measured, not worked out).
#[derive(Clone, Default, PartialEq, Debug)]
struct Geo {
    rows: Vec<RowGeo>,
    thumbs: Vec<ThumbGeo>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct RowGeo {
    ws: RowKey,
    top: f32,
    height: f32,
    /// Where its windows start (after the name).
    start: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct ThumbGeo {
    hwnd: isize,
    ws: RowKey,
    left: f32,
    right: f32,
}

/// How far a press moves before it's a drag.
const DRAG_START: f32 = 8.0;

thread_local! {
    /// The rows' and the tiled windows' element refs, for measuring at a drag's start.
    static ROW_REFS: std::cell::RefCell<Vec<(RowKey, ElementRef)>> = const { std::cell::RefCell::new(Vec::new()) };
    static THUMB_REFS: std::cell::RefCell<Vec<(isize, RowKey, ElementRef)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Measure every row and tiled window (all asked at once, then collected) into `geo`.
fn measure(geo: Signal<Option<Geo>>) {
    let rows: Vec<_> = ROW_REFS.with(|r| r.borrow().iter().map(|(ws, r)| (*ws, r.measure())).collect());
    let thumbs: Vec<_> = THUMB_REFS.with(|r| r.borrow().iter().map(|(h, ws, r)| (*h, *ws, r.measure())).collect());
    spawn(async move {
        let mut g = Geo::default();
        for (ws, answer) in rows {
            if let Some(m) = answer.await {
                g.rows.push(RowGeo { ws, top: m.page.y.0, height: m.frame.size.height.0, start: m.page.x.0 + LABEL + THUMB_GAP / 2.0 });
            }
        }
        for (hwnd, ws, answer) in thumbs {
            if let Some(m) = answer.await {
                g.thumbs.push(ThumbGeo { hwnd, ws, left: m.page.x.0, right: m.page.x.0 + m.frame.size.width.0 });
            }
        }
        g.thumbs.sort_by(|a, b| a.left.total_cmp(&b.left));
        geo.set(Some(g));
    });
}

/// Where window `hwnd` would land with the pointer at (x, y): the row under it, and the
/// slot among that row's other tiled windows left of the pointer.
fn destination(geo: &Geo, hwnd: isize, x: f32, y: f32) -> Option<Dest> {
    let row = geo.rows.iter().find(|r| y >= r.top - ROW_GAP / 2.0 && y < r.top + r.height + ROW_GAP / 2.0)?;
    // Workspace drags only address the source monitor. Moving to a
    // different screen uses the directional actions instead.
    if own_slot(geo, hwnd)?.0.display != row.ws.display { return None; }
    let others: Vec<&ThumbGeo> = geo.thumbs.iter().filter(|t| t.ws == row.ws && t.hwnd != hwnd).collect();
    let slot = others.iter().filter(|t| (t.left + t.right) / 2.0 < x).count();
    let marker = match (slot, others.first()) {
        (_, None) => row.start,
        (0, Some(first)) => first.left - THUMB_GAP / 2.0,
        (s, _) => others[s - 1].right + THUMB_GAP / 2.0,
    };
    Some(Dest { ws: row.ws, slot, x: marker, top: row.top, height: row.height - CAPTION })
}

/// Window `hwnd`'s own slot in its row (where dropping it changes nothing).
fn own_slot(geo: &Geo, hwnd: isize) -> Option<(RowKey, usize)> {
    let me = geo.thumbs.iter().find(|t| t.hwnd == hwnd)?;
    let slot = geo.thumbs.iter().filter(|t| t.ws == me.ws && t.hwnd != hwnd && t.left < me.left).count();
    Some((me.ws, slot))
}

/// What the rows and windows share.
#[derive(Clone, Copy)]
struct Ctx {
    selected: Signal<Option<Sel>>,
    press: Signal<Option<Press>>,
    drag: Signal<Option<Drag>>,
    geo: Signal<Option<Geo>>,
    row_h: Memo<f32>,
}

fn overview(cx: SidebarCx, size: Size<Points>) -> impl IntoElement {
    let workspaces = hub::subscribe::<WorkspacesState>("workspaces");
    let device = cx.monitor.get_untracked();
    let rows = computed(move || rows::collect(workspaces.get().unwrap_or_default(), device.as_deref()));
    let desktops = move || workspaces.with(|s| s.as_ref().is_some_and(|s| s.manager == "windows"));
    let row_h = computed(move || {
        let n = rows.with(|rows| rows.len().max(1)) as f32;
        ((size.height.0 - 2.0 * MARGIN - (n - 1.0) * ROW_GAP) / n).clamp(MIN_ROW, MAX_ROW)
    });
    let ctx = Ctx { selected: signal(None), press: signal(None), drag: signal(None), geo: signal(None), row_h };
    ROW_REFS.with(|r| r.borrow_mut().clear());
    THUMB_REFS.with(|r| r.borrow_mut().clear());
    let viewport = element_ref();
    effect(move || {
        let old = ctx.selected.get_untracked();
        let next = rows.with(|list| rows::select(list, old));
        if next != old { ctx.selected.set(next); }
        // A hotplug or membership change invalidates measured drop targets.
        if ctx.drag.get_untracked().is_some() {
            ctx.drag.set(None);
            ctx.press.set(None);
        }
    });
    // Keyboard navigation crosses monitor groups, including off-screen rows.
    let nav = move |dx: i32, dy: i32| {
        rows.with_untracked(|list| {
            let Some(s) = ctx.selected.get_untracked() else { return };
            let Some(pos) = list.iter().position(|row| row.key == s.ws) else { return };
            let col = s.win.and_then(|h| list[pos].workspace.windows.iter().position(|v| v.hwnd == h))
                .map_or(-1, |i| i as i32);
            let r = (pos as i32 + dy).clamp(0, list.len() as i32 - 1) as usize;
            let row = &list[r];
            let windows = &row.workspace.windows;
            let c = (col + dx).clamp(-1, windows.len() as i32 - 1);
            ctx.selected.set(Some(Sel { ws: row.key, win: windows.get(c as usize).map(|w| w.hwnd) }));
            if dy != 0 {
                let h = row_h.get_untracked();
                let centre = r as f32 * (h + ROW_GAP) + h / 2.;
                let y = (centre - (size.height.0 - MARGIN) / 2.).max(0.);
                viewport.scroll_to(Point { x: px(0.), y: px(y) }, false);
            }
        });
    };
    let keys = KeyOptions { when: When::Always, ..Default::default() };
    {
        let nav = nav.clone();
        on_key_with("left", keys.clone(), move |_| nav(-1, 0));
    }
    {
        let nav = nav.clone();
        on_key_with("right", keys.clone(), move |_| nav(1, 0));
    }
    {
        let nav = nav.clone();
        on_key_with("up", keys.clone(), move |_| nav(0, -1));
    }
    on_key_with("down", keys.clone(), move |_| nav(0, 1));
    {
        on_key_with("enter", keys, move |_| match ctx.selected.get_untracked() {
            Some(Sel { win: Some(h), .. }) => act("focusing a window", move || wm::focus_window(h).map(|_| ())),
            Some(Sel { ws, win: None }) => {
                if let Some(device) = rows.with_untracked(|list| list.iter().find(|r| r.key == ws).map(|r| r.device.clone())) {
                    act("switching workspace", move || wm::focus_workspace(&device, ws.index));
                }
            }
            None => {}
        });
    }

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

    let list = each(move || rows.get(), |r: &Row| r.key, move |row, _| workspace_row(row, desktops, ctx).into_element());
    // A dragged window: no picture riding under the pointer (Windows draws the
    // thumbnails above everything else in the window, so it would vanish over them);
    // the window's own picture dims, the row it would go to lights up, and a marker
    // shows where in the row.
    let dest = move || ctx.drag.with(|d| d.as_ref().and_then(|d| d.dest));

    view()
        .w(size.width)
        .h(size.height)
        .child(view().absolute().inset_0().pointer_events(PointerEvents::None).windows_backdrop(|| Some(nsh_core::WindowsBackdrop::default())))
        .child(view().absolute().inset_0().pointer_events(PointerEvents::None).bg(move || {
            let t = theme();
            fade(t.el.overlay_tint, t.overlay_dim)
        }))
        .child(
            scroll().element_ref(&viewport).absolute().top(px(MARGIN)).bottom(px(0.)).left(px(0.)).right(px(0.)).child(
                // A click outside the rows' content closes it.
                view().min_h(px(size.height.0 - MARGIN)).px(px(MARGIN)).pb(px(MARGIN)).gap(px(ROW_GAP)).justify_center().on_press(hide).child(list),
            ),
        )
        .child(actions::toolbar(ctx, workspaces, rows))
        // Where a dragged window would land.
        .child(
            view()
                .absolute()
                .pointer_events(PointerEvents::None)
                .left(move || px(dest().map_or(0.0, |d| d.x) - 2.0))
                .top(move || px(dest().map_or(0.0, |d| d.top)))
                .w(px(4.0))
                .h(move || px(dest().map_or(0.0, |d| d.height)))
                .rounded(px(2.0))
                .bg(tok(|t| t.accent))
                .hide_if(move || dest().is_none()),
        )
}

fn workspace_row(
    w: ReadSignal<Row>,
    desktops: impl Fn() -> bool + Copy + 'static,
    ctx: Ctx,
) -> View {
    let index = w.get_untracked().key;
    let device = w.get_untracked().device;
    let is_active = move || w.with(|r| r.active);
    let (a1, a2) = (is_active.clone(), is_active.clone());
    let selected = move || ctx.selected.get() == Some(Sel { ws: index, win: None });
    let target = move || ctx.drag.with(|d| d.as_ref().is_some_and(|d| d.dest.is_some_and(|t| t.ws == index)));
    let name = move || {
        let ws = w.get().workspace;
        let noun = if desktops() { "Desktop" } else { "Workspace" };
        SharedString::from(ws.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("{noun} {}", ws.index + 1)))
    };
    let count = move || {
        let n = w.get().workspace.windows.len();
        SharedString::from(match n {
            0 => "No windows".to_string(),
            1 => "1 window".to_string(),
            n => format!("{n} windows"),
        })
    };
    let windows = move || w.get().workspace.windows;
    let last = move || w.get().workspace.active_window;
    let row_ref = element_ref();
    ROW_REFS.with(|r| r.borrow_mut().push((index, row_ref.clone())));
    cleanup(move || ROW_REFS.with(|r| r.borrow_mut().retain(|(ws, _)| *ws != index)));
    view()
        .element_ref(&row_ref)
        .flex_row()
        .h(move || px(ctx.row_h.get()))
        .gap(px(THUMB_GAP))
        .rounded(px(14.0))
        .bg(move || if target() { fade(theme().accent, 0.10) } else { Rgba { a: 0.0, ..theme().accent } })
        .child(
            view()
                .w(px(LABEL))
                .flex_shrink(0.0)
                .justify_center()
                .gap(px(4.0))
                .px(px(14.0))
                .rounded(px(12.0))
                .border_2()
                .border_color(move || if selected() { theme().accent } else { Rgba { a: 0.0, ..theme().accent } })
                .bg(move || if a1() { fade(theme().text, 0.10) } else { Rgba { a: 0.0, ..theme().text } })
                .hover(|s| s.bg(move || fade(theme().text, 0.14)))
                .on_press(move || {
                    let device = device.clone();
                    act("switching workspace", move || wm::focus_workspace(&device, index.index));
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(view().w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(move || if a2() { theme().accent } else { Rgba { a: 0.0, ..theme().accent } }))
                        .child(text_in(17.0, FontWeight::MEDIUM)(text(name)).flex_shrink(1.0).number_of_lines(1)),
                )
                .child(text_in(12.0, FontWeight::MEDIUM)(text(move || SharedString::from(w.get().label)))
                    .pl(px(14.)).number_of_lines(1).opacity(0.8).hide_if(move || w.with(|r| r.label.is_empty())))
                .child(text_in(12.0, FontWeight::NORMAL)(text(count)).pl(px(14.0)).opacity(0.6)),
        )
        .child(
            scroll().horizontal().flex_1().child(
                view().flex_row().gap(px(THUMB_GAP)).child(each(windows, |v: &WindowView| v.hwnd, move |v, _| thumb(v, index, ctx, last).into_element())),
            ),
        )
}

fn thumb(v: ReadSignal<WindowView>, ws: RowKey, ctx: Ctx, last: impl Fn() -> Option<isize> + Copy + 'static) -> View {
    let hwnd = v.get_untracked().hwnd;
    let floating = v.get_untracked().floating;
    // The window's own proportions (its visible frame), within reason.
    let aspect = thumbnail::frame(hwnd).map(|(_, _, w, h)| w as f32 / h as f32).unwrap_or(1.6).clamp(0.5, 2.6);
    let pic_h = move || ctx.row_h.get() - CAPTION;
    let pic_w = move || pic_h() * aspect;
    let icon_url = move || app_icon(&v.get().icon_key);
    let icon_url2 = icon_url;
    let was_last = move || last() == Some(hwnd);
    let selected = move || ctx.selected.get().is_some_and(|s| s.win == Some(hwnd));
    let lifted = move || ctx.drag.with(|d| d.as_ref().is_some_and(|d| d.hwnd == hwnd));
    // Tiled windows are where a drag measures slots (floating ones stay where they float).
    let thumb_ref = element_ref();
    if !floating {
        THUMB_REFS.with(|r| r.borrow_mut().push((hwnd, ws, thumb_ref.clone())));
        cleanup(move || THUMB_REFS.with(|r| r.borrow_mut().retain(|(h, _, _)| *h != hwnd)));
    }
    view()
        .element_ref(&thumb_ref)
        .w(move || px(pic_w()))
        .gap(px(6.0))
        .opacity(move || if lifted() { 0.35f32 } else { 1.0 })
        .on_context_menu(move |_: &ContextMenuEvent| {
            ctx.press.set(None);
            ctx.selected.set(Some(Sel { ws, win: Some(hwnd) }));
        })
        .on_touch(move |e: &TouchEvent| {
            let Some(p) = e.points.iter().find(|p| p.changed).or(e.points.first()) else { return };
            let (x, y) = (p.page.x.0, p.page.y.0);
            match e.phase {
                TouchPhase::Start => {
                    if ctx.drag.get_untracked().is_none() {
                        ctx.press.set(Some(Press { hwnd, ws, x, y }));
                    }
                }
                TouchPhase::Move => {
                    let Some(pr) = ctx.press.get_untracked() else { return };
                    if ctx.drag.get_untracked().is_none() {
                        // Only tiled windows, and where the window manager can move them.
                        if floating || (x - pr.x).hypot(y - pr.y) < DRAG_START || !wm::caps().moves {
                            return;
                        }
                        ctx.geo.set(None);
                        measure(ctx.geo);
                        ctx.drag.set(Some(Drag { hwnd, from: pr.ws, dest: None }));
                        return;
                    }
                    let dest = ctx.geo.with(|g| g.as_ref().and_then(|g| destination(g, hwnd, x, y)));
                    // Only mutate & notify `ctx.drag` when the drop target slot actually changes.
                    if ctx.drag.with_untracked(|d| d.as_ref().is_some_and(|d| d.dest != dest)) {
                        ctx.drag.update(|d| {
                            if let Some(d) = d {
                                d.dest = dest;
                            }
                        });
                    }
                }
                TouchPhase::End | TouchPhase::Cancel => {
                    let pressed = ctx.press.get_untracked();
                    ctx.press.set(None);
                    let Some(d) = ctx.drag.get_untracked() else {
                        // A click: go to the window.
                        if pressed.is_some() && e.phase == TouchPhase::End {
                            act("focusing a window", move || wm::focus_window(hwnd).map(|_| ()));
                        }
                        return;
                    };
                    let own = ctx.geo.with(|g| g.as_ref().and_then(|g| own_slot(g, hwnd)));
                    match d.dest.filter(|t| e.phase == TouchPhase::End && own != Some((t.ws, t.slot))) {
                        None => ctx.drag.set(None),
                        Some(t) if std::env::var_os("VIJVER_DRY_MOVES").is_some() => {
                            log::info!("overview (dry run): move window {hwnd} from workspace {} to {} slot {}", d.from.index + 1, t.ws.index + 1, t.slot);
                            ctx.drag.set(None);
                        }
                        Some(t) => {
                            // It stays open: the window shows up in its new place.
                            spawn(async move {
                                match blocking(move || wm::move_window(hwnd, t.ws.index, t.slot)).await {
                                    Ok(Err(e)) => log::warn!("overview: moving a window: {e}"),
                                    Err(e) => log::warn!("overview: moving a window: {e}"),
                                    Ok(Ok(())) => log::info!("overview: moved window {hwnd} from workspace {} to {} slot {}", d.from.index + 1, t.ws.index + 1, t.slot),
                                }
                                ctx.drag.set(None);
                            });
                        }
                    }
                }
            }
        })
        .child(
            view()
                .w(move || px(pic_w()))
                .h(move || px(pic_h()))
                .rounded(px(10.0))
                .border_2()
                .border_color(move || {
                    if selected() {
                        theme().accent
                    } else if was_last() {
                        fade(theme().accent, 0.45)
                    } else {
                        Rgba { a: 0.0, ..theme().accent }
                    }
                })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_never_interprets_a_different_display_as_a_local_workspace() {
        let local = RowKey { display: 11, index: 0 };
        let other = RowKey { display: 22, index: 0 };
        let mut geo = Geo {
            rows: vec![RowGeo { ws: other, top: 0., height: 100., start: 20. }],
            thumbs: vec![ThumbGeo { hwnd: 9, ws: local, left: 20., right: 80. }],
        };
        assert_eq!(destination(&geo, 9, 40., 20.), None);
        geo.rows[0].ws = RowKey { display: 11, index: 1 };
        assert_eq!(destination(&geo, 9, 40., 20.).unwrap().ws, geo.rows[0].ws);
    }
}
