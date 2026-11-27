//! Themes, read from the same files as the Tauri app (docs/themes.md, format 2):
//! the bundled JSON in `src-tauri/themes` and the user's `%APPDATA%\vijver\themes`.
//! Instead of CSS variables the semantic tokens become one typed [`Theme`], held in
//! a signal every component reads, so a theme change restyles the shell without a
//! re-render (only the bindings that read a changed token update).

use std::collections::BTreeMap;
use std::path::PathBuf;

use nsh_core::prelude::*;
use serde_json::Value;

const BUNDLED: [(&str, &str); 6] = [
    ("daylight", include_str!("../../src-tauri/themes/daylight.json")),
    ("hazel", include_str!("../../src-tauri/themes/hazel.json")),
    ("wisteria", include_str!("../../src-tauri/themes/wisteria.json")),
    ("north", include_str!("../../src-tauri/themes/north.json")),
    ("linen", include_str!("../../src-tauri/themes/linen.json")),
    ("unthemed", include_str!("../../src-tauri/themes/unthemed.json")),
];
const FALLBACK: &str = "daylight";

type Tokens = BTreeMap<String, Value>;

/// The semantic tokens, typed. Per-element tokens are derived in the components
/// (mostly a semantic colour at some opacity), as `src/lib/theme/derive.ts` does.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub id: String,
    pub label: String,
    pub glass: bool,
    pub light: bool,
    pub text: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub outline: Rgba,
    pub font: String,
    pub font_display: String,
    pub font_clock: String,
    pub card_fill: Rgba,
    pub card_hover_fill: Rgba,
    pub card_outline: Rgba,
    pub card_text: Rgba,
    pub card_control: Rgba,
    pub card_control_hover: Rgba,
    pub card_control_selected: Rgba,
    pub card_radius: f32,
    pub card_sheen: f32,
    pub panel_fill: Rgba,
    /// `panel-gradient`'s colours top to bottom, when the theme has one (it replaces the fill).
    pub panel_gradient: Vec<Rgba>,
    pub panel_outline: Rgba,
    pub panel_text: Rgba,
    pub panel_row: Rgba,
    pub panel_row_hover: Rgba,
    pub panel_control: Rgba,
    pub panel_radius: f32,
    /// How dark the settings overlay dims the screen (0–1).
    pub overlay_dim: f32,
    pub control_fill: Rgba,
    pub control_track: Rgba,
    pub control_roundness: f32,
    pub status_good: Rgba,
    pub status_warning: Rgba,
    pub status_caution: Rgba,
    pub status_danger: Rgba,
    pub status_special: Rgba,
}

fn user_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("vijver").join("themes"))
}

fn read_file(id: &str) -> Option<Value> {
    if let Some(dir) = user_dir() {
        if let Ok(text) = std::fs::read_to_string(dir.join(format!("{id}.json"))) {
            if let Ok(v) = serde_json::from_str(&text) {
                return Some(v);
            }
        }
    }
    BUNDLED.iter().find(|(b, _)| *b == id).and_then(|(_, s)| serde_json::from_str(s).ok())
}

/// The theme `id` with its `extends` chain and Daylight under it.
pub fn load(id: &str) -> Theme {
    let mut chain = Vec::new();
    let mut next = Some(id.to_string());
    while let Some(cur) = next.take() {
        if chain.iter().any(|(c, _): &(String, Value)| *c == cur) || chain.len() > 8 {
            break;
        }
        let Some(file) = read_file(&cur) else { break };
        next = file.get("extends").and_then(Value::as_str).map(str::to_string);
        chain.push((cur, file));
    }
    if !chain.iter().any(|(c, _)| c == FALLBACK) {
        if let Some(f) = read_file(FALLBACK) {
            chain.push((FALLBACK.into(), f));
        }
    }
    let mut tokens = Tokens::new();
    let mut glass = None;
    for (_, file) in chain.iter().rev() {
        if let Some(Value::Object(t)) = file.get("tokens") {
            for (k, v) in t {
                tokens.insert(k.clone(), v.clone());
            }
        }
        match file.get("style").and_then(Value::as_str) {
            Some("glass") => glass = Some(true),
            Some("solid") => glass = Some(false),
            _ => {}
        }
    }
    let label = chain
        .first()
        .and_then(|(_, f)| f.get("label").and_then(Value::as_str))
        .unwrap_or(id)
        .to_string();
    from_tokens(id, label, glass.unwrap_or(true), &tokens)
}

fn from_tokens(id: &str, label: String, glass: bool, t: &Tokens) -> Theme {
    let s = |k: &str| t.get(k).map(|v| match v { Value::String(s) => s.clone(), other => other.to_string() });
    let c = |k: &str| s(k).and_then(|v| parse_color(&v)).unwrap_or(WHITE);
    let n = |k: &str, d: f32| t.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok())).map(|v| v as f32).unwrap_or(d);
    let font = |k: &str, d: &str| s(k).map(|f| first_family(&f)).unwrap_or_else(|| d.to_string());
    // A gradient panel stands in for the fill with its first stop (good enough for rows and text decisions).
    let panel_fill = s("panel-gradient")
        .filter(|g| g != "none")
        .and_then(|g| first_gradient_color(&g))
        .unwrap_or_else(|| c("panel-fill"));
    Theme {
        id: id.to_string(),
        label,
        glass,
        light: luminance(panel_fill) > 0.4,
        text: c("text"),
        accent: c("accent"),
        on_accent: c("on-accent"),
        outline: c("outline"),
        font: font("font", "Segoe UI"),
        font_display: font("font-display", "Georgia"),
        font_clock: font("font-clock", "Segoe UI"),
        card_fill: c("card-fill"),
        card_hover_fill: c("card-hover-fill"),
        card_outline: c("card-outline"),
        card_text: c("card-text"),
        card_control: c("card-control"),
        card_control_hover: c("card-control-hover"),
        card_control_selected: c("card-control-selected"),
        card_radius: n("card-radius", 16.0),
        card_sheen: n("card-sheen", 0.0),
        panel_fill,
        panel_gradient: s("panel-gradient").filter(|g| g != "none").map(|g| gradient_colors(&g)).unwrap_or_default(),
        panel_outline: c("panel-outline"),
        panel_text: c("panel-text"),
        panel_row: c("panel-row"),
        panel_row_hover: c("panel-row-hover"),
        panel_control: c("panel-control"),
        panel_radius: n("panel-radius", 8.0),
        overlay_dim: n("overlay-dim", 0.8),
        control_fill: c("control-fill"),
        control_track: c("control-track"),
        control_roundness: n("control-roundness", 1.0),
        status_good: c("status-good"),
        status_warning: c("status-warning"),
        status_caution: c("status-caution"),
        status_danger: c("status-danger"),
        status_special: c("status-special"),
    }
}

