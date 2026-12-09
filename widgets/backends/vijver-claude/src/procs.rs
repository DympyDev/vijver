//! Processes and windows: a process's parent chain (ToolHelp snapshot), the visible
//! top-level window a process owns, and bringing a window to the front. Used to find
//! the window hosting a Claude Code session (its terminal, editor or the Claude app).

use std::collections::HashMap;
use std::mem::size_of;

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GW_OWNER, GetForegroundWindow, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SW_RESTORE, SetForegroundWindow, ShowWindow,
};
use windows::core::BOOL;

/// pid → (parent pid, exe name) for every running process.
pub fn table() -> HashMap<u32, (u32, String)> {
    let mut out = HashMap::new();
    // SAFETY: a snapshot walked with a correctly sized entry, then closed.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            out.insert(e.th32ProcessID, (e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// The parents of `pid`, nearest first, as (pid, exe name); at most `max`.
pub fn ancestors(pid: u32, max: usize) -> Vec<(u32, String)> {
    let t = table();
    let mut out = Vec::new();
    let mut cur = t.get(&pid).map(|(p, _)| *p);
    while let Some(p) = cur {
        if p == 0 || out.len() >= max || out.iter().any(|(q, _)| *q == p) {
            break;
        }
        let Some((parent, name)) = t.get(&p) else { break };
        out.push((p, name.clone()));
        cur = Some(*parent);
    }
    out
}

/// A visible, unowned, titled top-level window of `pid` (its main window), as a raw handle.
pub fn main_window(pid: u32) -> Option<isize> {
    struct Find {
        pid: u32,
        found: Option<isize>,
    }
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        // SAFETY: `lp` is the `Find` below, alive for the enumeration.
        unsafe {
            let f = &mut *(lp.0 as *mut Find);
            let mut owner_pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut owner_pid));
            let unowned = GetWindow(h, GW_OWNER).map_or(true, |o| o.is_invalid());
            if owner_pid == f.pid && IsWindowVisible(h).as_bool() && unowned && GetWindowTextLengthW(h) > 0 {
                f.found = Some(h.0 as isize);
                return BOOL(0); // stop
            }
            BOOL(1)
        }
    }
    let mut f = Find { pid, found: None };
    // SAFETY: the callback only reads windows and writes `f`.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut f as *mut Find as isize));
    }
    f.found
}

/// Bring window `h` to the front (restored if minimized). Windows lets the process
/// that got the last input do that; this one runs behind Vijver, so it shares the
/// foreground thread's input state for a moment, and as a last resort sends a mouse
/// input that moves nothing (never a key, which would reach the window).
pub fn foreground(h: isize) -> bool {
    let w = HWND(h as *mut _);
    // SAFETY: plain window calls on a handle that may have gone (they fail then).
    unsafe {
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        if SetForegroundWindow(w).as_bool() && GetForegroundWindow() == w {
            return true;
        }
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        if fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool() {
            let _ = BringWindowToTop(w);
            let _ = SetForegroundWindow(w);
            let _ = AttachThreadInput(me, fg_thread, false);
            if GetForegroundWindow() == w {
                return true;
            }
        }
        // A mouse input that moves nothing makes this process the last to get input, which
        // is what Windows asks of the one moving the foreground. Not an Alt tap: that
        // reaches the session's window and opens its menu bar.
        let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
        SendInput(&[nothing], size_of::<INPUT>() as i32);
        let _ = BringWindowToTop(w);
        let _ = SetForegroundWindow(w);
        GetForegroundWindow() == w
    }
}
