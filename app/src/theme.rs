//! Themes (the site's Theme tokens page): the bundled JSON and the user's
//! `%APPDATA%\vijver\themes`.
//! Instead of CSS variables the semantic tokens become one typed [`Theme`], held in
//! a signal every component reads, so a theme change restyles the shell without a
//! re-render (only the bindings that read a changed token update).

use std::collections::BTreeMap;
use std::path::PathBuf;

use nsh_core::prelude::*;
use serde_json::Value;

pub const BUNDLED: [(&str, &str); 5] = [
    ("unthemed", include_str!("../themes/unthemed.json")),
    ("light", include_str!("../themes/light.json")),
    ("dark", include_str!("../themes/dark.json")),
    ("sepia", include_str!("../themes/sepia.json")),
    ("grayscale", include_str!("../themes/grayscale.json")),
];
/// The default theme, and the base under every theme: it sets every semantic token.
pub const FALLBACK: &str = "unthemed";

pub type Tokens = BTreeMap<String, Value>;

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
    /// Glass cards show the blurred wallpaper behind them (`card-backdrop: "wallpaper"`).
    pub card_backdrop: bool,
    /// That backdrop's blur (CSS px) and saturation.
    pub card_blur: f32,
    pub card_saturation: f32,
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
    /// The icons' Phosphor weight, an index into `icons::WEIGHTS` (`icon-weight`, regular by default).
    pub icon_weight: usize,
    pub status_good: Rgba,
    pub status_warning: Rgba,
    pub status_caution: Rgba,
    pub status_danger: Rgba,
    pub status_special: Rgba,
    /// Per-element colours (the editor's Advanced section): set by the theme, or
    /// derived from the semantic tokens above as the shell has always drawn them.
    pub el: Elements,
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
    bundled(id)
}

fn bundled(id: &str) -> Option<Value> {
    BUNDLED.iter().find(|(b, _)| *b == id).and_then(|(_, s)| serde_json::from_str(s).ok())
}

/// Recovery must ignore even a user file named unthemed.json.
pub fn recovery_theme() -> Theme {
    let (glass, tokens, label) = resolve_tokens(FALLBACK, bundled);
    from_tokens(FALLBACK, label, glass, &tokens)
}

/// The theme `id` with its `extends` chain and Unthemed (the fallback) under it.
pub fn load(id: &str) -> Theme {
    let (glass, tokens, label) = load_tokens(id);
    from_tokens(id, label, glass, &tokens)
}

/// (glass, complete tokens, label) of `id`: its `extends` chain over Unthemed.
fn load_tokens(id: &str) -> (bool, Tokens, String) {
    resolve_tokens(id, read_file)
}

fn resolve_tokens(id: &str, read_file: fn(&str) -> Option<Value>) -> (bool, Tokens, String) {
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
    let label = chain.first().and_then(|(_, f)| f.get("label").and_then(Value::as_str)).unwrap_or(id).to_string();
    (glass.unwrap_or(true), tokens, label)
}

/// The value that makes a colour token follow Windows' accent colour.
pub const WINDOWS: &str = "windows";
/// The value that lets `on-accent` pick black or white, whichever reads better.
pub const AUTO: &str = "auto";

/// The panel's colour as the shell takes it: a gradient's first stop, else the fill.
fn panel_color(t: &Tokens) -> Option<Rgba> {
    let s = |k: &str| t.get(k).and_then(Value::as_str);
    s("panel-gradient").filter(|g| *g != "none").and_then(first_gradient_color).or_else(|| s("panel-fill").and_then(parse_color))
}

