//! Windows' app mode (Settings → Personalization → Colors → "Choose your app mode"),
//! for themes that follow it (`[appearance] follow_windows`). Published as
//! `windows-light` = true while apps are light; a thread waits on the registry key and
//! publishes again when Windows switches.

use crate::hub::{self, AppHandle};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET, RRF_RT_REG_DWORD, RegCloseKey, RegGetValueW, RegNotifyChangeKeyValue,
    RegOpenKeyExW,
};
use windows::core::w;

const KEY: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

/// Apps are light. Windows' default (no value yet) is light.
pub fn light() -> bool {
    let mut value = 1u32;
    let mut len = std::mem::size_of::<u32>() as u32;
    // SAFETY: `value` outlives the call and `len` is its size.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&mut value as *mut u32).cast()), Some(&mut len)) };
    r != ERROR_SUCCESS || value != 0
}

pub fn init(app: &AppHandle) {
    hub::publish(app, "windows-light", &light());
    let app = *app;
    std::thread::spawn(move || {
        let mut key = HKEY::default();
        // SAFETY: `key` is written by the call and closed below.
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, KEY, None, KEY_READ | KEY_NOTIFY, &mut key) } != ERROR_SUCCESS {
            log::warn!("app mode: can't watch the Personalize key");
            return;
        }
        let mut last = light();
        loop {
            // Blocks until a value under the key changes (synchronous: no event).
            if unsafe { RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, None, false) } != ERROR_SUCCESS {
                break;
            }
            let now = light();
            if now != last {
                last = now;
                log::info!("app mode: {}", if now { "light" } else { "dark" });
                hub::publish(&app, "windows-light", &now);
            }
        }
        unsafe {
            let _ = RegCloseKey(key);
        }
    });
}
