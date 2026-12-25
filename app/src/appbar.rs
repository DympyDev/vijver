//! Side AppBar: the Windows equivalent of a layer-shell exclusive zone.
//!
//! NSH makes the window (a `Popup`, not focusable: WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE);
//! this adds what it has no API for, and one thing it can't do in time:
//! - The reservation (ABM_*), its width and position, and the notifications Explorer
//!   sends (ABN_POSCHANGED, ABN_FULLSCREENAPP).
//! - Stay HWND_TOPMOST so the cards sit above the columns LeopardWM scrolls in behind
//!   the strip, except while a fullscreen app owns the monitor or Settings covers it.
//! - Typing (`set_typing`): while a text field in the sidebar is edited, it may take
//!   the focus so keystrokes reach it. That has to happen at once, before taking the
//!   foreground, so it changes WS_EX_NOACTIVATE and MA_NOACTIVATE here rather than
//!   through NSH's `focusable` attribute, which applies on a later commit. Changing the
//!   styles behind NSH's back is why WM_STYLECHANGING keeps them pinned: no style change
//!   may drop WS_EX_TOOLWINDOW (LeopardWM would tile the sidebar) or the typing state.
//! - Explorer drops the reservation when our window dies, so crashes don't leak it.

use std::collections::HashMap;
use std::mem::size_of;
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SHAppBarMessage, SetWindowSubclass, ABE_LEFT, ABE_RIGHT, ABM_NEW,
    ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_WINDOWPOSCHANGED, ABN_FULLSCREENAPP, ABN_POSCHANGED,
    APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, KillTimer, SetTimer, SET_WINDOW_POS_FLAGS, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_TIMER, WS_EX_TOPMOST,
    RegisterWindowMessageW, WM_POWERBROADCAST, GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST,
    MA_NOACTIVATE, SPI_SETDESKWALLPAPER, SPI_SETWORKAREA, STYLESTRUCT, SWP_NOACTIVATE, WM_APP,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_SETTINGCHANGE,
    WM_STYLECHANGING, WM_WINDOWPOSCHANGED, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

const CALLBACK_MSG: u32 = WM_APP + 0x51;
const SUBCLASS_ID: usize = 0x7669_6a76; // "vijv"

/// Things the window procedure reports back to the app.
pub enum Notice {
    WallpaperChanged,
    /// A screen was added, removed or changed (sent once per sidebar).
    DisplayChanged,
}

struct Bar {
    right: bool,
    reflow: Reflow,
    logical_width: f64,
    fullscreen: bool,
    /// A text field is being edited: the sidebar may take focus.
    typing: bool,
    /// Vijver's Settings is open on this screen (`Some`), covering the bar (`true`:
    /// below it, as under a fullscreen app) or showing it above as a preview.
    settings: Option<bool>,
}

static BARS: Mutex<Option<HashMap<isize, Bar>>> = Mutex::new(None);
static NOTIFY: OnceLock<Box<dyn Fn(Notice) + Send + Sync>> = OnceLock::new();

pub fn set_notifier(f: impl Fn(Notice) + Send + Sync + 'static) {
    let _ = NOTIFY.set(Box::new(f));
}

fn key(hwnd: HWND) -> isize {
    hwnd.0 as isize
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

fn pinned_ex_style(ex: u32, typing: bool) -> u32 {
    let ex = (ex | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
    if typing { ex & !WS_EX_NOACTIVATE.0 } else { ex | WS_EX_NOACTIVATE.0 }
}

fn typing(hwnd: HWND) -> bool {
    BARS.lock().unwrap().as_ref().and_then(|b| b.get(&key(hwnd))).is_some_and(|b| b.typing)
}

/// Let the sidebar take focus (a text field is being edited) or go back to never
/// taking it. Returns whether that changed anything.
pub fn set_typing(hwnd: HWND, on: bool) -> bool {
    {
        let mut guard = BARS.lock().unwrap();
        let Some(bar) = guard.as_mut().and_then(|b| b.get_mut(&key(hwnd))) else { return false };
        if bar.typing == on {
            return false;
        }
        bar.typing = on;
    }
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, pinned_ex_style(ex, on) as isize);
    }
    true
}

