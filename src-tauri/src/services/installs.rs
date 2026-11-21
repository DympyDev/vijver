//! Installs and updates (Pond's installs/State.qml + updates/State.qml).
//!
//! - Jobs: rows in the sidebar's Installs card, each { id, name, status, progress }.
//!   Fed by Vijver's own winget upgrades and, like Pond's `installs update` IPC, by
//!   anything that calls `vijver ipc installs update <id> <name> <status> <percent>`.
//!   Finished jobs leave on their own after 30 s (Pond).
//! - Updates: `winget upgrade` lists app upgrades (checked a minute after start, then
//!   every 12 h); Windows Update's pending restart shows as "restart". Starting the
//!   update upgrades each package in turn (`winget upgrade --id … --silent`), one job
//!   row per package with its download progress. Machine-wide installers may still
//!   ask for elevation (UAC).
//!
//! Publishes `installs` = { jobs, updates: { status, packages } }.

use crate::state;
use serde::Serialize;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::AppHandle;

const NO_WINDOW: u32 = 0x0800_0000;
const FINISHED_TTL: Duration = Duration::from_secs(30);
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

#[derive(Serialize, Clone, PartialEq)]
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

fn update(app: &AppHandle, f: impl FnOnce(&mut InstallsState)) {
    let next = {
        let mut g = STATE.lock().unwrap();
        let s = g.get_or_insert_with(Default::default);
        let before = s.clone();
        f(s);
        if *s == before {
            return;
        }
        s.clone()
    };
    state::publish(app, "installs", &next);
}

fn snapshot() -> InstallsState {
    STATE.lock().unwrap().clone().unwrap_or_default()
}

/// Add or replace a job (Pond's State.update).
pub fn set_job(app: &AppHandle, id: &str, name: &str, status: &str, percent: i32, message: &str) -> Result<(), String> {
    if id.is_empty() || name.is_empty() || !matches!(status, "installing" | "installed" | "failed") || !(-1..=100).contains(&percent) {
        return Err("installs update <id> <name> installing|installed|failed <percent -1..100> [message]".into());
    }
    let icon_key = super::apps::icon_key_by_name(name);
    let job = Job {
        id: id.into(),
        name: name.into(),
        status: status.into(),
        progress: if percent < 0 { -1.0 } else { percent as f32 / 100.0 },
        message: message.into(),
        icon_key,
        finished: (status != "installing").then(Instant::now),
    };
    update(app, |s| match s.jobs.iter_mut().find(|j| j.id == id) {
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

fn upgrade_one(app: &AppHandle, p: &Package) -> bool {
    let job = format!("winget:{}", p.id);
    let _ = set_job(app, &job, &p.name, "installing", -1, "");
    let child = winget()
        .args([
            "upgrade",
            "--id",
            &p.id,
            "--exact",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--disable-interactivity",
        ])
        .stdout(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        let _ = set_job(app, &job, &p.name, "failed", -1, "winget didn't start");
        return false;
    };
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
                            let _ = set_job(app, &job, &p.name, "installing", pct, "");
                        }
                    }
                    line.clear();
                } else {
                    line.push(b);
                }
            }
        }
    }
    let ok = child.wait().map(|s| s.success()).unwrap_or(false);
    let _ = set_job(app, &job, &p.name, if ok { "installed" } else { "failed" }, -1, "");
    log::info!("installs: {} {}", p.id, if ok { "upgraded" } else { "failed" });
    ok
}

fn check(app: &AppHandle) {
    if snapshot().updates.status == "updating" {
        return;
    }
    let packages = list_upgrades();
    let restart = restart_pending();
    update(app, |s| {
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

pub fn init(app: &AppHandle) {
    state::publish(app, "installs", &InstallsState::default());
    // Periodic check.
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            check(&handle);
            std::thread::sleep(CHECK_EVERY);
        }
    });
    // Finished jobs expire (Pond: 30 s after finishing).
    let handle = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        if snapshot().jobs.iter().any(|j| j.finished.is_some_and(|t| t.elapsed() >= FINISHED_TTL)) {
            update(&handle, |s| s.jobs.retain(|j| !j.finished.is_some_and(|t| t.elapsed() >= FINISHED_TTL)));
        }
    });
}

// ---------- commands ----------

#[tauri::command]
pub fn installs_dismiss(app: AppHandle, id: String) {
    update(&app, |s| s.jobs.retain(|j| !(j.id == id && j.status != "installing")));
}

/// Open an installed app from its row (Pond's launch), then drop the row.
#[tauri::command]
pub fn installs_launch(app: AppHandle, id: String) -> Result<(), String> {
    let job = snapshot().jobs.into_iter().find(|j| j.id == id).ok_or("no such job")?;
    let aumid = job.icon_key.as_deref().and_then(|k| k.strip_prefix("aumid:")).ok_or("app not found")?;
    super::open_uri(&format!("shell:AppsFolder\\{aumid}"))?;
    installs_dismiss(app, id);
    Ok(())
}

#[tauri::command]
pub async fn updates_check(app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || check(&app)).await;
}

/// Upgrade every listed package, one at a time.
#[tauri::command]
pub fn updates_start(app: AppHandle) -> Result<(), String> {
    let packages = {
        let s = snapshot();
        if s.updates.status == "updating" {
            return Err("already updating".into());
        }
        s.updates.packages
    };
    if packages.is_empty() {
        return Err("nothing to update".into());
    }
    update(&app, |s| s.updates.status = "updating".into());
    std::thread::spawn(move || {
        let mut failed = vec![];
        for p in &packages {
            if !upgrade_one(&app, p) {
                failed.push(p.clone());
            }
        }
        let restart = restart_pending();
        update(&app, |s| {
            s.updates.packages = failed.clone();
            s.updates.status = if restart {
                "restart".into()
            } else if failed.is_empty() {
                "complete".into()
            } else {
                "available".into()
            };
        });
    });
    Ok(())
}

/// Pond's "complete" badge goes away when clicked.
#[tauri::command]
pub fn updates_acknowledge(app: AppHandle) {
    update(&app, |s| {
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
