//! Weather, from Open-Meteo
//! (`services/weather.rs`): the place, current conditions and temperature, and the next
//! hours or days (`[widgets.weather] forecast`). Collapsed: icon and temperature.
//! Without a place, a button opens its page in Settings to set it.

use nsh_core::prelude::*;

use crate::cards::SidebarCx;
use crate::config::Config;
use crate::hub;
use crate::services::weather::{Current, WeatherState};
use crate::ui::*;

// ---------- conditions ----------

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Storm,
}

/// WMO weather codes (what Open-Meteo returns) to an icon kind.
fn kind_of(code: i64) -> Kind {
    match code {
        ..=1 => Kind::Clear,
        2 => Kind::Partly,
        3 => Kind::Cloudy,
        45 | 48 => Kind::Fog,
        51..=57 => Kind::Drizzle,
        61..=67 | 80..=82 => Kind::Rain,
        71..=77 | 85 | 86 => Kind::Snow,
        95.. => Kind::Storm,
        _ => Kind::Cloudy,
    }
}

fn describe(code: i64) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 => "Fog",
        48 => "Freezing fog",
        51 => "Light drizzle",
        53 => "Drizzle",
        55 => "Heavy drizzle",
        56 | 57 => "Freezing drizzle",
        61 => "Light rain",
        63 => "Rain",
        65 => "Heavy rain",
        66 | 67 => "Freezing rain",
        71 => "Light snow",
        73 => "Snow",
        75 => "Heavy snow",
        77 => "Snow grains",
        80 | 81 => "Showers",
        82 => "Heavy showers",
        85 | 86 => "Snow showers",
        95 => "Thunderstorm",
        96 | 99 => "Thunderstorm, hail",
        _ => "Cloudy",
    }
}

