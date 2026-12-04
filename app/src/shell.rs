//! What services reach of the shell from any thread: the focused sidebar, the
//! feedback indicator (OSD) and keyboard input in a sidebar. (The popups and sidebars
//! themselves live on NSH's UI thread: `popup.rs`, `app.rs`.)

/// The sidebar on the foreground window's screen: its label is the screen's device
/// name (what `transient_monitor` holds), plus whether a fullscreen app covers that
/// screen.
pub struct Sidebar {
    device: String,
}

impl Sidebar {
    pub fn label(&self) -> &str {
        &self.device
    }
}

pub fn focused_sidebar() -> Option<(Sidebar, bool)> {
    let fg = crate::win::foreground();
    let device = crate::win::monitor_device(windows::Win32::Foundation::HWND(fg as *mut _));
    Some((Sidebar { device: device.clone() }, crate::appbar::is_fullscreen_on(&device)))
}

pub mod osd {
    use crate::hub;

    /// A request to flash a feedback indicator, for the UI thread (`osd.rs`).
    #[derive(Clone, PartialEq, Debug)]
    pub struct Request {
        /// "volume" | "brightness" | "keyboard".
        pub kind: &'static str,
        /// The screen with the focused window (its device name).
        pub monitor: String,
        /// A fullscreen app covers that screen.
        pub fullscreen: bool,
        /// Counts up, so the same kind twice is two requests.
        pub seq: u64,
    }

    /// Flash the indicator for `kind` (any thread): the UI decides where it shows
    /// (inline in an expanded sidebar, or the OSD window).
    pub fn show(kind: &'static str, _layouts: usize) {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let Some((sidebar, fullscreen)) = super::focused_sidebar() else { return };
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        hub::publish("feedback-request", &Request { kind, monitor: sidebar.label().to_string(), fullscreen, seq });
    }
}

/// The window that was in front before a sidebar took the focus for typing, per sidebar.
static BEFORE_TYPING: std::sync::Mutex<Vec<(isize, isize)>> = std::sync::Mutex::new(Vec::new());

/// Keyboard input in the sidebar: while a text field in it is being edited (`on`),
/// the sidebar `hwnd` may take the focus, so keys reach it; afterwards it goes back to
/// never taking it and, if it still has it, hands it back to the window that had it
/// before. Run on the UI thread.
pub fn sidebar_keyboard(hwnd: isize, on: bool) {
    let h = windows::Win32::Foundation::HWND(hwnd as *mut core::ffi::c_void);
    if !crate::appbar::set_typing(h, on) {
        return;
    }
    let mut before = BEFORE_TYPING.lock().unwrap();
    if on {
        let fg = crate::win::foreground();
        if fg != hwnd {
            before.retain(|(s, _)| *s != hwnd);
            before.push((hwnd, fg));
        }
        // Past Windows' foreground lock (the sidebar never activates otherwise).
        let ok = crate::services::win::foreground(hwnd);
        log::info!("sidebar: keyboard on ({})", if ok { "has focus" } else { "Windows refused focus" });
    } else {
        let previous = before.iter().position(|(s, _)| *s == hwnd).map(|i| before.remove(i).1);
        // Only if the sidebar still has the focus: clicking another window keeps that one.
        let ours = crate::win::foreground() == hwnd;
        if let (true, Some(prev)) = (ours, previous.filter(|p| *p != 0)) {
            crate::services::win::foreground(prev);
        }
        log::info!("sidebar: keyboard off ({})", if ours { "focus handed back" } else { "another window has focus" });
    }
}
