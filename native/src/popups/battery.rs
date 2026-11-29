//! Pond's battery/Card.qml (the Svelte port's `BatteryPanel.svelte`): level, charge
//! state, rate and time estimate, a charge bar, and the Eco / Balanced / Performance
//! switch (Windows power modes, through the power service).

use crate::hub;
use crate::services::power::{self, BatteryState};
use crate::theme::Theme;
use crate::ui::*;
use nsh_core::prelude::*;

const WIDTH: f32 = 280.0;

struct Profile {
    id: &'static str,
    name: &'static str,
    /// The status token it's drawn in (derive.ts `power-eco` etc.).
    accent: fn(&Theme) -> Rgba,
}

const PROFILES: [Profile; 3] = [
    Profile { id: "eco", name: "Eco", accent: |t| t.el.power_eco },
    Profile { id: "balanced", name: "Balanced", accent: |t| t.el.power_balanced },
    Profile { id: "performance", name: "Performance", accent: |t| t.el.power_performance },
];

fn duration(seconds: u64) -> String {
    let minutes = (seconds as f64 / 60.0).round() as u64;
    let hours = minutes / 60;
    if hours > 0 { format!("{hours}h {}m", minutes % 60) } else { format!("{minutes}m") }
}

fn ui_text(content: impl IntoReactive<SharedString>) -> Text {
    text(content)
        .font_family(move || SharedString::from(theme().font))
        .text_size(px(13.0))
        .line_height(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tok(|t| t.card_text))
}

pub fn battery() -> impl IntoElement {
    let state = hub::subscribe::<BatteryState>("battery");
    let b = move || state.get().unwrap_or_default();
    let level = move || b().percentage.round() as u32;
    // `charging` is Pond's "plugged in"; the status says whether it's actually charging.
    let charging = move || b().status == "charging";
    let plugged = move || b().charging;
    let rate = move || {
        let w = b().rate_watts.abs();
        (w >= 0.5).then(|| format!("{}W", w.round()))
    };
    let remaining = move || {
        let s = b();
        if charging() {
            s.time_to_full.map(|t| format!("{} to full", duration(t)))
        } else if !s.charging {
            s.time_to_empty.map(|t| format!("{} left", duration(t)))
        } else {
            None
        }
    };
    let hovered = signal(None::<&'static str>);
    let selected_name = move || PROFILES.iter().find(|p| Some(p.id) == b().profile.as_deref()).map(|p| p.name).unwrap_or("");

    let mut root = view()
        .w(px(WIDTH))
        .h(px(217.0))
        .child(ui_text("Battery").absolute().left(px(20.0)).top(px(18.0)).opacity(0.7))
        .child(
            // Plugged in: charging, or full and on AC.
            view()
                .absolute()
                .right(px(20.0))
                .top(px(18.0))
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .hide_if(move || !plugged())
                .child(icon("bolt", 12.0, tok(|t| t.el.battery_charging)))
                .child(ui_text(move || SharedString::from(if charging() { "Charging" } else { "Charged" })).text_color(tok(|t| t.el.battery_charging))),
        )
        .child(
            text(move || SharedString::from(format!("{}%", level())))
                .absolute()
                .left(px(20.0))
                .top(px(44.0))
                .font_family(move || SharedString::from(theme().font_display))
                .text_size(px(39.0))
                .line_height(px(39.0))
                .letter_spacing(px(-1.17))
                .tabular_nums()
                .text_color(tok(|t| t.card_text)),
        )
        .child(
            view()
                .absolute()
                .right(px(26.0))
                .top(px(51.0))
                .items_end()
                .gap(px(6.0))
                .hide_if(move || plugged() && !charging())
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(2.0))
                        .hide_if(move || rate().is_none())
                        .opacity(move || if charging() { 1.0f32 } else { 0.4 })
                        .child(icon("battery-plus", 10.0, tok(|t| t.el.battery_charging)).hide_if(move || !charging()))
                        .child(
                            ui_text(move || SharedString::from(rate().unwrap_or_default()))
                                .text_color(move || if charging() { theme().el.battery_charging } else { theme().card_text }),
                        ),
                )
                .child(ui_text(move || SharedString::from(remaining().unwrap_or_default())).opacity(0.7).hide_if(move || remaining().is_none())),
        )
        .child(
            // The charge bar; a green fade while plugged in.
            view()
                .absolute()
                .left(px(20.0))
                .top(px(96.0))
                .w(px(240.0))
                .h(px(20.0))
                .rounded(px(6.0))
                .overflow_hidden()
                .bg(tok(|t| fade(t.panel_text, 0.1)))
                .child(
                    view()
                        .h(px(20.0))
                        .rounded(px(6.0))
                        .w(move || px(240.0 * level() as f32 / 100.0))
                        .bg_linear_to_r()
                        .gradient_from(move || {
                            let t = theme();
                            if plugged() { Rgba { a: 0.0, ..t.el.battery_charging } } else { t.card_text }
                        })
                        .gradient_to(move || if plugged() { theme().el.battery_charging } else { theme().card_text }),
                ),
        )
        .child(ui_text("Power mode").absolute().left(px(20.0)).top(px(134.0)).opacity(0.7))
        .child(ui_text(move || SharedString::from(hovered.get().unwrap_or_else(selected_name))).absolute().right(px(20.0)).top(px(134.0)));

    for (i, p) in PROFILES.iter().enumerate() {
        let (id, name, accent) = (p.id, p.name, p.accent);
        let selected = move || b().profile.as_deref() == Some(id);
        root = root.child(
            view()
                .absolute()
                .left(px(20.0 + i as f32 * 82.0))
                .top(px(157.0))
                .w(px(76.0))
                .h(px(40.0))
                .rounded(px(8.0))
                .items_center()
                .justify_center()
                .bg(move || {
                    let t = theme();
                    if selected() { fade(accent(&t), 0.1) } else { fade(t.panel_text, 0.08) }
                })
                .transition_colors()
                .hover(|s| s.bg(tok(|t| fade(t.panel_text, 0.12))))
                .on_mouse_enter(move |_: &MouseEvent| hovered.set(Some(name)))
                .on_mouse_leave(move |_: &MouseEvent| {
                    if hovered.get_untracked() == Some(name) {
                        hovered.set(None)
                    }
                })
                .on_press(move || {
                    crate::ui::off_thread(async move {
                        if let Err(e) = power::power_set_profile(crate::hub::AppHandle, id.to_string()) {
                            log::warn!("power mode {id}: {e}");
                        }
                    });
                })
                .child(
                    image(move || SharedString::from(icon_path(&if selected() { format!("{id}-active") } else { id.to_string() })))
                        .w(px(20.0))
                        .h(px(20.0))
                        .tint_color(move || {
                            let t = theme();
                            if selected() { accent(&t) } else { t.panel_text }
                        })
                        .opacity(move || if selected() || hovered.get() == Some(name) { 1.0f32 } else { 0.6 }),
                ),
        );
    }
    root
}
