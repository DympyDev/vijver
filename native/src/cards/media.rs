//! Pond's media card: cover art, title and artist, previous / play-pause / next.
//! Hidden while nothing plays (the media service decides, after `hide_after`).

use crate::hub;
use crate::services::media::{self, MediaState};
use crate::ui::*;
use nsh_core::prelude::*;

fn act(f: fn() -> Result<(), String>) {
    // Media session calls are WinRT requests: off the engine thread.
    crate::ui::off_thread(async move {
        if let Err(e) = f() {
            log::warn!("media: {e}");
        }
    });
}

fn control(name: &'static str, enabled: impl Fn() -> bool + Copy + 'static, f: fn() -> Result<(), String>) -> View {
    view()
        .w(px(24.0))
        .h(px(24.0))
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .transition_colors()
        .hover(|s| s.bg(tok(|t| t.card_control_hover)))
        .opacity(move || if enabled() { 1.0f32 } else { 0.35 })
        .on_press(move || {
            if enabled() {
                act(f)
            }
        })
        .child(icon(name, 20.0, tok(|t| t.card_text)))
}

pub fn media() -> impl IntoElement {
    let state = hub::subscribe::<MediaState>("media");
    let s = move || state.get().unwrap_or_default();
    let art = signal(None::<String>);
    // The art arrives with its key in the state; the bytes come from the service.
    effect(move || {
        let key = s().art_key;
        art.set(key.and_then(media::media_art));
    });
    let wp = move || collapse_width(progress());
    let hp = move || collapse_height(progress());
    let art_x = move || lerp(12.0, 8.0, wp());
    let art_size = move || lerp(40.0, 32.0, wp());
    let play_icon = move || if s().playing { "pause" } else { "play" };

    card()
        .hide_if(move || !s().visible)
        .h(move || px(lerp(92.0, 116.0, hp())))
        .child(
            // Cover art (or the app's initial on an empty tile).
            view()
                .absolute()
                .left(move || px(art_x()))
                .top(move || px(lerp(12.0, 8.0, hp())))
                .w(move || px(art_size()))
                .h(move || px(art_size()))
                .rounded(px(4.0))
                .overflow_hidden()
                .bg(tok(|t| fade(t.card_text, 0.1)))
                .child(when(
                    move || art.get().is_some(),
                    move || {
                        image(move || SharedString::from(art.get().unwrap_or_default()))
                            .w(move || px(art_size()))
                            .h(move || px(art_size()))
                            .object_fit(ResizeMode::Cover)
                    },
                )),
        )
        .child(
            view()
                .absolute()
                .left(move || px(art_x() + art_size() + 8.0))
                .top(move || px(lerp(12.0, 8.0, hp())))
                .w(px(84.0))
                .h(px(38.0))
                .opacity(move || 1.0 - ramp(wp(), 0.0, 0.4))
                .hide_if(move || wp() > 0.5)
                .child(label(move || SharedString::from(s().title)).text_size(px(13.0)).font_weight(FontWeight::MEDIUM).number_of_lines(1))
                .child(
                    label(move || {
                        let m = s();
                        SharedString::from(if m.subtitle.is_empty() { m.app } else { m.subtitle })
                    })
                    .text_size(px(12.0))
                    .text_color(tok(|t| fade(t.card_text, 0.6)))
                    .number_of_lines(1),
                ),
        )
        .child(
            // Controls: a row under the art, a column when collapsed.
            view()
                .absolute()
                .left(move || px(lerp(40.0, 12.0, wp())))
                .top(move || px(lerp(58.0, 46.0, hp())))
                .flex_row()
                .gap(px(2.0))
                .child(control("previous", move || s().can_previous, media::media_previous).hide_if(move || hp() > 0.0))
                .child(
                    view()
                        .w(px(24.0))
                        .h(px(24.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .transition_colors()
                        .hover(|s| s.bg(tok(|t| t.card_control_hover)))
                        .on_press(|| act(media::media_play_pause))
                        .child(image(move || SharedString::from(icon_path(play_icon()))).w(px(20.0)).h(px(20.0)).tint_color(tok(|t| t.card_text))),
                )
                .child(control("next", move || s().can_next, media::media_next).hide_if(move || hp() > 0.0)),
        )
}
