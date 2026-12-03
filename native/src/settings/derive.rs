//! Theme tokens, format 2 (the site's Theme tokens page), for the theme editor.
//!
//! A theme sets a small set of *semantic* tokens (base colours, cards, panels, the
//! overlay, controls, status). A curated set of *per-element* tokens
//! (`crate::theme::ELEMENTS`, the editor's Advanced section) lets a theme restyle
//! single parts; each defaults to how the shell draws that part from the semantic ones.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::theme::Tokens;

// ---------- colour helpers (0-255 channels) ----------

#[derive(Clone, Copy)]
pub struct C {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}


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
        note: "Typefaces (any installed font or one Vijver bundles; a face that isn't installed falls back to Segoe UI) and the icons' weight.",
        tokens: &[
            Meta { token: "font", label: "Text", kind: Kind::Font },
            Meta { token: "font-display", label: "Headings", kind: Kind::Font },
            Meta { token: "font-clock", label: "Clock", kind: Kind::Font },
            Meta { token: "icon-weight", label: "Icons", kind: Kind::Choice(&[("thin", "Thin"), ("light", "Light"), ("regular", "Regular"), ("bold", "Bold"), ("fill", "Fill"), ("duotone", "Duotone")]) },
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

// ---------- per-element tokens (crate::theme::ELEMENTS) ----------

fn to_value(c: nsh_core::prelude::Rgba) -> Value {
    s(format(C { r: c.r as f64 * 255.0, g: c.g as f64 * 255.0, b: c.b as f64 * 255.0, a: c.a as f64 }))
}

/// Complete tokens: as given, plus every per-element token the theme doesn't set, at
/// the colour the shell draws it with.
pub fn derive(input: &Tokens, glass: bool) -> Tokens {
    let theme = crate::theme::from_draft("", "", glass, input);
    let mut out = input.clone();
    for token in derived_tokens() {
        if !input.contains_key(token) {
            if let Some(c) = crate::theme::element_default(&theme, token) {
                out.insert(token.to_string(), to_value(c));
            }
        }
    }
    out
}

/// One per-element token's default, ignoring any override.
pub fn derived_value(input: &Tokens, token: &str, glass: bool) -> Option<Value> {
    let theme = crate::theme::from_draft("", "", glass, input);
    crate::theme::element_default(&theme, token).map(to_value)
}

pub fn derived_tokens() -> BTreeSet<&'static str> {
    crate::theme::ELEMENTS.iter().flat_map(|(_, tokens)| tokens.iter().map(|(k, _)| *k)).collect()
}

/// A per-element token's label in the editor.
pub fn element_label(token: &str) -> Option<&'static str> {
    crate::theme::ELEMENTS.iter().flat_map(|(_, tokens)| tokens.iter()).find(|(k, _)| *k == token).map(|(_, l)| *l)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_like_derive_ts() {
        assert_eq!(format(parse("#ff8800").unwrap()), "#FF8800");
        assert_eq!(format(C { a: 0.5, ..parse("#ffffff").unwrap() }), "rgba(255, 255, 255, 0.5)");
    }

    #[test]
    fn derives_and_keeps_overrides() {
        let unthemed: Value = serde_json::from_str(include_str!("../../themes/unthemed.json")).unwrap();
        let mut t: Tokens = unthemed["tokens"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        t.insert("sidebar-divider".into(), "#123456".into());
        let out = derive(&t, false);
        // Set: as given. Not set: as the shell draws it (card text at 0.1, ring = card outline).
        assert_eq!(out["sidebar-divider"], Value::from("#123456"));
        assert_eq!(out["meter-track"], Value::from("rgba(248, 249, 249, 0.15)"));
        assert_eq!(out["workspace-active-ring"], Value::from("rgba(255, 255, 255, 0.1)"));
        assert_eq!(element_label("toggle-on"), Some("Toggle on"));
        assert_eq!(derived_tokens().len(), crate::theme::ELEMENTS.iter().map(|(_, t)| t.len()).sum::<usize>());
    }
}
