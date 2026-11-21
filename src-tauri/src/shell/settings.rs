//! Pond's settings/Window.qml: a full-monitor overlay with the category cards
//! (Appearance, Bluetooth, System, Information), the session buttons and the power
//! mode selector; pages open as a centred modal.
//!
//! Opened rarely, so unlike the popup and launcher the window is created on open and
//! destroyed on close (one WebView2 renderer less while it isn't showing).
//! Publishes `settings` = { open, page, monitor, revision }.

use super::floating;
use crate::state;
use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const LABEL: &str = "settings";

#[derive(Serialize, Clone, Default)]
pub struct SettingsState {
    pub open: bool,
    /// Page to show first ("" = the category cards).
    pub page: String,
    pub monitor: Option<String>,
    pub revision: u64,
}

static STATE: Mutex<SettingsState> = Mutex::new(SettingsState { open: false, page: String::new(), monitor: None, revision: 0 });
/// Focus goes back here on close.
static PREVIOUS: Mutex<isize> = Mutex::new(0);

pub fn init(app: &AppHandle) {
    state::publish(app, "settings", &SettingsState::default());
}

fn publish(app: &AppHandle, f: impl FnOnce(&mut SettingsState)) {
    let s = {
        let mut s = STATE.lock().unwrap();
        f(&mut s);
        s.revision += 1;
        s.clone()
    };
    state::publish(app, "settings", &s);
}

pub fn open(app: &AppHandle, sidebar: &WebviewWindow, page: &str) -> Result<(), String> {
    super::popup::close(app);
    let Some((monitor, scale)) = super::monitor_of(sidebar) else { return Err("no monitor".into()) };
    let fg = floating::foreground_hwnd();
    publish(app, |s| {
        s.open = true;
        s.page = page.to_string();
        s.monitor = Some(sidebar.label().to_string());
    });
    if let Some(w) = app.get_webview_window(LABEL) {
        // Already open (maybe on another monitor): move it and bring it forward.
        let _ = w.set_position(tauri::PhysicalPosition::new(monitor.left, monitor.top));
        let _ = w.set_size(tauri::PhysicalSize::new((monitor.right - monitor.left) as u32, (monitor.bottom - monitor.top) as u32));
        let _ = w.set_focus();
        return Ok(());
    }
    *PREVIOUS.lock().unwrap() = fg;
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("windows/settings/index.html".into()))
        .title("Vijver settings")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .position(monitor.left as f64 / scale, monitor.top as f64 / scale)
        .inner_size((monitor.right - monitor.left) as f64 / scale, (monitor.bottom - monitor.top) as f64 / scale)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    // Pin the tool-window style before the window is ever visible, or LeopardWM tiles it.
    // On the main thread: Windows only installs a subclass from the window's own thread.
    let (tx, rx) = std::sync::mpsc::channel();
    let pinned = w.clone();
    app.run_on_main_thread(move || {
        floating::overlay(&pinned);
        let _ = tx.send(());
    })
    .map_err(|e| e.to_string())?;
    let _ = rx.recv_timeout(Duration::from_secs(2));
    w.show().map_err(|e| e.to_string())?;
    log::info!("settings: opened");
    if let Some(h) = floating::hwnd(&w) {
        crate::services::win::foreground(h.0 as isize);
    }
    Ok(())
}

pub fn close(app: &AppHandle) {
    if !STATE.lock().unwrap().open {
        return;
    }
    publish(app, |s| s.open = false);
    log::info!("settings: closing");
    // Let the page play its 180 ms fade before the window goes.
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(190));
        if STATE.lock().unwrap().open {
            return; // reopened meanwhile
        }
        if let Some(w) = app.get_webview_window(LABEL) {
            let focused = w.is_focused().unwrap_or(false);
            if let Err(e) = w.destroy() {
                log::warn!("settings: destroy failed: {e}");
            }
            let previous = std::mem::take(&mut *PREVIOUS.lock().unwrap());
            if focused && previous != 0 && crate::services::win::is_window(previous) {
                crate::services::win::foreground(previous);
            }
        }
    });
}

pub fn toggle(app: &AppHandle, sidebar: &WebviewWindow) -> Result<(), String> {
    let open_here = {
        let s = STATE.lock().unwrap();
        s.open && s.monitor.as_deref() == Some(sidebar.label())
    };
    if open_here {
        close(app);
        Ok(())
    } else {
        open(app, sidebar, "")
    }
}

/// The sidebar's Settings button. Async on purpose: a sync command runs on the main
/// thread, and building a webview there deadlocks WebView2 on Windows.
#[tauri::command]
pub async fn settings_toggle(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    toggle(&app, &window)
}

/// For callers on the main thread (IPC): open or toggle on a worker instead.
pub fn spawn_open(app: &AppHandle, sidebar: WebviewWindow, page: Option<String>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = match page {
            Some(p) => open(&app, &sidebar, &p),
            None => toggle(&app, &sidebar),
        };
        if let Err(e) = result {
            log::warn!("settings: {e}");
        }
    });
}

#[tauri::command]
pub fn settings_close(app: AppHandle) {
    close(&app);
}

/// Pond's session buttons: close the overlay first, then act.
#[tauri::command]
pub fn settings_session(app: AppHandle, action: String) -> Result<(), String> {
    if !matches!(action.as_str(), "lock" | "sleep" | "restart" | "shutdown") {
        return Err(format!("unknown action {action}"));
    }
    close(&app);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        if let Err(e) = crate::services::apps::system_action(action) {
            log::warn!("session action: {e}");
        }
    });
    Ok(())
}

/// Close the overlay and open the Bluetooth panel on the same sidebar (Pond's
/// Settings.State.openBluetooth).
#[tauri::command]
pub fn settings_bluetooth(app: AppHandle) -> Result<(), String> {
    let monitor = STATE.lock().unwrap().monitor.clone();
    close(&app);
    let sidebar = monitor.and_then(|m| app.get_webview_window(&m)).ok_or("no sidebar")?;
    super::popup::toggle(&app, &sidebar, "bluetooth", None)
}
