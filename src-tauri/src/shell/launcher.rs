//! The launcher window (Pond: Vicinae on Mod+Space; here Alt+Space by default).
//!
//! Created hidden at startup and kept warm so it opens instantly. Shown centred
//! horizontally on the monitor with the focused window, a little above the middle (like
//! Vicinae/Raycast), focused so typing goes straight in. Hides on Escape / focus loss and
//! gives focus back to whatever had it, unless an app was just launched.
//! Publishes `launcher` = { open, revision } (revision bumps on every open so the page
//! can reset its query).

use super::floating::{self, hwnd};
use crate::{config, services::win, state};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};

const LABEL: &str = "launcher";
pub const WIDTH: f64 = 750.0;
pub const HEIGHT: f64 = 474.0;

#[derive(Serialize, Clone, Default)]
struct LauncherState {
    open: bool,
    revision: u32,
}

static STATE: Mutex<(LauncherState, isize, Option<String>)> =
    Mutex::new((LauncherState { open: false, revision: 0 }, 0, None));

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("windows/launcher/index.html".into()))
        .title("Vijver launcher")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        .inner_size(WIDTH, HEIGHT)
        .build()?;
    floating::prepare(&w, true);
    floating::memory_low(&w, true);
    state::publish(app, "launcher", &LauncherState::default());
    register_hotkey(app);
    Ok(())
}

/// (Re-)register the configured hotkey. Called at startup and when config.toml changes.
pub fn register_hotkey(app: &AppHandle) {
    let wanted = config::current(app).launcher.hotkey;
    let mut st = STATE.lock().unwrap();
    if st.2.as_deref() == Some(wanted.as_str()) {
        return;
    }
    let gs = app.global_shortcut();
    if let Some(old) = st.2.take() {
        let _ = gs.unregister(old.as_str());
    }
    match wanted.parse::<Shortcut>() {
        Ok(shortcut) => match gs.register(shortcut) {
            Ok(()) => {
                log::info!("launcher hotkey: {wanted}");
                st.2 = Some(wanted);
            }
            Err(e) => log::warn!("launcher hotkey {wanted} unavailable (taken by another app?): {e}"),
        },
        Err(e) => log::warn!("launcher hotkey {wanted:?} invalid: {e}"),
    }
}

/// Global-shortcut plugin handler.
pub fn on_shortcut(app: &AppHandle, state: ShortcutState) {
    if state == ShortcutState::Pressed {
        toggle(app);
    }
}

pub fn toggle(app: &AppHandle) {
    if STATE.lock().unwrap().0.open {
        hide(app, true);
    } else {
        show(app);
    }
}

pub fn show(app: &AppHandle) {
    let Some(w) = window(app) else { return };
    let fg = floating::foreground_hwnd();
    let own = hwnd(&w).map(|h| h.0 as isize);
    // Centre on the monitor of the window the user is working in.
    let (x, y) = unsafe {
        let mon = MonitorFromWindow(win::hwnd(fg), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut info);
        let r = info.rcWork;
        let size = w.outer_size().unwrap_or_default();
        let x = r.left + ((r.right - r.left) - size.width as i32) / 2;
        let y = r.top + ((r.bottom - r.top) - size.height as i32) * 2 / 5;
        (x, y)
    };
    {
        let mut st = STATE.lock().unwrap();
        st.0.open = true;
        st.0.revision += 1;
        if Some(fg) != own {
            st.1 = fg;
        }
        state::publish(app, "launcher", &st.0);
    }
    let _ = w.set_position(PhysicalPosition::new(x, y));
    floating::memory_low(&w, false);
    let _ = w.show();
    if let Some(h) = own {
        win::foreground(h);
    }
}

/// `restore_focus`: false after launching something (the new app should keep focus).
pub fn hide(app: &AppHandle, restore_focus: bool) {
    let Some(w) = window(app) else { return };
    let previous = {
        let mut st = STATE.lock().unwrap();
        if !st.0.open {
            return;
        }
        st.0.open = false;
        state::publish(app, "launcher", &st.0);
        std::mem::take(&mut st.1)
    };
    // Focus back first, while the launcher still holds it, then hide.
    let focused = w.is_focused().unwrap_or(false);
    if restore_focus && focused && previous != 0 && win::is_window(previous) {
        win::foreground(previous);
    }
    let _ = w.hide();
    floating::memory_low(&w, true);
}

#[tauri::command]
pub fn launcher_hide(app: AppHandle, restore_focus: Option<bool>) {
    hide(&app, restore_focus.unwrap_or(true));
}

#[tauri::command]
pub fn launcher_show(app: AppHandle) {
    show(&app);
}
