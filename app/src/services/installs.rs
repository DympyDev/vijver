//! Installs and updates (Pond's installs/State.qml + updates/State.qml).
//!
//! - Jobs: what the Installs card and its popup show, each { id, name, status,
//!   progress }. Fed by Vijver's own winget upgrades (every package of a batch, queued
//!   from the start) and, like Pond's `installs update` IPC, by anything that calls
//!   `vijver ipc installs update <id> <name> <status> <percent>`. Once nothing is queued
//!   or installing, the finished ones leave together `keep_finished` seconds (30) after
//!   the last one finished, and the card hides with them.
//! - A failed upgrade says why: winget's error code in words, and the last lines of its
//!   output. The failure also stays with the package in `updates.failures` (Settings →
//!   Updates shows it) until it upgrades or leaves the list.
//! - Updates: `winget upgrade` lists app upgrades (checked a minute after start, then
//!   every 12 h); Windows Update's pending restart shows as "restart". Starting the
//!   update upgrades each package in turn (`winget upgrade --id … --silent`), one job
//!   row per package with its download progress. The batch runs in an elevated helper
//!   (one UAC prompt), because machine-wide installers fail to upgrade otherwise.
//!
//! Publishes `installs` = { jobs, updates: { status, check, packages, failures } }.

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

#[derive(Serialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub name: String,
    /// "queued" | "installing" | "installed" | "failed"
    pub status: String,
    /// 0–1, or -1 when unknown.
    pub progress: f32,
    pub message: String,
    /// From → to ("24.15.0 → 24.22.3"), for winget upgrades.
    pub version: String,
    /// What went wrong, as the installer said it (winget's last lines of output).
    pub detail: Vec<String>,
    /// `app_icon` key of the matching Start-menu app, when there is one.
    pub icon_key: Option<String>,
    #[serde(skip)]
    pub(crate) finished: Option<Instant>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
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
    /// "" | "available" | "updating" | "complete" | "restart" | "check-failed"
    pub status: String,
    pub check: Check,
    pub packages: Vec<Package>,
    /// The last failed upgrade of a package still listed, by its winget id.
    pub failures: std::collections::BTreeMap<String, Failure>,
}

/// A failed refresh leaves the previous packages and their failure details intact.
#[derive(Serialize, Clone, PartialEq, Debug, Default)]
pub enum Check {
    #[default]
    Idle,
    Checking,
    Ready,
    Unavailable(String),
    Failed(String),
}

impl Updates {
    pub fn error(&self) -> Option<&str> {
        match &self.check {
            Check::Failed(e) | Check::Unavailable(e) => Some(e),
            _ => None,
        }
    }

    pub fn summary(&self) -> String {
        match self.check {
            Check::Idle => "No check yet".into(),
            Check::Checking => "Checking for app updates…".into(),
            Check::Failed(_) | Check::Unavailable(_) if !self.packages.is_empty() => "Check failed. Showing the last known list.".into(),
            Check::Failed(_) => "Couldn't check for updates".into(),
            Check::Unavailable(_) => "winget unavailable".into(),
            Check::Ready => match self.packages.len() {
                0 => "No updates found by winget".into(),
                1 => "1 app has an update".into(),
                n => format!("{n} apps have an update"),
            },
        }
    }

    fn select_batch(self, ids: &[String]) -> Result<Vec<Package>, String> {
        if self.status == "updating" {
            return Err("already updating".into());
        }
        if self.check != Check::Ready {
            return Err("check for updates successfully before installing".into());
        }
        let packages: Vec<_> = self.packages.into_iter().filter(|p| ids.contains(&p.id)).collect();
        if packages.is_empty() {
            return Err("nothing to update".into());
        }
        Ok(packages)
    }

