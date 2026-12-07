//! Installs and updates (Pond's installs/State.qml + updates/State.qml).
//!
//! - Jobs: rows in the sidebar's Installs card, each { id, name, status, progress }.
//!   Fed by Vijver's own winget upgrades and, like Pond's `installs update` IPC, by
//!   anything that calls `vijver ipc installs update <id> <name> <status> <percent>`.
//!   Finished jobs leave on their own after 30 s (Pond).
//! - Updates: `winget upgrade` lists app upgrades (checked a minute after start, then
//!   every 12 h); Windows Update's pending restart shows as "restart". Starting the
//!   update upgrades each package in turn (`winget upgrade --id … --silent`), one job
//!   row per package with its download progress. The batch runs in an elevated helper
//!   (one UAC prompt), because machine-wide installers fail to upgrade otherwise.
//!
//! Publishes `installs` = { jobs, updates: { status, packages } }.

use crate::hub as state;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

const NO_WINDOW: u32 = 0x0800_0000;
/// `[widgets.installs] keep_finished`: seconds a finished install stays on the card.
fn finished_ttl() -> Duration {
    Duration::from_secs_f64(crate::config::widget_number("installs", "keep_finished", 30.0).clamp(1.0, 3600.0))
}
const CHECK_EVERY: Duration = Duration::from_secs(12 * 60 * 60);

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub name: String,
    /// "installing" | "installed" | "failed"
    pub status: String,
    /// 0–1, or -1 when unknown.
    pub progress: f32,
    pub message: String,
    /// `app_icon` key of the matching Start-menu app, when there is one.
    pub icon_key: Option<String>,
    #[serde(skip)]
    finished: Option<Instant>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub id: String,
    pub name: String,
    pub version: String,
    pub available: String,
}

#[derive(Serialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Updates {
    /// "" | "available" | "updating" | "complete" | "restart"
    pub status: String,
    pub packages: Vec<Package>,
}

#[derive(Serialize, Clone, PartialEq, Default)]
pub struct InstallsState {
    pub jobs: Vec<Job>,
    pub updates: Updates,
}

static STATE: Mutex<Option<InstallsState>> = Mutex::new(None);
static TTL_WAKE: Condvar = Condvar::new();

fn update(f: impl FnOnce(&mut InstallsState)) {
    let next = {
        let mut g = STATE.lock().unwrap();
        let s = g.get_or_insert_with(Default::default);
        let before = s.clone();
        f(s);
        if *s == before {
            return;
        }
        TTL_WAKE.notify_one();
        s.clone()
    };
    state::publish("installs", &next);
}

fn snapshot() -> InstallsState {
    STATE.lock().unwrap().clone().unwrap_or_default()
}

/// Add or replace a job (Pond's State.update).
pub fn set_job(id: &str, name: &str, status: &str, percent: i32, message: &str) -> Result<(), String> {
    if id.is_empty() || name.is_empty() || !matches!(status, "installing" | "installed" | "failed") || !(-1..=100).contains(&percent) {
        return Err("installs update <id> <name> installing|installed|failed <percent -1..100> [message]".into());
    }
    let icon_key = super::apps::icon_key_for_package(name);
    let job = Job {
        id: id.into(),
        name: name.into(),
        status: status.into(),
        progress: if percent < 0 { -1.0 } else { percent as f32 / 100.0 },
        message: message.into(),
        icon_key,
        finished: (status != "installing").then(Instant::now),
    };
    update(|s| match s.jobs.iter_mut().find(|j| j.id == id) {
        Some(existing) => *existing = job,
        None => s.jobs.push(job),
    });
    Ok(())
}

// ---------- winget ----------

fn winget() -> Command {
    let mut c = Command::new("winget");
    c.creation_flags(NO_WINDOW).stdin(Stdio::null()).stderr(Stdio::null());
    c
}

/// winget redraws its spinner/progress with \r; keep what a terminal would show.
fn visible_lines(raw: &str) -> Vec<String> {
    // Lines end in \r\n; a \r inside a line is a redraw (keep what follows it).
    raw.split('\n')
        .map(|l| l.trim_end_matches('\r').rsplit('\r').next().unwrap_or("").trim_end().to_string())
        .collect()
}

