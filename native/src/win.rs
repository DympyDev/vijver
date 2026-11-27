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
