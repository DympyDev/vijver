//! "Add Vijver to PATH" (`[startup] path`): Vijver's folder in the current user's
//! `Path` (`HKCU\Environment`, no admin), so `vijver ipc …` and `vijver widget …` work
//! in any new terminal. Vijver is a portable folder, so like Start with Windows this is
//! applied at every start: a moved copy puts its own folder there and takes out the one
//! it wrote before (remembered in `%LOCALAPPDATA%\vijver\path-entry.txt`). Off takes
//! its folder out again. Other entries, their order and the value's type (`REG_EXPAND_SZ`
//! keeps `%USERPROFILE%`-style entries working) stay as they are.
//!
//! A debug build leaves `Path` alone: its folder is Cargo's `target\debug`.

use std::path::{Path, PathBuf};

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW,
};
use windows::core::HSTRING;

const ENVIRONMENT: &str = "Environment";

fn same(a: &str, b: &str) -> bool {
    a.trim().trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.trim().trim_end_matches(['\\', '/']))
}

/// `path` (a `;`-separated list) with `dir` in it or not, as `on` says, and without
/// `previous` (the folder an earlier copy wrote, if it's another one). None when
/// nothing changes.
pub fn edited(path: &str, dir: &str, previous: Option<&str>, on: bool) -> Option<String> {
    let mut entries: Vec<&str> = path.split(';').filter(|e| !e.trim().is_empty()).collect();
    let before = entries.len();
    let had = entries.iter().any(|e| same(e, dir));
    entries.retain(|e| !previous.is_some_and(|p| !same(p, dir) && same(e, p)));
    let mut changed = entries.len() != before;
    if on && !had {
        entries.push(dir);
        changed = true;
    } else if !on && had {
        entries.retain(|e| !same(e, dir));
        changed = true;
    }
    changed.then(|| entries.join(";"))
}

fn remembered_file() -> PathBuf {
    crate::paths::local_dir().join("path-entry.txt")
}

/// The user's `Path` under `key` (`Environment`), unexpanded, and whether it's
/// `REG_EXPAND_SZ`. None when there's none yet.
fn read(root: HKEY, key: &str) -> Option<(String, bool)> {
    let key = HSTRING::from(key);
    let name = HSTRING::from("Path");
    let mut kind = REG_VALUE_TYPE(0);
    let mut len = 0u32;
    // SAFETY: a size query, then a read into a buffer of that size.
    unsafe {
        RegGetValueW(root, &key, &name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, Some(&mut kind), None, Some(&mut len)).ok().ok()?;
        let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
        let mut len = (buf.len() * 2) as u32;
        RegGetValueW(root, &key, &name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, Some(&mut kind), Some(buf.as_mut_ptr().cast()), Some(&mut len))
            .ok()
            .ok()?;
        let text = String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]);
        Some((text, kind == REG_EXPAND_SZ))
    }
}

fn write(root: HKEY, key: &str, value: &str, expand: bool) -> Result<(), String> {
    let key = HSTRING::from(key);
    let value = HSTRING::from(value);
    // SAFETY: the string's UTF-16 with its terminator, alive for the call.
    unsafe {
        let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, (value.len() + 1) * 2);
        let kind = if expand { REG_EXPAND_SZ } else { REG_SZ };
        RegSetKeyValueW(root, &key, &HSTRING::from("Path"), kind.0, Some(bytes.as_ptr().cast()), bytes.len() as u32).ok().map_err(|e| e.to_string())
    }
}

/// New terminals and Explorer read the environment again.
fn announce() {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};
    let area = HSTRING::from(ENVIRONMENT);
    // SAFETY: a broadcast with a string that outlives the (time-limited) call.
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(area.as_ptr() as isize), SMTO_ABORTIFHUNG, 1000, None);
    }
}

/// Put `dir` in (or take it out of) the `Path` under `key`, taking out `previous`.
/// Whether it changed anything.
fn apply_in(root: HKEY, key: &str, dir: &Path, previous: Option<&str>, on: bool) -> Result<bool, String> {
    let (path, expand) = read(root, key).unwrap_or_default();
    let dir = dir.to_string_lossy();
    match edited(&path, &dir, previous, on) {
        Some(new) => write(root, key, &new, expand || path.is_empty()).map(|()| true),
        None => Ok(false),
    }
}

/// Follow `[startup] path` (off the UI thread).
pub fn apply(on: bool) {
    if cfg!(debug_assertions) {
        log::info!("path {on}: a debug build leaves Path alone");
        return;
    }
    let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else { return };
    let previous = std::fs::read_to_string(remembered_file()).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    match apply_in(HKEY_CURRENT_USER, ENVIRONMENT, &dir, previous.as_deref(), on) {
        Ok(changed) => {
            if on {
                let _ = std::fs::create_dir_all(crate::paths::local_dir());
                let _ = std::fs::write(remembered_file(), dir.to_string_lossy().as_bytes());
            } else if previous.is_some() {
                let _ = std::fs::remove_file(remembered_file());
            }
            if changed {
                log::info!("path: {} {}", if on { "added" } else { "removed" }, dir.display());
                announce();
            }
        }
        Err(e) => log::warn!("path: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_once_and_keeps_the_rest() {
        let p = r"C:\Windows;%USERPROFILE%\bin";
        assert_eq!(edited(p, r"D:\Tools\Vijver", None, true).as_deref(), Some(r"C:\Windows;%USERPROFILE%\bin;D:\Tools\Vijver"));
        assert_eq!(edited(r"C:\Windows;d:\tools\vijver\", r"D:\Tools\Vijver", None, true), None);
        assert_eq!(edited("", r"D:\Vijver", None, true).as_deref(), Some(r"D:\Vijver"));
    }

    #[test]
    fn follows_a_moved_folder_and_removes_on_off() {
        let p = r"C:\Windows;C:\Old\Vijver;C:\Other";
        assert_eq!(edited(p, r"D:\New\Vijver", Some(r"C:\Old\Vijver"), true).as_deref(), Some(r"C:\Windows;C:\Other;D:\New\Vijver"));
        assert_eq!(edited(r"C:\Windows;D:\Vijver;;C:\Other", r"D:\Vijver", None, false).as_deref(), Some(r"C:\Windows;C:\Other"));
        assert_eq!(edited(r"C:\Windows", r"D:\Vijver", None, false), None);
    }

    #[test]
    fn writes_the_registry_value() {
        // A key of its own under HKCU\Software, removed afterwards: the user's Path
        // isn't touched.
        let key = r"Software\VijverPathTest";
        let root = HKEY_CURRENT_USER;
        write(root, key, r"C:\Windows;%USERPROFILE%\bin", true).unwrap();
        assert!(apply_in(root, key, Path::new(r"D:\Vijver"), None, true).unwrap());
        assert_eq!(read(root, key), Some((r"C:\Windows;%USERPROFILE%\bin;D:\Vijver".to_string(), true)));
        assert!(!apply_in(root, key, Path::new(r"D:\Vijver"), None, true).unwrap());
        assert!(apply_in(root, key, Path::new(r"D:\Vijver"), None, false).unwrap());
        assert_eq!(read(root, key).map(|r| r.0).as_deref(), Some(r"C:\Windows;%USERPROFILE%\bin"));
        // SAFETY: removes the test key made above.
        unsafe {
            let _ = windows::Win32::System::Registry::RegDeleteTreeW(root, &HSTRING::from(key));
            let _ = windows::Win32::System::Registry::RegDeleteKeyW(root, &HSTRING::from(key));
        }
    }
}
