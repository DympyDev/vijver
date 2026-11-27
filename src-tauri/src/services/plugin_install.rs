//! Installing third-party widgets from a .zip, updating them, and removing them.
//!
//! Installing is two steps, so you see what you're about to install first:
//! 1. `plugin_zip_inspect`: unpack into a staging folder (outside the widgets folder,
//!    so a half-unpacked widget never shows up), refusing paths that escape it, links,
//!    more than 1000 files or 50 MB; find `widget.json` at the top or in the zip's one
//!    top-level folder; validate it like discovery does. Returns what it is, whether it
//!    replaces an installed widget, and whether its permissions changed.
//! 2. `plugin_zip_install` moves it into the widgets folder (an update replaces the old
//!    folder, which is put back if that fails) or `plugin_zip_cancel` discards it.
//!
//! Settings and storage are kept by id, so an update keeps them; consent covers exact
//! permissions, so an update that asks for more waits for your OK again.
//! `plugin_remove` moves a widget's folder to the Recycle Bin.
//!
//! A .zip dropped on a sidebar or on Settings (`plugin_zip_dropped`) is inspected the
//! same way and offered in Settings > Appearance > Sidebar, which opens for it: the
//! offer is published as `widget-offer` and taken once by that page
//! (`plugin_offer_take`).

use crate::paths;
use serde::Serialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, WebviewWindow};

const MAX_FILES: usize = 1000;
const MAX_BYTES: u64 = 50 * 1024 * 1024;
const MAX_ZIP: u64 = 20 * 1024 * 1024;

struct Staged {
    /// The staging folder (removed afterwards).
    base: PathBuf,
    /// The widget's folder inside it (the one with widget.json).
    root: PathBuf,
    id: String,
}

static STAGED: Mutex<Option<HashMap<String, Staged>>> = Mutex::new(None);
static COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn staging_root() -> Result<PathBuf, String> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("vijver").join("widget-staging")).ok_or_else(|| "no local app data folder".into())
}

pub(crate) fn token() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{nanos:x}{:x}", COUNTER.fetch_add(1, Ordering::Relaxed))
}

// ---------- picking a file ----------

/// Windows' file dialog for a .zip, over the Settings window. None when cancelled.
#[tauri::command]
pub async fn plugin_pick_zip(window: WebviewWindow) -> Result<Option<String>, String> {
    let owner = window.hwnd().map(|h| h.0 as isize).unwrap_or(0);
    tauri::async_runtime::spawn_blocking(move || pick(owner)).await.map_err(|e| e.to_string())?
}

fn pick(owner: isize) -> Result<Option<String>, String> {
    use windows::core::w;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH};
    unsafe {
        let inited = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = (|| -> windows::core::Result<Option<String>> {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Widget (*.zip)"), pszSpec: w!("*.zip") }])?;
            dialog.SetTitle(w!("Install a widget"))?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
            let parent = (owner != 0).then(|| HWND(owner as *mut _));
            if let Err(e) = dialog.Show(parent) {
                // ERROR_CANCELLED: the dialog was closed without a file.
                if e.code().0 as u32 == 0x8007_04C7 {
                    return Ok(None);
                }
                return Err(e);
            }
            let item = dialog.GetResult()?;
            let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string().ok();
            CoTaskMemFree(Some(name.0 as *const _));
            Ok(path)
        })();
        if inited {
            CoUninitialize();
        }
        result.map_err(|e| e.message().to_string())
    }
}

// ---------- inspecting ----------

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    pub token: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub permissions: super::plugins::Permissions,
    /// The installed version it replaces, if one is installed.
    pub replaces: Option<String>,
    /// An update that asks for different permissions (it will need your OK again).
    pub permissions_changed: bool,
    pub files: usize,
    pub bytes: u64,
}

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

/// The folder of the installed widget with this id (usable or not), if any.
fn installed_folder(id: &str) -> Option<PathBuf> {
    std::fs::read_dir(paths::widgets_dir()).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).find(|p| super::plugins::load(p).id == id)
}

