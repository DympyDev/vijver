//! A live picture of another app's window: an NSH native component, `vijver.thumbnail`
//! (prop `hwnd`), for the workspace overview (overview.rs). Windows draws it: a DWM
//! thumbnail, composed by the system from the window as it is (no capture, no copy),
//! into the overview's window at the place NSH gives the component.
//!
//! A DWM thumbnail goes into a top-level window, so the component holds a place in the
//! layout (an empty composition visual, which makes NSH report where it drew it with
//! every frame: `placed`) and moves the thumbnail there: cropped to the window's
//! visible frame (no invisible resize borders), clipped where a scroll view clips it,
//! hidden while it isn't drawn. A minimised window has nothing to show; the view behind
//! the component (the app's icon) shows instead.

use nsh_platform_windows::{ComponentContext, Components, NativeComponent, Placement};
use serde_json::Value;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::DirectComposition::{IDCompositionDesktopDevice, IDCompositionVisual2};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
    DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

/// The component's name, for `native(COMPONENT)`.
pub const COMPONENT: &str = "vijver.thumbnail";

/// The title of the window thumbnails are drawn into (the overview's).
pub const HOST_TITLE: &str = "Vijver overview";

pub fn register(components: &Components) {
    components.register(COMPONENT, std::rc::Rc::new(|_: ComponentContext| Box::new(Thumbnail::default()) as Box<dyn NativeComponent>));
}

/// A window's visible frame as a part of its window rectangle (DWM's extended frame
/// bounds, without the invisible resize borders): (offset x, offset y, width, height).
pub fn frame(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    let h = HWND(hwnd as *mut _);
    let (mut window, mut frame) = (RECT::default(), RECT::default());
    // SAFETY: plain queries about a window; a gone window fails and gives None.
    unsafe {
        GetWindowRect(h, &mut window).ok()?;
        DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut frame as *mut RECT as *mut _, std::mem::size_of::<RECT>() as u32).ok()?;
    }
    let (w, ht) = (frame.right - frame.left, frame.bottom - frame.top);
    (w > 0 && ht > 0).then_some((frame.left - window.left, frame.top - window.top, w, ht))
}

#[derive(Default)]
struct Thumbnail {
    source: Option<isize>,
    host: Option<HWND>,
    thumb: Option<isize>,
    /// Don't retry `DwmRegisterThumbnail` every frame for an HWND that already failed.
    failed: bool,
    /// Cached `frame(source)` so we don't issue synchronous DWM RPCs on every frame.
    cached_frame: Option<(std::time::Instant, Option<(i32, i32, i32, i32)>)>,
    /// What it last told DWM, so a frame that changes nothing calls nothing.
    shown: Option<(RECT, RECT, u8)>,
}

impl Thumbnail {
    fn release(&mut self) {
        if let Some(t) = self.thumb.take() {
            // SAFETY: a thumbnail this component registered.
            let _ = unsafe { DwmUnregisterThumbnail(t) };
        }
        self.failed = false;
        self.cached_frame = None;
        self.shown = None;
    }

    fn source_frame(&mut self) -> Option<(i32, i32, i32, i32)> {
        let source = self.source?;
        if let Some((at, cached)) = self.cached_frame
            && at.elapsed() < std::time::Duration::from_millis(250)
        {
            return cached;
        }
        let f = frame(source);
        self.cached_frame = Some((std::time::Instant::now(), f));
        f
    }

    fn hide(&mut self) {
        if let Some(t) = self.thumb
            && self.shown.is_some()
        {
            let props = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_VISIBLE, fVisible: false.into(), ..Default::default() };
            // SAFETY: a thumbnail this component registered.
            let _ = unsafe { DwmUpdateThumbnailProperties(t, &props) };
        }
        self.shown = None;
    }

    /// The thumbnail of `source` in the overview's window, registered on first use.
    fn thumb(&mut self) -> Option<isize> {
        if self.thumb.is_some() || self.failed {
            return self.thumb;
        }
        let source = self.source?;
        let host = match self.host {
            Some(h) => h,
            None => {
                let h = crate::win::find_own_window(HOST_TITLE)?;
                self.host = Some(h);
                h
            }
        };
        // SAFETY: registering a thumbnail of a window into one of ours; a gone source fails.
        match unsafe { DwmRegisterThumbnail(host, HWND(source as *mut _)) } {
            Ok(t) => self.thumb = Some(t),
            Err(e) => {
                self.failed = true;
                log::warn!("overview: no thumbnail of window {source}: {e}");
            }
        }
        self.thumb
    }
}

impl NativeComponent for Thumbnail {
    fn composed(&self) -> bool {
        true
    }

    /// An empty visual: it shows nothing itself, but makes NSH report where it is.
    fn visual(&mut self, device: &IDCompositionDesktopDevice) -> Option<IDCompositionVisual2> {
        // SAFETY: a plain visual on the window's own composition device.
        unsafe { device.CreateVisual() }.ok()
    }

    fn placed(&mut self, at: Option<Placement>) {
        let Some(at) = at else { return self.hide() };
        let Some((sx, sy, sw, sh)) = self.source_frame() else { return self.hide() };
        let m = at.matrix;
        let dest = (m.M31, m.M32, m.M31 + at.size.0 as f32 * m.M11, m.M32 + at.size.1 as f32 * m.M22);
        // What a scroll view or the window leaves of it, and the part of the source that is.
        let visible = (dest.0.max(at.clip.left), dest.1.max(at.clip.top), dest.2.min(at.clip.right), dest.3.min(at.clip.bottom));
        let (dw, dh) = (dest.2 - dest.0, dest.3 - dest.1);
        if visible.2 - visible.0 < 1.0 || visible.3 - visible.1 < 1.0 || dw < 1.0 || dh < 1.0 || at.alpha <= 0.0 {
            return self.hide();
        }
        let source_x = |x: f32| sx + ((x - dest.0) / dw * sw as f32).round() as i32;
        let source_y = |y: f32| sy + ((y - dest.1) / dh * sh as f32).round() as i32;
        let rect_dest = RECT { left: visible.0.round() as i32, top: visible.1.round() as i32, right: visible.2.round() as i32, bottom: visible.3.round() as i32 };
        let rect_source = RECT { left: source_x(visible.0), top: source_y(visible.1), right: source_x(visible.2), bottom: source_y(visible.3) };
        let opacity = (at.alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        if self.shown == Some((rect_dest, rect_source, opacity)) {
            return;
        }
        let Some(t) = self.thumb() else { return };
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: rect_dest,
            rcSource: rect_source,
            opacity,
            fVisible: true.into(),
            fSourceClientAreaOnly: false.into(),
        };
        // SAFETY: a thumbnail this component registered.
        if unsafe { DwmUpdateThumbnailProperties(t, &props) }.is_ok() {
            self.shown = Some((rect_dest, rect_source, opacity));
        }
    }

    fn set_prop(&mut self, name: &str, value: Option<&Value>) {
        if name != "hwnd" {
            return;
        }
        let source = value.and_then(Value::as_i64).map(|h| h as isize);
        if source != self.source {
            self.release();
            self.source = source;
        }
    }
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        self.release();
    }
}
