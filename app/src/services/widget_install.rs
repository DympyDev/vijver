//! Installing widgets from a .zip, updating them, and removing them.
//!
//! Installing is two steps, so you see what you're about to install first:
//! 1. [`inspect`]: unpack into a staging folder (outside the widgets folder, so a
//!    half-unpacked widget never shows up), refusing paths that escape it, links, more
//!    than 1000 files or 50 MB; find `widget.json` at the top or in the zip's one
//!    top-level folder; check it. The result is offered in Settings → Sidebar
//!    (`widget-offer`): what it is, whether it replaces an installed widget, whether
//!    its permissions changed.
//! 2. [`install`] moves it into the widgets folder (an update replaces the old folder,
//!    which is put back if that fails), or [`cancel`] discards it.
//!
//! Settings and storage are kept by id, so an update keeps them; consent covers exact
//! permissions and backend file hashes. Changes require approval again. [`remove`]
//! moves a widget's folder to the Recycle Bin.
//!
//! Updates: a widget opts in with `"updates": "https://…/update.json"` naming its newest
//! `version` and its `download` (.zip). Read a minute after starting, then daily, or on
//! Check in Settings, through Windows' curl.exe (https only); updating downloads the
//! .zip and offers it like a picked one. Published as `widget-updates`.
//!
//! Every change bumps `widgets-revision`, so the sidebars build the widget cards again.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::time::Duration;

use serde_json::Value;

use crate::hub as state;
use crate::widgets::Asks;

const NO_WINDOW: u32 = 0x0800_0000;
pub const MAX_FILES: usize = 1000;
pub const MAX_BYTES: u64 = 50 * 1024 * 1024;
const MAX_ZIP: u64 = 20 * 1024 * 1024;
const FEED_MAX: u64 = 64 * 1024;
const FIRST_CHECK: Duration = Duration::from_secs(60);
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Names a widget can't take: the built-in widgets' and the pages'.
pub const RESERVED: [&str; 15] = [
    "clock", "workspaces", "media", "notifications", "installs", "shortcuts", "stopwatch", "system", "weather", "profiles", "toggles",
    "sidebar", "widgets",
    // `vijver ipc widget link|unlink` (for `vijver widget dev`).
    "link", "unlink",
];

static COUNTER: AtomicU64 = AtomicU64::new(0);
static REVISION: AtomicU64 = AtomicU64::new(0);
static INSTALLS: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

/// Replacing a whole folder need not generate any file events inside it.
/// A separate revision per widget avoids restarting unrelated backends.
pub fn revision(id: &str) -> u64 {
    INSTALLS.lock().unwrap().get(id).copied().unwrap_or_default()
}

/// Bumped on every install, update and removal, and when a widget is linked for
/// development (`widgets-revision`): the sidebars build their widget cards again.
pub fn changed(id: &str) {
    crate::widgets::forget_backend(id);
    let n = REVISION.fetch_add(1, AtomicOrdering::Relaxed) + 1;
    INSTALLS.lock().unwrap().insert(id.to_owned(), n);
    state::publish("widgets-revision", &n);
    refresh_updates();
}

fn staging_root() -> Result<PathBuf, String> {
    // Cleared when Vijver starts.
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("vijver").join("widget-staging")).ok_or_else(|| "no local app data folder".into())
}

fn token() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{nanos:x}{:x}", COUNTER.fetch_add(1, AtomicOrdering::Relaxed))
}

// ---------- checking a widget ----------

fn plain_name(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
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

/// An https URL with a host.
fn https(url: &str) -> Result<(), String> {
    let rest = url.strip_prefix("https://").ok_or_else(|| format!("\"{url}\" isn't an https URL"))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("\"{url}\" isn't an https URL"));
    }
    Ok(())
}

