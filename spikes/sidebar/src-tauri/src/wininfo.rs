//! Window details LeopardWM's stream doesn't carry for non-focused windows,
//! plus focus-by-hwnd (LeopardWM 0.3.3 has no `focus --id`).

use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsWindow, SetForegroundWindow,
};

#[derive(serde::Serialize)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,
    pub exe: String,
    pub alive: bool,
}

pub fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

fn exe_path(h: HWND) -> String {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        if ok.is_ok() { String::from_utf16_lossy(&buf[..len as usize]) } else { String::new() }
    }
}

pub fn info(h: isize) -> WindowInfo {
    let w = hwnd(h);
    unsafe {
        let alive = IsWindow(Some(w)).as_bool();
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(w, &mut buf);
        WindowInfo {
            hwnd: h,
            title: String::from_utf16_lossy(&buf[..n.max(0) as usize]),
            exe: if alive { exe_path(w) } else { String::new() },
            alive,
        }
    }
}

/// Returns whether the window ended up in the foreground.
pub fn focus(h: isize) -> bool {
    let w = hwnd(h);
    unsafe {
        let _ = SetForegroundWindow(w);
        GetForegroundWindow() == w
    }
}
