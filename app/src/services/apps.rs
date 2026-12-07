//! Launcher backend (Pond uses Vicinae; this is Vijver's own).
//!
//! - Apps: everything in `shell:AppsFolder`, the list the Start menu shows (Win32
//!   shortcuts, Store/UWP apps, PWAs) as (display name, parsing name). Launching goes
//!   through the same folder, so Windows picks the right activation path. Icons reuse
//!   `icons::app_icon` with an "aumid:<parsing name>" key.
//! - History: launch counts + last use in `%APPDATA%\vijver\launcher-history.json`, for
//!   frecency ranking in the frontend.
//! - System actions: lock, sleep, restart, shut down, sign out.

use crate::paths;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::PWSTR;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem, KF_FLAG_DEFAULT,
    SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon_key: String,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct Use {
    pub count: u32,
    /// Unix seconds.
    pub last: u64,
}

type Reply = Sender<Vec<App>>;
static WORKER: OnceLock<Mutex<Sender<Reply>>> = OnceLock::new();
/// The latest index, for lookups outside the launcher (notification icons).
static LATEST: Mutex<Vec<App>> = Mutex::new(Vec::new());

/// Icon key of the Start-menu app with this display name (case-insensitive), if indexed.
/// The Start-menu app a winget package most likely is, by the package's name: the same
/// name, the name without a suffix like " (User)", or else the app whose name contains
/// it or is contained in it (5 letters or more; the closest in length wins), as
/// "Microsoft Visual Studio Code (User)" is "Visual Studio Code".
pub fn icon_key_for_package(name: &str) -> Option<String> {
    let full = name.trim().to_lowercase();
    let base = full.split(" (").next().unwrap_or(&full).trim().to_string();
    let apps = LATEST.lock().unwrap();
    let named = |n: &str| apps.iter().find(|a| a.name.to_lowercase() == n);
    named(&full)
        .or_else(|| named(&base))
        .or_else(|| {
            apps.iter()
                .filter(|a| {
                    let n = a.name.to_lowercase();
                    n.len().min(base.len()) >= 5 && (base.contains(&n) || n.contains(&base))
                })
                .min_by_key(|a| a.name.len().abs_diff(base.len()))
        })
        .map(|a| a.icon_key.clone())
}

pub fn icon_key_by_name(name: &str) -> Option<String> {
    let name = name.trim().to_lowercase();
    LATEST.lock().unwrap().iter().find(|a| a.name.to_lowercase() == name).map(|a| a.icon_key.clone())
}