/// A widget folder's manifest, checked: (id, manifest).
pub fn check(dir: &Path) -> Result<(String, Value), String> {
    let text = std::fs::read_to_string(dir.join("widget.json")).map_err(|e| format!("widget.json: {e}"))?;
    let m: Value = serde_json::from_str(&text).map_err(|e| format!("widget.json: {e}"))?;
    let id = m.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    if !plain_name(&id) {
        return Err("the id must be lowercase letters, digits, - or _ (at most 40)".into());
    }
    if RESERVED.contains(&id.as_str()) {
        return Err(format!("\"{id}\" is a built-in widget's name"));
    }
    if m.get("name").and_then(Value::as_str).is_none_or(str::is_empty) {
        return Err("widget.json has no name".into());
    }
    if crate::widgets::entry_of(dir, &m).is_none() {
        return Err(format!("entry \"{}\" isn't a .tsx or .jsx file in the widget's folder", crate::widgets::entry_name(&m)));
    }
    crate::widgets::panel_of(dir, &m)?;
    let asks = Asks::of(&m);
    if let Some(h) = asks.fetch.iter().find(|h| !valid_host(h)) {
        return Err(format!("\"{h}\" in permissions.fetch isn't a host name (like api.github.com or *.example.com)"));
    }
    if let Some(p) = asks.exec.iter().find(|p| !valid_program(p)) {
        return Err(format!("\"{p}\" in permissions.exec isn't a program name or an existing .exe path"));
    }
    if let Some(u) = m.get("updates").and_then(Value::as_str) {
        https(u).map_err(|_| "\"updates\" must be an https URL".to_string())?;
    }
    crate::widgets::commands_of(&m)?;
    Ok((id, m))
}

/// The folder of the installed widget with this id (by manifest, else folder name).
/// Whether the widget with this id is installed (in the widgets folder, so it can be removed).
pub fn is_installed(id: &str) -> bool {
    installed_folder(id).is_some()
}

fn installed_folder(id: &str) -> Option<PathBuf> {
    std::fs::read_dir(crate::paths::widgets_dir()).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).find(|p| {
        let m: Option<Value> = std::fs::read_to_string(p.join("widget.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
        let folder = p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        m.as_ref().map(|m| crate::widgets::widget_id(&folder, m)).as_deref() == Some(id)
    })
}

// ---------- inspecting ----------

/// A widget ready to install, as Settings shows it.
#[derive(Clone, PartialEq, Debug)]
pub struct Inspection {
    pub token: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub asks: Asks,
    /// May open links in the browser.
    pub open: bool,
    /// The installed version it replaces, if one is installed.
    pub replaces: Option<String>,
    /// An update that asks for different permissions (it will need your OK again).
    pub permissions_changed: bool,
    pub files: usize,
    pub bytes: u64,
}

struct Staged {
    base: PathBuf,
    root: PathBuf,
    id: String,
}

static STAGED: Mutex<Option<HashMap<String, Staged>>> = Mutex::new(None);

/// Unpack `zip` into `dest`, refusing anything unsafe or too large; (files, bytes).
fn unpack(zip: &Path, dest: &Path) -> Result<(usize, u64), String> {
    let meta = std::fs::metadata(zip).map_err(|e| e.to_string())?;
    if meta.len() > MAX_ZIP {
        return Err("the zip is larger than 20 MB".into());
    }
    let file = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("not a zip file ({e})"))?;
    if archive.len() > MAX_FILES {
        return Err(format!("more than {MAX_FILES} files"));
    }
    let (mut files, mut total) = (0usize, 0u64);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let label = entry.name().map(|n| n.to_string()).unwrap_or_else(|_| format!("entry {i}"));
        let rel = entry.enclosed_name().ok_or_else(|| format!("\"{label}\" points outside the widget"))?;
        if entry.is_symlink() {
            return Err(format!("\"{label}\" is a link"));
        }
        let out = dest.join(&rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        // Count what's actually written, not what the zip claims.
        let mut writer = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        let left = MAX_BYTES - total;
        let written = std::io::copy(&mut (&mut entry).take(left + 1), &mut writer).map_err(|e| e.to_string())?;
        total += written;
        if total > MAX_BYTES {
            return Err("more than 50 MB unpacked".into());
        }
        files += 1;
    }
    Ok((files, total))
}

/// The folder holding widget.json: the top, or the zip's one top-level folder.
fn widget_root(base: &Path) -> Option<PathBuf> {
    if base.join("widget.json").is_file() {
        return Some(base.to_path_buf());
    }
    let dirs: Vec<PathBuf> = std::fs::read_dir(base).ok()?.flatten().map(|e| e.path()).collect();
    match dirs.as_slice() {
        [only] if only.is_dir() && only.join("widget.json").is_file() => Some(only.clone()),
        _ => None,
    }
}

