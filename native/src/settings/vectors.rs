//! Test vectors for the site's theme editor, which runs a TypeScript port of the theme
//! logic (site/src/lib/theme/): the same inputs through theme.rs, derive.rs and
//! palette.rs, written to site/src/lib/theme/vectors.json. The site's own tests check
//! the port against that file, so both stay in step.
//!
//! The test fails when the file is out of date; `VIJVER_WRITE_VECTORS=1 cargo test
//! vectors` writes it again (then run `npm test` in site/).

use serde_json::{Map, Value, json};

use super::{derive, palette};
use crate::theme::Tokens;

fn tokens(json: &str) -> Tokens {
    let v: Value = serde_json::from_str(json).unwrap();
    v["tokens"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn style(json: &str) -> Option<bool> {
    let v: Value = serde_json::from_str(json).unwrap();
    match v.get("style").and_then(Value::as_str) {
        Some("glass") => Some(true),
        Some("solid") => Some(false),
        _ => None,
    }
}

fn object(t: &Tokens) -> Value {
    Value::Object(t.iter().map(|(k, v)| (k.clone(), v.clone())).collect::<Map<_, _>>())
}

/// What the editor shows for complete `input` tokens: the derived per-element tokens,
/// whether it's light, the contrast of each checked pair, and the theme's resolved
/// semantic colours (keywords such as "windows" turned into colours).
fn case(name: &str, input: &Tokens, glass: bool) -> Value {
    let derived = derive::derive(input, glass);
    let resolved = crate::theme::resolve_keywords(input);
    let theme = crate::theme::from_draft(name, name, glass, input);
    let contrast: Map<String, Value> = palette::PAIRS
        .iter()
        .filter_map(|p| palette::contrast(&resolved, p).map(|r| (p.label.to_string(), json!((r * 1000.0).round() / 1000.0))))
        .collect();
    json!({
        "name": name,
        "glass": glass,
        "input": object(input),
        "derived": object(&derived),
        "resolved": object(&resolved),
        "light": theme.light,
        "contrast": contrast,
    })
}

fn vectors() -> Value {
    let base = tokens(include_str!("../../themes/unthemed.json"));
    let mut themes = Vec::new();
    // The bundled themes, each over Unthemed, as the shell loads them.
    for (id, json) in crate::theme::BUNDLED {
        let mut t = base.clone();
        t.extend(tokens(json));
        themes.push(case(id, &t, style(json).unwrap_or(true)));
    }
    // The example themes: over Daylight (Hazel, Wisteria and North extend it), over Unthemed.
    let daylight_json = include_str!("../../../examples/themes/daylight.json");
    let mut daylight = base.clone();
    daylight.extend(tokens(daylight_json));
    for (id, json) in [
        ("daylight", daylight_json),
        ("hazel", include_str!("../../../examples/themes/hazel.json")),
        ("wisteria", include_str!("../../../examples/themes/wisteria.json")),
        ("north", include_str!("../../../examples/themes/north.json")),
        ("linen", include_str!("../../../examples/themes/linen.json")),
    ] {
        let mut t = daylight.clone();
        t.extend(tokens(json));
        themes.push(case(id, &t, style(json).or(style(daylight_json)).unwrap_or(true)));
    }
    // Fill in colours: dark and light backgrounds, glass and solid, an explicit text colour.
    let mut fills = Vec::new();
    for (bg, accent, text) in [
        ("#202020", "#CBA6F7", None),
        ("#FAF8F4", "#6A4BD6", None),
        ("#12324A", "#FFB86B", None),
        ("#E8F0E4", "#2E7D32", None),
        ("#3A1F1A", "#FF8A65", Some("#FFE8D6")),
        ("#F2F2F2", "#0067C0", None),
    ] {
        for glass in [true, false] {
            let out = palette::fill_in(bg, accent, text, glass);
            let mut complete = base.clone();
            complete.extend(out.clone());
            fills.push(json!({
                "background": bg,
                "accent": accent,
                "text": text,
                "glass": glass,
                "out": object(&out),
                "theme": case(&format!("fill {bg} {accent}"), &complete, glass),
            }));
        }
    }
    json!({
        "note": "Written by native/src/settings/vectors.rs (VIJVER_WRITE_VECTORS=1 cargo test vectors). Don't edit.",
        "semantic": derive::SEMANTIC.iter().map(|g| json!({
            "name": g.name,
            "tokens": g.tokens.iter().map(|m| m.token).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "elements": crate::theme::ELEMENTS.iter().map(|(group, tokens)| json!({
            "name": group,
            "tokens": tokens.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "themes": themes,
        "fills": fills,
    })
}

#[test]
fn site_theme_vectors_are_current() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../site/src/lib/theme/vectors.json");
    let now = serde_json::to_string_pretty(&vectors()).unwrap() + "\n";
    if std::env::var_os("VIJVER_WRITE_VECTORS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &now).unwrap();
        return;
    }
    let saved = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(saved == now, "site/src/lib/theme/vectors.json is out of date: run `VIJVER_WRITE_VECTORS=1 cargo test vectors` in native/, then `npm test` in site/");
}
