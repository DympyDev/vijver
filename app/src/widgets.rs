//! Third-party widgets, natively: a folder with `widget.json` and one TSX module.
//!
//! - **Compiled by Vijver**: `nsh_bundler::compile_module` turns `index.tsx` into the
//!   module NSH runs (TypeScript removed, JSX compiled), in-process: no Node, no
//!   build step for widget authors, and imports are checked against the UI sets
//!   Vijver serves (`nsh`, `nsh/base`, `vijver/ui`).
//! - **Sandboxed**: each widget runs in an NSH `AppView` of its own: its own QuickJS VM
//!   with NSH's limits (heap, time per call, nodes), release hardening (no `eval`),
//!   and only the capabilities its manifest declares (`network.hosts`, `openUrl`, …),
//!   enforced natively. Its `Storage` is its own (per-widget app id and data folder).
//! - **Themed**: Vijver's semantic tokens are the widget's theme (`token("card-text")`),
//!   updated live when the theme changes; `vijver/ui` gives it the sidebar's controls.
//! - **Placed**: the AppView is a child window of the sidebar, laid over the card's
//!   slot and moved when the slot moves. NSH draws child views opaque, so the card
//!   is drawn by the widget on an opaque mix of the card colour (see docs).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use nsh_core::element::description::SetDescription;
use nsh_core::prelude::*;
use nsh_platform_windows::{AppOptions, AppView, Bundle, Limits};
use serde_json::{Value, json};
use windows::Win32::Foundation::HWND;

use crate::theme::Theme;
use crate::ui::*;

/// A widget found on disk, compiled.
#[derive(Clone)]
pub struct Widget {
    pub dir: PathBuf,
    pub manifest: Value,
    pub code: Result<String, String>,
}

/// Where widgets are, in order: the user's installed widgets, then, in a debug build,
/// the repo's examples (a release build runs without the repo).
pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![crate::paths::widgets_dir()];
    if cfg!(debug_assertions) {
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/widgets"));
    }
    dirs
}

/// The UI sets widgets may import: NSH's and `vijver/ui`.
pub fn ui_sets() -> Vec<Registry> {
    vec![nsh_base::registry(), crate::registry()]
}

/// The module a widget's `entry` names (`index.tsx` when it names none).
pub fn entry_name(manifest: &Value) -> &str {
    manifest.get("entry").and_then(Value::as_str).unwrap_or("index.tsx")
}

/// A path in a widget's manifest that stays in its folder: only folder and file names
/// (`panel.tsx`, `src/panel.tsx`), no `..`, and none of Windows' other ways out that
/// aren't "absolute" to Rust: `\Windows\x.tsx` (the drive's root) or `D:x.tsx` (another
/// drive's current folder).
pub fn inside_folder(path: &str) -> bool {
    !path.is_empty() && std::path::Path::new(path).components().all(|c| matches!(c, std::path::Component::Normal(_)))
}

/// A `.tsx` or `.jsx` module at `path` inside `dir`.
fn module_in(dir: &std::path::Path, path: &str) -> bool {
    (path.ends_with(".tsx") || path.ends_with(".jsx")) && inside_folder(path) && dir.join(path).is_file()
}

/// The TSX module a widget folder runs, if it's there: [`entry_name`], a `.tsx` or
/// `.jsx` file in the folder.
pub fn entry_of(dir: &std::path::Path, manifest: &Value) -> Option<String> {
    let entry = entry_name(manifest);
    module_in(dir, entry).then(|| entry.to_string())
}

/// Optional flyout panel declared by `"panel"` in `widget.json`:
/// `"panel": "panel.tsx"` or `"panel": { "entry": "panel.tsx", "width": 360, "height": 420 }`.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelSpec {
    pub entry: String,
    pub width: f32,
    pub height: f32,
}

pub const MIN_PANEL_WIDTH: f32 = 200.0;
pub const MAX_PANEL_WIDTH: f32 = 640.0;
pub const MIN_PANEL_HEIGHT: f32 = 120.0;
pub const MAX_PANEL_HEIGHT: f32 = 680.0;

pub fn panel_of(dir: &std::path::Path, manifest: &Value) -> Result<Option<PanelSpec>, String> {
    let Some(v) = manifest.get("panel") else { return Ok(None) };
    if v.is_null() {
        return Ok(None);
    }
    let (entry, width, height) = match v {
        Value::String(s) => (s.as_str(), 340.0f32, 380.0f32),
        Value::Object(map) => {
            let entry = map.get("entry").and_then(Value::as_str).unwrap_or("panel.tsx");
            let width = map.get("width").and_then(Value::as_f64).unwrap_or(340.0) as f32;
            let height = map.get("height").and_then(Value::as_f64).unwrap_or(380.0) as f32;
            (entry, width, height)
        }
        _ => return Err("\"panel\" should be a .tsx file name or { entry, width, height }".into()),
    };
    if !module_in(dir, entry) {
        return Err(format!("panel \"{entry}\" isn't a .tsx or .jsx file in the widget's folder"));
    }
    Ok(Some(PanelSpec {
        entry: entry.to_string(),
        width: width.clamp(MIN_PANEL_WIDTH, MAX_PANEL_WIDTH).round(),
        height: height.clamp(MIN_PANEL_HEIGHT, MAX_PANEL_HEIGHT).round(),
    }))
}

/// The NSH capabilities a widget gets: the `capabilities` it declares, and from its
/// `permissions`: `open` (needs no consent) and, once you've allowed them, the
/// `fetch` hosts.
fn declared_capabilities(manifest: &Value, granted: bool) -> Value {
    let mut caps = match manifest.get("capabilities") {
        Some(Value::Object(c)) => c.clone(),
        _ => serde_json::Map::new(),
    };
    // The network only with your OK (below), whatever the manifest declares.
    caps.remove("network");
    let permissions = manifest.get("permissions");
    if permissions.and_then(|p| p.get("open")).and_then(Value::as_bool) == Some(true) && !caps.contains_key("openUrl") {
        caps.insert("openUrl".into(), json!({ "schemes": ["https", "http"] }));
    }
    let asks = Asks::of(manifest);
    if granted && !asks.fetch.is_empty() {
        caps.insert("network".into(), json!({ "hosts": asks.fetch }));
    }
    Value::Object(caps)
}

// ---------- consent (any thread) ----------

/// What a widget asks for that needs your OK: `permissions.fetch`, `permissions.exec`
/// and `backend`, with `capabilities.network` hosts counted as fetch.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Asks {
    pub fetch: Vec<String>,
    pub exec: Vec<String>,
    /// The backend's command line ("powershell -File backend.ps1").
    pub backend: Option<String>,
}

impl Asks {
    pub fn of(manifest: &Value) -> Asks {
        let strings = |v: Option<&Value>| -> Vec<String> {
            v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
        };
        let mut fetch = strings(manifest.pointer("/permissions/fetch"));
        for h in strings(manifest.pointer("/capabilities/network/hosts")) {
            if !fetch.contains(&h) {
                fetch.push(h);
            }
        }
        let backend = manifest.get("backend").and_then(|b| {
            let program = b.get("program")?.as_str()?;
            Some(std::iter::once(program.to_string()).chain(strings(b.get("args"))).collect::<Vec<_>>().join(" "))
        });
        Asks { fetch, exec: strings(manifest.pointer("/permissions/exec")), backend }
    }

    pub fn is_empty(&self) -> bool {
        self.fetch.is_empty() && self.exec.is_empty() && self.backend.is_none()
    }

    /// What consent covers, as `widget-consent.json` stores it (keep the format: a
    /// change asks everyone again); a different list needs it again.
    pub fn signature(&self) -> String {
        let (mut fetch, mut exec) = (self.fetch.clone(), self.exec.clone());
        fetch.sort();
        exec.sort();
        format!("fetch:{}|exec:{}|backend:{}", fetch.join(","), exec.join(","), self.backend.clone().unwrap_or_default())
    }
}

/// A widget's id, as consent knows it: the manifest's, else its folder.
pub fn widget_id(name: &str, manifest: &Value) -> String {
    manifest.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(name).to_string()
}

/// The consent you gave: widget id → the signature you allowed (`widget-consent.json`),
/// published as `widget-consents`.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Consents(pub std::collections::BTreeMap<String, String>);

fn consent_path() -> PathBuf {
    crate::paths::config_dir().join("widget-consent.json")
}

