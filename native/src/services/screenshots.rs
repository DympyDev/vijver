//! (Copied from src-tauri with its Tauri imports swapped; `screenshot_copy` blocks, so callers
//! run it on a thread.)
//!
//! Pond's screenshot preview (Pond.Screenshot: niri's ScreenshotCaptured event).
//!
//! Windows' Snipping Tool (Win+Shift+S, PrtScn) and Win+PrtScn save into the
//! Screenshots known folder; a new image there becomes the preview card above the
//! sidebar's bottom controls on the focused monitor for 30 s. Snipping Tool has already
//! put it on the clipboard, so the card opens with Pond's "Copy'd" tag. Copy puts the
//! image back on the clipboard (PNG + DIB), Open shows it in the default viewer.
//!
//! Publishes `screenshot` = { path, monitor, revision, copied } (path null when none).

use crate::hub::AppHandle;
use crate::{hub as state, shell};
use notify::{EventKind, RecursiveMode, Watcher};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const VISIBLE: Duration = Duration::from_secs(30);

#[derive(Serialize, Clone, Default, PartialEq)]
pub struct ScreenshotState {
    pub path: Option<String>,
    pub monitor: Option<String>,
    pub revision: u64,
    /// On the clipboard right now (Pond shows "Copy'd" for 2 s).
    pub copied: bool,
}

static STATE: Mutex<ScreenshotState> = Mutex::new(ScreenshotState { path: None, monitor: None, revision: 0, copied: false });
/// Bumped per capture, so a timer only acts on the capture that started it.
static SHOT: AtomicU64 = AtomicU64::new(0);

fn publish(app: &AppHandle, f: impl FnOnce(&mut ScreenshotState)) -> u64 {
    let s = {
        let mut s = STATE.lock().unwrap();
        f(&mut s);
        s.revision += 1;
        s.clone()
    };
    state::publish(app, "screenshot", &s);
    s.revision
}

fn folder() -> Option<PathBuf> {
    // Testing: watch another folder instead of the real Screenshots one.
    if let Some(dir) = std::env::var_os("VIJVER_SCREENSHOTS_DIR") {
        return Some(PathBuf::from(dir));
    }
    use windows::Win32::UI::Shell::{FOLDERID_Screenshots, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Screenshots, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

fn is_image(p: &Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(), Some("png" | "jpg" | "jpeg"))
}

/// Wait until the writer is done (size stops changing).
fn settled(p: &Path) -> bool {
    let mut last = u64::MAX;
    for _ in 0..20 {
        let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        if size > 0 && size == last {
            return true;
        }
        last = size;
        std::thread::sleep(Duration::from_millis(150));
    }
    false
}

fn show(app: &AppHandle, path: &Path) {
    let monitor = shell::focused_sidebar(app).map(|(w, _)| w.label().to_string());
    let shot = SHOT.fetch_add(1, Ordering::SeqCst) + 1;
    publish(app, |s| {
        s.path = Some(path.to_string_lossy().into_owned());
        s.monitor = monitor;
        s.copied = true;
    });
    log::info!("screenshot: new capture");
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        if SHOT.load(Ordering::SeqCst) == shot {
            publish(&app, |s| s.copied = false);
        }
        std::thread::sleep(VISIBLE - Duration::from_secs(2));
        if SHOT.load(Ordering::SeqCst) == shot {
            dismiss(&app);
        }
    });
}

fn dismiss(app: &AppHandle) {
    publish(app, |s| {
        s.path = None;
        s.copied = false;
    });
}

pub fn init(app: &AppHandle) {
    state::publish(app, "screenshot", &ScreenshotState::default());
    let Some(dir) = folder() else { return log::info!("screenshot: no Screenshots folder") };
    let app = app.clone();
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = match notify::recommended_watcher(tx) {
            Ok(w) => w,
            Err(e) => return log::warn!("screenshot: watcher: {e}"),
        };
        if let Err(e) = watcher.watch(&dir, RecursiveMode::NonRecursive) {
            return log::warn!("screenshot: watch {}: {e}", dir.display());
        }
        log::info!("screenshot: watching {}", dir.display());
        let mut last: Option<PathBuf> = None;
        for event in rx.into_iter().flatten() {
            if !matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) {
                continue;
            }
            for p in event.paths.into_iter().filter(|p| is_image(p)) {
                if last.as_ref() == Some(&p) {
                    continue; // the writer's follow-up modify events
                }
                if settled(&p) {
                    last = Some(p.clone());
                    show(&app, &p);
                }
            }
        }
    });
}

// ---------- clipboard ----------

fn copy_png(path: &Path) -> Result<(), String> {
    use windows::core::w;
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    const CF_DIB: u32 = 8;

    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    // A bottom-up 32-bit DIB for apps that don't take PNG.
    let dib = {
        let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        let mut reader = decoder.read_info().map_err(|e| format!("not a PNG: {e}"))?;
        let mut rgba = vec![0u8; reader.output_buffer_size().ok_or("image too large")?];
        let info = reader.next_frame(&mut rgba).map_err(|e| e.to_string())?;
        let (w, h) = (info.width as usize, info.height as usize);
        let channels = match info.color_type {
            png::ColorType::Rgba => 4,
            png::ColorType::Rgb => 3,
            _ => return Err("unsupported PNG colour type".into()),
        };
        let mut out = Vec::with_capacity(40 + w * h * 4);
        let header: [u32; 10] = [40, w as u32, h as u32, 1 | (32 << 16), 0, (w * h * 4) as u32, 0, 0, 0, 0];
        for v in header {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for y in (0..h).rev() {
            for x in 0..w {
                let i = (y * w + x) * channels;
                out.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], if channels == 4 { rgba[i + 3] } else { 255 }]);
            }
        }
        out
    };
    let global = |data: &[u8]| -> Result<HGLOBAL, String> {
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, data.len()).map_err(|e| e.to_string())?;
            let p = GlobalLock(h);
            std::ptr::copy_nonoverlapping(data.as_ptr(), p as *mut u8, data.len());
            let _ = GlobalUnlock(h);
            Ok(h)
        }
    };
    unsafe {
        OpenClipboard(None).map_err(|e| e.to_string())?;
        let result = (|| {
            EmptyClipboard().map_err(|e| e.to_string())?;
            let png_format = RegisterClipboardFormatW(w!("PNG"));
            SetClipboardData(png_format, Some(HANDLE(global(&bytes)?.0))).map_err(|e| e.to_string())?;
            SetClipboardData(CF_DIB, Some(HANDLE(global(&dib)?.0))).map_err(|e| e.to_string())?;
            Ok(())
        })();
        let _ = CloseClipboard();
        result
    }
}

// ---------- commands ----------

fn current() -> Result<PathBuf, String> {
    STATE.lock().unwrap().path.clone().map(PathBuf::from).ok_or_else(|| "no screenshot".into())
}

pub fn screenshot_dismiss(app: AppHandle) {
    dismiss(&app);
}

pub fn screenshot_copy(app: AppHandle) -> Result<(), String> {
    let path = current()?;
    copy_png(&path)?;
    let revision = publish(&app, |s| s.copied = true);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        if STATE.lock().unwrap().revision == revision {
            publish(&app, |s| s.copied = false);
        }
    });
    Ok(())
}

pub fn screenshot_open(app: AppHandle) -> Result<(), String> {
    let path = current()?;
    super::open_uri(&path.to_string_lossy())?;
    dismiss(&app);
    Ok(())
}
