//! Pond's minimap/Map.qml for LeopardWM: one row per workspace in use on this
//! sidebar's screen, each with up to three window icons (the carousel keeps the
//! last-focused window in view); collapsed, numbered rows. Clicks focus the
//! workspace or the window. (Drag-and-drop between workspaces isn't ported yet.)

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use super::SidebarCx;
use crate::hub;
use crate::services::{icons, leopard};
use crate::services::leopard::{WindowView, WorkspaceView, WorkspacesState};
use crate::ui::*;
use nsh_core::prelude::*;

const CONTROL: f32 = 40.0;
const GAP: f32 = 8.0;
const ROW_GAP: f32 = 10.0;
const PAD: f32 = 10.0;
const COLUMNS: usize = 3;
const C_CONTROL: f32 = 32.0;
const C_PITCH: f32 = 40.0;

thread_local! {
    static ICONS: RefCell<Option<Signal<HashMap<String, String>>>> = const { RefCell::new(None) };
    static ASKED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// The PNG data URL of an app icon, loaded once per key off the engine thread.
fn app_icon(key: &str) -> Option<String> {
    // App-wide: made under no owner, so no row or window that asks first takes it along when it goes.
    let map = ICONS.with(|c| *c.borrow_mut().get_or_insert_with(|| Owner::detached().run(|| signal(HashMap::new()))));
    if let Some(url) = map.get().get(key) {
        return Some(url.clone());
    }
    if ASKED.with(|a| a.borrow_mut().insert(key.to_string())) {
        let key = key.to_string();
        Owner::detached().run(|| spawn(async move {
            let k = key.clone();
            if let Ok(Some(url)) = background(async move { icons::app_icon(k) }).await {
                map.update(|m| {
                    m.insert(key, url);
                });
            }
        }));
    }
    None
}

#[derive(Clone, PartialEq)]
struct Row {
    ws: WorkspaceView,
    active: bool,
}

fn rows(state: &WorkspacesState, monitor: Option<&str>) -> Vec<Row> {
    let Some(m) = state.monitors.iter().find(|m| Some(m.device.as_str()) == monitor).or(state.monitors.first()) else {
        return Vec::new();
    };
    m.workspaces
        .iter()
        .filter(|w| !w.windows.is_empty() || w.name.is_some() || w.index == m.active)
        .map(|w| Row { ws: w.clone(), active: w.index == m.active })
        .collect()
}

/// The three windows the carousel shows: starting so the last-focused one is visible.
fn visible(ws: &WorkspaceView) -> Vec<WindowView> {
    let tiled: Vec<_> = ws.windows.iter().filter(|w| !w.floating).cloned().collect();
    let active = ws.active_window.and_then(|a| tiled.iter().position(|w| w.hwnd == a)).unwrap_or(0);
    let start = active.saturating_sub(COLUMNS - 1).min(tiled.len().saturating_sub(COLUMNS));
    tiled.into_iter().skip(start).take(COLUMNS).collect()
}

fn focus_workspace(index: usize) {
    background(async move {
        if let Err(e) = leopard::wm_focus_workspace(index) {
            log::warn!("workspace {index}: {e}");
        }
    });
}

fn focus_window(hwnd: isize) {
    background(async move {
        if let Err(e) = leopard::wm_focus_window(hwnd).await {
            log::warn!("window {hwnd}: {e}");
        }
    });
}

fn window_icon(w: WindowView, focused: impl Fn() -> bool + 'static) -> impl IntoElement {
    let key = w.icon_key.clone();
    let hwnd = w.hwnd;
    view()
        .w(px(CONTROL))
        .h(px(CONTROL))
        .items_center()
        .justify_center()
        .rounded(move || px(CONTROL / 2.0 * theme().control_roundness.max(0.2)))
        .bg(tok(|t| t.card_control))
        .border_2()
        .border_color(move || if focused() { theme().accent } else { Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 } })
        .transition_colors()
        .hover(|s| s.bg(tok(|t| t.card_control_hover)))
        .on_press(move || focus_window(hwnd))
        .child({
            let k2 = key.clone();
            when(move || app_icon(&k2).is_some(), move || image(SharedString::from(app_icon(&key).unwrap_or_default())).w(px(24.0)).h(px(24.0)))
        })
}

fn row_view(row: ReadSignal<Row>, state: ReadSignal<Option<WorkspacesState>>) -> impl IntoElement {
    let focused_window = move || state.get().and_then(|s| s.focused_window);
    let index = move || row.get().ws.index;
    let expanded = view()
        .flex_row()
        .gap(px(GAP))
        .hide_if(move || progress() >= 0.56)
        .opacity(move || 1.0 - ramp(collapse_width(progress()), 0.0, 0.4))
        .child(each(
            move || visible(&row.get().ws),
            |w: &WindowView| w.hwnd,
            move |w, _| {
                let hwnd = w.get_untracked().hwnd;
                window_icon(w.get_untracked(), move || focused_window() == Some(hwnd))
            },
        ))
        .child(
            // An empty workspace: a quiet tile that switches to it.
            view()
                .w(px(CONTROL))
                .h(px(CONTROL))
                .rounded(move || px(CONTROL / 2.0 * theme().control_roundness.max(0.2)))
                .border_1()
                .border_color(tok(|t| fade(t.card_text, 0.15)))
                .hide_if(move || !row.get().ws.windows.is_empty())
                .on_press(move || focus_workspace(index())),
        );
    let collapsed = view()
        .w(px(C_CONTROL))
        .h(px(C_CONTROL))
        .items_center()
        .justify_center()
        .rounded(move || px(C_CONTROL / 2.0 * theme().control_roundness.max(0.2)))
        .bg(move || if row.get().active { theme().card_control_selected } else { theme().card_control })
        .hide_if(move || progress() < 0.56)
        .on_press(move || focus_workspace(index()))
        .child(label(move || SharedString::from(row.get().ws.index.to_string())).text_size(px(13.0)).tabular_nums());

    view()
        .flex_row()
        .items_center()
        .rounded(px(10.0))
        .child(expanded)
        .child(collapsed)
        .on_press(move || focus_workspace(index()))
}

pub fn workspaces(cx: SidebarCx) -> impl IntoElement {
    let state = hub::subscribe::<WorkspacesState>("workspaces");
    let available = move || state.get().is_some_and(|s| s.available);
    let list = move || state.get().map(|s| rows(&s, cx.monitor.get().as_deref())).unwrap_or_default();
    let hp = move || collapse_height(progress());
    let height = move || {
        let n = list().len().max(1) as f32;
        let expanded = PAD * 2.0 + n * CONTROL + (n - 1.0) * ROW_GAP;
        let collapsed = 8.0 + n * C_PITCH;
        lerp(expanded, collapsed, hp())
    };

    card()
        .h(move || px(if available() { height() } else { 58.0 }))
        .p(move || px(lerp(PAD, 8.0, collapse_width(progress()))))
        .gap(move || px(lerp(ROW_GAP, C_PITCH - C_CONTROL, hp())))
        .child(each(list, |r: &Row| r.ws.index, move |r, _| row_view(r, state)))
        .child(
            label("LeopardWM isn't running")
                .text_size(px(12.0))
                .text_color(tok(|t| fade(t.card_text, 0.55)))
                .hide_if(move || available() || progress() >= 0.56),
        )
}
