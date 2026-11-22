//! Installed font families (DirectWrite's system collection, which includes fonts
//! installed per user), for the theme editor's font picker.

use windows::core::{w, BOOL};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteLocalizedStrings, DWRITE_FACTORY_TYPE_SHARED,
};

/// The English name of a family (or its first name if it has no English one).
unsafe fn english(names: &IDWriteLocalizedStrings) -> Option<String> {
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

/// Every installed font family, sorted. Fonts Vijver bundles aren't installed and
/// aren't listed here; the editor adds them itself.
#[tauri::command]
pub fn fonts_list() -> Vec<String> {
    families().unwrap_or_else(|e| {
        log::warn!("fonts: {e}");
        Vec::new()
    })
}
