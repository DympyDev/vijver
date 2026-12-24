//! "Add Vijver to PATH" (`[startup] path`): Vijver's folder in the current user's
//! `Path` (`HKCU\Environment`, no admin), so `vijver ipc …` and `vijver widget …` work
//! in any new terminal. Vijver is a portable folder, so like Start with Windows this is
//! applied at every start: a moved copy puts its own folder there and takes out the one
//! it wrote before (remembered in `%LOCALAPPDATA%\vijver\path-owned.txt`). Off takes
//! its folder out again. Other entries, their order and the value's type (`REG_EXPAND_SZ`
//! keeps `%USERPROFILE%`-style entries working) stay as they are.
//!
//! A debug build leaves `Path` alone: its folder is Cargo's `target\debug`.

use std::path::Path;

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW,
};
use windows::core::HSTRING;

const ENVIRONMENT: &str = "Environment";
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Clone, PartialEq)]
pub enum Migration {
    None,
    Offer(String),
    Removed,
    Failed(String),
}

fn same(a: &str, b: &str) -> bool {
    a.trim().trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.trim().trim_end_matches(['\\', '/']))
}

/// The changed value, if any, and whether Vijver owns the entry afterwards.
/// Only remove one exact entry we wrote. Preserve empty fields and duplicates.
fn edited(path: &str, dir: &str, previous: Option<&str>, on: bool) -> (Option<String>, bool) {
    let mut entries: Vec<&str> = if path.is_empty() { vec![] } else { path.split(';').collect() };
    if let Some(i) = previous.and_then(|p| entries.iter().rposition(|e| *e == p)) {
        if on && entries[i] == dir {
            return (None, true);
        }
        entries.remove(i);
    }
    let added = on && !entries.iter().any(|e| same(e, dir));
    if added {
        entries.push(dir);
    }
    let new = entries.join(";");
    ((new != path).then_some(new), added)
}

