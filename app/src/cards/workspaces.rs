//! Pond's minimap/Map.qml, for whichever window manager runs (services/wm): one row per
//! workspace in use on this sidebar's screen, each with up to three window icons (the
//! carousel keeps the last-focused window in view); collapsed, numbered rows. Clicks focus the
//! workspace or the window. Past the windows each slot has a dot, and the first a "+"
//! (on hover) that opens the launcher on that workspace. Resting on a row shows every
//! window on that workspace beside the sidebar (peek.rs).
//!
//! Window icons drag to another slot or workspace (Pond's minimap/DragSession.qml):
//! past 6 px the icon lifts and follows the pointer, the
//! rows make room where it would land and a circle marks the spot; on release Vijver
//! asks the window manager to move it there (`wm::move_window`), as none can move
//! windows live while dragging. Windows desktops can't move another app's window, so there
//! the icons don't drag. `VIJVER_DRY_MOVES=1` logs moves instead (testing).

use super::SidebarCx;
use crate::hub;
use crate::services::wm;
use crate::services::wm::{WindowView, WorkspaceView, WorkspacesState};
use crate::ui::*;
use nsh_core::prelude::*;
use nsh_core::{TouchEvent, TouchPhase};

const CONTROL: f32 = 40.0;
const GAP: f32 = 8.0;
const PITCH: f32 = CONTROL + GAP;
const ROW_GAP: f32 = 10.0;
const ROW_PITCH: f32 = CONTROL + ROW_GAP;
const PAD: f32 = 10.0;
const COLUMNS: usize = 3;
const C_CONTROL: f32 = 32.0;
const C_PITCH: f32 = 40.0;
/// How far the pointer moves before a press becomes a drag.
const DRAG_START: f32 = 6.0;

#[derive(Clone, PartialEq)]
struct Row {
    ws: WorkspaceView,
    /// Its screen (the window manager's device name).
    device: String,
    active: bool,
    /// The carousel's first visible slot.
    start: usize,
    /// The spare row: an empty workspace to start a new one from (`spare_row`).
    creation: bool,
}

/// Each workspace's carousel start and the window there (Pond's updateWindowStart), so a
/// row keeps showing the same windows as others come and go.
type Carousel = std::rc::Rc<std::cell::RefCell<std::collections::HashMap<usize, (usize, Option<isize>)>>>;

/// The rows are the workspaces in use (windows, a name, active, or one the window manager
/// keeps while empty, as Windows desktops), plus with `spare` the first unused one (a new
/// workspace there), like niri's trailing empty workspace in Pond.
fn rows(state: &WorkspacesState, monitor: Option<&str>, carousel: &Carousel, spare: bool) -> Vec<Row> {
    let Some(m) = state.monitors.iter().find(|m| Some(m.device.as_str()) == monitor).or(state.monitors.first()) else {
        return Vec::new();
    };
    let used = |w: &WorkspaceView| !w.windows.is_empty() || w.name.is_some() || w.kept || w.index == m.active;
    let spare_index = if spare { m.workspaces.iter().find(|w| !used(w)).map(|w| w.index) } else { None };
    let mut rows: Vec<Row> = m
        .workspaces
        .iter()
        .filter(|w| used(w) || Some(w.index) == spare_index)
        .map(|w| Row { ws: w.clone(), device: m.device.clone(), active: w.index == m.active, start: window_start(carousel, w), creation: Some(w.index) == spare_index })
        .collect();
    rows.sort_by_key(|r| r.ws.index);
    rows
}

/// The workspace's tiled windows in column order (the slots a drag moves between).
fn tiled(ws: &WorkspaceView) -> Vec<WindowView> {
    ws.windows.iter().filter(|w| !w.floating).cloned().collect()
}

