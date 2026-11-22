//! Shell windows: one sidebar per monitor (like Pond's `Variants { model: screens }`), plus
//! the shared popup, launcher, toast, feedback and settings windows.

pub mod appbar;
pub mod floating;
pub mod launcher;
pub mod osd;
pub mod popup;
pub mod settings;
pub mod toast;
pub mod wallpaper;

use crate::{config, state};
use serde::{Deserialize, Serialize};
use std::mem::size_of;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

/// Pond Theme.qml: outer margin 10 + card width (156 expanded / 48 collapsed).
pub const OUTER_MARGIN: f64 = 10.0;
pub const CARD_EXPANDED: f64 = 156.0;
pub const CARD_COLLAPSED: f64 = 48.0;

#[derive(Debug, Clone, Serialize)]
pub struct SidebarState {
    pub expanded: bool,
}

pub struct Sidebar(pub Mutex<SidebarState>);

pub(crate) fn monitor_rect(hwnd: HWND) -> RECT {
    unsafe {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut info);
        info.rcMonitor
    }
}

fn hwnd(window: &WebviewWindow) -> Option<HWND> {
    window.hwnd().ok().map(|h| HWND(h.0 as *mut _))
}

fn reserved_width(expanded: bool) -> f64 {
    OUTER_MARGIN + if expanded { CARD_EXPANDED } else { CARD_COLLAPSED }
}

fn sidebars(app: &AppHandle) -> Vec<WebviewWindow> {
    let mut all: Vec<_> =
        app.webview_windows().into_iter().filter(|(l, _)| l.starts_with("sidebar-")).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all.into_iter().map(|(_, w)| w).collect()
}

pub fn is_expanded(app: &AppHandle) -> bool {
    app.state::<Sidebar>().0.lock().unwrap().expanded
}

/// The sidebar on the monitor of the foreground window (Pond: niri's focused output),
/// and whether a fullscreen app covers that monitor.
pub fn focused_sidebar(app: &AppHandle) -> Option<(WebviewWindow, bool)> {
    let all = sidebars(app);
    let monitor = unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) };
    let found = all
        .iter()
        .find(|w| hwnd(w).map(|h| unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) } == monitor).unwrap_or(false))
        .or(all.first())
        .cloned()?;
    let fullscreen = hwnd(&found).map(appbar::is_fullscreen).unwrap_or(false);
    Some((found, fullscreen))
}

pub fn sidebar_by_label(app: &AppHandle, label: &str) -> Option<(WebviewWindow, bool)> {
    let w = app.get_webview_window(label)?;
    let fullscreen = hwnd(&w).map(appbar::is_fullscreen).unwrap_or(false);
    Some((w, fullscreen))
}

/// Monitor rect (physical px) and scale of a sidebar.
pub(crate) fn monitor_of(sidebar: &WebviewWindow) -> Option<(RECT, f64)> {
    Some((monitor_rect(hwnd(sidebar)?), sidebar.scale_factor().ok()?))
}

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let expanded = config::current(app).sidebar.expanded;
    app.manage(Sidebar(Mutex::new(SidebarState { expanded })));
    state::publish(app, "sidebar", &SidebarState { expanded });

    let handle = app.clone();
    appbar::set_notifier(move |notice| match notice {
        appbar::Notice::WallpaperChanged => wallpaper::refresh(&handle),
    });
    wallpaper::refresh(app);

    // TODO: follow monitor hot-plug (ROADMAP.md).
    for (i, monitor) in app.available_monitors()?.into_iter().enumerate() {
        let scale = monitor.scale_factor();
        let pos = monitor.position().to_logical::<f64>(scale);
        let size = monitor.size().to_logical::<f64>(scale);
        let window = WebviewWindowBuilder::new(app, format!("sidebar-{i}"), WebviewUrl::App("windows/sidebar/index.html".into()))
            .title("Vijver sidebar")
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .focused(false)
            .visible(false)
            .position(pos.x, pos.y)
            .inner_size(reserved_width(expanded), size.height)
            .build()?;
        if let Some(h) = hwnd(&window) {
            appbar::attach(h, reserved_width(expanded));
        }
        // Styles are pinned by the AppBar subclass, so tao's show() can't undo them.
        window.show()?;
        log::info!("sidebar-{i} on {:?} ({}x{} @ {scale})", monitor.name(), size.width, size.height);
    }
    popup::init(app)?;
    launcher::init(app)?;
    toast::init(app)?;
    osd::init(app)?;
    settings::init(app)?;
    Ok(())
}