/// Unpack and check a .zip, keeping it staged for [`install`]. Blocking.
pub fn inspect(zip: &Path) -> Result<Inspection, String> {
    let token = token();
    let base = staging_root()?.join(&token);
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let result = (|| {
        let (files, bytes) = unpack(zip, &base)?;
        let root = widget_root(&base).ok_or("no widget.json at the top of the zip (or in its one folder)")?;
        let (id, m) = check(&root)?;
        Ok((root, id, m, files, bytes))
    })();
    let (root, id, m, files, bytes) = match result {
        Ok(r) => r,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&base);
            return Err(e);
        }
    };
    let previous = installed_folder(&id);
    let installed: Option<Value> = previous.as_ref().and_then(|d| std::fs::read_to_string(d.join("widget.json")).ok()).and_then(|t| serde_json::from_str(&t).ok());
    let s = |k: &str, max: usize| m.get(k).and_then(Value::as_str).unwrap_or("").chars().take(max).collect::<String>();
    let asks = Asks::of(&m);
    let inspection = Inspection {
        token: token.clone(),
        id: id.clone(),
        name: s("name", 40),
        version: s("version", 20),
        author: s("author", 60),
        description: s("description", 300),
        open: m.pointer("/permissions/open").and_then(Value::as_bool) == Some(true),
        replaces: installed.as_ref().map(|i| i.get("version").and_then(Value::as_str).filter(|v| !v.is_empty()).unwrap_or("an installed version").to_string()),
        permissions_changed: previous.as_ref().zip(installed.as_ref()).is_some_and(|(dir, old)| {
            let before = super::widget_backend::approval_in(dir, old);
            let after = super::widget_backend::approval_in(&root, &m);
            before.is_err() || before != after
        }),
        asks,
        files,
        bytes,
    };
    STAGED.lock().unwrap().get_or_insert_with(HashMap::new).insert(token, Staged { base, root, id });
    Ok(inspection)
}

// ---------- installing and removing ----------

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), target)?;
        }
    }
    Ok(())
}

// A short-lived hook may still be using the directory after the backend exits.
fn move_aside(target: &Path, backup: &Path) -> Result<(), String> {
    use windows::Win32::Foundation::ERROR_SHARING_VIOLATION;
    let mut retries = 10;
    loop {
        match std::fs::rename(target, backup) {
            Ok(()) => return Ok(()),
            Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32) => {
                if retries == 0 {
                    return Err(format!("The widget folder is still in use. Close any programs using {} and retry the update.", target.display()));
                }
                retries -= 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("couldn't move the installed version aside: {e}")),
        }
    }
}

/// Only same-volume renames touch the installed widget. A failed restore leaves
/// the complete backup outside both the widget search path and startup cleanup.
fn replace_widget(target: &Path, backup: &Path, place: impl FnOnce() -> std::io::Result<()>) -> Result<(), String> {
    move_aside(target, backup)?;
    if let Err(e) = place() {
        if let Err(restore) = std::fs::rename(backup, target) {
            let message = format!("Couldn't install ({e}) or restore ({restore}). The previous widget is at {}", backup.display());
            log::error!("{message}");
            return Err(message);
        }
        return Err(format!("couldn't install: {e}. Restored the previous version."));
    }
    if let Err(e) = std::fs::remove_dir_all(backup) {
        log::warn!("widgets: couldn't clean up {}: {e}", backup.display());
    }
    Ok(())
}

fn install_into(staged: &Staged, target: &Path, replacing: bool, work: &Path) -> Result<(), String> {
    std::fs::create_dir(work).map_err(|e| e.to_string())?;
    let ready = work.join("new");
    let result = (|| {
        // Roaming and local app data may be on different drives. Finish the
        // entire copy and check it before moving the working version aside.
        std::fs::rename(&staged.root, &ready)
            .or_else(|_| copy_dir(&staged.root, &ready))
            .map_err(|e| format!("couldn't prepare the widget: {e}"))?;
        if check(&ready)?.0 != staged.id {
            return Err("the staged widget's id changed".into());
        }
        super::widget_backend::change_folder(&staged.id, target, || {
            let place = || std::fs::rename(&ready, target);
            if replacing {
                replace_widget(target, &work.join("previous"), place)
            } else {
                place().map_err(|e| format!("couldn't install: {e}"))
            }
        })
    })();
    cleanup_install(work);
    result
}

fn cleanup_install(work: &Path) {
    let _ = std::fs::remove_dir_all(work.join("new"));
    // Non-recursive so a retained backup always survives.
    let _ = std::fs::remove_dir(work);
}

/// Install a staged widget (replacing its installed version); its id. Blocking.
pub fn install(token: &str) -> Result<String, String> {
    let staged = STAGED.lock().unwrap().as_mut().and_then(|m| m.remove(token)).ok_or("nothing to install (pick the zip again)")?;
    let widgets = crate::paths::widgets_dir();
    std::fs::create_dir_all(&widgets).map_err(|e| e.to_string())?;
    let old = installed_folder(&staged.id);
    let target = old.clone().unwrap_or_else(|| widgets.join(&staged.id));
    let work = crate::paths::config_dir().join(format!("widget-install-{}-{token}", staged.id));
    let result = install_into(&staged, &target, old.is_some(), &work);
    let _ = std::fs::remove_dir_all(&staged.base);
    result?;
    log::info!("widgets: installed {} into {}", staged.id, target.display());
    Ok(staged.id)
}

