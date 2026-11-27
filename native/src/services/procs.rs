//! Process helpers: a process's parent chain (ToolHelp snapshot) and the visible
//! top-level window a process owns. Used to find the window hosting a Claude Code
//! session (its terminal, editor or the Claude desktop app).

use std::collections::HashMap;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible, GW_OWNER,
};
use windows::core::BOOL;

/// pid → (parent pid, exe name) for every running process.
pub fn table() -> HashMap<u32, (u32, String)> {
    let mut out = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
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
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut f as *mut Find as isize));
    }
    f.found
}