/// Read `widget-consent.json` again and publish it (at start, and when it changes).
pub fn publish_consents() {
    let all = std::fs::read_to_string(consent_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    crate::hub::publish("widget-consents", &Consents(all));
}

static CONSENT_EDIT: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Imported settings may activate installed helpers with different arguments or
/// settings. Withdraw the affected grants before publishing the new layout.
pub fn with_import_permissions<T>(cfg: &crate::config::Config, commit: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _guard = CONSENT_EDIT.lock().unwrap();
    let path = consent_path();
    let before = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return commit(),
        Err(e) => return Err(e.to_string()),
    };
    let mut grants: Consents = Consents(serde_json::from_slice(&before).map_err(|e| e.to_string())?);
    let sidebar = &cfg.sidebar;
    let names = sidebar.cards.iter().chain(&sidebar.bottom)
        .chain(sidebar.profiles.values().flat_map(|l| l.cards.iter().chain(&l.bottom)))
        .chain(cfg.widgets.keys());
    let original = grants.0.len();
    for name in names {
        grants.0.remove(name);
        if inside_folder(name) && let Some(manifest) = manifest_of(name) {
            grants.0.remove(&widget_id(name, &manifest));
            grants.0.remove(&consent_key(name, &manifest));
        }
    }
    if grants.0.len() == original { return commit(); }
    let bytes = serde_json::to_vec_pretty(&grants.0).map_err(|e| e.to_string())?;
    crate::paths::write_atomic(&path, &bytes, true).map_err(|e| e.to_string())?;
    crate::hub::publish("widget-consents", &grants);
    let result = commit();
    if let Err(reason) = &result {
        if std::fs::read(&path).ok().as_ref() == Some(&bytes) {
            crate::paths::write_atomic(&path, &before, true)
                .map_err(|e| format!("{reason}. Couldn't restore widget permissions. {e}"))?;
        }
        publish_consents();
    }
    result
}

/// Allow a widget's current permissions (`Some(signature)`) or withdraw them.
pub fn set_consent(id: &str, allow: Option<String>) -> Result<(), String> {
    let _guard = CONSENT_EDIT.lock().unwrap();
    let mut all: std::collections::BTreeMap<String, String> = match std::fs::read_to_string(consent_path()) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string())?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
        Err(e) => return Err(e.to_string()),
    };
    match allow {
        Some(signature) => all.insert(id.to_string(), signature),
        None => all.remove(id),
    };
    crate::paths::write_atomic(&consent_path(), &serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?, true).map_err(|e| e.to_string())?;
    log::info!("widgets: {} {id}", if all.contains_key(id) { "allowed" } else { "withdrew consent for" });
    crate::hub::publish("widget-consents", &Consents(all));
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Consent {
    /// It asks for nothing that needs it.
    None,
    /// Waiting for your OK (or it asks for more than you allowed).
    Pending,
    /// Allowed, for exactly what it asks for now.
    Granted,
}

/// Development links have their own grants. Unlinking restores the installed
/// widget's approval, even when both manifests use the same id.
pub fn consent_key(name: &str, manifest: &Value) -> String {
    let id = widget_id(name, manifest);
    match crate::services::widget_dev::dir_of(name) {
        Some(dir) => format!("dev:{}:{id}", dir.display()),
        None => id,
    }
}

pub fn approval(name: &str, manifest: &Value) -> Result<String, String> {
    let asks = Asks::of(manifest);
    if asks.backend.is_none() { return Ok(asks.signature()); }
    let (dir, live) = locate(name).ok_or("widget not found")?;
    if &live != manifest { return Err("Widget changed. Reopen its settings.".into()); }
    crate::services::widget_backend::approval_in(&dir, manifest)
}

pub fn consent_of(name: &str, manifest: &Value, consents: &Consents) -> Consent {
    let asks = Asks::of(manifest);
    if asks.is_empty() {
        Consent::None
    } else if consents.0.get(&consent_key(name, manifest)).is_some_and(|saved| approval(name, manifest).as_ref() == Ok(saved)) {
        Consent::Granted
    } else {
        Consent::Pending
    }
}

/// A widget's folder and manifest (the one [`find`] runs), without compiling it.
pub fn manifest_of(name: &str) -> Option<Value> {
    locate(name).map(|(_, m)| m)
}

/// Where a widget may be, in order: the folder it's linked from for development
/// (`widget_dev`), then its folder in each of [`search_dirs`].
fn candidates(name: &str) -> Vec<PathBuf> {
    crate::services::widget_dev::dir_of(name).into_iter().chain(search_dirs().into_iter().map(|d| d.join(name))).collect()
}

/// A widget's folder and manifest: the first of [`candidates`] with a `widget.json`.
pub fn locate(name: &str) -> Option<(PathBuf, Value)> {
    candidates(name).into_iter().find_map(|dir| {
        let manifest = std::fs::read_to_string(dir.join("widget.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok())?;
        Some((dir, manifest))
    })
}

fn file_stamp(path: &std::path::Path) -> Option<(u64, u128)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some((meta.len(), mtime))
}

fn compile_cached(name: &str, dir: &std::path::Path, entry: &str, is_panel: bool) -> Result<String, String> {
    static COMPILED: std::sync::LazyLock<std::sync::Mutex<HashMap<(PathBuf, String, bool, u64, u128), Result<String, String>>>> =
        std::sync::LazyLock::new(Default::default);
    let stamp = file_stamp(&dir.join(entry));
    if let Some((len, mtime)) = stamp {
        let cache_key = (dir.to_path_buf(), entry.to_string(), is_panel, len, mtime);
        if let Some(cached) = COMPILED.lock().unwrap().get(&cache_key).cloned() {
            return cached;
        }
        let started = std::time::Instant::now();
        let code = if is_panel { compile_panel(dir, entry) } else { compile(dir, entry) };
        log::info!("widget {name}: compiled {} in {:?}", dir.join(entry).display(), started.elapsed());
        let mut map = COMPILED.lock().unwrap();
        map.retain(|(d, e, p, _, _), _| !(d == dir && e == entry && *p == is_panel));
        map.insert(cache_key, code.clone());
        return code;
    }
    if is_panel { compile_panel(dir, entry) } else { compile(dir, entry) }
}

pub fn find(name: &str) -> Option<Widget> {
    let (dir, manifest) = locate(name)?;
    let code = match entry_of(&dir, &manifest) {
        Some(entry) => compile_cached(name, &dir, &entry, false),
        None => Err(format!("{} isn't a .tsx or .jsx file in {}", entry_name(&manifest), dir.display())),
    };
    Some(Widget { dir, manifest, code })
}

fn ui_set_descriptions() -> &'static [SetDescription] {
    static SETS: std::sync::OnceLock<Vec<SetDescription>> = std::sync::OnceLock::new();
    SETS.get_or_init(|| ui_sets().iter().map(SetDescription::from).collect())
}

/// The widget folder's TSX module `entry`, compiled as Vijver runs it (in its frame);
/// the error as text with a code frame otherwise. `vijver widget check` uses it too.
pub fn compile(dir: &std::path::Path, entry: &str) -> Result<String, String> {
    let src = std::fs::read_to_string(dir.join(entry)).map_err(|e| format!("{entry}: {e}"))?;
    let src = with_frame_bg(&src, "card-fill")?;
    nsh_bundler::compile_module(entry, &src, ui_set_descriptions())
}

/// Compile a widget's panel module (mounted over `panel-fill`).
pub fn compile_panel(dir: &std::path::Path, entry: &str) -> Result<String, String> {
    let src = std::fs::read_to_string(dir.join(entry)).map_err(|e| format!("{entry}: {e}"))?;
    let src = with_frame_bg(&src, "panel-fill")?;
    nsh_bundler::compile_module(entry, &src, ui_set_descriptions())
}

/// A widget module exports its component as its default export; Vijver mounts it, in
/// a frame it owns: the card's colour behind it (NSH clears child views to white or
/// black), the full size of the card.
///
/// The default export is found at the start of a line, outside comments: a named
/// function (`export default function Counter() {…}`) stays a declaration and is
/// mounted by its name; anything else (`export default Counter;`, an arrow or an
/// anonymous function) becomes a constant Vijver mounts.
#[cfg(test)]
fn with_frame(src: &str) -> Result<String, String> {
    with_frame_bg(src, "card-fill")
}

