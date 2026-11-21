//! Popups next to the sidebar (Pond's Calendar.Window / Battery.Window / panels).
//!
//! One shared, activatable window (`popup`) that moves to whichever sidebar asked for it.
//! It takes focus when shown (so it gets keys) and closes when it loses focus, which
//! replaces Pond's PanelDismissWindow. Translucent themes get real DWM acrylic behind
//! the page; corners use DWM rounding (8 px) so the blur is clipped with antialiasing.
//! Publishes `popup` = { name, monitor }.

use crate::services::win;
use crate::state;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, STYLESTRUCT, WM_STYLECHANGING, WS_EX_APPWINDOW,
    WS_EX_TOOLWINDOW,
};

const LABEL: &str = "popup";
const SUBCLASS_ID: usize = 0x7669_6a70;

#[derive(Serialize, Clone, Default, PartialEq)]
pub struct PopupState {
    pub name: Option<String>,
    pub monitor: Option<String>,
}

pub struct Popup(pub Mutex<PopupState>);

/// Where the open popup is anchored (physical px), so resizes keep it in place.
#[derive(Clone, Copy, Default)]
struct Placement {
    x: i32,
    top: i32,
    bottom: i32,
    from_bottom: bool,
}
static PLACEMENT: Mutex<Placement> = Mutex::new(Placement { x: 0, top: 0, bottom: 0, from_bottom: false });
/// The window that had focus before the popup opened; it gets focus back on close
/// (otherwise Windows may activate the topmost sidebar instead).
static PREVIOUS: Mutex<isize> = Mutex::new(0);
/// Last measured size per popup (logical px), so reopening doesn't jump.
static SIZES: Mutex<Vec<(String, f64, f64)>> = Mutex::new(Vec::new());

/// Pond: calendar/battery hang from the top of the sidebar; the control panels (Wi-Fi,
/// Sound, Bluetooth) sit on its bottom edge, beside the bottom controls.
fn anchored_bottom(name: &str) -> bool {
    matches!(name, "wifi" | "audio" | "bluetooth")
}

fn place(window: &WebviewWindow) -> tauri::Result<()> {
    let p = *PLACEMENT.lock().unwrap();
    let size = window.outer_size()?;
    let y = if p.from_bottom { p.bottom - size.height as i32 } else { p.top };
    window.set_position(PhysicalPosition::new(p.x, y))
}

fn hwnd(w: &WebviewWindow) -> Option<HWND> {
    w.hwnd().ok().map(|h| HWND(h.0 as *mut _))
}

fn pinned(ex: u32) -> u32 {
    (ex | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0
}

unsafe extern "system" fn subclass_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if msg == WM_STYLECHANGING && wp.0 as i32 == GWL_EXSTYLE.0 {
            let s = &mut *(lp.0 as *mut STYLESTRUCT);
            s.styleNew = pinned(s.styleNew);
        }
        DefSubclassProc(h, msg, wp, lp)
    }
}

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    app.manage(Popup(Mutex::new(PopupState::default())));
    state::publish(app, "popup", &PopupState::default());
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("windows/popup/index.html".into()))
        .title("Vijver")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        .inner_size(264.0, 312.0)
        .build()?;
    if let Some(h) = hwnd(&window) {
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            SetWindowLongPtrW(h, GWL_EXSTYLE, pinned(ex) as isize);
            let _ = SetWindowSubclass(h, Some(subclass_proc), SUBCLASS_ID, 0);
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let none: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE: the page draws its own border
            let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
        }
    }
    if let Err(e) = window_vibrancy::apply_acrylic(&window, None) {
        log::warn!("popup acrylic unavailable: {e}");
    }
    Ok(())
}

fn popup(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

fn set_state(app: &AppHandle, next: PopupState) {
    *app.state::<Popup>().0.lock().unwrap() = next.clone();
    state::publish(app, "popup", &next);
}

pub fn close(app: &AppHandle) {
    if app.state::<Popup>().0.lock().unwrap().name.is_none() {
        return;
    }
    // Through tao, not ShowWindow: tao tracks visibility, and a window hidden behind its
    // back makes the next show() a no-op (it'd take focus while staying invisible).
    let previous = std::mem::take(&mut *PREVIOUS.lock().unwrap());
    if let Some(w) = popup(app) {
        let focused = w.is_focused().unwrap_or(false);
        let _ = w.hide();
        if focused && previous != 0 && win::is_window(previous) {
            win::foreground(previous);
        }
    }
    set_state(app, PopupState::default());
}

fn open(app: &AppHandle, name: &str, sidebar: &WebviewWindow) -> tauri::Result<()> {
    let Some(window) = popup(app) else { return Ok(()) };
    let Some(sidebar_hwnd) = hwnd(sidebar) else { return Ok(()) };
    let expanded = app.state::<super::Sidebar>().0.lock().unwrap().expanded;
    let card = if expanded { super::CARD_EXPANDED } else { super::CARD_COLLAPSED };
    let scale = sidebar.scale_factor()?;
    let monitor = super::monitor_rect(sidebar_hwnd);
    // Pond: panelLeft = outer margin + card width + 10; panelTop = outer margin.
    let margin = (super::OUTER_MARGIN * scale).round() as i32;
    *PLACEMENT.lock().unwrap() = Placement {
        x: monitor.left + ((super::OUTER_MARGIN + card + 10.0) * scale).round() as i32,
        top: monitor.top + margin,
        bottom: monitor.bottom - margin,
        from_bottom: anchored_bottom(name),
    };
    if let Some((_, w, h)) = SIZES.lock().unwrap().iter().find(|(n, _, _)| n == name) {
        window.set_size(LogicalSize::new(*w, *h))?;
    }

    // Remember who had focus (unless it's our own popup, when switching between popups).
    let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as isize;
    if hwnd(&window).map(|h| h.0 as isize) != Some(fg) {
        *PREVIOUS.lock().unwrap() = fg;
    }
    set_state(app, PopupState { name: Some(name.into()), monitor: Some(sidebar.label().into()) });
    place(&window)?;
    window.show()?;
    if let Some(h) = hwnd(&window) {
        win::foreground(h.0 as isize);
    }
    Ok(())
}

pub fn toggle(app: &AppHandle, sidebar: &WebviewWindow, name: &str) -> Result<(), String> {
    let current = app.state::<Popup>().0.lock().unwrap().clone();
    if current.name.as_deref() == Some(name) && current.monitor.as_deref() == Some(sidebar.label()) {
        close(app);
        return Ok(());
    }
    open(app, name, sidebar).map_err(|e| e.to_string())
}

/// Open `name` beside the calling sidebar, or close it if it's already open there.
#[tauri::command]
pub fn popup_toggle(app: AppHandle, window: WebviewWindow, name: String) -> Result<(), String> {
    toggle(&app, &window, &name)
}

#[tauri::command]
pub fn popup_close(app: AppHandle) {
    close(&app);
}

/// The popup page reports its content size (logical px) so the window hugs the panel.
#[tauri::command]
pub fn popup_resize(app: AppHandle, window: WebviewWindow, width: f64, height: f64) -> Result<(), String> {
    if let Some(name) = app.state::<Popup>().0.lock().unwrap().name.clone() {
        let mut sizes = SIZES.lock().unwrap();
        sizes.retain(|(n, _, _)| *n != name);
        sizes.push((name, width, height));
    }
    window.set_size(LogicalSize::new(width, height)).map_err(|e| e.to_string())?;
    place(&window).map_err(|e| e.to_string())
}
