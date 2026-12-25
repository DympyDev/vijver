//! The desktop wallpaper, for glass cards' backdrop (`card-backdrop: "wallpaper"`):
//! each card shows a blurred slice of the wallpaper behind it, as in Pond. Windows' own blur shows the
//! windows behind; this shows the desktop instead.
//!
//! Published as `wallpaper` = { path, revision } (the revision moves when Windows says
//! the wallpaper or a screen changed). [`strip`] renders a sidebar's strip of it: placed
//! as Windows' default "Fill" does (cover, centred), cropped to where the sidebar is,
//! blurred and saturated like CSS's `blur()` and `saturate()`, at reduced resolution.

use std::sync::atomic::{AtomicU32, Ordering};

use crate::hub as state;
use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};

use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};

/// The shell allocates monitor paths and wallpaper paths with the COM allocator.
unsafe fn take_string(s: windows::core::PWSTR) -> String {
    if s.is_null() { return String::new(); }
    unsafe {
        let value = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0.cast()));
        value
    }
}

fn monitor_paths() -> std::collections::BTreeMap<u64, String> {
    let _com = super::win::ComGuard::sta();
    let mut result = std::collections::BTreeMap::new();
    unsafe {
        let Ok(shell): windows::core::Result<IDesktopWallpaper> = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) else { return result };
        for index in 0..shell.GetMonitorDevicePathCount().unwrap_or(0) {
            let Ok(path) = shell.GetMonitorDevicePathAt(index) else { continue };
            let wallpaper = shell.GetWallpaper(windows::core::PCWSTR(path.0));
            let monitor = take_string(path);
            if let Ok(value) = wallpaper {
                result.insert(nsh_core::desktop::DisplayId::from_name(monitor.as_bytes()).0, take_string(value));
            }
        }
    }
    result
}

static REVISION: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Default, PartialEq, Debug)]
pub struct WallpaperState {
    /// Empty for a solid-colour desktop.
    pub path: String,
    pub revision: u32,
    pub monitors: std::collections::BTreeMap<u64, String>,
}

impl WallpaperState {
    pub fn for_display(&self, id: u64) -> String {
        self.monitors.get(&id).unwrap_or(&self.path).clone()
    }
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

pub fn refresh() {
    let revision = REVISION.fetch_add(1, Ordering::SeqCst) + 1;
    let monitors = monitor_paths();
    if revision == REVISION.load(Ordering::SeqCst) {
        state::publish("wallpaper", &WallpaperState { path: path(), monitors, revision });
    }
}

/// Refresh once things settle: a dock, undock or resolution change sends several notices
/// (each sidebar's, and Windows' own) in quick succession, and the strips should be built
/// for the screens as they end up, so each notice restarts a short wait and the last one
/// refreshes.
fn refresh_soon() {
    static LATEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mine = LATEST.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        if LATEST.load(Ordering::SeqCst) == mine {
            refresh();
        }
    });
}

