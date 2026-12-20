//! The Windows virtual desktops adapter, for when no tiling WM runs. Desktops are
//! workspaces, shown on every screen with the windows on that screen.
//!
//! - Desktops, their order and names, and the current one: the registry
//!   (`Explorer\VirtualDesktops`: `VirtualDesktopIDs`, `CurrentVirtualDesktop`,
//!   `Desktops\{id}\Name`), which Explorer keeps up to date.
//! - Which desktop a window is on: `IVirtualDesktopManager::GetWindowDesktopId`, the
//!   documented part of the virtual desktop API.
//! - Switching: bringing a window on that desktop to the front (Windows follows it there),
//!   or for an empty desktop Ctrl+Win+Left/Right; a new desktop is Ctrl+Win+D. Windows
//!   has no documented way to move another app's window to a desktop, so the minimap
//!   doesn't drag here.
//!
//! Polled a few times a second while it's the adapter in use.

use super::{MonitorSnap, Snapshot, WorkspaceSnap};
use std::collections::HashMap;
use std::mem::size_of;
use std::time::Duration;
use windows::core::{BOOL, GUID, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_SZ};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_D, VK_LEFT, VK_LWIN, VK_RIGHT,
};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
const POLL: Duration = Duration::from_millis(400);
/// `DWM_CLOAKED_SHELL`: the shell hides it (it's on another desktop).
const CLOAKED_SHELL: u32 = 2;

fn registry_binary(key: &str, value: &str) -> Vec<u8> {
    let (key, value) = (HSTRING::from(key), HSTRING::from(value));
    let mut len = 0u32;
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, &key, &value, RRF_RT_REG_BINARY, None, None, Some(&mut len)).is_err() || len == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u8; len as usize];
        if RegGetValueW(HKEY_CURRENT_USER, &key, &value, RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)).is_err() {
            return Vec::new();
        }
        buf.truncate(len as usize);
        buf
    }
}

fn registry_string(key: &str, value: &str) -> Option<String> {
    let (key, value) = (HSTRING::from(key), HSTRING::from(value));
    let mut buf = [0u16; 260];
    let mut len = (buf.len() * 2) as u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) }.ok().ok()?;
    let s = String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]);
    (!s.trim().is_empty()).then_some(s)
}

/// GUIDs as the registry stores them: 16 bytes each, in memory layout.
fn guids(bytes: &[u8]) -> Vec<GUID> {
    bytes
        .chunks_exact(16)
        .map(|b| {
            GUID::from_values(
                u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                u16::from_le_bytes([b[4], b[5]]),
                u16::from_le_bytes([b[6], b[7]]),
                [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]],
            )
        })
        .collect()
}

struct Desktop {
    id: GUID,
    name: Option<String>,
}

/// The desktops in order, and the index of the current one.
fn desktops() -> (Vec<Desktop>, usize) {
    let ids = guids(&registry_binary(KEY, "VirtualDesktopIDs"));
    let current = guids(&registry_binary(KEY, "CurrentVirtualDesktop")).first().copied();
    let list: Vec<Desktop> = ids.into_iter().map(|id| Desktop { id, name: registry_string(&format!(r"{KEY}\Desktops\{{{id:?}}}"), "Name") }).collect();
    let active = current.and_then(|c| list.iter().position(|d| d.id == c)).unwrap_or(0);
    (list, active)
}