    fn finish_check(&mut self, result: Result<Vec<Package>, Check>, restart: bool) {
        match result {
            Ok(packages) => {
                self.packages = packages;
                self.failures.retain(|id, _| self.packages.iter().any(|p| &p.id == id));
                self.check = Check::Ready;
            }
            Err(error) => self.check = error,
        }
        self.status = if restart {
            "restart"
        } else if self.error().is_some() {
            "check-failed"
        } else if !self.packages.is_empty() {
            "available"
        } else if self.status == "complete" {
            "complete"
        } else {
            ""
        }.into();
    }
}

#[derive(Serialize, Clone, PartialEq, Default)]
pub struct Failure {
    pub message: String,
    pub detail: Vec<String>,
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
    if id.is_empty() || name.is_empty() || !matches!(status, "queued" | "installing" | "installed" | "failed") || !(-1..=100).contains(&percent) {
        return Err("installs update <id> <name> queued|installing|installed|failed <percent -1..100> [message]".into());
    }
    put_job(id, name, status, percent, message, String::new(), Vec::new());
    Ok(())
}

fn put_job(id: &str, name: &str, status: &str, percent: i32, message: &str, version: String, detail: Vec<String>) {
    let icon_key = super::apps::icon_key_for_package(name);
    let job = Job {
        id: id.into(),
        name: name.into(),
        status: status.into(),
        progress: if percent < 0 { -1.0 } else { percent as f32 / 100.0 },
        message: message.into(),
        version,
        detail,
        icon_key,
        finished: matches!(status, "installed" | "failed").then(Instant::now),
    };
    update(|s| match s.jobs.iter_mut().find(|j| j.id == id) {
        // A later report keeps what an earlier one knew (the version of a queued upgrade).
        Some(existing) => {
            let version = if job.version.is_empty() { std::mem::take(&mut existing.version) } else { job.version.clone() };
            *existing = Job { version, ..job };
        }
        None => s.jobs.push(job),
    });
}

/// winget's error codes in words (its documented `APPINSTALLER_CLI_ERROR_*` and install
/// result codes); None for others, which its output explains instead.
fn winget_error(code: i32) -> Option<&'static str> {
    Some(match code as u32 {
        0x8A15_0006 => "The installer failed",
        0x8A15_0010 => "No installer fits this PC",
        0x8A15_0011 => "The download didn't match the expected installer (hash mismatch)",
        0x8A15_002B => "No applicable upgrade found",
        0x8A15_0101 => "The app is running: close it and try again",
        0x8A15_0102 => "Another installation is already in progress",
        0x8A15_0103 => "One of its files is in use",
        0x8A15_0104 => "A dependency is missing from this PC",
        0x8A15_0105 => "There's no more space on this PC",
        0x8A15_0106 => "There's not enough memory to install it",
        0x8A15_0107 => "It needs an internet connection",
        0x8A15_0108 => "The installer hit an error (its publisher's support may know more)",
        0x8A15_0109 => "Restart the PC to finish installing",
        0x8A15_010A => "It failed: restart the PC and try again",
        0x8A15_010B => "The PC will restart to finish installing",
        0x8A15_010C => "The installation was cancelled",
        0x8A15_010D => "Another version of it is already installed",
        0x8A15_010E => "A newer version of it is already installed",
        0x8A15_010F => "Your organisation's policies block installing it",
        0xFFFF_FFFF => "winget couldn't be started",
        _ => return None,
    })
}

