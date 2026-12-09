//! App icons for the minimap, as PNG data URLs, cached by key.
//!
//! Keys come from `win::identity`: "aumid:<AppUserModelID>" resolves through
//! `shell:AppsFolder` (UWP apps, PWAs, apps that set an AUMID), "exe:<path>" through the
//! executable. Shell image APIs want an STA thread, so all work happens on one.
//!
//! An AUMID the shell can't resolve (an app that names its windows after a profile, or
//! a packaged app in the middle of updating) falls back to the window's executable, and
//! a key that gave no icon is tried again after `RETRY_AFTER` rather than staying blank.

use base64::Engine;
use std::collections::HashMap;
use std::mem::size_of;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use windows::core::HSTRING;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
    SIIGBF_RESIZETOFIT, SIIGBF_THUMBNAILONLY,
};

use nsh_core::prelude::SharedString;

const SIZE_PX: i32 = 48;
/// How long a key that gave no icon answers "none" before it's tried again.
pub const RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(20);

/// The executable behind an "aumid:" key, for when the shell can't resolve the AUMID.
static EXE_OF: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

/// Note the executable of the window an "aumid:" key came from (`win::identity`).
pub fn remember_exe(key: &str, exe: &str) {
    if key.starts_with("aumid:") && !exe.is_empty() {
        let mut map = EXE_OF.get_or_init(Default::default).lock().unwrap();
        if map.get(key).map(String::as_str) != Some(exe) {
            map.insert(key.to_string(), exe.to_string());
        }
    }
}

type Reply = Sender<Option<SharedString>>;
enum Req {
    Get(String, Reply),
    Warm(Vec<String>),
}
static WORKER: OnceLock<Mutex<Sender<Req>>> = OnceLock::new();

fn worker() -> &'static Mutex<Sender<Req>> {
    WORKER.get_or_init(|| {
        let (tx, rx) = channel::<Req>();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            let dc = unsafe { CreateCompatibleDC(None) };
            // A miss is kept with its time, so it's tried again after RETRY_AFTER.
            let mut cache: HashMap<String, (Option<SharedString>, std::time::Instant)> = HashMap::new();
            let fresh = |entry: &(Option<SharedString>, std::time::Instant)| entry.0.is_some() || entry.1.elapsed() < RETRY_AFTER;
            let mut warm_queue: std::collections::VecDeque<String> = std::collections::VecDeque::new();
            loop {
                // Prioritize interactive requests over background warming so launcher/minimap
                // icons never wait behind a 150-icon warm batch.
                let msg = if warm_queue.is_empty() { rx.recv().ok() } else { rx.try_recv().ok() };
                match msg {
                    Some(Req::Get(key, reply)) => {
                        // Screenshot thumbnails are one-offs; don't keep them around.
                        let value = if key.starts_with("thumb:") {
                            load(&key, Some(dc))
                        } else {
                            match cache.get(&key).filter(|e| fresh(e)) {
                                Some(entry) => entry.0.clone(),
                                None => {
                                    let value = load(&key, Some(dc));
                                    cache.insert(key, (value.clone(), std::time::Instant::now()));
                                    value
                                }
                            }
                        };
                        let _ = reply.send(value);
                    }
                    Some(Req::Warm(keys)) => {
                        for key in keys {
                            if !cache.contains_key(&key) {
                                warm_queue.push_back(key);
                            }
                        }
                    }
                    None if !warm_queue.is_empty() => {
                        if let Some(key) = warm_queue.pop_front() {
                            if !cache.contains_key(&key) {
                                let v = load(&key, Some(dc));
                                cache.insert(key, (v, std::time::Instant::now()));
                            }
                        }
                    }
                    None => break,
                }
            }
            unsafe {
                let _ = DeleteDC(dc);
            }
        });
        Mutex::new(tx)
    })
}

fn load(key: &str, dc: Option<windows::Win32::Graphics::Gdi::HDC>) -> Option<SharedString> {
    let icon = SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK;
    // "thumb:<file>": the shell's own thumbnail (screenshot previews), 312 px.
    let (path, size, flags) = if let Some(aumid) = key.strip_prefix("aumid:") {
        (format!("shell:AppsFolder\\{aumid}"), SIZE_PX, icon)
    } else if let Some(file) = key.strip_prefix("thumb:") {
        (file.to_string(), 312, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK)
    } else {
        (key.strip_prefix("exe:")?.to_string(), SIZE_PX, icon)
    };
    let url = |png: Vec<u8>| SharedString::from(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)));
    match render(&path, size, flags, dc) {
        Ok(png) => Some(url(png)),
        Err(e) if key.starts_with("aumid:") => {
            // Teams names a profile's windows "MSTeams_8wekyb3d8bbwe!MSTeams.Work": the
            // registered app it extends has the same icon.
            for base in registered_bases(&path["shell:AppsFolder\\".len()..]) {
                if let Ok(png) = render(&format!("shell:AppsFolder\\{base}"), size, flags, dc) {
                    log::info!("icon {key}: the shell doesn't know it; using {base}'s");
                    return Some(url(png));
                }
            }
            let exe = EXE_OF.get().and_then(|m| m.lock().unwrap().get(key).cloned());
            match exe.as_deref().map(|exe| (exe, render(exe, size, flags, dc))) {
                Some((exe, Ok(png))) => {
                    log::info!("icon {key}: the shell doesn't know it ({e}); using {exe}'s");
                    Some(url(png))
                }
                Some((exe, Err(e2))) => {
                    log::info!("icon {key}: no icon ({e}), nor from {exe} ({e2})");
                    None
                }
                None => {
                    log::info!("icon {key}: no icon ({e})");
                    None
                }
            }
        }
        Err(e) => {
            log::debug!("icon {key}: {e}");
            None
        }
    }
}