/// Parse `winget upgrade`'s table by the header's column starts (the header words
/// are localised, the layout isn't).
fn parse_upgrades(raw: &str) -> Vec<Package> {
    let lines = visible_lines(raw);
    let Some(rule) = lines.iter().position(|l| l.len() > 20 && l.chars().all(|c| c == '-')) else { return vec![] };
    let Some(header) = rule.checked_sub(1).and_then(|i| lines.get(i)) else { return vec![] };
    let chars: Vec<char> = header.chars().collect();
    let mut starts = vec![];
    for (i, c) in chars.iter().enumerate() {
        if !c.is_whitespace() && (i == 0 || chars[i - 1].is_whitespace()) {
            starts.push(i);
        }
    }
    if starts.len() < 4 {
        return vec![];
    }
    let cell = |row: &[char], k: usize| -> String {
        let from = starts[k].min(row.len());
        let to = starts.get(k + 1).copied().unwrap_or(row.len()).min(row.len());
        row[from..to].iter().collect::<String>().trim().to_string()
    };
    let mut out = vec![];
    for line in &lines[rule + 1..] {
        if line.trim().is_empty() {
            break; // a summary line or a second table follows
        }
        let row: Vec<char> = line.chars().collect();
        if row.len() < starts[3] {
            break;
        }
        let p = Package { name: cell(&row, 0), id: cell(&row, 1), version: cell(&row, 2), available: cell(&row, 3) };
        if !p.id.is_empty() && !p.id.contains(' ') {
            out.push(p);
        }
    }
    out
}

fn list_upgrades() -> Option<Vec<Package>> {
    let out = winget()
        .args(["upgrade", "--accept-source-agreements", "--disable-interactivity"])
        .stdout(Stdio::piped())
        .output()
        .ok()?;
    Some(parse_upgrades(&String::from_utf8_lossy(&out.stdout)))
}

/// Windows Update has installed something that needs a restart.
fn restart_pending() -> bool {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ};
    let mut key = HKEY::default();
    let ok = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired"),
            None,
            KEY_READ,
            &mut key,
        )
        .is_ok()
    };
    if ok {
        unsafe {
            let _ = RegCloseKey(key);
        }
    }
    ok
}

/// Progress from one visible line of `winget upgrade` output: "12.0 MB / 45.0 MB" or "45%".
fn parse_progress(line: &str) -> Option<f32> {
    let unit = |u: &str| match u {
        "B" => Some(1.0),
        "KB" => Some(1e3),
        "MB" => Some(1e6),
        "GB" => Some(1e9),
        _ => None,
    };
    let t: Vec<&str> = line.split_whitespace().collect();
    if let Some(i) = t.iter().position(|w| *w == "/") {
        if i >= 2 && t.len() > i + 2 {
            let done = t[i - 2].replace(',', ".").parse::<f64>().ok()? * unit(t[i - 1])?;
            let total = t[i + 1].replace(',', ".").parse::<f64>().ok()? * unit(t[i + 2])?;
            if total > 0.0 {
                return Some((done / total).clamp(0.0, 1.0) as f32);
            }
        }
    }
    let last = t.last()?;
    let pct = last.strip_suffix('%')?.parse::<f32>().ok()?;
    Some((pct / 100.0).clamp(0.0, 1.0))
}

/// Run `winget upgrade` for one package, calling `report(percent)` as its progress bar
/// redraws. Returns winget's exit code (0 = upgraded).
fn run_upgrade(id: &str, mut report: impl FnMut(i32)) -> i32 {
    let child = winget()
        .args([
            "upgrade",
            "--id",
            id,
            "--exact",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--disable-interactivity",
        ])
        .stdout(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else { return -1 };
    // Follow the progress bar as it redraws.
    if let Some(mut out) = child.stdout.take() {
        let mut buf = [0u8; 4096];
        let mut line = Vec::new();
        let mut last = -2i32;
        while let Ok(n) = out.read(&mut buf) {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                if b == b'\r' || b == b'\n' {
                    if let Some(f) = parse_progress(&String::from_utf8_lossy(&line)) {
                        let pct = (f * 100.0).round() as i32;
                        if pct != last {
                            last = pct;
                            report(pct);
                        }
                    }
                    line.clear();
                } else {
                    line.push(b);
                }
            }
        }
    }
    child.wait().ok().and_then(|s| s.code()).unwrap_or(-1)
}

// ---------- the elevated update worker ----------
//
// Machine-wide installers only upgrade from an elevated process, so "Update" runs the
// whole batch in `vijver.exe update-worker <plan.json> <events.jsonl>`, started with
// the "runas" verb: one UAC prompt, like running winget in an admin terminal. The
// worker appends one JSON event per line; Vijver follows the file and fills the
// Installs card.

#[derive(Serialize, Deserialize)]
struct WorkerEvent {
    id: String,
    /// "installing" | "installed" | "failed"
    status: String,
    percent: i32,
    code: i32,
}