/// The carousel's first slot: where the row left off (following its first window), moved
/// only as far as keeps the last-focused window in view, and never past the end.
fn window_start(carousel: &Carousel, ws: &WorkspaceView) -> usize {
    let ids: Vec<isize> = tiled(ws).iter().map(|w| w.hwnd).collect();
    let mut memory = carousel.borrow_mut();
    let (last, first) = memory.get(&ws.index).copied().unwrap_or((0, None));
    let mut start = first.and_then(|f| ids.iter().position(|h| *h == f)).unwrap_or(last);
    if let Some(active) = ws.active_window.and_then(|a| ids.iter().position(|h| *h == a)) {
        start = start.min(active).max((active + 1).saturating_sub(COLUMNS));
    }
    start = start.min(ids.len().saturating_sub(COLUMNS));
    memory.insert(ws.index, (start, ids.get(start).copied()));
    start
}

/// The pointer came onto workspace `index`'s row: peek at all its windows (peek.rs). The
/// row's top in the sidebar window is where the pointer is there, less where it is in the
/// row.
fn peek(cx: SidebarCx, index: usize, e: &MouseEvent) {
    let device = cx.monitor.get_untracked().unwrap_or_default();
    crate::peek::row_enter(cx, device, index, e.page_position.y.0 - e.position.y.0);
}

fn focus_workspace(device: String, index: usize) {
    blocking(move || {
        if let Err(e) = wm::focus_workspace(&device, index) {
            log::warn!("workspace {index}: {e}");
        }
    });
}

fn focus_window(hwnd: isize) {
    blocking(move || {
        if let Err(e) = wm::focus_window(hwnd) {
            log::warn!("window {hwnd}: {e}");
        }
    });
}

/// A window's round icon tile (no handlers: the slot around it takes the pointer).
fn icon_tile(key: String, ring: impl Fn() -> bool + 'static, fill: impl Fn() -> Rgba + 'static) -> View {
    view()
        .w(px(CONTROL))
        .h(px(CONTROL))
        .items_center()
        .justify_center()
        .rounded(move || px(CONTROL / 2.0 * theme().control_roundness.max(0.2)))
        .bg(fill)
        .border_2()
        .border_color(move || if ring() { theme().el.focus_ring } else { Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 } })
        .transition_colors()
        .child({
            let k2 = key.clone();
            // The image ignores the pointer, so a press reports where it is in the tile.
            when(move || app_icon(&k2).is_some(), move || image(SharedString::from(app_icon(&key).unwrap_or_default())).w(px(24.0)).h(px(24.0)).pointer_events(PointerEvents::None))
        })
}

// ---------- drag and drop ----------

/// A press on a window icon that may become a drag.
#[derive(Clone, Copy, PartialEq)]
struct Press {
    hwnd: isize,
    row: usize,
    slot: usize,
    /// Where it went down, on the page and in the card.
    page: (f32, f32),
    at: (f32, f32),
}

#[derive(Clone, PartialEq)]
struct Drag {
    hwnd: isize,
    icon_key: String,
    from_row: usize,
    from_slot: usize,
    /// The pointer, in the card; the lifted icon rides centred under it.
    x: f32,
    y: f32,
    /// (row, slot) it would land in.
    dest: Option<(usize, usize)>,
    /// Dropped: snapped into its slot while LeopardWM catches up.
    settling: bool,
}

/// Where a slot's icon sits in the card.
fn slot_origin(row_pos: usize, start: usize, slot: usize) -> (f32, f32) {
    (PAD + (slot as f32 - start as f32) * PITCH, PAD + row_pos as f32 * ROW_PITCH)
}

/// The (row, slot) under (x, y) in the card, if any (Pond's slot math).
fn destination(rows: &[Row], hwnd: isize, x: f32, y: f32, width: f32) -> Option<(usize, usize)> {
    let r = ((y - PAD + ROW_GAP / 2.0) / ROW_PITCH).floor();
    if r < 0.0 || r as usize >= rows.len() || x < -10.0 || x > width + 10.0 {
        return None;
    }
    let row = &rows[r as usize];
    let others = tiled(&row.ws).iter().filter(|w| w.hwnd != hwnd).count();
    let slot = ((x - PAD + row.start as f32 * PITCH + GAP / 2.0) / PITCH).floor().max(0.0) as usize;
    Some((r as usize, slot.min(others)))
}

