//! Small Win32 helpers shared by services: window title/process, AUMIDs, foregrounding.

use std::mem::size_of;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, TRUE};
use windows::Win32::System::Com::{COINIT, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

/// RAII COM guard: calls `CoUninitialize` on drop only if `CoInitializeEx` succeeded
/// (S_OK or S_FALSE), avoiding apartment leaks on shared blocking worker threads.
pub struct ComGuard(bool);

impl ComGuard {
    pub fn sta() -> Self {
        Self::init(COINIT_APARTMENTTHREADED)
    }

    pub fn mta() -> Self {
        Self::init(COINIT_MULTITHREADED)
    }

    fn init(mode: COINIT) -> Self {
        // SAFETY: paired with `CoUninitialize` in Drop iff this call succeeded.
        let ok = unsafe { CoInitializeEx(None, mode) }.is_ok();
        Self(ok)
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: matched to the successful `CoInitializeEx` in `Self::init`.
            unsafe { CoUninitialize() };
        }
    }
}
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumChildWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

pub fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

pub fn is_window(h: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(h))).as_bool() }
}

pub fn title(h: isize) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd(h), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn pid(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok().map(|_| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// AUMID of a packaged (MSIX/UWP) process.
fn process_aumid(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let rc = GetApplicationUserModelId(process, &mut len, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(process);
        (rc.0 == 0 && len > 1).then(|| String::from_utf16_lossy(&buf[..len as usize - 1]))
    }
}

/// AUMID explicitly set on a window (Chrome/Edge PWAs, many modern apps).
fn window_aumid(h: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let s = value.to_string();
        (!s.is_empty()).then_some(s)
    }
}

/// UWP apps live in an ApplicationFrameHost.exe frame; the app's own process owns a child window.
fn frame_child_pid(h: HWND) -> Option<u32> {
    let host = pid(h);
    let mut found: (u32, u32) = (host, 0);
    unsafe extern "system" fn visit(child: HWND, data: LPARAM) -> windows::core::BOOL {
        let found = unsafe { &mut *(data.0 as *mut (u32, u32)) };
        let p = pid(child);
        if p != found.0 {
            found.1 = p;
            return false.into();
        }
        TRUE
    }
    unsafe {
        let _ = EnumChildWindows(Some(h), Some(visit), LPARAM(&mut found as *mut _ as isize));
    }
    (found.1 != 0).then_some(found.1)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppIdentity {
    /// Executable path of the process that really owns the window.
    pub exe: String,
    /// Short app name for tooltips ("Telegram", "chrome").
    pub app: String,
    /// Key for `app_icon`: "aumid:<id>" or "exe:<path>".
    pub icon_key: String,
}

pub fn identity(h: isize) -> AppIdentity {
    let w = hwnd(h);
    let mut owner = pid(w);
    let mut exe = process_path(owner).unwrap_or_default();
    if exe.to_ascii_lowercase().ends_with("applicationframehost.exe") {
        if let Some(child) = frame_child_pid(w) {
            owner = child;
            exe = process_path(owner).unwrap_or(exe);
        }
    }
    let aumid = window_aumid(w).or_else(|| process_aumid(owner));
    let app = std::path::Path::new(&exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let icon_key = match aumid {
        Some(id) => format!("aumid:{id}"),
        None => format!("exe:{exe}"),
    };
    crate::services::icons::remember_exe(&icon_key, &exe);
    AppIdentity { exe, app, icon_key }
}

/// Bring a window to the front. Windows only lets the process that received the last
/// input do this; the sidebar click normally qualifies, sharing the foreground thread's
/// input state covers most other cases, and a no-op mouse input the rest. Never a
/// synthetic key: an Alt tap reaches the app and opens its menu bar or key tips.
pub fn foreground(h: isize) -> bool {
    let w = hwnd(h);
    unsafe {
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        if SetForegroundWindow(w).as_bool() && GetForegroundWindow() == w {
            return true;
        }
        // Share the current foreground thread's input state for a moment; Windows then
        // lets this thread move the foreground. No synthetic keys, so nothing reaches
        // the app (an Alt tap opens a focused app's menu bar).
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        if fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool() {
            let _ = BringWindowToTop(w);
            let _ = SetForegroundWindow(w);
            let _ = AttachThreadInput(me, fg_thread, false);
            if GetForegroundWindow() == w {
                log::debug!("foreground: via AttachThreadInput");
                return true;
            }
        }
        // Last resort: a mouse input that moves nothing makes this process the last to get
        // input, which is what Windows asks of the one moving the foreground (PowerToys
        // does the same). It reaches no app, unlike the Alt tap this used to be.
        let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
        SendInput(&[nothing], size_of::<INPUT>() as i32);
        let _ = BringWindowToTop(w);
        let _ = SetForegroundWindow(w);
        let ok = GetForegroundWindow() == w;
        log::info!("foreground: through a no-op input ({})", if ok { "done" } else { "Windows refused" });
        ok
    }
}
