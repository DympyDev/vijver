//! The desktop wallpaper, for the sidebar backdrop (Phase 0 spike D): the strip shows
//! the sharp wallpaper and each card a blurred slice, so the sidebar reads as desktop
//! even when LeopardWM columns peek in behind it.
//!
//! Published as `wallpaper` = { path, revision }; windows fetch the bytes with
//! `wallpaper_data` when the revision changes.
//! TODO: fit modes other than Fill, per-monitor wallpapers (IDesktopWallpaper).

use crate::state;
use base64::Engine;
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use tauri::AppHandle;
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

static REVISION: AtomicU32 = AtomicU32::new(0);

#[derive(Serialize)]
struct WallpaperState {
    path: String,
    revision: u32,
}

fn path() -> String {
    let mut buf = [0u16; 1024];
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    if ok.is_err() {
        return String::new();
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

pub fn refresh(app: &AppHandle) {
    let revision = REVISION.fetch_add(1, Ordering::SeqCst) + 1;
    state::publish(app, "wallpaper", &WallpaperState { path: path(), revision });
}

/// `data:` URL of the current wallpaper, or None for a solid-colour desktop.
#[tauri::command]
pub fn wallpaper_data() -> Option<String> {
    let path = path();
    if path.is_empty() {
        return None;
    }
    let bytes = std::fs::read(&path).map_err(|e| log::warn!("wallpaper {path}: {e}")).ok()?;
    let mime = match bytes.get(..4) {
        Some([0x89, b'P', b'N', b'G']) => "image/png",
        Some([b'R', b'I', b'F', b'F']) => "image/webp",
        Some([b'B', b'M', ..]) => "image/bmp",
        _ => "image/jpeg",
    };
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}
