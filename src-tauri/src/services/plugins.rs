//! Third-party widgets: folders in `%APPDATA%\vijver\widgets\<folder>\` with a
//! `widget.json` manifest (docs/widget-api.md). Each runs in a sandboxed iframe on its
//! sidebar card (src/lib/cards/PluginCard.svelte) and reaches Vijver only through the
//! small, permission-checked API its card offers over postMessage; it gets no Tauri IPC.
//!
//! - Discovery: the folder is scanned at start and whenever it changes (config.rs
//!   watches it); valid and broken widgets alike are published as `plugins`.
//! - Files: served under the `vwidget` URL scheme (`http://vwidget.localhost/<id>/…` on
//!   Windows), only from inside the widget's own folder, plus the SDK at `/_sdk/`.
//! - Storage: a small JSON object per widget in `%APPDATA%\vijver\widget-data\<id>.json`.

use crate::{paths, state};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use tauri::http::{Request, Response, StatusCode};
use tauri::AppHandle;

/// The API version this Vijver speaks; manifests declare the one they were written for.
pub const API: u32 = 3;
/// Built-in widget names; a third-party widget can't take one.
const RESERVED: [&str; 13] = [
    "clock", "workspaces", "media", "notifications", "installs", "shortcuts", "stopwatch", "system", "weather", "docker", "claude",
    "sidebar", "widgets",
];
const SDK: &str = include_str!("../../widget-sdk/vijver-widget.js");
/// Most a widget may keep in its storage.
const STORAGE_MAX: usize = 64 * 1024;

#[derive(Deserialize)]
struct Manifest {
    id: String,
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: String,
    api: Option<u32>,
    entry: Option<String>,
    icon: Option<String>,
    height: Option<f64>,
    collapsed: Option<String>,
    #[serde(default)]
    settings: Vec<Value>,
    #[serde(default)]
    permissions: Permissions,
    /// A helper program Vijver keeps running while the widget is shown (API 3).
    backend: Option<Backend>,
    /// An https URL of a small JSON file naming the newest version (plugin_updates.rs).
    updates: Option<String>,
}

/// A widget's background helper: a program on PATH or an .exe in the widget's folder,
/// started in that folder with these arguments; JSON lines over stdin/stdout
/// (plugin_backend.rs).
#[derive(Deserialize, Serialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Backend {
    pub program: String,
    pub args: Vec<String>,
}

impl Backend {
    /// The command line as you'd read it ("powershell -File backend.ps1").
    pub fn display(&self) -> String {
        std::iter::once(self.program.as_str()).chain(self.args.iter().map(String::as_str)).collect::<Vec<_>>().join(" ")
    }
}

#[derive(Deserialize, Serialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Permissions {
    /// May open http(s) links in the browser.
    pub open: bool,
    /// Hosts it may fetch from over https: "api.github.com", or "*.example.com" for
    /// its subdomains. Needs your consent.
    pub fetch: Vec<String>,
    /// Programs it may run (no shell): a name found on PATH ("docker"), or an absolute
    /// path to an .exe. Needs your consent.
    pub exec: Vec<String>,
    /// The manifest's top-level "backend", kept here because consent covers it too.
    #[serde(skip_deserializing)]
    pub backend: Option<Backend>,
}

impl Permissions {
    /// What consent covers, written out; a different list needs consent again.
    pub fn signature(&self) -> String {
        let mut fetch = self.fetch.clone();
        let mut exec = self.exec.clone();
        fetch.sort();
        exec.sort();
        let backend = self.backend.as_ref().map(Backend::display).unwrap_or_default();
        format!("fetch:{}|exec:{}|backend:{backend}", fetch.join(","), exec.join(","))
    }
    pub fn needs_consent(&self) -> bool {
        !self.fetch.is_empty() || !self.exec.is_empty() || self.backend.is_some()
    }
}

/// Why a backend can't be used, if it can't: the program must be a name on PATH or an
/// .exe inside the widget's folder, with at most 32 short arguments.
fn backend_problem(b: &Backend, dir: &Path) -> Option<String> {
    let name = !b.program.is_empty() && b.program.len() <= 64 && b.program.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'));
    let local = inside(&b.program) && b.program.to_ascii_lowercase().ends_with(".exe") && dir.join(&b.program).is_file();
    if !name && !local {
        return Some(format!("\"{}\" isn't a program name or an .exe in the widget's folder", b.program));
    }
    if b.args.len() > 32 || b.args.iter().any(|a| a.len() > 1024 || a.contains('\0')) {
        return Some("at most 32 arguments of 1024 characters".into());
    }
    None
}