/// The user's `Path` under `key` (`Environment`), unexpanded, and whether it's
/// `REG_EXPAND_SZ`. None when there's none yet.
fn read(root: HKEY, key: &str) -> Result<Option<(String, bool)>, String> {
    let key = HSTRING::from(key);
    let name = HSTRING::from("Path");
    let mut kind = REG_VALUE_TYPE(0);
    let mut len = 0u32;
    // SAFETY: a size query, then a read into a buffer of that size.
    unsafe {
        let status = RegGetValueW(root, &key, &name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, Some(&mut kind), None, Some(&mut len));
        if status == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        status.ok().map_err(|e| e.to_string())?;
        let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
        let mut len = (buf.len() * 2) as u32;
        RegGetValueW(root, &key, &name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, Some(&mut kind), Some(buf.as_mut_ptr().cast()), Some(&mut len))
            .ok()
            .map_err(|e| e.to_string())?;
        let text = String::from_utf16(&buf[..(len as usize / 2).saturating_sub(1)]).map_err(|e| e.to_string())?;
        Ok(Some((text, kind == REG_EXPAND_SZ)))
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

/// Record ownership only after actually adding an entry. Older path-entry.txt
/// files also recorded pre-existing folders, so cannot prove ownership.
fn apply_in(root: HKEY, key: &str, dir: &Path, marker: &Path, on: bool) -> Result<bool, String> {
    let previous = match std::fs::read_to_string(marker) {
        Ok(p) => Some(p),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    if !on && previous.is_none() {
        return Ok(false);
    }
    let dir = dir.to_str().filter(|d| !d.contains(';')).ok_or("installation folder can't be represented in PATH")?;
    let (path, expand) = read(root, key)?.unwrap_or_else(|| (String::new(), true));
    let (new, owned) = edited(&path, dir, previous.as_deref(), on);
    if let Some(value) = &new {
        write(root, key, value, expand)?;
    }
    if owned && previous.as_deref() != Some(dir) {
        crate::paths::write_atomic(marker, dir.as_bytes(), true).map_err(|e| e.to_string())?;
    } else if !owned && previous.is_some() {
        std::fs::remove_file(marker).map_err(|e| e.to_string())?;
    }
    Ok(new.is_some())
}

/// Uninstalling an older copy must never withdraw another copy's entry.
fn remove_owned(root: HKEY, key: &str, dir: &Path, marker: &Path) -> Result<bool, String> {
    if !std::fs::read_to_string(marker).is_ok_and(|owner| dir.to_str().is_some_and(|d| same(d, &owner))) {
        return Ok(false);
    }
    apply_in(root, key, dir, marker, false)
}

pub fn uninstall() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = exe.parent() else { return };
    if let Ok(true) = remove_owned(HKEY_CURRENT_USER, ENVIRONMENT, dir, &crate::paths::local_dir().join("path-owned.txt")) {
        announce();
    }
}

/// Older portable builds remembered a folder even if it was already on
/// PATH. This is a hint for the user, never authorization to delete it.
fn legacy_entry(path: &str, dir: &Path, marker: &Path) -> Result<Option<String>, String> {
    let old = match std::fs::read_to_string(marker) {
        Ok(old) => old,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let old = old.trim();
    let folder = Path::new(old);
    if !folder.is_absolute() || folder.parent().is_none() || old.contains([';', '\n', '\r'])
        || same(old, &dir.to_string_lossy()) { return Ok(None); }
    let Some(entry) = path.split(';').find(|entry| same(entry, old)) else { return Ok(None) };
    // A junction or short name may point back at this very installation.
    if let (Ok(a), Ok(b)) = (folder.canonicalize(), dir.canonicalize()) && a == b { return Ok(None); }
    Ok(Some(entry.to_string()))
}

fn review_in(root: HKEY, key: &str, dir: &Path, marker: &Path, confirmed: Option<&str>) -> Result<Migration, String> {
    let (path, expand) = read(root, key)?.unwrap_or_default();
    let entry = legacy_entry(&path, dir, marker)?;
    let Some(expected) = confirmed else {
        return Ok(entry.map_or(Migration::None, Migration::Offer));
    };
    if entry.as_deref() != Some(expected) {
        return Err("The previous PATH entry changed. Restart Vijver to check again.".into());
    }
    // Remove one reviewed entry. Do not claim or modify the MSI's ownership marker.
    let (new, _) = edited(&path, "", Some(expected), false);
    write(root, key, &new.ok_or("PATH entry no longer present")?, expand)?;
    Ok(Migration::Removed)
}

fn publish(result: Result<Migration, String>) {
    let status = result.unwrap_or_else(|e| {
        log::warn!("path migration: {e}");
        Migration::Failed(e)
    });
    crate::hub::publish("path-migration", &status);
}

pub fn remove_legacy(expected: &str) {
    if cfg!(debug_assertions) || !super::self_update::managed() { return; }
    let _guard = LOCK.lock().unwrap();
    let result = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| {
        review_in(HKEY_CURRENT_USER, ENVIRONMENT, exe.parent().ok_or("Missing installation folder")?,
            &crate::paths::local_dir().join("path-entry.txt"), Some(expected))
    });
    if matches!(result, Ok(Migration::Removed)) { announce(); }
    publish(result);
}

/// Follow `[startup] path` (off the UI thread).
pub fn apply(on: bool) {
    if cfg!(debug_assertions) {
        log::info!("path {on}: a debug build leaves Path alone");
        return;
    }
    let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else { return };
    let _guard = LOCK.lock().unwrap();
    if crate::config::with(|c| c.startup.path) != on {
        return;
    }
    let local = crate::paths::local_dir();
    if on && let Err(e) = std::fs::create_dir_all(&local) {
        log::warn!("path: {e}");
        if super::self_update::managed() { publish(Err(e.to_string())); }
        return;
    }
    match apply_in(HKEY_CURRENT_USER, ENVIRONMENT, &dir, &local.join("path-owned.txt"), on) {
        Ok(true) => {
            log::info!("path: updated for {}", dir.display());
            announce();
        }
        Ok(false) => {}
        Err(e) => {
            log::warn!("path: {e}");
            if super::self_update::managed() { publish(Err(e)); }
            return;
        }
    }
    if super::self_update::managed() {
        publish(review_in(HKEY_CURRENT_USER, ENVIRONMENT, &dir, &local.join("path-entry.txt"), None));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_once_and_keeps_the_rest() {
        let p = r"C:\Windows;%USERPROFILE%\bin";
        assert_eq!(edited(p, r"D:\Tools\Vijver", None, true), (Some(r"C:\Windows;%USERPROFILE%\bin;D:\Tools\Vijver".into()), true));
        assert_eq!(edited(r"C:\Windows;d:\tools\vijver\", r"D:\Tools\Vijver", None, true), (None, false));
        assert_eq!(edited("", r"D:\Vijver", None, true), (Some(r"D:\Vijver".into()), true));
    }

    #[test]
    fn follows_a_moved_folder_and_removes_on_off() {
        let p = r"C:\Windows;C:\Old\Vijver;C:\Other";
        assert_eq!(edited(p, r"D:\New\Vijver", Some(r"C:\Old\Vijver"), true), (Some(r"C:\Windows;C:\Other;D:\New\Vijver".into()), true));
        assert_eq!(edited(p, r"C:\Other", Some(r"C:\Old\Vijver"), true), (Some(r"C:\Windows;C:\Other".into()), false));
        let p = r"C:\Windows;D:\Vijver;;C:\Other";
        assert_eq!(edited(p, r"D:\Vijver", None, false), (None, false));
        assert_eq!(edited(p, r"D:\Vijver", Some(r"D:\Vijver"), false), (Some(r"C:\Windows;;C:\Other".into()), false));
        assert_eq!(edited(r"C:\Tools;C:\Tools", r"C:\Tools", Some(r"C:\Tools"), false), (Some(r"C:\Tools".into()), false));
    }

    struct TestKey(String);

    impl Drop for TestKey {
        fn drop(&mut self) {
            // SAFETY: this test creates a unique key with no subkeys.
            unsafe {
                let _ = windows::Win32::System::Registry::RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(self.0.as_str()));
            }
        }
    }

    fn test_key(temp: &Path) -> TestKey {
        TestKey(format!(r"Software\{}", temp.file_name().unwrap().to_string_lossy()))
    }

    #[test]
    fn portable_path_requires_review_and_preserves_every_other_entry() {
        let temp = crate::paths::TestDir::new();
        let test = test_key(&temp);
        let marker = temp.join("path-entry.txt");
        let owned = temp.join("path-owned.txt");
        let dir = temp.join("Vijver Desktop");
        let old = temp.join("old portable");
        let old = old.to_str().unwrap();
        let original = format!(r"%USERPROFILE%\bin;;{old};C:\Other");
        let root = HKEY_CURRENT_USER;
        std::fs::write(&marker, old).unwrap();
        write(root, &test.0, &original, true).unwrap();
        assert!(apply_in(root, &test.0, &dir, &owned, true).unwrap());
        let review = |confirmation: Option<&str>| review_in(root, &test.0, &dir, &marker, confirmation);
        let before = format!("{original};{}", dir.display());
        assert!(matches!(review(None).unwrap(), Migration::Offer(v) if v == old));
        assert_eq!(read(root, &test.0).unwrap().unwrap().0, before);
        std::fs::write(&marker, r"C:\Other").unwrap();
        assert!(review(Some(old)).is_err());
        assert_eq!(read(root, &test.0).unwrap().unwrap().0, before);
        std::fs::write(&marker, old).unwrap();
        assert!(matches!(review(Some(old)).unwrap(), Migration::Removed));
        assert_eq!(read(root, &test.0).unwrap(), Some((format!(r"%USERPROFILE%\bin;;C:\Other;{}", dir.display()), true)));
        assert_eq!(std::fs::read_to_string(&owned).unwrap(), dir.to_string_lossy());
        assert!(matches!(review(None).unwrap(), Migration::None));
        assert!(review(Some(old)).is_err());
    }

    #[test]
    fn never_offer_the_msi_folder_or_an_unrelated_path_without_a_valid_hint() {
        let temp = crate::paths::TestDir::new();
        let marker = temp.join("path-entry.txt");
        let dir = temp.join("Vijver Desktop");
        let path = format!(r"C:\Other;{};relative;C:\", dir.display());
        assert!(legacy_entry(&path, &dir, &marker).unwrap().is_none());
        for value in [dir.to_string_lossy().to_uppercase(), "relative".into(), r"C:\".into(),
            r"C:\Missing".into(), r"C:\Other;relative".into()] {
            std::fs::write(&marker, value).unwrap();
            assert!(legacy_entry(&path, &dir, &marker).unwrap().is_none());
        }
    }

    #[test]
    fn uninstall_keeps_the_other_installations_path() {
        let temp = crate::paths::TestDir::new();
        let test = test_key(&temp);
        let marker = temp.join("owned");
        let dir = Path::new(r"D:\Installed");
        assert!(apply_in(HKEY_CURRENT_USER, &test.0, dir, &marker, true).unwrap());
        assert!(!remove_owned(HKEY_CURRENT_USER, &test.0, Path::new(r"C:\Old"), &marker).unwrap());
        assert!(marker.exists());
        assert!(remove_owned(HKEY_CURRENT_USER, &test.0, dir, &marker).unwrap());
        assert!(!marker.exists());
    }

    #[test]
    fn owns_only_the_registry_entry_it_added() {
        let temp = crate::paths::TestDir::new();
        let marker = temp.join("path-owned.txt");
        let test = test_key(&temp);
        let key = &test.0;
        let root = HKEY_CURRENT_USER;
        let dir = Path::new(r"D:\Vijver");
        write(root, key, r"C:\Windows;%USERPROFILE%\bin", true).unwrap();
        assert!(apply_in(root, key, dir, &marker, true).unwrap());
        assert_eq!(read(root, key).unwrap(), Some((r"C:\Windows;%USERPROFILE%\bin;D:\Vijver".to_string(), true)));
        assert!(!apply_in(root, key, dir, &marker, true).unwrap());
        assert!(apply_in(root, key, dir, &marker, false).unwrap());
        assert_eq!(read(root, key).unwrap().unwrap().0, r"C:\Windows;%USERPROFILE%\bin");
        assert!(!marker.exists());

        write(root, key, r"C:\Other;D:\Vijver", false).unwrap();
        for on in [false, true, false] {
            assert!(!apply_in(root, key, dir, &marker, on).unwrap());
            assert!(!marker.exists());
        }
        assert_eq!(read(root, key).unwrap(), Some((r"C:\Other;D:\Vijver".into(), false)));
    }

    #[test]
    fn missing_path_is_created_but_failed_reads_never_overwrite_it() {
        use windows::Win32::System::Registry::REG_DWORD;
        let temp = crate::paths::TestDir::new();
        let marker = temp.join("path-owned.txt");
        let test = test_key(&temp);
        let key = test.0.as_str();
        let root = HKEY_CURRENT_USER;
        let dir = Path::new(r"D:\Vijver");
        assert_eq!(read(root, key).unwrap(), None);
        assert!(apply_in(root, key, dir, &marker, true).unwrap());
        assert_eq!(read(root, key).unwrap(), Some((r"D:\Vijver".into(), true)));
        // SAFETY: an unsupported value type in this test's private key.
        unsafe {
            let value = 42u32.to_le_bytes();
            RegSetKeyValueW(root, &HSTRING::from(key), &HSTRING::from("Path"), REG_DWORD.0, Some(value.as_ptr().cast()), 4).ok().unwrap();
        }
        assert!(apply_in(root, key, Path::new(r"D:\New"), &marker, true).is_err());
        assert!(read(root, key).is_err());
        assert_eq!(std::fs::read_to_string(marker).unwrap(), r"D:\Vijver");
    }
}