/// A failed upgrade's message: winget's code in words, or the code itself.
fn failure_message(code: i32) -> String {
    if code == STALLED { return "winget stopped making progress. Check the installer before retrying.".into(); }
    match winget_error(code) {
        Some(words) => format!("{words} ({:#x})", code as u32),
        None => format!("winget exit code {:#x}", code as u32),
    }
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

// Known winget resource strings (AvailableUpgrades, UpdateNoPackagesFound
// and UpdateNoPackagesFoundReason). Unexpected messages never mean success.
fn summary_count(text: &str) -> Option<usize> {
    if let Some(n) = text.strip_prefix("Доступны обновления: ").and_then(|s| s.strip_suffix('.')) {
        return n.parse().ok();
    }
    let (n, suffix) = text.split_once(' ')?;
    match suffix {
        "upgrade available." | "upgrades available." | "updates beschikbaar." |
            "Aktualisierungen verfügbar." |
            "mises à niveau disponibles." |
            "actualizaciones disponibles." |
            "aggiornamenti disponibili." |
            "atualizações disponíveis." |
            "アップグレードを利用できます。" |
            "업그레이드를 사용할 수 있습니다." |
            "升级可用。" |
            "個升級可供使用。" => n.parse().ok(),
        _ => None,
    }
}

/// Parse `winget upgrade`'s table by the header's column starts (the header words
/// are localised, the layout isn't).
fn parse_upgrades(raw: &str) -> Result<Vec<Package>, Check> {
    let lines = visible_lines(raw);
    let malformed = || Check::Failed(format!("Couldn't read the winget update list. {}", detail(raw)));
    let Some(rule) = lines.iter().position(|l| l.len() > 20 && l.chars().all(|c| c == '-')) else {
        // Never interpret arbitrary text (or no output) as a successful empty check.
        let mut empty = false;
        for line in lines.iter().filter(|line| worth_keeping(line)) {
            match line.trim() {
                "No packages need an update." | "No available upgrade found." |
                "Geen updates beschikbaar." | "Geen beschikbare upgrade gevonden." |
                "Kein verfügbares Upgrade gefunden." |
                "In den konfigurierten Quellen sind keine neueren Paketversionen verfügbar." |
                "Mise à niveau disponible introuvable." |
                "Aucune version de package plus récente n’est disponible à partir des sources configurées." |
                "No se ha encontrado ninguna actualización disponible." |
                "No hay versiones más recientes del paquete disponibles en las fuentes configuradas." |
                "Non sono stati trovati aggiornamenti disponibili." |
                "Non sono disponibili versioni più recenti del pacchetto dalle origini configurate." |
                "Nenhuma atualização disponível foi encontrada." |
                "Nenhuma versão de pacote mais recente está disponível nas origens configuradas." |
                "利用可能なアップグレードが見つかりませんでした。" |
                "構成されたソースから入手できる新しいパッケージ バージョンはありません。" |
                "사용 가능한 업그레이드를 찾을 수 없습니다." |
                "구성된 원본에서 사용할 수 있는 최신 패키지 버전이 없습니다." |
                "Доступные обновления не найдены." |
                "Более новые версии пакетов недоступны в настроенных источниках." |
                "找不到可用的升级。" |
                "配置的源中没有可用的较新的包版本。" |
                "找不到可用的升級。" |
                "沒有較新的套件版本可從設定的來源使用。" |
                "No newer package versions are available from the configured sources." => empty = true,
                other => return Err(Check::Failed(format!("Couldn't read the winget update list. {}", other.chars().take(240).collect::<String>()))),
            }
        }
        return if empty { Ok(Vec::new()) } else { Err(malformed()) };
    };
    if let Some(problem) = lines[..rule.saturating_sub(1)].iter().find(|line| worth_keeping(line)) {
        return Err(Check::Failed(format!("winget reported a problem. {}", problem.trim().chars().take(240).collect::<String>())));
    }
    let header = rule.checked_sub(1).and_then(|i| lines.get(i)).ok_or_else(malformed)?;
    let chars: Vec<char> = header.chars().collect();
    let mut starts = vec![];
    for (i, c) in chars.iter().enumerate() {
        if !c.is_whitespace() && (i == 0 || chars[i - 1].is_whitespace()) {
            starts.push(i);
        }
    }
    if starts.len() > 5 {
        // Localized multi-word headings have one space within a column.
        starts.retain(|&i| i == 0 || (i > 1 && chars[i - 2].is_whitespace()));
    }
    if !(4..=5).contains(&starts.len()) {
        return Err(malformed());
    }
    let cell = |row: &[char], k: usize| -> String {
        let from = starts[k].min(row.len());
        let to = starts.get(k + 1).copied().unwrap_or(row.len()).min(row.len());
        row[from..to].iter().collect::<String>().trim().to_string()
    };
    let mut out = vec![];
    let mut finished = false;
    for line in &lines[rule + 1..] {
        let t = line.trim();
        if t.is_empty() {
            if !out.is_empty() { finished = true; }
            continue;
        }
        if let Some(count) = summary_count(t) {
            if count != out.len() { return Err(malformed()); }
            finished = true;
            continue;
        }
        if t.contains("--include-unknown") && t.starts_with(|c: char| c.is_ascii_digit()) {
            finished = true;
            continue;
        }
        let row: Vec<char> = line.chars().collect();
        if finished || row.len() <= starts[3] { return Err(malformed()); }
        let p = Package { name: cell(&row, 0), id: cell(&row, 1), version: cell(&row, 2), available: cell(&row, 3) };
        if p.name.is_empty() || p.id.is_empty() || p.id.contains([' ', '…']) || p.version.is_empty() || p.available.is_empty() {
            return Err(malformed());
        }
        out.push(p);
    }
    if out.is_empty() { Err(malformed()) } else { Ok(out) }
}

fn detail(raw: &str) -> String {
    visible_lines(raw).iter().rev().find(|line| worth_keeping(line))
        .map(|line| line.trim().chars().take(240).collect()).unwrap_or_default()
}

fn check_output(code: i32, stdout: &str, stderr: &str) -> Result<Vec<Package>, Check> {
    if code != 0 {
        let mut reason = detail(stderr);
        if reason.is_empty() {
            reason = detail(stdout);
        }
        return Err(Check::Failed(format!("{}. {reason}", failure_message(code))));
    }
    if !stderr.trim().is_empty() {
        return Err(Check::Failed(format!("winget reported an error. {}", detail(stderr))));
    }
    parse_upgrades(stdout)
}

fn list_upgrades() -> Result<Vec<Package>, Check> {
    run_check(winget().args(["upgrade", "--accept-source-agreements", "--disable-interactivity"]), Duration::from_secs(120))
}

/// Bound the read-only check so a stuck source can't block all later checks.
/// Installers run separately and are never killed by this timeout.
fn run_check(command: &mut Command, timeout: Duration) -> Result<Vec<Package>, Check> {
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
        .map_err(|e| Check::Unavailable(format!("Couldn't run winget. Check that App Installer is installed. {e}")))?;
    // Drain both streams while waiting. A full pipe would stall winget.
    fn read(mut pipe: impl Read + Send + 'static) -> std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = tx.send(pipe.read_to_end(&mut bytes).map(|_| bytes));
        });
        rx
    }
    let stdout = read(child.stdout.take().unwrap());
    let stderr = read(child.stderr.take().unwrap());
    let deadline = Instant::now() + timeout;
    let timed_out = || Check::Failed("The winget update check timed out. Check your connection and try again.".into());
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(result.err().map_or_else(timed_out, |e| Check::Failed(e.to_string())));
            }
        }
    };
    let output = |rx: std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>>| {
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now())).map_err(|_| timed_out())?
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).map_err(|e| Check::Failed(e.to_string()))
    };
    check_output(status.code().unwrap_or(-1), &output(stdout)?, &output(stderr)?)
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