/// Entry point for `vijver.exe update-worker …` (see main.rs): no window, no UI.
pub fn worker_main(plan: &std::path::Path, events: &std::path::Path) -> i32 {
    use std::io::Write;
    let packages: Vec<Package> = match std::fs::read_to_string(plan).ok().and_then(|s| serde_json::from_str(&s).ok()) {
        Some(p) => p,
        None => return 2,
    };
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(events) else { return 3 };
    let mut emit = |id: &str, status: &str, percent: i32, code: i32| {
        let ev = WorkerEvent { id: id.into(), status: status.into(), percent, code };
        if let Ok(line) = serde_json::to_string(&ev) {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
    };
    for p in &packages {
        emit(&p.id, "installing", -1, 0);
        let code = run_upgrade(&p.id, |pct| emit(&p.id, "installing", pct, 0));
        emit(&p.id, if code == 0 { "installed" } else { "failed" }, -1, code);
    }
    0
}

/// Start the elevated worker (one UAC prompt). Returns its process handle.
fn spawn_elevated(plan: &std::path::Path, events: &std::path::Path) -> Result<windows::Win32::Foundation::HANDLE, String> {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let file = HSTRING::from(exe.as_os_str());
    let params = HSTRING::from(format!("update-worker \"{}\" \"{}\"", plan.display(), events.display()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| {
        // ERROR_CANCELLED: the user said no to the UAC prompt.
        if e.code().0 as u32 == 0x8007_04C7 { "elevation declined".to_string() } else { e.to_string() }
    })?;
    Ok(info.hProcess)
}

fn check() {
    if snapshot().updates.status == "updating" {
        return;
    }
    let packages = list_upgrades();
    let restart = restart_pending();
    update(|s| {
        if s.updates.status == "updating" {
            return;
        }
        if let Some(p) = packages {
            s.updates.packages = p;
        }
        s.updates.status = if restart {
            "restart".into()
        } else if !s.updates.packages.is_empty() {
            "available".into()
        } else if s.updates.status == "complete" {
            "complete".into()
        } else {
            String::new()
        };
    });
    let s = snapshot().updates;
    log::info!("installs: {} app upgrades available{}", s.packages.len(), if restart { ", restart pending" } else { "" });
}

pub fn init() {
    state::publish("installs", &InstallsState::default());
    // Periodic check.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            check();
            std::thread::sleep(CHECK_EVERY);
        }
    });
    // Finished jobs expire (Pond: 30 s after finishing); blocks on Condvar when none exist.
    std::thread::spawn(move || loop {
        let wait = {
            let mut g = STATE.lock().unwrap();
            loop {
                let earliest = g.as_ref().and_then(|s| s.jobs.iter().filter_map(|j| j.finished).min());
                match earliest {
                    Some(t) => break t,
                    None => g = TTL_WAKE.wait(g).unwrap(),
                }
            }
        };
        let ttl = finished_ttl();
        let elapsed = wait.elapsed();
        if elapsed >= ttl {
            update(|s| s.jobs.retain(|j| !j.finished.is_some_and(|t| t.elapsed() >= ttl)));
        } else {
            let g = STATE.lock().unwrap();
            let _ = TTL_WAKE.wait_timeout(g, ttl - elapsed).unwrap();
        }
    });
}

// ---------- commands ----------

pub fn installs_dismiss(id: String) {
    update(|s| s.jobs.retain(|j| !(j.id == id && j.status != "installing")));
}

/// Open an installed app from its row (Pond's launch), then drop the row.
pub fn installs_launch(id: String) -> Result<(), String> {
    let job = snapshot().jobs.into_iter().find(|j| j.id == id).ok_or("no such job")?;
    let aumid = job.icon_key.as_deref().and_then(|k| k.strip_prefix("aumid:")).ok_or("app not found")?;
    super::open_uri(&format!("shell:AppsFolder\\{aumid}"))?;
    installs_dismiss(id);
    Ok(())
}

/// Blocking: runs `winget upgrade` (run it on a thread).
pub fn updates_check() {
    check();
}

/// The winget ids of every app with an upgrade listed.
pub fn package_ids() -> Vec<String> {
    snapshot().updates.packages.into_iter().map(|p| p.id).collect()
}