/// Where window `i` of row `r` shows while dragging: the dragged one leaves a hole that
/// closes up, and the destination row opens a gap at the drop slot.
fn shown(drag: Option<&Drag>, r: usize, i: usize) -> usize {
    let Some(d) = drag else { return i };
    let compact = if r == d.from_row && i > d.from_slot { i - 1 } else { i };
    compact + usize::from(d.dest.is_some_and(|(dr, ds)| dr == r && compact >= ds))
}

fn move_window(hwnd: isize, workspace: usize, slot: usize, drag: Signal<Option<Drag>>) {
    if std::env::var_os("VIJVER_DRY_MOVES").is_some() {
        log::info!("minimap (dry run): move window {hwnd} to workspace {} slot {slot}", workspace + 1);
        set_timeout(std::time::Duration::from_millis(300), move || drag.set(None));
        return;
    }
    spawn(async move {
        let result = blocking(move || { wm::move_window(hwnd, workspace, slot) }).await;
        match result {
            Ok(Err(e)) => log::warn!("minimap: {e}"),
            Err(e) => log::warn!("minimap: {e}"),
            Ok(Ok(())) => {}
        }
        drag.set(None);
    });
}

// ---------- expanded ----------

fn slot_view(
    w: ReadSignal<WindowView>,
    i: ReadSignal<usize>,
    row: Memo<Row>,
    row_pos: Memo<usize>,
    list: Memo<Vec<Row>>,
    drag: Signal<Option<Drag>>,
    press: Signal<Option<Press>>,
    focused_window: impl Fn() -> Option<isize> + Copy + 'static,
) -> View {
    let hwnd = move || w.get().hwnd;
    let lifted = move || drag.with(|d| d.as_ref().is_some_and(|d| d.hwnd == hwnd()));
    // Its place in the carousel (which slides as a whole), closing up while collapsing.
    let left = move || drag.with(|d| shown(d.as_ref(), row_pos.get(), i.get()) as f32 * PITCH * (1.0 - collapse_width(progress())));
    view()
        .absolute()
        .top(px(0.0))
        .left(move || px(left()))
        .w(px(CONTROL))
        .h(px(CONTROL))
        .opacity(move || if lifted() { 0.0f32 } else { 1.0 })
        .hover(|s| s.opacity(0.9))
        .on_touch(move |e: &TouchEvent| {
            let Some(p) = e.points.iter().find(|p| p.changed).or(e.points.first()) else { return };
            match e.phase {
                TouchPhase::Start => {
                    if progress() > 0.0 || drag.get_untracked().is_some() {
                        return;
                    }
                    let (sx, sy) = slot_origin(row_pos.get_untracked(), row.get_untracked().start, i.get_untracked());
                    press.set(Some(Press {
                        hwnd: w.get_untracked().hwnd,
                        row: row_pos.get_untracked(),
                        slot: i.get_untracked(),
                        page: (p.page.x.0, p.page.y.0),
                        at: (sx + p.location.x.0, sy + p.location.y.0),
                    }));
                }
                TouchPhase::Move => {
                    let Some(pr) = press.get_untracked() else { return };
                    let (x, y) = (pr.at.0 + p.page.x.0 - pr.page.0, pr.at.1 + p.page.y.0 - pr.page.1);
                    let current = drag.get_untracked();
                    if current.as_ref().is_some_and(|d| d.settling) {
                        return;
                    }
                    // Only where the window manager can move windows (not Windows desktops).
                    if current.is_none() && ((x - pr.at.0).hypot(y - pr.at.1) < DRAG_START || !wm::caps().moves) {
                        return;
                    }
                    let rows = list.get_untracked();
                    let dest = destination(&rows, pr.hwnd, x, y, expanded_width());
                    drag.set(Some(Drag {
                        hwnd: pr.hwnd,
                        icon_key: w.get_untracked().icon_key,
                        from_row: pr.row,
                        from_slot: pr.slot,
                        x,
                        y,
                        dest,
                        settling: false,
                    }));
                }
                TouchPhase::End | TouchPhase::Cancel => {
                    let pr = press.get_untracked();
                    press.set(None);
                    let Some(d) = drag.get_untracked() else {
                        // A click: focus the window.
                        if let (Some(pr), TouchPhase::End) = (pr, e.phase) {
                            focus_window(pr.hwnd);
                        }
                        return;
                    };
                    if d.settling {
                        return;
                    }
                    let rows = list.get_untracked();
                    match d.dest.filter(|(r, s)| !(*r == d.from_row && *s == d.from_slot) && e.phase == TouchPhase::End) {
                        None => drag.set(None),
                        Some((r, s)) => {
                            let ws = rows[r].ws.clone();
                            let (sx, sy) = slot_origin(r, rows[r].start, s);
                            drag.set(Some(Drag { x: sx + CONTROL / 2.0, y: sy + CONTROL / 2.0, settling: true, ..d.clone() }));
                            move_window(d.hwnd, ws.index, s, drag);
                        }
                    }
                }
            }
        })
        .child(icon_tile(w.get_untracked().icon_key, move || focused_window() == Some(hwnd()), tok(|t| t.card_control)).hover(|s| s.bg(tok(|t| t.card_control_hover))))
}

