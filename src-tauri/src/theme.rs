//! Themes. Format 2 (docs/themes.md):
//!
//! ```json
//! { "format": 2, "label": "Mine", "description": "…", "style": "glass" | "solid",
//!   "extends": "hazel", "tokens": { "accent": "#FFB86C" } }
//! ```
//!
//! Bundled themes live in `src-tauri/themes`, user themes in
//! `%APPDATA%\vijver\themes\*.json` (the file name is the id). A theme lists only what it
//! changes: tokens come from `extends` (any other theme, user or bundled), and anything
//! still missing from Daylight, so every theme covers every surface. Ids starting with
//! `_` are hidden from pickers (building blocks for other themes).
//! Published as the `theme` state; the frontend derives the per-element tokens from the
//! semantic ones (src/lib/theme/derive.ts) and turns them into CSS variables.

use crate::{config, paths, state};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tauri::AppHandle;

/// A light colour (a light theme's panels): the same rule as `isLight` in
/// src/lib/theme/derive.ts (relative luminance above 0.4, alpha ignored).
fn is_light(color: &str) -> bool {
    let c = color.trim();
    let rgb: Option<[f64; 3]> = if let Some(hex) = c.strip_prefix('#') {
        let hex: String = if hex.len() == 3 || hex.len() == 4 { hex.chars().flat_map(|ch| [ch, ch]).collect() } else { hex.to_string() };
        let n = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).map(f64::from);
        Some([n(0), n(2), n(4)]).and_then(|[r, g, b]| Some([r?, g?, b?]))
    } else if let Some(inner) = c.strip_prefix("rgba(").or_else(|| c.strip_prefix("rgb(")) {
        let parts: Vec<f64> = inner
            .trim_end_matches(')')
            .split(|ch: char| ch == ',' || ch == '/' || ch.is_whitespace())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse().ok())
            .collect();
        (parts.len() >= 3).then(|| [parts[0], parts[1], parts[2]])
    } else {
        None
    };
    let Some([r, g, b]) = rgb else { return false };
    let lin = |v: f64| {
        let s = v / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b) > 0.4
}

/// Bundled themes, in picker order.
const BUNDLED: [(&str, &str); 6] = [
    ("daylight", include_str!("../themes/daylight.json")),
    ("hazel", include_str!("../themes/hazel.json")),
    ("wisteria", include_str!("../themes/wisteria.json")),
    ("north", include_str!("../themes/north.json")),
    ("linen", include_str!("../themes/linen.json")),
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
    let (mut translucent, mut tokens) = lib.resolve(&id, 0).unwrap_or_default();
    // The theme editor's unsaved draft, shown everywhere while it's open.
    if let Some((glass, draft)) = PREVIEW.lock().unwrap().clone() {
        translucent = glass;
        tokens = draft;
    }
    let radius = tokens.get("panel-radius").and_then(serde_json::Value::as_f64).unwrap_or(8.0);
    crate::shell::floating::set_corners(app, radius);
    let panel = tokens.get("panel-fill").and_then(serde_json::Value::as_str).unwrap_or("");
    crate::shell::floating::set_light(app, is_light(panel));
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

// ---------- theme editor ----------

/// The editor's live draft (glass, complete tokens); None when nothing is being edited.
static PREVIEW: std::sync::Mutex<Option<(bool, Tokens)>> = std::sync::Mutex::new(None);

/// A theme as the editor sees it: its own fields, not resolved.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeDraft {
    /// None when saving a new theme (an id is made from the label).
    pub id: Option<String>,
    pub label: String,
    #[serde(default)]
    pub description: String,
    /// "glass" | "solid"
    pub style: String,
    pub extends: Option<String>,
    #[serde(default)]
    pub tokens: Tokens,
    #[serde(default)]
    pub user: bool,
}

/// Show `tokens` (complete) everywhere without saving; None goes back to the saved theme.
#[tauri::command]
pub fn theme_preview(app: AppHandle, tokens: Option<Tokens>, translucent: Option<bool>) {
    *PREVIEW.lock().unwrap() = tokens.map(|t| (translucent.unwrap_or(true), t));
    reload(&app);
}

/// One theme's own fields, for editing.
#[tauri::command]
pub fn theme_file(id: String) -> Option<ThemeDraft> {
    let lib = Library::load();
    let (_, file, user) = lib.get(&id)?;
    let (glass, _) = lib.resolve(&id, 0)?;
    Some(ThemeDraft {
        id: Some(id.clone()),
        label: lib.label(&id),
        description: file.description.clone().unwrap_or_default(),
        style: if glass { "glass" } else { "solid" }.into(),
        extends: file.extends.clone(),
        tokens: file.tokens.clone(),
        user: *user,
    })
}

