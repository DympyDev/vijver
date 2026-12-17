//! Updates for Vijver itself, from its GitHub releases. Published as `self-update`.
//!
//! - Checking: shortly after start and every six hours (`[updates] check`), the
//!   repository's releases (`api.github.com/repos/<owner>/<repo>/releases`) through
//!   Windows' curl.exe, as the weather does. The newest release with a
//!   `vijver-<version>-windows-x64.zip` and its `.sha256`, newer than this build, is
//!   offered; pre-releases only with `[updates] prerelease`. Nothing but the request
//!   itself (and "Vijver/<version>" as the client name) goes to GitHub.
//! - Installing (Settings → Information, only when asked): download the zip, check it
//!   against the `.sha256`, take `vijver.exe` out, rename the running exe to
//!   `vijver.old.exe` (Windows allows renaming a running exe, not replacing it), put
//!   the new one in its place and start it with `after-update <pid>`: it waits for this
//!   process to quit, then starts as usual and removes the old exe. Only the exe
//!   changes (and `vijver.com`, its command-line face, when the zip has one); the
//!   package registration for notifications stays valid.
//! - A build run from a Cargo `target` folder updates from git and cargo instead: it
//!   still checks, but doesn't install.
//!
//! `VIJVER_UPDATE_FEED` replaces the releases URL (any URL curl reads, `file:///…` too),
//! to try an update without GitHub.

use crate::hub;
use serde::Serialize;
use serde_json::Value;
use std::cmp::Ordering;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const FIRST_CHECK: Duration = Duration::from_secs(30);
const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    pub notes: String,
    /// The release's page on GitHub.
    pub page: String,
    pub zip: String,
    pub sha256: String,
    pub prerelease: bool,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SelfUpdate {
    pub current: String,
    /// "idle", "checking", "current", "available", "downloading", "installing", "failed".
    pub status: String,
    pub latest: Option<Release>,
    pub error: String,
    /// Run from a Cargo `target` folder: it updates from git and cargo.
    pub from_source: bool,
    /// Unix ms of the last check that reached GitHub.
    pub checked: i64,
}

impl Default for SelfUpdate {
    fn default() -> Self {
        Self { current: CURRENT.into(), status: "idle".into(), latest: None, error: String::new(), from_source: from_source(), checked: 0 }
    }
}

static STATE: OnceLock<Mutex<SelfUpdate>> = OnceLock::new();
fn state() -> &'static Mutex<SelfUpdate> {
    STATE.get_or_init(Default::default)
}

fn update(f: impl FnOnce(&mut SelfUpdate)) {
    let next = {
        let mut s = state().lock().unwrap();
        f(&mut s);
        s.clone()
    };
    hub::publish("self-update", &next);
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// The MSI installs this marker beside the executable, outside the portable ZIP.
pub fn managed() -> bool {
    static MANAGED: OnceLock<bool> = OnceLock::new();
    *MANAGED.get_or_init(|| std::env::current_exe().is_ok_and(|exe| exe.with_file_name("installer.txt").is_file()))
}

/// This exe is a Cargo build (`…\target\release\vijver.exe`).
fn from_source() -> bool {
    std::env::current_exe().ok().is_some_and(|exe| {
        let parts: Vec<String> = exe.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
        parts.windows(2).any(|w| w[0] == "target" && (w[1] == "release" || w[1] == "debug"))
    }) && std::env::var_os("VIJVER_UPDATE_FEED").is_none()
}

// ---------- versions ----------

/// A version as semver orders it: the numbers, then a pre-release ("beta.1") before the
/// release itself. `None` for anything else.
fn parse(v: &str) -> Option<(u64, u64, u64, Option<String>)> {
    let v = v.trim().trim_start_matches('v');
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, Some(p.to_string())),
        None => (v, None),
    };
    let mut n = core.split('.').map(|p| p.parse::<u64>().ok());
    let version = (n.next()??, n.next()??, n.next()??, pre);
    n.next().is_none().then_some(version)
}