/// Upgrade the listed packages with these ids (the ones ticked in Settings → Updates),
/// one at a time, in the elevated worker. The others stay listed.
pub fn updates_start(ids: Vec<String>) -> Result<(), String> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::WaitForSingleObject;
    let packages = {
        let s = snapshot();
        if s.updates.status == "updating" {
            return Err("already updating".into());
        }
        s.updates.packages.into_iter().filter(|p| ids.contains(&p.id)).collect::<Vec<_>>()
    };
    if packages.is_empty() {
        return Err("nothing to update".into());
    }
    let dir = std::env::temp_dir();
    let tag = std::process::id();
    let plan = dir.join(format!("vijver-update-{tag}.json"));
    let events = dir.join(format!("vijver-update-{tag}.jsonl"));
    std::fs::write(&plan, serde_json::to_string(&packages).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::write(&events, "").map_err(|e| e.to_string())?;
    update(|s| s.updates.status = "updating".into());
    let process = match spawn_elevated(&plan, &events) {
        Ok(h) => h.0 as isize,
        Err(e) => {
            log::info!("installs: update not started: {e}");
            update(|s| s.updates.status = "available".into());
            let _ = std::fs::remove_file(&plan);
            let _ = std::fs::remove_file(&events);
            return Err(e);
        }
    };
    std::thread::spawn(move || {
        let process = HANDLE(process as *mut _);
        let name = |id: &str| packages.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_else(|| id.to_string());
        use std::io::{Seek, SeekFrom};
        let mut read = 0u64;
        let mut partial = String::new();
        let mut installed: Vec<String> = vec![];
        loop {
            let done = unsafe { WaitForSingleObject(process, 300) } == WAIT_OBJECT_0;
            // Read only newly appended bytes from the events file instead of re-reading from 0.
            if let Ok(mut f) = std::fs::File::open(&events) {
                if f.seek(SeekFrom::Start(read)).is_ok() {
                    let mut chunk = String::new();
                    if let Ok(n) = f.read_to_string(&mut chunk)
                        && n > 0
                    {
                        read += n as u64;
                        partial.push_str(&chunk);
                        if let Some(end) = partial.rfind('\n').map(|i| i + 1) {
                            for line in partial[..end].lines() {
                                let Ok(ev) = serde_json::from_str::<WorkerEvent>(line) else { continue };
                                let message = if ev.status == "failed" { format!("winget exit code {:#x}", ev.code as u32) } else { String::new() };
                                let _ = set_job(&format!("winget:{}", ev.id), &name(&ev.id), &ev.status, ev.percent, &message);
                                if ev.status == "installed" {
                                    installed.push(ev.id.clone());
                                }
                                if ev.status != "installing" {
                                    log::info!("installs: {} {}{}", ev.id, ev.status, if message.is_empty() { String::new() } else { format!(" ({message})") });
                                }
                            }
                            partial.drain(..end);
                        }
                    }
                }
            }
            if done {
                break;
            }
        }
        unsafe {
            let _ = CloseHandle(process);
        }
        let _ = std::fs::remove_file(&plan);
        let _ = std::fs::remove_file(&events);
        // Still to do: what failed, and what wasn't chosen this time.
        let left: Vec<Package> = snapshot().updates.packages.into_iter().filter(|p| !installed.contains(&p.id)).collect();
        let restart = restart_pending();
        update(|s| {
            s.updates.packages = left.clone();
            s.updates.status = if restart {
                "restart".into()
            } else if left.is_empty() {
                "complete".into()
            } else {
                "available".into()
            };
        });
    });
    Ok(())
}

/// Pond's "complete" badge goes away when clicked.
pub fn updates_acknowledge() {
    update(|s| {
        if s.updates.status == "complete" {
            s.updates.status = String::new();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_upgrade_table() {
        let raw = "   - \r   \\ \r\nName                         Id                     Version   Available Source\n------------------------------------------------------------------------------\nNode.js                      OpenJS.NodeJS.24       24.15.0   24.22.3   winget\nWindows-subsysteem voor Linux Microsoft.WSL         2.7.3.0   3.0.5     winget\n16 upgrades available.\n";
        let p = parse_upgrades(raw);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].id, "OpenJS.NodeJS.24");
        assert_eq!(p[0].available, "24.22.3");
        assert_eq!(p[1].name, "Windows-subsysteem voor Linux");
        assert_eq!(p[1].id, "Microsoft.WSL");
    }

    #[test]
    fn parses_crlf_output() {
        let raw = "Name          Id              Version  Available Source\r\n------------------------------------------------------\r\nApp Installer Microsoft.AppIn 1.29.379 1.29.380  winget\r\n1 upgrade available.\r\n";
        let p = parse_upgrades(raw);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].id, "Microsoft.AppIn");
    }

    #[test]
    fn parses_progress() {
        assert_eq!(parse_progress("  ██████▒▒▒  12.0 MB / 48.0 MB"), Some(0.25));
        assert_eq!(parse_progress("  ███  45%"), Some(0.45));
        assert_eq!(parse_progress("Successfully installed"), None);
    }
}
