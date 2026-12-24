//! Updates for Vijver itself, from its GitHub releases. Published as `self-update`.
//!
//! - Checking: shortly after start and every six hours (`[updates] check`), the
//!   repository's releases (`api.github.com/repos/<owner>/<repo>/releases`) through
//!   Windows' curl.exe, as the weather does. Offer the newest compatible Windows
//!   package and its matching checksum. Only portable builds offer pre-releases.
//!   Nothing but the request
//!   itself (and "Vijver/<version>" as the client name) goes to GitHub.
//! - Installing (Settings → Information, only when asked): check the SHA-256 first.
//!   Windows Installer upgrades managed copies after the shell exits. For a
//!   portable ZIP, stage the replacement beside the installed exe.
//!   The previous version supervises startup and restores itself if the new
//!   shell exits early or never registers a sidebar. Only after confirmation
//!   does the supervisor replace the optional console launcher.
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

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
enum Package {
    Zip,
    Msi,
}

impl Package {
    fn current() -> Self {
        if managed() { Self::Msi } else { Self::Zip }
    }

    fn extension(self) -> &'static str {
        match self { Self::Zip => "zip", Self::Msi => "msi" }
    }
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    pub notes: String,
    /// The release's page on GitHub.
    pub page: String,
    package: Package,
    download: String,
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
// A scheduled check must not replace the offer during a download or handoff.
static OPERATION: Mutex<()> = Mutex::new(());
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

