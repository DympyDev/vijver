//! Shared setup for Vijver's floating windows (popup, launcher, toast, OSD):
//! tool-window style pinned against tao's restyling (so LeopardWM never tiles them and
//! they stay out of the taskbar / Alt+Tab), DWM rounded corners without the DWM border
//! (the page draws its own), and acrylic behind translucent themes.
//!
//! `activate: false` windows (toast, OSD) never take focus: WS_EX_NOACTIVATE plus
//! MA_NOACTIVATE on clicks, like the sidebar.

use tauri::WebviewWindow;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, MA_NOACTIVATE, STYLESTRUCT,
    WM_MOUSEACTIVATE, WM_STYLECHANGING, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

const SUBCLASS_ID: usize = 0x7669_6a70;

pub fn hwnd(w: &WebviewWindow) -> Option<HWND> {
    w.hwnd().ok().map(|h| HWND(h.0 as *mut _))
}

fn pinned(ex: u32, activate: bool) -> u32 {
    let extra = if activate { 0 } else { WS_EX_NOACTIVATE.0 };
    (ex | WS_EX_TOOLWINDOW.0 | extra) & !WS_EX_APPWINDOW.0
}

/// `data` is 1 for windows that may be activated.
unsafe extern "system" fn subclass_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, data: usize) -> LRESULT {
    unsafe {
        let activate = data == 1;
        if msg == WM_STYLECHANGING && wp.0 as i32 == GWL_EXSTYLE.0 {
            let s = &mut *(lp.0 as *mut STYLESTRUCT);
            s.styleNew = pinned(s.styleNew, activate);
        } else if msg == WM_MOUSEACTIVATE && !activate {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        DefSubclassProc(h, msg, wp, lp)
    }
}

pub fn prepare(window: &WebviewWindow, activate: bool) {
    if let Some(h) = hwnd(window) {
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            SetWindowLongPtrW(h, GWL_EXSTYLE, pinned(ex, activate) as isize);
            let _ = SetWindowSubclass(h, Some(subclass_proc), SUBCLASS_ID, activate as usize);
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let none: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
            let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
        }
    }
    if let Err(e) = window_vibrancy::apply_acrylic(window, None) {
        log::warn!("{}: acrylic unavailable: {e}", window.label());
    }
}

pub fn foreground_hwnd() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

/// Show without taking focus. tao's show() activates; going around it would desync its
/// visibility tracking (see popup.rs), so show through tao and hand focus straight back
/// if Windows moved it anyway.
pub fn show_inactive(window: &WebviewWindow) {
    let before = foreground_hwnd();
    let _ = window.show();
    let after = foreground_hwnd();
    if after != before && before != 0 && hwnd(window).map(|h| h.0 as isize) == Some(after) {
        crate::services::win::foreground(before);
    }
}