fn compare_pre(a: &str, b: &str) -> Ordering {
    for (x, y) in a.split('.').zip(b.split('.')) {
        let o = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    a.split('.').count().cmp(&b.split('.').count())
}

/// `a` against `b`; unparsable versions sort first.
pub fn compare(a: &str, b: &str) -> Ordering {
    match (parse(a), parse(b)) {
        (Some(x), Some(y)) => (x.0, x.1, x.2).cmp(&(y.0, y.1, y.2)).then_with(|| match (&x.3, &y.3) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(p), Some(q)) => compare_pre(p, q),
        }),
        (Some(_), None) => Ordering::Greater,
        (None, Some(_)) => Ordering::Less,
        (None, None) => Ordering::Equal,
    }
}

/// The newest release in GitHub's list that has the Windows zip and its checksum
/// (pre-releases only when `prerelease`), whatever its version.
fn newest(releases: &Value, prerelease: bool) -> Option<Release> {
    releases
        .as_array()?
        .iter()
        .filter(|r| r["draft"].as_bool() != Some(true) && (prerelease || r["prerelease"].as_bool() != Some(true)))
        .filter_map(|r| {
            let version = r["tag_name"].as_str()?.trim_start_matches('v').to_string();
            parse(&version)?;
            let assets = r["assets"].as_array()?;
            let url = |name: &str| assets.iter().find(|a| a["name"].as_str() == Some(name)).and_then(|a| a["browser_download_url"].as_str()).map(String::from);
            let zip_name = format!("vijver-{version}-windows-x64.zip");
            Some(Release {
                zip: url(&zip_name)?,
                sha256: url(&format!("{zip_name}.sha256"))?,
                notes: r["body"].as_str().unwrap_or_default().to_string(),
                page: r["html_url"].as_str().unwrap_or_default().to_string(),
                prerelease: r["prerelease"].as_bool() == Some(true),
                version,
            })
        })
        .max_by(|a, b| compare(&a.version, &b.version))
}

// ---------- checking ----------

fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    let agent = format!("Vijver/{CURRENT}");
    let out = std::process::Command::new(system.join("System32").join("curl.exe"))
        .args(["-s", "-S", "--fail", "-L", "--max-time", "300", "-A", &agent])
        .args(args)
        .creation_flags(NO_WINDOW)
        .output()
        .map_err(|e| format!("curl.exe: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(out.stdout)
}

fn feed() -> String {
    std::env::var("VIJVER_UPDATE_FEED").unwrap_or_else(|_| {
        let repo = REPOSITORY.trim_end_matches('/').trim_start_matches("https://github.com/");
        format!("https://api.github.com/repos/{repo}/releases?per_page=20")
    })
}

/// Look for a newer release now.
pub fn check() {
    let prerelease = !managed() && hub::get::<crate::config::Config>("config").is_some_and(|c| c.updates.prerelease);
    update(|s| {
        s.status = "checking".into();
        s.error.clear();
    });
    let result = curl(&["-H", "Accept: application/vnd.github+json", &feed()])
        .and_then(|body| serde_json::from_slice::<Value>(&body).map_err(|e| e.to_string()));
    match result {
        Ok(releases) => {
            let latest = newest(&releases, prerelease).filter(|r| compare(&r.version, CURRENT) == Ordering::Greater);
            if let Some(r) = &latest {
                log::info!("self-update: Vijver {} is available", r.version);
            }
            update(|s| {
                s.status = if latest.is_some() { "available" } else { "current" }.into();
                s.latest = latest;
                s.checked = now_ms();
            });
        }
        Err(e) => {
            log::warn!("self-update: check failed: {e}");
            update(|s| {
                s.status = "failed".into();
                s.error = format!("Couldn't check for updates: {e}");
            });
        }
    }
}

/// This process is the new version an update started (`after-update`).
static JUST_UPDATED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// After an update: a notice once the sidebar is up, which opens the release's notes.
fn announce() {
    std::thread::sleep(Duration::from_secs(4));
    log::info!("self-update: now on Vijver {CURRENT}");
    let notes = format!("{}/releases/tag/v{CURRENT}", REPOSITORY.trim_end_matches('/'));
    crate::services::notifications::notice(&format!("Vijver updated to {CURRENT}"), "The update went through. Click to see what's new.", Some(notes));
}

pub fn init() {
    hub::publish("self-update", &state().lock().unwrap().clone());
    std::thread::spawn(move || {
        cleanup();
        if JUST_UPDATED.load(std::sync::atomic::Ordering::SeqCst) {
            announce();
        }
        std::thread::sleep(FIRST_CHECK);
        loop {
            if hub::get::<crate::config::Config>("config").is_none_or(|c| c.updates.check) {
                check();
            }
            std::thread::sleep(INTERVAL);
        }
    });
}

// ---------- installing ----------

/// SHA-256 with Windows' own CNG.
pub(super) fn sha256(data: &[u8]) -> Result<String, String> {
    use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }.ok().map_err(|e| e.to_string())?;
    Ok(out.iter().map(|b| format!("{b:02x}")).collect())
}

