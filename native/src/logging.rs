//! The log: to the console (a debug build has one) and, for the instance that runs
//! the shell, to `paths::log_file()`, as the Tauri app logs to its own file. Past
//! 2 MB at start, the file starts over and the previous one is kept beside it as
//! `vijver-native.old.log`. Panics are logged before the process ends.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};

const KEEP: u64 = 2 * 1024 * 1024;

/// Each record to stderr and the file; a write that fails (no console in a release
/// build) is skipped, never an error for the logger.
struct Tee(Option<File>);

impl Write for Tee {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let _ = io::stderr().write_all(buf);
        if let Some(file) = &mut self.0 {
            let _ = file.write_all(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = io::stderr().flush();
        if let Some(file) = &mut self.0 {
            let _ = file.flush();
        }
        Ok(())
    }
}

/// Start logging (`RUST_LOG` filters, `info` by default). `to_file`: this instance
/// runs the shell; a launch that only hands its command line over doesn't write.
pub fn init(to_file: bool) {
    let file = if to_file { open() } else { None };
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .target(env_logger::Target::Pipe(Box::new(Tee(file))))
        .init();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}\n{}", std::backtrace::Backtrace::force_capture());
        default(info);
    }));
    if to_file {
        log::info!("vijver-rs {} started; config in {}, log in {}", env!("CARGO_PKG_VERSION"), crate::paths::config_dir().display(), crate::paths::log_file().display());
    }
}

fn open() -> Option<File> {
    let path = crate::paths::log_file();
    std::fs::create_dir_all(path.parent()?).ok()?;
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > KEEP) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    OpenOptions::new().create(true).append(true).open(&path).ok()
}
