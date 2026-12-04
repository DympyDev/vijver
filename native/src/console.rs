//! `vijver.com`: the command-line face of a release build.
//!
//! A release `vijver.exe` is a windowed program (no console flashes up when Windows
//! starts it), and terminals don't wait for those: `vijver widget check` would return
//! at once, its output landing after the prompt and its exit code lost. A terminal
//! finds `vijver.com` before `vijver.exe` (PATHEXT lists .COM first), so typing
//! `vijver …` runs this console program instead, which runs `vijver.exe` beside it with
//! the same command line, waits for it, and exits with its code (as Visual Studio's
//! `devenv.com` does for `devenv.exe`).
//!
//! `vijver.exe` writes to this console through the handles it inherits, and attaches to
//! it, so Ctrl+C reaches it too (`vijver widget dev` cleans up on it). This program
//! only ignores Ctrl+C for itself, to wait for those last words.

use std::process::{Command, ExitCode};

use windows::core::BOOL;
use windows::Win32::System::Console::SetConsoleCtrlHandler;

/// Ctrl+C and Ctrl+Break: handled (by doing nothing), so this program keeps waiting.
/// A handler rather than `SetConsoleCtrlHandler(None, TRUE)`, which children inherit.
unsafe extern "system" fn keep_waiting(_event: u32) -> BOOL {
    BOOL(1)
}

fn main() -> ExitCode {
    // SAFETY: registers a handler that only returns; failing leaves Ctrl+C's default.
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(keep_waiting), true);
    }
    let Some(exe) = std::env::current_exe().ok().map(|p| p.with_file_name("vijver.exe")) else {
        eprintln!("vijver: can't tell where vijver.exe is");
        return ExitCode::FAILURE;
    };
    match Command::new(&exe).args(std::env::args_os().skip(1)).status() {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8),
        Err(e) => {
            eprintln!("vijver: can't run {}: {e}", exe.display());
            ExitCode::FAILURE
        }
    }
}
