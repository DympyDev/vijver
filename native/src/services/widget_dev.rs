//! Widgets linked for development: `vijver widget dev <folder>` (widget_cli.rs) asks
//! the running Vijver to load a widget from the folder it's being written in, for as
//! long as that command runs. Published as `dev-widgets` (their ids).
//!
//! - A linked widget is found by its manifest's `id` before an installed one with the
//!   same id (widgets.rs `locate`), so working on a widget you also have installed
//!   shows your working copy.
//! - It sits at the top of the sidebar's top stack unless the sidebar shows it already
//!   (app.rs), without touching `config.toml`.
//! - Its folder is watched as the widgets folder is, so a save reloads it.
//! - The link ends when the command asks (Ctrl+C) or when its process ends, however it
//!   ends: Vijver waits on the process.
//!
//! Consent works as for any widget: what it asks for waits for your OK in Settings.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::Value;

use crate::hub::{self, AppHandle};

struct Link {
    dir: PathBuf,
    /// The `vijver widget dev` process that asked for it.
    pid: u32,
}

/// Linked widgets by id.
static LINKS: Mutex<BTreeMap<String, Link>> = Mutex::new(BTreeMap::new());

/// The ids of the linked widgets.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct DevWidgets(pub Vec<String>);

/// The folder a widget is linked from, if it is.
pub fn dir_of(id: &str) -> Option<PathBuf> {
    LINKS.lock().unwrap().get(id).map(|l| l.dir.clone())
}

/// The linked widgets' ids.
pub fn ids() -> Vec<String> {
    LINKS.lock().unwrap().keys().cloned().collect()
}

fn publish() {
    hub::publish(&AppHandle, "dev-widgets", &DevWidgets(ids()));
    // Cards that showed the installed widget with this id build again from the link
    // (and back).
    crate::services::widget_install::changed();
}

/// The widget id of a folder with a `widget.json`.
pub fn id_of(dir: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(dir.join("widget.json")).map_err(|e| format!("{}: no widget.json ({e})", dir.display()))?;
    let manifest: Value = serde_json::from_str(&text).map_err(|e| format!("widget.json: {e}"))?;
    let folder = dir.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    Ok(crate::widgets::widget_id(&folder, &manifest))
}

/// Load the widget in `dir` from there until process `pid` ends or [`unlink`].
pub fn link(dir: &Path, pid: u32) -> Result<String, String> {
    let dir = dir.canonicalize().map_err(|e| format!("{}: {e}", dir.display()))?;
    let dir = PathBuf::from(dir.to_string_lossy().trim_start_matches(r"\\?\"));
    let id = id_of(&dir)?;
    let before = LINKS.lock().unwrap().insert(id.clone(), Link { dir: dir.clone(), pid });
    if let Some(old) = before.filter(|old| old.dir != dir) {
        crate::services::widget_watch::unwatch_linked(old.dir);
    }
    crate::services::widget_watch::watch_linked(dir.clone(), id.clone());
    log::info!("widget {id}: linked for development from {}", dir.display());
    publish();
    // The link lasts as long as the process that asked for it.
    let watched = id.clone();
    std::thread::spawn(move || {
        wait_for_exit(pid);
        let still = LINKS.lock().unwrap().get(&watched).is_some_and(|l| l.pid == pid);
        if still {
            unlink_id(&watched);
        }
    });
    Ok(id)
}

/// Stop loading the widget linked from `dir`.
pub fn unlink(dir: &Path) {
    let dir = dir.canonicalize().map(|d| PathBuf::from(d.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap_or_else(|_| dir.to_path_buf());
    let id = LINKS.lock().unwrap().iter().find(|(_, l)| l.dir == dir).map(|(id, _)| id.clone());
    match id {
        Some(id) => unlink_id(&id),
        None => log::warn!("widget dev: {} isn't linked", dir.display()),
    }
}

fn unlink_id(id: &str) {
    let Some(link) = LINKS.lock().unwrap().remove(id) else { return };
    crate::services::widget_watch::unwatch_linked(link.dir);
    // Its backend (if any) stops with the card; what it asked for stays decided.
    log::info!("widget {id}: unlinked");
    publish();
}

/// Blocks until process `pid` ends (at once if it isn't there).
fn wait_for_exit(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    // SAFETY: a handle opened, waited on and closed here.
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, INFINITE);
            let _ = CloseHandle(h);
        }
    }
}

pub fn init(app: &AppHandle) {
    hub::publish(app, "dev-widgets", &DevWidgets::default());
}
