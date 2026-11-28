//! Windows' personalisation, for themes that follow it:
//! - the app mode (Settings → Personalization → Colors → "Choose your app mode"), for
//!   `[appearance] follow_windows`: published as `windows-light` = true while apps
//!   are light;
//! - the accent colour, for colour tokens set to `"windows"`: published as
//!   `windows-accent`, the palette Windows derives from it.
//!
//! A thread per registry key waits for changes and publishes again.

use crate::hub::{self, AppHandle};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RegCloseKey, RegGetValueW,
    RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::core::{PCWSTR, w};

const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const ACCENT: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent");

/// Apps are light. Windows' default (no value yet) is light.
pub fn light() -> bool {
    let mut value = 1u32;
    let mut len = std::mem::size_of::<u32>() as u32;
    // SAFETY: `value` outlives the call and `len` is its size.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, PERSONALIZE, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&mut value as *mut u32).cast()), Some(&mut len)) };
    r != ERROR_SUCCESS || value != 0
}

/// Windows' accent and the shades it derives from it, as `#RRGGBB`.
#[derive(Clone, Debug, PartialEq)]
pub struct AccentPalette {
    /// Light 3, Light 2, Light 1, the accent, Dark 1, Dark 2, Dark 3.
    pub shades: [String; 7],
}

impl AccentPalette {
    /// Windows 11's default blue, when the registry has no palette.
    pub fn default_blue() -> Self {
        Self { shades: ["#99EBFF", "#4CC2FF", "#0091F8", "#0078D4", "#0067C0", "#003E92", "#001A68"].map(String::from) }
    }

    /// The shade Windows 11 fills accent controls with: Dark 1 on light surfaces,
    /// Light 2 on dark ones.
    pub fn for_surface(&self, light: bool) -> &str {
        if light { &self.shades[4] } else { &self.shades[1] }
    }
}

/// `AccentPalette`: eight RGBA colours, the first seven the shades above.
pub fn accent() -> AccentPalette {
    let mut bytes = [0u8; 32];
    let mut len = bytes.len() as u32;
    // SAFETY: `bytes` outlives the call and `len` is its size.
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, ACCENT, w!("AccentPalette"), RRF_RT_REG_BINARY, None, Some(bytes.as_mut_ptr().cast()), Some(&mut len)) };
    if r != ERROR_SUCCESS {
        return AccentPalette::default_blue();
    }
    palette_from(&bytes[..len as usize])
}

fn palette_from(bytes: &[u8]) -> AccentPalette {
    if bytes.len() < 28 {
        return AccentPalette::default_blue();
    }
    let shade = |i: usize| format!("#{:02X}{:02X}{:02X}", bytes[i * 4], bytes[i * 4 + 1], bytes[i * 4 + 2]);
    AccentPalette { shades: std::array::from_fn(shade) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn reads_the_accent_palette() {
        // As `reg query …\Explorer\Accent /v AccentPalette` prints it: the default blue,
        // then a green accent.
        let blue = palette_from(&hex("99EBFF004CC2FF000091F8000078D4000067C000003E9200001A6800F7630C00"));
        assert_eq!(blue, AccentPalette::default_blue());
        let green = palette_from(&hex("A8F0C00072D88A0034B85C00107C41000C6B3800094E290005311A00E81123FF"));
        assert_eq!(green.shades[3], "#107C41");
        assert_eq!(green.for_surface(true), "#0C6B38");
        assert_eq!(green.for_surface(false), "#72D88A");
        assert_eq!(palette_from(&[1, 2, 3]), AccentPalette::default_blue());
    }
}

/// Wait for changes under `key` on a thread of its own and call `changed` after each.
fn watch(key_path: PCWSTR, name: &'static str, changed: impl Fn() + Send + 'static) {
    let path = key_path.0 as usize;
    std::thread::spawn(move || {
        let key_path = PCWSTR(path as *const u16);
        let mut key = HKEY::default();
        // SAFETY: `key` is written by the call and closed below.
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, key_path, None, KEY_READ | KEY_NOTIFY, &mut key) } != ERROR_SUCCESS {
            log::warn!("{name}: can't watch the registry key");
            return;
        }
        // Blocks until a value under the key changes (synchronous: no event).
        while unsafe { RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, None, false) } == ERROR_SUCCESS {
            changed();
        }
        unsafe {
            let _ = RegCloseKey(key);
        }
    });
}

pub fn init(app: &AppHandle) {
    let app = *app;
    hub::publish(&app, "windows-light", &light());
    let palette = accent();
    log::info!("accent colour: {}", palette.shades[3]);
    hub::publish(&app, "windows-accent", &palette);
    watch(PERSONALIZE, "app mode", move || {
        let now = light();
        if hub::get::<bool>("windows-light") != Some(now) {
            log::info!("app mode: {}", if now { "light" } else { "dark" });
            hub::publish(&app, "windows-light", &now);
        }
    });
    watch(ACCENT, "accent colour", move || {
        let now = accent();
        if hub::get::<AccentPalette>("windows-accent").as_ref() != Some(&now) {
            log::info!("accent colour: {}", now.shades[3]);
            hub::publish(&app, "windows-accent", &now);
        }
    });
}