/// `t` with its keywords turned into colours: a colour token set to `"windows"` takes
/// Windows' accent in the shade Windows 11 uses on this theme's surfaces (dark ones get
/// a lighter shade), and `on-accent: "auto"` black or white on the accent.
pub fn resolve_keywords(t: &Tokens) -> Tokens {
    let uses = |word: &str| t.values().any(|v| v.as_str() == Some(word));
    if !uses(WINDOWS) && !uses(AUTO) {
        return t.clone();
    }
    let light = panel_color(t).is_some_and(|c| luminance(c) > 0.4);
    let palette = crate::hub::get::<crate::services::appmode::AccentPalette>("windows-accent").unwrap_or_else(crate::services::appmode::AccentPalette::default_blue);
    let accent = palette.for_surface(light).to_string();
    let mut out: Tokens = t.iter().map(|(k, v)| (k.clone(), if v.as_str() == Some(WINDOWS) { Value::String(accent.clone()) } else { v.clone() })).collect();
    if out.get("on-accent").and_then(Value::as_str) == Some(AUTO) {
        let on = out.get("accent").and_then(Value::as_str).and_then(parse_color).map(|a| {
            let l = luminance(a);
            // Contrast with black against with white (WCAG).
            if (l + 0.05) / 0.05 >= 1.05 / (l + 0.05) { "#000000" } else { "#FFFFFF" }
        });
        out.insert("on-accent".into(), Value::String(on.unwrap_or("#FFFFFF").into()));
    }
    out
}

fn from_tokens(id: &str, label: String, glass: bool, t: &Tokens) -> Theme {
    let t = &resolve_keywords(t);
    let s =|k: &str| t.get(k).map(|v| match v { Value::String(s) => s.clone(), other => other.to_string() });
    let c = |k: &str| s(k).and_then(|v| parse_color(&v)).unwrap_or(WHITE);
    let n = |k: &str, d: f32| t.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok())).map(|v| v as f32).unwrap_or(d);
    let font = |k: &str, d: &str| s(k).map(|f| first_family(&f)).unwrap_or_else(|| d.to_string());
    // A gradient panel stands in for the fill with its first stop (good enough for rows and text decisions).
    let panel_fill = s("panel-gradient")
        .filter(|g| g != "none")
        .and_then(|g| first_gradient_color(&g))
        .unwrap_or_else(|| c("panel-fill"));
    let mut theme = Theme {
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
        card_backdrop: s("card-backdrop").as_deref() == Some("wallpaper"),
        card_blur: n("card-blur", 24.0),
        card_saturation: n("card-saturation", 1.0),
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
        icon_weight: s("icon-weight").and_then(|w| crate::icons::WEIGHTS.iter().position(|k| *k == w)).unwrap_or(2),
        status_good: c("status-good"),
        status_warning: c("status-warning"),
        status_caution: c("status-caution"),
        status_danger: c("status-danger"),
        status_special: c("status-special"),
        el: Elements::default(),
    };
    theme.el = elements(&theme, t);
    theme
}

const WHITE: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

// ---------- per-element colours ----------

const BLACK: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
const CLEAR: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

/// `c` moved `t` of the way towards `to`, opaque (as `ui::mix`).
fn toward(c: Rgba, to: Rgba, t: f32) -> Rgba {
    Rgba { r: c.r + (to.r - c.r) * t, g: c.g + (to.g - c.g) * t, b: c.b + (to.b - c.b) * t, a: 1.0 }
}

/// The per-element tokens a theme can set: a typed field each, the editor's list (by
/// group, with a label), and the default, which is how the shell draws that element
/// from the semantic tokens. A new one is a line here and its drawing site reading
/// `theme().el.<field>`.
macro_rules! elements {
    ($( $group:literal { $( $field:ident = $token:literal, $label:literal, |$t:ident| $default:expr; )* } )*) => {
        #[derive(Debug, Clone, PartialEq)]
        pub struct Elements { $($( pub $field: Rgba, )*)* }

        impl Default for Elements {
            fn default() -> Self {
                Self { $($( $field: CLEAR, )*)* }
            }
        }

        /// (group, [(token, label)]) in the editor's order.
        pub const ELEMENTS: &[(&str, &[(&str, &str)])] = &[ $( ($group, &[ $( ($token, $label), )* ]), )* ];

        /// What `token` is when the theme doesn't set it.
        pub fn element_default(theme: &Theme, token: &str) -> Option<Rgba> {
            match token {
                $($( $token => { let $t = theme; Some($default) } )*)*
                _ => None,
            }
        }

        fn elements(theme: &Theme, set: &Tokens) -> Elements {
            let own = |k: &str| set.get(k).and_then(Value::as_str).and_then(parse_color);
            Elements { $($( $field: own($token).unwrap_or_else(|| { let $t = theme; $default }), )*)* }
        }
    };
}