/// The weather icon: sun or moon, a cloud in `cloud` (the card's text
/// colour), and rain, snow, lightning or fog under it, as a cached `data:` SVG.
fn icon_url(code: i64, day: bool, cloud: Rgba) -> SharedString {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static CACHE: RefCell<HashMap<(u8, bool, [u8; 4]), SharedString>> = RefCell::new(HashMap::new());
    }
    const SUN: &str = "#FFD45C";
    let kind = kind_of(code);
    let key = (
        kind as u8,
        day,
        [(cloud.r * 255.0) as u8, (cloud.g * 255.0) as u8, (cloud.b * 255.0) as u8, (cloud.a * 255.0) as u8],
    );
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(url) = cache.get(&key) {
            return url.clone();
        }
        let ink = |a: f32| format!("rgba({},{},{},{})", (cloud.r * 255.0) as u8, (cloud.g * 255.0) as u8, (cloud.b * 255.0) as u8, cloud.a * a);
        let mut body = String::new();
        if matches!(kind, Kind::Clear | Kind::Partly) {
            let transform = if kind == Kind::Partly { r#" transform="translate(-3 -3) scale(0.8)""# } else { "" };
            body += &format!("<g{transform}>");
            if day {
                body += &format!(r#"<circle cx="12" cy="12" r="4.2" fill="{SUN}"/>"#);
                for a in (0..360).step_by(45) {
                    body += &format!(r#"<line x1="12" y1="3.2" x2="12" y2="5.4" stroke="{SUN}" stroke-width="1.6" stroke-linecap="round" transform="rotate({a} 12 12)"/>"#);
                }
            } else {
                body += r##"<path d="M15.5 4.5a7.5 7.5 0 1 0 4 12.6A6 6 0 0 1 15.5 4.5z" fill="#E6E9F5"/>"##;
            }
            body += "</g>";
        }
        if kind != Kind::Clear {
            let transform = if kind == Kind::Partly { r#" transform="translate(2 1)""# } else { "" };
            let opacity = if matches!(kind, Kind::Cloudy | Kind::Fog) { 0.9 } else { 0.8 };
            body += &format!(r#"<path d="M7 18h10.5a3.5 3.5 0 0 0 .4-7 5 5 0 0 0-9.6-1.2A4 4 0 0 0 7 18z"{transform} fill="{}"/>"#, ink(opacity));
        }
        match kind {
            Kind::Rain | Kind::Drizzle => {
                let xs: &[i32] = if kind == Kind::Rain { &[8, 12, 16] } else { &[9, 15] };
                for x in xs {
                    body += &format!(r##"<line x1="{x}" y1="19.5" x2="{}" y2="22" stroke="#7CC4FF" stroke-width="1.6" stroke-linecap="round"/>"##, x - 1);
                }
            }
            Kind::Snow => {
                for x in [8, 12, 16] {
                    body += &format!(r##"<circle cx="{x}" cy="21" r="1.1" fill="#F2F6FF"/>"##);
                }
            }
            Kind::Storm => body += &format!(r#"<path d="M12.5 17.5 10 21h2.5l-1.5 2.8 4-4.3h-2.6l1.6-2z" fill="{SUN}"/>"#),
            Kind::Fog => {
                for y in ["20", "22.5"] {
                    body += &format!(r#"<line x1="6" y1="{y}" x2="18" y2="{y}" stroke="{}" stroke-width="1.4" stroke-linecap="round"/>"#, ink(0.6));
                }
            }
            _ => {}
        }
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" overflow="visible">{body}</svg>"#);
        use base64::Engine;
        let url = SharedString::from(format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg)));
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(key, url.clone());
        url
    })
}

fn weather_icon(code: impl Fn() -> i64 + 'static, day: impl Fn() -> bool + 'static, size: f32) -> nsh_core::element::Image {
    image(move || icon_url(code(), day(), with_theme(|t| t.card_text))).w(px(size)).h(px(size)).flex_shrink(0.0)
}

fn deg(t: f64) -> String {
    format!("{}°", t.round())
}

#[derive(Clone, PartialEq)]
struct Column {
    key: String,
    label: String,
    code: i64,
    day: bool,
    temp: String,
}

/// The localized short weekday of "YYYY-MM-DD" ("Mon", "ma").
fn weekday(date: &str) -> String {
    let mut parts = date.split('-').map(|p| p.parse::<u32>().ok());
    match (parts.next().flatten(), parts.next().flatten(), parts.next().flatten()) {
        (Some(y), Some(m), Some(d)) => crate::win::capitalize(crate::win::Date { year: y as i32, month: m, day: d }.format("ddd").trim_end_matches('.')),
        _ => date.to_string(),
    }
}

pub fn weather_card(cx: SidebarCx) -> impl IntoElement {
    let state = hub::subscribe::<WeatherState>("weather");
    let config = hub::subscribe::<Config>("config");
    let place_setting = move || {
        config.with(|c| {
            c.as_ref()
                .and_then(|c| c.widgets.get("weather").and_then(|w| w.get("place")).and_then(|v| v.as_str()).map(str::to_string))
                .unwrap_or_default()
        })
    };
    let forecast = computed(move || {
        config.with(|c| {
            c.as_ref()
                .and_then(|c| c.widgets.get("weather").and_then(|w| w.get("forecast")).and_then(|v| v.as_str()).map(str::to_string))
                .unwrap_or_else(|| "hours".into())
        })
    });
    let w = move || state.get();
    let status = move || state.with(|w| w.as_ref().map(|w| w.status.clone()).unwrap_or_default());
    let current = move || state.with(|w| w.as_ref().and_then(|w| w.current.clone()));
    let ok = computed(move || state.with(|w| w.as_ref().is_some_and(|w| w.status == "ok" && w.current.is_some())));
    let ok = move || ok.get();
    let c = move || current().unwrap_or_default();

    let columns_memo = computed(move || -> Vec<Column> {
        let mode = forecast.get();
        state.with(|w| {
            let Some(w) = w else { return Vec::new() };
            match mode.as_str() {
                "none" => Vec::new(),
                "days" => w
                    .days
                    .iter()
                    .skip(1)
                    .take(4)
                    .map(|d| Column { key: d.date.clone(), label: weekday(&d.date), code: d.code, day: true, temp: format!("{}/{}", d.max.round(), d.min.round()) })
                    .collect(),
                _ => w.hours.iter().take(4).map(|h| Column { key: h.time.clone(), label: h.time.clone(), code: h.code, day: h.day, temp: deg(h.temp) }).collect(),
            }
        })
    });
    let columns = move || columns_memo.get();

    let collapsed = computed(move || progress() >= 0.56);
    let collapsed = move || collapsed.get();
    let detail = move || 1.0 - ramp(progress(), 0.0, 0.3);
    let height = move || {
        let has_cols = columns_memo.with(|c| !c.is_empty());
        // 1px border top/bottom + 10px padding top/bottom + 70px header (place 14 + 4 + now 36 + 2 + cond 14) = 92;
        // forecast adds 8px mt + 1px divider + 8px pt + 52px columns (12 + 3 + 20 + 3 + 14) = +70.
        let expanded = if ok() { 92.0 + if has_cols { 70.0 } else { 0.0 } } else { 48.0 };
        lerp(expanded, if ok() { 60.0 } else { 48.0 }, collapse_height(progress()))
    };
    let needs_place = move || matches!(status().as_str(), "" | "no-place" | "not-found");
    let text = tok(|t| t.card_text);

    card()
        .h(move || px(height()))
        // No weather yet: one line, a button to Settings while the place needs setting.
        .child(
            view()
                .absolute()
                .inset(px(4.0))
                .pl(px(11.0))
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .rounded(px(12.0))
                .hover(move |s| s.bg(move || fade(theme().card_text, if needs_place() { 0.05 } else { 0.0 })))
                .hide_if(ok)
                .on_press(move || {
                    if needs_place() {
                        crate::settings::open_widget_page(cx, "weather");
                    }
                })
                .child(weather_icon(|| 3, || true, 18.0))
                .child(
                    label(move || {
                        SharedString::from(match status().as_str() {
                            "no-place" => "Set your place".to_string(),
                            "not-found" => format!("No place \"{}\"", place_setting()),
                            "error" => "Weather unavailable".to_string(),
                            _ => "Loading weather…".to_string(),
                        })
                    })
                    .number_of_lines(1)
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(text)
                    .opacity(detail),
                ),
        )
        // Collapsed: icon and temperature.
        .child(
            view()
                .absolute()
                .inset_0()
                .items_center()
                .justify_center()
                .gap(px(2.0))
                .hide_if(move || !ok() || !collapsed())
                .child(weather_icon(move || c().code, move || c().day, 24.0))
                .child(label(move || SharedString::from(deg(c().temp))).text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(tok(|t| t.card_text))),
        )
        // Expanded: place, now, condition, the forecast.
        .child(
            view()
                .absolute()
                .inset_0()
                .p(px(10.0))
                .hide_if(move || !ok() || collapsed())
                .child(
                    label(move || SharedString::from(w().map(|w| w.place).unwrap_or_default()))
                        .number_of_lines(1)
                        .text_size(px(11.0))
                        .line_height(px(14.0))
                        .text_color(tok(|t| t.card_text))
                        .opacity(move || 0.55 * detail()),
                )
                .child(
                    view()
                        .mt(px(4.0))
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(weather_icon(move || c().code, move || c().day, 34.0))
                        .child(
                            label(move || SharedString::from(deg(c().temp)))
                                .font_family(move || SharedString::from(theme().font_clock))
                                .text_size(px(32.0))
                                .line_height(px(36.0))
                                .letter_spacing(px(-0.5))
                                .text_color(tok(|t| t.card_text)),
                        ),
                )
                .child(
                    label(move || {
                        let c: Current = c();
                        SharedString::from(format!("{} · feels {}", describe(c.code), deg(c.feels)))
                    })
                    .mt(px(2.0))
                    .number_of_lines(1)
                    .text_size(px(11.0))
                    .line_height(px(14.0))
                    .text_color(tok(|t| t.card_text))
                    .opacity(move || 0.75 * detail()),
                )
                .child(
                    view()
                        .mt(px(8.0))
                        // Into the side padding: four columns of temperatures like "13/10" need the room.
                        .ml(px(-4.0))
                        .mr(px(-4.0))
                        .pt(px(8.0))
                        .border_t(px(1.0))
                        .border_color(tok(|t| t.el.divider))
                        .flex_row()
                        .opacity(detail)
                        .hide_if(move || columns().is_empty())
                        .child(each(columns, |col: &Column| col.key.clone(), |col, _| {
                            let col = move || col.get();
                            view()
                                .flex_1()
                                .items_center()
                                .gap(px(3.0))
                                .child(label(move || SharedString::from(col().label)).number_of_lines(1).text_size(px(10.0)).line_height(px(12.0)).text_color(tok(|t| t.card_text)).opacity(0.55))
                                .child(weather_icon(move || col().code, move || col().day, 20.0))
                                .child(label(move || SharedString::from(col().temp)).w(px(44.0)).text_center().text_size(px(11.0)).line_height(px(14.0)).font_weight(FontWeight::MEDIUM).tabular_nums().text_color(tok(|t| t.card_text)))
                        })),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_wmo_codes() {
        assert!(kind_of(0) == Kind::Clear && kind_of(2) == Kind::Partly && kind_of(48) == Kind::Fog);
        assert!(kind_of(81) == Kind::Rain && kind_of(86) == Kind::Snow && kind_of(99) == Kind::Storm);
        assert_eq!(describe(96), "Thunderstorm, hail");
        assert_eq!(deg(-0.4), "-0°");
    }
}
