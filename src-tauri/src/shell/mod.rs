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
        // Sync straight away instead of waiting for watch_monitors' next check, so a
        // sidebar Windows moved off an unplugged screen goes quickly. Every sidebar gets
        // the message, so they're bundled into one sync, run off this window thread
        // (building a sidebar needs it free).
        appbar::Notice::DisplayChanged => {
            if !SYNC_PENDING.swap(true, std::sync::atomic::Ordering::AcqRel) {
                let app = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    SYNC_PENDING.store(false, std::sync::atomic::Ordering::Release);
                    log::info!("display changed: syncing sidebars");
                    sync_sidebars(&app);
                });
            }
        }
    });
    wallpaper::refresh(app);

    // One sidebar per screen (or only the main one), following screens as they come
    // and go (sync_sidebars).
    sync_sidebars(app);
    watch_monitors(app.clone());
    popup::init(app)?;
    launcher::init(app)?;
    toast::init(app)?;
    osd::init(app)?;
    settings::init(app)?;
    Ok(())
}

// ---------- one sidebar per screen ----------

/// Monitor device name (`\\.\DISPLAY1`) → the label of its sidebar window.
static SIDEBARS: Mutex<Option<std::collections::HashMap<String, String>>> = Mutex::new(None);
static NEXT_SIDEBAR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// A display-change sync is already queued (see init).
static SYNC_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn monitor_name(m: &tauri::Monitor) -> String {
    m.name().cloned().unwrap_or_default()
}

/// The screens that should have a sidebar, per `[sidebar] screens`.
fn wanted_monitors(app: &AppHandle) -> Vec<tauri::Monitor> {
    let monitors = app.available_monitors().unwrap_or_default();
    if config::current(app).sidebar.screens != "primary" {
        return monitors;
    }
    let primary = app.primary_monitor().ok().flatten().map(|m| monitor_name(&m));
    monitors.into_iter().filter(|m| Some(monitor_name(m)) == primary).collect()
}

/// Give every wanted screen a sidebar and remove the others: a screen that was
/// unplugged (Windows moves its windows to another screen, which then showed two), or
/// one that `screens = "primary"` leaves out.
pub fn sync_sidebars(app: &AppHandle) {
    let wanted = wanted_monitors(app);
    let expanded = app.state::<Sidebar>().0.lock().unwrap().expanded;
    let mut guard = SIDEBARS.lock().unwrap();
    let map = guard.get_or_insert_with(Default::default);

    // Remove sidebars whose screen is gone or no longer wanted (and lost windows).
    let stale: Vec<(String, String)> = map
        .iter()
        .filter(|(name, label)| !wanted.iter().any(|m| monitor_name(m) == **name) || app.get_webview_window(label).is_none())
        .map(|(n, l)| (n.clone(), l.clone()))
        .collect();
    for (name, label) in stale {
        map.remove(&name);
        if let Some(window) = app.get_webview_window(&label) {
            let w = window.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(h) = hwnd(&w) {
                    appbar::detach(h);
                }
                let _ = w.destroy();
            });
        }
        log::info!("{label}: removed ({name} is gone or not wanted)");
    }

    // Add one for each wanted screen without.
    for monitor in &wanted {
        let name = monitor_name(monitor);
        if map.contains_key(&name) {
            continue;
        }
        let label = format!("sidebar-{}", NEXT_SIDEBAR.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let scale = monitor.scale_factor();
        let pos = monitor.position().to_logical::<f64>(scale);
        let size = monitor.size().to_logical::<f64>(scale);
        let built = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("windows/sidebar/index.html".into()))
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
            .build();
        let window = match built {
            Ok(w) => w,
            Err(e) => {
                log::error!("{label}: couldn't create a sidebar on {name}: {e}");
                continue;
            }
        };
        // The AppBar subclass must be installed on the window's own (main) thread.
        let w = window.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(h) = hwnd(&w) {
                appbar::attach(h, reserved_width(expanded));
            }
            // Styles are pinned by the AppBar subclass, so tao's show() can't undo them.
            let _ = w.show();
        });
        log::info!("{label} on {name} ({}x{} @ {scale})", size.width, size.height);
        map.insert(name, label);
    }
}

/// Watch the screens (and the setting) and sync the sidebars when they change.
fn watch_monitors(app: AppHandle) {
    std::thread::spawn(move || {
        let signature = |app: &AppHandle| {
            let mut s: Vec<String> = app
                .available_monitors()
                .unwrap_or_default()
                .iter()
                .map(|m| format!("{}@{:?}/{:?}/{}", monitor_name(m), m.position(), m.size(), m.scale_factor()))
                .collect();
            s.sort();
            s.push(config::current(app).sidebar.screens);
            s.join("|")
        };
        let mut last = signature(&app);
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let now = signature(&app);
            if now != last {
                log::info!("screens changed: {now}");
                last = now;
                // Give Windows a moment to settle the new layout.
                std::thread::sleep(std::time::Duration::from_millis(500));
                sync_sidebars(&app);
            }
        }
    });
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

/// The window that was in front before a sidebar took focus for typing, per sidebar.
static BEFORE_TYPING: Mutex<Option<std::collections::HashMap<String, isize>>> = Mutex::new(None);

/// Keyboard input in the sidebar: while a text field in it is being edited (`on`), the
/// sidebar may take focus, so keys reach it; afterwards it goes back to never taking
/// focus and, if it still has it, hands it back to the window that had it before.
/// Runs on the main thread (a sync command), where focus changes work.
#[tauri::command]
pub fn sidebar_keyboard(window: WebviewWindow, on: bool) {
    let Some(h) = hwnd(&window) else { return };
    if !appbar::set_typing(h, on) {
        return;
    }
    let label = window.label().to_string();
    let mut before = BEFORE_TYPING.lock().unwrap();
    let before = before.get_or_insert_with(Default::default);
    if on {
        let fg = unsafe { GetForegroundWindow() };
        if fg != h {
            before.insert(label.clone(), fg.0 as isize);
        }
        // win::foreground gets past Windows' foreground lock (tao's set_focus doesn't for
        // a window that normally never activates); activating it focuses the page itself.
        let ok = crate::services::win::foreground(h.0 as isize);
        // (Don't also call the webview's MoveFocus here: on top of the activation it makes
        // focus bounce away, which blurs the field that asked for the keyboard.)
        log::info!("{label}: keyboard on ({})", if ok { "has focus" } else { "Windows refused focus" });
    } else {
        let previous = before.remove(&label);
        // Only if the sidebar still has focus: clicking another window keeps that one.
        let ours = unsafe { GetForegroundWindow() } == h;
        if let (true, Some(prev)) = (ours, previous.filter(|p| *p != 0)) {
            crate::services::win::foreground(prev);
        }
        log::info!("{label}: keyboard off ({})", if ours { "focus handed back" } else { "another window has focus" });
    }
}

pub fn shutdown() {
    appbar::detach_all();
}