fn updates_dir() -> PathBuf {
    crate::paths::local_dir().join("updates")
}

/// The old exe a previous update left, and its download: gone once this one runs.
/// The old process may still be on its way out, so it tries a few times.
fn cleanup() {
    let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else { return };
    for _ in 0..10 {
        let olds: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("vijver.old") && (n.ends_with(".exe") || n.ends_with(".com"))))
            .collect();
        if olds.iter().all(|p| std::fs::remove_file(p).is_ok() || !p.exists()) {
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    let _ = std::fs::remove_dir_all(updates_dir());
}

fn download(release: &Release) -> Result<PathBuf, String> {
    let dir = updates_dir().join(&release.version);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let zip = dir.join(format!("vijver-{}-windows-x64.zip", release.version));
    curl(&["-o", &zip.to_string_lossy(), &release.zip]).map_err(|e| format!("download failed: {e}"))?;
    let expected = String::from_utf8_lossy(&curl(&[&release.sha256]).map_err(|e| format!("checksum download failed: {e}"))?)
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let bytes = std::fs::read(&zip).map_err(|e| e.to_string())?;
    let actual = sha256(&bytes)?;
    if expected.len() != 64 || actual != expected {
        return Err(format!("the download doesn't match its checksum (expected {expected}, got {actual})"));
    }
    // The exe out of the zip.
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let name = (0..archive.len())
        .filter_map(|i| archive.by_index(i).ok().and_then(|f| f.name().ok().map(|n| n.to_string())))
        .find(|n| n.rsplit(['/', '\\']).next() == Some("vijver.exe"))
        .ok_or("the zip has no vijver.exe")?;
    let exe = dir.join("vijver.exe");
    {
        let mut entry = archive.by_name(&name).map_err(|e| e.to_string())?;
        let mut file = std::fs::File::create(&exe).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut file).map_err(|e| e.to_string())?;
    }
    // vijver.com, the command-line face (0.6 and later), beside it in the zip.
    let console = name.strip_suffix("vijver.exe").map(|folder| format!("{folder}vijver.com"));
    if let Some(mut entry) = console.and_then(|c| archive.by_name(&c).ok()) {
        let mut file = std::fs::File::create(dir.join("vijver.com")).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut file).map_err(|e| e.to_string())?;
    }
    Ok(exe)
}

/// Put the downloaded `vijver.com` beside the exe, if the release has one. Never fails
/// the update: a `vijver widget dev` running through the old one keeps it busy, and
/// the old one still works (it only starts vijver.exe).
fn place_console(downloaded: &Path, exe: &Path) {
    let new = downloaded.with_file_name("vijver.com");
    if !new.exists() {
        return;
    }
    let target = exe.with_file_name("vijver.com");
    if std::fs::copy(&new, &target).is_ok() {
        return;
    }
    // In use: move it aside (Windows allows renaming a running program) and try again.
    let aside = exe.with_file_name(format!("vijver.old-{}.com", now_ms()));
    let placed = std::fs::rename(&target, &aside).is_ok() && std::fs::copy(&new, &target).is_ok();
    if !placed {
        log::warn!("self-update: couldn't replace vijver.com; the old one still works");
    }
}

