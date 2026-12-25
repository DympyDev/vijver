//! The LeopardWM adapter (Pond's NiriMsg.qml).
//!
//! - Startup: `lwm query workspaces` (membership snapshot). Column order for workspaces
//!   that aren't on screen is seeded from LeopardWM's own `workspace-state.json`.
//! - Live: `lwm subscribe --events workspace,focused_window,layout,workspace_state`.
//!   `workspace_state` re-sends full membership snapshots on change; `layout_changed`
//!   gives column order for the visible workspace.
//! - Actions: `lwm workspace N --monitor DEVICE`; focus-by-hwnd uses Win32 (LeopardWM has
//!   no focus-by-id; it follows foreground changes), see docs/port-log.md.

use super::{MonitorSnap, Snapshot, WorkspaceSnap};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const WORKSPACE_COUNT: usize = 9;

fn lwm() -> Command {
    let installed = PathBuf::from(r"C:\Program Files\LeopardWM\bin\lwm.exe");
    let mut cmd = Command::new(if installed.exists() { installed } else { PathBuf::from("lwm.exe") });
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

// ---------- model ----------

#[derive(Default)]
struct Ws {
    name: Option<String>,
    members: Vec<isize>,
}

#[derive(Default)]
struct Mon {
    id: u64,
    active: usize,
    workspaces: BTreeMap<usize, Ws>,
}

#[derive(Default)]
struct Model {
    focused_monitor: String,
    focused_window: Option<isize>,
    monitors: BTreeMap<String, Mon>,
    floating: HashSet<isize>,
    /// Column order hints per (monitor device, workspace index).
    order: HashMap<(String, usize), Vec<isize>>,
}

static MODEL: OnceLock<Mutex<Model>> = OnceLock::new();
fn model() -> &'static Mutex<Model> {
    MODEL.get_or_init(Default::default)
}

impl Model {
    fn device_for(&self, monitor_id: u64) -> Option<String> {
        self.monitors.iter().find(|(_, m)| m.id == monitor_id).map(|(d, _)| d.clone())
    }

    fn apply_snapshot(&mut self, records: &[Value], focused_monitor: Option<&str>) {
        let mut monitors: BTreeMap<String, Mon> = BTreeMap::new();
        self.floating.clear();
        for r in records {
            let device = r["monitor_device_name"].as_str().unwrap_or_default().to_string();
            match r["kind"].as_str() {
                Some("monitor") => {
                    let m = monitors.entry(device).or_default();
                    m.id = r["monitor_id"].as_u64().unwrap_or(0);
                    m.active = r["active_workspace_index"].as_u64().unwrap_or(0) as usize;
                }
                Some("workspace") => {
                    let i = r["workspace_index"].as_u64().unwrap_or(0) as usize;
                    monitors.entry(device).or_default().workspaces.entry(i).or_default().name = r["name"].as_str().map(String::from);
                }
                Some("window") => {
                    let i = r["workspace_index"].as_u64().unwrap_or(0) as usize;
                    let Some(h) = r["hwnd"].as_i64() else { continue };
                    let h = h as isize;
                    monitors.entry(device).or_default().workspaces.entry(i).or_default().members.push(h);
                    if r["is_floating"].as_bool() == Some(true) {
                        self.floating.insert(h);
                    }
                }
                _ => {}
            }
        }
        self.monitors = monitors;
        self.order.retain(|(device, _), _| self.monitors.contains_key(device));
        self.focused_monitor = focused_monitor.unwrap_or(&self.focused_monitor).to_string();
        if !self.monitors.contains_key(&self.focused_monitor) {
            self.focused_monitor = self.monitors.keys().next().cloned().unwrap_or_default();
        }
        if self.focused_window.is_some_and(|h| !self.monitors.values().any(|m| m.workspaces.values().any(|w| w.members.contains(&h)))) {
            self.focused_window = None;
        }
    }