pub fn cancel(token: &str) {
    if let Some(s) = STAGED.lock().unwrap().as_mut().and_then(|m| m.remove(token)) {
        let _ = std::fs::remove_dir_all(s.base);
    }
}

/// Move a widget's folder to the Recycle Bin and forget your consent for it; its
/// settings and storage stay, in case you install it again. Blocking.
pub fn remove(id: &str) -> Result<(), String> {
    let folder = installed_folder(id).ok_or("no such widget")?;
    super::first_party::check_removal(id, &folder)?;
    let name = std::fs::read_to_string(folder.join("widget.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|m| m.get("name").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| id.to_string());
    if let Err(e) = super::widget_backend::change_folder(id, &folder, || recycle(&folder)) {
        tell(format!("Couldn't remove {name}: {e}"));
        return Err(e);
    }
    tell(format!("Removed {name}; its folder is in the Recycle Bin."));
    let consents = state::get::<crate::widgets::Consents>("widget-consents").unwrap_or_default();
    if consents.0.contains_key(id) {
        crate::widgets::set_consent(id, None)?;
    }
    log::info!("widgets: removed {id} (to the Recycle Bin)");
    Ok(())
}

fn recycle(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW};
    use windows::core::PCWSTR;
    // A double-NUL-terminated list of one path.
    let mut from: Vec<u16> = path.as_os_str().encode_wide().collect();
    from.extend([0, 0]);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    // SAFETY: `from` outlives the call and is double-NUL-terminated as the API needs.
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 || op.fAnyOperationsAborted.as_bool() {
        return Err(format!("couldn't move it to the Recycle Bin (error {code})"));
    }
    Ok(())
}

// ---------- the offer in Settings ----------

/// What Settings → Sidebar offers to install (`widget-offer`): a checked widget, or why
/// a .zip can't be installed, or what just happened.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Offer {
    pub inspection: Option<Inspection>,
    pub message: Option<String>,
}

fn publish_offer(inspection: Option<Inspection>, message: Option<String>) {
    // A widget offered before and not taken goes with its staging folder.
    if let Some(old) = state::get::<Offer>("widget-offer").and_then(|o| o.inspection) {
        if inspection.as_ref().map(|i| &i.token) != Some(&old.token) {
            cancel(&old.token);
        }
    }
    state::publish("widget-offer", &Offer { inspection, message });
}

/// Say what just happened in place of an older message, keeping anything still offered.
fn tell(message: String) {
    let offer = state::get::<Offer>("widget-offer").unwrap_or_default();
    state::publish("widget-offer", &Offer { inspection: offer.inspection, message: Some(message) });
}

/// Offer `zip` (picked, or an update downloaded). Blocking.
pub fn offer_zip(zip: &Path) {
    match inspect(zip) {
        Ok(i) => publish_offer(Some(i), None),
        Err(e) => publish_offer(None, Some(format!("Can't install this: {e}"))),
    }
}

/// Install what's offered. Blocking.
pub fn install_offer() {
    let Some(i) = state::get::<Offer>("widget-offer").and_then(|o| o.inspection) else { return };
    let message = match install(&i.token) {
        Ok(_) if i.replaces.is_some() => format!("Updated {} to {}.", i.name, if i.version.is_empty() { "the new version" } else { &i.version }),
        Ok(_) => format!("Installed {}. Switch it on above to show it.", i.name),
        Err(e) => e,
    };
    state::publish("widget-offer", &Offer { inspection: None, message: Some(message) });
}

/// Drop what's offered.
pub fn cancel_offer() {
    publish_offer(None, None);
}

/// Windows' file dialog for a .zip; None when cancelled. Blocking (its own thread: COM).
pub fn pick_zip() -> Result<Option<PathBuf>, String> {
    pick_file(FileKind::Widget)
}

pub fn pick_settings() -> Result<Option<PathBuf>, String> {
    pick_file(FileKind::Settings)
}

pub fn pick_image() -> Result<Option<PathBuf>, String> {
    pick_file(FileKind::Image)
}

enum FileKind { Widget, Settings, Image }

