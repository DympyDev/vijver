//! Themes. Format 1 (docs/themes.md):
//!
//! ```json
//! { "format": 1, "label": "Mine", "description": "…", "style": "glass" | "solid",
//!   "extends": "hazel", "tokens": { "accent": "#FFB86C" } }
//! ```
//!
//! Bundled themes live in `src-tauri/themes`, user themes in
//! `%APPDATA%\vijver\themes\*.json` (the file name is the id). A theme lists only what it
//! changes: tokens come from `extends` (any other theme, user or bundled), and anything
//! still missing from Daylight, so every theme covers every surface. Ids starting with
//! `_` are hidden from pickers (building blocks for other themes).
//! Published as the `theme` state; the frontend turns tokens into CSS variables.

use crate::{config, paths, state};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tauri::AppHandle;

/// Bundled themes, in picker order.
const BUNDLED: [(&str, &str); 5] = [
    ("daylight", include_str!("../themes/daylight.json")),
    ("hazel", include_str!("../themes/hazel.json")),
    ("wisteria", include_str!("../themes/wisteria.json")),
    ("north", include_str!("../themes/north.json")),
    ("unthemed", include_str!("../themes/unthemed.json")),
];
/// The complete theme every other one falls back to.
const FALLBACK: &str = "daylight";

type Tokens = BTreeMap<String, serde_json::Value>;

#[derive(Debug, Clone, Deserialize)]
struct ThemeFile {
    id: Option<String>,
    label: Option<String>,
    description: Option<String>,
    /// "glass" (translucent cards over the blurred wallpaper) or "solid".
    style: Option<String>,
    /// Pre-format-1 spelling of `style`.
    translucent: Option<bool>,
    extends: Option<String>,
    #[serde(default)]
    tokens: Tokens,
}

impl ThemeFile {
    fn glass(&self) -> Option<bool> {
        match self.style.as_deref() {
            Some("glass") => Some(true),
            Some("solid") => Some(false),
            _ => self.translucent,
        }
    }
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
    pub tokens: Tokens,
    pub user_css: String,
    pub available: Vec<ThemeInfo>,
}

/// One entry in the theme picker: everything needed to draw a preview.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeSummary {
    pub id: String,
    pub label: String,
    pub description: String,
    pub translucent: bool,
    /// From the themes folder rather than bundled.
    pub user: bool,
    pub tokens: Tokens,
}

struct Library {
    /// (id, file, user), bundled first in picker order, then user themes by id.
    files: Vec<(String, ThemeFile, bool)>,
}

impl Library {
    fn load() -> Self {
        let mut files: Vec<(String, ThemeFile, bool)> = BUNDLED
            .iter()
            .map(|(id, json)| (id.to_string(), serde_json::from_str(json).expect("bundled theme"), false))
            .collect();
        let mut user = vec![];
        if let Ok(dir) = std::fs::read_dir(paths::themes_dir()) {
            for entry in dir.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let parsed = std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|s| serde_json::from_str::<ThemeFile>(&s).map_err(|e| e.to_string()));
                match parsed {
                    Ok(file) => {
                        let id = file.id.clone().unwrap_or_else(|| path.file_stem().unwrap().to_string_lossy().into_owned());
                        user.push((id, file, true));
                    }
                    Err(e) => log::warn!("theme {}: {e}", path.display()),
                }
            }
        }
        user.sort_by(|a, b| a.0.cmp(&b.0));
        for (id, file, u) in user {
            // A user theme with a bundled id replaces it.
            files.retain(|(i, _, _)| *i != id);
            files.push((id, file, u));
        }
        Library { files }
    }

    fn get(&self, id: &str) -> Option<&(String, ThemeFile, bool)> {
        self.files.iter().find(|(i, _, _)| i == id)
    }

    /// Glass flag and complete tokens for `id`.
    fn resolve(&self, id: &str, depth: u8) -> Option<(bool, Tokens)> {
        let (_, file, _) = self.get(id)?;
        let base = file.extends.clone().or_else(|| (id != FALLBACK).then(|| FALLBACK.to_string()));
        let (mut glass, mut tokens) = match base {
            Some(b) if depth < 8 && b != id => self.resolve(&b, depth + 1).unwrap_or_default(),
            _ => Default::default(),
        };
        if let Some(g) = file.glass() {
            glass = g;
        }
        tokens.extend(file.tokens.clone());
        Some((glass, tokens))
    }

    fn label(&self, id: &str) -> String {
        self.get(id).and_then(|(_, f, _)| f.label.clone()).unwrap_or_else(|| id.to_string())
    }

    fn visible(&self) -> impl Iterator<Item = &(String, ThemeFile, bool)> {
        self.files.iter().filter(|(id, _, _)| !id.starts_with('_'))
    }
}

pub fn reload(app: &AppHandle) {
    let wanted = config::current(app).theme;
    let lib = Library::load();
    let id = if lib.get(&wanted).is_some() {
        wanted
    } else {
        log::warn!("theme {wanted:?} not found, using {FALLBACK}");
        FALLBACK.to_string()
    };
    let (translucent, tokens) = lib.resolve(&id, 0).unwrap_or_default();
    let available = lib.visible().map(|(id, _, _)| ThemeInfo { id: id.clone(), label: lib.label(id) }).collect();
    let theme = ThemeState {
        label: lib.label(&id),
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

/// Every pickable theme with its resolved tokens (for previews).
#[tauri::command]
pub fn themes_list() -> Vec<ThemeSummary> {
    let lib = Library::load();
    lib.visible()
        .map(|(id, file, user)| {
            let (translucent, tokens) = lib.resolve(id, 0).unwrap_or_default();
            ThemeSummary {
                id: id.clone(),
                label: lib.label(id),
                description: file.description.clone().unwrap_or_default(),
                translucent,
                user: *user,
                tokens,
            }
        })
        .collect()
}

/// Open the user themes folder (created if needed), for adding theme files.
#[tauri::command]
pub fn themes_open_folder() -> Result<(), String> {
    let dir = paths::themes_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::services::open_uri(&dir.to_string_lossy())
}