fn with_frame_bg(src: &str, bg_token: &str) -> Result<String, String> {
    const MARK: &str = "export default ";
    let mut at = None;
    let mut offset = 0;
    let mut in_block_comment = false;
    for line in src.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if in_block_comment || trimmed.starts_with("/*") {
            in_block_comment = !line.contains("*/");
        } else if trimmed.starts_with(MARK) {
            at = Some(offset + (line.len() - trimmed.len()));
            break;
        }
        offset += line.len();
    }
    let at = at.ok_or("a widget exports its component: `export default function MyWidget() { … }`")?;
    let rest = &src[at + MARK.len()..];
    let named: Option<String> = rest
        .strip_prefix("function ")
        .map(|r| r.trim_start().chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect::<String>())
        .filter(|n| !n.is_empty());
    let (body, name) = match named {
        // `export default function Counter` → `function Counter`, mounted as Counter.
        Some(name) => (format!("{}{rest}", &src[..at]), name),
        // `export default <expression>` → `const __VijverWidget = <expression>`.
        None => (format!("{}const __VijverWidget = {rest}", &src[..at]), "__VijverWidget".to_string()),
    };
    Ok(format!(
        "{body}\n\n// Added by Vijver: the widget's frame.\n\
         import {{ mount as __mount, View as __View, token as __token }} from \"nsh\";\n\
         __mount(() => <__View style={{{{ flex: 1, backgroundColor: __token(\"{bg_token}\") }}}}><{name} /></__View>);\n"
    ))
}

/// The widget's theme: Vijver's semantic tokens as NSH theme overrides, plus the
/// shadcn names NSH's own components use, mapped onto them.
pub fn theme_json(t: &Theme) -> String {
    let hex = |c: Rgba| {
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b), b(c.a))
    };
    // Child views are opaque: the card colour over a base stands in for glass. The base
    // is what a see-through card most likely shows through: dark behind a dark card, a
    // pale grey (Windows 11's light window colour) behind a light one, so a light glass
    // card stays light instead of turning mid-grey.
    let light_card = crate::theme::luminance(Rgba { a: 1.0, ..t.card_fill }) > 0.4;
    let base = if light_card { Rgba { r: 0.953, g: 0.953, b: 0.953, a: 1.0 } } else { Rgba { r: 0.07, g: 0.07, b: 0.08, a: 1.0 } };
    let over = |c: Rgba| Rgba { r: base.r + (c.r - base.r) * c.a, g: base.g + (c.g - base.g) * c.a, b: base.b + (c.b - base.b) * c.a, a: 1.0 };
    let card = over(t.card_fill);
    let light_panel = crate::theme::luminance(Rgba { a: 1.0, ..t.panel_fill }) > 0.4;
    let panel_base = if light_panel { Rgba { r: 0.953, g: 0.953, b: 0.953, a: 1.0 } } else { Rgba { r: 0.07, g: 0.07, b: 0.08, a: 1.0 } };
    let panel = Rgba {
        r: panel_base.r + (t.panel_fill.r - panel_base.r) * t.panel_fill.a,
        g: panel_base.g + (t.panel_fill.g - panel_base.g) * t.panel_fill.a,
        b: panel_base.b + (t.panel_fill.b - panel_base.b) * t.panel_fill.a,
        a: 1.0,
    };
    let vars = json!({
        "background": hex(card),
        "foreground": hex(t.card_text),
        "card": hex(card),
        "card-foreground": hex(t.card_text),
        "primary": hex(t.accent),
        "primary-foreground": hex(t.on_accent),
        "muted-foreground": hex(fade(t.card_text, 0.6)),
        "border": hex(t.card_outline),
        "radius": format!("{}px", t.card_radius),
        "font-sans": t.font,
        "font": t.font,
        "font-display": t.font_display,
        "font-clock": t.font_clock,
        "text": hex(t.text),
        "accent": hex(t.accent),
        "on-accent": hex(t.on_accent),
        "card-fill": hex(card),
        "card-text": hex(t.card_text),
        "card-outline": hex(t.card_outline),
        "card-control": hex(t.card_control),
        "card-control-hover": hex(t.card_control_hover),
        "card-control-selected": hex(t.card_control_selected),
        "card-radius": t.card_radius,
        "panel-fill": hex(panel),
        "panel-text": hex(t.panel_text),
        "panel-outline": hex(t.panel_outline),
        "panel-radius": t.panel_radius,
        "control-roundness": t.control_roundness,
        "status-good": hex(t.status_good),
        "status-warning": hex(t.status_warning),
        "status-caution": hex(t.status_caution),
        "status-danger": hex(t.status_danger),
        "status-special": hex(t.status_special),
        // vijver/ui's Toggle: the knob and the mark on it, as Settings draws them.
        "toggle-on": hex(t.el.toggle_on),
        "toggle-off": hex(t.el.toggle_off),
        "toggle-on-mark": hex(crate::ui::deep(t.el.toggle_on)),
        "toggle-off-mark": hex(crate::ui::deep(t.el.toggle_off)),
    });
    json!({ "cssVars": { "theme": vars } }).to_string()
}

// ---------- the AppViews (main thread) ----------

thread_local! {
    /// Live widget views by instance (`name@sidebar hwnd`), on the UI thread.
    static VIEWS: RefCell<HashMap<String, Rc<AppView>>> = RefCell::new(HashMap::new());
}

/// What a widget's view starts with: left by its card or panel for the component that
/// hosts it (widget_host.rs).
pub struct Start {
    /// Unique per-mount view key (`name@sidebar#seq.rev` or `name@panel#seq`), used in
    /// `VIEWS` and `HOSTS` so an outgoing card's `stop()` never touches a newly mounted one.
    pub key: String,
    /// Stable slot identity (`name@sidebar` or `name@panel`) for badges, heights and anchors.
    pub instance: String,
    /// The sidebar's window, which takes the keyboard for the view's fields (0 for a panel).
    pub sidebar: isize,
    pub name: String,
    pub is_panel: bool,
    code: String,
    capabilities: Option<String>,
    settings: Value,
    state: Option<Value>,
    theme: String,
    /// It shows (`host.params.visible`): a card in a collapsed sidebar doesn't.
    visible: bool,
}

#[derive(Clone, Copy)]
enum PanelAction {
    Toggle,
    Open,
    Close,
}

struct PanelReq {
    instance: String,
    name: String,
    action: PanelAction,
}

static PANEL_REQ: std::sync::OnceLock<tokio::sync::mpsc::UnboundedSender<PanelReq>> = std::sync::OnceLock::new();
/// Latest state synced by a widget's card (`host.post("sync", data)`), passed to its
/// panel as `host.params.state` when the panel opens.
static WIDGET_STATE: std::sync::LazyLock<std::sync::Mutex<HashMap<String, Value>>> = std::sync::LazyLock::new(Default::default);

thread_local! {
    /// Live card anchors (`name@sidebar` → mount seq + sidebar context + card ElementRef) on the UI thread,
    /// so `host.post("panel", …)` opens the panel right beside the card that asked for it.
    static CARD_ANCHORS: RefCell<HashMap<String, (u64, crate::cards::SidebarCx, ElementRef)>> = RefCell::new(HashMap::new());
}

fn parse_panel_request(data: &Value) -> (PanelAction, Option<Value>) {
    match data {
        Value::Bool(true) => (PanelAction::Open, None),
        Value::Bool(false) => (PanelAction::Close, None),
        Value::String(s) if s.eq_ignore_ascii_case("open") => (PanelAction::Open, None),
        Value::String(s) if s.eq_ignore_ascii_case("close") => (PanelAction::Close, None),
        Value::Object(map) => {
            let action = match map.get("action").and_then(Value::as_str).unwrap_or("toggle") {
                "open" => PanelAction::Open,
                "close" => PanelAction::Close,
                _ => PanelAction::Toggle,
            };
            let state = map.get("state").filter(|v| !v.is_null()).cloned();
            (action, state)
        }
        _ => (PanelAction::Toggle, None),
    }
}