elements! {
    "Sidebar" {
        divider = "sidebar-divider", "Divider", |t| fade(t.card_text, 0.1);
        row_hover = "sidebar-row-hover", "Row hover (installs, Docker, Claude Code)", |t| fade(t.card_text, 0.05);
        clock_chip = "clock-chip-border", "Clock's date chip", |t| fade(t.card_text, 0.15);
        sidebar_slider_track = "sidebar-slider-track", "Volume slider track", |t| fade(t.card_text, 0.2);
    }
    "Minimap" {
        focus_ring = "workspace-focus-ring", "Focused window ring", |t| t.accent;
        active_ring = "workspace-active-ring", "Empty active workspace ring", |t| t.card_outline;
        number_fill = "workspace-number-background", "Workspace number", |t| toward(if luminance(t.card_fill) > 0.4 { WHITE } else { BLACK }, t.card_text, 0.36);
        number_text = "workspace-number-text", "Workspace number text", |t| t.card_text;
        drop_fill = "workspace-drop-fill", "Drop target fill", |t| if t.glass { fade(t.card_text, 0.2) } else { CLEAR };
        drop_stroke = "workspace-drop-stroke", "Drop target outline", |t| fade(t.card_text, 0.2);
    }
    "Controls" {
        slider_fill = "slider-fill", "Slider fill", |t| t.control_fill;
        slider_track = "slider-track", "Slider track (panels, settings)", |t| t.control_track;
        toggle_on = "toggle-on", "Toggle on", |t| t.status_good;
        toggle_off = "toggle-off", "Toggle off", |t| if t.light { t.status_danger } else { toward(t.status_danger, WHITE, 0.65) };
        meter_fill = "meter-fill", "Meter fill (system monitor)", |t| t.accent;
        meter_track = "meter-track", "Meter track", |t| fade(t.card_text, 0.15);
    }
    "Panels" {
        today_fill = "today-fill", "Calendar today", |t| t.accent;
        week_fill = "week-fill", "Calendar this week", |t| fade(t.panel_text, 0.06);
        launcher_selected = "launcher-selected", "Launcher selected row", |t| fade(t.panel_text, 0.12);
        dismiss_fill = "notification-close-fill", "Notification dismiss", |t| toward(t.accent, WHITE, 0.75);
        dismiss_hover = "notification-close-hover", "Notification dismiss hover", |t| t.accent;
    }
    "Settings" {
        overlay_tint = "overlay-tint", "Overlay tint (dimmed by Overlay dim)", |t| if t.light { Rgba { r: 0.957, g: 0.953, b: 0.941, a: 1.0 } } else { Rgba { r: 0.063, g: 0.063, b: 0.063, a: 1.0 } };
        menu_card = "menu-card", "Category card", |t| if t.light { fade(t.panel_fill, 0.6) } else { fade(t.panel_text, 0.12) };
        menu_card_hover = "menu-card-hover", "Category card hover", |t| if t.light { fade(t.panel_fill, 0.85) } else { fade(t.panel_text, 0.2) };
        session_lock = "session-lock", "Lock screen", |t| t.status_warning;
        session_sleep = "session-sleep", "Sleep", |t| t.status_special;
        session_restart = "session-restart", "Restart", |t| t.status_good;
        session_power = "session-power", "Power off", |t| t.status_danger;
    }
    "Status" {
        battery_charging = "battery-charging", "Battery charging", |t| t.status_good;
        battery_critical = "battery-critical", "Battery critical (10% or less)", |t| t.status_danger;
        power_eco = "power-eco", "Power mode: Eco", |t| t.status_good;
        power_balanced = "power-balanced", "Power mode: Balanced", |t| t.status_special;
        power_performance = "power-performance", "Power mode: Performance", |t| t.status_warning;
        update_available = "update-available", "Update available", |t| t.accent;
    }
}

/// A font token's first family, unquoted.
pub fn first_family_of(list: &str) -> String {
    first_family(list)
}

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

// ---------- the theme editor's library ----------