/// The windows the taskbar would show (Alt+Tab's), on any desktop: visible, unowned, not
/// a tool window, titled, and either shown or hidden only by the desktop switch. In
/// z-order, top first. Vijver's own windows are left out.
fn app_windows() -> Vec<isize> {
    unsafe extern "system" fn visit(h: HWND, lp: LPARAM) -> BOOL {
        let out = unsafe { &mut *(lp.0 as *mut Vec<isize>) };
        unsafe {
            if !IsWindowVisible(h).as_bool() || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
                return true.into();
            }
            if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
                return true.into();
            }
        }
        if crate::services::win::pid(h) == std::process::id() || crate::services::win::title(h.0 as isize).is_empty() {
            return true.into();
        }
        let mut class = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut class) } as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return true.into();
        }
        let mut cloaked = 0u32;
        let _ = unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), size_of::<u32>() as u32) };
        if cloaked == 0 || cloaked == CLOAKED_SHELL {
            out.push(h.0 as isize);
        }
        true.into()
    }
    let mut out = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut out as *mut Vec<isize> as isize));
    }
    out
}

pub(super) fn monitors() -> Vec<String> {
    unsafe extern "system" fn visit(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
        let out = unsafe { &mut *(lp.0 as *mut Vec<String>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(m, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) }.as_bool() {
            let n = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
            out.push(String::from_utf16_lossy(&info.szDevice[..n]));
        }
        true.into()
    }
    let mut out = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(visit), LPARAM(&mut out as *mut Vec<String> as isize));
    }
    out
}

fn manager() -> Option<IVirtualDesktopManager> {
    unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL).ok() }
}

/// Each window's desktop and screen, in z-order.
fn placed(manager: &IVirtualDesktopManager) -> Vec<(isize, GUID, String)> {
    app_windows()
        .into_iter()
        .filter_map(|h| {
            let id = unsafe { manager.GetWindowDesktopId(crate::services::win::hwnd(h)) }.ok()?;
            (id != GUID::zeroed()).then(|| (h, id, crate::win::monitor_device(crate::services::win::hwnd(h))))
        })
        .collect()
}

/// The snapshot: every desktop on every screen (and one past the last, to start a new
/// one from), each screen's windows in the order they first showed up, so icons don't
/// jump around as focus changes.
fn snapshot(manager: &IVirtualDesktopManager, seen: &mut HashMap<isize, u64>, next: &mut u64) -> Snapshot {
    let (desktops, active) = desktops();
    let mut windows = placed(manager);
    seen.retain(|h, _| windows.iter().any(|(w, _, _)| w == h));
    for (h, _, _) in &windows {
        seen.entry(*h).or_insert_with(|| {
            *next += 1;
            *next
        });
    }
    windows.sort_by_key(|(h, _, _)| seen[h]);
    let foreground = unsafe { GetForegroundWindow() }.0 as isize;
    let focused_window = windows.iter().any(|(h, _, _)| *h == foreground).then_some(foreground);
    let mut screens = monitors();
    if screens.is_empty() {
        screens.push(String::new());
    }
    let focused_monitor = focused_window.map(|h| crate::win::monitor_device(crate::services::win::hwnd(h))).unwrap_or_else(|| screens[0].clone());
    let monitors = screens
        .iter()
        .map(|device| {
            let mut workspaces: Vec<WorkspaceSnap> = desktops
                .iter()
                .enumerate()
                .map(|(i, d)| WorkspaceSnap {
                    index: i,
                    name: d.name.clone(),
                    kept: true,
                    windows: windows.iter().filter(|(_, id, dev)| *id == d.id && dev == device).map(|(h, _, _)| (*h, false)).collect(),
                })
                .collect();
            workspaces.push(WorkspaceSnap { index: desktops.len(), ..Default::default() });
            MonitorSnap { device: device.clone(), active, workspaces }
        })
        .collect();
    Snapshot { focused_monitor, focused_window, monitors }
}

static RECONNECT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Explorer and power notifications arrive on the UI thread. Recreate the COM
/// object on its own thread, once even if multiple sidebars received the event.
pub fn reconnect() {
    RECONNECT.store(true, std::sync::atomic::Ordering::Release);
}

fn connection<T>(slot: &mut Option<T>, refresh: bool, connect: impl FnOnce() -> Option<T>) -> Option<&T> {
    if refresh || slot.is_none() { *slot = connect(); }
    slot.as_ref()
}

