//! Shared setup for Vijver's floating, activatable windows (popup, launcher):
//! tool-window style pinned against tao's restyling (so LeopardWM never tiles them and
//! they stay out of the taskbar / Alt+Tab), DWM rounded corners without the DWM border
//! (the page draws its own), and acrylic behind translucent themes.

use tauri::WebviewWindow;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, STYLESTRUCT, WM_STYLECHANGING,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

const SUBCLASS_ID: usize = 0x7669_6a70;

pub fn hwnd(w: &WebviewWindow) -> Option<HWND> {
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

pub fn prepare(window: &WebviewWindow) {
    if let Some(h) = hwnd(window) {
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            SetWindowLongPtrW(h, GWL_EXSTYLE, pinned(ex) as isize);
            let _ = SetWindowSubclass(h, Some(subclass_proc), SUBCLASS_ID, 0);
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