fn taskbar_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) })
}

fn needs_recovery(msg: u32, event: usize, created: u32) -> bool {
    // PBT_APMRESUMEAUTOMATIC and PBT_APMRESUMESUSPEND.
    (created != 0 && msg == created) || (msg == WM_POWERBROADCAST && matches!(event, 18 | 7))
}

/// Register `hwnd` as an AppBar of `logical_width` px on the monitor it's on.
pub fn attach(hwnd: HWND, logical_width: f64, right: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, pinned_ex_style(ex, false) as isize);
        let _ = SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0);
        let mut abd = data(hwnd);
        SHAppBarMessage(ABM_NEW, &mut abd);
    }
    BARS.lock().unwrap().get_or_insert_with(HashMap::new).insert(key(hwnd), Bar { reflow: Reflow::default(), logical_width, right, fullscreen: false, typing: false, settings: None });
    reposition(hwnd);
}

/// Change the reserved width (logical px). Windows re-flows the work area; LeopardWM follows.
pub fn configure(hwnd: HWND, logical_width: f64, right: bool) {
    if let Some(bar) = BARS.lock().unwrap().as_mut().and_then(|b| b.get_mut(&key(hwnd))) {
        if bar.right == right && (bar.logical_width - logical_width).abs() < f64::EPSILON {
            return;
        }
        bar.logical_width = logical_width;
        bar.right = right;
    }
    reposition(hwnd);
}

/// Whether Windows reported a fullscreen app on this bar's monitor (ABN_FULLSCREENAPP).
pub fn is_fullscreen(hwnd: HWND) -> bool {
    BARS.lock().unwrap().as_ref().and_then(|b| b.get(&key(hwnd))).map(|b| b.fullscreen).unwrap_or(false)
}

/// Vijver's Settings opens over this bar's screen (`Some`), or leaves it (`None`).
/// Covering the bar (`Some(true)`), the bar steps out of the topmost band so the
/// overlay's dim covers it; on the pages that preview the sidebar (`Some(false)`) it
/// comes back above. Windows reports the overlay, a topmost window over the whole
/// monitor, as a fullscreen app: while it's open those reports are ignored.
pub fn set_covered(hwnd: HWND, settings: Option<bool>) {
    {
        let mut guard = BARS.lock().unwrap();
        let Some(bar) = guard.as_mut().and_then(|b| b.get_mut(&key(hwnd))) else { return };
        if bar.settings == settings {
            return;
        }
        bar.settings = settings;
    }
    reposition(hwnd);
}

fn reservation(monitor: RECT, logical: f64, dpi: u32, right: bool) -> RECT {
    let width = (logical * dpi.max(96) as f64 / 96.0).round() as i32;
    if right { RECT { left: monitor.right - width, ..monitor } } else { RECT { right: monitor.left + width, ..monitor } }
}

/// Explorer broadcasts ABN_POSCHANGED to other bars after ABM_SETPOS.
/// Remember both sides of the negotiation: Explorer may adjust the rectangle
/// again between the query and the commit.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reservation {
    edge: u32,
    requested: RECT,
    accepted: RECT,
}

fn negotiate(previous: Option<Reservation>, edge: u32, requested: RECT, commit: impl FnOnce() -> Option<RECT>) -> Option<Reservation> {
    if let Some(last) = previous.filter(|r| r.edge == edge && r.requested == requested) {
        return Some(last);
    }
    Some(Reservation { edge, requested, accepted: commit()? })
}

/// A timer is local to this HWND. Don't reset its deadline on each notification:
/// even a continuous stream of changes gets serviced once per interval.
const REFLOW_TIMER: usize = 0x7669_6a77;

#[derive(Default)]
struct Reflow {
    last: Option<Reservation>,
    queued: bool,
    invalidate: bool,
}