fn slug(label: &str) -> String {
    let s: String = label
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if s.is_empty() { "theme".into() } else { s }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('_') && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn write_user_theme(draft: &ThemeDraft, id: &str) -> Result<(), String> {
    let mut json = serde_json::Map::new();
    json.insert("format".into(), 2.into());
    json.insert("label".into(), draft.label.trim().into());
    if !draft.description.trim().is_empty() {
        json.insert("description".into(), draft.description.trim().into());
    }
    json.insert("style".into(), if draft.style == "solid" { "solid" } else { "glass" }.into());
    if let Some(base) = draft.extends.as_ref().filter(|b| b.as_str() != id) {
        json.insert("extends".into(), base.clone().into());
    }
    json.insert("tokens".into(), serde_json::to_value(&draft.tokens).map_err(|e| e.to_string())?);
    let dir = paths::themes_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(json)).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{id}.json")), text + "\n").map_err(|e| e.to_string())
}

/// A free id for a new theme called `label` (never a bundled or existing id).
fn new_id(lib: &Library, label: &str) -> String {
    let base = slug(label);
    let taken = |id: &str| lib.get(id).is_some() || BUNDLED.iter().any(|(b, _)| *b == id);
    if !taken(&base) {
        return base;
    }
    (2..).map(|n| format!("{base}-{n}")).find(|id| !taken(id)).unwrap()
}

/// Save the editor's draft as a user theme and switch to it. Editing a user theme
/// overwrites it; anything else (a bundled theme, a new one) gets a fresh id.
#[tauri::command]
pub fn theme_save(app: AppHandle, draft: ThemeDraft) -> Result<String, String> {
    if draft.label.trim().is_empty() {
        return Err("give the theme a name".into());
    }
    let lib = Library::load();
    let id = match draft.id.as_deref() {
        Some(id) if valid_id(id) && lib.get(id).is_some_and(|(_, _, user)| *user) => id.to_string(),
        _ => new_id(&lib, &draft.label),
    };
    write_user_theme(&draft, &id)?;
    *PREVIEW.lock().unwrap() = None;
    log::info!("theme editor: saved {id}");
    config::set_string(&app, "theme", &id)?;
    reload(&app); // in case the config already pointed at it
    Ok(id)
}

/// Delete a user theme (bundled ones can't be). If it was in use, fall back to the one
/// it extended, or Daylight.
#[tauri::command]
pub fn theme_delete(app: AppHandle, id: String) -> Result<(), String> {
    let lib = Library::load();
    let (_, file, user) = lib.get(&id).ok_or("no such theme")?;
    if !*user || !valid_id(&id) {
        return Err("only your own themes can be deleted".into());
    }
    let fallback = file.extends.clone().filter(|b| lib.get(b).is_some()).unwrap_or_else(|| FALLBACK.into());
    std::fs::remove_file(paths::themes_dir().join(format!("{id}.json"))).map_err(|e| e.to_string())?;
    log::info!("theme editor: deleted {id}");
    if config::current(&app).theme == id {
        config::set_string(&app, "theme", &fallback)?;
    }
    reload(&app);
    Ok(())
}

/// Copy a theme to the clipboard as a theme JSON file (to share it).
#[tauri::command]
pub fn theme_copy(draft: ThemeDraft) -> Result<(), String> {
    let mut json = serde_json::json!({
        "format": 2,
        "label": draft.label,
        "description": draft.description,
        "style": draft.style,
        "tokens": draft.tokens,
    });
    if let Some(base) = draft.extends {
        json["extends"] = base.into();
    }
    let text = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
    crate::services::clipboard::set_text(&text)
}

/// Read a theme JSON from the clipboard for the editor (not saved yet).
#[tauri::command]
pub fn theme_paste() -> Result<ThemeDraft, String> {
    let text = crate::services::clipboard::get_text().ok_or("the clipboard has no text")?;
    let file: ThemeFile = serde_json::from_str(text.trim()).map_err(|_| "the clipboard doesn't hold a theme".to_string())?;
    Ok(ThemeDraft {
        id: None,
        label: file.label.clone().unwrap_or_else(|| "Pasted theme".into()),
        description: file.description.clone().unwrap_or_default(),
        style: if file.glass().unwrap_or(true) { "glass" } else { "solid" }.into(),
        extends: file.extends.clone(),
        tokens: file.tokens,
        user: false,
    })
}

/// Open the user themes folder (created if needed), for adding theme files.
#[tauri::command]
pub fn themes_open_folder() -> Result<(), String> {
    let dir = paths::themes_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::services::open_uri(&dir.to_string_lossy())
}