fn expanded_row(
    row: Memo<Row>,
    row_pos: Memo<usize>,
    list: Memo<Vec<Row>>,
    drag: Signal<Option<Drag>>,
    press: Signal<Option<Press>>,
    hovered: Signal<Option<usize>>,
    card_hover: Signal<bool>,
    focused_window: impl Fn() -> Option<isize> + Copy + 'static,
    cx: SidebarCx,
) -> View {
    let index = move || row.get().ws.index;
    let lit = move || row.get().active || drag.with(|d| d.as_ref().is_some_and(|d| d.dest.is_some_and(|(r, _)| r == row_pos.get())));
    view()
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .top(move || px(PAD + row_pos.get() as f32 * ROW_PITCH))
        .h(px(CONTROL))
        .on_mouse_enter(move |e: &MouseEvent| {
            hovered.set(Some(index()));
            if drag.with(|d| d.is_none()) && !row.get().creation {
                peek(cx, index(), e);
            }
        })
        .on_mouse_leave(|_: &MouseEvent| crate::peek::row_leave())
        // The active workspace (or where a drag would land): a soft band under the row.
        .child(
            view()
                .absolute()
                .left(px(5.0))
                .right(px(5.0))
                .top(px(-5.0))
                .h(px(50.0))
                .rounded(px(10.0))
                .bg(move || fade(theme().card_text, if lit() { 0.05 } else { 0.0 }))
                .transition_colors()
                .on_press(move || focus_workspace(row.get().device, index())),
        )
        .child(
            view()
                .absolute()
                .left(px(PAD))
                .top(px(0.0))
                .w(px(COLUMNS as f32 * PITCH - GAP))
                .h(px(CONTROL))
                .overflow_hidden()
                .pointer_events(PointerEvents::BoxNone)
                .child(
                    // The carousel: every window in a line, slid so `start` is the first in
                    // view; it glides there (Pond's 220 ms) unless the sidebar is collapsing.
                    view()
                        .absolute()
                        .inset_0()
                        .pointer_events(PointerEvents::BoxNone)
                        .translate_x(move || px(-(row.get().start as f32) * PITCH * (1.0 - collapse_width(progress()))))
                        .transition_transform()
                        .duration(move || if progress() == 0.0 { 220.0f32 } else { 0.0 })
                        .ease_bezier(0.2, 0.0, 0.0, 1.0)
                        .child(each(
                            move || {
                                let n = tiled(&row.get().ws).len();
                                (n..COLUMNS.max(n + 1)).collect::<Vec<_>>()
                            },
                            |i: &usize| *i,
                            move |i, _| empty_slot(i.get_untracked(), row, list, hovered, drag),
                        ))
                        .child(each(
                            move || tiled(&row.get().ws),
                            |w: &WindowView| w.hwnd,
                            move |w, i| slot_view(w, i, row, row_pos, list, drag, press, focused_window),
                        )),
                ),
        )
        .child(number(row, card_hover))
}