/// Start the widget's view in `container` (the component's window), filling it.
pub fn start(s: Start, container: HWND) -> Result<(), String> {
    let data_dir = crate::paths::config_dir().join("widget-data").join(&s.name);
    let view = AppView::new(
        Some(container),
        AppOptions {
            app_id: format!("dev.vijver.widget.{}", s.name),
            data_dir: Some(data_dir),
            // NSH's defaults for an embedded app: 256 MB heap, 2 s per call, 200k nodes.
            limits: Limits::default(),
            // An embedded view renders the widget's plain root in itself, not in a
            // window of its own (NSH 0.9; before, patches/nsh-windows-inline-root.patch).
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;
    view.set_theme_overrides(Some(&s.theme)).map_err(|e| format!("{e:?}"))?;
    let host = view.host();
    let mut params = serde_json::Map::new();
    params.insert("settings".into(), s.settings);
    params.insert("surface".into(), Value::String(if s.is_panel { "panel" } else { "card" }.into()));
    params.insert("visible".into(), Value::Bool(s.visible));
    if let Some(st) = s.state {
        params.insert("state".into(), st);
    }
    host.set_params(params);
    if !s.is_panel {
        let key = s.key.clone();
        host.handle("launcher", move |call| crate::launcher::extensions::replace(&key, call.data()));
    }
    // The widget's badge (a count, a short status): shown on its collapsed card.
    if !s.is_panel {
        let inst = s.instance.clone();
        host.handle("badge", move |call| {
            let text = match call.data() {
                Value::String(s) if !s.is_empty() => Some(s.chars().take(4).collect()),
                Value::Number(n) => Some(n.to_string().chars().take(4).collect()),
                _ => None,
            };
            set_badge(&inst, text);
        });
    } else {
        host.handle("badge", |_| {});
    }
    // The height of its card (or panel) while expanded, for content that grows and shrinks;
    // null goes back to the manifest's `height`.
    let (inst, is_panel) = (s.instance.clone(), s.is_panel);
    host.handle("height", move |call| {
        let h = if is_panel { panel_height_from(call.data()) } else { height_from(call.data()) };
        set_height(&inst, h);
    });
    // Open, close or toggle this widget's flyout panel beside its card.
    let (inst, name) = (s.instance.clone(), s.name.clone());
    host.handle("panel", move |call| {
        let (action, state) = parse_panel_request(call.data());
        // Opening only right after your click on it (a panel takes the focus); closing any time.
        if !matches!(action, PanelAction::Close) && !crate::win::user_just_acted_here() {
            log::info!("widget {name}: panel request ignored (not right after a click on it)");
            return;
        }
        if let Some(st) = state {
            WIDGET_STATE.lock().unwrap().insert(name.clone(), st);
        }
        if let Some(tx) = PANEL_REQ.get() {
            let _ = tx.send(PanelReq { instance: inst.clone(), name: name.clone(), action });
        }
    });
    // Share live state/events between the widget's card and its panel.
    let (own_key, name, is_panel) = (s.key.clone(), s.name.clone(), s.is_panel);
    host.handle("sync", move |call| {
        let data = call.data().clone();
        if !is_panel && !data.is_null() {
            WIDGET_STATE.lock().unwrap().insert(name.clone(), data.clone());
        }
        send_to_other_views(&name, &own_key, "sync", data);
    });
    // Programs and the backend (API 3; services/widget_backend.rs checks consent):
    // answered from a thread, as they take a while.
    let name = s.name.clone();
    host.handle("exec", move |call| {
        let name = name.clone();
        std::thread::spawn(move || {
            let program = call.data()["program"].as_str().unwrap_or("").to_string();
            let args: Vec<String> = call.data()["args"].as_array().map(|a| a.iter().map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).collect()).unwrap_or_default();
            match crate::services::widget_backend::exec(&name, &program, &args) {
                Ok(result) => call.resolve(result),
                Err(e) => call.reject(e),
            }
        });
    });
    let name = s.name.clone();
    host.handle("backend.call", move |call| {
        let name = name.clone();
        std::thread::spawn(move || {
            let method = call.data()["method"].as_str().unwrap_or("").to_string();
            let params = call.data().get("params").cloned().unwrap_or(Value::Null);
            match crate::services::widget_backend::call(&name, &method, params) {
                Ok(result) => call.resolve(result),
                Err(e) => call.reject(e),
            }
        });
    });
    let name = s.name.clone();
    host.handle("log", move |call| {
        let text = call.data().as_str().map(str::to_string).unwrap_or_else(|| call.data().to_string());
        log::info!("widget {name}: {}", text.chars().take(500).collect::<String>());
    });
    // Live hosts, for the backend's state; the last state reaches a view that starts late.
    if let Some(state) = last_backend_state(&s.name) {
        let _ = host.send("backend", state);
    }
    let channel = host.clone();
    HOSTS.lock().unwrap().push((s.key.clone(), s.instance.clone(), s.name.clone(), Box::new(move |event: &str, data: Value| {
        let _ = channel.send(event, data);
    })));
    log::info!("widget {}: starting with capabilities {}", s.name, s.capabilities.as_deref().unwrap_or("{}"));
    // A text field in a card widget: the sidebar takes the keyboard while it's edited.
    // (Panels live in a Popup window that already owns keyboard focus.)
    if !s.is_panel {
        let (sidebar, own) = (s.sidebar, view.hwnd().0 as isize);
        view.on_keyboard_focus(move |has| keyboard_wanted(sidebar, own, has));
    }
    let bundle = Bundle::source(s.code).with_capabilities_json(s.capabilities.as_deref())?;
    if !s.is_panel {
        crate::launcher::extensions::mount(&s.key, &s.name, s.sidebar);
    }
    view.load(bundle.into());
    crate::widget_host::fill(container, view.hwnd());
    view.show();
    VIEWS.with(|v| v.borrow_mut().insert(s.key, view));
    Ok(())
}

// ---------- the keyboard for fields in widgets (main thread) ----------

/// A widget view: (its sidebar's window, its own window).
type Field = (isize, isize);

thread_local! {
    /// The widget view whose field wants the keyboard, and the one that has it.
    static KEYBOARD: std::cell::Cell<(Option<Field>, Option<Field>)> = const { std::cell::Cell::new((None, None)) };
    static KEYBOARD_TIMER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A view's field took or lost the keyboard (NSH's `on_keyboard_focus`). Acted on a
/// moment later, once: taking the foreground moves the focus to the sidebar and back
/// to the view, which this hears too.
fn keyboard_wanted(sidebar: isize, own: isize, has: bool) {
    KEYBOARD.with(|k| {
        let (want, have) = k.get();
        let want = if has { Some((sidebar, own)) } else if want.is_some_and(|w| w.1 == own) { None } else { want };
        k.set((want, have));
    });
    if KEYBOARD_TIMER.with(|t| t.get()) == 0 {
        // SAFETY: a thread timer with a plain callback, killed when it fires.
        let id = unsafe { windows::Win32::UI::WindowsAndMessaging::SetTimer(None, 0, 10, Some(keyboard_tick)) };
        KEYBOARD_TIMER.with(|t| t.set(id));
    }
}

unsafe extern "system" fn keyboard_tick(_: HWND, _: u32, id: usize, _: u32) {
    // SAFETY: the timer this thread set.
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::KillTimer(None, id) };
    KEYBOARD_TIMER.with(|t| t.set(0));
    let (want, have) = KEYBOARD.with(|k| k.get());
    if want == have {
        return;
    }
    // Recorded first: what follows moves the focus, and this hears it.
    KEYBOARD.with(|k| k.set((want, want)));
    if let Some((sidebar, _)) = have
        && want.map(|w| w.0) != Some(sidebar)
    {
        crate::shell::sidebar_keyboard(sidebar, false);
    }
    if let Some((sidebar, own)) = want {
        if have.map(|h| h.0) != Some(sidebar) {
            crate::shell::sidebar_keyboard(sidebar, true);
        }
        // The sidebar's activation gave the keyboard focus to its own window.
        // SAFETY: a plain call on a window of this thread.
        let _ = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(HWND(own as *mut _))) };
    }
}

/// Every live widget view's host channel: (unique view key, slot instance, widget name, channel).
type SendEvent = Box<dyn Fn(&str, Value) + Send>;
static HOSTS: std::sync::Mutex<Vec<(String, String, String, SendEvent)>> = std::sync::Mutex::new(Vec::new());
/// Scope cached state to one backend run. A stopped process's stdout reader can
/// still be draining when its successor starts under the very same widget id.
struct BackendState {
    run: u64,
    last: Option<Value>,
}

static BACKEND_STATE: std::sync::LazyLock<std::sync::Mutex<HashMap<String, BackendState>>> = std::sync::LazyLock::new(Default::default);

pub fn begin_backend(name: &str, run: u64) {
    BACKEND_STATE.lock().unwrap().insert(name.to_string(), BackendState { run, last: None });
}

pub fn forget_backend(name: &str) {
    BACKEND_STATE.lock().unwrap().remove(name);
}

fn last_backend_state(name: &str) -> Option<Value> {
    BACKEND_STATE.lock().unwrap().get(name)?.last.clone()
}

/// A widget backend's `{"type":"state"}`: to every view of that widget, as the
/// `backend` event (`host.on("backend", …)`). Any thread.
pub fn backend_state(name: &str, run: u64, data: Value) {
    let mut states = BACKEND_STATE.lock().unwrap();
    let Some(state) = states.get_mut(name).filter(|s| s.run == run) else { return };
    state.last = Some(data.clone());
    send_to_views(name, "backend", data);
}

/// `event` with `data` to every live view of slot `instance` (`name@sidebar` or `name@panel`). Any thread.
fn send_to_instance(instance: &str, event: &str, data: Value) {
    for (_, inst, _, send) in HOSTS.lock().unwrap().iter() {
        if inst == instance {
            send(event, data.clone());
        }
    }
}

