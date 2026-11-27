//! Shared setup for Vijver's floating windows (popup, launcher, toast, OSD):
//! tool-window style pinned against tao's restyling (so LeopardWM never tiles them and
//! they stay out of the taskbar / Alt+Tab), DWM corners without the DWM border (the
//! page draws its own), and acrylic behind translucent themes.
//!
//! DWM only rounds a window's corners by 0, 4 or 8 px, so the theme's `panel-radius`
//! picks the nearest of those (`set_corners`, the same rule as `windowRadius` in
//! src/lib/theme/derive.ts, which the pages use to match).
//!
//! `activate: false` windows (toast, OSD) never take focus: WS_EX_NOACTIVATE plus
//! MA_NOACTIVATE on clicks, like the sidebar.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
    DWMWCP_ROUNDSMALL, DWM_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, MA_NOACTIVATE, STYLESTRUCT,
    WM_MOUSEACTIVATE, WM_STYLECHANGING, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

const SUBCLASS_ID: usize = 0x7669_6a70;

/// The windows `prepare` set up (they follow the theme's corners).
const FLOATING: [&str; 4] = ["popup", "launcher", "toast", "osd"];
/// The current DWM corner preference for floating windows.
static CORNERS: AtomicI32 = AtomicI32::new(DWMWCP_ROUND.0);
/// The theme's panels are light, so the settings overlay's acrylic gets a light tint.
static LIGHT: AtomicBool = AtomicBool::new(false);

/// The settings overlay's acrylic tint: Pond's near-black, or a pale one for light themes.
fn overlay_tint() -> (u8, u8, u8, u8) {
    if LIGHT.load(Ordering::Relaxed) {
        (244, 243, 240, 40)
    } else {
        (16, 16, 16, 40)
    }
}

/// Follow the theme's lightness on the settings overlay (and when it's created later).
pub fn set_light(app: &AppHandle, light: bool) {
    if LIGHT.swap(light, Ordering::Relaxed) == light {
        return;
    }
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = app2.get_webview_window("settings") {
            if let Err(e) = window_vibrancy::apply_acrylic(&w, Some(overlay_tint())) {
                log::warn!("settings: acrylic unavailable: {e}");
            }
        }
    });
}

/// DWM's nearest corner for a CSS radius: none, small (4 px) or round (8 px).
fn corner_for(radius: f64) -> DWM_WINDOW_CORNER_PREFERENCE {
    if radius <= 0.0 {
        DWMWCP_DONOTROUND
    } else if radius <= 6.0 {
        DWMWCP_ROUNDSMALL
    } else {
        DWMWCP_ROUND
    }
}

fn apply_corners(h: HWND, corner: DWM_WINDOW_CORNER_PREFERENCE) {
    unsafe {
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as _, 4);
    }
}

/// Follow the theme's panel radius on every floating window (and ones created later).
pub fn set_corners(app: &AppHandle, radius: f64) {
    let corner = corner_for(radius);
    if CORNERS.swap(corner.0, Ordering::Relaxed) == corner.0 {
        return;
    }
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        for label in FLOATING {
            if let Some(h) = app2.get_webview_window(label).as_ref().and_then(hwnd) {
                apply_corners(h, corner);
            }
        }
    });
}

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

/// Only the pinned tool-window style (no rounding, no acrylic): the full-monitor
/// settings overlay, which draws its own dimmed backdrop.
pub fn pin(window: &WebviewWindow, activate: bool) {
    if let Some(h) = hwnd(window) {
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            SetWindowLongPtrW(h, GWL_EXSTYLE, pinned(ex, activate) as isize);
            let _ = SetWindowSubclass(h, Some(subclass_proc), SUBCLASS_ID, activate as usize);
        }
    }
}

/// The full-monitor settings overlay: pinned, square corners, and acrylic behind the
/// whole page so its translucent cards blur what's underneath (Pond blurs behind them).
pub fn overlay(window: &WebviewWindow) {
    pin(window, true);
    if let Some(h) = hwnd(window) {
        unsafe {
            apply_corners(h, DWMWCP_DONOTROUND);
            let none: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
            let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
        }
    }
    if let Err(e) = window_vibrancy::apply_acrylic(window, Some(overlay_tint())) {
        log::warn!("{}: acrylic unavailable: {e}", window.label());
    }
}

pub fn prepare(window: &WebviewWindow, activate: bool) {
    pin(window, activate);
    if let Some(h) = hwnd(window) {
        unsafe {
            apply_corners(h, DWM_WINDOW_CORNER_PREFERENCE(CORNERS.load(Ordering::Relaxed)));
            let none: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
            let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
        }
    }
    if let Err(e) = window_vibrancy::apply_acrylic(window, None) {
        log::warn!("{}: acrylic unavailable: {e}", window.label());
    }
}

/// Ask WebView2 to trim a window's renderer while it's hidden (MemoryUsageTargetLevel
/// Low: caches dropped, memory paged out) and restore Normal before it shows.
pub fn memory_low(window: &WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows::core::Interface;
    let _ = window.with_webview(move |wv| unsafe {
        if let Ok(core) = wv.controller().CoreWebView2() {
            if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
                let _ = core19.SetMemoryUsageTargetLevel(level);
            }
        }
    });
}

pub fn foreground_hwnd() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

/// Show without taking focus. tao's show() activates; going around it would desync its
/// visibility tracking (see popup.rs), so show through tao and hand focus straight back
/// if Windows moved it anyway.
pub fn show_inactive(window: &WebviewWindow) {
    let before = foreground_hwnd();
    memory_low(window, false);
    let _ = window.show();
    let after = foreground_hwnd();
    if after != before && before != 0 && hwnd(window).map(|h| h.0 as isize) == Some(after) {
        crate::services::win::foreground(before);
    }
}
