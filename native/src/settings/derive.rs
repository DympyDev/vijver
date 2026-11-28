//! Theme tokens, format 2 (docs/themes.md; `src/lib/theme/derive.ts`, which this
//! ports for the theme editor).
//!
//! A theme sets a small set of *semantic* tokens (base colours, cards, panels, the
//! overlay, controls, status). Every per-element token the Tauri app's components use is
//! *derived* from those, unless the theme sets it itself (the editor's Advanced
//! section). The native shell reads only the semantic ones; the derived ones are here
//! so the editor shows what they inherit and saves overrides the Tauri app honours.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::theme::Tokens;

// ---------- colour helpers (0-255 channels, as derive.ts has them) ----------

#[derive(Clone, Copy)]
pub struct C {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

const BLACK: C = C { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
const WHITE: C = C { r: 255.0, g: 255.0, b: 255.0, a: 1.0 };

/// A token's value as text (numbers as written).
pub fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

pub fn parse(v: &str) -> Option<C> {
    let c = crate::theme::parse_color(v)?;
    Some(C { r: c.r as f64 * 255.0, g: c.g as f64 * 255.0, b: c.b as f64 * 255.0, a: (c.a as f64 * 1000.0).round() / 1000.0 })
}

fn color(v: Option<&Value>, fallback: C) -> C {
    parse(&text(v)).unwrap_or(fallback)
}

/// `#RRGGBB` when opaque, else `rgba(r, g, b, a)` (derive.ts `formatColor`).
pub fn format(c: C) -> String {
    let a = (c.a * 1000.0).round() / 1000.0;
    let ch = |n: f64| n.clamp(0.0, 255.0).round() as u8;
    if a >= 1.0 {
        format!("#{:02X}{:02X}{:02X}", ch(c.r), ch(c.g), ch(c.b))
    } else {
        format!("rgba({}, {}, {}, {})", ch(c.r), ch(c.g), ch(c.b), a)
    }
}

fn s(v: String) -> Value {
    Value::String(v)
}

/// The colour at opacity `a`.
fn alpha(v: Option<&Value>, a: f64) -> Value {
    s(format(C { a, ..color(v, WHITE) }))
}

/// Opaque mix: `t` of `v` over `base`.
fn mix(v: Option<&Value>, base: C, t: f64) -> Value {
    let c = color(v, WHITE);
    s(format(C { r: base.r + (c.r - base.r) * t, g: base.g + (c.g - base.g) * t, b: base.b + (c.b - base.b) * t, a: 1.0 }))
}

/// Relative luminance (WCAG); alpha ignored.
fn luminance(v: Option<&Value>) -> f64 {
    let c = color(v, BLACK);
    let lin = |n: f64| {
        let s = n / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

fn is_light(v: Option<&Value>) -> bool {
    luminance(v) > 0.4
}

/// What shades are mixed towards on a surface: black on dark ones, white on light ones.
fn ground(surface: Option<&Value>) -> C {
    if is_light(surface) { WHITE } else { BLACK }
}

/// A deep shade of a bright colour, a pale one of a dark colour.
fn deep(v: Option<&Value>) -> Value {
    if luminance(v) > 0.3 { mix(v, BLACK, 0.3) } else { mix(v, WHITE, 0.22) }
}

// ---------- the semantic tokens ----------

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Color,
    Gradient,
    Number { min: f64, max: f64, step: f64 },
    Choice(&'static [(&'static str, &'static str)]),
    Font,
}

#[derive(Clone, Copy)]
pub struct Meta {
    pub token: &'static str,
    pub label: &'static str,
    pub kind: Kind,
}

pub struct Group {
    pub name: &'static str,
    pub note: &'static str,
    pub tokens: &'static [Meta],
}

const fn color_token(token: &'static str, label: &'static str) -> Meta {
    Meta { token, label, kind: Kind::Color }
}

const fn number(token: &'static str, label: &'static str, min: f64, max: f64, step: f64) -> Meta {
    Meta { token, label, kind: Kind::Number { min, max, step } }
}

pub const SEMANTIC: &[Group] = &[
    Group {
        name: "Base",
        note: "Text and accent used everywhere. A colour set to \"windows\" follows the Windows accent colour (in the shade Windows uses on light or dark surfaces); Text on accent set to \"auto\" picks black or white.",
        tokens: &[color_token("text", "Text"), color_token("accent", "Accent"), color_token("on-accent", "Text on accent"), color_token("outline", "Outline")],
    },
    Group {
        name: "Type",
        note: "Typefaces: any installed font or one Vijver bundles. A face that isn't installed falls back to Segoe UI.",
        tokens: &[
            Meta { token: "font", label: "Text", kind: Kind::Font },
            Meta { token: "font-display", label: "Headings", kind: Kind::Font },
            Meta { token: "font-clock", label: "Clock", kind: Kind::Font },
        ],
    },
    Group {
        name: "Cards",
        note: "Everything in the sidebar: clock, minimap, media, notifications, controls. On glass themes the fill's opacity is the cards' transparency; the blurred wallpaper can go behind them instead of the windows.",
        tokens: &[
            color_token("card-fill", "Fill"),
            color_token("card-hover-fill", "Hover fill"),
            color_token("card-outline", "Outline"),
            color_token("card-text", "Text"),
            color_token("card-control", "Button"),
            color_token("card-control-hover", "Button hover"),
            color_token("card-control-selected", "Button selected"),
            number("card-radius", "Corner radius", 0.0, 28.0, 1.0),
            number("card-sheen", "Glass sheen", 0.0, 1.0, 0.05),
            Meta { token: "card-backdrop", label: "Behind glass", kind: Kind::Choice(&[("none", "Windows"), ("wallpaper", "Wallpaper")]) },
            number("card-blur", "Wallpaper blur", 0.0, 60.0, 1.0),
            number("card-saturation", "Wallpaper saturation", 0.0, 2.0, 0.05),
        ],
    },
    Group {
        name: "Panels",
        note: "Popups (calendar, battery, Wi-Fi, sound, Bluetooth, notifications), the launcher, toasts and settings pages.",
        tokens: &[
            color_token("panel-fill", "Fill"),
            Meta { token: "panel-gradient", label: "Gradient (replaces fill)", kind: Kind::Gradient },
            color_token("panel-outline", "Outline"),
            color_token("panel-text", "Text"),
            color_token("panel-row", "Row"),
            color_token("panel-row-hover", "Row hover"),
            color_token("panel-control", "Button"),
            number("panel-radius", "Corner radius", 0.0, 16.0, 1.0),
        ],
    },
    Group { name: "Overlay", note: "The settings overlay.", tokens: &[number("overlay-dim", "Dim", 0.0, 1.0, 0.01)] },
    Group {
        name: "Controls",
        note: "Sliders, toggles, buttons and minimap icons.",
        tokens: &[color_token("control-fill", "Fill"), color_token("control-track", "Track"), number("control-roundness", "Roundness", 0.0, 1.0, 0.05)],
    },
    Group {
        name: "Status",
        note: "States and modes: battery, power modes, session buttons, toggles, widget states and the update badge. On a light theme, use deeper shades so they read on light cards.",
        tokens: &[
            color_token("status-good", "Good (charging, running, on, Eco)"),
            color_token("status-warning", "Warning (waiting, paused, Performance)"),
            color_token("status-caution", "Caution (battery low)"),
            color_token("status-danger", "Danger (errors, battery critical, off)"),
            color_token("status-special", "Special (Balanced, Sleep)"),
        ],
    },
];

pub fn semantic_tokens() -> BTreeSet<&'static str> {
    SEMANTIC.iter().flat_map(|g| g.tokens.iter().map(|m| m.token)).collect()
}

// ---------- derived (per-element) tokens ----------

type Rule = fn(&Tokens) -> Value;

fn g<'a>(t: &'a Tokens, k: &str) -> Option<&'a Value> {
    t.get(k)
}

fn same(t: &Tokens, k: &str) -> Value {
    t.get(k).cloned().unwrap_or(Value::Null)
}

fn off_knob(t: &Tokens) -> Value {
    if is_light(g(t, "panel-fill")) { same(t, "status-danger") } else { mix(g(t, "status-danger"), WHITE, 0.65) }
}

fn black_or_white(light: bool) -> Value {
    s(if light { "#000000" } else { "#FFFFFF" }.into())
}

/// Per-element tokens by area, each derived from the semantic ones (the Advanced section's order).
pub const DERIVED: &[(&str, &[(&str, Rule)])] = &[
    (
        "Base",
        &[
            ("selection", |t| same(t, "accent")),
            ("border", |t| mix(g(t, "panel-text"), ground(g(t, "panel-fill")), 0.24)),
            ("surface", |t| mix(g(t, "panel-text"), ground(g(t, "panel-fill")), 0.11)),
            ("error-text", |t| same(t, "accent")),
            ("row-hover", |t| alpha(g(t, "panel-text"), 0.06)),
            ("select-fill", |t| alpha(g(t, "panel-text"), 0.12)),
            ("control-hover", |t| same(t, "panel-row-hover")),
            ("field-focus", |t| alpha(g(t, "panel-text"), 0.08)),
            ("accordion-row", |t| same(t, "panel-row")),
        ],
    ),
    (
        "Sidebar",
        &[
            ("sidebar-background", |t| same(t, "card-fill")),
            ("sidebar-card-fill", |t| same(t, "card-fill")),
            ("sidebar-card-hover-fill", |t| same(t, "card-hover-fill")),
            ("sidebar-card-outline", |t| same(t, "card-outline")),
            ("sidebar-foreground", |t| same(t, "card-text")),
            ("sidebar-border", |t| mix(g(t, "card-text"), ground(g(t, "card-fill")), 0.19)),
            ("sidebar-divider", |t| alpha(g(t, "card-text"), 0.1)),
            ("sidebar-inner-outline", |t| alpha(g(t, "card-text"), 0.2)),
            ("sidebar-slider-track", |t| alpha(g(t, "card-text"), 0.2)),
            ("sidebar-button-rest", |t| same(t, "card-control")),
            ("sidebar-button-hover", |t| same(t, "card-control-hover")),
            ("sidebar-button-selected", |t| same(t, "card-control-selected")),
            ("clock-chip-border", |t| alpha(g(t, "card-text"), 0.2)),
            ("install-hover", |t| alpha(g(t, "card-text"), 0.05)),
            ("feedback-dot-off", |t| alpha(g(t, "card-text"), 0.2)),
            ("inline-fill", |t| alpha(g(t, "card-text"), 0.1)),
            ("inline-hover-fill", |t| alpha(g(t, "card-text"), 0.14)),
        ],
    ),
    (
        "Minimap",
        &[
            ("workspace-active-indicator-color", |t| alpha(g(t, "card-text"), 0.05)),
            ("workspace-active-ring", |t| same(t, "card-outline")),
            ("workspace-collapsed-active", |t| alpha(g(t, "card-text"), 0.08)),
            ("workspace-control-hover", |t| same(t, "card-control-hover")),
            ("workspace-icon-outline", |t| same(t, "card-outline")),
            ("workspace-launcher-active", |t| alpha(g(t, "card-text"), 0.05)),
            ("workspace-placeholder-color", |t| alpha(g(t, "card-text"), 0.3)),
            ("workspace-number-background", |t| mix(g(t, "card-text"), ground(g(t, "card-fill")), 0.36)),
            ("workspace-number-text", |t| same(t, "card-text")),
            ("workspace-number-drag-background", |t| mix(g(t, "card-text"), ground(g(t, "card-fill")), 0.47)),
            ("workspace-drag-background", |t| mix(g(t, "card-text"), ground(g(t, "card-fill")), 0.33)),
            ("workspace-drop-fill", |t| alpha(g(t, "card-text"), 0.2)),
            ("workspace-drop-stroke", |t| alpha(g(t, "card-text"), 0.2)),
        ],
    ),
    (
        "Panels",
        &[
            ("panel-surface", |t| same(t, "panel-fill")),
            ("panel-border", |t| same(t, "panel-outline")),
            ("drawer-fill", |t| alpha(g(t, "panel-text"), 0.08)),
            ("drawer-hover", |t| alpha(g(t, "panel-text"), 0.12)),
            ("drawer-row-hover", |t| same(t, "panel-row-hover")),
            ("drawer-slider-track", |t| alpha(g(t, "panel-text"), 0.1)),
            ("close-fill", |t| same(t, "panel-control")),
            ("close-border", |t| same(t, "panel-outline")),
            ("close-glyph", |t| same(t, "panel-text")),
            ("close-hover", |t| same(t, "accent")),
            ("close-hover-border", |t| alpha(g(t, "accent"), 0.5)),
            ("close-hover-glyph", |t| same(t, "on-accent")),
            ("calendar-gradient", |t| same(t, "panel-gradient")),
            ("today-fill", |t| same(t, "accent")),
            ("week-fill", |t| alpha(g(t, "panel-text"), 0.06)),
        ],
    ),
    (
        "Notifications",
        &[
            ("notification-text", |t| same(t, "panel-text")),
            ("notification-title", |t| same(t, "panel-text")),
            ("notification-hover", |t| alpha(g(t, "panel-text"), 0.08)),
            ("notification-close-fill", |t| mix(g(t, "accent"), WHITE, 0.75)),
            ("notification-close-hover", |t| same(t, "accent")),
            ("dismiss-glyph", |t| same(t, "on-accent")),
            ("dismiss-hover-glyph", |t| same(t, "on-accent")),
        ],
    ),
    (
        "Settings overlay",
        &[
            ("overlay-opacity", |t| same(t, "overlay-dim")),
            ("overlay-tint", |t| s(if is_light(g(t, "panel-fill")) { "#F4F3F0" } else { "#101010" }.into())),
            ("menu-card", |t| if is_light(g(t, "panel-fill")) { alpha(g(t, "panel-fill"), 0.6) } else { alpha(g(t, "panel-text"), 0.12) }),
            ("menu-card-hover", |t| if is_light(g(t, "panel-fill")) { alpha(g(t, "panel-fill"), 0.85) } else { alpha(g(t, "panel-text"), 0.2) }),
            ("menu-card-border", |t| same(t, "panel-outline")),
            ("menu-card-hover-border", |t| alpha(g(t, "accent"), 0.45)),
            ("menu-card-hover-gradient", |_| s("none".into())),
            ("menu-control", |t| alpha(g(t, "panel-text"), 0.14)),
            ("modal-surface", |t| same(t, "panel-fill")),
            ("modal-gradient", |t| same(t, "panel-gradient")),
            ("modal-border", |t| same(t, "panel-outline")),
            ("session-control", |t| alpha(g(t, "panel-text"), if is_light(g(t, "panel-fill")) { 0.07 } else { 0.15 })),
        ],
    ),
    (
        "Controls",
        &[
            ("slider-fill", |t| same(t, "control-fill")),
            ("slider-track", |t| same(t, "control-track")),
            ("slider-bubble", |t| mix(g(t, "control-fill"), ground(g(t, "panel-fill")), 0.9)),
            ("slider-bubble-text", |t| black_or_white(is_light(Some(&mix(g(t, "control-fill"), ground(g(t, "panel-fill")), 0.9))))),
            ("toggle-on", |t| same(t, "status-good")),
            ("toggle-on-glyph", |t| deep(g(t, "status-good"))),
            ("toggle-off", off_knob),
            ("toggle-off-glyph", |t| deep(Some(&off_knob(t)))),
        ],
    ),
    (
        "Status",
        &[
            ("battery-charging", |t| same(t, "status-good")),
            ("battery-low", |t| same(t, "status-warning")),
            ("battery-very-low", |t| same(t, "status-caution")),
            ("battery-critical", |t| same(t, "status-danger")),
            ("power-eco", |t| same(t, "status-good")),
            ("power-balanced", |t| same(t, "status-special")),
            ("power-performance", |t| same(t, "status-warning")),
            ("session-lock", |t| same(t, "status-warning")),
            ("session-sleep", |t| same(t, "status-special")),
            ("session-restart", |t| same(t, "status-good")),
            ("session-power", |t| same(t, "status-danger")),
            ("session-lock-control", |t| deep(g(t, "status-warning"))),
            ("session-sleep-control", |t| deep(g(t, "status-special"))),
            ("session-restart-control", |t| deep(g(t, "status-good"))),
            ("session-power-control", |t| deep(g(t, "status-danger"))),
            ("session-glyph", |t| s(if is_light(Some(&deep(g(t, "status-good")))) { "#1C1B19" } else { "#FFFFFF" }.into())),
            ("on-status", |t| s(if luminance(g(t, "status-warning")) > 0.3 { "#2B2410" } else { "#FFFFFF" }.into())),
            ("update-available", |t| same(t, "accent")),
            ("update-complete", |t| same(t, "status-good")),
        ],
    ),
];

fn rule(token: &str) -> Option<Rule> {
    DERIVED.iter().flat_map(|(_, rules)| rules.iter()).find(|(k, _)| *k == token).map(|(_, r)| *r)
}

pub fn derived_tokens() -> BTreeSet<&'static str> {
    DERIVED.iter().flat_map(|(_, rules)| rules.iter().map(|(k, _)| *k)).collect()
}