    fn apply_event(&mut self, e: &Value) {
        let device = e["monitor"].as_u64().and_then(|id| self.device_for(id));
        match e["type"].as_str() {
            Some("workspace_changed") => {
                if let (Some(d), Some(i)) = (device, e["new_index"].as_u64()) {
                    if let Some(m) = self.monitors.get_mut(&d) {
                        m.active = i as usize;
                    }
                    self.focused_monitor = d;
                }
            }
            Some("focused_window_changed") => self.focused_window = e["hwnd"].as_i64().map(|h| h as isize),
            Some("layout_changed") => {
                if let (Some(d), Some(i)) = (device, e["workspace_index"].as_u64()) {
                    let tiled: Vec<isize> = e["columns"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .flat_map(|c| c["window_ids"].as_array().cloned().unwrap_or_default())
                        .filter_map(|v| v.as_i64().map(|h| h as isize))
                        .collect();
                    self.order.insert((d, i as usize), tiled);
                }
            }
            _ => {}
        }
    }

    /// Seed column order from LeopardWM's persisted layout (best effort).
    fn seed_order(&mut self) {
        let Some(appdata) = std::env::var_os("APPDATA") else { return };
        let path = PathBuf::from(appdata).join(r"leopardwm\data\workspace-state.json");
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let Ok(json) = serde_json::from_str::<Value>(&text) else { return };
        for ws in json["workspaces"].as_array().into_iter().flatten() {
            let device = ws["monitor_device_name"].as_str().unwrap_or_default().to_string();
            let i = ws["workspace_index"].as_u64().unwrap_or(0) as usize;
            let order: Vec<isize> = ws["workspace"]["columns"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|c| c["windows"].as_array().cloned().unwrap_or_default())
                .filter_map(|v| v.as_i64().map(|h| h as isize))
                .collect();
            self.order.entry((device, i)).or_insert(order);
        }
    }

    /// The nine workspaces per screen, tiled windows in column order (the hints, then
    /// any the hints miss), floating ones last.
    fn snapshot(&self) -> Snapshot {
        let monitors = self
            .monitors
            .iter()
            .map(|(device, m)| MonitorSnap {
                device: device.clone(),
                active: m.active,
                workspaces: (0..WORKSPACE_COUNT)
                    .map(|i| {
                        let ws = m.workspaces.get(&i);
                        let members: &[isize] = ws.map(|w| w.members.as_slice()).unwrap_or(&[]);
                        let mut ordered: Vec<isize> = self
                            .order
                            .get(&(device.clone(), i))
                            .map(|o| o.iter().copied().filter(|h| members.contains(h) && !self.floating.contains(h)).collect())
                            .unwrap_or_default();
                        for &h in members {
                            if !ordered.contains(&h) && !self.floating.contains(&h) {
                                ordered.push(h);
                            }
                        }
                        let mut windows: Vec<(isize, bool)> = ordered.into_iter().map(|h| (h, false)).collect();
                        windows.extend(members.iter().copied().filter(|h| self.floating.contains(h)).map(|h| (h, true)));
                        WorkspaceSnap { index: i, name: ws.and_then(|w| w.name.clone()), kept: false, windows }
                    })
                    .collect(),
            })
            .collect();
        Snapshot { focused_monitor: self.focused_monitor.clone(), focused_window: self.focused_window, monitors }
    }
}

fn publish(generation: u64) {
    let snapshot = model().lock().unwrap().snapshot();
    super::publish(generation, snapshot);
}

#[test]
fn unplugging_the_focused_monitor_clears_its_window_and_order() {
    let mut model = Model::default();
    let main = serde_json::json!({"kind":"monitor","monitor_device_name":"main"});
    let left = serde_json::json!({"kind":"monitor","monitor_device_name":"left"});
    let window = serde_json::json!({"kind":"window","monitor_device_name":"left","hwnd":17});
    model.apply_snapshot(&[main.clone(), left.clone(), window], Some("left"));
    model.focused_window = Some(17);
    model.order.insert(("left".into(), 0), vec![17]);
    model.apply_snapshot(std::slice::from_ref(&main), None);
    assert_eq!(model.snapshot().focused_monitor, "main");
    assert!(model.focused_window.is_none() && model.order.is_empty());
    model.apply_snapshot(&[main, left], Some("left"));
    assert_eq!(model.snapshot().monitors.len(), 2);
}

#[test]
#[ignore = "requires a running LeopardWM"]
fn live_leopardwm() {
    initial_snapshot().unwrap();
    let s = model().lock().unwrap().snapshot();
    let screens = super::windows::monitors();
    super::assert_live_snapshot(&s);
    eprintln!("LeopardWM on {} of {} Windows monitor(s)", s.monitors.len(), screens.len());
}

fn initial_snapshot() -> Result<(), String> {
    let out = lwm().args(["query", "workspaces"]).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let lines: Vec<Value> = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let focused = lines.iter().find_map(|l| l["focused_monitor_device_name"].as_str().map(String::from));
    let records: Vec<Value> = lines.iter().flat_map(|l| l["records"].as_array().cloned().unwrap_or_default()).collect();
    let mut m = model().lock().unwrap();
    m.apply_snapshot(&records, focused.as_deref());
    m.seed_order();
    Ok(())
}

/// The adapter's thread: a snapshot, then the event stream, reconnecting while it's the
/// adapter in use.
pub fn run(generation: u64) {
    while super::current(generation) {
        if let Err(e) = initial_snapshot() {
            log::warn!("LeopardWM not reachable ({e}); retrying");
            super::unavailable(generation);
            std::thread::sleep(Duration::from_secs(3));
            continue;
        }
        publish(generation);
        run_stream(generation);
        super::unavailable(generation);
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn run_stream(generation: u64) {
    let child = lwm()
        .args(["subscribe", "--events", "workspace,focused_window,layout,workspace_state"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return };
    let stdout = child.stdout.take().unwrap();
    let mut snapshot: Option<(Option<String>, Vec<Value>)> = None;
    let (tx, rx) = std::sync::mpsc::sync_channel(64);
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() { break; }
        }
    });
    while super::current(generation) {
        let line = match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(line) if super::current(generation) => line,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            _ => break,
        };
        let Ok(e) = serde_json::from_str::<Value>(&line) else { continue };
        match e["type"].as_str() {
            Some("workspace_snapshot_begin") => {
                snapshot = Some((e["focused_monitor_device_name"].as_str().map(String::from), Vec::new()));
                continue;
            }
            Some("workspace_snapshot_chunk") => {
                if let Some((_, recs)) = snapshot.as_mut() {
                    recs.extend(e["records"].as_array().cloned().unwrap_or_default());
                }
                continue;
            }
            Some("workspace_snapshot_end") => {
                if let Some((focused, recs)) = snapshot.take() {
                    model().lock().unwrap().apply_snapshot(&recs, focused.as_deref());
                }
            }
            _ => model().lock().unwrap().apply_event(&e),
        }
        publish(generation);
    }
    let _ = child.kill();
    let _ = child.wait();
    if super::current(generation) {
        log::warn!("LeopardWM event stream ended");
    }
}

