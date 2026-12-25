//! Pond's feedback indicators (BottomControls' keyboard volume, BrightnessFeedback,
//! KeyboardFeedback): a short-lived
//! card when the volume, the display brightness or the keyboard layout changes.
//!
//! - Expanded sidebar (no fullscreen app): drawn inside the sidebar of the screen with
//!   the focused window (the volume above the bottom controls' buttons, brightness above
//!   the controls, layouts at the end of the top stack), see `app.rs`.
//! - Collapsed sidebar or a fullscreen app: a click-through window that never takes the
//!   focus. Volume sits beside the collapsed controls; the others (and everything over a
//!   fullscreen app) centre at the bottom of the screen, as in Pond.
//!
//! The services ask through `shell::osd::show` (any thread); this decides where it
//! shows. Windows' own volume and brightness flyouts still appear too.

use std::cell::Cell;
use std::time::Duration;

use nsh_core::desktop::{WindowAttributes, WindowKind, WindowLevel, WindowPointerEvents, WindowPosition};
use nsh_core::element::desktop::{displays, window};
use nsh_core::prelude::*;

use crate::config::Config;
use crate::hub;
use crate::services::audio::AudioState;
use crate::services::brightness::BrightnessState;
use crate::services::keyboard::KeyboardState;
use crate::shell::osd::Request;
use crate::ui::*;

/// Pond: dismissTimer 1200 ms.
const VISIBLE: Duration = Duration::from_millis(1200);
/// Pond: sidebarCardExpandedWidth.
const WIDTH: f32 = 156.0;

#[derive(Clone, PartialEq, Debug)]
pub struct Feedback {
    pub kind: &'static str,
    /// The screen it's on (device name).
    pub monitor: String,
    /// Drawn inside the expanded sidebar rather than the OSD window.
    pub inline: bool,
    fullscreen: bool,
    revision: u64,
}

thread_local! {
    static FEEDBACK: Cell<Option<Signal<Option<Feedback>>>> = const { Cell::new(None) };
}

fn state() -> Signal<Option<Feedback>> {
    FEEDBACK.with(|c| match c.get() {
        Some(s) => s,
        None => {
            let s = Owner::detached().run(|| signal(None));
            c.set(Some(s));
            s
        }
    })
}

/// The kind shown inline in the sidebar on screen `monitor`, if any (reactive).
pub fn inline_on(monitor: Option<&str>) -> Option<&'static str> {
    state().get().filter(|f| f.inline && Some(f.monitor.as_str()) == monitor && progress() < 0.56).map(|f| f.kind)
}

/// Follow the services' requests (once, in the app root).
pub fn follow(config: ReadSignal<Option<Config>>) {
    let requests = hub::subscribe::<Request>("feedback-request");
    effect(move || {
        let Some(r) = requests.get() else { return };
        // Only a new request shows the card. Everything else is read untracked: a popup
        // closing (Clear all empties the center) or the sidebar folding would otherwise
        // replay the last request and flash the volume.
        untracked(move || show(r, config));
    });
}

fn show(r: Request, config: ReadSignal<Option<Config>>) {
    if !config.get_untracked().map(|c| c.feedback.enabled).unwrap_or(true) {
        return;
    }
    // The open Sound panel already shows the volume (Pond hides it then too).
    if r.kind == "volume" && crate::popup::current().is_some_and(|o| o.name == "audio") {
        return;
    }
    let inline = crate::ipc::sidebar_on(&r.monitor).is_some_and(|cx| cx.progress.get() < 0.56) && !r.fullscreen;
    let s = state();
    s.set(Some(Feedback { kind: r.kind, monitor: r.monitor.clone(), inline, fullscreen: r.fullscreen, revision: r.seq }));
    let revision = r.seq;
    set_timeout(VISIBLE, move || {
        if s.get_untracked().is_some_and(|f| f.revision == revision) {
            s.set(None);
        }
    });
}

// ---------- the indicators ----------

/// The output volume as Pond's slider, read-only.
pub fn volume(width: f32) -> View {
    let audio = hub::subscribe::<AudioState>("audio");
    view().pointer_events(PointerEvents::None).child(slider(
        width,
        move || audio.get().map(|a| a.output.volume).unwrap_or(0.0),
        move || audio.get().is_some_and(|a| a.output.muted),
        || false,
        move || theme().el.sidebar_slider_track,
        |_| {},
    ))
}

/// Pond BrightnessFeedback's indicator: a sun and ten dots.
pub fn brightness() -> View {
    let state = hub::subscribe::<BrightnessState>("brightness");
    let lit = move || (state.get().map(|b| b.value).unwrap_or(0.0).clamp(0.0, 1.0) * 10.0).round() as usize;
    view()
        .h(px(36.0))
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(9.0))
        .child(icon("brightness", 16.0, tok(|t| t.text)))
        .child(
            view().flex_row().gap(px(5.0)).children(
                (0..10)
                    .map(|i| {
                        view()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded(px(3.0))
                            .bg(move || if i < lit() { theme().text } else { fade(theme().card_text, 0.2) })
                            .into_element()
                    })
                    .collect::<Vec<_>>(),
            ),
        )
}