/// Corner radius of popup windows as Windows can draw it (none, small 4 px, round 8 px).
fn window_radius(panel_radius: f64) -> f64 {
    if panel_radius <= 0.0 {
        0.0
    } else if panel_radius <= 6.0 {
        4.0
    } else {
        8.0
    }
}

/// Complete tokens: semantic ones as given, every per-element token derived unless the
/// theme sets it itself, plus `panel-window-radius`.
pub fn derive(input: &Tokens) -> Tokens {
    let mut out = input.clone();
    for (_, rules) in DERIVED {
        for (token, rule) in rules.iter() {
            if !input.contains_key(*token) {
                out.insert(token.to_string(), rule(input));
            }
        }
    }
    let radius = input.get("panel-radius").and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok())).unwrap_or(8.0);
    out.insert("panel-window-radius".into(), window_radius(radius).into());
    out
}

/// One per-element token's derived value, ignoring any override.
pub fn derived_value(input: &Tokens, token: &str) -> Option<Value> {
    rule(token).map(|r| r(input))
}

// ---------- editor helpers ----------

/// What control a value needs when no metadata says so.
pub fn kind_of(value: Option<&Value>) -> Kind {
    let v = text(value);
    let numeric = matches!(value, Some(Value::Number(_))) || (!v.trim().is_empty() && v.trim().trim_start_matches('-').chars().all(|c| c.is_ascii_digit() || c == '.'));
    if numeric {
        Kind::Number { min: 0.0, max: 1.0, step: 0.01 }
    } else if parse(&v).is_some() {
        Kind::Color
    } else {
        Kind::Gradient
    }
}