// ---------- commands ----------

/// The same workspace number can be active on several displays.
pub fn focus_workspace(device: &str, index: usize) -> Result<(), String> {
    switch_workspace(&super::snapshot(), device, index, lwm_run)
}

fn switch_workspace(
    state: &Snapshot,
    device: &str,
    index: usize,
    mut run: impl FnMut(&[&str]) -> Result<(), String>,
) -> Result<(), String> {
    if index >= WORKSPACE_COUNT { return Err("no such workspace".into()); }
    if device.is_empty() || state.active_on(device).is_none() {
        return Err("LeopardWM display disconnected".into());
    }
    let number = (index + 1).to_string();
    let result = run(&["workspace", &number, "--monitor", device]);
    // Older CLIs reject the option. A bare retry is safe only on a single screen.
    if state.monitors.len() == 1 && result.as_ref().is_err_and(|e| {
        e.contains("--monitor") && (e.contains("unexpected argument") || e.contains("unknown option"))
    }) {
        return run(&["workspace", &number]);
    }
    result
}

#[cfg(test)]
mod switching {
    use super::*;

    #[test]
    fn switch_targets_the_requested_display_even_when_another_is_focused() {
        let mut state = Snapshot { focused_monitor: "main".into(), ..Default::default() };
        for device in ["main", "above"] {
            state.monitors.push(MonitorSnap { device: device.into(), ..Default::default() });
        }
        let mut calls = 0;
        let result = switch_workspace(&state, "above", 8, |args| {
            calls += 1;
            assert_eq!(args, ["workspace", "9", "--monitor", "above"]);
            Err("unexpected argument '--monitor'".into())
        });
        assert!(result.is_err());
        assert_eq!(calls, 1);
        for (device, index) in [("", 0), ("gone", 1), ("main", 9)] {
            assert!(switch_workspace(&state, device, index, |_| panic!("invalid target")).is_err());
        }
    }