unsafe fn name_of(item: &IShellItem, kind: SIGDN) -> Option<String> {
    unsafe {
        let p: PWSTR = item.GetDisplayName(kind).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// Start-menu clutter that isn't an app.
fn is_noise(name: &str, id: &str) -> bool {
    let n = name.to_lowercase();
    let i = id.to_lowercase();
    n.starts_with("uninstall")
        || n.ends_with(" uninstall")
        || n.contains("readme")
        || n.ends_with(" help")
        || n.ends_with(" documentation")
        || [".url", ".html", ".htm", ".chm", ".txt", ".pdf", ".rtf"].iter().any(|ext| i.ends_with(ext))
        || i.starts_with("http")
}

fn enumerate() -> Vec<App> {
    let started = Instant::now();
    let mut apps: Vec<App> = Vec::new();
    unsafe {
        let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else {
            return apps;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return apps };
        loop {
            let mut batch: [Option<IShellItem>; 64] = std::array::from_fn(|_| None);
            let mut fetched = 0;
            if items.Next(&mut batch, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            for slot in &mut batch[..fetched as usize] {
                let Some(item) = slot.take() else { continue };
                let (Some(name), Some(id)) = (name_of(&item, SIGDN_NORMALDISPLAY), name_of(&item, SIGDN_PARENTRELATIVEPARSING)) else {
                    continue;
                };
                if name.trim().is_empty() || is_noise(&name, &id) {
                    continue;
                }
                apps.push(App { icon_key: format!("aumid:{id}"), id, name });
            }
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps.dedup_by(|a, b| a.name == b.name);
    log::info!("launcher: {} apps indexed in {} ms", apps.len(), started.elapsed().as_millis());
    *LATEST.lock().unwrap() = apps.clone();
    apps
}

fn worker() -> &'static Mutex<Sender<Reply>> {
    WORKER.get_or_init(|| {
        let (tx, rx) = channel::<Reply>();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            let mut cache: Option<(Instant, Vec<App>)> = None;
            for reply in rx {
                match &cache {
                    // Cold start: enumerate before answering.
                    None => {
                        let apps = enumerate();
                        super::icons::warm(apps.iter().map(|a| a.icon_key.clone()).collect());
                        let _ = reply.send(apps.clone());
                        cache = Some((Instant::now(), apps));
                    }
                    // Stale (>30 s): answer immediately with the cached list, then refresh
                    // in the background so opening the launcher never stalls on Shell COM.
                    Some((t, apps)) if t.elapsed() > Duration::from_secs(30) => {
                        let _ = reply.send(apps.clone());
                        let fresh = enumerate();
                        super::icons::warm(fresh.iter().map(|a| a.icon_key.clone()).collect());
                        cache = Some((Instant::now(), fresh));
                    }
                    Some((_, apps)) => {
                        let _ = reply.send(apps.clone());
                    }
                }
            }
        });
        Mutex::new(tx)
    })
}

/// Warm the index at startup so the first Alt+Space is instant.
pub fn init() {
    let (tx, _rx) = channel();
    let _ = worker().lock().unwrap().send(tx);
}

/// Blocking: waits for the index (run it off the UI thread).
pub fn launcher_apps() -> Vec<App> {
    let (tx, rx) = channel();
    if worker().lock().unwrap().send(tx).is_err() {
        return vec![];
    }
    rx.recv().unwrap_or_default()
}

// ---------- history ----------

fn history_path() -> std::path::PathBuf {
    paths::config_dir().join("launcher-history.json")
}

static HISTORY: Mutex<Option<HashMap<String, Use>>> = Mutex::new(None);

fn load_history() -> HashMap<String, Use> {
    std::fs::read_to_string(history_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn launcher_history() -> HashMap<String, Use> {
    HISTORY.lock().unwrap().get_or_insert_with(load_history).clone()
}

fn record(id: &str) {
    let json = {
        let mut guard = HISTORY.lock().unwrap();
        let h = guard.get_or_insert_with(load_history);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let e = h.entry(id.to_string()).or_default();
        e.count += 1;
        e.last = now;
        serde_json::to_string(h).ok()
    };
    if let Some(json) = json {
        let _ = std::fs::write(history_path(), json);
    }
}

/// Forget an item's launches (Remove from recent): it leaves Recent and loses its
/// frecency boost in search.
pub fn launcher_forget(id: &str) {
    let json = {
        let mut guard = HISTORY.lock().unwrap();
        let h = guard.get_or_insert_with(load_history);
        if h.remove(id).is_some() { serde_json::to_string(h).ok() } else { None }
    };
    if let Some(json) = json {
        let _ = std::fs::write(history_path(), json);
    }
}

/// Display name of an indexed Start-menu app by its id, if indexed.
pub fn name_by_id(id: &str) -> Option<String> {
    LATEST.lock().unwrap().iter().find(|a| a.id == id).map(|a| a.name.clone())
}

// ---------- actions ----------

pub fn launcher_launch(id: String) -> Result<(), String> {
    super::open_uri(&format!("shell:AppsFolder\\{id}"))?;
    record(&id);
    Ok(())
}

/// Record use of a built-in command (so frecency covers them too).
pub fn launcher_record(id: String) {
    record(&id);
}

pub fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("only http(s) URLs".into());
    }
    super::open_uri(&url)
}

pub fn system_action(action: String) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let shutdown = |args: &[&str]| {
        std::process::Command::new("shutdown.exe")
            .args(args)
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    match action.as_str() {
        "lock" => unsafe { windows::Win32::System::Shutdown::LockWorkStation().map_err(|e| e.to_string()) },
        "sleep" => {
            let ok = unsafe { windows::Win32::System::Power::SetSuspendState(false, false, false) };
            if ok { Ok(()) } else { Err("sleep failed".into()) }
        }
        "restart" => shutdown(&["/r", "/t", "0"]),
        "shutdown" => shutdown(&["/s", "/t", "0"]),
        "signout" => shutdown(&["/l"]),
        _ => Err(format!("unknown action {action}")),
    }
}

// ---------- the launcher's action panel ----------

/// Executable behind a Start-menu shortcut (its app id), for "Run as administrator" and
/// "Open file location", and to match running Win32 windows. None for Store apps and
/// shortcuts to something else. Needs COM on the calling thread.
pub fn target_exe(id: &str) -> Option<String> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
    use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&windows::core::HSTRING::from(format!("shell:AppsFolder\\{id}")), None).ok()?;
        let p = item.GetString(&PKEY_Link_TargetParsingPath).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| s.to_ascii_lowercase().ends_with(".exe") && std::path::Path::new(s).is_file())
    }
}

/// [`target_exe`] from any thread (blocking: run it off the UI thread).
pub fn launcher_target(id: &str) -> Option<String> {
    let _com = super::win::ComGuard::sta();
    target_exe(id)
}

/// Start an app's executable elevated (Windows asks first), and count it as a launch.
pub fn launcher_run_as_admin(id: String, exe: String) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let r = unsafe { ShellExecuteW(None, &windows::core::HSTRING::from("runas"), &windows::core::HSTRING::from(exe.as_str()), None, None, SW_SHOWNORMAL) };
    // 5 (access denied): the UAC prompt was declined.
    if r.0 as isize > 32 {
        record(&id);
        Ok(())
    } else if r.0 as isize == 5 {
        Ok(())
    } else {
        Err(format!("couldn't start {exe} as administrator"))
    }
}

/// Show a file selected in Explorer.
pub fn reveal(path: String) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    // Explorer wants `/select,"C:\Program Files\…"`: quoting the whole argument (what
    // `arg` does for a path with spaces) opens Documents instead.
    std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn().map(|_| ()).map_err(|e| e.to_string())
}
