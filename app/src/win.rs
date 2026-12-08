//! Small Win32 helpers NSH doesn't cover.

use std::mem::size_of;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, GetWindowThreadProcessId};
use windows::core::BOOL;

/// The top-level window of this process titled `title`. NSH keeps its HWNDs to
/// itself, so the sidebars find theirs by a unique title.
pub fn find_own_window(title: &str) -> Option<HWND> {
    struct Search<'a> {
        title: &'a str,
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(lparam.0 as *mut Search);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == search.pid {
                let mut buf = [0u16; 256];
                let n = GetWindowTextW(hwnd, &mut buf) as usize;
                if String::from_utf16_lossy(&buf[..n]) == search.title {
                    search.found = Some(hwnd);
                    return BOOL(0);
                }
            }
            BOOL(1)
        }
    }
    let mut search = Search { title, pid: unsafe { GetCurrentProcessId() }, found: None };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize));
    }
    search.found
}

pub fn monitor_rect(hwnd: HWND) -> RECT {
    unsafe {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut info);
        info.rcMonitor
    }
}

/// You just acted on Vijver: your last mouse or keyboard input came within the last
/// second, with the pointer over one of Vijver's own windows. A widget may open its panel
/// only then (a click on its card or in its panel), not from a timer while you work
/// elsewhere: a panel takes the focus.
pub fn user_just_acted_here() -> bool {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetCursorPos, GA_ROOT, WindowFromPoint};
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: plain queries into values on the stack.
    unsafe {
        if !GetLastInputInfo(&mut info).as_bool() || GetTickCount().wrapping_sub(info.dwTime) > 1000 {
            return false;
        }
        let mut at = windows::Win32::Foundation::POINT::default();
        if GetCursorPos(&mut at).is_err() {
            return false;
        }
        let under = GetAncestor(WindowFromPoint(at), GA_ROOT);
        let mut pid = 0;
        GetWindowThreadProcessId(under, Some(&mut pid));
        pid == std::process::id()
    }
}

/// Stretch `hwnd` over its whole monitor. NSH keeps an opening window inside the
/// work area, beside the sidebar's reserved strip; an overlay meant to cover the
/// sidebar too (Settings) moves itself out once it's open.
pub fn cover_monitor(hwnd: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
    let r = monitor_rect(hwnd);
    // SAFETY: a plain call on one of our own windows.
    let _ = unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) };
}

pub fn local_time_full() -> windows::Win32::Foundation::SYSTEMTIME {
    unsafe { GetLocalTime() }
}

/// The GDI device name of the window's screen (`\\.\DISPLAY1`), as LeopardWM names monitors.
pub fn monitor_device(hwnd: HWND) -> String {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFOEXW};
    unsafe {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let _ = GetMonitorInfoW(mon, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO);
        let n = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
        String::from_utf16_lossy(&info.szDevice[..n])
    }
}

// ---------- dates (calendar) ----------

/// A calendar date (proleptic Gregorian), as the calendar works with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Date {
    pub year: i32,
    pub month: u32, // 1..=12
    pub day: u32,
}

impl Date {
    pub fn today() -> Date {
        let t = local_time_full();
        Date { year: t.wYear as i32, month: t.wMonth as u32, day: t.wDay as u32 }
    }

