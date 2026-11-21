//! Spike A: register a window as a left-edge AppBar so the monitor work area shrinks
//! (the Windows equivalent of a layer-shell exclusive zone).

use std::mem::size_of;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABE_LEFT, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_NOACTIVATE, SW_SHOWNOACTIVATE, WM_APP, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

pub const CALLBACK_MSG: u32 = WM_APP + 0x51;

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AppBarReport {
    pub monitor: Rect,
    pub work_area_before: Rect,
    pub work_area_after: Rect,
    pub bar: Rect,
    pub width_px: i32,
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: CALLBACK_MSG,
        uEdge: ABE_LEFT,
        rc: RECT::default(),
        lParam: LPARAM(0),
    }
}

fn monitor_info(hwnd: HWND) -> MONITORINFO {
    unsafe {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut info);
        info
    }
}

/// Hide from the taskbar / Alt+Tab, which also keeps tilers from managing the window.
pub fn make_tool_window(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let ex = (ex | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
    }
}

pub fn register(hwnd: HWND) {
    let mut abd = data(hwnd);
    unsafe { SHAppBarMessage(ABM_NEW, &mut abd) };
}

/// Reserve `width_px` physical pixels on the left edge and move the window there.
pub fn set_width(hwnd: HWND, width_px: i32) -> AppBarReport {
    let before = monitor_info(hwnd);
    let mon = before.rcMonitor;
    let mut abd = data(hwnd);
    abd.rc = RECT { left: mon.left, top: mon.top, right: mon.left + width_px, bottom: mon.bottom };
    unsafe {
        SHAppBarMessage(ABM_QUERYPOS, &mut abd);
        abd.rc.right = abd.rc.left + width_px;
        SHAppBarMessage(ABM_SETPOS, &mut abd);
        let rc = abd.rc;
        // Topmost: scrolling layouts let neighbour columns peek in under the strip.
        // TODO(real app): drop topmost on ABN_FULLSCREENAPP.
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), rc.left, rc.top, rc.right - rc.left,
            rc.bottom - rc.top, SWP_NOACTIVATE);
    }
    let after = monitor_info(hwnd);
    AppBarReport {
        monitor: mon.into(),
        work_area_before: before.rcWork.into(),
        work_area_after: after.rcWork.into(),
        bar: abd.rc.into(),
        width_px,
    }
}

/// Show without activating and without going through tao (whose `show()` re-applies its
/// own extended styles and drops WS_EX_TOOLWINDOW, which makes LeopardWM tile us).
pub fn show_no_activate(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

pub fn remove(hwnd: HWND) {
    let mut abd = data(hwnd);
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut abd) };
}