impl Reflow {
    fn schedule(&mut self, invalidate: bool) -> bool {
        self.invalidate |= invalidate;
        !std::mem::replace(&mut self.queued, true)
    }

    fn begin(&mut self) -> bool {
        if std::mem::take(&mut self.invalidate) { self.last = None; }
        std::mem::take(&mut self.queued)
    }
}

fn with_bar<T>(hwnd: HWND, f: impl FnOnce(&mut Bar) -> T) -> Option<T> {
    BARS.lock().unwrap().as_mut()?.get_mut(&key(hwnd)).map(f)
}

fn schedule(hwnd: HWND, invalidate: bool) {
    if with_bar(hwnd, |b| b.reflow.schedule(invalidate)) != Some(true) { return; }
    // Never call Explorer synchronously from its own position callback.
    if unsafe { SetTimer(Some(hwnd), REFLOW_TIMER, 80, None) } == 0 {
        with_bar(hwnd, |b| b.reflow.queued = false);
        log::warn!("sidebar: could not schedule AppBar refresh");
    }
}

/// A change to stacking alone must not trigger a new work-area reservation.
fn window_update(actual: Option<RECT>, target: RECT, topmost: bool, want_topmost: bool) -> Option<SET_WINDOW_POS_FLAGS> {
    let move_window = actual != Some(target);
    let change_level = topmost != want_topmost;
    if !move_window && !change_level { return None; }
    let mut flags = SWP_NOACTIVATE;
    if !move_window { flags |= SWP_NOMOVE | SWP_NOSIZE; }
    if !change_level { flags |= SWP_NOZORDER; }
    Some(flags)
}

fn reposition(hwnd: HWND) {
    // Drop the lock before querying Explorer or moving the window. Both can
    // deliver more window messages before returning.
    let Some((logical, right, last)) = with_bar(hwnd, |b| (b.logical_width, b.right, b.reflow.last)) else { return };
    unsafe {
        let mut abd = data(hwnd);
        abd.uEdge = if right { ABE_RIGHT } else { ABE_LEFT };
        abd.rc = reservation(crate::win::monitor_rect(hwnd), logical, GetDpiForWindow(hwnd), right);
        let width = abd.rc.right - abd.rc.left;
        if SHAppBarMessage(ABM_QUERYPOS, &mut abd) == 0 { return; }
        if right { abd.rc.left = abd.rc.right - width; } else { abd.rc.right = abd.rc.left + width; }
        let Some(next) = negotiate(last, abd.uEdge, abd.rc, || {
            (SHAppBarMessage(ABM_SETPOS, &mut abd) != 0).then_some(abd.rc)
        }) else { return };
        let Some(topmost) = with_bar(hwnd, |b| {
            b.reflow.last = Some(next);
            !b.settings.unwrap_or(b.fullscreen)
        }) else { return };
        let rc = next.accepted;
        let mut actual = RECT::default();
        let current = GetWindowRect(hwnd, &mut actual).ok().map(|_| actual);
        let was_topmost = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        if let Some(flags) = window_update(current, rc, was_topmost, topmost) {
            let z = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
            let _ = SetWindowPos(hwnd, Some(z), rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, flags);
        }
    }
}

