//! The desktop wallpaper, for glass cards' backdrop (`card-backdrop: "wallpaper"`, the
//! Tauri app's `shell/wallpaper.rs` and `theme/backdrop.svelte.ts`): each card shows a
//! blurred slice of the wallpaper behind it, as in Pond. Windows' own blur shows the
//! windows behind; this shows the desktop instead.
//!
//! Published as `wallpaper` = { path, revision } (the revision moves when Windows says
//! the wallpaper or a screen changed). [`strip`] renders a sidebar's strip of it: placed
//! as Windows' default "Fill" does (cover, centred), cropped to where the sidebar is,
//! blurred and saturated like CSS's `blur()` and `saturate()`, at reduced resolution.

use std::sync::atomic::{AtomicU32, Ordering};

use crate::hub::{self as state, AppHandle};
use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};

static REVISION: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Default, PartialEq, Debug)]
pub struct WallpaperState {
    /// Empty for a solid-colour desktop.
    pub path: String,
    pub revision: u32,
}

fn path() -> String {
    let mut buf = [0u16; 1024];
    // SAFETY: the buffer outlives the call, and its length is what we pass.
    let ok = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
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

pub fn init(app: &AppHandle) {
    refresh(app);
    let app = *app;
    crate::appbar::set_notifier(move |notice| match notice {
        crate::appbar::Notice::WallpaperChanged | crate::appbar::Notice::DisplayChanged => refresh(&app),
    });
}

/// What part of the wallpaper a sidebar shows, and how.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spec {
    /// The monitor's size and the strip's place on it, in physical pixels.
    pub monitor: (i32, i32),
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// The theme's `card-blur` (CSS px) and the screen's scale (physical px per CSS px).
    pub blur: f32,
    pub scale: f32,
    pub saturation: f32,
}

