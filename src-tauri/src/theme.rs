//! Themes: Pond's five schemes (ported by tools/port-themes.mjs) plus user themes from
//! `%APPDATA%\vijver\themes\*.json`, which may `"extends"` any other theme and override
//! only some tokens. Published as the `theme` state; the frontend turns tokens into CSS
//! variables (`--<token>`).

use crate::{config, paths, state};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tauri::AppHandle;

const BUNDLED: [(&str, &str); 5] = [
    ("unthemed", include_str!("../themes/unthemed.json")),
    ("daylight", include_str!("../themes/daylight.json")),
    ("hazel", include_str!("../themes/hazel.json")),
    ("wisteria", include_str!("../themes/wisteria.json")),
    ("north", include_str!("../themes/north.json")),
];
const FALLBACK: &str = "daylight";

#[derive(Debug, Clone, Deserialize)]
struct ThemeFile {
    id: Option<String>,
    label: Option<String>,
    extends: Option<String>,
    translucent: Option<bool>,
    #[serde(default)]
    tokens: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThemeInfo {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeState {
    pub id: String,
    pub label: String,
    pub translucent: bool,
    pub tokens: BTreeMap<String, serde_json::Value>,
    pub user_css: String,
    pub available: Vec<ThemeInfo>,
}

fn all_files() -> BTreeMap<String, ThemeFile> {
    let mut out = BTreeMap::new();
    for (id, json) in BUNDLED {
        out.insert(id.to_string(), serde_json::from_str(json).expect("bundled theme"));
    }
    if let Ok(dir) = std::fs::read_dir(paths::themes_dir()) {
        for entry in dir.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<ThemeFile>(&s).map_err(|e| e.to_string())) {
                Ok(file) => {
                    let id = file.id.clone().unwrap_or_else(|| path.file_stem().unwrap().to_string_lossy().into_owned());
                    out.insert(id, file);
                }
                Err(e) => log::warn!("theme {}: {e}", path.display()),
            }
        }
    }
    out
}

fn resolve(files: &BTreeMap<String, ThemeFile>, id: &str, depth: u8) -> Option<(bool, BTreeMap<String, serde_json::Value>)> {
    let file = files.get(id)?;
    let (mut translucent, mut tokens) = match &file.extends {
        Some(base) if depth < 8 => resolve(files, base, depth + 1).unwrap_or_default(),
        _ => Default::default(),
    };
    if let Some(t) = file.translucent {
        translucent = t;
    }
    tokens.extend(file.tokens.clone());
    Some((translucent, tokens))
}

pub fn reload(app: &AppHandle) {
    let wanted = config::current(app).theme;
    let files = all_files();
    let id = if files.contains_key(&wanted) {
        wanted
    } else {
        log::warn!("theme {wanted:?} not found, using {FALLBACK}");
        FALLBACK.to_string()
    };
    let (translucent, tokens) = resolve(&files, &id, 0).unwrap_or_default();
    let available = files
        .iter()
        .map(|(id, f)| ThemeInfo { id: id.clone(), label: f.label.clone().unwrap_or_else(|| id.clone()) })
        .collect();
    let theme = ThemeState {
        label: files[&id].label.clone().unwrap_or_else(|| id.clone()),
        id,
        translucent,
        tokens,
        user_css: std::fs::read_to_string(paths::user_css()).unwrap_or_default(),
        available,
    };
    log::info!("theme {} ({} tokens, user.css {} bytes)", theme.id, theme.tokens.len(), theme.user_css.len());
    state::publish(app, "theme", &theme);
}

#[tauri::command]
pub fn theme_set(app: AppHandle, id: String) -> Result<(), String> {
    config::set_string(&app, "theme", &id)
}