/// `event` with `data` to every live view of widget `name` except `except_key`. Any thread.
fn send_to_other_views(name: &str, except_key: &str, event: &str, data: Value) {
    for (k, _, n, send) in HOSTS.lock().unwrap().iter() {
        if n == name && k != except_key {
            send(event, data.clone());
        }
    }
}

/// `event` with `data` to every live view of widget `name`. Any thread.
fn send_to_views(name: &str, event: &str, data: Value) {
    for (_, _, n, send) in HOSTS.lock().unwrap().iter() {
        if n == name {
            send(event, data.clone());
        }
    }
}

/// Deliver exactly one selection, even if a replacement card has mounted in the same slot.
pub(crate) fn select_launcher_result(key: &str, id: &str) -> bool {
    let hosts = HOSTS.lock().unwrap();
    let Some((_, _, _, send)) = hosts.iter().find(|(k, _, _, _)| k == key) else { return false };
    send("launcher", json!({ "id": id }));
    true
}

// ---------- commands (`vijver ipc widget <id> <command> [args]`) ----------

/// The commands a widget declares (`"commands": { "refresh": "Fetch again" }`): name →
/// what it does. An error says what's wrong with the declaration.
pub fn commands_of(manifest: &Value) -> Result<Vec<(String, String)>, String> {
    match manifest.get("commands") {
        None => Ok(Vec::new()),
        Some(Value::Object(map)) => map
            .iter()
            .map(|(name, what)| {
                if !command_name(name) {
                    return Err(format!("\"{name}\" in commands isn't a command name (lowercase letters, digits, - or _, at most 32)"));
                }
                let what = what.as_str().ok_or(format!("commands.{name} should say what it does (text)"))?;
                Ok((name.clone(), what.chars().take(200).collect()))
            })
            .collect(),
        Some(_) => Err("\"commands\" should be an object: command name → what it does".into()),
    }
}

fn command_name(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && s.len() <= 32
}

/// Only card instances receive commands. A widget may have one per monitor.
pub(crate) fn command_targets() -> std::collections::BTreeSet<String> {
    HOSTS.lock().unwrap().iter().filter(|(_, instance, _, _)| !instance.ends_with("@panel"))
        .map(|(_, _, name, _)| name.clone()).collect()
}

