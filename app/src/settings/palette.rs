//! The theme editor's colour help: a contrast check for text on its background, and a
//! palette filled in from a few seed colours.

use serde_json::Value;

use super::derive::{self, C};
use crate::theme::Tokens;

const BLACK: C = C { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
const WHITE: C = C { r: 255.0, g: 255.0, b: 255.0, a: 1.0 };

fn color(t: &Tokens, k: &str) -> Option<C> {
    derive::parse(&derive::text(t.get(k)))
}

/// `t` of the way from `a` to `b`, opaque.
fn mix(a: C, b: C, t: f64) -> C {
    C { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: 1.0 }
}

fn alpha(c: C, a: f64) -> C {
    C { a, ..c }
}

/// `fg` drawn over the opaque `bg`.
fn over(fg: C, bg: C) -> C {
    C { a: 1.0, ..mix(bg, fg, fg.a) }
}

/// Relative luminance (WCAG).
fn luminance(c: C) -> f64 {
    let lin = |n: f64| {
        let s = (n / 255.0).clamp(0.0, 1.0);
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// WCAG contrast ratio of two opaque colours (1–21).
fn ratio(a: C, b: C) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Normal-size text should reach this (WCAG AA).
pub const MIN_CONTRAST: f64 = 4.5;

/// One pair the check looks at: text token, background token, and the editor section
/// holding the text token.
pub struct Pair {
    pub text: &'static str,
    pub background: &'static str,
    pub label: &'static str,
    pub section: &'static str,
}

pub const PAIRS: &[Pair] = &[
    Pair { text: "text", background: "panel-fill", label: "Text on panels", section: "Base" },
    Pair { text: "on-accent", background: "accent", label: "Text on accent", section: "Base" },
    Pair { text: "card-text", background: "card-fill", label: "Card text", section: "Cards" },
    Pair { text: "panel-text", background: "panel-fill", label: "Panel text", section: "Panels" },
];

/// The background a translucent fill can end up as: over the brightest and the darkest
/// thing behind it (glass shows whatever window is there), the one worse for `text`.
fn worst_contrast(text: C, fill: C) -> f64 {
    [WHITE, BLACK].into_iter().map(|behind| {
        let bg = over(fill, behind);
        ratio(over(text, bg), bg)
    }).fold(f64::INFINITY, f64::min)
}

/// The text-on-background contrast of `pair` in `tokens` (complete tokens), or None
/// when a colour doesn't parse. A gradient panel counts as its first colour.
pub fn contrast(tokens: &Tokens, pair: &Pair) -> Option<f64> {
    let text = color(tokens, pair.text)?;
    let fill = if pair.background == "panel-fill" {
        let gradient = derive::text(tokens.get("panel-gradient"));
        if gradient.trim().is_empty() || gradient.trim() == "none" {
            color(tokens, "panel-fill")?
        } else {
            let start = gradient.find("rgb").or_else(|| gradient.find('#'))?;
            let rest = &gradient[start..];
            let end = if rest.starts_with('#') { rest.find([' ', ',', ')']).unwrap_or(rest.len()) } else { rest.find(')')? + 1 };
            derive::parse(&rest[..end])?
        }
    } else {
        color(tokens, pair.background)?
    };
    Some(worst_contrast(text, fill))
}

/// Pairs below [`MIN_CONTRAST`], with their ratio.
pub fn low_contrast(tokens: &Tokens) -> Vec<(&'static Pair, f64)> {
    PAIRS.iter().filter_map(|p| contrast(tokens, p).filter(|r| *r < MIN_CONTRAST).map(|r| (p, r))).collect()
}

// ---------- seed colours ----------

/// Every colour token (and the overlay dim) from a background, an accent and optionally
/// a text colour, shaped like Daylight (dark) and Linen (light): glass fills keep their
/// opacity, solid ones are opaque.
pub fn fill_in(background: &str, accent: &str, text: Option<&str>, glass: bool) -> Tokens {
    let bg = derive::parse(background).map(|c| C { a: 1.0, ..c }).unwrap_or(C { r: 32.0, g: 32.0, b: 32.0, a: 1.0 });
    let accent = derive::parse(accent).map(|c| C { a: 1.0, ..c }).unwrap_or(C { r: 203.0, g: 166.0, b: 247.0, a: 1.0 });
    let light = luminance(bg) > 0.4;
    // Text tinted by the background, unless given (and readable).
    let auto_text = if light { mix(bg, BLACK, 0.88) } else { mix(bg, WHITE, 0.94) };
    let text = text.and_then(derive::parse).map(|c| C { a: 1.0, ..c }).unwrap_or(auto_text);
    // On the accent: whichever of a deep accent shade and white reads better.
    let on_accent = [mix(accent, BLACK, 0.72), WHITE].into_iter().max_by(|a, b| ratio(*a, accent).total_cmp(&ratio(*b, accent))).unwrap();
    let card = if light { bg } else { mix(bg, BLACK, 0.2) };
    let card_hover = if light { mix(bg, WHITE, 0.5) } else { mix(card, text, 0.07) };
    let fill = |c: C, a: f64| if glass { alpha(c, a) } else { c };

    let mut out = Tokens::new();
    let mut put = |k: &str, c: C| {
        out.insert(k.to_string(), Value::String(derive::format(c)));
    };
    put("text", text);
    put("accent", accent);
    put("on-accent", on_accent);
    put("outline", alpha(text, 0.1));
    put("card-fill", fill(card, if light { 0.86 } else { 0.82 }));
    put("card-hover-fill", fill(card_hover, if light { 0.92 } else { 0.86 }));
    put("card-outline", alpha(text, if light { 0.09 } else { 0.1 }));
    put("card-text", text);
    put("card-control", alpha(text, 0.0));
    put("card-control-hover", alpha(text, if light { 0.06 } else { 0.1 }));
    put("card-control-selected", alpha(text, if light { 0.09 } else { 0.12 }));
    put("panel-fill", fill(bg, if light { 0.9 } else { 0.8 }));
    put("panel-outline", if light { alpha(text, 0.12) } else { fill(mix(bg, text, 0.07), 0.8) });
    put("panel-text", text);
    put("panel-row", alpha(text, if light { 0.045 } else { 0.08 }));
    put("panel-row-hover", alpha(text, if light { 0.08 } else { 0.12 }));
    put("panel-control", if light { mix(bg, BLACK, 0.06) } else { mix(bg, WHITE, 0.08) });
    put("control-fill", mix(text, bg, 0.1));
    put("control-track", alpha(text, if light { 0.1 } else { 0.07 }));
    // Status colours: Linen's deep ones on light themes, Daylight's bright ones on dark.
    let status: [(&str, &str, &str); 5] = [
        ("status-good", "#4C8A1C", "#CBE25B"),
        ("status-warning", "#A87400", "#FFDC67"),
        ("status-caution", "#C45E1A", "#FF9F67"),
        ("status-danger", "#CC3B3B", "#FD6164"),
        ("status-special", "#9C44C0", "#E99FFF"),
    ];
    for (k, on_light, on_dark) in status {
        out.insert(k.into(), Value::String(if light { on_light } else { on_dark }.into()));
    }
    out.insert("panel-gradient".into(), Value::String("none".into()));
    out.insert("overlay-dim".into(), if light { Value::from(0.6) } else { Value::from(0.8) });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(json: &str) -> Tokens {
        let v: Value = serde_json::from_str(json).unwrap();
        v["tokens"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    #[test]
    fn ratio_matches_wcag() {
        assert!((ratio(WHITE, BLACK) - 21.0).abs() < 0.01);
        assert!((ratio(WHITE, WHITE) - 1.0).abs() < 0.01);
    }

    #[test]
    fn bundled_themes_read_well() {
        // Each over Unthemed, as the shell loads them.
        let base = tokens(include_str!("../../themes/unthemed.json"));
        for (id, json) in crate::theme::BUNDLED {
            let mut t = base.clone();
            t.extend(tokens(json));
            let t = crate::theme::resolve_keywords(&t);
            let low: Vec<_> = low_contrast(&t).iter().map(|(p, r)| format!("{} {r:.2}", p.label)).collect();
            assert!(low.is_empty(), "{id}: {low:?}");
        }
        // The former bundled themes in examples/themes: over Daylight, over Unthemed.
        let mut daylight = base.clone();
        daylight.extend(tokens(include_str!("../../../examples/themes/daylight.json")));
        for json in [
            include_str!("../../../examples/themes/daylight.json"),
            include_str!("../../../examples/themes/hazel.json"),
            include_str!("../../../examples/themes/wisteria.json"),
            include_str!("../../../examples/themes/north.json"),
            include_str!("../../../examples/themes/linen.json"),
        ] {
            let mut t = daylight.clone();
            t.extend(tokens(json));
            let low: Vec<_> = low_contrast(&t).iter().map(|(p, r)| format!("{} {r:.2}", p.label)).collect();
            assert!(low.is_empty(), "{low:?}");
        }
    }

    #[test]
    fn bundled_themes_are_complete_and_load() {
        // Unthemed sets every semantic token, so every theme covers every surface.
        let base = tokens(include_str!("../../themes/unthemed.json"));
        for token in super::super::derive::semantic_tokens() {
            assert!(base.contains_key(token), "unthemed lacks {token}");
        }
        // Light reads as a light theme, the rest as dark ones.
        for (id, json) in crate::theme::BUNDLED {
            let mut t = base.clone();
            t.extend(tokens(json));
            let t = crate::theme::resolve_keywords(&t);
            let theme = crate::theme::from_draft(id, id, true, &t);
            assert_eq!(theme.light, id == "light", "{id}");
        }
    }

    #[test]
    fn filled_in_palettes_read_well() {
        for (bg, accent) in [("#202020", "#CBA6F7"), ("#FAF8F4", "#6A4BD6"), ("#12324A", "#FFB86B"), ("#E8F0E4", "#2E7D32"), ("#3A1F1A", "#FF8A65")] {
            for glass in [true, false] {
                let t = fill_in(bg, accent, None, glass);
                let low: Vec<_> = low_contrast(&t).iter().map(|(p, r)| format!("{} {r:.2}", p.label)).collect();
                assert!(low.is_empty(), "{bg} {accent} glass={glass}: {low:?}");
            }
        }
        // A light background gives a light theme, by the shell's own test.
        let t = fill_in("#FAF8F4", "#6A4BD6", None, true);
        let theme = crate::theme::from_draft("x", "x", true, &t);
        assert!(theme.light);
    }
}