fn is_user(id: &str) -> bool {
    user_dir().is_some_and(|d| d.join(format!("{id}.json")).exists())
}

/// A theme drawn from tokens that aren't saved (the editor's live preview).
pub fn from_draft(id: &str, label: &str, glass: bool, tokens: &Tokens) -> Theme {
    from_tokens(id, label.to_string(), glass, tokens)
}

/// One theme in the editor's lists: everything a preview needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub id: String,
    pub label: String,
    pub glass: bool,
    /// From the themes folder rather than bundled.
    pub user: bool,
    pub tokens: Tokens,
}

/// Every pickable theme with its resolved tokens.
pub fn summaries() -> Vec<Summary> {
    available()
        .into_iter()
        .map(|(id, label)| {
            let (glass, tokens, _) = load_tokens(&id);
            Summary { user: is_user(&id), id, label, glass, tokens }
        })
        .collect()
}

/// A theme as the editor sees it: its own fields, not resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    /// None while it's a new theme (saving makes an id from the label).
    pub id: Option<String>,
    pub label: String,
    pub description: String,
    pub glass: bool,
    pub extends: Option<String>,
    pub tokens: Tokens,
    pub user: bool,
    /// The theme's own `"wallpaper"` (empty: none, or the one it extends suggests).
    pub wallpaper: String,
}

fn own_wallpaper(file: &Value) -> String {
    file.get("wallpaper").and_then(Value::as_str).unwrap_or("").to_string()
}

/// The theme's suggested wallpaper: its own `"wallpaper"`, else the nearest one along
/// its `extends` chain (not Unthemed's when Unthemed is only the implicit base).
pub fn wallpaper(id: &str) -> Option<crate::services::wallpaper::Suggestion> {
    let mut seen = Vec::new();
    let mut next = Some(id.to_string());
    while let Some(cur) = next.take() {
        if seen.contains(&cur) || seen.len() > 8 {
            break;
        }
        let file = read_file(&cur)?;
        let own = own_wallpaper(&file);
        if !own.is_empty() {
            let dir = if is_user(&cur) { user_dir() } else { None };
            return crate::services::wallpaper::suggestion(&own, dir.as_deref());
        }
        next = file.get("extends").and_then(Value::as_str).map(str::to_string);
        seen.push(cur);
    }
    None
}

fn own_tokens(file: &Value) -> Tokens {
    match file.get("tokens") {
        Some(Value::Object(t)) => t.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        _ => Tokens::new(),
    }
}

/// One theme's own fields, for editing.
pub fn draft_of(id: &str) -> Option<Draft> {
    let file = read_file(id)?;
    let (glass, _, label) = load_tokens(id);
    Some(Draft {
        id: Some(id.to_string()),
        label,
        description: file.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
        glass,
        extends: file.get("extends").and_then(Value::as_str).map(str::to_string),
        tokens: own_tokens(&file),
        user: is_user(id),
        wallpaper: own_wallpaper(&file),
    })
}