    #[test]
    fn legacy_retry_only_for_an_unsupported_option() {
        let mut state = Snapshot::default();
        state.monitors.push(MonitorSnap { device: "main".into(), ..Default::default() });
        let mut calls = 0;
        switch_workspace(&state, "main", 0, |args| {
            calls += 1;
            if calls == 1 { return Err("unexpected argument '--monitor'".into()); }
            assert_eq!(args, ["workspace", "1"]);
            Ok(())
        }).unwrap();
        assert_eq!(calls, 2);
        assert!(switch_workspace(&state, "main", 0, |args| {
            assert_eq!(args.len(), 4);
            Err("display unavailable".into())
        }).is_err());
    }
}

pub(super) fn lwm_run(args: &[&str]) -> Result<(), String> {
    let out = lwm().args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// Minimap drag-and-drop (Pond's DragSession + NiriMsg.moveWindow). LeopardWM 0.3.3 can
/// only move the *focused* window, so: focus it, `move-to-workspace`, step its column
/// to `slot` with `move left/right`, then give focus back to whatever had it (Pond
/// moves without focusing). Workspaces are 0-based here.
pub fn move_window(hwnd: isize, workspace: usize, slot: usize) -> Result<(), String> {
    if workspace >= WORKSPACE_COUNT {
        return Err("no such workspace".into());
    }
    let snapshot = super::snapshot();
    let (device, from) = snapshot.location_of(hwnd).ok_or("window isn't managed by LeopardWM")?;
    let previous_active = snapshot.active_on(&device).unwrap_or(from);
    let previous_focus = snapshot.focused_window;
    let floating = model().lock().unwrap().floating.contains(&hwnd);
    log::info!("minimap: move window to workspace {} slot {slot}", workspace + 1);

    if !super::focus_window(hwnd)? {
        return Err("couldn't focus the window".into());
    }
    if !super::wait_until(800, |s| s.focused_window == Some(hwnd)) {
        return Err("LeopardWM didn't focus the requested window".into());
    }

    if workspace != from {
        lwm_run(&["move-to-workspace", &(workspace + 1).to_string()])?;
        let target = (device.clone(), workspace);
        if !super::wait_until(1500, |s| s.location_of(hwnd).as_ref() == Some(&target)) {
            return Err("LeopardWM didn't move the window".into());
        }
        // Follow it there so it can be positioned.
        super::focus_window(hwnd)?;
        super::wait_until(800, |s| s.focused_window == Some(hwnd));
    }

    if !floating {
        // Column order for the now-visible workspace arrives with layout_changed.
        for _ in 0..20 {
            if model().lock().unwrap().order.get(&(device.clone(), workspace)).is_some_and(|o| o.contains(&hwnd)) {
                break;
            }
            super::sleep(30);
        }
        super::step_to_slot(hwnd, slot, |left| lwm_run(&["move", if left { "left" } else { "right" }]))?;
    }

    // Give focus back: to the window that had it, or (if that was the dragged one) to
    // the workspace you were looking at.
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
