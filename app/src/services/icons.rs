//! App icons for the minimap, as PNG data URLs, cached by key.
//!
//! Keys come from `win::identity`: "aumid:<AppUserModelID>" resolves through
//! `shell:AppsFolder` (UWP apps, PWAs, apps that set an AUMID), "exe:<path>" through the
//! executable. Shell image APIs want an STA thread, so all work happens on one.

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
            let mut cache: HashMap<String, Option<SharedString>> = HashMap::new();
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
                            cache.entry(key.clone()).or_insert_with(|| load(&key, Some(dc))).clone()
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
                                cache.insert(key, v);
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
    match render(&path, size, flags, dc) {
        Ok(png) => Some(SharedString::from(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))),
        Err(e) => {
            log::debug!("icon {key}: {e}");
            None
        }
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