pub fn init() {
    refresh();
    crate::appbar::set_notifier(move |notice| match notice {
        crate::appbar::Notice::WallpaperChanged | crate::appbar::Notice::DisplayChanged => refresh_soon(),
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
    // Drawn small when blurred (the blur hides the detail and it's far cheaper): at a
    // quarter of the resolution past 16 px.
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
/// the edges (so there's no dark rim).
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
    let (len, lines, step_line, step_i) = if horizontal { (w, h, w * 3, 3) } else { (h, w, 3, w * 3) };
    let max_i = len as isize - 1;
    let inv_n = 1.0 / (2 * r + 1) as f32;
    for line in 0..lines {
        let base = line * step_line;
        let idx = |i: isize| base + (i.clamp(0, max_i) as usize) * step_i;
        let (mut sr, mut sg, mut sb) = (0.0f32, 0.0f32, 0.0f32);
        for i in -r..=r {
            let p = idx(i);
            sr += src[p];
            sg += src[p + 1];
            sb += src[p + 2];
        }
        for i in 0..len as isize {
            let d = base + (i as usize) * step_i;
            dst[d] = sr * inv_n;
            dst[d + 1] = sg * inv_n;
            dst[d + 2] = sb * inv_n;
            let add = idx(i + r + 1);
            let sub = idx(i - r);
            sr += src[add] - src[sub];
            sg += src[add + 1] - src[sub + 1];
            sb += src[add + 2] - src[sub + 2];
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

// ---------- suggested wallpapers (a theme's `"wallpaper"`) ----------

/// A theme's suggested wallpaper: an image file, a CSS linear gradient Vijver renders at
/// the screen's size, or an https link to an image, downloaded when you use it.
#[derive(Clone, Debug, PartialEq)]
pub enum Suggestion {
    File(std::path::PathBuf),
    Gradient(String),
    Url(String),
}

/// The most a wallpaper download may be.
const MAX_DOWNLOAD: u64 = 25 * 1024 * 1024;

/// An https link to an image, as a theme may suggest one: no spaces, a host.
pub fn is_url(value: &str) -> bool {
    value.len() <= 2000 && value.strip_prefix("https://").is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/')) && !value.contains(char::is_whitespace)
}

/// The host a link downloads from ("images.example.com"), to say so before it does.
pub fn host_of(url: &str) -> &str {
    let rest = url.strip_prefix("https://").unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    host.rsplit('@').next().unwrap_or(host)
}

/// Where a link's image is kept, by its first bytes (JPEG, PNG or BMP, what Windows sets).
fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

/// The downloaded copy of a link's image, without its extension (one file per link).
fn url_stem(url: &str) -> std::path::PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    crate::paths::local_dir().join("wallpapers").join(format!("url-{:016x}", h.finish()))
}

/// The link's image, if it was downloaded before.
fn downloaded(url: &str) -> Option<std::path::PathBuf> {
    let stem = url_stem(url);
    ["jpg", "png", "bmp"].into_iter().map(|ext| stem.with_extension(ext)).find(|p| p.is_file())
}

/// Download a link's image into Vijver's wallpapers folder: https only (redirects too),
/// at most 25 MB in a minute, and only a JPEG, PNG or BMP. Blocks.
fn download(url: &str) -> Result<std::path::PathBuf, String> {
    use std::os::windows::process::CommandExt;
    if !is_url(url) {
        return Err("the wallpaper isn't an https link".into());
    }
    let stem = url_stem(url);
    std::fs::create_dir_all(stem.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
    let part = stem.with_extension("part");
    let system = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    let max = MAX_DOWNLOAD.to_string();
    let agent = format!("Vijver/{}", env!("CARGO_PKG_VERSION"));
    let out = std::process::Command::new(system.join("System32").join("curl.exe"))
        .args(["-s", "-S", "--fail", "-L", "--proto", "=https", "--proto-redir", "=https", "--max-time", "60", "--max-filesize", &max, "-A", &agent, "-o"])
        .arg(&part)
        .arg(url)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| format!("curl.exe: {e}"))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&part);
        return Err(format!("couldn't download the wallpaper: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let mut head = [0u8; 8];
    let kind = {
        use std::io::Read;
        let mut f = std::fs::File::open(&part).map_err(|e| e.to_string())?;
        let n = f.read(&mut head).map_err(|e| e.to_string())?;
        kind_of(&head[..n])
    };
    let Some(ext) = kind else {
        let _ = std::fs::remove_file(&part);
        return Err("the wallpaper link isn't a JPEG, PNG or BMP image".into());
    };
    let path = stem.with_extension(ext);
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    log::info!("wallpaper: downloaded {} from {}", path.display(), host_of(url));
    Ok(path)
}

/// `%NAME%` replaced with the environment variable (as Windows paths write them).
fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        let Some(len) = rest[start + 1..].find('%') else { break };
        let name = &rest[start + 1..start + 1 + len];
        out.push_str(&rest[..start]);
        match std::env::var(name) {
            Ok(v) if !name.is_empty() => out.push_str(&v),
            _ => out.push_str(&rest[start..start + len + 2]),
        }
        rest = &rest[start + len + 2..];
    }
    out + rest
}

/// A theme's `"wallpaper"` value as a suggestion: a gradient that parses, or an image
/// file that exists (absolute, with `%VARIABLES%`, or relative to `theme_dir`).
pub fn suggestion(value: &str, theme_dir: Option<&std::path::Path>) -> Option<Suggestion> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.starts_with("linear-gradient(") {
        return parse_gradient(value).map(|_| Suggestion::Gradient(value.to_string()));
    }
    if value.starts_with("https://") {
        return is_url(value).then(|| Suggestion::Url(value.to_string()));
    }
    let path = std::path::PathBuf::from(expand_env(value));
    let path = if path.is_absolute() { path } else { theme_dir?.join(path) };
    path.is_file().then_some(Suggestion::File(path))
}

/// `linear-gradient(<angle>deg, <colour> [<pos>%], ...)` as (angle, [r, g, b, pos 0-1]).
/// Without an angle it runs top to bottom (180deg); stops without a position spread evenly.
pub fn parse_gradient(g: &str) -> Option<(f32, Vec<[f32; 4]>)> {
    let inner = g.trim().strip_prefix("linear-gradient(")?.strip_suffix(')')?;
    // Split on commas outside parentheses (rgba(...) has its own).
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (i, ch) in inner.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[start..].trim());
    let mut angle = 180.0;
    if let Some(a) = parts.first().and_then(|p| p.strip_suffix("deg")).and_then(|a| a.trim().parse::<f32>().ok()) {
        angle = a;
        parts.remove(0);
    }
    let mut stops: Vec<(nsh_core::prelude::Rgba, Option<f32>)> = Vec::new();
    for p in parts {
        let (color, pos) = match p.rsplit_once(' ') {
            Some((c, pos)) if pos.ends_with('%') => (c.trim(), pos.trim_end_matches('%').parse::<f32>().ok().map(|v| v / 100.0)),
            _ => (p, None),
        };
        stops.push((crate::theme::parse_color(color)?, pos));
    }
    if stops.len() < 2 {
        return None;
    }
    let n = stops.len() - 1;
    let out = stops
        .iter()
        .enumerate()
        .map(|(i, (c, pos))| [c.r, c.g, c.b, pos.unwrap_or(i as f32 / n as f32).clamp(0.0, 1.0)])
        .collect();
    Some((angle, out))
}

/// The gradient as RGBA pixels, the way CSS lays a linear gradient over a box, with a
/// little dither so dark gradients don't band.
fn render_gradient(spec: &str, w: u32, h: u32) -> Option<Vec<u8>> {
    let (angle, stops) = parse_gradient(spec)?;
    let a = angle.to_radians();
    let (dx, dy) = (a.sin(), -a.cos());
    let len = (w as f32 * dx.abs() + h as f32 * dy.abs()).max(1.0);
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let t = (((x as f32 + 0.5 - w as f32 / 2.0) * dx + (y as f32 + 0.5 - h as f32 / 2.0) * dy) / len + 0.5).clamp(0.0, 1.0);
            let i = stops.iter().position(|s| s[3] >= t).unwrap_or(stops.len() - 1);
            let c = if i == 0 {
                [stops[0][0], stops[0][1], stops[0][2]]
            } else {
                let (s0, s1) = (stops[i - 1], stops[i]);
                let f = if s1[3] > s0[3] { (t - s0[3]) / (s1[3] - s0[3]) } else { 1.0 };
                [s0[0] + (s1[0] - s0[0]) * f, s0[1] + (s1[1] - s0[1]) * f, s0[2] + (s1[2] - s0[2]) * f]
            };
            // A hash of the position, -0.5..0.5 of a step.
            let noise = ((x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)) % 1000) as f32 / 1000.0 - 0.5;
            for ch in c {
                px.push((ch * 255.0 + noise).round().clamp(0.0, 255.0) as u8);
            }
            px.push(255);
        }
    }
    Some(px)
}