/// A readable label for a per-element token ("sidebar-divider" in Sidebar → "Divider").
pub fn token_label(token: &str, group: &str) -> String {
    let prefix = match group {
        "Sidebar" => Some("sidebar-"),
        "Minimap" => Some("workspace-"),
        "Notifications" => Some("notification-"),
        "Settings overlay" => Some("menu-"),
        _ => None,
    };
    let mut t = token;
    if let Some(p) = prefix {
        t = t.strip_prefix(p).unwrap_or(t);
    }
    let t = t.strip_suffix("-color").unwrap_or(t).replace('-', " ");
    let mut chars = t.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_like_derive_ts() {
        assert_eq!(format(parse("#ff8800").unwrap()), "#FF8800");
        assert_eq!(format(C { a: 0.5, ..parse("#ffffff").unwrap() }), "rgba(255, 255, 255, 0.5)");
        assert_eq!(text(Some(&alpha(Some(&Value::from("#000000")), 0.1))), "rgba(0, 0, 0, 0.1)");
    }

    #[test]
    fn derives_and_keeps_overrides() {
        let mut t = Tokens::new();
        t.insert("card-text".into(), "#FFFFFF".into());
        t.insert("sidebar-divider".into(), "#123456".into());
        let out = derive(&t);
        assert_eq!(out["sidebar-divider"], Value::from("#123456"));
        assert_eq!(out["sidebar-inner-outline"], Value::from("rgba(255, 255, 255, 0.2)"));
        assert_eq!(token_label("sidebar-divider", "Sidebar"), "Divider");
        assert_eq!(token_label("workspace-placeholder-color", "Minimap"), "Placeholder");
    }
}
