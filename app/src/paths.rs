//! User-editable files live in `%APPDATA%\vijver`:
//!   config.toml   settings (file-watched)
//!   themes\*.json extra themes, optionally `"extends": "<theme id>"`
//!   widgets\<folder>\widget.json   third-party widgets (widgets.rs)


use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("vijver")
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn widgets_dir() -> PathBuf {
    config_dir().join("widgets")
}

/// Machine-local files the user doesn't edit: `%LOCALAPPDATA%\vijver` (the log, the
/// widget staging folder).
pub fn local_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("vijver")
}

/// The log: `%LOCALAPPDATA%\vijver\logs\vijver.log`.
pub fn log_file() -> PathBuf {
    local_dir().join("logs").join("vijver.log")
}

/// Finish the entire write on the destination volume before making it visible.
/// First-run creation must never replace a file another instance just created.
pub fn write_atomic(path: &Path, bytes: &[u8], replace: bool) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MOVEFILE_REPLACE_EXISTING, MoveFileExW};
    use windows::core::HSTRING;

    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (temp, mut file) = loop {
        let name = format!(".vijver-{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let temp = path.with_file_name(name);
        match std::fs::File::create_new(&temp) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| {
        let flags = if replace { MOVEFILE_REPLACE_EXISTING } else { MOVE_FILE_FLAGS(0) };
        // SAFETY: both paths are NUL-terminated and live for the duration of the call.
        unsafe { MoveFileExW(&HSTRING::from(temp.as_path()), &HSTRING::from(path), flags) }
            .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))
    });
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
pub struct TestDir(PathBuf);

#[cfg(test)]
impl TestDir {
    pub fn new() -> Self {
        use std::time::{SystemTime, UNIX_EPOCH};
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("vijver-{}-{stamp:x}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

#[cfg(test)]
impl std::ops::Deref for TestDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