/// A small picture of the suggestion for the Appearance page, as `ui::app_icon` takes
/// it: a data URL for a gradient (cached), the shell's thumbnail key for a file (a link's
/// once it's downloaded; until you use it, nothing is fetched).
pub fn thumbnail_key(s: &Suggestion) -> Option<String> {
    static GRADIENT_THUMBS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
        std::sync::LazyLock::new(Default::default);
    match s {
        Suggestion::File(p) => Some(format!("thumb:{}", p.display())),
        Suggestion::Url(u) => downloaded(u).map(|p| format!("thumb:{}", p.display())),
        Suggestion::Gradient(g) => {
            if let Some(url) = GRADIENT_THUMBS.lock().unwrap().get(g).cloned() {
                return Some(url);
            }
            use base64::Engine;
            let (w, h) = (160, 100);
            let png = crate::services::icons::encode_png(w, h, &render_gradient(g, w, h)?).ok()?;
            let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png));
            let mut cache = GRADIENT_THUMBS.lock().unwrap();
            if cache.len() >= 32 {
                cache.clear();
            }
            cache.insert(g.clone(), url.clone());
            Some(url)
        }
    }
}

/// Where a gradient suggestion is rendered to (one file per gradient).
fn rendered_path(spec: &str) -> std::path::PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    spec.hash(&mut h);
    crate::paths::local_dir().join("wallpapers").join(format!("gradient-{:016x}.png", h.finish()))
}

