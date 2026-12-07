//! Profiles: the sidebar profiles, to switch between them (`[sidebar] profile`; a
//! profile is a layout: which widgets, in which stack and order, and which fold away
//! while collapsed). `[widgets.profiles] layout`:
//!
//! - "strip" (default): a tile per profile with its initials, as the Shortcuts widget
//!   draws its apps (round as the theme's controls), the one in use filled in the
//!   accent; the name in a tooltip.
//! - "list": a row per profile with its name, the one in use marked.
//!
//! Collapsed, either is a column of tiles. Click one to use it.

use crate::config::Config;
use crate::hub;
use crate::ui::*;
use nsh_core::prelude::*;

const PAD: f32 = 10.0;
const TILE: f32 = 28.0;
const GAP: f32 = 8.0;
/// Tiles on a row of the strip: 4 × 28 + 3 × 8 fills the card's 136 px inside.
const PER_ROW: usize = 4;
const ROW: f32 = 28.0;

/// "Work" → "WO", "Home office" → "HO".
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let s: String = if words.len() >= 2 { words.iter().take(2).filter_map(|w| w.chars().next()).collect() } else { name.chars().take(2).collect() };
    s.to_uppercase()
}

fn use_profile(name: String) {
    std::thread::spawn(move || {
        if let Err(e) = crate::config::use_profile(&name) {
            log::warn!("sidebar profile: {e}");
        }
    });
}

/// The strip's size: (rows, height) for `n` tiles.
fn strip_height(n: usize) -> f32 {
    let rows = n.div_ceil(PER_ROW).max(1) as f32;
    PAD * 2.0 + rows * TILE + (rows - 1.0) * GAP
}

/// A profile's name in a tooltip.
fn name_tip(name: String) -> AnyElement {
    view()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(move || px(theme().panel_radius))
        .bg(tok(|t| t.panel_fill))
        .border_1()
        .border_color(tok(|t| t.panel_outline))
        .child(label(name).text_size(px(12.0)).text_color(tok(|t| t.panel_text)))
        .into_element()
}

pub fn profiles_card() -> impl IntoElement {
    let config = hub::subscribe::<Config>("config");
    let names_memo = computed(move || {
        config.with(|c| match c {
            Some(c) => c.sidebar.profile_names(),
            None => crate::config::SidebarConfig::default().profile_names(),
        })
    });
    let active_memo = computed(move || {
        config.with(|c| c.as_ref().map(|c| c.sidebar.profile.clone()).unwrap_or_else(|| "Default".into()))
    });
    let list_memo = computed(move || {
        config.with(|c| {
            c.as_ref()
                .and_then(|c| c.widgets.get("profiles").and_then(|t| t.get("layout")).and_then(|v| v.as_str()))
                == Some("list")
        })
    });
    let names = move || names_memo.get();
    let active = move || active_memo.get();
    let list = move || list_memo.get();
    let wp = move || collapse_width(progress());
    let hp = move || collapse_height(progress());
    let folded = move || wp() > 0.6;
    let height = move || {
        let n = names_memo.with(|v| v.len());
        let expanded = if list() { 8.0 + ROW * n as f32 + 8.0 } else { strip_height(n) };
        lerp(expanded, 8.0 + n as f32 * 40.0, hp())
    };
    // Where tile `i` sits, on the strip or in the collapsed column: (x, y, size).
    let place = move |i: usize| {
        let (col, row) = ((i % PER_ROW) as f32, (i / PER_ROW) as f32);
        let (ex, ey) = (PAD + col * (TILE + GAP), PAD + row * (TILE + GAP));
        (lerp(ex, 8.0, wp()), lerp(ey, 8.0 + i as f32 * 40.0, hp()), lerp(TILE, 32.0, wp()))
    };

    let tile = move |entry: ReadSignal<(usize, String)>| {
        let (_, name) = entry.get_untracked();
        let i = move || entry.get().0;
        let n1 = name.clone();
        let on = computed(move || active() == n1);
        let to = name.clone();
        view()
            .absolute()
            .left(move || px(place(i()).0))
            .top(move || px(place(i()).1))
            .w(move || px(place(i()).2))
            .h(move || px(place(i()).2))
            .items_center()
            .justify_center()
            .rounded(move || px(place(i()).2 / 2.0 * theme().control_roundness))
            .border_1()
            .border_color(move || if on.get() { theme().accent } else { theme().card_outline })
            .bg(move || if on.get() { theme().accent } else { Rgba { a: 0.0, ..theme().accent } })
            .transition_colors()
            .hover(move |s| if on.get() { s.opacity(0.9) } else { s.bg(tok(|t| t.card_control_hover)) })
            // The strip, or the collapsed column of either layout.
            .hide_if(move || list() && !folded())
            .on_press(move || use_profile(to.clone()))
            .tooltip(name_tip(name.clone()))
            .child(
                label(initials(&name))
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || if on.get() { theme().on_accent } else { theme().card_text })
                    .pointer_events(PointerEvents::None),
            )
    };
    let row = move |name: ReadSignal<String>| {
        let name = name.get_untracked();
        let n1 = name.clone();
        let on = computed(move || active() == n1);
        let to = name.clone();
        view()
            .h(px(ROW))
            .px(px(10.0))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(move || px(theme().card_radius.min(10.0) * 0.6))
            .bg(move || if on.get() { theme().card_control_selected } else { theme().card_control })
            .hover(|s| s.bg(tok(|t| t.card_control_hover)))
            .on_press(move || use_profile(to.clone()))
            .child(view().w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(move || if on.get() { theme().accent } else { Rgba { a: 0.0, ..theme().accent } }))
            .child(label(name.clone()).text_size(px(13.0)).number_of_lines(1).flex_1().opacity(move || if on.get() { 1.0f32 } else { 0.7 }))
    };

    card()
        .h(move || px(height()))
        .child(
            view()
                .p(px(4.0))
                .pt(px(8.0))
                .hide_if(move || !list() || folded())
                .child(each(names, |n: &String| n.clone(), move |n, _| row(n))),
        )
        .child(each(move || names().into_iter().enumerate().collect::<Vec<_>>(), |(_, n): &(usize, String)| n.clone(), move |e, _| tile(e)))
}

#[cfg(test)]
mod tests {
    use super::{initials, strip_height};

    #[test]
    fn initials_of_names() {
        assert_eq!(initials("Work"), "WO");
        assert_eq!(initials("Home office"), "HO");
        assert_eq!(initials("x"), "X");
    }

    #[test]
    fn strip_wraps_after_four() {
        assert_eq!(strip_height(2), 48.0);
        assert_eq!(strip_height(4), 48.0);
        assert_eq!(strip_height(5), 84.0);
    }
}