/// Pond's workspace number: a small pill in the gutter left of the card, shown while
/// the pointer is on the minimap; it switches to that workspace.
fn number(row: Memo<Row>, card_hover: Signal<bool>) -> View {
    let index = move || row.get().ws.index;
    view()
        .absolute()
        .left(px(-7.0))
        .top(px(10.0))
        .w(px(14.0))
        .h(px(20.0))
        .rounded(px(10.0))
        .items_center()
        .justify_center()
        .z_index(3)
        .bg(move || theme().el.number_fill)
        .transition_colors()
        // 0.47 of the way from the ground to the text, by default (0.36 at rest).
        .hover(move |s| s.bg(move || mix(theme().el.number_fill, theme().card_text, 0.172)))
        .hide_if(move || !card_hover.get() || progress() > 0.0)
        .on_press(move || focus_workspace(row.get().device, index()))
        .child(
            label(move || SharedString::from((index() + 1).to_string()))
                .font_family("Cascadia Mono")
                .text_size(px(11.0))
                .line_height(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .letter_spacing(px(0.11))
                .text_color(tok(|t| t.el.number_text)),
        )
}

/// Pond's PlusButton: go to that workspace and open the launcher there, so what gets
/// launched opens on it (LeopardWM places new windows on the active workspace).
fn add_on(device: String, index: usize) {
    spawn(async move {
        let switched = blocking(move || { wm::focus_workspace(&device, index) }).await;
        match switched {
            Ok(Ok(())) => crate::launcher::show(),
            Ok(Err(e)) => log::warn!("workspace {index}: {e}"),
            Err(e) => log::warn!("workspace {index}: {e}"),
        }
    });
}

/// A slot past the row's windows: a dot, or on an empty active workspace a ringed
/// circle; the first one holds the "+", shown while the pointer is on the row.
fn empty_slot(i: usize, row: Memo<Row>, list: Memo<Vec<Row>>, hovered: Signal<Option<usize>>, drag: Signal<Option<Drag>>) -> View {
    let index = move || row.get().ws.index;
    let count = move || tiled(&row.get().ws).len();
    let is_add = move || i == count();
    // On the hovered row; on the spare row always while the screen has no windows at all
    // (somewhere to start).
    let no_windows = move || list.with(|rows| rows.iter().all(|r| r.ws.windows.is_empty()));
    let plus = move || {
        is_add() && progress() == 0.0 && drag.with(|d| d.is_none()) && (hovered.get() == Some(index()) || (row.get().creation && no_windows()))
    };
    let empty_active = move || i == 0 && count() == 0 && row.get().active;
    let round = move || px(CONTROL / 2.0 * theme().control_roundness.max(0.2));
    view()
        .absolute()
        .top(px(0.0))
        .left(move || px(i as f32 * PITCH * (1.0 - collapse_width(progress()))))
        .w(px(CONTROL))
        .h(px(CONTROL))
        .items_center()
        .justify_center()
        .pointer_events(PointerEvents::BoxNone)
        .child(
            view()
                .absolute()
                .inset_0()
                .rounded(round)
                .bg(tok(|t| fade(t.card_text, 0.05)))
                .border_1()
                .border_color(tok(|t| t.el.active_ring))
                .pointer_events(PointerEvents::None)
                .hide_if(move || !empty_active()),
        )
        .child(
            view()
                .w(px(4.0))
                .h(px(4.0))
                .rounded(px(2.0))
                .bg(tok(|t| fade(t.card_text, 0.3)))
                .opacity(move || if plus() { 0.0f32 } else { 1.0 })
                .transition_opacity()
                .pointer_events(PointerEvents::None)
                .hide_if(empty_active),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .rounded(round)
                .items_center()
                .justify_center()
                .border_1()
                .border_color(tok(|t| t.card_outline))
                .opacity(move || if plus() { 1.0f32 } else { 0.0 })
                .scale(move || if plus() { 1.0f32 } else { 0.65 })
                .transition()
                .pointer_events(move || if plus() { PointerEvents::Auto } else { PointerEvents::None })
                .hover(|s| s.bg(tok(|t| t.card_control_hover)).border_color(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }))
                .on_press(move || add_on(row.get().device, index()))
                .hide_if(move || !is_add())
                .child(icon("plus", 16.0, tok(|t| t.card_text))),
        )
}

