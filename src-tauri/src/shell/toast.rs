//! Pond's notifications/ToastWindow.qml: the arrival surface beside the *collapsed*
//! sidebar (the expanded one previews new notifications inline in its card).
//!
//! One shared window, never activated, 10 px right of the collapsed card at the top of
//! the monitor the notification arrived on. Shown while there's a transient
//! notification for a collapsed sidebar without a fullscreen app or the notification
//! center open; the page reports its card height (`toast_resize`).

use super::floating;
use crate::services::notifications;
use std::sync::Mutex;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "toast";
/// Pond Notifications.Style: 280 wide; a card is 76–108 tall.
const WIDTH: f64 = 280.0;
static HEIGHT: Mutex<f64> = Mutex::new(76.0);

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("windows/toast/index.html".into()))
        .title("Vijver notification")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        .inner_size(WIDTH, 76.0)
        .build()?;
    floating::prepare(&w, false);
    floating::memory_low(&w, true);
    Ok(())
}

/// Show, move or hide the toast to match the current state. Cheap; call after anything
/// that affects it (notification arrived/expired, sidebar toggled, popup opened).
pub fn sync(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    let target = notifications::transient(app)
        .filter(|_| !super::is_expanded(app) && !super::popup::is_open(app, "notifications"))
        .and_then(|(_, monitor)| super::sidebar_by_label(app, &monitor))
        .filter(|(_, fullscreen)| !fullscreen);
    let Some((sidebar, _)) = target else {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
            floating::memory_low(&window, true);
        }
        return;
    };
    let Some((monitor, scale)) = super::monitor_of(&sidebar) else { return };
    let height = *HEIGHT.lock().unwrap();
    let _ = window.set_size(LogicalSize::new(WIDTH, height));
    // Pond: x = outer margin + collapsed card + 10, y = 10.
    let x = monitor.left + ((super::OUTER_MARGIN + super::CARD_COLLAPSED + 10.0) * scale).round() as i32;
    let y = monitor.top + (10.0 * scale).round() as i32;
    let _ = window.set_position(PhysicalPosition::new(x, y));
    if !window.is_visible().unwrap_or(false) {
        floating::show_inactive(&window);
    }
}

/// The toast page reports its card height (logical px).
#[tauri::command]
pub fn toast_resize(app: AppHandle, height: f64) {
    let height = height.clamp(40.0, 200.0);
    let changed = {
        let mut h = HEIGHT.lock().unwrap();
        let changed = (*h - height).abs() > 0.5;
        *h = height;
        changed
    };
    if changed {
        if let Some(w) = app.get_webview_window(LABEL) {
            let _ = w.set_size(LogicalSize::new(WIDTH, height));
        }
    }
}