/// The strip as RGBA at a reduced resolution: (width, height, pixels). Run it on a
/// thread with COM initialised (the shell decodes the wallpaper).
pub fn strip(path: &str, spec: Spec) -> Result<(u32, u32, Vec<u8>), String> {
    // Drawn small when blurred (the blur hides the detail and it's far cheaper), as the
    // Tauri app draws it at a quarter of the resolution past 16 px.
    let down = if spec.blur >= 16.0 { 4.0 } else if spec.blur >= 4.0 { 2.0 } else { 1.0 };
    let out = 1.0 / (spec.scale * down); // output pixels per physical pixel
    let (mw, mh) = (spec.monitor.0 as f32, spec.monitor.1 as f32);
    let size = (mw.max(mh) * out).ceil().max(64.0) as i32;
    let (iw, ih, img) = crate::services::icons::shell_image(path, size)?;
    let (iw_f, ih_f) = (iw as f32, ih as f32);
    // Cover the monitor, centred (Windows' "Fill").
    let cover = (mw * out / iw_f).max(mh * out / ih_f);
    let (ox, oy) = ((mw * out - iw_f * cover) / 2.0, (mh * out - ih_f * cover) / 2.0);
    let (w, h) = (((spec.w as f32) * out).ceil().max(1.0) as usize, ((spec.h as f32) * out).ceil().max(1.0) as usize);
    let mut pixels = vec![0f32; w * h * 3];
    let sample = |x: f32, y: f32, c: usize| -> f32 {
        // Bilinear, clamped at the edges.
        let x = x.clamp(0.0, iw_f - 1.0);
        let y = y.clamp(0.0, ih_f - 1.0);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(iw as usize - 1), (y0 + 1).min(ih as usize - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let p = |x: usize, y: usize| img[(y * iw as usize + x) * 4 + c] as f32;
        let top = p(x0, y0) * (1.0 - fx) + p(x1, y0) * fx;
        let bottom = p(x0, y1) * (1.0 - fx) + p(x1, y1) * fx;
        top * (1.0 - fy) + bottom * fy
    };
    for py in 0..h {
        for px in 0..w {
            let sx = ((spec.x as f32) * out + px as f32 + 0.5 - ox) / cover - 0.5;
            let sy = ((spec.y as f32) * out + py as f32 + 0.5 - oy) / cover - 0.5;
            for c in 0..3 {
                pixels[(py * w + px) * 3 + c] = sample(sx, sy, c);
            }
        }
    }
    blur(&mut pixels, w, h, spec.blur / down);
    saturate(&mut pixels, spec.saturation);
    let rgba = pixels.chunks_exact(3).flat_map(|p| [p[0].round().clamp(0.0, 255.0) as u8, p[1].round().clamp(0.0, 255.0) as u8, p[2].round().clamp(0.0, 255.0) as u8, 255]).collect();
    Ok((w as u32, h as u32, rgba))
}

/// Three box blurs approximating a Gaussian of `sigma` (CSS `blur(sigma)`), clamped at
/// the edges (the Tauri app overdraws for the same reason: no dark rim).
fn blur(px: &mut [f32], w: usize, h: usize, sigma: f32) {
    if sigma < 0.5 {
        return;
    }
    // Box widths for three passes (Ivan Kutskir's boxesForGauss).
    let ideal = (12.0 * sigma * sigma / 3.0 + 1.0).sqrt();
    let mut wl = ideal.floor() as i32;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wu = wl + 2;
    let m = ((12.0 * sigma * sigma - 3.0 * (wl * wl) as f32 - 12.0 * wl as f32 - 9.0) / (-4.0 * wl as f32 - 4.0)).round() as i32;
    let mut tmp = vec![0f32; px.len()];
    for i in 0..3 {
        let r = (if i < m { wl } else { wu } - 1) / 2;
        box_pass(px, &mut tmp, w, h, r as isize, true);
        box_pass(&tmp, px, w, h, r as isize, false);
    }
}

fn box_pass(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: isize, horizontal: bool) {
    let (len, lines) = if horizontal { (w, h) } else { (h, w) };
    let at = |line: usize, i: isize| -> usize {
        let i = i.clamp(0, len as isize - 1) as usize;
        if horizontal { line * w + i } else { i * w + line }
    };
    let n = (2 * r + 1) as f32;
    for line in 0..lines {
        for c in 0..3 {
            let mut sum: f32 = (-r..=r).map(|i| src[at(line, i) * 3 + c]).sum();
            for i in 0..len as isize {
                dst[at(line, i) * 3 + c] = sum / n;
                sum += src[at(line, i + r + 1) * 3 + c] - src[at(line, i - r) * 3 + c];
            }
        }
    }
}

/// CSS `saturate(s)` (the filter effects spec's matrix).
fn saturate(px: &mut [f32], s: f32) {
    if (s - 1.0).abs() < 1e-3 {
        return;
    }
    for p in px.chunks_exact_mut(3) {
        let (r, g, b) = (p[0], p[1], p[2]);
        p[0] = (0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b;
        p[1] = (0.213 - 0.213 * s) * r + (0.715 + 0.285 * s) * g + (0.072 - 0.072 * s) * b;
        p[2] = (0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_keeps_flat_colour_and_spreads_an_edge() {
        let (w, h) = (20, 4);
        let mut flat = vec![100.0; w * h * 3];
        blur(&mut flat, w, h, 3.0);
        assert!(flat.iter().all(|v| (v - 100.0).abs() < 1e-3));
        // Black then white: the blur makes a ramp, still black and white at the ends.
        let mut edge: Vec<f32> = (0..w * h).flat_map(|i| [if i % w < w / 2 { 0.0 } else { 255.0 }; 3]).collect();
        blur(&mut edge, w, h, 2.0);
        let row: Vec<f32> = (0..w).map(|x| edge[x * 3]).collect();
        assert!(row[0] < 1.0 && row[w - 1] > 254.0);
        assert!(row[w / 2 - 1] > 20.0 && row[w / 2] < 235.0);
        assert!(row.windows(2).all(|p| p[1] >= p[0] - 1e-3));
    }

    #[test]
    fn saturation_one_is_identity_and_zero_is_grey() {
        let mut p = vec![200.0, 50.0, 10.0];
        saturate(&mut p, 1.0);
        assert_eq!(p, vec![200.0, 50.0, 10.0]);
        saturate(&mut p, 0.0);
        assert!((p[0] - p[1]).abs() < 1e-3 && (p[1] - p[2]).abs() < 1e-3);
    }
}
