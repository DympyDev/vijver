//! One module per integration. Each owns its state and publishes it with
//! `state::publish` (see state.rs); actions are Tauri commands.

pub mod apps;
pub mod audio;
pub mod bluetooth;
pub mod clipboard;
pub mod docker;
pub mod fonts;
pub mod brightness;
pub mod claude;
pub mod claude_hooks;
pub mod icons;
pub mod installs;
pub mod keyboard;
pub mod leopard;
pub mod media;
pub mod notifications;
pub mod plugin_api;
pub mod plugin_backend;
pub mod plugin_install;
pub mod plugin_updates;
pub mod plugins;
pub mod power;
pub mod procs;
pub mod radios;
pub mod screenshots;
pub mod stopwatch;
pub mod sysmon;
pub mod weather;
pub mod sysinfo;
pub mod wifi;
pub mod win;
pub mod wmi;

use windows::core::HSTRING;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Open a URI such as `ms-settings:bluetooth` with its registered handler.
pub fn open_uri(uri: &str) -> Result<(), String> {
    let r = unsafe { ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(uri), None, None, SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err(format!("couldn't open {uri}")) }
}

/// Only Windows Settings pages: the panels link to them for things Vijver doesn't do itself.
#[tauri::command]
pub fn open_settings(page: String) -> Result<(), String> {
    if !page.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("bad settings page".into());
    }
    open_uri(&format!("ms-settings:{page}"))
}
