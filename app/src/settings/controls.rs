//! The settings pages' controls (accordions, fields, choices and numbers): Pond's
//! 50 px rows that expand, navigate or carry a control.

use nsh_core::element::input;
use nsh_core::prelude::*;

use crate::ui::*;

/// Text in the panel's font and colour.
pub fn ui(content: impl IntoReactive<SharedString>, size: f32) -> Text {
    text(content).font_family(move || SharedString::from(theme().font)).text_size(px(size)).text_color(tok(|t| t.text))
}

fn row_radius() -> f32 {
    theme().panel_radius * 1.5
}

/// A row with a title, a summary and a chevron, that runs `on_press` (navigation rows
/// point right; expandable ones turn as they open).
pub fn nav_row(title: impl Into<SharedString>, summary: impl IntoReactive<SharedString>, navigation: bool, expanded: impl Fn() -> bool + 'static, on_press: impl Fn() + 'static) -> View {
    let title: SharedString = title.into();
    view()
        .role(AccessibilityRole::Button).label(title.clone()).focusable(true)
        .focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
        .h(px(50.0))
        .px(px(20.0))
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .on_press(on_press)
        .child(ui(title, 15.0).flex_1().opacity(0.7))
        .child(ui(summary, 15.0).number_of_lines(1).opacity(0.7))
        .child(icon("accordion-chevron", 16.0, tok(|t| t.text)).rotate(move || nsh_core::geometry::deg(if navigation { -90.0 } else if expanded() { 180.0 } else { 0.0 })))
}

/// A row with a title and a control on the right (a toggle row).
pub fn control_row(title: impl Into<SharedString>, summary: impl IntoReactive<SharedString>, control: impl IntoElement) -> View {
    let title: SharedString = title.into();
    view()
        .h(px(50.0))
        .px(px(20.0))
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(ui(title, 15.0).flex_1().opacity(0.7))
        .child(ui(summary, 15.0).number_of_lines(1).opacity(0.7))
        .child(control)
}

/// Pond's Accordion: the row on its own background, rounder while open; `content`
/// shows under the header while `expanded`.
pub fn accordion(header: View, expanded: impl Fn() -> bool + Copy + 'static, content: Option<AnyElement>) -> View {
    let mut v = view()
        .rounded(move || px(if expanded() { theme().panel_radius * 2.0 } else { row_radius() }))
        .overflow_hidden()
        .bg(tok(|t| fade(t.panel_text, 0.06)))
        .transition_colors()
        .child(header.hover(|s| s.bg(tok(|t| t.panel_row_hover))));
    if let Some(content) = content {
        v = v.child(view().px(px(20.0)).pb(px(20.0)).hide_if(move || !expanded()).child(content));
    }
    v
}

/// A row: `accordion` without content.
pub fn row(header: View) -> View {
    accordion(header, || false, None)
}

/// A section heading between groups of rows.
pub fn heading(title: &'static str) -> Text {
    ui(title, 13.0).font_weight(FontWeight::MEDIUM).opacity(0.5).mt(px(14.0)).mb(px(2.0)).px(px(4.0))
}

/// A segmented choice (the widget settings' `choice`).
/// One of a few options, as a row of segments (Pond's). nsh-base's `ToggleGroup` and
/// `Toggle` give it the keyboard (one Tab stop, the arrow keys between the options,
/// Space or Return to pick) and its role for screen readers; the look is Vijver's.
pub fn choice(options: Vec<(String, String)>, current: impl Fn() -> String + 'static, on_pick: impl Fn(String) + Clone + 'static) -> View {
    use nsh_base::{toggle, toggle_group};
    let current = std::rc::Rc::new(current);
    let mut row = view().flex_row().gap(px(4.0)).p(px(3.0)).rounded(px(10.0)).bg(tok(|t| fade(t.panel_text, 0.08)));
    for (value, label) in options {
        let pick = on_pick.clone();
        let value2 = value.clone();
        let current = current.clone();
        let on = std::rc::Rc::new(move || current() == value2);
        let (on1, on2) = (on.clone(), on.clone());
        row = row.child(
            toggle()
                .pressed(move || on())
                // Picking the option that's on asks to turn it off: it stays.
                .on_change(move |pressed: &bool| {
                    if *pressed {
                        pick(value.clone());
                    }
                })
                .px(px(12.0))
                .h(px(28.0))
                .justify_center()
                .rounded(px(8.0))
                .bg(move || if on1() { theme().accent } else { Rgba { a: 0.0, ..theme().accent } })
                .hover(move |s| s.opacity(0.9))
                .child(ui(label, 13.0).font_weight(FontWeight::MEDIUM).text_color(move || if on2() { theme().on_accent } else { theme().text })),
        );
    }
    view().child(toggle_group().axis(Some(nsh_core::geometry::Axis::Horizontal)).child(row))
}