/// The file a suggestion sets as the wallpaper.
fn file_of(s: &Suggestion) -> std::path::PathBuf {
    match s {
        Suggestion::File(p) => p.clone(),
        Suggestion::Gradient(g) => rendered_path(g),
        Suggestion::Url(u) => downloaded(u).unwrap_or_else(|| url_stem(u).with_extension("jpg")),
    }
}

/// The suggestion is the wallpaper now.
pub fn in_use(s: &Suggestion, current: &str) -> bool {
    file_of(s).to_string_lossy().eq_ignore_ascii_case(current)
}

fn gradient_size(w: i32, h: i32) -> Result<(u32, u32), String> {
    if w <= 0 || h <= 0 { return Err("Display disconnected".into()); }
    let scale = (4096. / w.max(h) as f64).min(1.);
    Ok(((w as f64 * scale).round().max(1.) as u32, (h as f64 * scale).round().max(1.) as u32))
}

fn prepare(s: &Suggestion, size: Option<(u32, u32)>) -> Result<std::path::PathBuf, String> {
    let path = match s {
        Suggestion::Url(u) => match downloaded(u) { Some(p) => p, None => download(u)? },
        Suggestion::Gradient(g) if size.is_some() => {
            let (w,h) = size.unwrap();
            rendered_path(&format!("{w}x{h}:{g}"))
        }
        _ => file_of(s),
    };
    if let Suggestion::Gradient(g) = s {
        if !path.is_file() {
            use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
            let (w, h) = size.unwrap_or_else(|| unsafe {
                (GetSystemMetrics(SM_CXSCREEN).max(640) as u32, GetSystemMetrics(SM_CYSCREEN).max(480) as u32)
            });
            let px = render_gradient(g, w, h).ok_or("The gradient doesn't parse")?;
            let png = crate::services::icons::encode_png(w, h, &px)?;
            std::fs::create_dir_all(path.parent().ok_or("No folder")?).map_err(|e| e.to_string())?;
            crate::paths::write_atomic(&path, &png, false).map_err(|e| e.to_string())?;
        }
    }
    if !path.is_file() { return Err("Wallpaper file unavailable".into()); }
    Ok(path)
}

/// Never fall back to the system-wide setter if the chosen monitor disappears.
pub fn apply_to(id: u64, suggestion: &Suggestion) -> Result<(), String> {
    let _com = super::win::ComGuard::sta();
    let (_, path) = crate::displays::native(id).ok_or("Display disconnected")?;
    let target = windows::core::HSTRING::from(path);
    let shell: IDesktopWallpaper = unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }.map_err(|e| e.to_string())?;
    let rect = unsafe { shell.GetMonitorRECT(&target) }.map_err(|e| e.to_string())?;
    let size = gradient_size(rect.right - rect.left, rect.bottom - rect.top)?;
    let image = prepare(suggestion, Some(size))?;
    let file = windows::core::HSTRING::from(image.as_os_str());
    if crate::displays::native(id).is_none() { return Err("Display disconnected".into()); }
    unsafe { shell.SetWallpaper(&target, &file) }.map_err(|e| e.to_string())?;
    refresh();
    Ok(())
}

