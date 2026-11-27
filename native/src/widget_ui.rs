//! `vijver/ui`: Vijver's own components for third-party widgets, written in Rust and
//! imported from TSX (`import { StepButton } from "vijver/ui"`) with generated types.
//! They run in each widget's engine and read Vijver's tokens through NSH's theme
//! (`widgets.rs` hands every widget the current theme as overrides), so a widget
//! made of them looks like the built-in cards under every theme.

use nsh_base::theme;
use nsh_core::prelude::*;


fn token(name: &'static str) -> impl Fn() -> AdaptiveColor + 'static {
    move || theme().color(name).unwrap_or(AdaptiveColor::TRANSPARENT)
}

/// Props of [`StepButton`].
#[derive(Clone, PartialEq, Props)]
pub struct StepButtonProps {
    /// The character it shows (`+`, `−`, `↺`).
    pub glyph: Prop<SharedString>,
    /// Drawn as the card's selected control (the primary action).
    #[prop(default = false)]
    pub selected: Prop<bool>,
}

/// What [`StepButton`] reports.
#[derive(Event)]
pub enum StepButtonEvent {
    /// It was pressed.
    Press,
}

/// A round card control, as the sidebar's own: 28 px, rounded by the theme's
/// `control-roundness`, hover and selected fills from the card tokens.
#[component]
pub fn StepButton(props: StepButtonProps, cx: Scope<StepButtonEvent>) -> impl IntoElement {
    let selected = props.selected.clone();
    view()
        .w(px(28.0))
        .h(px(28.0))
        .items_center()
        .justify_center()
        .rounded(move || px(14.0 * theme().number("control-roundness").unwrap_or(1.0)))
        .bg(move || if selected.get() { token("card-control-selected")() } else { token("card-control")() })
        .transition_colors()
        .hover(|s| s.bg(token("card-control-hover")))
        .on_press(move || cx.emit(StepButtonEvent::Press))
        .child(
            text(move || props.glyph.get())
                .text_size(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(token("card-text")),
        )
}

/// Props of [`Meter`].
#[derive(Clone, PartialEq, Props)]
pub struct MeterProps {
    /// 0 to 1.
    pub value: Prop<f32>,
    /// A status token for the fill: `good`, `warning`, `caution`, `danger`, `special`;
    /// the accent otherwise.
    #[prop(default = SharedString::from(""))]
    pub status: Prop<SharedString>,
}

/// A 4 px level bar in the theme's colours (battery, quota, progress).
#[component]
pub fn Meter(props: MeterProps) -> impl IntoElement {
    let status = props.status.clone();
    view()
        .h(px(4.0))
        .rounded(px(2.0))
        .overflow_hidden()
        .bg(move || theme().color("card-text").map(|c| c.opacity(0.15)).unwrap_or(AdaptiveColor::TRANSPARENT))
        .child(
            view()
                .h(px(4.0))
                .w(move || DefiniteLength::Fraction(nsh_core::geometry::Percentage(props.value.get().clamp(0.0, 1.0))))
                .bg(move || {
                    let s = status.get();
                    let name = match s.as_ref() {
                        "good" => "status-good",
                        "warning" => "status-warning",
                        "caution" => "status-caution",
                        "danger" => "status-danger",
                        "special" => "status-special",
                        _ => "accent",
                    };
                    theme().color(name).unwrap_or(AdaptiveColor::TRANSPARENT)
                }),
        )
}
