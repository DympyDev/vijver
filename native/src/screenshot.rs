//! Pond's screenshot/Preview.qml (the Svelte port's `ScreenshotPreview`): the newest
//! screenshot above the bottom controls for 30 s, on the screen that took it
//! (`services/screenshots.rs` watches the Screenshots folder): 156 × 112, 48 × 48
//! collapsed. Hover shows dismiss and copy; clicking the picture opens it (Pond drags it
//! out instead). Collapsed, a click copies. "Copy'd" shows while it's freshly on the
//! clipboard.

use nsh_core::prelude::*;

use crate::cards::SidebarCx;
use crate::hub::{self, AppHandle};
use crate::services::screenshots::{self, ScreenshotState};
use crate::ui::*;

/// Run a service call on a thread (copying decodes the PNG).
fn call(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = f() {
            log::warn!("screenshot: {e}");
        }
    });
}

/// Pond's round white action button with a dark glyph.
fn action(glyph: &'static str, hovered: Signal<bool>, on_press: impl Fn() + 'static) -> View {
    view()
        .absolute()
        .top(px(8.0))
        .w(px(30.0))
        .h(px(30.0))
        .rounded(px(15.0))
        .items_center()
        .justify_center()
        .bg(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 })
        .opacity(move || if hovered.get() { 1.0f32 } else { 0.0 })
        .transition()
        .duration(120.0)
        .hover(|s| s.scale(1.133))
        .on_press(on_press)
        .child(image(move || SharedString::from(icon_path(glyph))).w(px(14.0)).h(px(14.0)).tint_color(Rgba { r: 0.1, g: 0.1, b: 0.1, a: 1.0 }))
}

pub fn preview(cx: SidebarCx) -> impl IntoElement {
    let state = hub::subscribe::<ScreenshotState>("screenshot");
    let s = move || state.get().unwrap_or_default();
    // The screen it was taken on: the sidebar whose device that is.
    let shown = move || s().path.is_some() && s().monitor.is_some() && s().monitor == cx.monitor.get();
    let thumb = move || s().path.and_then(|p| app_icon(&format!("thumb:{p}")));
    let collapsed = move || progress() > 0.5;
    let hovered = signal(false);

    view()
        .mt(px(CARD_GAP))
        .w(move || px(if collapsed() { CARD_COLLAPSED } else { CARD_EXPANDED }))
        .h(move || px(if collapsed() { 48.0 } else { 112.0 }))
        .flex_shrink(0.0)
        .rounded(px(12.0))
        .shadow_lg()
        .hide_if(move || !shown())
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .child(
            // The picture: a click opens it (copies it, collapsed).
            view()
                .absolute()
                .inset_0()
                .rounded(px(12.0))
                .overflow_hidden()
                .bg(Rgba { r: 0.44, g: 0.44, b: 0.44, a: 1.0 })
                .on_press(move || {
                    if collapsed() {
                        call(|| screenshots::screenshot_copy(AppHandle));
                    } else {
                        call(|| screenshots::screenshot_open(AppHandle));
                    }
                })
                .child(when(
                    move || thumb().is_some(),
                    move || image(move || SharedString::from(thumb().unwrap_or_default())).absolute().inset_0().object_fit(nsh_core::ResizeMode::Cover),
                ))
                .child(
                    view()
                        .absolute()
                        .inset_0()
                        .bg(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 })
                        .opacity(move || if hovered.get() { 0.5f32 } else { 0.1 })
                        .transition_opacity()
                        .duration(120.0)
                        .pointer_events(PointerEvents::None),
                )
                .child(
                    view()
                        .absolute()
                        .inset_0()
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.14 })
                        .pointer_events(PointerEvents::None),
                ),
        )
        .child(action("screenshot-close", hovered, || screenshots::screenshot_dismiss(AppHandle)).left(px(8.0)).hide_if(collapsed))
        .child(action("screenshot-copy", hovered, || call(|| screenshots::screenshot_copy(AppHandle))).right(px(8.0)).hide_if(collapsed))
        .child(
            // "Copy'd": above the picture while it's freshly on the clipboard.
            view()
                .absolute()
                .top(px(-13.0))
                .left(px((CARD_EXPANDED - 60.0) / 2.0))
                .w(px(60.0))
                .h(px(25.0))
                .rounded(px(13.0))
                .items_center()
                .justify_center()
                .bg(tok(|t| t.accent))
                .pointer_events(PointerEvents::None)
                .hide_if(move || collapsed() || !s().copied)
                .child(label("Copy’d").text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(tok(|t| t.on_accent))),
        )
}
