//! The GlazeWM adapter (v3), through its CLI: `glazewm query monitors` for the state,
//! `glazewm sub -e …` for changes (each one re-queries, coalesced), and
//! `glazewm command …` for actions.
//!
//! GlazeWM's workspaces have names (`"1"`, `"2"`, … in its default config), and only
//! active ones exist; the minimap lists them in GlazeWM's order. The spare row is the
//! next unused number, when the names are numbers. A window's container id lets a
//! command act on it without focusing it (`command --id <id> move --workspace 3`).

use super::{MonitorSnap, Snapshot, WorkspaceSnap};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

const EVENTS: &[&str] = &[
    "focus_changed",
    "focused_container_moved",
    "window_managed",
    "window_unmanaged",
    "workspace_activated",
    "workspace_deactivated",
    "workspace_updated",
    "monitor_added",
    "monitor_removed",
    "monitor_updated",
];

static CACHED_EXE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The CLI: the running GlazeWM's exe (it takes the CLI's commands too), else on PATH.
/// Cached so every `query monitors` doesn't snapshot the entire OS process table.
fn exe() -> PathBuf {
    let mut cache = CACHED_EXE.lock().unwrap();
    if let Some(p) = cache.as_ref().filter(|p| p.exists()) {
        return p.clone();
    }
    let found = super::process_dir("glazewm.exe")
        .map(|d| if d.join("cli").join("glazewm.exe").exists() { d.join("cli").join("glazewm.exe") } else { d.join("glazewm.exe") })
        .unwrap_or_else(|| PathBuf::from("glazewm.exe"));
    if found.is_absolute() {
        *cache = Some(found.clone());
    }
    found
}

/// What commands need from the last state: each (screen, index)'s workspace name, and
/// each window's container id.
#[derive(Default)]
struct Names {
    workspaces: HashMap<(String, usize), String>,
    containers: HashMap<isize, String>,
}

static NAMES: OnceLock<Mutex<Names>> = OnceLock::new();
fn names() -> &'static Mutex<Names> {
    NAMES.get_or_init(Default::default)
}

/// A workspace's windows, depth first through its splits: tiled ones in order, then
/// floating (and minimized or fullscreen) ones, also capturing whichever has focus in O(W).
fn windows_in(node: &Value, tiled: &mut Vec<(isize, String)>, floating: &mut Vec<(isize, String)>, focused: &mut Option<isize>) {
    for child in node["children"].as_array().into_iter().flatten() {
        match child["type"].as_str() {
            Some("window") => {
                let Some(h) = child["handle"].as_i64() else { continue };
                let h = h as isize;
                if child["hasFocus"].as_bool() == Some(true) {
                    *focused = Some(h);
                }
                let id = child["id"].as_str().unwrap_or_default().to_string();
                if child["state"]["type"].as_str() == Some("tiling") {
                    tiled.push((h, id));
                } else {
                    floating.push((h, id));
                }
            }
            Some("split") => windows_in(child, tiled, floating, focused),
            _ => {}
        }
    }
}

