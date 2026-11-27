//! Update checks for third-party widgets.
//!
//! A widget opts in with `"updates": "https://…/update.json"` in its widget.json. That
//! file says what the newest version is and where its .zip is:
//!
//! ```json
//! { "version": "1.3.0", "download": "https://…/my-widget-1.3.0.zip", "notes": "What changed" }
//! ```
//!
//! Vijver reads it a minute after starting, then once a day, or when you press Check
//! in Settings (all through Windows' curl.exe, https only). A newer version shows in
//! Settings; updating downloads the .zip and hands it to the normal install flow
//! (plugin_install.rs), so you see what it is and what it asks for before it replaces
//! the installed one. The download must be the same widget (same id).
//!
//! Publishes `plugin-updates` = { checking, checked (unix seconds), available: { id →
//! { version, notes } }, errors: { id → message } }.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;
use tauri::AppHandle;

use crate::state;

const NO_WINDOW: u32 = 0x0800_0000;
const FEED_MAX: usize = 64 * 1024;
const ZIP_MAX: u64 = 20 * 1024 * 1024;
const FIRST_CHECK: Duration = Duration::from_secs(60);
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Serialize, Clone, PartialEq)]
pub struct Available {
    pub version: String,
    pub notes: String,
}

#[derive(Serialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdatesState {
    pub checking: bool,
    pub checked: Option<u64>,
    pub available: BTreeMap<String, Available>,
    pub errors: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Feed {
    version: String,
    download: String,
    #[serde(default)]
    notes: String,
}

static STATE: Mutex<Option<UpdatesState>> = Mutex::new(None);
/// Widget id → the .zip of its newer version.
static DOWNLOADS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
/// One check at a time.
static CHECKING: Mutex<()> = Mutex::new(());

fn publish(app: &AppHandle, f: impl FnOnce(&mut UpdatesState)) {
    let s = {
        let mut guard = STATE.lock().unwrap();
        let s = guard.get_or_insert_with(Default::default);
        f(s);
        s.clone()
    };
    state::publish(app, "plugin-updates", &s);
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

fn https(url: &str) -> Result<tauri::Url, String> {
    let parsed = tauri::Url::parse(url).map_err(|_| format!("\"{url}\" isn't a URL"))?;
    if parsed.scheme() != "https" || parsed.host_str().is_none() {
        return Err(format!("\"{url}\" isn't an https URL"));
    }
    Ok(parsed)
}

/// curl.exe for one https GET: redirects followed (release downloads usually redirect)
/// but only to https, HTTP errors fail. Writes to `out` when given, else returns the body.
fn curl(url: &str, max: u64, out: Option<&Path>) -> Result<Vec<u8>, String> {
    let url = https(url)?;
    let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    let mut cmd = Command::new(system.join("System32").join("curl.exe"));
    cmd.args(["-s", "-S", "-f", "-L", "--max-redirs", "5", "--proto", "=https", "--proto-redir", "=https", "--max-time", "60"]);
    cmd.args(["--max-filesize", &max.to_string(), "-A", "Vijver-widget-updates"]);
    if let Some(path) = out {
        cmd.arg("-o").arg(path);
    }
    cmd.arg("--").arg(url.as_str());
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

/// Read every update feed and publish what's newer than what's installed.
pub fn check(app: &AppHandle) {
    let Ok(_one) = CHECKING.try_lock() else { return };
    let widgets: Vec<_> = super::plugins::all_usable().into_iter().filter(|p| p.updates.is_some()).collect();
    publish(app, |s| s.checking = true);
    let mut available = BTreeMap::new();
    let mut errors = BTreeMap::new();
    let mut downloads = HashMap::new();
    for w in &widgets {
        let url = w.updates.as_deref().unwrap_or_default();
        let result = curl(url, FEED_MAX as u64, None).and_then(|body| {
            let feed: Feed = serde_json::from_slice(&body).map_err(|e| format!("the update file isn't valid: {e}"))?;
            if feed.version.trim().is_empty() || feed.version.len() > 20 {
                return Err("the update file has no usable version".into());
            }
            https(&feed.download)?;
            Ok(feed)
        });
        match result {
            Ok(feed) if compare(&feed.version, &w.version) == Ordering::Greater => {
                log::info!("widget updates: {} {} → {}", w.id, w.version, feed.version);
                downloads.insert(w.id.clone(), feed.download);
                available.insert(w.id.clone(), Available { version: feed.version.trim().into(), notes: feed.notes.chars().take(300).collect() });
            }
            Ok(_) => {}
            Err(e) => {
                log::warn!("widget updates: {}: {e}", w.id);
                errors.insert(w.id.clone(), e);
            }
        }
    }
    *DOWNLOADS.lock().unwrap() = Some(downloads);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    publish(app, |s| {
        s.checking = false;
        s.checked = Some(now);
        s.available = available;
        s.errors = errors;
    });
}

/// Drop updates that no longer apply (installed, or the widget removed).
pub fn refresh(app: &AppHandle) {
    let installed: HashMap<String, String> = super::plugins::all_usable().into_iter().map(|p| (p.id, p.version)).collect();
    publish(app, |s| {
        s.available.retain(|id, a| installed.get(id).is_some_and(|v| compare(&a.version, v) == Ordering::Greater));
        s.errors.retain(|id, _| installed.contains_key(id));
    });
}

#[tauri::command]
pub async fn plugin_updates_check(app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || check(&app)).await;
}

/// Download a widget's newer version and inspect it for installing (as a dropped or
/// picked .zip would be).
#[tauri::command]
pub async fn plugin_update_download(id: String) -> Result<super::plugin_install::Inspection, String> {
    tauri::async_runtime::spawn_blocking(move || download(&id)).await.map_err(|e| e.to_string())?
}

fn download(id: &str) -> Result<super::plugin_install::Inspection, String> {
    let url = DOWNLOADS.lock().unwrap().as_ref().and_then(|d| d.get(id).cloned()).ok_or("no update for this widget (check again)")?;
    let dir = super::plugin_install::staging_root()?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let zip = dir.join(format!("{}.zip", super::plugin_install::token()));
    let result = curl(&url, ZIP_MAX, Some(&zip)).and_then(|_| super::plugin_install::inspect(&zip));
    let _ = std::fs::remove_file(&zip);
    let inspection = result.map_err(|e| format!("couldn't download the update: {e}"))?;
    if inspection.id != id {
        super::plugin_install::plugin_zip_cancel(inspection.token.clone());
        return Err(format!("the download is a different widget (\"{}\")", inspection.id));
    }
    Ok(inspection)
}

pub fn init(app: &AppHandle) {
    publish(app, |_| {});
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            check(&app);
            std::thread::sleep(EVERY);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(compare("1.10.0", "1.9.3"), Ordering::Greater);
        assert_eq!(compare("v2.0", "2.0.0"), Ordering::Equal);
        assert_eq!(compare("1.3.0-beta.1", "1.3.0"), Ordering::Less);
        assert_eq!(compare("1.3.0-beta.2", "1.3.0-beta.10"), Ordering::Less);
        assert_eq!(compare("1.3.0", ""), Ordering::Greater);
        assert_eq!(compare("0.9", "1.0"), Ordering::Less);
    }
}
