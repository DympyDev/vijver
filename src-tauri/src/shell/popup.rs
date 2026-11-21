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
    GetWindowLongPtrW, SetWindowLongPtrW, ShowWindow, GWL_EXSTYLE, STYLESTRUCT, SW_HIDE, WM_STYLECHANGING,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

const LABEL: &str = "popup";
const SUBCLASS_ID: usize = 0x7669_6a70;

#[derive(Serialize, Clone, Default, PartialEq)]
pub struct PopupState {
    pub name: Option<String>,
    pub monitor: Option<String>,
}

pub struct Popup(pub Mutex<PopupState>);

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
    if let Some(h) = popup(app).as_ref().and_then(hwnd) {
        unsafe {
            let _ = ShowWindow(h, SW_HIDE);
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
    let x = monitor.left + ((super::OUTER_MARGIN + card + 10.0) * scale).round() as i32;
    let y = monitor.top + (super::OUTER_MARGIN * scale).round() as i32;

    set_state(app, PopupState { name: Some(name.into()), monitor: Some(sidebar.label().into()) });
    window.set_position(PhysicalPosition::new(x, y))?;
    window.show()?;
    if let Some(h) = hwnd(&window) {
        win::foreground(h.0 as isize);
    }
    Ok(())
}

/// Open `name` beside the calling sidebar, or close it if it's already open there.
#[tauri::command]
pub fn popup_toggle(app: AppHandle, window: WebviewWindow, name: String) -> Result<(), String> {
    let current = app.state::<Popup>().0.lock().unwrap().clone();
    if current.name.as_deref() == Some(name.as_str()) && current.monitor.as_deref() == Some(window.label()) {
        close(&app);
        return Ok(());
    }
    open(&app, &name, &window).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn popup_close(app: AppHandle) {
    close(&app);
}

/// The popup page reports its content size (logical px) so the window hugs the panel.
#[tauri::command]
pub fn popup_resize(window: WebviewWindow, width: f64, height: f64) -> Result<(), String> {
    window.set_size(LogicalSize::new(width, height)).map_err(|e| e.to_string())
}
