//! Stopwatch and countdown timer for the Stopwatch widget, kept in Rust so they survive
//! a restart (state in `stopwatch.json`) and so the timer goes off with the sidebar
//! hidden or collapsed.
//!
//! The stopwatch runs in segments: start..pause. Each finished segment is appended to
//! `stopwatch-log.csv` in the config folder (start, end, hours, label), for keeping
//! track of hours worked; the card shows today's total from the recent ones.
//!
//! Published as `stopwatch`: { since, bankedMs, label, recent, timer }. Times are Unix
//! milliseconds; the frontend ticks the display itself.

use crate::{hub as state, paths};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timer {
    pub ends_at: i64,
    pub duration_ms: i64,
    /// Set once it has gone off (shown until dismissed).
    #[serde(default)]
    pub done: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StopwatchState {
    /// Start of the running segment; None while paused.
    pub since: Option<i64>,
    /// Time from earlier segments since the last reset.
    pub banked_ms: i64,
    /// What's being timed ("Vijver", "Client X"...), written to the log.
    pub label: String,
    /// Finished segments of the last two days, [start, end], for today's total.
    #[serde(skip_deserializing)]
    pub recent: Vec<[i64; 2]>,
    pub timer: Option<Timer>,
}

static STATE: Mutex<Option<StopwatchState>> = Mutex::new(None);
static WAKE: Condvar = Condvar::new();

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn state_path() -> std::path::PathBuf {
    paths::config_dir().join("stopwatch.json")
}
fn log_path() -> std::path::PathBuf {
    paths::config_dir().join("stopwatch-log.csv")
}

/// UTC ISO 8601 for the log (no time zone database needed; spreadsheets convert it).
fn iso(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Finished segments from the log that ended in the last 48 hours.
fn read_recent() -> Vec<[i64; 2]> {
    let cutoff = now_ms() - 48 * 3600 * 1000;
    let Ok(text) = std::fs::read_to_string(log_path()) else { return Vec::new() };
    text.lines()
        .filter_map(|line| {
            // start_ms,end_ms are the last two columns (after the readable ones).
            let cols: Vec<&str> = line.rsplitn(3, ',').collect();
            let end = cols.first()?.trim().parse::<i64>().ok()?;
            let start = cols.get(1)?.trim().parse::<i64>().ok()?;
            (end >= cutoff).then_some([start, end])
        })
        .collect()
}

fn append_log(start: i64, end: i64, label: &str) {
    if end - start < 1000 {
        return;
    }
    let path = log_path();
    let new = !path.exists();
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else {
        return log::warn!("stopwatch: can't write {}", path.display());
    };
    if new {
        let _ = writeln!(file, "start_utc,end_utc,hours,label,start_ms,end_ms");
    }
    let label = label.replace(['"', '\n', '\r'], " ");
    let hours = (end - start) as f64 / 3_600_000.0;
    let _ = writeln!(file, "{},{},{hours:.3},\"{label}\",{start},{end}", iso(start), iso(end));
}

fn load() -> StopwatchState {
    let mut s: StopwatchState =
        std::fs::read_to_string(state_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    s.recent = read_recent();
    s
}

fn save(s: &StopwatchState) {
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(state_path(), json);
    }
}

/// Change the state, save (outside the lock) and publish it.
fn update(f: impl FnOnce(&mut StopwatchState)) {
    let snapshot = {
        let mut guard = STATE.lock().unwrap();
        let s = guard.get_or_insert_with(load);
        f(s);
        WAKE.notify_one();
        s.clone()
    };
    save(&snapshot);
    state::publish("stopwatch", &snapshot);
}

/// End the running segment (logging it) and bank its time.
fn stop_segment(s: &mut StopwatchState) {
    if let Some(since) = s.since.take() {
        let now = now_ms();
        s.banked_ms += (now - since).max(0);
        append_log(since, now, &s.label);
        s.recent.push([since, now]);
    }
}

pub fn stopwatch_toggle() {
    update(|s| match s.since {
        Some(_) => stop_segment(s),
        None => s.since = Some(now_ms()),
    });
}

pub fn stopwatch_reset() {
    update(|s| {
        stop_segment(s);
        s.banked_ms = 0;
    });
}

pub fn stopwatch_label(label: String) {
    let label: String = label.trim().chars().take(60).collect();
    update(|s| {
        // A running segment is logged under the label it ran with.
        if s.since.is_some() && s.label != label {
            stop_segment(s);
            s.since = Some(now_ms());
        }
        s.label = label;
    });
}

pub fn timer_start(minutes: f64) {
    let duration_ms = (minutes.clamp(0.1, 24.0 * 60.0) * 60_000.0) as i64;
    update(|s| s.timer = Some(Timer { ends_at: now_ms() + duration_ms, duration_ms, done: false }));
}

/// Cancel a running timer, or dismiss one that went off.
pub fn timer_cancel() {
    update(|s| s.timer = None);
}

/// Open the work log (CSV) in the default app.
pub fn stopwatch_open_log() -> Result<(), String> {
    if !log_path().exists() {
        let _ = std::fs::write(log_path(), "start_utc,end_utc,hours,label,start_ms,end_ms\n");
    }
    super::open_uri(&log_path().to_string_lossy())
}

fn beep() {
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;
    unsafe {
        let _ = MessageBeep(MB_ICONASTERISK);
    }
}

pub fn init() {
    // Publish initial state without rewriting stopwatch.json on startup.
    let initial = {
        let mut guard = STATE.lock().unwrap();
        guard.get_or_insert_with(load).clone()
    };
    state::publish("stopwatch", &initial);
    // Sleep until the active countdown expires (zero wakeups when no timer runs), at most
    // 5 s at a time: Windows doesn't count time asleep in a wait's timeout, so a timer due
    // while the PC slept would otherwise go off its remaining time after waking.
    std::thread::spawn(move || loop {
        let remaining_ms = {
            let mut guard = STATE.lock().unwrap();
            loop {
                match guard.as_ref().and_then(|s| s.timer.as_ref()).filter(|t| !t.done) {
                    Some(t) => break t.ends_at - now_ms(),
                    None => guard = WAKE.wait(guard).unwrap(),
                }
            }
        };
        if remaining_ms <= 0 {
            let mut fired = false;
            update(|s| {
                if let Some(t) = s.timer.as_mut().filter(|t| !t.done && now_ms() >= t.ends_at) {
                    t.done = true;
                    fired = true;
                }
            });
            if fired {
                beep();
            }
        } else {
            let guard = STATE.lock().unwrap();
            let _ = WAKE.wait_timeout(guard, Duration::from_millis(remaining_ms.min(5_000) as u64)).unwrap();
        }
    });
}
