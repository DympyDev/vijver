//! Pond's settings/Window.qml: a full-monitor overlay with the category cards
//! (Appearance, Bluetooth, System, Information), the session buttons and the power
//! mode selector; pages open as a centred modal.
//!
//! The window is built hidden at startup and kept warm (WebView2 trims it while
//! hidden), so opening only moves it onto the right monitor and shows it: no wait for
//! a cold webview between the blur and the cards.
//! Publishes `settings` = { open, page, monitor, revision }.

use super::floating;
use crate::state;
use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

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

/// Runs during setup on the main thread, so the style pin can install its subclass.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    state::publish(app, "settings", &SettingsState::default());
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("windows/settings/index.html".into()))
        .title("Vijver settings")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .visible(false)
        .inner_size(800.0, 600.0)
        .build()?;
    // Pinned before it's ever visible, or LeopardWM tiles it.
    floating::overlay(&w);
    floating::memory_low(&w, true);
    Ok(())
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
    let Some((monitor, _)) = super::monitor_of(sidebar) else { return Err("no monitor".into()) };
    let w = app.get_webview_window(LABEL).ok_or("settings window missing")?;
    let fg = floating::foreground_hwnd();
    if floating::hwnd(&w).map(|h| h.0 as isize) != Some(fg) {
        *PREVIOUS.lock().unwrap() = fg;
    }
    publish(app, |s| {
        s.open = true;
        s.page = page.to_string();
        s.monitor = Some(sidebar.label().to_string());
    });
    let _ = w.set_position(PhysicalPosition::new(monitor.left, monitor.top));
    let _ = w.set_size(PhysicalSize::new((monitor.right - monitor.left) as u32, (monitor.bottom - monitor.top) as u32));
    floating::memory_low(&w, false);
    w.show().map_err(|e| e.to_string())?;
    if let Some(h) = floating::hwnd(&w) {
        crate::services::win::foreground(h.0 as isize);
    }
    Ok(())
}

/// Switch the open Settings to a page.
pub fn show_page(app: &AppHandle, page: &str) {
    if !STATE.lock().unwrap().open {
        return;
    }
    publish(app, |s| s.page = page.to_string());
}

pub fn close(app: &AppHandle) {
    if !STATE.lock().unwrap().open {
        return;
    }
    publish(app, |s| s.open = false);
    // Let the page play its 180 ms fade before the window hides.
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(190));
        if STATE.lock().unwrap().open {
            return; // reopened meanwhile
        }
        // Hand focus back from the window's own (main) thread while it still holds
        // the foreground, then hide. From this timer thread Windows refuses the switch
        // and win::foreground would fall back to an Alt tap, which opens the app's menu.
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(w) = handle.get_webview_window(LABEL) else { return };
            let focused = w.is_focused().unwrap_or(false);
            let previous = std::mem::take(&mut *PREVIOUS.lock().unwrap());
            if focused && previous != 0 && crate::services::win::is_window(previous) {
                crate::services::win::foreground(previous);
            }
            let _ = w.hide();
            floating::memory_low(&w, true);
        });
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

/// Open Settings at a page (e.g. "sidebar") from a sidebar card. Async for the same
/// reason as settings_toggle.
#[tauri::command]
pub async fn settings_open_page(app: AppHandle, window: WebviewWindow, page: String) -> Result<(), String> {
    open(&app, &window, &page)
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
