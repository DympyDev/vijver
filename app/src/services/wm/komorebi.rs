//! The komorebi adapter: `komorebic state` for the state, and for changes a named pipe
//! Vijver serves (`\\.\pipe\vijver-<pid>`) that `komorebic subscribe-pipe` tells
//! komorebi to write to; each line is `{ "event": …, "state": … }` with the whole state.
//!
//! komorebi's workspaces are per screen and exist while empty, so every one shows; the
//! spare row is the one past the last (focusing it makes it). Commands act on the
//! focused window, so a move focuses the window first, as with LeopardWM.

use super::{MonitorSnap, Snapshot, WorkspaceSnap};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, HANDLE, ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING, ERROR_NO_DATA};
use windows::Win32::Storage::FileSystem::{ReadFile, PIPE_ACCESS_INBOUND};
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_NOWAIT};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

static CACHED_EXE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// `komorebic`, next to the running komorebi, else on PATH. Cached so CLI calls don't
/// snapshot the entire OS process table every time.
fn exe() -> PathBuf {
    let mut cache = CACHED_EXE.lock().unwrap();
    if let Some(p) = cache.as_ref().filter(|p| p.exists()) {
        return p.clone();
    }
    let found = super::process_dir("komorebi.exe")
        .map(|d| d.join("komorebic.exe"))
        .filter(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from("komorebic.exe"));
    if found.is_absolute() {
        *cache = Some(found.clone());
    }
    found
}

fn ring(v: &Value) -> &[Value] {
    v["elements"].as_array().map(Vec::as_slice).unwrap_or_default()
}

fn hwnds(container: &Value) -> impl Iterator<Item = isize> + '_ {
    ring(&container["windows"]).iter().filter_map(|w| w["hwnd"].as_i64().map(|h| h as isize))
}