fn pick_file(kind: FileKind) -> Result<Option<PathBuf>, String> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
    use windows::core::w;
    // SAFETY: COM on this thread for the dialog, released after; the returned string is
    // freed with CoTaskMemFree as the API requires.
    unsafe {
        let inited = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = (|| -> windows::core::Result<Option<PathBuf>> {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let (label, pattern, title) = match kind {
                FileKind::Image => (w!("Desktop image"), w!("*.jpg;*.jpeg;*.png;*.bmp"), w!("Choose a wallpaper")),
                FileKind::Settings => (w!("Vijver settings (*.vijver)"), w!("*.vijver"), w!("Import Vijver settings")),
                FileKind::Widget => (w!("Widget (*.zip)"), w!("*.zip"), w!("Install a widget")),
            };
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: label, pszSpec: pattern }])?;
            dialog.SetTitle(title)?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
            if let Err(e) = dialog.Show(None) {
                // ERROR_CANCELLED: closed without a file.
                if e.code().0 as u32 == 0x8007_04C7 {
                    return Ok(None);
                }
                return Err(e);
            }
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(name.0 as *const _));
            Ok(path)
        })();
        if inited {
            CoUninitialize();
        }
        result.map_err(|e| e.message().to_string())
    }
}

// ---------- updates ----------

#[derive(Clone, PartialEq, Debug)]
pub struct Available {
    pub version: String,
    pub notes: String,
}

/// `widget-updates`: the last check and what it found, by widget id.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct UpdatesState {
    pub checking: bool,
    /// Unix seconds.
    pub checked: Option<u64>,
    pub available: BTreeMap<String, Available>,
    pub errors: BTreeMap<String, String>,
}

/// Keep the advertised version and optional digest together with the URL.
#[derive(Clone)]
pub struct Download {
    pub url: String,
    version: String,
    sha256: Option<String>,
}

impl Download {
    pub fn parse(feed: &Value) -> Result<Self, String> {
        let version = feed["version"].as_str().unwrap_or("").trim();
        if version.is_empty() || version.len() > 20 {
            return Err("the update file has no usable version".into());
        }
        let url = feed["download"].as_str().ok_or("missing widget download")?;
        https(url)?;
        let sha256 = match feed.get("sha256") {
            None => None, // Older releases and third-party feeds without a digest.
            Some(Value::String(s)) if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) => Some(s.to_ascii_lowercase()),
            _ => return Err("invalid widget SHA-256".into()),
        };
        Ok(Self { url: url.into(), version: version.into(), sha256 })
    }

    fn verify(&self, zip: &Path) -> Result<(), String> {
        if let Some(expected) = &self.sha256 {
            let bytes = std::fs::read(zip).map_err(|e| e.to_string())?;
            if super::self_update::sha256(&bytes)? != *expected {
                return Err("widget checksum mismatch. Check for updates again.".into());
            }
        }
        Ok(())
    }

    fn matches(&self, requested: &str, id: &str, version: &str) -> bool {
        requested == id && version == self.version
    }
}

static DOWNLOADS: Mutex<Option<HashMap<String, Download>>> = Mutex::new(None);
static CHECKING: Mutex<()> = Mutex::new(());

fn publish_updates(f: impl FnOnce(&mut UpdatesState)) {
    let mut s = state::get::<UpdatesState>("widget-updates").unwrap_or_default();
    f(&mut s);
    state::publish("widget-updates", &s);
}

/// Compare versions like "1.10.2", "v2.0" or "1.3.0-beta.1": numeric parts as numbers
/// (a missing part counts as 0), and a pre-release before its release.
pub fn compare(a: &str, b: &str) -> Ordering {
    fn split(v: &str) -> (Vec<&str>, Option<&str>) {
        let v = v.trim().trim_start_matches(['v', 'V']);
        let v = v.split('+').next().unwrap_or("");
        let (core, pre) = match v.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (v, None),
        };
        (core.split('.').collect(), pre)
    }
    fn part(a: &str, b: &str) -> Ordering {
        match (a.parse::<u64>(), b.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            _ => a.cmp(b),
        }
    }
    let ((ca, pa), (cb, pb)) = (split(a), split(b));
    for i in 0..ca.len().max(cb.len()) {
        let o = part(ca.get(i).copied().unwrap_or("0"), cb.get(i).copied().unwrap_or("0"));
        if o != Ordering::Equal {
            return o;
        }
    }
    match (pa, pb) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => {
            let (xs, ys): (Vec<&str>, Vec<&str>) = (x.split('.').collect(), y.split('.').collect());
            for i in 0..xs.len().max(ys.len()) {
                match (xs.get(i), ys.get(i)) {
                    (Some(p), Some(q)) => {
                        let o = part(p, q);
                        if o != Ordering::Equal {
                            return o;
                        }
                    }
                    (Some(_), None) => return Ordering::Greater,
                    (None, Some(_)) => return Ordering::Less,
                    (None, None) => {}
                }
            }
            Ordering::Equal
        }
    }
}