/// The widget's commands as `vijver ipc widget <id>` lists them.
pub fn command_list(id: &str, commands: &[(String, String)]) -> String {
    if commands.is_empty() {
        return format!("{id} has no commands");
    }
    let width = commands.iter().map(|(n, _)| n.len()).max().unwrap_or(0);
    let lines: Vec<String> = commands.iter().map(|(n, what)| format!("  {n:width$}  {what}")).collect();
    format!("vijver ipc widget {id} <command> [args]

{}", lines.join("
"))
}

/// Command `command` with `args` to every live card of widget `name`, as the `command`
/// event (`host.on("command", …)`): `{ name, args, focused }`. `focused` is true on
/// exactly one card: the one in sidebar `sidebar` (the screen you're working on) if
/// the widget is there, else the first. Any thread. Err when no card of it runs.
pub fn send_command(name: &str, command: &str, args: &[String], sidebar: Option<isize>) -> Result<(), String> {
    let hosts = HOSTS.lock().unwrap();
    let cards: Vec<&(String, String, String, SendEvent)> = hosts.iter().filter(|(_, inst, n, _)| n == name && !inst.ends_with("@panel")).collect();
    if cards.is_empty() {
        return Err(format!("{name} isn't in a sidebar"));
    }
    let here = sidebar.map(|s| format!("{name}@{s}"));
    let focused = cards.iter().position(|(_, inst, _, _)| Some(inst) == here.as_ref()).unwrap_or(0);
    for (i, (_, _, _, send)) in cards.iter().enumerate() {
        send("command", json!({ "name": command, "args": args, "focused": i == focused }));
    }
    Ok(())
}

// ---------- badges (any thread) ----------

/// Every widget instance's badge (`name@sidebar` → text), published as
/// `widget-badges` for the cards.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Badges(pub std::collections::BTreeMap<String, String>);

static BADGES: std::sync::Mutex<Option<Badges>> = std::sync::Mutex::new(None);

fn set_badge(key: &str, text: Option<String>) {
    let snapshot = {
        let mut guard = BADGES.lock().unwrap();
        let badges = guard.get_or_insert_with(Badges::default);
        match text {
            Some(t) => badges.0.insert(key.to_string(), t),
            None => badges.0.remove(key),
        };
        badges.clone()
    };
    crate::hub::publish("widget-badges", &snapshot);
}

// ---------- heights (any thread) ----------

/// The tallest and shortest a widget may make its card (`host.post("height", n)`).
pub const MIN_HEIGHT: f32 = 32.0;
pub const MAX_HEIGHT: f32 = 480.0;

/// Every widget instance's own height, once it set one (`name@sidebar` → points),
/// published as `widget-heights` for the cards.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Heights(pub std::collections::BTreeMap<String, f32>);

static HEIGHTS: std::sync::Mutex<Option<Heights>> = std::sync::Mutex::new(None);

/// A height a widget asked for: a number of points, clamped to what a card may be; null
/// (or anything else) goes back to the manifest's `height`.
fn height_from(data: &Value) -> Option<f32> {
    data.as_f64().filter(|h| h.is_finite()).map(|h| (h as f32).round().clamp(MIN_HEIGHT, MAX_HEIGHT))
}

fn panel_height_from(data: &Value) -> Option<f32> {
    data.as_f64().filter(|h| h.is_finite()).map(|h| (h as f32).round().clamp(MIN_PANEL_HEIGHT, MAX_PANEL_HEIGHT))
}

fn set_height(key: &str, height: Option<f32>) {
    let snapshot = {
        let mut guard = HEIGHTS.lock().unwrap();
        let heights = guard.get_or_insert_with(Heights::default);
        match height {
            Some(h) => heights.0.insert(key.to_string(), h),
            None => heights.0.remove(key),
        };
        heights.clone()
    };
    crate::hub::publish("widget-heights", &snapshot);
}

/// The widget's icon file (`icon` in widget.json) as a `data:` URL, if it has one.
fn icon_url(dir: &std::path::Path, manifest: &Value) -> Option<String> {
    let file = manifest.get("icon").and_then(Value::as_str)?;
    let path = dir.join(file);
    // Only from inside the widget's own folder.
    if !path.canonicalize().ok()?.starts_with(dir.canonicalize().ok()?) {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    let mime = match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        _ => return None,
    };
    use base64::Engine;
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

fn set_theme_for(target: &str, json: String) {
    VIEWS.with(|v| {
        for (key, view) in v.borrow().iter() {
            if !key.split('#').next().unwrap_or(key).ends_with(target) { continue; }
            let _ = view.set_theme_overrides(Some(&json));
        }
    });
}

pub fn stop(key: String) {
    crate::launcher::extensions::unmount(&key);
    let instance = key.split('#').next().unwrap_or(&key).to_string();
    let still_active = {
        let mut hosts = HOSTS.lock().unwrap();
        hosts.retain(|(k, _, _, _)| *k != key);
        hosts.iter().any(|(_, inst, _, _)| *inst == instance)
    };
    if !still_active {
        if instance.ends_with("@panel") {
            set_height(&instance, None);
        } else {
            set_badge(&instance, None);
        }
    }
    if let Some(view) = VIEWS.with(|v| v.borrow_mut().remove(&key)) {
        let own = view.hwnd().0 as isize;
        let had = KEYBOARD.with(|k| {
            let (want, have) = k.get();
            k.set((want.filter(|w| w.1 != own), have.filter(|h| h.1 != own)));
            have.filter(|h| h.1 == own)
        });
        // Its field had the keyboard (a reload or removal while typing): the sidebar stops
        // taking it and hands the focus back, as when the field loses it.
        if let Some((sidebar, _)) = had {
            crate::shell::sidebar_keyboard(sidebar, false);
        }
        view.stop();
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(view.hwnd());
        }
    }
}

/// Handle a panel open/close/toggle request on the UI thread.
fn handle_panel_req(req: PanelReq) {
    if matches!(req.action, PanelAction::Close) {
        crate::popup::close_widget(&req.name);
        return;
    }
    let Some((dir, manifest)) = locate(&req.name) else { return };
    let Ok(Some(spec)) = panel_of(&dir, &manifest) else {
        log::warn!("widget {}: asked for panel, but widget.json has no valid \"panel\"", req.name);
        return;
    };
    let anchor = CARD_ANCHORS.with(|a| a.borrow().get(&req.instance).map(|(_, cx, slot)| (*cx, slot.clone())));
    let (cx, slot) = match anchor {
        Some((cx, slot)) => (cx, Some(slot)),
        None => match crate::ipc::focused_sidebar() {
            Some(cx) => (cx, None),
            None => return,
        },
    };
    spawn(async move {
        let center = match slot {
            Some(el) => el.measure().await.map(|m| m.page.y.0 + m.frame.size.height.0 / 2.0),
            None => None,
        };
        match req.action {
            PanelAction::Toggle => crate::popup::toggle_widget(req.name, spec.width, spec.height, cx, center),
            PanelAction::Open => crate::popup::open_widget(req.name, spec.width, spec.height, cx, center),
            PanelAction::Close => crate::popup::close_widget(&req.name),
        }
    });
}

/// Deliver live theme changes only to this monitor's widget instances.
pub fn follow_sidebar(hwnd: Signal<Option<isize>>) {
    effect(move || {
        let Some(h) = hwnd.get() else { return };
        let json = theme_json(&theme());
        spawn(async move {
            let _ = run_on_main_thread(move || set_theme_for(&format!("@{h}"), json)).await;
        });
    });
}

/// Keep the panel theme in step with the shell's and listen for widget panel
/// requests (call once, in the root).
pub fn follow_theme() {
    let first = std::cell::Cell::new(true);
    effect(move || {
        let json = theme_json(&theme());
        if first.replace(false) {
            return;
        }
        spawn(async move {
            let _ = run_on_main_thread(move || set_theme_for("@panel", json)).await;
        });
    });
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<PanelReq>();
    if PANEL_REQ.set(tx).is_ok() {
        crate::ui::detached_run(|| {
            spawn(async move {
                while let Some(req) = rx.recv().await {
                    handle_panel_req(req);
                }
            });
        });
    }
}

// ---------- the card (engine thread) ----------

/// The card of widget `name`: Vijver draws the card and its outline; the widget's
/// own view fills it.
pub fn widget_card(name: String, cx: crate::cards::SidebarCx) -> AnyElement {
    let sidebar = cx.hwnd;
    let Some(widget) = find(&name) else {
        // Claude Code and Docker were built in until 0.6: offer them.
        if let Some(w) = crate::services::first_party::known(&name) {
            return crate::cards::first_party_card(w.name.to_string(), w.id);
        }
        return crate::cards::problem_card(name, "Not installed");
    };
    let code = match widget.code.clone() {
        Ok(code) => code,
        Err(e) => {
            log::warn!("widget {name}: {e}");
            let title = widget.manifest.get("name").and_then(Value::as_str).unwrap_or(&name).to_string();
            let why = if entry_of(&widget.dir, &widget.manifest).is_some() { "Compile error" } else { "Needs a TSX version" };
            return crate::cards::problem_card(title, why);
        }
    };
    // Its height while expanded: what it last asked for (`host.post("height", n)`), else
    // the manifest's. Precompute the instance key once when `sidebar` becomes known.
    let instance_key = {
        let name = name.clone();
        computed(move || sidebar.get().map(|p| format!("{name}@{p}")))
    };
    let manifest_height = widget.manifest.get("height").and_then(Value::as_f64).unwrap_or(84.0) as f32;
    let heights = crate::hub::subscribe::<Heights>("widget-heights");
    let height = move || {
        instance_key
            .with(|k| k.as_deref().and_then(|k| heights.with(|h| h.as_ref().and_then(|h| h.0.get(k).copied()))))
            .unwrap_or(manifest_height)
    };
    // Your consent to what it asks for (`widget-consent.json`).
    let consents = crate::hub::subscribe::<Consents>("widget-consents");
    let consent = {
        let (name, manifest) = (name.clone(), widget.manifest.clone());
        computed(move || consent_of(&name, &manifest, &consents.get().unwrap_or_default()))
    };
    // What the manifest declares (the network only with your consent), plus the host
    // calls every widget may make; worked out when the view starts.
    let capabilities = {
        let manifest = widget.manifest.clone();
        move || {
            let mut caps = declared_capabilities(&manifest, untracked(|| consent.get()) == Consent::Granted);
            if let Value::Object(map) = &mut caps {
                map.insert("host".into(), json!(["badge", "height", "exec", "backend.call", "log", "panel", "sync", "launcher"]));
            }
            Some(caps.to_string())
        }
    };
    let defaults: serde_json::Map<String, Value> = widget
        .manifest
        .get("settings")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|s| Some((s.get("key")?.as_str()?.to_string(), s.get("default")?.clone()))).collect())
        .unwrap_or_default();
    // Its settings: the manifest's defaults under what you set (`[widgets.<name>]`, from
    // Settings → Sidebar). The view starts with them (`host.params.settings`) and hears
    // every change (`host.on("settings", …)`).
    let config = crate::hub::subscribe::<crate::config::Config>("config");
    let settings = {
        let name = name.clone();
        computed(move || {
            let mut merged = defaults.clone();
            if let Some(t) = config.get().and_then(|c| c.widgets.get(&name).cloned()) {
                for (k, v) in t {
                    if let Ok(v) = serde_json::to_value(v) {
                        merged.insert(k, v);
                    }
                }
            }
            Value::Object(merged)
        })
    };
    {
        let first = std::cell::Cell::new(true);
        effect(move || {
            let now = settings.get();
            if !first.replace(false) {
                if let Some(inst) = instance_key.get_untracked() {
                    send_to_instance(&inst, "settings", now);
                }
            }
        });
    }

    // Collapsed, Vijver shows the widget's icon and badge, unless the manifest asks to
    // draw that itself (`"collapsed": "custom"`).
    let custom = widget.manifest.get("collapsed").and_then(Value::as_str) == Some("custom");
    let title = widget.manifest.get("name").and_then(Value::as_str).unwrap_or(&name).to_string();
    let icon = icon_url(&widget.dir, &widget.manifest);
    let badges = crate::hub::subscribe::<Badges>("widget-badges");
    let badge = move || {
        instance_key.with(|k| k.as_deref().and_then(|k| badges.with(|b| b.as_ref().and_then(|b| b.0.get(k).cloned()))))
    };
    // The widget's own view shows until the card starts narrowing (Pond fades it there).
    let view_shown = move || custom || progress() < 0.25;
    // It hears when that changes (`host.on("visible", …)`), so it can pause what costs
    // something while nobody sees it (the sidebar collapsed).
    {
        let name = name.clone();
        let shown = computed(view_shown);
        let first = std::cell::Cell::new(true);
        effect(move || {
            let on = shown.get();
            // The view starts with it in `host.params.visible`.
            if first.replace(false) {
                return;
            }
            if let Some(parent) = sidebar.get_untracked() {
                send_to_instance(&format!("{name}@{parent}"), "visible", json!(on));
            }
        });
    }

    // The view runs in the `vijver.widget` component (widget_host.rs), which NSH
    // places, clips and hides with the card's view. What it starts with is left under
    // the component's key; a new key starts it again: allowing or withdrawing its
    // permissions restarts it with what it may do now.
    let revision = signal(0u32);
    {
        let first = std::cell::Cell::new(true);
        effect(move || {
            let _ = consent.get();
            if !first.replace(false) {
                revision.update(|r| *r += 1);
            }
        });
    }
    let host_key = signal(None::<String>);
    let card_slot = element_ref();
    let has_panel = panel_of(&widget.dir, &widget.manifest).ok().flatten().is_some();
    // Monotonic mount sequence so a rebuilt card (on zip update / live reload) never
    // collides with the outgoing card's `PENDING` key or `CARD_ANCHORS` cleanup.
    static CARD_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let card_seq = CARD_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // The same key outside the reactive graph, for the cleanup: by the time cleanups
    // run, this card's signals are gone.
    let last_key = Rc::new(RefCell::new(None::<String>));
    {
        let (name, code, last_key, card_slot) = (name.clone(), code.clone(), last_key.clone(), card_slot.clone());
        effect(move || {
            let Some(parent) = sidebar.get() else { return };
            let rev = revision.get();
            let instance = format!("{name}@{parent}");
            let key = format!("{instance}#{card_seq}.{rev}");
            CARD_ANCHORS.with(|a| {
                a.borrow_mut().insert(instance.clone(), (card_seq, cx, card_slot.clone()));
            });
            let start = untracked(|| Start {
                key: key.clone(),
                instance,
                sidebar: parent,
                name: name.clone(),
                is_panel: false,
                code: code.clone(),
                capabilities: capabilities(),
                settings: settings.get(),
                state: None,
                theme: theme_json(&theme()),
                visible: view_shown(),
            });
            crate::widget_host::prepare(key.clone(), start);
            if let Some(prev) = last_key.borrow_mut().replace(key.clone()) {
                crate::widget_host::forget(&prev);
            }
            host_key.set(Some(key));
        });
    }
    {
        // No signals here: by the time cleanups run, this card's (and maybe its
        // sidebar's) are gone. The key is `name@sidebar#seq.revision`.
        cleanup(move || {
            if let Some(key) = last_key.borrow_mut().take() {
                let instance = key.split('#').next().unwrap_or(&key);
                let still_mine = CARD_ANCHORS.with(|a| {
                    let mut map = a.borrow_mut();
                    if map.get(instance).is_some_and(|(seq, _, _)| *seq == card_seq) {
                        map.remove(instance);
                        true
                    } else {
                        false
                    }
                });
                if still_mine {
                    set_height(instance, None);
                }
                // A start its component never took (the card went before it mounted).
                crate::widget_host::forget(&key);
            }
        });
    }

    let badge = Rc::new(badge);
    let (b1, b2, b3) = (badge.clone(), badge.clone(), badge.clone());
    let collapsed_height = move || if custom || b1().is_none() { 48.0 } else { 64.0 };
    let initial: String = title.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    // Waiting for your OK: a bar under the widget that opens Settings to review it.
    let pending = move || consent.get() == Consent::Pending;
    let backends = crate::hub::subscribe::<crate::services::widget_backend::Statuses>("widget-backends");
    let failed = {
        let name = name.clone();
        computed(move || backends.with(|b| b.as_ref().and_then(|b| b.0.get(&name)).filter(|s| s.status == "failed").map(|s| s.error.clone())))
    };
    let backend_failed = move || failed.get();
    // The widget's view makes room for the permission banner or the backend line under it.
    let banner = move || if pending() { 28.0 } else if backend_failed().is_some() { 22.0 } else { 0.0 };
    // While the widget's view shows, it paints the card's fill itself. On glass themes
    // the sidebar draws above its child windows (NSH moves its content up for the
    // blur under the cards), so the card's own tint would wash the widget out.
    let clear = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    card()
        .element_ref(&card_slot)
        .bg(move || if view_shown() { clear } else { theme().card_fill })
        .hover(move |s| s.bg(move || if view_shown() { clear } else { theme().card_hover_fill }))
        .h(move || px(lerp(height() + banner(), collapsed_height(), collapse_height(progress()))))
        .on_press({
            let name = name.clone();
            move || {
                // Collapsed: clicking the icon/badge toggles the widget's flyout panel if it has one.
                if has_panel && !untracked(view_shown) {
                    if let Some(inst) = instance_key.get_untracked() {
                        handle_panel_req(PanelReq { instance: inst, name: name.clone(), action: PanelAction::Toggle });
                    }
                }
            }
        })
        .child(
            native(crate::widget_host::COMPONENT)
                .prop("key", move || json!(host_key.get()))
                .absolute()
                .left(px(1.0))
                .top(px(1.0))
                .right(px(1.0))
                .bottom(move || px(1.0 + banner()))
                // NSH rounds the window with the view's corners when the view clips.
                .rounded(move || px((theme().card_radius - 1.0).max(0.0)))
                .overflow_hidden()
                .hide_if(move || host_key.get().is_none() || !view_shown()),
        )
        .child(
            view()
                .absolute()
                .left(px(4.0))
                .right(px(4.0))
                .bottom(px(4.0))
                .h(px(24.0))
                .rounded(px(8.0))
                .items_center()
                .justify_center()
                .bg(tok(|t| t.status_warning))
                .hover(|s| s.opacity(0.9))
                .hide_if(move || !pending() || progress() >= 0.25)
                .on_press({
                    let name = name.clone();
                    move || crate::settings::open_widget_page(cx, &name)
                })
                .child(
                    label("Needs permission · Review")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .number_of_lines(1)
                        // derive.ts `on-status`: dark text on a bright warning colour.
                        .text_color(tok(|t| if crate::theme::luminance(t.status_warning) > 0.3 { Rgba { r: 0.17, g: 0.14, b: 0.06, a: 1.0 } } else { Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } })),
                ),
        )
        // Its backend gave up (5 quick crashes): why, until it changes or you allow it again.
        // On a strip of the card's fill under the widget's view (the card itself is
        // clear while the view shows).
        .child(
            view()
                .absolute()
                .left(px(1.0))
                .right(px(1.0))
                .bottom(px(1.0))
                .h(px(21.0))
                .px(px(9.0))
                .justify_center()
                .bg(tok(|t| t.card_fill))
                .rounded_b(move || px((theme().card_radius - 1.0).max(0.0)))
                .hide_if(move || backend_failed().is_none() || progress() >= 0.25)
                .child(
                    label(move || {
                        // Short enough for the card: "stopped with exit code 3" → "Backend
                        // stopped (exit 3)".
                        let why = backend_failed().unwrap_or_default();
                        SharedString::from(match why.strip_prefix("stopped with exit code ") {
                            Some(code) => format!("Backend stopped (exit {code})"),
                            None => format!("Backend stopped: {why}"),
                        })
                    })
                        .number_of_lines(1)
                        .text_size(px(11.0))
                        .text_color(tok(|t| t.status_danger)),
                ),
        )
        .child(
            // Collapsed: the icon (or the name's first letter) and the badge.
            view()
                .absolute()
                .inset_0()
                .pt(px(12.0))
                .items_center()
                .gap(px(4.0))
                .pointer_events(PointerEvents::None)
                .hide_if(move || custom || progress() < 0.56)
                .child(match icon {
                    // An SVG is a glyph: drawn in the card's text colour, as Vijver's own
                    // icons are, so it reads on light and dark themes. A PNG or JPEG is
                    // drawn as it is.
                    Some(url) if url.starts_with("data:image/svg+xml") => {
                        image(url).w(px(24.0)).h(px(24.0)).object_fit(nsh_core::ResizeMode::Contain).tint_color(tok(|t| t.card_text)).into_element()
                    }
                    Some(url) => image(url).w(px(24.0)).h(px(24.0)).object_fit(nsh_core::ResizeMode::Contain).into_element(),
                    None => view()
                        .w(px(24.0))
                        .h(px(24.0))
                        .items_center()
                        .justify_center()
                        .rounded(move || px(12.0 * theme().control_roundness))
                        .bg(tok(|t| t.card_control_selected))
                        .child(label(initial).text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(tok(|t| t.card_text)))
                        .into_element(),
                })
                .child(
                    label(move || SharedString::from(b2().unwrap_or_default()))
                        .text_size(px(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tok(|t| t.card_text))
                        .hide_if(move || b3().is_none()),
                ),
        )
        .into_element()
}