/// The snapshot from komorebi's state (`komorebic state`, or a notification's `state`).
/// Screens are named as Windows names them (`\\.\` + komorebi's `name`).
fn parse(state: &Value, foreground: isize) -> Snapshot {
    let monitors = ring(&state["monitors"]);
    let mut snapshot = Snapshot::default();
    for (mi, m) in monitors.iter().enumerate() {
        let name = m["name"].as_str().unwrap_or_default();
        let device = if name.starts_with(r"\\.\") { name.to_string() } else { format!(r"\\.\{name}") };
        if state["monitors"]["focused"].as_u64() == Some(mi as u64) {
            snapshot.focused_monitor = device.clone();
        }
        let mut snap = MonitorSnap { device: device.clone(), active: m["workspaces"]["focused"].as_u64().unwrap_or(0) as usize, workspaces: Vec::new() };
        for (i, w) in ring(&m["workspaces"]).iter().enumerate() {
            let mut windows: Vec<(isize, bool)> = Vec::new();
            for c in ring(&w["containers"]) {
                windows.extend(hwnds(c).map(|h| (h, false)));
            }
            if w["monocle_container"].is_object() {
                windows.extend(hwnds(&w["monocle_container"]).map(|h| (h, false)));
            }
            if let Some(h) = w["maximized_window"]["hwnd"].as_i64() {
                windows.push((h as isize, false));
            }
            windows.extend(ring(&w["floating_windows"]).iter().filter_map(|f| f["hwnd"].as_i64().map(|h| (h as isize, true))));
            if windows.iter().any(|(h, _)| *h == foreground) {
                snapshot.focused_window = Some(foreground);
            }
            snap.workspaces.push(WorkspaceSnap { index: i, name: w["name"].as_str().map(String::from), kept: true, windows });
        }
        let next = snap.workspaces.len();
        snap.workspaces.push(WorkspaceSnap { index: next, ..Default::default() });
        snapshot.monitors.push(snap);
    }
    if snapshot.focused_monitor.is_empty() {
        snapshot.focused_monitor = snapshot.monitors.first().map(|m| m.device.clone()).unwrap_or_default();
    }
    snapshot
}

fn foreground() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

fn apply(generation: u64, state: &Value) {
    let snapshot = parse(state, foreground());
    if snapshot.monitors.is_empty() {
        super::unavailable(generation);
    } else {
        super::publish(generation, snapshot);
    }
}

/// Vijver's end of the pipe komorebi writes to.
struct Pipe(HANDLE);

impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn serve(name: &str) -> Result<Pipe, String> {
    let path = HSTRING::from(format!(r"\\.\pipe\{name}"));
    let h = unsafe { CreateNamedPipeW(&path, PIPE_ACCESS_INBOUND, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_NOWAIT, 1, 0, 1 << 20, 0, None) };
    if h.is_invalid() {
        return Err(format!("can't create {}", path));
    }
    Ok(Pipe(h))
}

// A failed subscription must not leave the adapter blocked in ConnectNamedPipe.
fn connect(pipe: &Pipe, timeout: Duration, current: impl Fn() -> bool) -> bool {
    let start = std::time::Instant::now();
    while current() {
        // With PIPE_NOWAIT the first success means listening, not connected.
        if let Err(e) = unsafe { ConnectNamedPipe(pipe.0, None) } {
            if e.code() == ERROR_PIPE_CONNECTED.to_hresult() { return true; }
            if e.code() != ERROR_PIPE_LISTENING.to_hresult() { return false; }
        }
        if start.elapsed() >= timeout { break; }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

pub fn run(generation: u64) {
    let name = format!("vijver-{}-{generation}", std::process::id());
    while super::current(generation) {
        let state = super::cli(&exe(), &["state"]).and_then(|s| serde_json::from_str::<Value>(&s).map_err(|e| e.to_string()));
        let state = match state {
            Ok(s) => s,
            Err(e) => {
                log::warn!("komorebi not reachable ({e}); retrying");
                super::unavailable(generation);
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }
        };
        apply(generation, &state);
        let pipe = match serve(&name) {
            Ok(p) => p,
            Err(e) => {
                log::warn!("komorebi: {e}");
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }
        };
        // komorebi connects once it's told to; the pipe waits for it meanwhile.
        let exe = exe();
        let subscribe = name.clone();
        std::thread::spawn(move || {
            if let Err(e) = super::cli(&exe, &["subscribe-pipe", &subscribe]) {
                log::warn!("komorebi subscribe-pipe: {e}");
            }
        });
        if connect(&pipe, Duration::from_secs(5), || super::current(generation)) {
            read_lines(&pipe, || super::current(generation), |line| {
                if let Ok(n) = serde_json::from_str::<Value>(line) {
                    apply(generation, &n["state"]);
                }
            });
        }
        drop(pipe);
        if super::current(generation) {
            log::warn!("komorebi event stream ended");
            super::unavailable(generation);
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

/// Newline-separated messages from the pipe; of several waiting at once only the last
/// is handled (each carries the whole state). Stop even if a retired pipe is idle.
fn read_lines(pipe: &Pipe, current: impl Fn() -> bool, mut each: impl FnMut(&str)) {
    let mut pending: Vec<u8> = Vec::new();
    let mut buf = vec![0u8; 1 << 16];
    while current() {
        let mut read = 0u32;
        if let Err(e) = unsafe { ReadFile(pipe.0, Some(&mut buf), Some(&mut read), None) } {
            if e.code() == ERROR_NO_DATA.to_hresult() {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            return;
        }
        if read == 0 { return; }
        pending.extend_from_slice(&buf[..read as usize]);
        let Some(end) = pending.iter().rposition(|b| *b == b'\n') else { continue };
        let complete: Vec<u8> = pending.drain(..=end).collect();
        let text = String::from_utf8_lossy(&complete);
        if let Some(last) = text.lines().rev().find(|l| !l.trim().is_empty()) {
            each(last);
        }
    }
}

// ---------- commands ----------

fn komorebic(args: &[&str]) -> Result<(), String> {
    super::cli(&exe(), args).map(|_| ())
}

fn screen_index(snapshot: &Snapshot, device: &str) -> Result<usize, String> {
    snapshot.monitors.iter().position(|m| m.device == device).ok_or_else(|| format!("monitor {device} disconnected"))
}

pub fn focus_workspace(device: &str, index: usize) -> Result<(), String> {
    let screen = screen_index(&super::snapshot(), device)?;
    komorebic(&["focus-monitor-workspace", &screen.to_string(), &index.to_string()])
}

/// komorebi moves the focused window: focus it, move it (komorebi follows it there),
/// cycle it to the slot, then give the focus back.
pub fn move_window(hwnd: isize, workspace: usize, slot: usize) -> Result<(), String> {
    let snapshot = super::snapshot();
    let (device, from) = snapshot.location_of(hwnd).ok_or("window isn't managed by komorebi")?;
    let previous_focus = snapshot.focused_window;
    let previous_active = snapshot.active_on(&device).unwrap_or(from);
    if !super::focus_window(hwnd)? {
        return Err("couldn't focus the window".into());
    }
    if !super::wait_until(800, |s| s.focused_window == Some(hwnd)) {
        return Err("komorebi didn't focus the requested window".into());
    }
    if workspace != from {
        komorebic(&["move-to-workspace", &workspace.to_string()])?;
        let target = (device.clone(), workspace);
        if !super::wait_until(1500, |s| s.location_of(hwnd).as_ref() == Some(&target)) {
            return Err("komorebi didn't move the window".into());
        }
    }
    super::step_to_slot(hwnd, slot, |left| komorebic(&["cycle-move", if left { "previous" } else { "next" }]))?;
    super::sleep(80);
    match previous_focus.filter(|f| *f != hwnd && super::win::is_window(*f)) {
        Some(f) => {
            super::focus_window(f)?;
        }
        None if previous_active != workspace => focus_workspace(&device, previous_active)?,
        None => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a running komorebi"]
    fn live_komorebi() {
        let text = super::super::cli(&exe(), &["state"]).unwrap();
        let s = parse(&serde_json::from_str(&text).unwrap(), foreground());
        assert!(!s.monitors.is_empty());
        assert!(s.monitors.iter().all(|m| m.device.len() > 4 && m.active < m.workspaces.len()));
    }

    #[test]
    fn subscription_times_out_and_reads_a_real_pipe() {
        use std::io::Write;
        let name = format!("vijver-pipe-test-{}", std::process::id());
        let pipe = serve(&name).unwrap();
        assert!(!connect(&pipe, Duration::ZERO, || true));
        let mut writer = std::fs::OpenOptions::new().write(true).open(format!(r"\\.\pipe\{name}")).unwrap();
        assert!(connect(&pipe, Duration::from_secs(1), || true));
        writer.write_all(b"old\nnew\n").unwrap();
        let start = std::time::Instant::now();
        let last = std::cell::Cell::new(false);
        read_lines(&pipe, || !last.get() && start.elapsed() < Duration::from_secs(1), |line| last.set(line == "new"));
        assert!(last.get());
    }

    #[test]
    fn disconnected_monitor_never_redirects_a_command_to_screen_zero() {
        let mut s = parse(&serde_json::json!({"monitors":{"elements":[{"name":"DISPLAY1"},{"name":"DISPLAY2"}]}}), 0);
        let second = s.monitors[1].device.clone();
        assert_eq!(screen_index(&s, &second), Ok(1));
        s.monitors.pop();
        assert!(screen_index(&s, &second).is_err());
    }

    #[test]
    fn reads_komorebis_rings() {
        let state = serde_json::json!({
            "monitors": { "focused": 0, "elements": [{
                "name": "DISPLAY1",
                "workspaces": { "focused": 1, "elements": [
                    { "name": null, "containers": { "focused": 0, "elements": [] }, "monocle_container": null, "maximized_window": null, "floating_windows": { "elements": [], "focused": 0 } },
                    { "name": "Code", "containers": { "focused": 0, "elements": [
                        { "id": "x", "windows": { "focused": 0, "elements": [{ "hwnd": 5, "title": "a", "exe": "a.exe" }] } },
                        { "id": "y", "windows": { "focused": 0, "elements": [{ "hwnd": 6 }, { "hwnd": 7 }] } }
                    ]}, "monocle_container": null, "maximized_window": null, "floating_windows": { "elements": [{ "hwnd": 8 }], "focused": 0 } }
                ]}
            }]}
        });
        let s = parse(&state, 6);
        let m = &s.monitors[0];
        assert_eq!(m.device, r"\\.\DISPLAY1");
        assert_eq!(m.active, 1);
        assert_eq!(m.workspaces.len(), 3);
        assert!(m.workspaces[0].kept && m.workspaces[0].windows.is_empty());
        assert_eq!(m.workspaces[1].name.as_deref(), Some("Code"));
        assert_eq!(m.workspaces[1].windows, vec![(5, false), (6, false), (7, false), (8, true)]);
        assert!(!m.workspaces[2].kept);
        assert_eq!(s.focused_window, Some(6));
        assert_eq!(s.focused_monitor, r"\\.\DISPLAY1");
    }
}