#[tauri::command]
pub async fn plugin_zip_inspect(path: String) -> Result<Inspection, String> {
    tauri::async_runtime::spawn_blocking(move || inspect(Path::new(&path))).await.map_err(|e| e.to_string())?
}

pub(crate) fn inspect(zip: &Path) -> Result<Inspection, String> {
    let token = token();
    let base = staging_root()?.join(&token);
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let result = (|| {
        let (files, bytes) = unpack(zip, &base)?;
        let root = widget_root(&base).ok_or("no widget.json at the top of the zip (or in its one folder)")?;
        let plugin = super::plugins::load(&root);
        if let Some(error) = plugin.error {
            return Err(error);
        }
        let installed = installed_folder(&plugin.id).map(|dir| super::plugins::load(&dir));
        Ok((root, plugin, installed, files, bytes))
    })();
    match result {
        Ok((root, plugin, installed, files, bytes)) => {
            let inspection = Inspection {
                token: token.clone(),
                id: plugin.id.clone(),
                name: plugin.name.clone(),
                version: plugin.version.clone(),
                author: plugin.author.clone(),
                description: plugin.description.clone(),
                permissions_changed: installed.as_ref().is_some_and(|p| p.permissions.signature() != plugin.permissions.signature()),
                replaces: installed.map(|p| if p.version.is_empty() { "an installed version".into() } else { p.version }),
                permissions: plugin.permissions,
                files,
                bytes,
            };
            STAGED.lock().unwrap().get_or_insert_with(HashMap::new).insert(token, Staged { base, root, id: plugin.id });
            Ok(inspection)
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&base);
            Err(e)
        }
    }
}

// ---------- installing ----------

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let target = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), target)?;
        }
    }
    Ok(())
}

/// Move a folder, copying when it has to cross drives.
fn move_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to).or_else(|_| copy_dir(from, to).and_then(|_| std::fs::remove_dir_all(from)))
}