/// The snapshot from `query monitors`' `data.monitors`, and the names commands need.
fn parse(monitors: &[Value]) -> (Snapshot, Names) {
    let mut snapshot = Snapshot::default();
    let mut names = Names::default();
    // GlazeWM focuses by global workspace name. A "spare" with a name in use
    // on a different monitor would switch to that monitor instead.
    let mut reserved: Vec<u32> = monitors.iter().filter_map(|m| m["children"].as_array()).flatten()
        .filter(|w| w["type"] == "workspace").filter_map(|w| w["name"].as_str()?.parse().ok()).collect();
    for m in monitors {
        let device = m["deviceName"].as_str().unwrap_or_default().to_string();
        if m["hasFocus"].as_bool() == Some(true) || snapshot.focused_monitor.is_empty() {
            snapshot.focused_monitor = device.clone();
        }
        let mut snap = MonitorSnap { device: device.clone(), ..Default::default() };
        let workspaces: Vec<&Value> = m["children"].as_array().into_iter().flatten().filter(|c| c["type"].as_str() == Some("workspace")).collect();
        for (i, w) in workspaces.iter().enumerate() {
            let name = w["name"].as_str().unwrap_or_default().to_string();
            if w["isDisplayed"].as_bool() == Some(true) {
                snap.active = i;
            }
            let (mut tiled, mut floating) = (Vec::new(), Vec::new());
            let mut focused_here = None;
            windows_in(w, &mut tiled, &mut floating, &mut focused_here);
            for (h, id) in tiled.iter().chain(&floating) {
                names.containers.insert(*h, id.clone());
            }
            if let Some(h) = focused_here {
                snapshot.focused_window = Some(h);
            }
            let display = w["displayName"].as_str().filter(|s| !s.is_empty()).map(String::from);
            names.workspaces.insert((device.clone(), i), name.clone());
            snap.workspaces.push(WorkspaceSnap {
                index: i,
                name: display.or(Some(name)),
                kept: true,
                windows: tiled.into_iter().map(|(h, _)| (h, false)).chain(floating.into_iter().map(|(h, _)| (h, true))).collect(),
            });
        }
        // The spare row: the lowest unused number, if the names are numbers.
        let used: Vec<u32> = names.workspaces.iter().filter(|((d, _), _)| *d == device).filter_map(|(_, n)| n.parse().ok()).collect();
        if used.len() == snap.workspaces.len() {
            if let Some(n) = (1..=99u32).find(|n| !reserved.contains(n)) {
                reserved.push(n);
                let i = snap.workspaces.len();
                names.workspaces.insert((device.clone(), i), n.to_string());
                snap.workspaces.push(WorkspaceSnap { index: i, name: Some(n.to_string()), ..Default::default() });
            }
        }
        snapshot.monitors.push(snap);
    }
    (snapshot, names)
}

fn query() -> Result<(Snapshot, Names), String> {
    let out = super::cli(&exe(), &["query", "monitors"])?;
    parse_query(&out)
}

fn parse_query(out: &str) -> Result<(Snapshot, Names), String> {
    // CLI diagnostics may precede the JSON. Accept both compact and multiline replies.
    let start = out.find('{').ok_or("no GlazeWM response")?;
    let json = serde_json::Deserializer::from_str(&out[start..]).into_iter::<Value>().next()
        .ok_or("empty GlazeWM response")?.map_err(|e| e.to_string())?;
    if json["success"].as_bool() == Some(false) {
        return Err(json["error"].as_str().unwrap_or("query failed").to_string());
    }
    let monitors = json["data"]["monitors"].as_array().filter(|m| !m.is_empty()).ok_or("no GlazeWM monitors")?;
    Ok(parse(monitors))
}

fn refresh(generation: u64) -> bool {
    match query() {
        Ok((snapshot, n)) => {
            {
                let mut cache = names().lock().unwrap();
                if !super::current(generation) { return false; }
                *cache = n;
            }
            super::publish(generation, snapshot);
            true
        }
        Err(e) => {
            log::warn!("GlazeWM: {e}");
            false
        }
    }
}