/// Make the suggestion the desktop wallpaper (rendering a gradient first, at the
/// primary screen's size; downloading a link's image the first time). Blocks: call it
/// off the UI thread.
pub fn apply(s: &Suggestion) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::WindowsAndMessaging::{SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE};
    let path = prepare(s, None)?;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is a NUL-terminated path that outlives the call.
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(wide.as_ptr() as *mut _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) }.map_err(|e| e.to_string())?;
    log::info!("wallpaper: {}", path.display());
    refresh();
    Ok(())
}

#[cfg(test)]
mod suggestion_tests {
    use super::*;

    #[test]
    fn per_monitor_wallpaper_falls_back_only_for_missing_screens() {
        let state = WallpaperState { path: "global".into(), monitors: [(1, "left".into()), (2, String::new())].into(), revision: 1 };
        assert_eq!(state.for_display(1), "left");
        assert_eq!(state.for_display(2), "");
        assert_eq!(state.for_display(3), "global");
        assert_eq!(gradient_size(1440,2560).unwrap(), (1440,2560));
        assert_eq!(gradient_size(7680,4320).unwrap(), (4096,2304));
        assert!(gradient_size(0,0).is_err());
    }

    #[test]
    fn parses_gradients_and_paths() {
        let (angle, stops) = parse_gradient("linear-gradient(150deg, #6B5236 0%, rgba(62, 46, 30, 1) 50%, #1E160E 100%)").unwrap();
        assert_eq!(angle, 150.0);
        assert_eq!(stops.len(), 3);
        assert!((stops[1][3] - 0.5).abs() < 1e-6);
        // No angle, no positions: top to bottom, evenly.
        let (angle, stops) = parse_gradient("linear-gradient(#000000, #FFFFFF, #000000)").unwrap();
        assert_eq!(angle, 180.0);
        assert!((stops[1][3] - 0.5).abs() < 1e-6);
        assert!(parse_gradient("linear-gradient(#000000)").is_none());
        assert!(suggestion("linear-gradient(nonsense)", None).is_none());
        assert_eq!(expand_env("%NO_SUCH_VAR_X%\\a"), "%NO_SUCH_VAR_X%\\a");
        assert!(suggestion("does-not-exist.jpg", Some(std::path::Path::new("C:\\"))).is_none());
        // Links: https only, with a host, no spaces.
        assert_eq!(suggestion("https://images.example.com/a.jpg", None), Some(Suggestion::Url("https://images.example.com/a.jpg".into())));
        assert!(suggestion("http://images.example.com/a.jpg", None).is_none());
        assert!(suggestion("https:///a.jpg", None).is_none());
        assert!(suggestion("https://example.com/a b.jpg", None).is_none());
        assert_eq!(host_of("https://user@images.example.com:443/a.jpg?x=1"), "images.example.com:443");
    }

    #[test]
    fn knows_images_by_their_first_bytes() {
        assert_eq!(kind_of(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(kind_of(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]), Some("png"));
        assert_eq!(kind_of(b"BM\0\0"), Some("bmp"));
        assert_eq!(kind_of(b"<html>"), None);
    }

    #[test]
    fn bundled_themes_suggest_a_wallpaper() {
        for (id, json) in crate::theme::BUNDLED {
            let v: serde_json::Value = serde_json::from_str(json).unwrap();
            let w = v["wallpaper"].as_str().unwrap_or_else(|| panic!("{id} has no wallpaper"));
            // A gradient that parses, or one of Windows' own wallpapers.
            assert!(parse_gradient(w).is_some() || w.starts_with(r"%SystemRoot%\Web\Wallpaper\"), "{id}: {w}");
        }
    }

    #[test]
    fn renders_top_to_bottom() {
        let px = render_gradient("linear-gradient(180deg, #000000 0%, #FFFFFF 100%)", 4, 10).unwrap();
        assert!(px[0] < 30, "top is dark");
        assert!(px[9 * 4 * 4] > 225, "bottom is light");
    }
}
