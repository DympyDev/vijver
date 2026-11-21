//! Pond's feedback indicators (BottomControls' keyboard volume, BrightnessFeedback,
//! KeyboardFeedback): a short-lived card when volume, display brightness or the
//! keyboard layout changes.
//!
//! - Expanded sidebar (no fullscreen app): shown inline by the sidebar itself (the
//!   Sound slider reveals in the bottom controls; brightness above them; layouts at the
//!   end of the top stack).
//! - Collapsed sidebar or fullscreen app: this click-through, never-activated `osd`
//!   window. Volume sits beside the collapsed controls; the others (and everything
//!   over a fullscreen app) centre at the bottom of the monitor, as in Pond.
//!
//! Publishes `feedback` = { kind, monitor, inline, revision }; kind is null when idle.
//! Windows' own volume/brightness flyout still appears too (it can't be suppressed
//! cleanly).

use super::floating;
use crate::{config, state};
use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "osd";
/// Pond: dismissTimer 1200 ms.
const VISIBLE_MS: u64 = 1200;
/// Pond: sidebarCardExpandedWidth.
const WIDTH: f64 = 156.0;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackState {
    /// "volume" | "brightness" | "keyboard", or None when nothing is showing.
    pub kind: Option<&'static str>,
    /// Sidebar label of the monitor it's on.
    pub monitor: Option<String>,
    /// Drawn inside the expanded sidebar rather than the OSD window.
    pub inline: bool,
    pub revision: u64,
}

static STATE: Mutex<FeedbackState> =
    Mutex::new(FeedbackState { kind: None, monitor: None, inline: false, revision: 0 });

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    state::publish(app, "feedback", &FeedbackState::default());
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("windows/osd/index.html".into()))
        .title("Vijver feedback")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        .inner_size(WIDTH, 36.0)
        .build()?;
    floating::prepare(&w, false);
    floating::memory_low(&w, true);
    let _ = w.set_ignore_cursor_events(true);
    Ok(())
}

/// Card height (logical px) for a kind; the keyboard card lists every layout.
fn height(kind: &str, layouts: usize) -> f64 {
    match kind {
        "keyboard" => 20.0 + 28.0 * layouts.max(1) as f64,
        _ => 36.0,
    }
}

/// Flash the indicator for `kind` on the focused monitor.
pub fn show(app: &AppHandle, kind: &'static str, layouts: usize) {
    if !config::current(app).feedback.enabled {
        return;
    }
    // The open Sound panel already shows the volume (Pond hides it then too).
    if kind == "volume" && super::popup::is_open(app, "audio") {
        return;
    }
    let Some((sidebar, fullscreen)) = super::focused_sidebar(app) else { return };
    let expanded = super::is_expanded(app);
    let inline = expanded && !fullscreen;
    let next = {
        let mut s = STATE.lock().unwrap();
        s.kind = Some(kind);
        s.monitor = Some(sidebar.label().to_string());
        s.inline = inline;
        s.revision += 1;
        s.clone()
    };
    state::publish(app, "feedback", &next);

    if let Some(window) = app.get_webview_window(LABEL) {
        if inline {
            let _ = window.hide();
            floating::memory_low(&window, true);
        } else if let Some((monitor, scale)) = super::monitor_of(&sidebar) {
            let h = height(kind, layouts);
            let (mw, mh) = ((monitor.right - monitor.left) as f64 / scale, (monitor.bottom - monitor.top) as f64 / scale);
            let (x, y) = if kind == "volume" && !fullscreen {
                // Pond: beside the collapsed controls, bottom edge 96 px above the screen's.
                (super::OUTER_MARGIN + super::CARD_COLLAPSED + 4.0, mh - 96.0 - h)
            } else {
                // Pond: centred on the area right of the collapsed sidebar, 40 px up.
                ((mw + super::OUTER_MARGIN + super::CARD_COLLAPSED - WIDTH) / 2.0, mh - 40.0 - h)
            };
            let _ = window.set_size(LogicalSize::new(WIDTH, h));
            let _ = window.set_position(PhysicalPosition::new(
                monitor.left + (x * scale).round() as i32,
                monitor.top + (y * scale).round() as i32,
            ));
            if !window.is_visible().unwrap_or(false) {
                floating::show_inactive(&window);
            }
        }
    }

    let app = app.clone();
    let revision = next.revision;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(VISIBLE_MS));
        let idle = {
            let mut s = STATE.lock().unwrap();
            if s.revision != revision {
                return;
            }
            s.kind = None;
            s.clone()
        };
        state::publish(&app, "feedback", &idle);
        if let Some(w) = app.get_webview_window(LABEL) {
            let _ = w.hide();
            floating::memory_low(&w, true);
        }
    });
}