/// The app IDs an unregistered AUMID may extend, longest first: "Pkg!App.Work.X" →
/// "Pkg!App.Work", "Pkg!App". Only the part after a package's "!" is shortened.
fn registered_bases(aumid: &str) -> Vec<String> {
    let Some((package, app)) = aumid.split_once('!') else { return Vec::new() };
    app.char_indices().rev().filter(|&(i, c)| c == '.' && i > 0).map(|(i, _)| format!("{package}!{}", &app[..i])).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn shortens_a_profile_aumid_to_its_app() {
        assert_eq!(super::registered_bases("MSTeams_8wekyb3d8bbwe!MSTeams.Work"), ["MSTeams_8wekyb3d8bbwe!MSTeams"]);
        assert_eq!(super::registered_bases("P!App.A.B"), ["P!App.A", "P!App"]);
        assert!(super::registered_bases("Chrome.App.abc").is_empty());
        assert!(super::registered_bases("P!App").is_empty());
    }
}

fn render(path: &str, size: i32, flags: SIIGBF, dc: Option<windows::Win32::Graphics::Gdi::HDC>) -> Result<Vec<u8>, String> {
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None).map_err(|e| e.to_string())?;
        let bitmap = factory
            .GetImage(SIZE { cx: size, cy: size }, flags)
            .map_err(|e| e.to_string())?;
        let result = to_png(bitmap, dc);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        result
    }
}

unsafe fn to_png(bitmap: HBITMAP, dc: Option<windows::Win32::Graphics::Gdi::HDC>) -> Result<Vec<u8>, String> {
    let (w, h, pixels) = unsafe { to_rgba(bitmap, dc)? };
    encode_png(w, h, &pixels)
}

/// RGBA pixels as a PNG file (keeps adaptive PNG row filtering so smooth blurred
/// wallpaper strips and icons stay compact in memory).
pub fn encode_png(w: u32, h: u32, pixels: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(pixels).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// An image file decoded by the shell (any format Windows reads), fitted within
/// `size` × `size`, as (width, height, RGBA). COM must be initialised on this thread.
pub fn shell_image(path: &str, size: i32) -> Result<(u32, u32, Vec<u8>), String> {
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None).map_err(|e| e.to_string())?;
        let bitmap = factory
            .GetImage(SIZE { cx: size, cy: size }, SIIGBF_BIGGERSIZEOK | SIIGBF_RESIZETOFIT)
            .map_err(|e| e.to_string())?;
        let result = to_rgba(bitmap, None);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        result
    }
}

unsafe fn to_rgba(bitmap: HBITMAP, reused_dc: Option<windows::Win32::Graphics::Gdi::HDC>) -> Result<(u32, u32, Vec<u8>), String> {
    unsafe {
        let mut info = BITMAP::default();
        if GetObjectW(HGDIOBJ(bitmap.0), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut _)) == 0 {
            return Err("GetObject failed".into());
        }
        let (w, h) = (info.bmWidth, info.bmHeight.abs());
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let (dc, owned) = match reused_dc {
            Some(d) => (d, false),
            None => (CreateCompatibleDC(None), true),
        };
        let rows = GetDIBits(dc, bitmap, 0, h as u32, Some(pixels.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS);
        if owned {
            let _ = DeleteDC(dc);
        }
        if rows == 0 {
            return Err("GetDIBits failed".into());
        }
        // BGRA (premultiplied) -> RGBA (straight). Fast-path opaque/transparent pixels.
        for px in pixels.chunks_exact_mut(4) {
            let a = px[3];
            let (b, g, r) = (px[0], px[1], px[2]);
            if a == 255 {
                px[0] = r;
                px[1] = g;
                px[2] = b;
            } else if a == 0 {
                px[0] = 0;
                px[1] = 0;
                px[2] = 0;
            } else {
                let a32 = a as u32;
                let un = |c: u8| ((c as u32 * 255 + a32 / 2) / a32).min(255) as u8;
                px[0] = un(r);
                px[1] = un(g);
                px[2] = un(b);
            }
        }
        Ok((w as u32, h as u32, pixels))
    }
}

/// Render icons ahead of time (e.g. every launcher app after indexing), so the first
/// launcher open doesn't wait on a queue of 150+ shell image requests. Already-cached
/// keys are skipped in one batch without spawning a thread or per-key channels.
pub fn warm(keys: Vec<String>) {
    let _ = worker().lock().unwrap().send(Req::Warm(keys));
}

/// PNG data URL for an icon key from the `workspaces` state, or None.
pub fn app_icon(key: String) -> Option<SharedString> {
    let (tx, rx) = channel();
    worker().lock().unwrap().send(Req::Get(key, tx)).ok()?;
    rx.recv().ok().flatten()
}