pub fn run(generation: u64) {
    use windows::Win32::System::Com::CoUninitialize;
    let mut seen = HashMap::new();
    let mut next = 0;
    let mut active = None;
    let mut initialized = false;
    while super::current(generation) {
        if !initialized {
            initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        }
        let refresh = RECONNECT.swap(false, std::sync::atomic::Ordering::AcqRel);
        if initialized && let Some(desktops) = connection(&mut active, refresh, manager) {
            let s = snapshot(desktops, &mut seen, &mut next);
            super::publish(generation, s);
            std::thread::sleep(POLL);
        } else {
            super::unavailable(generation);
            std::thread::sleep(Duration::from_secs(2));
        }
    }
    drop(active);
    if initialized { unsafe { CoUninitialize() }; }
}

// ---------- commands ----------

fn keys(chord: &[VIRTUAL_KEY], key: VIRTUAL_KEY, times: usize) {
    let input = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } },
    };
    let mut inputs: Vec<INPUT> = chord.iter().map(|k| input(*k, false)).collect();
    for _ in 0..times {
        inputs.push(input(key, false));
        inputs.push(input(key, true));
    }
    inputs.extend(chord.iter().rev().map(|k| input(*k, true)));
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Switch to desktop `index`, or start a new one for the index past the last.
pub fn focus_workspace(index: usize) -> Result<(), String> {
    let (list, active) = desktops();
    if index == active {
        return Ok(());
    }
    if index >= list.len() {
        keys(&[VK_CONTROL, VK_LWIN], VK_D, 1);
        return Ok(());
    }
    // The top window there: Windows switches to the desktop of the window it brings
    // to the front.
    let target = list[index].id;
    let top = manager().and_then(|m| placed(&m).into_iter().find(|(_, id, _)| *id == target).map(|(h, _, _)| h));
    if let Some(h) = top {
        if crate::services::win::foreground(h) {
            std::thread::sleep(Duration::from_millis(120));
            if desktops().1 == index {
                return Ok(());
            }
        }
    }
    let (_, active) = desktops();
    let (key, times) = if index > active { (VK_RIGHT, index - active) } else { (VK_LEFT, active - index) };
    keys(&[VK_CONTROL, VK_LWIN], key, times);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an interactive Windows desktop"]
    fn live_windows_desktops() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        let s = snapshot(&manager().unwrap(), &mut HashMap::new(), &mut 0);
        super::super::assert_live_snapshot(&s);
        // Recreate the COM connection as the Explorer recovery path does.
        let reconnected = snapshot(&manager().unwrap(), &mut HashMap::new(), &mut 0);
        super::super::assert_live_snapshot(&reconnected);
        assert_eq!(s.monitors.len(), reconnected.monitors.len());
        eprintln!("Windows desktops on {} monitor(s)", s.monitors.len());
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }

    #[test]
    fn retries_missing_manager_and_reconnects_after_explorer_restart() {
        let mut slot = None;
        assert_eq!(connection(&mut slot, false, || None), None);
        assert_eq!(connection(&mut slot, false, || Some(1)), Some(&1));
        assert_eq!(connection(&mut slot, false, || panic!("still connected")), Some(&1));
        assert_eq!(connection(&mut slot, true, || None), None);
        assert_eq!(connection(&mut slot, false, || Some(2)), Some(&2));
    }

    #[test]
    fn reads_desktop_ids_as_the_registry_stores_them() {
        let bytes = [0x85, 0x85, 0x1D, 0xFF, 0xDA, 0x5E, 0x97, 0x47, 0x8A, 0x3B, 0x65, 0xBA, 0xCA, 0x4D, 0xD1, 0x48];
        let ids = guids(&bytes);
        assert_eq!(format!("{:?}", ids[0]), "FF1D8585-5EDA-4797-8A3B-65BACA4DD148");
        assert!(guids(&bytes[..10]).is_empty());
    }
}
