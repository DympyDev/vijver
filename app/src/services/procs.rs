//! Process helpers: every running process with its parent and exe name (ToolHelp
//! snapshot), for the window-manager adapters to tell which one runs.

use std::collections::HashMap;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

/// Return the lowest index in `targets` whose exe name is currently running, without
/// allocating a HashMap or per-process Strings.
pub fn first_running(targets: &[&str]) -> Option<usize> {
    let mut best: Option<usize> = None;
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return None };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let name = &e.szExeFile[..len];
            let limit = best.unwrap_or(targets.len());
            for (i, target) in targets[..limit].iter().enumerate() {
                if name.len() == target.len()
                    && name.iter().zip(target.bytes()).all(|(&w, b)| w <= 0x7F && (w as u8).eq_ignore_ascii_case(&b))
                {
                    best = Some(i);
                    break;
                }
            }
            if best == Some(0) {
                break;
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    best
}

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