/// Never offer a portable fallback to a Windows Installer installation.
fn newest(releases: &Value, package: Package, prerelease: bool) -> Option<Release> {
    releases
        .as_array()?
        .iter()
        .filter(|r| r["draft"].as_bool() != Some(true))
        .filter_map(|r| {
            let version = r["tag_name"].as_str()?.trim_start_matches('v').to_string();
            let (major, minor, patch, suffix) = parse(&version)?;
            let pre = suffix.is_some() || r["prerelease"].as_bool() == Some(true);
            if pre && (!prerelease || package == Package::Msi) { return None; }
            if package == Package::Msi && (version != format!("{major}.{minor}.{patch}")
                || major > 255 || minor > 255 || patch > 65535) { return None; }
            let assets = r["assets"].as_array()?;
            let url = |name: &str| assets.iter().find(|a| a["name"].as_str() == Some(name))
                .and_then(|a| a["browser_download_url"].as_str()).filter(|url| !url.is_empty()).map(String::from);
            let name = format!("vijver-{version}-windows-x64.{}", package.extension());
            Some(Release {
                package,
                download: url(&name)?,
                sha256: url(&format!("{name}.sha256"))?,
                notes: r["body"].as_str().unwrap_or_default().to_string(),
                page: r["html_url"].as_str().unwrap_or_default().to_string(),
                prerelease: pre,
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
        .args(["--disable", "-s", "-S", "--fail", "-L", "--proto-redir", "=https", "--max-time", "300", "-A", &agent])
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
    let Ok(_guard) = OPERATION.try_lock() else { return };
    if state().lock().unwrap().status == "installing" { return; }
    let prerelease = hub::get::<crate::config::Config>("config").is_some_and(|c| c.updates.prerelease);
    update(|s| {
        s.status = "checking".into();
        s.error.clear();
    });
    let result = curl(&["-H", "Accept: application/vnd.github+json", "--", &feed()])
        .and_then(|body| serde_json::from_slice::<Value>(&body).map_err(|e| e.to_string()));
    match result {
        Ok(releases) => {
            let latest = newest(&releases, Package::current(), prerelease).filter(|r| compare(&r.version, CURRENT) == Ordering::Greater);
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
        let report = crate::paths::local_dir().join("update-recovery.txt");
        if let Ok(reason) = std::fs::read_to_string(&report) {
            log::warn!("self-update: {reason}");
            update(|s| {
                s.status = "failed".into();
                s.error = reason.clone();
            });
            std::thread::sleep(Duration::from_secs(4));
            crate::services::notifications::notice("Vijver update", &reason, None);
            let _ = std::fs::remove_file(report);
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

fn with_download_dir(root: &Path, package: Package, action: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let dir = root.join(format!("download-{}-{}", std::process::id(), now_ms()));
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let result = action(&dir);
    // The external installer still needs this directory after Vijver exits.
    if package == Package::Msi && result.is_ok() { return result; }
    if let Err(e) = std::fs::remove_dir_all(&dir) {
        log::warn!("self-update: can't clear {}: {e}", dir.display());
    }
    result
}

fn download(release: &Release, dir: &Path, local_feed: bool) -> Result<(PathBuf, String), String> {
    let path = dir.join(format!("download.{}", release.package.extension()));
    let proto = if local_feed { "=file,https" } else { "=https" };
    curl(&["--proto", proto, "-o", &path.to_string_lossy(), "--", &release.download]).map_err(|e| format!("download failed: {e}"))?;
    let expected = String::from_utf8_lossy(&curl(&["--proto", proto, "--", &release.sha256]).map_err(|e| format!("checksum download failed: {e}"))?)
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let actual = sha256(&bytes)?;
    if expected.len() != 64 || actual != expected {
        return Err(format!("the download doesn't match its checksum (expected {expected}, got {actual})"));
    }
    if release.package == Package::Msi { return Ok((path, actual)); }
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
    Ok((exe, actual))
}

/// Run outside the install directory so neither Vijver binary is locked
/// during the major upgrade. Only the fixed, embedded script is executable
/// input. Paths and release data are passed separately, including spaces.
fn hand_off_msi(msi: &Path, version: &str, hash: &str) -> Result<(), String> {
    const SCRIPT: &str = concat!(include_str!("msi-update.ps1"),
        "\nInvoke-VijverMsiUpdate $env:VIJVER_MSI_FILE $env:VIJVER_MSI_VERSION $env:VIJVER_MSI_HASH ",
        "(Join-Path $env:LOCALAPPDATA 'vijver\\update-recovery.txt')");
    let system = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Missing Windows folder")?).join("System32");
    let mut worker = std::process::Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .current_dir(system)
        // A PowerShell 7 parent can pass an incompatible module search path
        // to the Windows PowerShell 5.1 that ships with Windows.
        .env_remove("PSModulePath")
        .env("VIJVER_MSI_PARENT", std::process::id().to_string())
        .env("VIJVER_MSI_FILE", msi)
        .env("VIJVER_MSI_HASH", hash)
        .env("VIJVER_MSI_VERSION", version)
        .stderr(std::process::Stdio::null())
        .creation_flags(NO_WINDOW)
        .spawn().map_err(|e| format!("Can't start Windows PowerShell for the MSI upgrade: {e}"))?;

    let started = std::time::Instant::now();
    loop {
        if let Some(status) = worker.try_wait().map_err(|e| e.to_string())? {
            return Err(std::fs::read_to_string(msi.with_file_name("error.txt"))
                .unwrap_or_else(|_| format!("MSI preparation failed ({status}). Try the installer on the release page.")));
        }
        if msi.with_file_name("ready").is_file() { return Ok(()); }
        if started.elapsed() > Duration::from_secs(30) {
            let _ = worker.kill();
            let _ = worker.wait();
            return Err("Timed out preparing Windows Installer. Try the MSI on the release page.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A private same-volume folder holds exactly one previous version. Never
/// sweep arbitrary vijver.old* files, including backups from a failed restore.
const PREVIOUS: &str = "previous.exe";
const READY: &str = "sidebar-ready";
const STARTUP_LIMIT: Duration = Duration::from_secs(90);
static PENDING: OnceLock<PathBuf> = OnceLock::new();
static CONFIRMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn work_dir(exe: &Path, token: u64) -> PathBuf {
    exe.with_file_name(format!(".vijver-update-{token}"))
}

/// Called only after attaching a visible sidebar and registering its IPC target.
pub fn sidebar_ready() {
    if !JUST_UPDATED.load(std::sync::atomic::Ordering::SeqCst)
        || CONFIRMED.swap(true, std::sync::atomic::Ordering::SeqCst) { return; }
    std::thread::spawn(|| {
        if let Some(work) = PENDING.get() {
            if let Err(e) = crate::paths::write_atomic(&work.join(READY), b"ready", false) {
                log::error!("self-update: couldn't confirm startup: {e}");
                return;
            }
            // Only the watchdog commits a successful update by removing READY.
            for _ in 0..100 {
                std::thread::sleep(Duration::from_millis(100));
                if !work.join(READY).exists() {
                    if std::fs::remove_file(work.join(PREVIOUS)).is_ok() {
                        let _ = std::fs::remove_dir(work);
                        break;
                    }
                }
            }
            if work.join(READY).exists() {
                log::warn!("self-update: confirmation was not acknowledged. Previous version retained at {}", work.display());
                return;
            }
        }
        announce();
    });
}

fn restore(exe: &Path, work: &Path, reason: &str) -> String {
    let old = work.join(PREVIOUS);
    match std::fs::rename(&old, exe) {
        Ok(()) => format!("{reason}. Restored the previous version."),
        Err(e) => format!("{reason}. Restore failed ({e}). Previous version retained at {}", old.display()),
    }
}

/// A failed console replacement leaves the old launcher intact. The launcher
/// only forwards commands, so it can safely stay old while it is in use.
fn place_console(work: &Path, exe: &Path) -> std::io::Result<()> {
    let console = work.join("vijver.com");
    if console.try_exists()? {
        std::fs::rename(console, exe.with_extension("com"))?;
    }
    Ok(())
}

fn prepare_swap(exe: &Path, new: &Path, work: &Path, launch: impl FnOnce(&Path) -> std::io::Result<()>) -> Result<(), String> {
    std::fs::create_dir(work).map_err(|e| format!("can't create update folder: {e}"))?;
    let old = work.join(PREVIOUS);
    let staged = work.join("next.exe");
    let result = (|| {
        // Finish copying across volumes before disturbing either installed file.
        std::fs::copy(new, &staged).map_err(|e| format!("can't stage new version: {e}"))?;
        let console = new.with_extension("com");
        if console.try_exists().map_err(|e| e.to_string())? {
            std::fs::copy(console, work.join("vijver.com")).map_err(|e| format!("can't stage launcher: {e}"))?;
        }
        std::fs::rename(exe, &old).map_err(|e| format!("can't move the running exe aside: {e}"))?;
        std::fs::rename(&staged, exe).and_then(|_| launch(&old))
            .map_err(|e| restore(exe, work, &format!("Can't start update: {e}")))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(staged);
        let _ = std::fs::remove_file(work.join("vijver.com"));
        let _ = std::fs::remove_dir(work); // never remove a retained backup
    }
    result
}

fn swap(new: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if !exe.file_name().is_some_and(|s| s.eq_ignore_ascii_case("vijver.exe")) {
        return Err("Rename this portable executable to vijver.exe before updating.".into());
    }
    let token = now_ms() as u64;
    prepare_swap(&exe, new, &work_dir(&exe, token), |old| {
        std::process::Command::new(old)
            .args(["--watch-update", &std::process::id().to_string(), &token.to_string()])
            .creation_flags(NO_WINDOW).spawn().map(|_| ())
    })
}

fn monitor(child: &mut std::process::Child, ready: &Path, limit: Duration, grace: Duration) -> Result<(), String> {
    let started = std::time::Instant::now();
    let mut confirmed = None;
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Err(format!("New version exited during startup ({status})"));
        }
        if ready.is_file() && confirmed.get_or_insert_with(std::time::Instant::now).elapsed() >= grace {
            return Ok(());
        }
        if started.elapsed() >= limit {
            child.kill().and_then(|_| child.wait()).map_err(|e| format!("Can't stop unresponsive update: {e}"))?;
            return Err("New version did not finish starting in time".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Runs in the known-working executable, without initializing shell services.
/// Derive all paths from this copy. No arbitrary CLI file paths are accepted.
pub fn watch_update(parent: u32, token: u64) -> Result<(), String> {
    let old = std::env::current_exe().map_err(|e| e.to_string())?;
    let work = old.parent().ok_or("missing update folder")?;
    let exe = work.with_file_name("vijver.exe");
    if old != work_dir(&exe, token).join(PREVIOUS) { return Err("Invalid update folder".into()); }
    wait_for(parent);
    let ready = work.join(READY);
    let result = std::process::Command::new(&exe)
        .args(["after-update", "0", &token.to_string()]).creation_flags(NO_WINDOW)
        .spawn().map_err(|e| format!("Can't start the new version: {e}"))
        .and_then(|mut child| monitor(&mut child, &ready, STARTUP_LIMIT, Duration::from_secs(3)));
    match result {
        Ok(()) => {
            if let Err(e) = place_console(work, &exe) {
                let _ = std::fs::remove_file(work.join("vijver.com"));
                report_recovery(&format!("Updated Vijver but kept the old command launcher: {e}"));
            }
            std::fs::remove_file(ready).map_err(|e| e.to_string())
        }
        Err(e) => {
            let message = restore(&exe, work, &e);
            report_recovery(&message);
            if old.exists() { return Err(message); }
            let _ = std::fs::remove_file(ready);
            let _ = std::fs::remove_file(work.join("vijver.com"));
            let _ = std::fs::remove_dir(work);
            std::process::Command::new(exe).creation_flags(NO_WINDOW).spawn()
                .map(|_| ()).map_err(|e| format!("Restored Vijver but couldn't restart it: {e}"))
        }
    }
}

fn report_recovery(message: &str) {
    let path = crate::paths::local_dir().join("update-recovery.txt");
    let _ = crate::paths::write_atomic(&path, message.as_bytes(), true);
}

pub fn after_update(parent: u32, token: Option<u64>) {
    JUST_UPDATED.store(true, std::sync::atomic::Ordering::SeqCst);
    if let Some(token) = token && let Ok(exe) = std::env::current_exe() {
        let _ = PENDING.set(work_dir(&exe, token));
    }
    if parent != 0 { wait_for(parent); }
}

/// Download, check and put in place the release on offer. Ok means the new version is
/// starting: quit this one.
pub fn install() -> Result<(), String> {
    let _guard = OPERATION.try_lock().map_err(|_| "An update is already running")?;
    if PENDING.get().is_some_and(|work| work.join(PREVIOUS).exists() && (!CONFIRMED.load(std::sync::atomic::Ordering::SeqCst) || work.join(READY).exists())) {
        return Err("The previous update is still starting".into());
    }
    let release = {
        let s = state().lock().unwrap();
        if s.from_source {
            return Err("this is a build from source: update it with git and cargo".into());
        }
        if s.status != "available" { return Err("No update available".into()); }
        s.latest.clone().ok_or("no update to install")?
    };
    if release.package != Package::current() || compare(&release.version, CURRENT) != Ordering::Greater {
        return Err("Check for updates again before installing.".into());
    }
    log::info!("self-update: installing Vijver {}", release.version);
    update(|s| {
        s.status = "downloading".into();
        s.error.clear();
    });
    let result = with_download_dir(&updates_dir(), release.package, |dir| {
        let (path, hash) = download(&release, dir, feed().starts_with("file:///"))?;
        update(|s| s.status = "installing".into());
        match release.package {
            Package::Zip => swap(&path),
            Package::Msi => hand_off_msi(&path, &release.version, &hash),
        }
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
fn wait_for(pid: u32) {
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
    fn failed_launch_restores_shell_and_keeps_console() {
        let dir = crate::paths::TestDir::new();
        let exe = dir.join("vijver.exe");
        let new = dir.join("download.exe");
        let work = work_dir(&exe, 1);
        std::fs::write(&exe, "working").unwrap();
        std::fs::write(exe.with_extension("com"), "launcher").unwrap();
        std::fs::write(&new, "candidate").unwrap();
        std::fs::write(new.with_extension("com"), "new launcher").unwrap();
        let error = prepare_swap(&exe, &new, &work, |old| {
            assert_eq!(std::fs::read_to_string(old).unwrap(), "working");
            assert_eq!(std::fs::read_to_string(&exe).unwrap(), "candidate");
            Err(std::io::Error::other("launch failed"))
        }).unwrap_err();
        assert!(error.contains("Restored"));
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "working");
        assert_eq!(std::fs::read_to_string(exe.with_extension("com")).unwrap(), "launcher");
        assert!(!work.exists());
    }

    #[test]
    fn blocked_restore_reports_retained_backup() {
        let dir = crate::paths::TestDir::new();
        let exe = dir.join("vijver.exe");
        let work = work_dir(&exe, 2);
        std::fs::create_dir(&work).unwrap();
        std::fs::create_dir(&exe).unwrap();
        std::fs::write(work.join(PREVIOUS), "working").unwrap();
        let reason = restore(&exe, &work, "startup failure");
        assert!(reason.contains(&*work.join(PREVIOUS).display().to_string()));
        assert_eq!(std::fs::read_to_string(work.join(PREVIOUS)).unwrap(), "working");
    }

    #[test]
    fn confirmation_requires_a_living_sidebar_and_a_grace_period() {
        let dir = crate::paths::TestDir::new();
        let ready = dir.join(READY);
        let spawn = |script: &str| std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(NO_WINDOW).spawn().unwrap();
        let mut stalled = spawn("Start-Sleep -Seconds 20");
        assert!(monitor(&mut stalled, &ready, Duration::from_millis(150), Duration::ZERO).is_err());
        assert!(stalled.try_wait().unwrap().is_some());
        std::fs::write(&ready, "ready").unwrap();
        let mut crashed = spawn("exit 1");
        assert!(monitor(&mut crashed, &ready, Duration::from_secs(5), Duration::from_secs(4)).is_err());
        let mut running = spawn("Start-Sleep -Seconds 20");
        monitor(&mut running, &ready, Duration::from_secs(5), Duration::from_millis(100)).unwrap();
        running.kill().unwrap();
        running.wait().unwrap();
    }

    #[test]
    fn console_is_replaced_only_at_commit_and_locked_copies_survive() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = crate::paths::TestDir::new();
        let exe = dir.join("vijver.exe");
        let target = exe.with_extension("com");
        let work = work_dir(&exe, 3);
        std::fs::create_dir(&work).unwrap();
        std::fs::write(&target, "old").unwrap();
        std::fs::write(work.join("vijver.com"), "new").unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&target).unwrap();
        assert!(place_console(&work, &exe).is_err());
        drop(lock);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
        place_console(&work, &exe).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
    }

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
        let stable = newest(&releases, Package::Zip, false).unwrap();
        assert_eq!(stable.version, "0.2.0");
        assert_eq!(stable.sha256, "https://x/vijver-0.2.0-windows-x64.zip.sha256");
        assert_eq!(newest(&releases, Package::Zip, true).unwrap().version, "0.3.0-beta.1");
    }

    #[test]
    fn managed_offers_require_a_matching_stable_msi_and_checksum() {
        let release = |version: &str, pre, draft, extensions: &[&str]| {
            let assets: Vec<_> = extensions.iter().map(|ext| {
                let name = format!("vijver-{version}-windows-x64.{ext}");
                serde_json::json!({"name": name, "browser_download_url": format!("https://x/{name}")})
            }).collect();
            serde_json::json!({"tag_name": format!("v{version}"), "prerelease": pre, "draft": draft, "assets": assets})
        };
        let msi = &["msi", "msi.sha256"];
        let mut feed = serde_json::json!([
            release("0.20.0", false, false, &["zip", "zip.sha256"]),
            release("0.19.0", false, false, &["msi", "zip.sha256"]),
            release("0.18.0", true, false, msi),
            release("0.17.0-beta.1", false, false, msi),
            release("0.16.0", false, true, msi),
            release("0.256.0", false, false, msi),
        ]);
        assert!(newest(&feed, Package::Msi, true).is_none());
        feed.as_array_mut().unwrap().push(release("0.15.0", false, false, &["zip", "msi", "zip.sha256", "msi.sha256"]));
        let selected = newest(&feed, Package::Msi, true).unwrap();
        assert_eq!(selected.package, Package::Msi);
        assert_eq!(selected.download, "https://x/vijver-0.15.0-windows-x64.msi");
        assert_eq!(selected.sha256, format!("{}.sha256", selected.download));
        assert_eq!(newest(&feed, Package::Zip, false).unwrap().version, "0.20.0");
    }

    #[test]
    fn msi_download_must_match_and_survive_only_a_successful_handoff() {
        let root = crate::paths::TestDir::new();
        let data = b"fixture, not a zip";
        let hash = sha256(data).unwrap();
        let source = root.join("source.msi");
        std::fs::write(&source, data).unwrap();
        let url = format!("file:///{}", source.to_string_lossy().replace('\\', "/").replace(' ', "%20"));
        let release = Release {
            package: Package::Msi, download: url.clone(), sha256: format!("{url}.sha256"),
            version: "0.14.0".into(), prerelease: false, page: String::new(), notes: String::new(),
        };
        let checksum = root.join("source.msi.sha256");
        std::fs::write(&checksum, "0".repeat(64)).unwrap();
        let mut staged = PathBuf::new();
        let rejected = with_download_dir(&root, Package::Msi, |dir| {
            staged = dir.to_owned();
            download(&release, dir, true).map(|_| ())
        });
        assert!(rejected.unwrap_err().contains("checksum"));
        assert!(!staged.exists());
        std::fs::write(checksum, format!("{}  source.msi\n", hash.to_uppercase())).unwrap();
        with_download_dir(&root, Package::Msi, |dir| {
            let (path, digest) = download(&release, dir, true)?;
            assert_eq!(digest, hash);
            assert_eq!(path, dir.join("download.msi"));
            staged = path;
            Ok(())
        }).unwrap();
        assert_eq!(std::fs::read(&staged).unwrap(), data);
        // Exercise the real embedded worker without invoking Windows Installer.
        std::fs::write(&staged, "changed after verification").unwrap();
        let error = hand_off_msi(&staged, &release.version, &hash).unwrap_err();
        assert!(error.contains("changed after download"), "{error}");
        assert!(!staged.with_file_name("ready").exists());
        with_download_dir(&root, Package::Zip, |dir| { staged = dir.to_owned(); Ok(()) }).unwrap();
        assert!(!staged.exists());
    }

    #[test]
    fn hashes_with_sha256() {
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
