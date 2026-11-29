//! Pond's audio/Devices.qml (the Svelte port's `AudioPanel.svelte`): Output / Input
//! tabs, a volume slider for the default device, and the device list (click one to
//! make it the default). Runs on the audio service as it was.

use crate::hub;
use crate::services::audio::{self, AudioState, Device, Endpoint};
use crate::ui::*;
use nsh_core::prelude::*;

const WIDTH: f32 = 316.0;
const ROW: f32 = 40.0;

/// The panel's height for `devices` rows (at most four show; more scroll), so the
/// popup can open at its final place before it measures itself.
pub fn height(state: Option<&AudioState>, input: bool) -> f32 {
    let n = state.map(|s| if input { s.input.devices.len() } else { s.output.devices.len() }).unwrap_or(0);
    114.0 + n.clamp(1, 4) as f32 * ROW
}

/// Run an audio command off the UI thread (they wait on the audio service's thread).
fn act(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    crate::ui::off_thread(async move {
        if let Err(e) = f() {
            log::warn!("audio: {e}");
        }
    });
}

pub fn audio() -> impl IntoElement {
    let state = hub::subscribe::<AudioState>("audio");
    let input = signal(false);
    let kind = move || if input.get() { "input" } else { "output" };
    let ep = move || -> Endpoint {
        let s = state.get().unwrap_or_default();
        if input.get() { s.input } else { s.output }
    };
    let rows = move || ep().devices.len().clamp(1, 4) as f32;

    let tab = |label: &'static str, x: f32, w: f32, is_input: bool| {
        text(label)
            .absolute()
            .left(px(x))
            .top(px(12.0))
            .w(px(w))
            .h(px(40.0))
            .pl(px(4.0))
            .font_family(move || SharedString::from(theme().font_display))
            .text_size(px(20.0))
            .line_height(px(40.0))
            .text_color(tok(|t| t.text))
            .opacity(move || if input.get() == is_input { 1.0f32 } else { 0.3 })
            .hover(|s| s.opacity(0.6))
            .on_press(move || input.set(is_input))
    };

    let row = move |d: ReadSignal<Device>| {
        let selected = move || ep().default_id.as_deref() == Some(d.get().id.as_str());
        view()
            .w(px(300.0))
            .h(px(ROW))
            .rounded(px(12.0))
            .transition_colors()
            .hover(|s| s.bg(tok(|t| t.panel_row_hover)))
            .on_press(move || {
                if !selected() {
                    let id = d.get_untracked().id;
                    act(move || audio::audio_set_default(id));
                }
            })
            .child(
                text(move || SharedString::from(d.get().name))
                    .absolute()
                    .left(px(12.0))
                    .top(px(0.0))
                    .w(px(244.0))
                    .line_height(px(ROW))
                    .number_of_lines(1)
                    .font_family(move || SharedString::from(theme().font))
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tok(|t| t.text)),
            )
            .child(
                // Pond's radio: an outline, filled with a check when it's the default.
                view()
                    .absolute()
                    .left(px(272.0))
                    .top(px(12.0))
                    .w(px(16.0))
                    .h(px(16.0))
                    .rounded(px(8.0))
                    .items_center()
                    .justify_center()
                    .border_1()
                    .border_color(move || if selected() { Rgba { a: 0.0, ..theme().text } } else { theme().text })
                    .bg(move || if selected() { theme().text } else { Rgba { a: 0.0, ..theme().text } })
                    .opacity(move || if selected() { 1.0f32 } else { 0.3 })
                    .child(
                        icon("check", 12.0, tok(|t| if crate::theme::luminance(t.text) > 0.4 { Rgba { r: 0.11, g: 0.11, b: 0.12, a: 1.0 } } else { Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } }))
                            .hide_if(move || !selected()),
                    ),
            )
    };

    view()
        .w(px(WIDTH))
        .h(move || px(114.0 + rows() * ROW))
        .child(tab("Output", 16.0, 75.0, false))
        .child(tab("Input", 91.0, 65.0, true))
        .child(
            view().absolute().left(px(20.0)).top(px(55.0)).child(slider(
                276.0,
                move || ep().volume,
                move || !input.get() && ep().muted,
                move || !ep().available,
                move || theme().el.slider_track,
                move |v| {
                    let k = kind().to_string();
                    act(move || audio::audio_set_volume(k, v));
                },
            )),
        )
        .child(view().absolute().left(px(20.0)).top(px(97.0)).w(px(276.0)).h(px(1.0)).bg(tok(|t| t.outline)))
        .child(
            scroll()
                .absolute()
                .left(px(8.0))
                .top(px(98.0))
                .w(px(300.0))
                .bottom(px(0.0))
                .child(
                    view()
                        .py(px(8.0))
                        .child(each(move || ep().devices, |d: &Device| d.id.clone(), move |d, _| row(d)))
                        .child(
                            text(move || SharedString::from(if input.get() { "No input devices" } else { "No output devices" }))
                                .mx(px(12.0))
                                .my(px(8.0))
                                .font_family(move || SharedString::from(theme().font))
                                .text_size(px(13.0))
                                .text_color(tok(|t| t.text))
                                .opacity(0.5)
                                .hide_if(move || !ep().devices.is_empty()),
                        ),
                ),
        )
}