fn valid_host(h: &str) -> bool {
    let bare = h.strip_prefix("*.").unwrap_or(h);
    let labels: Vec<&str> = bare.split('.').collect();
    labels.len() >= 2 && labels.iter().all(|l| !l.is_empty() && l.len() <= 63 && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
}

fn valid_program(p: &str) -> bool {
    let name = !p.is_empty() && p.len() <= 64 && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    let path = Path::new(p);
    name || (path.is_absolute() && p.to_ascii_lowercase().ends_with(".exe") && path.is_file())
}

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Plugin {
    /// From the manifest; the folder name when the manifest can't be read.
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    /// The page's URL path ("/<id>/index.html").
    pub entry: String,
    /// The icon's URL path, if it has one.
    pub icon: Option<String>,
    /// Starting height of the expanded card (the widget can change it).
    pub height: f64,
    /// "icon" (Vijver shows the icon and badge when collapsed) or "custom".
    pub collapsed: String,
    /// Settings as declared; the frontend keeps the valid ones (src/lib/cards/widgets.ts).
    pub settings: Vec<Value>,
    pub permissions: Permissions,
    /// "none" (asks for nothing that needs it), "pending" (waiting for your OK) or
    /// "granted" (for exactly this list of permissions).
    pub consent: String,
    pub folder: String,
    /// Where Vijver looks for a newer version, if anywhere.
    pub updates: Option<String>,
    /// Why it can't be used, if it can't.
    pub error: Option<String>,
}

#[derive(Serialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PluginsState {
    pub widgets: Vec<Plugin>,
    pub folder: String,
    /// Bumped on every rescan, so cards reload their frames after a widget changes.
    pub revision: u64,
}

static REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The usable widgets by id, for permission checks.
static USABLE: Mutex<Vec<(String, Plugin)>> = Mutex::new(Vec::new());

/// Every usable widget, for the backend supervisor.
pub fn all_usable() -> Vec<Plugin> {
    USABLE.lock().unwrap().iter().map(|(_, p)| p.clone()).collect()
}

/// The current widgets revision (bumped on every rescan).
pub fn revision() -> u64 {
    REVISION.load(std::sync::atomic::Ordering::Relaxed)
}

/// A usable widget's current manifest entry.
pub fn usable(id: &str) -> Option<Plugin> {
    USABLE.lock().unwrap().iter().find(|(i, _)| i == id).map(|(_, p)| p.clone())
}

/// id → folder of the usable widgets, for serving files.
static FOLDERS: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);

fn plain_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// A path inside the widget folder, written with forward slashes, without `..`.
fn inside(rel: &str) -> bool {
    !rel.is_empty() && Path::new(rel).components().all(|c| matches!(c, Component::Normal(_)))
}

pub fn load(dir: &Path) -> Plugin {
    let folder = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let broken = |error: String| Plugin {
        id: folder.clone(),
        name: folder.clone(),
        version: String::new(),
        description: String::new(),
        author: String::new(),
        entry: String::new(),
        icon: None,
        height: 80.0,
        collapsed: "icon".into(),
        settings: Vec::new(),
        permissions: Permissions::default(),
        consent: "none".into(),
        folder: folder.clone(),
        updates: None,
        error: Some(error),
    };
    let text = match std::fs::read_to_string(dir.join("widget.json")) {
        Ok(t) => t,
        Err(_) => return broken("no widget.json".into()),
    };
    let m: Manifest = match serde_json::from_str(&text) {
        Ok(m) => m,
        Err(e) => return broken(format!("widget.json: {e}")),
    };
    let entry = m.entry.unwrap_or_else(|| "index.html".into());
    let api = m.api.unwrap_or(1);
    let error = if !plain_name(&m.id) {
        Some("the id must be lowercase letters, digits, - or _ (at most 40)".to_string())
    } else if RESERVED.contains(&m.id.as_str()) {
        Some(format!("\"{}\" is a built-in widget's name", m.id))
    } else if api > API {
        Some(format!("written for widget API {api}; this Vijver has API {API}"))
    } else if !inside(&entry) || !dir.join(&entry).is_file() {
        Some(format!("entry \"{entry}\" isn't a file in the widget's folder"))
    } else if let Some(h) = m.permissions.fetch.iter().find(|h| !valid_host(h)) {
        Some(format!("\"{h}\" in permissions.fetch isn't a host name (like api.github.com or *.example.com)"))
    } else if let Some(problem) = m.backend.as_ref().and_then(|b| backend_problem(b, dir)) {
        Some(format!("backend: {problem}"))
    } else if let Some(p) = m.permissions.exec.iter().find(|p| !valid_program(p)) {
        Some(format!("\"{p}\" in permissions.exec isn't a program name or an existing .exe path"))
    } else if m.updates.as_ref().is_some_and(|u| !u.starts_with("https://") || tauri::Url::parse(u).is_err()) {
        Some("\"updates\" must be an https URL".to_string())
    } else {
        None
    };
    let icon = m.icon.filter(|i| inside(i) && dir.join(i).is_file()).map(|i| format!("/{}/{i}", m.id));
    Plugin {
        entry: format!("/{}/{entry}", m.id),
        id: m.id,
        name: m.name.chars().take(40).collect(),
        version: m.version.chars().take(20).collect(),
        description: m.description.chars().take(300).collect(),
        author: m.author.chars().take(60).collect(),
        icon,
        height: m.height.unwrap_or(80.0).clamp(32.0, 480.0),
        collapsed: if m.collapsed.as_deref() == Some("custom") { "custom".into() } else { "icon".into() },
        settings: m.settings,
        consent: if m.permissions.needs_consent() || m.backend.is_some() { "pending".into() } else { "none".into() },
        permissions: Permissions { backend: m.backend, ..m.permissions },
        folder,
        updates: m.updates,
        error,
    }
}

