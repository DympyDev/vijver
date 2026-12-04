//! The Tauri app's services (`src-tauri/src/services`), copied with their Tauri
//! imports swapped for `crate::hub`. Each owns its state and publishes it; actions
//! are plain functions the UI calls (on a background thread when they block).

pub mod apps;
pub mod appmode;
pub mod audio;
pub mod bluetooth;
pub mod brightness;
pub mod claude;
pub mod claude_hooks;
pub mod clipboard;
pub mod docker;
pub mod fonts;
pub mod icons;
pub mod installs;
pub mod keyboard;
pub mod files;
pub mod self_update;
pub mod wm;
pub mod media;
pub mod notifications;
pub mod power;
pub mod procs;
pub mod screenshots;
pub mod radios;
pub mod stopwatch;
pub mod weather;
pub mod widget_backend;
pub mod widget_dev;
pub mod widget_watch;
pub mod widget_install;
pub mod sysinfo;
pub mod sysmon;
pub mod theme_install;
pub mod toggles;
pub mod wallpaper;
pub mod wifi;
pub mod win;
pub mod wmi;

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::HSTRING;

/// Open a URI such as `ms-settings:bluetooth` with its registered handler.
pub fn open_uri(uri: &str) -> Result<(), String> {
    let r = unsafe { ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(uri), None, None, SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err(format!("couldn't open {uri}")) }
}