#[tauri::command]
pub fn plugin_zip_install(app: AppHandle, token: String) -> Result<String, String> {
    let staged = STAGED.lock().unwrap().as_mut().and_then(|m| m.remove(&token)).ok_or("nothing to install (inspect the zip again)")?;
    let widgets = paths::widgets_dir();
    std::fs::create_dir_all(&widgets).map_err(|e| e.to_string())?;
    let old = installed_folder(&staged.id);
    let target = old.clone().unwrap_or_else(|| widgets.join(&staged.id));
    let backup = staged.base.with_extension("previous");
    let result = (|| {
        if let Some(old) = &old {
            move_dir(old, &backup).map_err(|e| format!("couldn't move the installed version aside: {e}"))?;
        }
        if let Err(e) = move_dir(&staged.root, &target) {
            // Put the installed version back.
            if old.is_some() {
                let _ = move_dir(&backup, &target);
            }
            return Err(format!("couldn't install: {e}"));
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&staged.base);
    let _ = std::fs::remove_dir_all(&backup);
    result?;
    log::info!("widgets: installed {} into {}", staged.id, target.display());
    super::plugins::reload(&app);
    super::plugin_updates::refresh(&app);
    Ok(staged.id)
}

#[tauri::command]
pub fn plugin_zip_cancel(token: String) {
    if let Some(s) = STAGED.lock().unwrap().as_mut().and_then(|m| m.remove(&token)) {
        let _ = std::fs::remove_dir_all(s.base);
    }
}

// ---------- removing ----------

/// Move a widget's folder to the Recycle Bin and forget your consent for it. Its
/// settings and storage stay, in case you install it again.
#[tauri::command]
pub fn plugin_remove(app: AppHandle, id: String) -> Result<(), String> {
    let folder = installed_folder(&id).ok_or("no such widget")?;
    recycle(&folder)?;
    let mut consent = super::plugin_api::consents();
    if consent.remove(&id).is_some() {
        let _ = std::fs::write(paths::config_dir().join("widget-consent.json"), serde_json::to_string_pretty(&consent).unwrap_or_default());
    }
    log::info!("widgets: removed {id} (to the Recycle Bin)");
    super::plugins::reload(&app);
    super::plugin_updates::refresh(&app);
    Ok(())
}

// ---------- dropping a .zip ----------

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub revision: u64,
    pub inspection: Option<Inspection>,
    pub error: Option<String>,
}

static OFFER: Mutex<Option<Offer>> = Mutex::new(None);

fn publish_offer(app: &AppHandle, inspection: Option<Inspection>, error: Option<String>) {
    let offer = {
        let mut guard = OFFER.lock().unwrap();
        let revision = guard.as_ref().map_or(0, |o| o.revision) + 1;
        // An offer nobody took is discarded with its staging folder.
        if let Some(old) = guard.as_ref().and_then(|o| o.inspection.as_ref()) {
            plugin_zip_cancel(old.token.clone());
        }
        let offer = Offer { revision, inspection, error };
        *guard = Some(offer.clone());
        offer
    };
    crate::state::publish(app, "widget-offer", &offer);
}

/// Files dropped on a sidebar or on Settings: inspect the first .zip and offer it in
/// Settings > Appearance > Sidebar, opened (or switched to) for it.
#[tauri::command]
pub async fn plugin_zip_dropped(app: AppHandle, window: WebviewWindow, paths: Vec<String>) -> Result<(), String> {
    let zip = paths.into_iter().find(|p| p.to_ascii_lowercase().ends_with(".zip"));
    let result = match zip {
        Some(path) => tauri::async_runtime::spawn_blocking(move || inspect(Path::new(&path))).await.map_err(|e| e.to_string())?,
        None => Err("only a widget's .zip can be installed by dropping it".into()),
    };
    match result {
        Ok(inspection) => publish_offer(&app, Some(inspection), None),
        Err(e) => publish_offer(&app, None, Some(format!("Can't install this: {e}"))),
    }
    if window.label() == "settings" {
        crate::shell::settings::show_page(&app, "sidebar");
        Ok(())
    } else {
        // From a sidebar: open Settings on that sidebar's screen.
        crate::shell::settings::open(&app, &window, "sidebar")
    }
}

/// The dropped widget waiting to be offered, once (the page that shows it takes it).
#[tauri::command]
pub fn plugin_offer_take(app: AppHandle) -> Option<Offer> {
    let taken = OFFER.lock().unwrap().as_mut().and_then(|o| {
        let had = o.inspection.is_some() || o.error.is_some();
        let taken = had.then(|| o.clone());
        o.inspection = None;
        o.error = None;
        taken
    });
    if taken.is_some() {
        let offer = OFFER.lock().unwrap().clone().unwrap_or_default();
        crate::state::publish(&app, "widget-offer", &offer);
    }
    taken
}

fn recycle(path: &Path) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
    // A double-NUL-terminated list of one path.
    let mut from: Vec<u16> = path.as_os_str().encode_wide_compat();
    from.extend([0, 0]);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 || op.fAnyOperationsAborted.as_bool() {
        return Err(format!("couldn't move it to the Recycle Bin (error {code})"));
    }
    Ok(())
}

trait EncodeWide {
    fn encode_wide_compat(&self) -> Vec<u16>;
}
impl EncodeWide for std::ffi::OsStr {
    fn encode_wide_compat(&self) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        self.encode_wide().collect()
    }
}

/// Clear staging left over from a crash.
pub fn init() {
    if let Ok(root) = staging_root() {
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, data) in entries {
            z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn unpack_refuses_escapes_and_finds_the_root() {
        let dir = std::env::temp_dir().join(format!("vijver-zip-test-{}", token()));
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.zip");
        make_zip(&bad, &[("../evil.txt", b"x")]);
        assert!(unpack(&bad, &dir.join("out-bad")).is_err());
        let good = dir.join("good.zip");
        make_zip(&good, &[("my-widget/widget.json", b"{}"), ("my-widget/index.html", b"<p>")]);
        let out = dir.join("out-good");
        assert_eq!(unpack(&good, &out).unwrap().0, 2);
        assert_eq!(widget_root(&out).unwrap(), out.join("my-widget"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
