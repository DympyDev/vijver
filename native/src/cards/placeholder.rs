//! A card the native experiment doesn't have yet: its name, so the stack keeps
//! its shape and it's obvious what's missing.

use crate::ui::*;
use nsh_core::prelude::*;

pub fn placeholder(name: String) -> impl IntoElement {
    let short: String = name.chars().take(2).collect();
    card()
        .h(move || px(lerp(36.0, 32.0, collapse_height(progress()))))
        .justify_center()
        .px(move || px(lerp(12.0, 0.0, collapse_width(progress()))))
        .child(
            label(move || {
                if collapse_width(progress()) > 0.6 {
                    SharedString::from(short.clone())
                } else {
                    SharedString::from(format!("{name} · not ported"))
                }
            })
            .text_size(px(12.0))
            .text_color(tok(|t| fade(t.card_text, 0.45)))
            .number_of_lines(1)
            .text_center(),
        )
}