/// curl.exe for one https GET: redirects followed (release downloads usually redirect)
/// but only to https; HTTP errors fail. Writes to `out` when given, else returns the body.
fn curl(url: &str, max: u64, out: Option<&Path>) -> Result<Vec<u8>, String> {
    https(url)?;
    let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    let mut cmd = Command::new(system.join("System32").join("curl.exe"));
    cmd.args(["-s", "-S", "-f", "-L", "--max-redirs", "5", "--proto", "=https", "--proto-redir", "=https", "--max-time", "60"]);
    cmd.args(["--max-filesize", &max.to_string(), "-A", "Vijver-widget-updates"]);
    if let Some(path) = out {
        cmd.arg("-o").arg(path);
    }
    cmd.arg("--").arg(url);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(NO_WINDOW);
    let output = cmd.output().map_err(|e| format!("curl.exe: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        // "curl: (22) The requested URL returned error: 404" → the part after the code.
        let line = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("no response").trim().trim_start_matches("curl: ");
        let reason = line.split_once(") ").filter(|(code, _)| code.starts_with('(')).map_or(line, |(_, rest)| rest);
        return Err(match output.status.code() {
            Some(63) => format!("larger than {} MB", max / 1024 / 1024),
            _ => reason.to_string(),
        });
    }
    if output.stdout.len() as u64 > max {
        return Err("too large".into());
    }
    Ok(output.stdout)
}

/// Installed widgets that have an update file: (id, version, update URL).
fn updatable() -> Vec<(String, String, String)> {
    let Ok(dir) = std::fs::read_dir(crate::paths::widgets_dir()) else { return Vec::new() };
    dir.flatten()
        .filter_map(|e| {
            let (id, m) = check(&e.path()).ok()?;
            let url = m.get("updates")?.as_str()?.to_string();
            Some((id, m.get("version").and_then(Value::as_str).unwrap_or("").to_string(), url))
        })
        .collect()
}

/// Whether any installed widget has an update file (Settings shows Check then).
pub fn any_updatable() -> bool {
    !updatable().is_empty()
}

/// Read every update file and publish what's newer than what's installed. Blocking.
pub fn check_updates() {
    let Ok(_one) = CHECKING.try_lock() else { return };
    publish_updates(|s| s.checking = true);
    let (mut available, mut errors, mut downloads) = (BTreeMap::new(), BTreeMap::new(), HashMap::new());
    for (id, version, url) in updatable() {
        let result = curl(&url, FEED_MAX, None).and_then(|body| {
            let feed: Value = serde_json::from_slice(&body).map_err(|e| format!("the update file isn't valid: {e}"))?;
            let download = Download::parse(&feed)?;
            Ok((download, feed.get("notes").and_then(Value::as_str).unwrap_or("").chars().take(300).collect::<String>()))
        });
        match result {
            Ok((download, notes)) if compare(&download.version, &version) == Ordering::Greater => {
                let newest = download.version.clone();
                log::info!("widget updates: {id} {version} → {newest}");
                downloads.insert(id.clone(), download);
                available.insert(id, Available { version: newest, notes });
            }
            Ok(_) => {}
            Err(e) => {
                log::warn!("widget updates: {id}: {e}");
                errors.insert(id, e);
            }
        }
    }
    *DOWNLOADS.lock().unwrap() = Some(downloads);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    publish_updates(|s| {
        s.checking = false;
        s.checked = Some(now);
        s.available = available;
        s.errors = errors;
    });
}

/// Drop updates that no longer apply (installed, or the widget removed).
fn refresh_updates() {
    let installed: HashMap<String, String> = updatable().into_iter().map(|(id, v, _)| (id, v)).collect();
    publish_updates(|s| {
        s.available.retain(|id, a| installed.get(id).is_some_and(|v| compare(&a.version, v) == Ordering::Greater));
        s.errors.retain(|id, _| installed.contains_key(id));
    });
}

/// Download a widget's newer version and offer it (as a picked .zip). Blocking.
pub fn download_update(id: &str) {
    download_and_offer(id, || DOWNLOADS.lock().unwrap().as_ref().and_then(|d| d.get(id).cloned()).ok_or("no update for this widget (check again)".into()));
}

/// An https file, at most `max` bytes, through Windows' curl.exe. Blocking.
pub fn fetch(url: &str, max: u64) -> Result<Vec<u8>, String> {
    curl(url, max, None)
}

/// Download widget `id`'s zip from the URL `url` gives and offer it in Settings → Sidebar,
/// or say there why not: an update, or one of Vijver's own widgets (first_party.rs).
/// Blocking.
pub fn download_and_offer(id: &str, get: impl FnOnce() -> Result<Download, String>) {
    let result = (|| {
        let download = get()?;
        let dir = staging_root()?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let zip = dir.join(format!("{}.zip", token()));
        let inspected = curl(&download.url, MAX_ZIP, Some(&zip)).and_then(|_| download.verify(&zip)).and_then(|_| inspect(&zip));
        let _ = std::fs::remove_file(&zip);
        let inspection = inspected.map_err(|e| format!("couldn't download {id}: {e}"))?;
        if !download.matches(id, &inspection.id, &inspection.version) {
            cancel(&inspection.token);
            return Err(format!("expected {id} {}, received {} {}. Check for updates again.", download.version, inspection.id, inspection.version));
        }
        Ok(inspection)
    })();
    match result {
        Ok(i) => publish_offer(Some(i), None),
        Err(e) => publish_offer(None, Some(e)),
    }
}

/// Clear staging left from a crash; check for updates a minute in, then daily.
pub fn init() {
    if let Ok(root) = staging_root() {
        let _ = std::fs::remove_dir_all(root);
    }
    state::publish("widgets-revision", &0u64);
    state::publish("widget-offer", &Offer::default());
    state::publish("widget-updates", &UpdatesState::default());
    std::thread::spawn(|| {
        std::thread::sleep(FIRST_CHECK);
        loop {
            check_updates();
            std::thread::sleep(EVERY);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn checks_download_digest_identity_and_advertised_version() {
        let temp = crate::paths::TestDir::new();
        let zip = temp.join("demo.zip");
        std::fs::write(&zip, b"example").unwrap();
        let mut feed = serde_json::json!({"download":"https://example.org/demo.zip","version":"2.0"});
        let legacy = Download::parse(&feed).unwrap();
        assert!(legacy.matches("demo", "demo", "2.0"));
        assert!(!legacy.matches("demo", "different", "2.0"));
        assert!(!legacy.matches("demo", "demo", "1.0"));
        feed["sha256"] = Value::String("invalid".into());
        assert!(Download::parse(&feed).is_err());
        feed["sha256"] = Value::String(super::super::self_update::sha256(b"example").unwrap().to_uppercase());
        let download = Download::parse(&feed).unwrap();
        download.verify(&zip).unwrap();
        std::fs::write(&zip, b"changed").unwrap();
        assert!(download.verify(&zip).is_err());
    }

    #[test]
    fn failed_install_restores_the_complete_old_folder() {
        let dir = crate::paths::TestDir::new();
        let target = dir.join("installed");
        let backup = dir.join("previous");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("old.txt"), "working").unwrap();
        let result = replace_widget(&target, &backup, || std::fs::rename(dir.join("missing"), &target));
        assert!(result.is_err());
        assert_eq!(std::fs::read_to_string(target.join("old.txt")).unwrap(), "working");
        assert!(!backup.exists());
    }

    #[test]
    fn blocked_restore_keeps_and_reports_the_backup_without_merging() {
        let dir = crate::paths::TestDir::new();
        let target = dir.join("installed");
        let work = dir.join("transaction");
        let backup = work.join("previous");
        std::fs::create_dir_all(work.join("new")).unwrap();
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("old.txt"), "working").unwrap();
        let error = replace_widget(&target, &backup, || {
            // Something else claimed the destination after the first rename.
            std::fs::create_dir(&target)?;
            std::fs::write(target.join("other.txt"), "unrelated")?;
            Err(std::io::Error::other("placement failed"))
        }).unwrap_err();
        cleanup_install(&work);
        assert!(!work.join("new").exists());
        assert!(error.contains(&backup.display().to_string()));
        assert_eq!(std::fs::read_to_string(backup.join("old.txt")).unwrap(), "working");
        assert_eq!(std::fs::read_to_string(target.join("other.txt")).unwrap(), "unrelated");
        assert!(!target.join("old.txt").exists());
    }

    #[test]
    fn prepares_before_replacing_and_cleans_up_only_on_success() {
        if !crate::config::in_private_process() { return; }
        std::fs::create_dir_all(crate::paths::config_dir()).unwrap();
        std::fs::write(crate::paths::config_file(), "").unwrap();
        let dir = crate::paths::TestDir::new();
        let target = dir.join("installed");
        let work = dir.join("transaction");
        let staged = Staged { base: dir.join("staging"), root: dir.join("staging/new"), id: "sample".into() };
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("old.txt"), "working").unwrap();
        let prepare = |id: &str| {
            std::fs::create_dir_all(&staged.root).unwrap();
            std::fs::write(staged.root.join("widget.json"), serde_json::json!({"id": id, "name": "Sample"}).to_string()).unwrap();
            std::fs::write(staged.root.join("index.tsx"), "new").unwrap();
        };
        prepare("different");
        assert!(install_into(&staged, &target, true, &work).is_err());
        assert_eq!(std::fs::read_to_string(target.join("old.txt")).unwrap(), "working");
        assert!(!work.exists());
        prepare("sample");
        install_into(&staged, &target, true, &work).unwrap();
        assert!(!target.join("old.txt").exists());
        assert_eq!(std::fs::read_to_string(target.join("index.tsx")).unwrap(), "new");
        assert!(!work.exists());
    }

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, data) in entries {
            z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn updated_native_helper_requires_consent_even_with_identical_manifest() {
        if !crate::config::in_private_process() { return; }
        use crate::widgets::{Consent, Consents, consent_of};
        let id = "test-helper";
        let folder = crate::paths::widgets_dir().join(id);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(crate::paths::config_file(), "").unwrap();
        let m = serde_json::json!({"id":id, "name":"Test", "backend":{"program":"helper.exe"}});
        std::fs::write(folder.join("widget.json"), m.to_string()).unwrap();
        std::fs::write(folder.join("index.tsx"), "").unwrap();
        std::fs::write(folder.join("helper.exe"), "one").unwrap();
        let mut consent = Consents::default();
        consent.0.insert(id.into(), Asks::of(&m).signature());
        assert_eq!(consent_of(id, &m, &consent), Consent::Pending);
        consent.0.insert(id.into(), crate::widgets::approval(id, &m).unwrap());
        let zip = crate::paths::config_dir().join("update.zip");
        for (bytes, changed) in [(b"one", false), (b"two", true)] {
            make_zip(&zip, &[("widget.json", m.to_string().as_bytes()), ("index.tsx", b""), ("helper.exe", bytes)]);
            let offer = inspect(&zip).unwrap();
            assert_eq!(offer.permissions_changed, changed);
            install(&offer.token).unwrap();
            assert_eq!(consent_of(id, &m, &consent), if changed { Consent::Pending } else { Consent::Granted });
        }
    }

    #[test]
    fn unpack_refuses_escapes_and_finds_the_root() {
        let dir = std::env::temp_dir().join(format!("vijver-zip-test-{}", token()));
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.zip");
        make_zip(&bad, &[("../evil.txt", b"x")]);
        assert!(unpack(&bad, &dir.join("out-bad")).is_err());
        let good = dir.join("good.zip");
        make_zip(&good, &[("my-widget/widget.json", b"{}"), ("my-widget/index.tsx", b"x")]);
        let out = dir.join("out-good");
        assert_eq!(unpack(&good, &out).unwrap().0, 2);
        assert_eq!(widget_root(&out).unwrap(), out.join("my-widget"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn checks_manifests() {
        let dir = std::env::temp_dir().join(format!("vijver-check-{}", token()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.tsx"), "x").unwrap();
        let write = |m: &str| std::fs::write(dir.join("widget.json"), m).unwrap();
        write(r#"{"id":"clock","name":"Clock"}"#);
        assert!(check(&dir).unwrap_err().contains("built-in"));
        write(r#"{"id":"Bad Id","name":"x"}"#);
        assert!(check(&dir).is_err());
        write(r#"{"id":"ok","name":"Ok","permissions":{"fetch":["not a host"]}}"#);
        assert!(check(&dir).is_err());
        write(r#"{"id":"ok","name":"Ok","updates":"http://example.com/u.json"}"#);
        assert!(check(&dir).is_err());
        write(r#"{"id":"ok","name":"Ok","permissions":{"fetch":["api.github.com"]}}"#);
        assert_eq!(check(&dir).unwrap().0, "ok");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(compare("1.10.0", "1.9.3"), Ordering::Greater);
        assert_eq!(compare("v2.0", "2.0.0"), Ordering::Equal);
        assert_eq!(compare("1.3.0-beta.1", "1.3.0"), Ordering::Less);
        assert_eq!(compare("1.3.0-beta.2", "1.3.0-beta.10"), Ordering::Less);
        assert_eq!(compare("0.9", "1.0"), Ordering::Less);
    }
}