/// A number with − and + (the widget settings' `number`); `zero` names 0 ("Never").
pub fn stepper(value: impl Fn() -> f64 + 'static, min: f64, max: f64, step: f64, unit: Option<String>, zero: Option<String>, on_set: impl Fn(f64) + 'static) -> View {
    let value = std::rc::Rc::new(value);
    let on_set = std::rc::Rc::new(on_set);
    let shown_value = value.clone();
    let button = move |glyph: &'static str, delta: f64| {
        let (value, value2, on_set) = (value.clone(), value.clone(), on_set.clone());
        let available = move || (min - 1e-9..=max + 1e-9).contains(&(value() + delta));
        view()
            .role(AccessibilityRole::Button).label(if delta < 0.0 { "Decrease" } else { "Increase" })
            .focusable(available.clone()).disabled({ let available = available.clone(); move || !available() })
            .focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
            .w(px(28.0))
            .h(px(28.0))
            .rounded(px(14.0))
            .items_center()
            .justify_center()
            .bg(tok(|t| fade(t.panel_text, 0.08)))
            .hover(|s| s.bg(tok(|t| fade(t.panel_text, 0.14))))
            .opacity(move || if available() { 1.0f32 } else { 0.35 })
            .on_press(move || {
                let next = (value2() + delta).clamp(min, max);
                if (next - value2()).abs() > 1e-9 {
                    on_set(next)
                }
            })
            .child(ui(glyph, 16.0).font_weight(FontWeight::MEDIUM))
    };
    view()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(button("−", -step))
        .child(
            ui(
                move || {
                    let v = shown_value();
                    SharedString::from(match (&zero, v == 0.0) {
                        (Some(z), true) => z.clone(),
                        _ => {
                            let n = if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v}") };
                            match &unit {
                                Some(u) => format!("{n} {u}"),
                                None => n,
                            }
                        }
                    })
                },
                14.0,
            )
            .min_w(px(64.0))
            .text_center()
            .tabular_nums(),
        )
        .child(button("+", step))
}

/// A text field that applies on Enter (Pond's Field): `value` fills it.
pub fn field(value: impl Fn() -> String + 'static, placeholder: impl Into<String>, on_enter: impl Fn(String) + 'static) -> View {
    let placeholder = placeholder.into();
    view().w_full().h(px(44.0)).rounded(move || px(row_radius())).bg(tok(|t| fade(t.panel_text, 0.08))).child(
        input()
            .absolute()
            .inset_0()
            .px(px(14.0))
            .default_value(value())
            .label(placeholder.clone())
            .placeholder(placeholder)
            .placeholder_color(move || Hsla::from(fade(theme().text, 0.4)))
            .caret_color(move || Hsla::from(theme().accent))
            .font_family(move || SharedString::from(theme().font))
            .text_size(px(13.0))
            .text_color(tok(|t| t.text))
            .on_submit(move |s: &str| on_enter(s.to_string())),
    )
}

/// A pill button (Pond's actions in pages).
pub fn pill(label: impl IntoReactive<SharedString>, primary: bool, on_press: impl Fn() + 'static) -> View {
    view()
        .role(AccessibilityRole::Button).focusable(true)
        .focus_visible(|s| s.border_2().border_color(tok(|t| t.panel_text)))
        .h(px(36.0))
        .px(px(16.0))
        .justify_center()
        .rounded(px(100.0))
        .bg(move || if primary { theme().accent } else { fade(theme().panel_text, 0.08) })
        .hover(move |s| s.opacity(0.9))
        .on_press(on_press)
        .child(ui(label, 13.0).font_weight(FontWeight::MEDIUM).text_color(move || if primary { theme().on_accent } else { theme().text }))
}

/// A round button with an icon, as tall as a [`pill`], named by a tooltip. Faint and
/// inert while `enabled` says no, so it keeps its place instead of coming and going.
pub fn icon_pill(name: &'static str, tip_text: &'static str, enabled: impl Fn() -> bool + Copy + 'static, on_press: impl Fn() + 'static) -> View {
    view()
        .role(AccessibilityRole::Button).label(tip_text)
        .focusable(enabled).disabled(move || !enabled())
        .focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
        .w(px(36.0))
        .h(px(36.0))
        .items_center()
        .justify_center()
        .rounded(px(100.0))
        .bg(tok(|t| fade(t.panel_text, 0.08)))
        .opacity(move || if enabled() { 1.0f32 } else { 0.4 })
        .hover(move |s| s.opacity(0.9))
        .on_press(move || {
            if enabled() {
                on_press()
            }
        })
        .tooltip(tip(tip_text))
        .child(icon(name, 18.0, tok(|t| t.text)))
}

/// A small text button without a fill until hovered, for the actions next to the main
/// ones; `danger` colours it as a status warning that it destroys something.
pub fn quiet_button(label: impl IntoReactive<SharedString>, danger: bool, on_press: impl Fn() + 'static) -> View {
    view()
        .role(AccessibilityRole::Button).focusable(true)
        .focus_visible(|s| s.border_2().border_color(tok(|t| t.accent)))
        .h(px(28.0))
        .px(px(8.0))
        .justify_center()
        .rounded(px(8.0))
        .hover(|s| s.bg(tok(|t| fade(t.panel_text, 0.08))))
        .on_press(on_press)
        .child(ui(label, 12.0).font_weight(FontWeight::MEDIUM).text_color(move || if danger { theme().status_danger } else { theme().text }).opacity(if danger { 1.0f32 } else { 0.75 }))
}

/// A tooltip: one line on the panel's fill.
pub fn tip(text: &'static str) -> AnyElement {
    view()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(move || px(theme().panel_radius))
        .bg(tok(|t| t.panel_fill))
        .border_1()
        .border_color(tok(|t| t.panel_outline))
        .child(ui(text, 12.0).text_color(tok(|t| t.panel_text)))
        .into_element()
}