/// The LeopardWM monitor device name (e.g. `\\.\DISPLAY1`) a sidebar sits on.
#[tauri::command]
pub fn sidebar_monitor(window: WebviewWindow) -> Option<String> {
    window.current_monitor().ok().flatten().and_then(|m| m.name().cloned())
}

/// Expanding reserves the wide strip immediately so the cards have room to animate;
/// collapsing keeps it until the frontend reports the animation finished
/// (`sidebar_settled`), so LeopardWM doesn't slide windows under the moving cards.
pub fn set_expanded(app: &AppHandle, expanded: bool) {
    {
        let state = app.state::<Sidebar>();
        let mut s = state.0.lock().unwrap();
        if s.expanded == expanded {
            return;
        }
        s.expanded = expanded;
    }
    state::publish(app, "sidebar", &SidebarState { expanded });
    popup::close(app); // it's positioned against the old card width
    toast::sync(app); // the expanded sidebar shows new notifications inline instead
    if expanded {
        for w in sidebars(app) {
            if let Some(h) = hwnd(&w) {
                appbar::set_width(h, reserved_width(true));
            }
        }
    }
}

#[tauri::command]
pub fn sidebar_toggle(app: AppHandle) {
    let expanded = app.state::<Sidebar>().0.lock().unwrap().expanded;
    set_expanded(&app, !expanded);
}

/// Called by a sidebar window when its collapse/expand animation has finished.
#[tauri::command]
pub fn sidebar_settled(app: AppHandle, window: WebviewWindow, expanded: bool) {
    if app.state::<Sidebar>().0.lock().unwrap().expanded != expanded {
        return; // toggled again mid-animation; a newer settle will follow
    }
    if let Some(h) = hwnd(&window) {
        appbar::set_width(h, reserved_width(expanded));
    }
}

/// One shape of the sidebar's visible surface: a card (or something drawn outside one,
/// like the slider's value bubble), in logical px, window coordinates.
#[derive(Debug, Clone, Deserialize)]
pub struct Shape {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    /// Corner radius.
    r: f64,
}

/// The sidebar exists only where its cards are: a window region of rounded rectangles,
/// one per card. Outside it the window neither draws nor takes clicks, so the gaps
/// between cards pass through to the windows LeopardWM scrolls in behind the sidebar.
///
/// The region is one physical pixel larger than each card, so the page's anti-aliased
/// corners fall inside it (a region itself can't be anti-aliased).
#[tauri::command]
pub fn sidebar_region(window: WebviewWindow, shapes: Vec<Shape>) {
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, HGDIOBJ, RGN_OR};
    let Some(h) = hwnd(&window) else { return };
    let scale = window.scale_factor().unwrap_or(1.0);
    unsafe {
        if shapes.is_empty() {
            let _ = SetWindowRgn(h, None, true); // nothing reported yet: the whole window
            return;
        }
        let region = CreateRectRgn(0, 0, 0, 0);
        for s in shapes {
            let left = (s.x * scale).floor() as i32 - 1;
            let top = (s.y * scale).floor() as i32 - 1;
            let right = ((s.x + s.w) * scale).ceil() as i32 + 2; // CreateRoundRectRgn excludes the right/bottom edge
            let bottom = ((s.y + s.h) * scale).ceil() as i32 + 2;
            let d = ((s.r * scale) * 2.0).round() as i32 + 2;
            let shape = CreateRoundRectRgn(left, top, right, bottom, d, d);
            CombineRgn(Some(region), Some(region), Some(shape), RGN_OR);
            let _ = DeleteObject(HGDIOBJ(shape.0));
        }
        // The window owns `region` from here on.
        let _ = SetWindowRgn(h, Some(region), true);
    }
}

pub fn shutdown() {
    appbar::detach_all();
}