pub fn detach(hwnd: HWND) {
    BARS.lock().unwrap().as_mut().map(|b| b.remove(&key(hwnd)));
    unsafe {
        let mut abd = data(hwnd);
        let _ = KillTimer(Some(hwnd), REFLOW_TIMER);
        SHAppBarMessage(ABM_REMOVE, &mut abd);
        let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
    }
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    unsafe {
        let created = taskbar_created();
        if needs_recovery(msg, wparam.0, created) {
            crate::services::wm::windows::reconnect();
            if msg == created {
                // Explorer lost our reservation. Keep the existing subclass,
                // display ownership and logical width.
                if let Some(bar) = BARS.lock().unwrap().as_mut().and_then(|b| b.get_mut(&key(hwnd))) {
                    bar.fullscreen = false;
                } else {
                    return DefSubclassProc(hwnd, msg, wparam, lparam);
                }
                SHAppBarMessage(ABM_NEW, &mut data(hwnd));
            }
            schedule(hwnd, true);
        }
        match msg {
            WM_TIMER if wparam.0 == REFLOW_TIMER => {
                let _ = KillTimer(Some(hwnd), REFLOW_TIMER);
                if with_bar(hwnd, |b| b.reflow.begin()) == Some(true) { reposition(hwnd); }
                return LRESULT(0);
            }
            WM_STYLECHANGING if wparam.0 as i32 == GWL_EXSTYLE.0 => {
                let style = &mut *(lparam.0 as *mut STYLESTRUCT);
                style.styleNew = pinned_ex_style(style.styleNew, typing(hwnd));
            }
            WM_MOUSEACTIVATE if !typing(hwnd) => return LRESULT(MA_NOACTIVATE as isize),
            CALLBACK_MSG => match wparam.0 as u32 {
                ABN_POSCHANGED => schedule(hwnd, false),
                ABN_FULLSCREENAPP => {
                    // Vijver's own Settings counts as one: not while it's open (set_covered).
                    let on = lparam.0 != 0;
                    let changed = with_bar(hwnd, |bar| {
                        bar.settings.is_none() && std::mem::replace(&mut bar.fullscreen, on) != on
                    });
                    if changed == Some(true) { schedule(hwnd, false); }
                }
                _ => {}
            },
            WM_WINDOWPOSCHANGED => {
                let mut abd = data(hwnd);
                SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut abd);
            }
            WM_SETTINGCHANGE => match wparam.0 as u32 {
                x if x == SPI_SETDESKWALLPAPER.0 => {
                    if let Some(n) = NOTIFY.get() {
                        n(Notice::WallpaperChanged);
                    }
                }
                x if x == SPI_SETWORKAREA.0 => {}
                _ => {}
            },
            WM_DISPLAYCHANGE => {
                let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                schedule(hwnd, true);
                if let Some(n) = NOTIFY.get() {
                    n(Notice::DisplayChanged);
                }
                return result;
            }
            WM_DPICHANGED => {
                // Let the toolkit apply the suggested rect first, then restore our geometry.
                let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                schedule(hwnd, false);
                return result;
            }
            WM_NCDESTROY => detach(hwnd),
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

/// Whether Windows reported a fullscreen app on the screen named `device` (any thread).
pub fn is_fullscreen_on(device: &str) -> bool {
    let keys: Vec<isize> = BARS.lock().unwrap().as_ref().map(|b| b.keys().copied().collect()).unwrap_or_default();
    keys.into_iter().any(|k| {
        let hwnd = HWND(k as *mut _);
        crate::win::monitor_device(hwnd) == device && is_fullscreen(hwnd)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docked_appbars_stop_notifying_each_other_once_the_work_areas_settle() {
        // Model the laptop and the monitor above it, both at 150%. Every
        // ABM_SETPOS sends ABN_POSCHANGED back to both windows, even for
        // unchanged rectangles. An unconditional commit never empties the queue.
        let mut bars = [Reflow::default(), Reflow::default()];
        let mut requests = [
            RECT { left: 0, top: 0, right: 249, bottom: 1800 },
            RECT { left: 174, top: -1600, right: 423, bottom: 0 },
        ];
        let settle = |bars: &mut [Reflow; 2], requests: [RECT; 2]| {
            let mut commits = [0; 2];
            for _ in 0..8 {
                let Some(i) = bars.iter().position(|bar| bar.queued) else { return commits };
                assert!(bars[i].begin());
                let next = negotiate(bars[i].last, ABE_LEFT, requests[i], || {
                    commits[i] += 1;
                    for bar in &mut *bars { bar.schedule(false); }
                    Some(requests[i])
                });
                bars[i].last = next;
            }
            panic!("AppBars are still notifying one another");
        };
        for bar in &mut bars { bar.schedule(false); }
        assert_eq!(settle(&mut bars, requests), [1, 1]);
        for _ in 0..10_000 { bars[0].schedule(false); }
        assert_eq!(settle(&mut bars, requests), [0, 0]);
        requests[1].right = requests[1].left + 87;
        bars[1].schedule(false);
        assert_eq!(settle(&mut bars, requests), [0, 1]);
        // A shell restart loses the reservations even if the bounds match.
        for bar in &mut bars { bar.schedule(true); }
        assert_eq!(settle(&mut bars, requests), [1, 1]);
    }

    #[test]
    fn notifications_coalesce_without_losing_recovery_or_reentrant_requests() {
        let rect = RECT { right: 166, bottom: 900, ..Default::default() };
        let mut bar = Reflow::default();
        bar.last = negotiate(None, ABE_LEFT, rect, || Some(rect));
        assert!(bar.schedule(false));
        assert!(!bar.schedule(true));
        assert!(!bar.schedule(false));
        assert!(bar.begin());
        assert!(bar.last.is_none());
        assert!(!bar.begin()); // stale timer
        bar.last = negotiate(None, ABE_LEFT, rect, || {
            assert!(bar.schedule(false)); // callback during ABM_SETPOS
            Some(rect)
        });
        assert!(bar.begin());
        assert!(bar.last.is_some());
    }

    #[test]
    fn reuse_the_shell_adjusted_rect_and_retry_failed_reservations() {
        let requested = RECT { right: 166, bottom: 900, ..Default::default() };
        let accepted = RECT { bottom: 860, ..requested };
        let failed = negotiate(None, ABE_LEFT, requested, || None);
        assert!(failed.is_none());
        let last = negotiate(failed, ABE_LEFT, requested, || Some(accepted));
        let next = negotiate(last, ABE_LEFT, requested, || panic!("duplicate reservation")).unwrap();
        assert_eq!(next.accepted, accepted);
        let other = windows::Win32::UI::Shell::ABE_RIGHT;
        assert_eq!(negotiate(last, other, requested, || Some(requested)).unwrap().edge, other);
    }

    #[test]
    fn steady_windows_do_nothing_and_fullscreen_only_changes_stacking() {
        let rc = RECT { right: 166, bottom: 900, ..Default::default() };
        for topmost in [true, false] {
            assert_eq!(window_update(Some(rc), rc, topmost, topmost), None);
            assert_eq!(window_update(Some(rc), rc, topmost, !topmost), Some(SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE));
            assert_eq!(window_update(Some(RECT::default()), rc, topmost, topmost), Some(SWP_NOACTIVATE | SWP_NOZORDER));
        }
    }

    #[test]
    fn reservations_rescale_after_resume_and_display_reconnection() {
        let left = RECT { left: -1920, top: -200, right: 0, bottom: 880 };
        let primary = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        for collapsed in [false, true] {
            let width = crate::app::reserved_width(collapsed) as f64;
            for (screen, dpi, scale) in [(left, 144, 1.5), (primary, 96, 1.0), (primary, 0, 1.0), (left, 192, 2.0)] {
                let r = reservation(screen, width, dpi, false);
                let other = reservation(screen, width, dpi, true);
                assert_eq!(other.right, screen.right);
                assert_eq!(other.left, screen.right - (width * scale).round() as i32);
                assert_eq!((r.left, r.top, r.bottom), (screen.left, screen.top, screen.bottom));
                assert_eq!(r.right - r.left, (width * scale).round() as i32);
            }
        }
    }

    #[test]
    fn handles_explorer_recreation_and_resume_only() {
        assert!(needs_recovery(0xc123, 0, 0xc123));
        assert!(needs_recovery(WM_POWERBROADCAST, 18, 0xc123));
        assert!(needs_recovery(WM_POWERBROADCAST, 7, 0xc123));
        assert!(!needs_recovery(WM_POWERBROADCAST, 4, 0xc123));
        assert!(!needs_recovery(0, 0, 0));
        assert!(!needs_recovery(WM_DISPLAYCHANGE, 18, 0xc123));
    }
}
