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

const SIZE_PX: i32 = 48;

type Reply = Sender<Option<String>>;
static WORKER: OnceLock<Mutex<Sender<(String, Reply)>>> = OnceLock::new();

fn worker() -> &'static Mutex<Sender<(String, Reply)>> {
    WORKER.get_or_init(|| {
        let (tx, rx) = channel::<(String, Reply)>();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            let mut cache: HashMap<String, Option<String>> = HashMap::new();
            for (key, reply) in rx {
                // Screenshot thumbnails are one-offs; don't keep them around.
                let value = if key.starts_with("thumb:") {
                    load(&key)
                } else {
                    cache.entry(key.clone()).or_insert_with(|| load(&key)).clone()
                };
                let _ = reply.send(value);
            }
        });
        Mutex::new(tx)
    })
}

fn load(key: &str) -> Option<String> {
    let icon = SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK;
    // "thumb:<file>": the shell's own thumbnail (screenshot previews), 312 px.
    let (path, size, flags) = if let Some(aumid) = key.strip_prefix("aumid:") {
        (format!("shell:AppsFolder\\{aumid}"), SIZE_PX, icon)
    } else if let Some(file) = key.strip_prefix("thumb:") {
        (file.to_string(), 312, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK)
    } else {
        (key.strip_prefix("exe:")?.to_string(), SIZE_PX, icon)
    };
    match render(&path, size, flags) {
        Ok(png) => Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))),
        Err(e) => {
            log::debug!("icon {key}: {e}");
            None
        }
    }
}

fn render(path: &str, size: i32, flags: SIIGBF) -> Result<Vec<u8>, String> {
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None).map_err(|e| e.to_string())?;
        let bitmap = factory
            .GetImage(SIZE { cx: size, cy: size }, flags)
            .map_err(|e| e.to_string())?;
        let result = to_png(bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        result
    }
}

unsafe fn to_png(bitmap: HBITMAP) -> Result<Vec<u8>, String> {
    let (w, h, pixels) = unsafe { to_rgba(bitmap)? };
    encode_png(w, h, &pixels)
}

/// RGBA pixels as a PNG file.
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
        let result = to_rgba(bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        result
    }
}

unsafe fn to_rgba(bitmap: HBITMAP) -> Result<(u32, u32, Vec<u8>), String> {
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
        let dc = CreateCompatibleDC(None);
        let rows = GetDIBits(dc, bitmap, 0, h as u32, Some(pixels.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        if rows == 0 {
            return Err("GetDIBits failed".into());
        }
        // BGRA (premultiplied) -> RGBA (straight).
        for px in pixels.chunks_exact_mut(4) {
            let a = px[3] as u32;
            let un = |c: u8| if a == 0 { 0 } else { ((c as u32 * 255 + a / 2) / a).min(255) as u8 };
            let (b, g, r) = (px[0], px[1], px[2]);
            px[0] = un(r);
            px[1] = un(g);
            px[2] = un(b);
        }
        Ok((w as u32, h as u32, pixels))
    }
}

/// Render icons ahead of time (e.g. every launcher app after indexing), so the first
/// launcher open doesn't wait on a queue of 150+ shell image requests.
pub fn warm(keys: Vec<String>) {
    std::thread::spawn(move || {
        for key in keys {
            let (tx, rx) = channel();
            if worker().lock().unwrap().send((key, tx)).is_err() {
                return;
            }
            let _ = rx.recv();
        }
    });
}

/// PNG data URL for an icon key from the `workspaces` state, or None.
pub fn app_icon(key: String) -> Option<String> {
    let (tx, rx) = channel();
    worker().lock().unwrap().send((key, tx)).ok()?;
    rx.recv().ok().flatten()
}
