//! What the Tauri app's `shell` module gave the services, so they port unchanged:
//! the open popup and the focused sidebar, readable from any thread. (The popups and
//! sidebars themselves live on NSH's UI thread: `popup.rs`, `app.rs`.)

use crate::hub::AppHandle;

pub mod popup {
    use crate::hub::AppHandle;

    /// Whether popup `name` is open (any thread).
    pub fn is_open(_app: &AppHandle, name: &str) -> bool {
        crate::popup::open_name().as_deref() == Some(name)
    }

    /// The UI closes the popup itself where a service did (it runs on the UI thread).
    pub fn close(_app: &AppHandle) {}
}

pub mod toast {
    /// Toasts aren't ported yet.
    pub fn sync(_app: &crate::hub::AppHandle) {}
}

/// The sidebar on the foreground window's screen, as the Tauri app's: its label is the
/// screen's device name (what `transient_monitor` holds), plus whether a fullscreen app
/// covers that screen.
pub struct Sidebar {
    device: String,
}

impl Sidebar {
    pub fn label(&self) -> &str {
        &self.device
    }
}

pub fn focused_sidebar(_app: &AppHandle) -> Option<(Sidebar, bool)> {
    let fg = crate::win::foreground();
    let device = crate::win::monitor_device(windows::Win32::Foundation::HWND(fg as *mut _));
    Some((Sidebar { device: device.clone() }, crate::appbar::is_fullscreen_on(&device)))
}