/// A line of winget's output worth keeping for a failure: not blank, not a progress bar
/// or spinner frame.
fn worth_keeping(line: &str) -> bool {
    let t = line.trim();
    t.chars().count() > 2 && !t.contains(['█', '▒', '▓', '░']) && parse_progress(t).is_none()
}

/// Run `winget upgrade` for one package, calling `report(percent)` as its progress bar
/// redraws. Returns winget's exit code (0 = upgraded) and its last lines of output (what
/// a failure says about itself).
fn run_upgrade(id: &str, report: impl FnMut(i32)) -> (i32, Vec<String>) {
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
        .stderr(Stdio::piped())
        .spawn();
    let Ok(child) = child else { return (-1, vec!["winget wasn't found or couldn't start".into()]) };
    monitor_upgrade(child, Duration::from_secs(30 * 60), report)
}

const STALLED: i32 = -2;

/// The installer may be running independently of winget. Stop the batch and
/// report that uncertainty instead of starting another installer on top of it.
fn monitor_upgrade(mut child: std::process::Child, timeout: Duration, mut report: impl FnMut(i32)) -> (i32, Vec<String>) {
    use std::sync::mpsc::{sync_channel, RecvTimeoutError};
    let (tx, rx) = sync_channel(16);
    for mut pipe in [
        child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>),
        child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>),
    ].into_iter().flatten() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = [0; 4096];
            let mut line = Vec::new();
            while let Ok(n) = pipe.read(&mut buf) {
                if n == 0 { break; }
                for &b in &buf[..n] {
                    if matches!(b, b'\r' | b'\n') {
                        if !line.is_empty() && tx.send(String::from_utf8_lossy(&line).into_owned()).is_err() { return; }
                        line.clear();
                    } else if line.len() < 4096 {
                        line.push(b);
                    }
                }
            }
            if !line.is_empty() { let _ = tx.send(String::from_utf8_lossy(&line).into_owned()); }
        });
    }
    drop(tx);
    let mut kept = std::collections::VecDeque::new();
    let mut last = -2;
    let mut deadline = Instant::now() + timeout;
    let mut exited = None;
    loop {
        if exited.is_none() && let Ok(Some(status)) = child.try_wait() {
            exited = Some(status.code().unwrap_or(-1));
            // An installer descendant may have inherited the output handles.
            deadline = Instant::now() + Duration::from_secs(1);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            if let Some(code) = exited { return (code, kept.into()); }
            if child.kill().is_ok() { let _ = child.wait(); }
            kept.push_back("No progress from winget. Check the installer before retrying.".into());
            return (STALLED, kept.into());
        }
        let poll = remaining.min(Duration::from_millis(100));
        match rx.recv_timeout(poll) {
            Ok(text) => {
                if let Some(f) = parse_progress(&text) {
                    let pct = (f * 100.0).round() as i32;
                    if pct == last { continue; }
                    last = pct;
                    report(pct);
                } else if worth_keeping(&text) && kept.back().map(String::as_str) != Some(text.trim()) {
                    kept.push_back(text.trim().chars().take(200).collect());
                    if kept.len() > 12 { kept.pop_front(); }
                } else {
                    continue;
                }
                if exited.is_none() { deadline = Instant::now() + timeout; }
            }
            Err(RecvTimeoutError::Disconnected) => {
                if let Some(code) = exited { return (code, kept.into()); }
                std::thread::sleep(poll);
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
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
    /// winget's last lines of output, for a failure.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    output: Vec<String>,
}

/// Entry point for `vijver.exe update-worker …` (see main.rs): no window, no UI.
/// `dry` (`VIJVER_DRY_UPDATES=1`, for testing): pretend, without winget or changing
/// anything: each package counts up its progress, and the second one fails as a
/// running app makes winget fail, with output to match.
pub fn worker_main(plan: &std::path::Path, events: &std::path::Path, dry: bool) -> i32 {
    use std::io::Write;
    let packages: Vec<Package> = match std::fs::read_to_string(plan).ok().and_then(|s| serde_json::from_str(&s).ok()) {
        Some(p) => p,
        None => return 2,
    };
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(events) else { return 3 };
    let mut emit = |id: &str, status: &str, percent: i32, code: i32, output: Vec<String>| {
        let ev = WorkerEvent { id: id.into(), status: status.into(), percent, code, output };
        if let Ok(line) = serde_json::to_string(&ev) {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
    };
    for (i, p) in packages.iter().enumerate() {
        emit(&p.id, "installing", -1, 0, Vec::new());
        let (code, output) = if dry {
            std::thread::sleep(Duration::from_millis(1500));
            for pct in [10, 35, 60, 85, 100] {
                emit(&p.id, "installing", pct, 0, Vec::new());
                std::thread::sleep(Duration::from_millis(900));
            }
            if i == 1 {
                let lines = [format!("Found {} [{}] Version {}", p.name, p.id, p.available), "Starting package install...".into(), "Installer failed with exit code: 1618".into(), "Installation abandoned".into()];
                (0x8A15_0101u32 as i32, lines.into())
            } else {
                (0, Vec::new())
            }
        } else {
            run_upgrade(&p.id, |pct| emit(&p.id, "installing", pct, 0, Vec::new()))
        };
        if code == 0 {
            emit(&p.id, "installed", -1, 0, Vec::new());
        } else {
            emit(&p.id, "failed", -1, code, output);
            if code == STALLED { return 1; }
        }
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

/// The pretend worker (`update-worker-dry`), as an ordinary child process.
fn spawn_dry(plan: &std::path::Path, events: &std::path::Path) -> Result<windows::Win32::Foundation::HANDLE, String> {
    use std::os::windows::io::IntoRawHandle;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let child = Command::new(exe).arg("update-worker-dry").arg(plan).arg(events).creation_flags(NO_WINDOW).spawn().map_err(|e| e.to_string())?;
    Ok(windows::Win32::Foundation::HANDLE(child.into_raw_handle()))
}

// Serialize checks and batch startup so an older check can't overwrite a new batch.
static OPERATION: Mutex<()> = Mutex::new(());

fn check() {
    let Ok(_operation) = OPERATION.try_lock() else { return };
    if snapshot().updates.status == "updating" {
        return;
    }
    update(|s| s.updates.check = Check::Checking);
    let packages = list_upgrades();
    let restart = restart_pending();
    update(|s| s.updates.finish_check(packages, restart));
    let updates = snapshot().updates;
    if let Some(e) = updates.error() {
        log::warn!("installs: {e}");
    } else {
        log::info!("installs: {}", updates.summary());
    }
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
    // Finished jobs leave together once nothing is queued or installing, `keep_finished`
    // after the last one finished (the card hides with them); blocks on the Condvar while
    // there's nothing to expire.
    std::thread::spawn(move || loop {
        let last = {
            let mut g = STATE.lock().unwrap();
            loop {
                let jobs = g.as_ref().map(|s| s.jobs.as_slice()).unwrap_or_default();
                let active = jobs.iter().any(|j| j.finished.is_none());
                match jobs.iter().filter_map(|j| j.finished).max() {
                    Some(t) if !active => break t,
                    _ => g = TTL_WAKE.wait(g).unwrap(),
                }
            }
        };
        let ttl = finished_ttl();
        let elapsed = last.elapsed();
        if elapsed >= ttl {
            update(|s| {
                if s.jobs.iter().all(|j| j.finished.is_some()) {
                    s.jobs.clear();
                }
            });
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
    let _operation = OPERATION.try_lock().map_err(|_| "another update operation is in progress")?;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::WaitForSingleObject;
    let packages = snapshot().updates.select_batch(&ids)?;
    let dir = std::env::temp_dir();
    let tag = std::process::id();
    let plan = dir.join(format!("vijver-update-{tag}.json"));
    let events = dir.join(format!("vijver-update-{tag}.jsonl"));
    std::fs::write(&plan, serde_json::to_string(&packages).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::write(&events, "").map_err(|e| e.to_string())?;
    update(|s| s.updates.status = "updating".into());
    // The whole batch on the list from the start, each up next until its turn.
    let job_id = |id: &str| format!("winget:{id}");
    let version = |p: &Package| if p.version.is_empty() { p.available.clone() } else { format!("{} → {}", p.version, p.available) };
    for p in &packages {
        put_job(&job_id(&p.id), &p.name, "queued", -1, "", version(p), Vec::new());
    }
    // `VIJVER_DRY_UPDATES=1`: a pretend worker, not elevated and without winget (testing).
    let started = if std::env::var_os("VIJVER_DRY_UPDATES").is_some() { spawn_dry(&plan, &events) } else { spawn_elevated(&plan, &events) };
    let process = match started {
        Ok(h) => h.0 as isize,
        Err(e) => {
            log::info!("installs: update not started: {e}");
            let ids: Vec<String> = packages.iter().map(|p| job_id(&p.id)).collect();
            update(|s| {
                s.jobs.retain(|j| !(ids.contains(&j.id) && j.status == "queued"));
                s.updates.status = "available".into();
            });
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
                                let message = if ev.status == "failed" { failure_message(ev.code) } else { String::new() };
                                put_job(&format!("winget:{}", ev.id), &name(&ev.id), &ev.status, ev.percent, &message, String::new(), ev.output.clone());
                                match ev.status.as_str() {
                                    "installed" => {
                                        installed.push(ev.id.clone());
                                        update(|s| {
                                            s.updates.failures.remove(&ev.id);
                                        });
                                    }
                                    "failed" => {
                                        let failure = Failure { message: message.clone(), detail: ev.output.clone() };
                                        update(|s| {
                                            s.updates.failures.insert(ev.id.clone(), failure);
                                        });
                                    }
                                    _ => {}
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
        // The worker ended before reaching some (closed, crashed): they didn't happen.
        let ids: Vec<String> = packages.iter().map(|p| job_id(&p.id)).collect();
        update(|s| {
            for j in s.jobs.iter_mut().filter(|j| ids.contains(&j.id) && matches!(j.status.as_str(), "queued" | "installing")) {
                j.status = "failed".into();
                j.progress = -1.0;
                j.message = "The update stopped before it finished this one".into();
                j.finished = Some(Instant::now());
            }
        });
        // Still to do: what failed, and what wasn't chosen this time.
        let left: Vec<Package> = snapshot().updates.packages.into_iter().filter(|p| !installed.contains(&p.id)).collect();
        let restart = restart_pending();
        update(|s| {
            s.updates.packages = left.clone();
            s.updates.failures.retain(|id, _| left.iter().any(|p| &p.id == id));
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
        let raw = "   - \r   \\ \r\nName                         Id                     Version   Available Source\n------------------------------------------------------------------------------\nNode.js                      OpenJS.NodeJS.24       24.15.0   24.22.3   winget\nWindows-subsysteem voor Linux Microsoft.WSL         2.7.3.0   3.0.5     winget\n2 upgrades available.\n";
        let p = parse_upgrades(raw).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].id, "OpenJS.NodeJS.24");
        assert_eq!(p[0].available, "24.22.3");
        assert_eq!(p[1].name, "Windows-subsysteem voor Linux");
        assert_eq!(p[1].id, "Microsoft.WSL");
    }

    #[test]
    fn parses_crlf_output() {
        let raw = "Name          Id              Version  Available Source\r\n------------------------------------------------------\r\nApp Installer Microsoft.AppIn 1.29.379 1.29.380  winget\r\n1 upgrade available.\r\n";
        let p = parse_upgrades(raw).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].id, "Microsoft.AppIn");
    }

    #[test]
    fn check_distinguishes_empty_failed_and_unreadable_results() {
        let empty = "No packages need an update.\r\n";
        assert!(check_output(0, empty, "").unwrap().is_empty());
        for bad in ["", "Unexpected response", "Name Id Version Available\n-----------------------------\n", "-----------------------------\n"] {
            assert!(check_output(0, bad, "").is_err());
        }
        let Err(Check::Failed(reason)) = check_output(1603, empty, "source failed") else { panic!() };
        assert!(reason.contains("source failed") && reason.contains("0x643"));
        assert!(check_output(0, empty, "source failed").is_err());
        assert!(check_output(0, &format!("Failed to open source.\n{empty}"), "").is_err());
    }

    #[test]
    fn localized_empty_and_incomplete_results() {
        for empty in ["Geen updates beschikbaar.", "Kein verfügbares Upgrade gefunden.", "Mise à niveau disponible introuvable."] {
            assert!(check_output(0, empty, "").unwrap().is_empty());
        }
        let table = "Name          Id              Version  Available Source\n------------------------------------------------------\nApp Installer Microsoft.AppIn 1.29.379 1.29.380  winget\n";
        let last = "Second App    Vendor.App      1.0.0    2.0.0     winget\n";
        assert_eq!(parse_upgrades(&format!("{table}{last}2 Aktualisierungen verfügbar.")).unwrap().len(), 2);
        for bad in [format!("Failed to open source.\n{table}"), format!("{table}short\n{last}"),
            format!("{table}\n{last}"), format!("{table}2 upgrades available."), format!("{table}1 upgrade available.\nSource unavailable")] {
            assert!(check_output(0, &bad, "").is_err(), "{bad}");
        }
    }

    #[test]
    fn silent_install_stops_batch_and_reports_stall() {
        let child = Command::new("powershell.exe").creation_flags(NO_WINDOW)
            .args(["-NoProfile", "-NonInteractive", "-Command", "Start-Sleep -Seconds 20"])
            .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let (code, details) = monitor_upgrade(child, Duration::from_millis(150), |_| {});
        assert_eq!(code, STALLED);
        assert!(failure_message(code).contains("progress"));
        assert!(details.last().unwrap().contains("installer"));
    }

    #[test]
    fn missing_and_stuck_check_processes_are_reported() {
        let folder = crate::paths::TestDir::new();
        let mut missing = Command::new(folder.join("missing.exe"));
        assert!(matches!(run_check(&mut missing, Duration::from_secs(1)), Err(Check::Unavailable(_))));
        let mut slow = Command::new("powershell.exe");
        slow.creation_flags(NO_WINDOW).args(["-NoProfile", "-NonInteractive", "-Command", "Start-Sleep -Seconds 20"]);
        let Err(Check::Failed(reason)) = run_check(&mut slow, Duration::from_millis(100)) else { panic!() };
        assert!(reason.contains("timed out"));
    }

    #[test]
    fn failed_refresh_preserves_packages_until_a_successful_retry() {
        let mut u = Updates::default();
        assert_eq!(u.summary(), "No check yet");
        let p = Package { name: "Example".into(), id: "Test.App".into(), version: "1".into(), available: "2".into() };
        u.finish_check(Ok(vec![p.clone()]), false);
        let ids = std::slice::from_ref(&p.id);
        assert_eq!(u.clone().select_batch(ids).unwrap(), std::slice::from_ref(&p));
        u.check = Check::Checking;
        assert!(u.clone().select_batch(ids).is_err());
        u.failures.insert(p.id.clone(), Failure::default());
        for error in [Check::Unavailable("not installed".into()), Check::Failed("offline".into())] {
            u.finish_check(Err(error), false);
            assert_eq!(u.status, "check-failed");
            assert_eq!(u.packages, std::slice::from_ref(&p));
            assert!(u.failures.contains_key(&p.id));
            assert!(u.summary().contains("last known"));
            assert!(u.clone().select_batch(ids).is_err());
        }
        u.finish_check(Ok(vec![]), false);
        assert!(u.error().is_none() && u.packages.is_empty() && u.failures.is_empty());
        assert_eq!(u.check, Check::Ready);
    }

    #[test]
    fn says_why_an_upgrade_failed() {
        assert_eq!(failure_message(0x8A15_0101u32 as i32), "The app is running: close it and try again (0x8a150101)");
        assert_eq!(failure_message(1603), "winget exit code 0x643");
        assert_eq!(failure_message(-1), "winget couldn't be started (0xffffffff)");
    }

    #[test]
    fn keeps_lines_that_say_something() {
        assert!(worth_keeping("Installer failed with exit code: 1603"));
        assert!(!worth_keeping("  ██████▒▒▒  12.0 MB / 48.0 MB"));
        assert!(!worth_keeping("   - "));
        assert!(!worth_keeping(""));
    }

    #[test]
    fn parses_progress() {
        assert_eq!(parse_progress("  ██████▒▒▒  12.0 MB / 48.0 MB"), Some(0.25));
        assert_eq!(parse_progress("  ███  45%"), Some(0.45));
        assert_eq!(parse_progress("Successfully installed"), None);
    }
}