/// Pond KeyboardFeedback's card: every layout, the active one marked.
pub fn keyboard() -> View {
    let state = hub::subscribe::<KeyboardState>("keyboard");
    let layouts = move || state.get().map(|k| k.layouts.into_iter().enumerate().collect::<Vec<_>>()).unwrap_or_default();
    let index = move || state.get().map(|k| k.index).unwrap_or(0);
    view().p(px(16.0)).gap(px(12.0)).child(each(
        layouts,
        |(i, name): &(usize, String)| (*i, name.clone()),
        move |row, _| {
            let (i, name) = row.get_untracked();
            view()
                .h(px(16.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(label(name).flex_1().number_of_lines(1).text_size(px(13.0)).font_weight(FontWeight::MEDIUM).opacity(0.6))
                .child(
                    view()
                        .w(px(16.0))
                        .h(px(16.0))
                        .rounded(px(8.0))
                        .items_center()
                        .justify_center()
                        .bg(tok(|t| fade(t.card_text, 0.2)))
                        .child(view().w(px(12.0)).h(px(12.0)).rounded(px(6.0)).bg(tok(|t| t.text)).hide_if(move || index() != i)),
                )
        },
    ))
}

fn indicator(kind: &'static str) -> AnyElement {
    match kind {
        "volume" => view().pl(px(12.0)).pt(px(2.0)).child(volume(132.0)).into_element(),
        "brightness" => brightness().into_element(),
        _ => keyboard().into_element(),
    }
}

// ---------- the window (collapsed sidebar or fullscreen app) ----------

fn height(kind: &str) -> f32 {
    match kind {
        "keyboard" => {
            let n = hub::get::<KeyboardState>("keyboard").map(|k| k.layouts.len()).unwrap_or(1).max(1);
            20.0 + 28.0 * n as f32
        }
        _ => 36.0,
    }
}

fn attributes() -> WindowAttributes {
    let mut a = WindowAttributes::default();
    a.transparent = Some(true);
    a.taskbar = Some(false);
    a.level = Some(WindowLevel::AboveDock);
    a.focusable = Some(false);
    a.activate = Some(false);
    // Click-through: it never gets in the way of what's under it.
    a.pointer_events = Some(WindowPointerEvents::None);
    a.close_on_blur = Some(false);
    a.close_on_escape = Some(false);
    a.shadow = Some(false);
    a.resizable = Some(false);
    a.movable = Some(false);
    a
}

/// Where the window goes for `f`: beside the collapsed controls (volume), else centred
/// on the area right of the collapsed sidebar, near the bottom; Pond's places.
fn place(f: &Feedback) -> Option<Point<Points>> {
    let cx = crate::ipc::sidebar_on(&f.monitor)?;
    let d = displays().into_iter().find(|d| d.id.0 == cx.display)?;
    let (strip, _) = crate::popup::strip_origin(cx);
    let (b, h) = (d.bounds, height(f.kind));
    let bottom = b.origin.y.0 + b.size.height.0;
    Some(if f.kind == "volume" && !f.fullscreen {
        Point { x: px(crate::displays::beside(cx.right.get(), strip.x.0, cx.reserved.get(), WIDTH, 4.0)), y: px(bottom - 96.0 - h) }
    } else {
        let (left, right) = if cx.right.get() {
            (b.origin.x.0, strip.x.0)
        } else {
            (strip.x.0 + cx.reserved.get(), b.origin.x.0 + b.size.width.0)
        };
        Point { x: px(left + (right - left - WIDTH) / 2.0), y: px(bottom - 40.0 - h) }
    })
}

/// The OSD window, while there's feedback to show outside the sidebar (in the app root).
pub fn osd_window() -> impl IntoElement {
    each(
        move || state().get().filter(|f| !f.inline).into_iter().collect::<Vec<_>>(),
        // A new window for each request: the kind or the place may differ.
        |f: &Feedback| f.revision,
        |f, _| {
            let f = f.get_untracked();
            let Some(at) = place(&f) else { return view().into_element() };
            let kind = f.kind;
            window()
                .id("osd")
                .kind(WindowKind::Popup)
                .title("Vijver feedback")
                .default_position(WindowPosition::At(at))
                .default_size(Size { width: px(WIDTH), height: px(height(kind)) })
                .attributes(attributes())
                .content(move || {
                    view()
                        .w(px(WIDTH))
                        .h(px(height(kind)))
                        .rounded(move || px(theme().panel_radius.min(8.0)))
                        .overflow_hidden()
                        .border_1()
                        .border_color(tok(|t| t.panel_outline))
                        .bg(move || {
                            let t = theme();
                            if t.panel_gradient.is_empty() { t.panel_fill } else { t.panel_gradient[0] }
                        })
                        .child(indicator(kind))
                })
                .into_element()
        },
    )
}
