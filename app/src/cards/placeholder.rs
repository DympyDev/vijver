//! Cards for a widget that can't show: its name and what's wrong, so the stack keeps
//! its shape and it's obvious what's missing; and the card that offers one of Vijver's
//! own widgets.

use crate::ui::*;
use nsh_core::prelude::*;

/// A widget that can't run: its name, and why ("Not installed", "Compile error").
pub fn problem(title: String, note: &'static str) -> impl IntoElement {
    let short: String = title.chars().take(2).collect();
    let folded = move || collapse_width(progress()) > 0.6;
    card()
        .h(move || px(lerp(52.0, 32.0, collapse_height(progress()))))
        .justify_center()
        .gap(px(2.0))
        .px(move || px(lerp(14.0, 0.0, collapse_width(progress()))))
        .child(
            label(move || SharedString::from(if folded() { short.clone() } else { title.clone() }))
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tok(|t| fade(t.card_text, 0.7)))
                .number_of_lines(1)
                .text_center(),
        )
        .child(
            label(note)
                .text_size(px(11.0))
                .text_color(tok(|t| fade(t.card_text, 0.45)))
                .number_of_lines(1)
                .text_center()
                .hide_if(folded),
        )
}

/// One of Vijver's own widgets that used to be built in (services/first_party.rs) and
/// isn't installed: what it is now, and Install, which fetches it and opens Settings →
/// Sidebar to ask before it goes in.
pub fn first_party(title: String, id: &'static str) -> impl IntoElement {
    let short: String = title.chars().take(2).collect();
    let folded = move || collapse_width(progress()) > 0.6;
    let asked = signal(false);
    card()
        .h(move || px(lerp(52.0, 32.0, collapse_height(progress()))))
        .justify_center()
        .gap(px(2.0))
        .px(move || px(lerp(14.0, 0.0, collapse_width(progress()))))
        .on_press(move || {
            asked.set(true);
            set_timeout(std::time::Duration::from_secs(6), move || asked.set(false));
            std::thread::spawn(move || crate::services::first_party::install(id));
            crate::ipc::open_settings("sidebar");
        })
        .child(
            label(move || SharedString::from(if folded() { short.clone() } else { title.clone() }))
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tok(|t| fade(t.card_text, 0.7)))
                .number_of_lines(1)
                .text_center(),
        )
        .child(
            label(move || SharedString::from(if asked.get() { "Getting it…" } else { "Now separate · Install" }))
                .text_size(px(11.0))
                .text_color(tok(|t| t.accent))
                .number_of_lines(1)
                .hide_if(folded),
        )
}