pub fn reload(app: &AppHandle) {
    let dir = paths::widgets_dir();
    let mut widgets: Vec<Plugin> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| load(&e.path()))
        .collect();
    widgets.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    // Two folders with one id: neither is used.
    let mut seen: HashMap<String, usize> = HashMap::new();
    for w in widgets.iter().filter(|w| w.error.is_none()) {
        *seen.entry(w.id.clone()).or_default() += 1;
    }
    for w in widgets.iter_mut() {
        if w.error.is_none() && seen[&w.id] > 1 {
            w.error = Some(format!("another widget folder also uses the id \"{}\"", w.id));
        }
    }
    // Consent you gave, for exactly the permissions each widget asks for now.
    let consent = super::plugin_api::consents();
    for w in widgets.iter_mut().filter(|w| w.consent == "pending") {
        if consent.get(&w.id) == Some(&w.permissions.signature()) {
            w.consent = "granted".into();
        }
    }
    let folders = widgets.iter().filter(|w| w.error.is_none()).map(|w| (w.id.clone(), dir.join(&w.folder))).collect();
    *FOLDERS.lock().unwrap() = Some(folders);
    *USABLE.lock().unwrap() = widgets.iter().filter(|w| w.error.is_none()).map(|w| (w.id.clone(), w.clone())).collect();
    log::info!("widgets: {} found in {}", widgets.len(), dir.display());
    let revision = REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    state::publish(app, "plugins", &PluginsState { widgets, folder: dir.display().to_string(), revision });
}

pub fn init(app: &AppHandle) {
    let _ = std::fs::create_dir_all(paths::widgets_dir());
    reload(app);
}

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        _ => "application/octet-stream",
    }
}

fn respond(status: StatusCode, mime: &str, body: Cow<'static, [u8]>) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        // The page runs in a sandboxed (opaque-origin) frame; module scripts and fonts
        // it loads from here need CORS.
        .header("Access-Control-Allow-Origin", "*")
        .header("Cache-Control", "no-store")
        .body(body)
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(&[])))
}

/// The `vwidget` URL scheme: `/<id>/<path>` from that widget's folder, `/_sdk/…` the SDK.
pub fn serve(request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let not_found = || respond(StatusCode::NOT_FOUND, "text/plain", Cow::Borrowed(b"not found"));
    let path = request.uri().path();
    let decoded = percent_decode(path);
    let mut parts = decoded.trim_start_matches('/').splitn(2, '/');
    let (Some(first), Some(rest)) = (parts.next(), parts.next()) else { return not_found() };
    if first == "_sdk" {
        return if rest == "vijver-widget.js" { respond(StatusCode::OK, "text/javascript; charset=utf-8", Cow::Borrowed(SDK.as_bytes())) } else { not_found() };
    }
    if !inside(rest) {
        return not_found();
    }
    let Some(folder) = FOLDERS.lock().unwrap().as_ref().and_then(|f| f.get(first).cloned()) else { return not_found() };
    let file = folder.join(rest);
    // Belt and braces against links or junctions pointing outside the folder.
    match (file.canonicalize(), folder.canonicalize()) {
        (Ok(f), Ok(root)) if f.starts_with(&root) && f.is_file() => match std::fs::read(&f) {
            Ok(bytes) => respond(StatusCode::OK, mime(&f), Cow::Owned(bytes)),
            Err(_) => not_found(),
        },
        _ => not_found(),
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------- storage ----------

fn storage_path(id: &str) -> Option<PathBuf> {
    plain_name(id).then(|| paths::config_dir().join("widget-data").join(format!("{id}.json")))
}

/// A widget's stored object ({} when it has none).
#[tauri::command]
pub fn plugin_storage_get(id: String) -> Value {
    storage_path(&id).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| Value::Object(Default::default()))
}

/// Replace a widget's stored object (at most 64 KB as JSON).
#[tauri::command]
pub fn plugin_storage_set(id: String, value: Value) -> Result<(), String> {
    let path = storage_path(&id).ok_or("not a widget id")?;
    if !value.is_object() {
        return Err("storage holds an object".into());
    }
    let text = value.to_string();
    if text.len() > STORAGE_MAX {
        return Err("more than 64 KB".into());
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, text).map_err(|e| e.to_string())
}

/// Open the widgets folder (created if needed).
#[tauri::command]
pub fn plugins_open_folder() -> Result<(), String> {
    let dir = paths::widgets_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    super::open_uri(&dir.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_inside() {
        assert!(inside("index.html"));
        assert!(inside("assets/app.js"));
        assert!(!inside("../config.toml"));
        assert!(!inside("a/../../x"));
        assert!(!inside("C:/Windows/win.ini"));
        assert!(!inside(""));
        assert_eq!(percent_decode("/x/a%20b.js"), "/x/a b.js");
        assert_eq!(percent_decode("/x/%2e%2e/y"), "/x/../y");
    }
}