// ---------- collapsed ----------

fn collapsed_row(row: ReadSignal<Row>, cx: SidebarCx) -> impl IntoElement {
    let index = move || row.get().ws.index;
    view()
        .on_mouse_enter(move |e: &MouseEvent| {
            if !row.get().creation {
                peek(cx, index(), e);
            }
        })
        .on_mouse_leave(|_: &MouseEvent| crate::peek::row_leave())
        .w(px(C_CONTROL))
        .h(px(C_CONTROL))
        .items_center()
        .justify_center()
        .rounded(move || px(C_CONTROL / 2.0 * theme().control_roundness.max(0.2)))
        .bg(move || if row.get().active { theme().card_control_selected } else { theme().card_control })
        .on_press(move || focus_workspace(row.get().device, index()))
        // LeopardWM numbers workspaces from 1, as the expanded number pills do.
        .child(label(move || SharedString::from((row.get().ws.index + 1).to_string())).text_size(px(13.0)).tabular_nums())
}

pub fn workspaces(cx: SidebarCx) -> impl IntoElement {
    let state = hub::subscribe::<WorkspacesState>("workspaces");
    let available_memo = computed(move || state.with(|s| s.as_ref().is_some_and(|s| s.available)));
    let available = move || available_memo.get();
    let config = hub::subscribe::<crate::config::Config>("config");
    let spare_memo = computed(move || {
        config.with(|c| {
            c.as_ref()
                .and_then(|c| c.widgets.get("workspaces").and_then(|w| w.get("spare_row")).and_then(|v| v.as_bool()))
                .unwrap_or(true)
        })
    });
    // Pond keeps room for three rows; `min_rows` changes that.
    let min_rows_memo = computed(move || {
        let n = config.with(|c| {
            c.as_ref()
                .and_then(|c| c.widgets.get("workspaces").and_then(|w| w.get("min_rows")).and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64))))
                .unwrap_or(3.0)
        });
        n.round().clamp(1.0, 9.0) as usize
    });
    let min_rows = move || min_rows_memo.get();
    let carousel = Carousel::default();
    let list = computed(move || {
        let monitor = cx.monitor.get();
        let spare = spare_memo.get();
        state.with(|s| s.as_ref().map(|s| rows(s, monitor.as_deref(), &carousel, spare)).unwrap_or_default())
    });
    let focused_memo = computed(move || state.with(|s| s.as_ref().and_then(|s| s.focused_window)));
    let focused_window = move || focused_memo.get();
    let hp = move || collapse_height(progress());
    let collapsed_memo = computed(move || progress() >= 0.56);
    let collapsed = move || collapsed_memo.get();
    let height = move || {
        let count = list.with(|l| l.len());
        let n = count.max(min_rows()).max(1) as f32;
        let expanded = PAD * 2.0 + n * CONTROL + (n - 1.0) * ROW_GAP;
        let folded = 8.0 + count.max(1) as f32 * C_PITCH;
        lerp(expanded, folded, hp())
    };
    let drag = signal(None::<Drag>);
    // A drag takes the pointer: no peek over it.
    effect(move || {
        if drag.with(|d| d.is_some()) {
            crate::peek::close();
        }
    });
    // The workspace row under the pointer (its "+" shows).
    let hovered = signal(None::<usize>);
    // The pointer is on the minimap (the workspace numbers show).
    let card_hover = signal(false);
    let press = signal(None::<Press>);
    // A drag ends if the sidebar starts collapsing.
    effect(move || {
        if progress() > 0.0 && drag.with_untracked(|d| d.as_ref().is_some_and(|d| !d.settling)) {
            drag.set(None);
            press.set(None);
        }
    });
    let drop_at = move || {
        drag.with(|d| {
            let d = d.as_ref().filter(|d| !d.settling)?;
            let (r, s) = d.dest?;
            list.with(|rows| Some(slot_origin(r, rows.get(r)?.start, s)))
        })
    };

    // Unclipped: the workspace numbers sit in the gutter left of the card.
    card_unclipped()
        .h(move || px(if available() { height() } else { 58.0 }))
        // Expanded: absolute rows, so a drag can move icons between them.
        .child(
            view()
                .absolute()
                .inset_0()
                .hide_if(move || collapsed() || !available())
                .on_mouse_enter(move |_: &MouseEvent| card_hover.set(true))
                .on_mouse_leave(move |_: &MouseEvent| {
                    hovered.set(None);
                    card_hover.set(false);
                })
                .opacity(move || 1.0 - ramp(collapse_width(progress()), 0.0, 0.4))
                .child(each(
                    move || list.get().into_iter().enumerate().map(|(i, r)| (i, r)).collect::<Vec<_>>(),
                    |(_, r): &(usize, Row)| r.ws.index,
                    move |item, _| {
                        let row = computed(move || item.get().1);
                        let pos = computed(move || item.get().0);
                        expanded_row(row, pos, list, drag, press, hovered, card_hover, focused_window, cx)
                    },
                ))
                // Filler rows up to `min_rows`: three quiet dots each, so the card keeps its size.
                .child(each(
                    move || (list.with(|l| l.len())..min_rows()).collect::<Vec<_>>(),
                    |r: &usize| *r,
                    |r, _| {
                        let mut slots = view()
                            .absolute()
                            .left(px(PAD))
                            .top(move || px(PAD + r.get() as f32 * ROW_PITCH))
                            .flex_row()
                            .gap(px(GAP))
                            .pointer_events(PointerEvents::None);
                        for _ in 0..COLUMNS {
                            slots = slots.child(
                                view()
                                    .w(px(CONTROL))
                                    .h(px(CONTROL))
                                    .items_center()
                                    .justify_center()
                                    .child(view().w(px(4.0)).h(px(4.0)).rounded(px(2.0)).bg(tok(|t| fade(t.card_text, 0.3)))),
                            );
                        }
                        slots
                    },
                ))
                // Pond: a tinted circle (glass) or a dashed one (solid) where it'll land.
                .child(
                    view()
                        .absolute()
                        .left(move || px(drop_at().map(|p| p.0).unwrap_or(0.0)))
                        .top(move || px(drop_at().map(|p| p.1).unwrap_or(0.0)))
                        .w(px(CONTROL))
                        .h(px(CONTROL))
                        .rounded(move || px(CONTROL / 2.0 * theme().control_roundness.max(0.2)))
                        .bg(tok(|t| t.el.drop_fill))
                        .border_1()
                        .border_dashed()
                        .border_color(tok(|t| t.el.drop_stroke))
                        .pointer_events(PointerEvents::None)
                        .hide_if(move || drop_at().is_none()),
                )
                // The lifted icon, under the pointer.
                .child(when(
                    move || drag.with(|d| d.is_some()),
                    move || {
                        let d = move || drag.get();
                        let key = d().map(|d| d.icon_key).unwrap_or_default();
                        view()
                            .absolute()
                            .left(move || px(d().map(|d| d.x).unwrap_or(0.0) - CONTROL / 2.0))
                            .top(move || px(d().map(|d| d.y).unwrap_or(0.0) - CONTROL / 2.0))
                            .pointer_events(PointerEvents::None)
                            .child(
                                icon_tile(key, || false, move || mix(theme().card_text, if theme().light { Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } } else { Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 } }, 0.67))
                                    .shadow_lg(),
                            )
                    },
                )),
        )
        // Collapsed: numbered rows.
        .child(
            view()
                .p(px(8.0))
                .gap(px(C_PITCH - C_CONTROL))
                .hide_if(move || !collapsed() || !available())
                .child(each(move || list.get(), |r: &Row| r.ws.index, move |r, _| collapsed_row(r, cx))),
        )
        .child(
            label(move || SharedString::from(format!("{} isn't running", state.get().map(|s| s.manager_name).filter(|n| !n.is_empty()).unwrap_or_else(|| "The window manager".into()))))
                .p(px(PAD))
                .text_size(px(12.0))
                .text_color(tok(|t| fade(t.card_text, 0.55)))
                .hide_if(move || available() || progress() >= 0.56),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(hwnd: isize) -> WindowView {
        WindowView { hwnd, title: String::new(), app: String::new(), icon_key: String::new(), floating: false }
    }

    #[test]
    fn opens_a_gap_where_it_lands() {
        let d = Drag { hwnd: 1, icon_key: String::new(), from_row: 0, from_slot: 0, x: 0.0, y: 0.0, dest: Some((1, 1)), settling: false };
        // Row 0 closes the hole left by slot 0.
        assert_eq!(shown(Some(&d), 0, 1), 0);
        // Row 1 shifts slots from 1 on to make room.
        assert_eq!((shown(Some(&d), 1, 0), shown(Some(&d), 1, 1)), (0, 2));
    }

    #[test]
    fn carousel_keeps_its_place_and_follows_focus() {
        let carousel = Carousel::default();
        let mut ws = WorkspaceView { index: 0, name: None, windows: (1..=5).map(win).collect(), active_window: Some(1), kept: false };
        assert_eq!(window_start(&carousel, &ws), 0);
        // Focus past the third: it scrolls just far enough.
        ws.active_window = Some(4);
        assert_eq!(window_start(&carousel, &ws), 1);
        // Focus back within view: it stays.
        ws.active_window = Some(3);
        assert_eq!(window_start(&carousel, &ws), 1);
        // A window closing before the first in view: it follows that window.
        ws.windows.retain(|w| w.hwnd != 1);
        assert_eq!(window_start(&carousel, &ws), 0);
        // Fewer windows than columns: from the start.
        ws.windows.truncate(2);
        assert_eq!(window_start(&carousel, &ws), 0);
    }

    #[test]
    fn adds_the_first_unused_workspace_as_the_spare_row() {
        let ws = |index, n: isize| WorkspaceView { index, name: None, windows: (0..n).map(|h| win(index as isize * 10 + h)).collect(), active_window: None, kept: false };
        let monitor = crate::services::wm::MonitorView { device: "D".into(), active: 0, workspaces: vec![ws(0, 1), ws(1, 0), ws(2, 2), ws(3, 0)] };
        let state = WorkspacesState { available: true, monitors: vec![monitor], ..Default::default() };
        let carousel = Carousel::default();
        let indexes = |spare| rows(&state, Some("D"), &carousel, spare).iter().map(|r| (r.ws.index, r.creation)).collect::<Vec<_>>();
        assert_eq!(indexes(false), vec![(0, false), (2, false)]);
        // The first unused one (1, between the used ones), in workspace order.
        assert_eq!(indexes(true), vec![(0, false), (1, true), (2, false)]);
    }

    #[test]
    fn finds_the_slot_under_the_pointer() {
        let ws = |index, n: isize| WorkspaceView { index, name: None, windows: (0..n).map(|h| win(index as isize * 10 + h)).collect(), active_window: None, kept: false };
        let rows = vec![Row { ws: ws(0, 2), device: "D".into(), active: true, start: 0, creation: false }, Row { ws: ws(1, 1), device: "D".into(), active: false, start: 0, creation: false }];
        // Over row 2's second slot (past its one window: clamped to the end).
        assert_eq!(destination(&rows, 0, PAD + PITCH * 2.0, PAD + ROW_PITCH + 20.0, CARD_EXPANDED), Some((1, 1)));
        assert_eq!(destination(&rows, 0, PAD + 5.0, PAD + 5.0, CARD_EXPANDED), Some((0, 0)));
        assert_eq!(destination(&rows, 0, PAD, PAD + 5.0 * ROW_PITCH, CARD_EXPANDED), None);
    }
}