    /// Days since 1970-01-01 (Howard Hinnant's days_from_civil).
    pub fn days(self) -> i64 {
        let y = self.year as i64 - (self.month <= 2) as i64;
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = self.month as i64;
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + self.day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    pub fn from_days(z: i64) -> Date {
        let z = z + 719468;
        let era = z.div_euclid(146097);
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        Date { year: (yoe + era * 400 + (month <= 2) as i64) as i32, month, day }
    }

    /// 0 = Monday … 6 = Sunday.
    pub fn weekday_from_monday(self) -> u32 {
        // 1970-01-01 was a Thursday (3).
        ((self.days() + 3).rem_euclid(7)) as u32
    }

    pub fn first_of_month(self) -> Date {
        Date { day: 1, ..self }
    }

    pub fn add_months(self, delta: i32) -> Date {
        let m = self.year * 12 + self.month as i32 - 1 + delta;
        Date { year: m.div_euclid(12), month: (m.rem_euclid(12) + 1) as u32, day: 1 }
    }

    pub fn same_month(self, other: Date) -> bool {
        self.year == other.year && self.month == other.month
    }

    fn systemtime(self) -> windows::Win32::Foundation::SYSTEMTIME {
        windows::Win32::Foundation::SYSTEMTIME {
            wYear: self.year as u16,
            wMonth: self.month as u16,
            wDay: self.day as u16,
            wDayOfWeek: ((self.weekday_from_monday() + 1) % 7) as u16,
            ..Default::default()
        }
    }

    /// The date in the user's language, with a Windows date picture (`MMMM`, `ddd`, `D`).
    pub fn format(self, picture: &str) -> String {
        use windows::Win32::Globalization::{GetDateFormatEx, ENUM_DATE_FORMATS_FLAGS, GetUserDefaultUILanguage, LCIDToLocaleName};
        use windows::core::{HSTRING, PCWSTR};
        let st = self.systemtime();
        let pic = HSTRING::from(picture);
        // The Windows display language (not the regional format).
        let mut locale = [0u16; 85];
        let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut locale), 0) };
        let locale = if n > 0 { PCWSTR(locale.as_ptr()) } else { PCWSTR::null() };
        let mut buf = [0u16; 128];
        let n = unsafe {
            GetDateFormatEx(locale, ENUM_DATE_FORMATS_FLAGS(0), Some(&st), &pic, Some(&mut buf), PCWSTR::null())
        };
        if n <= 1 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize - 1])
    }
}

/// `s` with its first letter upper case (Dutch and others write months lower case).
pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The foreground window, to give focus back to when a popup closes.
pub fn foreground() -> isize {
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as isize }
}

pub fn set_foreground(hwnd: isize) {
    use windows::Win32::UI::WindowsAndMessaging::{IsWindow, SetForegroundWindow};
    let h = HWND(hwnd as *mut _);
    unsafe {
        if hwnd != 0 && IsWindow(Some(h)).as_bool() {
            let _ = SetForegroundWindow(h);
        }
    }
}

/// Brings our own `hwnd` to the foreground when Windows' foreground lock would keep it
/// behind: a window shown a moment after a global hotkey, whose key-ups went to the
/// app in front, is shown inactive and the typing goes there. A no-op mouse input
/// first makes this process the last to get input (PowerToys does the same).
pub fn force_foreground(hwnd: HWND) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsWindow, SetForegroundWindow};
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() || GetForegroundWindow() == hwnd {
            return;
        }
        let input = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// The window's top left corner relative to its screen's, and its height, in points (DIPs).
pub fn offset_on_monitor(hwnd: isize) -> (f32, f32, f32) {
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let h = HWND(hwnd as *mut _);
    let mut r = RECT::default();
    unsafe {
        if GetWindowRect(h, &mut r).is_err() {
            return (0.0, 0.0, 0.0);
        }
        let m = monitor_rect(h);
        let scale = GetDpiForWindow(h).max(96) as f32 / 96.0;
        ((r.left - m.left) as f32 / scale, (r.top - m.top) as f32 / scale, (r.bottom - r.top) as f32 / scale)
    }
}

/// "14:05" / "2:05 PM" for a Unix time in ms, in the Windows time format (the regional
/// setting decides 12 or 24 hours).
pub fn time_label(unix_ms: i64) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::Globalization::{GetTimeFormatEx, TIME_FORMAT_FLAGS, TIME_NOSECONDS};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    use windows::core::PCWSTR;
    // 100 ns intervals since 1601.
    let ticks = (unix_ms as u64 + 11_644_473_600_000) * 10_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let mut buf = [0u16; 64];
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() {
            return String::new();
        }
        let n = GetTimeFormatEx(PCWSTR::null(), TIME_FORMAT_FLAGS(TIME_NOSECONDS.0), Some(&local), PCWSTR::null(), Some(&mut buf));
        if n <= 1 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize - 1])
    }
}
