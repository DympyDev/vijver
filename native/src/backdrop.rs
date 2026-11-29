//! Glass cards over the blurred wallpaper (`card-backdrop: "wallpaper"`; the Tauri app's
//! `theme/backdrop.svelte.ts`): each sidebar renders the strip of wallpaper it sits on
//! (`services::wallpaper::strip`), and every card in it shows the part behind itself
//! under the card's tint, so the cards read as frosted glass over the desktop rather
//! than over the windows. Rebuilt when the wallpaper, a screen, the sidebar's place or
//! the theme's `card-blur` / `card-saturation` change (coalesced while a theme editor
//! slider moves).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::hub;
use crate::services::wallpaper::{self, Spec, WallpaperState};
use crate::ui::theme;

/// The Tauri app's strip: only this much of the wallpaper is ever behind the cards.
const STRIP_WIDTH: f32 = 200.0;

/// A sidebar's strip: a PNG data URL and its size in points (the window's coordinates).
#[derive(Clone, PartialEq, Debug)]
pub struct Strip {
    pub url: String,
    pub w: f32,
    pub h: f32,
}

/// The strip of the sidebar a card is in (provided as context; `ui::card` reads it).
#[derive(Clone, Copy)]
pub struct Backdrop(pub Signal<Option<Strip>>);

/// Where `hwnd` is on its monitor, and its scale.
fn placement(hwnd: isize) -> Option<((i32, i32), i32, i32, i32, f32)> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let h = HWND(hwnd as *mut _);
    let mut r = RECT::default();
    // SAFETY: `h` is a window of ours, `r` a local the call fills.
    unsafe { GetWindowRect(h, &mut r) }.ok()?;
    let m = crate::win::monitor_rect(h);
    // SAFETY: as above.
    let scale = unsafe { GetDpiForWindow(h) }.max(96) as f32 / 96.0;
    Some(((m.right - m.left, m.bottom - m.top), r.left - m.left, r.top - m.top, r.bottom - r.top, scale))
}

/// Build and keep the strip for the sidebar window `hwnd` (in the sidebar's content).
pub fn follow(hwnd: Signal<Option<isize>>) -> Backdrop {
    let strip = signal(None::<Strip>);
    let wallpaper_state = hub::subscribe::<WallpaperState>("wallpaper");
    let last: Rc<RefCell<Option<(String, u32, Spec)>>> = Rc::default();
    let seq = Rc::new(Cell::new(0u64));
    effect(move || {
        let t = theme();
        let wp = wallpaper_state.get().unwrap_or_default();
        let placed = hwnd.get().and_then(placement);
        let (Some(((mw, mh), x, y, h, scale)), true, false) = (placed, t.glass && t.card_backdrop, wp.path.is_empty()) else {
            *last.borrow_mut() = None;
            strip.set(None);
            return;
        };
        let spec = Spec { monitor: (mw, mh), x, y, w: (STRIP_WIDTH * scale).ceil() as i32, h, blur: t.card_blur * scale, scale, saturation: t.card_saturation };
        let key = (wp.path.clone(), wp.revision, spec);
        if last.borrow().as_ref() == Some(&key) {
            return;
        }
        *last.borrow_mut() = Some(key);
        let n = seq.get() + 1;
        seq.set(n);
        let seq = seq.clone();
        let path = wp.path;
        set_timeout(Duration::from_millis(60), move || {
            if seq.get() != n {
                return; // superseded (a slider still moving)
            }
            let seq = seq.clone();
            spawn(async move {
                let built = crate::ui::off_thread(async move {
                    // SAFETY: the shell decodes the wallpaper through COM on this thread.
                    unsafe {
                        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
                    }
                    let (w, h, rgba) = wallpaper::strip(&path, spec)?;
                    let png = crate::services::icons::encode_png(w, h, &rgba)?;
                    use base64::Engine;
                    Ok::<_, String>(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
                })
                .await;
                if seq.get() != n {
                    return;
                }
                match built {
                    Ok(Ok(url)) => strip.set(Some(Strip { url, w: spec.w as f32 / spec.scale, h: spec.h as f32 / spec.scale })),
                    Ok(Err(e)) => log::warn!("backdrop: {e}"),
                    Err(e) => log::warn!("backdrop: {e}"),
                }
            });
        });
    });
    Backdrop(strip)
}