fn slug(label: &str) -> String {
    let s: String = label.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if s.is_empty() { "theme".into() } else { s }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('_') && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// A free id for a new theme called `label` (never a bundled or existing id).
fn new_id(label: &str) -> String {
    let base = slug(label);
    let taken = |id: &str| read_file(id).is_some();
    if !taken(&base) {
        return base;
    }
    (2..).map(|n| format!("{base}-{n}")).find(|id| !taken(id)).unwrap()
}

/// The draft as a theme file (format 2), leaving out an `extends` of `id` itself.
pub fn to_json(draft: &Draft, id: Option<&str>) -> String {
    let mut json = serde_json::Map::new();
    json.insert("format".into(), 2.into());
    json.insert("label".into(), draft.label.trim().into());
    if !draft.description.trim().is_empty() {
        json.insert("description".into(), draft.description.trim().into());
    }
    json.insert("style".into(), if draft.glass { "glass" } else { "solid" }.into());
    if let Some(base) = draft.extends.as_ref().filter(|b| Some(b.as_str()) != id) {
        json.insert("extends".into(), base.clone().into());
    }
    if !draft.wallpaper.trim().is_empty() {
        json.insert("wallpaper".into(), draft.wallpaper.trim().into());
    }
    json.insert("tokens".into(), Value::Object(draft.tokens.iter().map(|(k, v)| (k.clone(), v.clone())).collect()));
    serde_json::to_string_pretty(&Value::Object(json)).unwrap_or_default()
}

/// How a theme someone offers (a theme link) would look: its tokens over its `extends`
/// chain, where the themes it came with (`bases`) come before the ones on this PC.
pub fn preview_offered(file: &Value, bases: &[(String, Value)]) -> Theme {
    let lookup = |id: &str| bases.iter().find(|(b, _)| b == id).map(|(_, v)| v.clone()).or_else(|| read_file(id));
    let mut chain = vec![file.clone()];
    let mut next = file.get("extends").and_then(Value::as_str).map(str::to_string);
    let mut seen = Vec::new();
    while let Some(id) = next.take() {
        if seen.contains(&id) || seen.len() > 8 {
            break;
        }
        let Some(f) = lookup(&id) else { break };
        next = f.get("extends").and_then(Value::as_str).map(str::to_string);
        seen.push(id);
        chain.push(f);
    }
    if !seen.iter().any(|s| s == FALLBACK) {
        chain.extend(read_file(FALLBACK));
    }
    let mut tokens = Tokens::new();
    let mut glass = None;
    for f in chain.iter().rev() {
        if let Some(Value::Object(t)) = f.get("tokens") {
            tokens.extend(t.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        match f.get("style").and_then(Value::as_str) {
            Some("glass") => glass = Some(true),
            Some("solid") => glass = Some(false),
            _ => {}
        }
    }
    let label = file.get("label").and_then(Value::as_str).unwrap_or("Theme").to_string();
    from_tokens("", label, glass.unwrap_or(true), &tokens)
}

/// The wallpaper a theme someone offered suggests: its own, else the one of a theme it
/// extends (from `bases`, then this PC), as written.
pub fn offered_wallpaper(file: &Value, bases: &[(String, Value)]) -> Option<String> {
    let lookup = |id: &str| bases.iter().find(|(b, _)| b == id).map(|(_, v)| v.clone()).or_else(|| read_file(id));
    let mut current = Some(file.clone());
    let mut seen = 0;
    while let Some(f) = current.take() {
        let own = own_wallpaper(&f);
        if !own.trim().is_empty() {
            return Some(own);
        }
        seen += 1;
        if seen > 8 {
            break;
        }
        current = f.get("extends").and_then(Value::as_str).and_then(lookup);
    }
    None
}

/// Save a theme someone offered (a theme link) as a new theme of yours, with the themes
/// it extends that you don't have yet (`bases`, under their own ids). Never overwrites:
/// the theme gets a free id from its label, unless you have this very theme already
/// (the same link opened twice), which it then returns. Returns its id.
pub fn install(file: &Value, bases: &[(String, Value)]) -> Result<String, String> {
    let dir = user_dir().ok_or("no %APPDATA%")?;
    let same = std::fs::read_dir(&dir).into_iter().flatten().flatten().find_map(|e| {
        let path = e.path();
        let id = path.file_stem()?.to_str()?.to_string();
        let mine: Value = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
        (path.extension()? == "json" && mine == *file).then_some(id)
    });
    if let Some(id) = same {
        log::info!("theme link: you have it already, as {id}");
        return Ok(id);
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let write = |id: &str, v: &Value| {
        let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
        std::fs::write(dir.join(format!("{id}.json")), text).map_err(|e| e.to_string())
    };
    for (id, base) in bases {
        if valid_id(id) && read_file(id).is_none() {
            write(id, base)?;
            log::info!("theme link: saved {id} (a theme it extends)");
        }
    }
    let label = file.get("label").and_then(Value::as_str).unwrap_or("Theme");
    let id = new_id(label);
    write(&id, file)?;
    log::info!("theme link: saved {id}");
    Ok(id)
}

/// Save the draft as a user theme and switch to it. Editing a user theme overwrites
/// it; anything else (a bundled theme, a new one) gets a fresh id.
pub fn save(draft: &Draft) -> Result<String, String> {
    if draft.label.trim().is_empty() {
        return Err("Give the theme a name".into());
    }
    let id = match draft.id.as_deref() {
        Some(id) if valid_id(id) && is_user(id) => id.to_string(),
        _ => new_id(&draft.label),
    };
    let dir = user_dir().ok_or("no %APPDATA%")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{id}.json")), to_json(draft, Some(&id)) + "\n").map_err(|e| e.to_string())?;
    log::info!("theme editor: saved {id}");
    crate::config::use_theme(&id)?;
    Ok(id)
}

/// Delete a user theme (bundled ones can't be). If it was in use, fall back to the one
/// it extended, or Unthemed.
pub fn delete(id: &str) -> Result<(), String> {
    if !is_user(id) || !valid_id(id) {
        return Err("Only your own themes can be deleted".into());
    }
    let fallback = read_file(id)
        .and_then(|f| f.get("extends").and_then(Value::as_str).map(str::to_string))
        .filter(|b| b != id && read_file(b).is_some())
        .unwrap_or_else(|| FALLBACK.into());
    std::fs::remove_file(user_dir().ok_or("no %APPDATA%")?.join(format!("{id}.json"))).map_err(|e| e.to_string())?;
    log::info!("theme editor: deleted {id}");
    // Every place that names it: the single theme and both of the light/dark slots.
    let cfg = crate::config::current();
    for (key, used) in [("theme", &cfg.theme), ("appearance.light", &cfg.appearance.light), ("appearance.dark", &cfg.appearance.dark)] {
        if used == id {
            crate::config::set_string(key, &fallback)?;
        }
    }
    Ok(())
}

/// Copy the draft to the clipboard as a theme file (to share it).
pub fn copy(draft: &Draft) -> Result<(), String> {
    crate::services::clipboard::set_text(&to_json(draft, None))
}

/// A theme file from the clipboard, as a new draft (not saved).
pub fn paste() -> Result<Draft, String> {
    let text = crate::services::clipboard::get_text().ok_or("The clipboard has no text")?;
    let not_theme = || "The clipboard doesn't hold a theme".to_string();
    let file: Value = serde_json::from_str(text.trim()).map_err(|_| not_theme())?;
    if !file.get("tokens").is_some_and(Value::is_object) {
        return Err(not_theme());
    }
    let glass = file.get("style").and_then(Value::as_str) != Some("solid");
    Ok(Draft {
        id: None,
        label: file.get("label").and_then(Value::as_str).unwrap_or("Pasted theme").to_string(),
        description: file.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
        glass,
        extends: file.get("extends").and_then(Value::as_str).map(str::to_string),
        tokens: own_tokens(&file),
        user: false,
        wallpaper: own_wallpaper(&file),
    })
}

/// Open the user themes folder (created if needed).
pub fn open_folder() -> Result<(), String> {
    let dir = user_dir().ok_or("no %APPDATA%")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::services::open_uri(&dir.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(pairs: &[(&str, &str)]) -> Tokens {
        pairs.iter().map(|(k, v)| (k.to_string(), Value::String(v.to_string()))).collect()
    }

    #[test]
    fn windows_accent_takes_the_shade_for_the_surface() {
        // No published palette in tests: Windows 11's default blue.
        let light = resolve_keywords(&tokens(&[("panel-fill", "#F3F3F3"), ("accent", "windows"), ("control-fill", "windows"), ("on-accent", "auto")]));
        assert_eq!(light["accent"], Value::from("#0067C0"));
        assert_eq!(light["control-fill"], Value::from("#0067C0"));
        assert_eq!(light["on-accent"], Value::from("#FFFFFF"));
        let dark = resolve_keywords(&tokens(&[("panel-fill", "#202020"), ("accent", "windows"), ("on-accent", "auto")]));
        assert_eq!(dark["accent"], Value::from("#4CC2FF"));
        assert_eq!(dark["on-accent"], Value::from("#000000"));
        // Nothing to resolve: as given.
        let plain = tokens(&[("accent", "#FF0000"), ("text", "auto")]);
        assert_eq!(resolve_keywords(&plain), plain);
    }
}