/// Put `new` in place of the running exe, keeping the old one beside it, and start it
/// to take over once this process quits.
fn swap(new: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut old = exe.with_file_name("vijver.old.exe");
    if old.exists() && std::fs::remove_file(&old).is_err() {
        old = exe.with_file_name(format!("vijver.old-{}.exe", now_ms()));
    }
    std::fs::rename(&exe, &old).map_err(|e| format!("can't move the running exe aside: {e}"))?;
    if let Err(e) = std::fs::copy(new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("can't put the new exe in place: {e}"));
    }
    place_console(new, &exe);
    std::process::Command::new(&exe)
        .args(["after-update", &std::process::id().to_string()])
        .spawn()
        .map_err(|e| {
            // Back as it was, so the next start runs a working exe.
            let _ = std::fs::remove_file(&exe);
            let _ = std::fs::rename(&old, &exe);
            format!("can't start the new version: {e}")
        })?;
    Ok(())
}

/// Download, check and put in place the release on offer. Ok means the new version is
/// starting: quit this one.
pub fn install() -> Result<(), String> {
    if managed() {
        return Err("Update this installation with the latest Vijver MSI.".into());
    }
    let release = {
        let s = state().lock().unwrap();
        if s.from_source {
            return Err("this is a build from source: update it with git and cargo".into());
        }
        s.latest.clone().ok_or("no update to install")?
    };
    log::info!("self-update: installing Vijver {}", release.version);
    update(|s| {
        s.status = "downloading".into();
        s.error.clear();
    });
    let result = download(&release).and_then(|exe| {
        update(|s| s.status = "installing".into());
        swap(&exe)
    });
    if let Err(e) = &result {
        log::warn!("self-update: {e}");
        update(|s| {
            s.status = "failed".into();
            s.error = format!("Couldn't install the update: {e}");
        });
    }
    result
}

/// `vijver after-update <pid>`: the new exe, started by the old one. Waits (a while
/// at most) for that process to end, so this one becomes the running instance.
pub fn wait_for(pid: u32) {
    JUST_UPDATED.store(true, std::sync::atomic::Ordering::SeqCst);
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, 20_000);
            let _ = CloseHandle(h);
        }
    }
    for _ in 0..50 {
        if !crate::ipc::running() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_versions_as_semver_does() {
        assert_eq!(compare("0.2.0", "0.1.9"), Ordering::Greater);
        assert_eq!(compare("v0.10.0", "0.9.0"), Ordering::Greater);
        assert_eq!(compare("0.3.0-beta.1", "0.3.0"), Ordering::Less);
        assert_eq!(compare("0.3.0-beta.2", "0.3.0-beta.10"), Ordering::Less);
        assert_eq!(compare("0.3.0-beta.1", "0.3.0-alpha.5"), Ordering::Greater);
        assert_eq!(compare("0.3.0-rc.1", "0.2.9"), Ordering::Greater);
        assert_eq!(compare("1.0.0", "1.0.0"), Ordering::Equal);
        assert!(parse("1.0").is_none() && parse("1.0.0.0").is_none() && parse("latest").is_none());
    }

    #[test]
    fn picks_the_newest_release_with_the_windows_zip() {
        let asset = |name: &str| serde_json::json!({ "name": name, "browser_download_url": format!("https://x/{name}") });
        let release = |tag: &str, pre: bool, assets: Vec<Value>| serde_json::json!({ "tag_name": tag, "prerelease": pre, "draft": false, "body": "notes", "html_url": "page", "assets": assets });
        let full = |v: &str| vec![asset(&format!("vijver-{v}-windows-x64.zip")), asset(&format!("vijver-{v}-windows-x64.zip.sha256"))];
        let releases = serde_json::json!([
            release("v0.3.0-beta.1", true, full("0.3.0-beta.1")),
            release("v0.2.1", false, vec![asset("vijver-0.2.1-windows-x64.zip")]),
            release("v0.2.0", false, full("0.2.0")),
            release("v0.1.0", false, full("0.1.0")),
        ]);
        let stable = newest(&releases, false).unwrap();
        assert_eq!(stable.version, "0.2.0");
        assert_eq!(stable.sha256, "https://x/vijver-0.2.0-windows-x64.zip.sha256");
        assert_eq!(newest(&releases, true).unwrap().version, "0.3.0-beta.1");
    }

    #[test]
    fn hashes_with_sha256() {
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
