//! Installed font families (DirectWrite's system collection, which includes fonts
//! installed per user), for the theme editor's font suggestions. From the Tauri app's
//! `services/fonts.rs`; listed once, on a thread, when the editor first asks, and
//! published as `fonts` (`Vec<String>`).

use std::sync::Once;

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteLocalizedStrings,
};
use windows::core::{BOOL, w};

use crate::hub::{self as state, AppHandle};

/// The English name of a family (or its first name if it has no English one).
unsafe fn english(names: &IDWriteLocalizedStrings) -> Option<String> {
    // SAFETY: plain DirectWrite queries into a buffer sized from the reported length.
    unsafe {
        let mut index = 0u32;
        let mut exists = BOOL(0);
        names.FindLocaleName(w!("en-us"), &mut index, &mut exists).ok()?;
        if !exists.as_bool() {
            index = 0;
        }
        let len = names.GetStringLength(index).ok()? as usize;
        let mut buf = vec![0u16; len + 1];
        names.GetString(index, &mut buf).ok()?;
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

fn families() -> windows::core::Result<Vec<String>> {
    // SAFETY: DirectWrite's shared factory and its system collection, read only.
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let mut collection: Option<IDWriteFontCollection> = None;
        factory.GetSystemFontCollection(&mut collection, false)?;
        let Some(collection) = collection else { return Ok(Vec::new()) };
        let mut out = Vec::new();
        for i in 0..collection.GetFontFamilyCount() {
            let Ok(family) = collection.GetFontFamily(i) else { continue };
            if let Some(name) = family.GetFamilyNames().ok().and_then(|n| english(&n)) {
                out.push(name);
            }
        }
        out.sort_by_key(|n| n.to_lowercase());
        out.dedup();
        Ok(out)
    }
}

/// List the installed families once (later calls do nothing); they arrive as `fonts`.
/// Fonts Vijver bundles aren't installed and aren't listed; the editor adds them.
pub fn load(app: &AppHandle) {
    static ONCE: Once = Once::new();
    let app = *app;
    ONCE.call_once(|| {
        std::thread::spawn(move || {
            let list = families().unwrap_or_else(|e| {
                log::warn!("fonts: {e}");
                Vec::new()
            });
            log::info!("fonts: {} installed families", list.len());
            state::publish(&app, "fonts", &list);
        });
    });
}