const WHITE: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

fn first_family(list: &str) -> String {
    list.split(',').next().unwrap_or("").trim().trim_matches(['"', '\'']).to_string()
}

fn first_gradient_color(g: &str) -> Option<Rgba> {
    let start = g.find("rgb").or_else(|| g.find('#'))?;
    let rest = &g[start..];
    let end = if rest.starts_with('#') { rest.find([' ', ',', ')']).unwrap_or(rest.len()) } else { rest.find(')')? + 1 };
    parse_color(&rest[..end])
}

/// `#RGB[A]`, `#RRGGBB[AA]`, `rgb()` / `rgba()`, as derive.ts parses them.
pub fn parse_color(value: &str) -> Option<Rgba> {
    let v = value.trim();
    if let Some(hex) = v.strip_prefix('#') {
        let hex: String = if hex.len() == 3 || hex.len() == 4 { hex.chars().flat_map(|c| [c, c]).collect() } else { hex.into() };
        if hex.len() != 6 && hex.len() != 8 {
            return None;
        }
        let n = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(|b| b as f32 / 255.0);
        return Some(Rgba { r: n(0)?, g: n(2)?, b: n(4)?, a: if hex.len() == 8 { n(6)? } else { 1.0 } });
    }
    let inner = v.strip_prefix("rgba(").or_else(|| v.strip_prefix("rgb("))?.strip_suffix(')')?;
    let parts: Vec<&str> = inner.split([',', '/', ' ']).filter(|p| !p.is_empty()).collect();
    if parts.len() < 3 {
        return None;
    }
    let ch = |p: &str| p.parse::<f32>().ok().map(|x| x / 255.0);
    let a = match parts.get(3) {
        Some(p) if p.ends_with('%') => p.trim_end_matches('%').parse::<f32>().ok()? / 100.0,
        Some(p) => p.parse().ok()?,
        None => 1.0,
    };
    Some(Rgba { r: ch(parts[0])?, g: ch(parts[1])?, b: ch(parts[2])?, a: a.clamp(0.0, 1.0) })
}

pub fn luminance(c: Rgba) -> f32 {
    let lin = |s: f32| if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// `c` at opacity `a` (derive.ts `alpha`).
pub fn alpha(c: Rgba, a: f32) -> Rgba {
    Rgba { a, ..c }
}

/// `c` with its opacity scaled by `f`.
pub fn fade(c: Rgba, f: f32) -> Rgba {
    Rgba { a: c.a * f, ..c }
}

/// Every colour in a CSS gradient, in order (`linear-gradient(180deg, rgba(…) 0%, #… 75%)`).
fn gradient_colors(g: &str) -> Vec<Rgba> {
    let mut out = Vec::new();
    let mut rest = g;
    while let Some(start) = rest.find("rgb").or_else(|| rest.find('#')).map(|i| {
        // Whichever comes first.
        match (rest.find("rgb"), rest.find('#')) {
            (Some(a), Some(b)) => a.min(b),
            _ => i,
        }
    }) {
        let tail = &rest[start..];
        let end = if tail.starts_with('#') { tail.find([' ', ',', ')']).unwrap_or(tail.len()) } else { tail.find(')').map(|e| e + 1).unwrap_or(tail.len()) };
        if let Some(c) = parse_color(&tail[..end]) {
            out.push(c);
        }
        rest = &tail[end..];
    }
    out
}

/// The themes to pick from: bundled ones in their order, then the user's by id; ids
/// starting with `_` are building blocks and stay hidden. (id, label)
pub fn available() -> Vec<(String, String)> {
    let label_of = |id: &str, v: &Value| v.get("label").and_then(Value::as_str).unwrap_or(id).to_string();
    let mut out: Vec<(String, String)> = BUNDLED
        .iter()
        .filter_map(|(id, s)| serde_json::from_str::<Value>(s).ok().map(|v| (id.to_string(), label_of(id, &v))))
        .collect();
    let mut user: Vec<(String, String)> = user_dir()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "json" {
                return None;
            }
            let id = path.file_stem()?.to_str()?.to_string();
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
            Some((id.clone(), label_of(&id, &v)))
        })
        .collect();
    user.sort();
    for (id, label) in user {
        // A user theme with a bundled id replaces the bundled one.
        if let Some(slot) = out.iter_mut().find(|(b, _)| *b == id) {
            slot.1 = label;
        } else {
            out.push((id, label));
        }
    }
    out.retain(|(id, _)| !id.starts_with('_'));
    out
}