pub fn run(generation: u64) {
    while super::current(generation) {
        if !refresh(generation) {
            super::unavailable(generation);
            std::thread::sleep(Duration::from_secs(3));
            continue;
        }
        let mut args = vec!["sub", "-e"];
        args.extend(EVENTS);
        let Ok(mut child) = Command::new(exe()).args(&args).creation_flags(0x0800_0000).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else {
            std::thread::sleep(Duration::from_secs(3));
            continue;
        };
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        // An action sends several events: refresh once they've settled.
        while super::current(generation) {
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(_) => {
                    while rx.recv_timeout(Duration::from_millis(40)).is_ok() {}
                    if !refresh(generation) { break; }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        if super::current(generation) {
            log::warn!("GlazeWM event stream ended");
            super::unavailable(generation);
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

// ---------- commands ----------

fn command(args: &[&str]) -> Result<(), String> {
    let mut all = vec!["command"];
    all.extend(args);
    let out = super::cli(&exe(), &all)?;
    match out.lines().find_map(|l| serde_json::from_str::<Value>(l).ok()) {
        Some(v) if v["success"].as_bool() == Some(false) => Err(v["error"].as_str().unwrap_or("command failed").to_string()),
        _ => Ok(()),
    }
}

fn workspace_name(device: &str, index: usize) -> Result<String, String> {
    let n = names().lock().unwrap();
    n.workspaces
        .get(&(device.to_string(), index))
        .cloned()
        .ok_or_else(|| format!("no workspace {}", index + 1))
}

pub fn focus_workspace(device: &str, index: usize) -> Result<(), String> {
    command(&["focus", "--workspace", &workspace_name(device, index)?])
}

/// Move a window by its container id, without focusing it: to the workspace, then step
/// it to the slot.
pub fn move_window(hwnd: isize, workspace: usize, slot: usize) -> Result<(), String> {
    let id = names().lock().unwrap().containers.get(&hwnd).cloned().ok_or("window isn't managed by GlazeWM")?;
    let (device, from) = super::snapshot().location_of(hwnd).ok_or("window isn't managed by GlazeWM")?;
    if workspace != from {
        let name = workspace_name(&device, workspace)?;
        command(&["--id", &id, "move", "--workspace", &name])?;
        let target = (device.clone(), workspace);
        if !super::wait_until(1500, |s| s.location_of(hwnd).as_ref() == Some(&target)) {
            return Err("GlazeWM didn't move the window".into());
        }
    }
    super::step_to_slot(hwnd, slot, |left| command(&["--id", &id, "move", "--direction", if left { "left" } else { "right" }]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a running GlazeWM"]
    fn live_glazewm() {
        let (s, _) = query().unwrap();
        assert!(s.monitors.iter().all(|m| !m.device.is_empty() && m.active < m.workspaces.len()));
    }

    #[test]
    fn spare_rows_never_select_the_other_screens_workspace() {
        let out = serde_json::json!({"data":{"monitors":[
            {"deviceName":"left","children":[{"type":"workspace","name":"1"}]},
            {"deviceName":"right","children":[{"type":"workspace","name":"2"}]}
        ]}});
        let (_, n) = parse_query(&format!("connected\n{out:#}")).unwrap();
        assert_eq!(n.workspaces[&("left".into(), 1)], "3");
        assert_eq!(n.workspaces[&("right".into(), 1)], "4");
        assert!(parse_query(r#"{"success":true,"data":{}}"#).is_err());
    }

    #[test]
    fn reads_monitors_workspaces_and_windows() {
        let json: Value = serde_json::json!([{
            "type": "monitor", "deviceName": "\\\\.\\DISPLAY1", "hasFocus": true,
            "children": [
                { "type": "workspace", "name": "1", "displayName": null, "isDisplayed": false, "children": [
                    { "type": "window", "id": "a", "handle": 11, "hasFocus": false, "state": { "type": "tiling" } }
                ]},
                { "type": "workspace", "name": "2", "displayName": "Web", "isDisplayed": true, "children": [
                    { "type": "split", "children": [
                        { "type": "window", "id": "b", "handle": 21, "hasFocus": false, "state": { "type": "tiling" } },
                        { "type": "window", "id": "c", "handle": 22, "hasFocus": true, "state": { "type": "tiling" } }
                    ]},
                    { "type": "window", "id": "d", "handle": 23, "hasFocus": false, "state": { "type": "floating", "centered": true } }
                ]}
            ]
        }]);
        let (s, names) = parse(json.as_array().unwrap());
        let m = &s.monitors[0];
        assert_eq!(m.device, r"\\.\DISPLAY1");
        assert_eq!(m.active, 1);
        assert_eq!(m.workspaces[1].name.as_deref(), Some("Web"));
        assert_eq!(m.workspaces[1].windows, vec![(21, false), (22, false), (23, true)]);
        assert_eq!(s.focused_window, Some(22));
        assert_eq!(names.containers[&23], "d");
        // The spare row: workspace "3".
        assert_eq!(m.workspaces.len(), 3);
        assert_eq!(names.workspaces[&(m.device.clone(), 2)], "3");
        assert!(!m.workspaces[2].kept);
    }
}