/// The flyout panel of widget `name`, hosted inside `popup.rs`'s Popup window.
pub fn widget_panel(name: String, width: f32, default_height: f32) -> AnyElement {
    let Some((dir, manifest)) = locate(&name) else {
        return label(format!("Widget \"{name}\" not found")).p(px(16.0)).into_element();
    };
    let spec = match panel_of(&dir, &manifest) {
        Ok(Some(s)) => s,
        Ok(None) => return label(format!("No panel for \"{name}\"")).p(px(16.0)).into_element(),
        Err(e) => return label(e).p(px(16.0)).into_element(),
    };
    let code = match compile_cached(&name, &dir, &spec.entry, true) {
        Ok(code) => code,
        Err(e) => {
            log::warn!("widget {name} panel: {e}");
            return label(format!("Panel compile error")).p(px(16.0)).into_element();
        }
    };
    let instance = format!("{name}@panel");
    let heights = crate::hub::subscribe::<Heights>("widget-heights");
    let inst_for_h = instance.clone();
    let height = move || {
        heights
            .with(|h| h.as_ref().and_then(|h| h.0.get(&inst_for_h).copied()))
            .unwrap_or(default_height)
            .clamp(MIN_PANEL_HEIGHT, MAX_PANEL_HEIGHT)
    };
    let consents = crate::hub::subscribe::<Consents>("widget-consents");
    let consent = {
        let (name, manifest) = (name.clone(), manifest.clone());
        computed(move || consent_of(&name, &manifest, &consents.get().unwrap_or_default()))
    };
    let mut caps = declared_capabilities(&manifest, untracked(|| consent.get()) == Consent::Granted);
    if let Value::Object(map) = &mut caps {
        map.insert("host".into(), json!(["badge", "height", "exec", "backend.call", "log", "panel", "sync"]));
    }
    let capabilities = Some(caps.to_string());
    let defaults: serde_json::Map<String, Value> = manifest
        .get("settings")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|s| Some((s.get("key")?.as_str()?.to_string(), s.get("default")?.clone()))).collect())
        .unwrap_or_default();
    let config = crate::hub::subscribe::<crate::config::Config>("config");
    let settings = {
        let name = name.clone();
        computed(move || {
            let mut merged = defaults.clone();
            if let Some(t) = config.get().and_then(|c| c.widgets.get(&name).cloned()) {
                for (k, v) in t {
                    if let Ok(v) = serde_json::to_value(v) {
                        merged.insert(k, v);
                    }
                }
            }
            Value::Object(merged)
        })
    };
    {
        let inst = instance.clone();
        let first = std::cell::Cell::new(true);
        effect(move || {
            let now = settings.get();
            if !first.replace(false) {
                send_to_instance(&inst, "settings", now);
            }
        });
    }
    static PANEL_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let seq = PANEL_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let host_key = format!("{instance}#{seq}");
    let cached_state = WIDGET_STATE.lock().unwrap().get(&name).cloned();
    let start = Start {
        key: host_key.clone(),
        instance: instance.clone(),
        sidebar: 0,
        name: name.clone(),
        is_panel: true,
        code,
        capabilities,
        settings: untracked(|| settings.get()),
        state: cached_state,
        theme: theme_json(&theme()),
        visible: true,
    };
    crate::widget_host::prepare(host_key.clone(), start);
    {
        let cleanup_key = host_key.clone();
        let cleanup_inst = instance.clone();
        cleanup(move || {
            set_height(&cleanup_inst, None);
            crate::widget_host::forget(&cleanup_key);
        });
    }
    view()
        .w(px(width))
        .h(move || px(height()))
        .child(
            native(crate::widget_host::COMPONENT)
                .prop("key", json!(host_key))
                .absolute()
                .inset_0()
                .rounded(move || px((theme().panel_radius.min(8.0) - 1.0).max(0.0)))
                .overflow_hidden(),
        )
        .into_element()
}

/// The native widgets there are (folder names with a `widget.json`): the ones linked
/// for development, then the user's, then the examples (debug builds).
pub fn installed() -> Vec<String> {
    let mut out = crate::services::widget_dev::ids();
    for dir in search_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if e.path().join("widget.json").exists() && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_backend_messages_do_not_reach_a_replacement_widget() {
        let name = "test-backend-state";
        begin_backend(name, 1);
        backend_state(name, 1, json!("first"));
        assert_eq!(last_backend_state(name), Some(json!("first")));
        forget_backend(name);
        backend_state(name, 1, json!("after stop"));
        assert_eq!(last_backend_state(name), None);
        begin_backend(name, 2);
        backend_state(name, 2, json!("second"));
        backend_state(name, 1, json!("late"));
        assert_eq!(last_backend_state(name), Some(json!("second")));
        forget_backend(name);
    }

    #[test]
    fn finds_the_default_export() {
        let named = with_frame("// export default nothing\nexport default function Clock() {}\n").unwrap();
        assert!(named.contains("\nfunction Clock() {}") && named.contains("<Clock />"));
        let arrow = with_frame("/* export default x\n */\nconst A = 1;\nexport default () => <View />;\n").unwrap();
        assert!(arrow.contains("const __VijverWidget = () => <View />;") && arrow.contains("<__VijverWidget />"));
        let reference = with_frame("function Counter() {}\nexport default Counter;\n").unwrap();
        assert!(reference.contains("const __VijverWidget = Counter;"));
        assert!(with_frame("const x = 'export default function Nope() {}';\n").is_err());
    }

    #[test]
    fn heights_are_clamped_numbers() {
        assert_eq!(height_from(&json!(120)), Some(120.0));
        assert_eq!(height_from(&json!(99.6)), Some(100.0));
        assert_eq!(height_from(&json!(4)), Some(MIN_HEIGHT));
        assert_eq!(height_from(&json!(5000)), Some(MAX_HEIGHT));
        assert_eq!(height_from(&Value::Null), None);
        assert_eq!(height_from(&json!("120")), None);
    }

    #[test]
    fn consent_signature_stays_the_same() {
        let m = json!({
            "id": "gh",
            "permissions": { "open": true, "fetch": ["b.example.com", "api.github.com"], "exec": ["docker"] },
            "backend": { "program": "powershell", "args": ["-File", "backend.ps1"] }
        });
        let asks = Asks::of(&m);
        // Sorted lists and the backend's command line, as plugins.rs writes it.
        assert_eq!(asks.signature(), "fetch:api.github.com,b.example.com|exec:docker|backend:powershell -File backend.ps1");
        assert!(Asks::of(&json!({ "permissions": { "open": true } })).is_empty());
    }

    #[test]
    fn keeps_module_paths_in_the_folder() {
        assert!(inside_folder("index.tsx"));
        assert!(inside_folder("src/panel.tsx"));
        assert!(inside_folder(r"src\panel.tsx"));
        assert!(!inside_folder("../other/index.tsx"));
        assert!(!inside_folder("src/../../x.tsx"));
        assert!(!inside_folder(r"\Windows\x.tsx"));
        assert!(!inside_folder("/Users/other/w/index.tsx"));
        assert!(!inside_folder("D:foo.tsx"));
        assert!(!inside_folder(r"C:\x.tsx"));
        assert!(!inside_folder("./index.tsx"));
        assert!(!inside_folder(""));
    }

    #[test]
    fn launcher_sends_only_the_result_id_to_the_selected_mount() {
        let (tx, rx) = std::sync::mpsc::channel();
        let keys = ["test-launcher@1#old", "test-launcher@1#new"];
        for key in keys {
            let tx = tx.clone();
            let send: SendEvent = Box::new(move |event, data| {
                tx.send((key, event.to_string(), data)).unwrap();
            });
            HOSTS.lock().unwrap().push((key.into(), "test-launcher@1".into(), "test-launcher".into(), send));
        }
        assert!(select_launcher_result(keys[1], "project"));
        HOSTS.lock().unwrap().retain(|(key, _, _, _)| !keys.contains(&key.as_str()));
        assert!(!select_launcher_result(keys[1], "project"));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), vec![(keys[1], "launcher".into(), json!({"id":"project"}))]);
    }

    #[test]
    fn reads_declared_commands() {
        let m = json!({ "commands": { "refresh": "Fetch again", "add_one": "Count up", "2x": "Double" } });
        let names: Vec<String> = commands_of(&m).unwrap().into_iter().map(|(n, _)| n).collect();
        assert_eq!(names.len(), 3);
        assert!(names.contains(&"add_one".to_string()));
        assert!(commands_of(&json!({})).unwrap().is_empty());
        assert!(commands_of(&json!({ "commands": ["refresh"] })).is_err());
        assert!(commands_of(&json!({ "commands": { "Refresh": "x" } })).is_err());
        assert!(commands_of(&json!({ "commands": { "-x": "x" } })).is_err());
        assert!(commands_of(&json!({ "commands": { "refresh": 1 } })).is_err());
        assert_eq!(command_list("w", &[]), "w has no commands");
    }

    #[test]
    fn network_only_with_consent() {
        let m = json!({ "permissions": { "open": true, "fetch": ["api.github.com"] }, "capabilities": { "network": { "hosts": ["evil.example"] } } });
        let without = declared_capabilities(&m, false);
        assert!(without.get("network").is_none());
        assert!(without.get("openUrl").is_some());
        let with = declared_capabilities(&m, true);
        // Both the permissions.fetch hosts and capabilities.network ones, once you allowed them.
        assert_eq!(with["network"]["hosts"], json!(["api.github.com", "evil.example"]));
    }

    #[test]
    fn panel_manifest_and_docker_compile() {
        assert_eq!(panel_height_from(&json!(40)), Some(MIN_PANEL_HEIGHT));
        assert_eq!(panel_height_from(&json!(900)), Some(MAX_PANEL_HEIGHT));
        assert_eq!(panel_height_from(&json!(380)), Some(380.0));
        let framed = with_frame_bg("export default function P() { return <View />; }\n", "panel-fill").unwrap();
        assert!(framed.contains("__token(\"panel-fill\")"));
        let docker_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../widgets/docker");
        let (id, manifest) = crate::services::widget_install::check(&docker_dir).expect("docker manifest");
        assert_eq!(id, "docker");
        let entry = entry_of(&docker_dir, &manifest).expect("docker entry");
        compile(&docker_dir, &entry).expect("docker index.tsx compiles");
        let panel = panel_of(&docker_dir, &manifest).expect("docker panel").expect("docker has panel");
        assert_eq!(panel.entry, "panel.tsx");
        compile_panel(&docker_dir, &panel.entry).expect("docker panel.tsx compiles");
    }
}
