//! LeopardWM bridge (Pond's NiriMsg.qml). Publishes `workspaces`.
//!
//! - Startup: `lwm query workspaces` (membership snapshot). Column order for workspaces
//!   that aren't on screen is seeded from LeopardWM's own `workspace-state.json`.
//! - Live: `lwm subscribe --events workspace,focused_window,layout,workspace_state`.
//!   `workspace_state` re-sends full membership snapshots on change; `layout_changed`
//!   gives column order for the visible workspace.
//! - Actions: `lwm workspace N`; focus-by-hwnd is done with Win32 (LeopardWM 0.3.3 has
//!   no focus-by-id; it follows foreground changes), see docs/port-log.md.

use super::win;
use crate::state;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::AppHandle;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const WORKSPACE_COUNT: usize = 9;

fn lwm() -> Command {
    let installed = PathBuf::from(r"C:\Program Files\LeopardWM\bin\lwm.exe");
    let mut cmd = Command::new(if installed.exists() { installed } else { PathBuf::from("lwm.exe") });
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

// ---------- published shape ----------

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct WindowView {
    pub hwnd: isize,
    pub title: String,
    pub app: String,
    pub icon_key: String,
    pub floating: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceView {
    pub index: usize,
    pub name: Option<String>,
    pub windows: Vec<WindowView>,
    /// Last focused window on this workspace (Pond keeps it in view in the carousel).
    pub active_window: Option<isize>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MonitorView {
    pub device: String,
    pub active: usize,
    pub workspaces: Vec<WorkspaceView>,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspacesState {
    pub available: bool,
    pub focused_monitor: String,
    pub focused_window: Option<isize>,
    pub monitors: Vec<MonitorView>,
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

struct Info {
    title: String,
    identity: win::AppIdentity,
}

#[derive(Default)]
struct Model {
    available: bool,
    focused_monitor: String,
    focused_window: Option<isize>,
    monitors: BTreeMap<String, Mon>,
    floating: HashSet<isize>,
    /// Column order hints per (monitor device, workspace index).
    order: HashMap<(String, usize), Vec<isize>>,
    last_focused: HashMap<(String, usize), isize>,
    info: HashMap<isize, Info>,
}

static MODEL: OnceLock<Mutex<Model>> = OnceLock::new();
fn model() -> &'static Mutex<Model> {
    MODEL.get_or_init(Default::default)
}

impl Model {
    fn device_for(&self, monitor_id: u64) -> Option<String> {
        self.monitors.iter().find(|(_, m)| m.id == monitor_id).map(|(d, _)| d.clone())
    }

    fn location_of(&self, hwnd: isize) -> Option<(String, usize)> {
        self.monitors.iter().find_map(|(d, m)| {
            m.workspaces.iter().find(|(_, w)| w.members.contains(&hwnd)).map(|(i, _)| (d.clone(), *i))
        })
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
                    monitors.entry(device).or_default().workspaces.entry(i).or_default().name =
                        r["name"].as_str().map(String::from);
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
        if let Some(f) = focused_monitor {
            self.focused_monitor = f.to_string();
        }
        self.available = true;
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
            Some("focused_window_changed") => {
                let h = e["hwnd"].as_i64().map(|h| h as isize);
                self.focused_window = h;
                if let Some(h) = h {
                    if let Some(loc) = self.location_of(h) {
                        self.last_focused.insert(loc, h);
                    }
                }
            }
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

    fn view(&mut self) -> WorkspacesState {
        // Resolve title/app/icon for windows we haven't seen; drop ones that are gone.
        let all: HashSet<isize> =
            self.monitors.values().flat_map(|m| m.workspaces.values().flat_map(|w| w.members.iter().copied())).collect();
        self.info.retain(|h, _| all.contains(h));
        for &h in &all {
            self.info.entry(h).or_insert_with(|| Info { title: win::title(h), identity: win::identity(h) });
        }
        if let Some(f) = self.focused_window {
            if let Some(info) = self.info.get_mut(&f) {
                info.title = win::title(f);
            }
        }

        let monitors = self
            .monitors
            .iter()
            .map(|(device, m)| MonitorView {
                device: device.clone(),
                active: m.active,
                workspaces: (0..WORKSPACE_COUNT)
                    .map(|i| {
                        let ws = m.workspaces.get(&i);
                        let members: &[isize] = ws.map(|w| w.members.as_slice()).unwrap_or(&[]);
                        let hint = self.order.get(&(device.clone(), i));
                        let mut ordered: Vec<isize> = hint
                            .map(|o| o.iter().copied().filter(|h| members.contains(h) && !self.floating.contains(h)).collect())
                            .unwrap_or_default();
                        for &h in members {
                            if !ordered.contains(&h) && !self.floating.contains(&h) {
                                ordered.push(h);
                            }
                        }
                        ordered.extend(members.iter().copied().filter(|h| self.floating.contains(h)));
                        let windows = ordered
                            .iter()
                            .filter_map(|h| {
                                self.info.get(h).map(|info| WindowView {
                                    hwnd: *h,
                                    title: info.title.clone(),
                                    app: info.identity.app.clone(),
                                    icon_key: info.identity.icon_key.clone(),
                                    floating: self.floating.contains(h),
                                })
                            })
                            .collect();
                        let active_window = self.last_focused.get(&(device.clone(), i)).copied().filter(|h| members.contains(h));
                        WorkspaceView { index: i, name: ws.and_then(|w| w.name.clone()), windows, active_window }
                    })
                    .collect(),
            })
            .collect();
        WorkspacesState {
            available: self.available,
            focused_monitor: self.focused_monitor.clone(),
            focused_window: self.focused_window,
            monitors,
        }
    }
}

fn publish(app: &AppHandle) {
    let view = model().lock().unwrap().view();
    state::publish(app, "workspaces", &view);
}

fn initial_snapshot() -> Result<(), String> {
    let out = lwm().args(["query", "workspaces"]).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let lines: Vec<Value> =
        String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let focused = lines.iter().find_map(|l| l["focused_monitor_device_name"].as_str().map(String::from));
    let records: Vec<Value> = lines.iter().flat_map(|l| l["records"].as_array().cloned().unwrap_or_default()).collect();
    let mut m = model().lock().unwrap();
    m.apply_snapshot(&records, focused.as_deref());
    m.seed_order();
    Ok(())
}

pub fn init(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || loop {
        if let Err(e) = initial_snapshot() {
            log::warn!("LeopardWM not reachable ({e}); retrying");
            model().lock().unwrap().available = false;
            publish(&app);
            std::thread::sleep(Duration::from_secs(3));
            continue;
        }
        publish(&app);
        run_stream(&app);
        model().lock().unwrap().available = false;
        publish(&app);
        std::thread::sleep(Duration::from_secs(2));
    });
}

fn run_stream(app: &AppHandle) {
    let child = lwm()
        .args(["subscribe", "--events", "workspace,focused_window,layout,workspace_state"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return };
    let stdout = child.stdout.take().unwrap();
    let mut snapshot: Option<(Option<String>, Vec<Value>)> = None;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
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
        publish(app);
    }
    let _ = child.kill();
    let _ = child.wait();
    log::warn!("LeopardWM event stream ended");
}

/// A managed window of the app with this AppUserModelID (or, for shortcut-based Win32
/// apps, this executable), preferring one that was focused last on its workspace.
pub fn find_app_window(aumid: &str, exe: Option<&str>) -> Option<isize> {
    let m = model().lock().unwrap();
    let aumid_key = format!("aumid:{aumid}").to_lowercase();
    let exe = exe.map(str::to_lowercase);
    let hits: Vec<isize> = m
        .info
        .iter()
        .filter(|(h, i)| {
            win::is_window(**h)
                && (i.identity.icon_key.to_lowercase() == aumid_key
                    || exe.as_deref().is_some_and(|e| i.identity.exe.to_lowercase() == e))
        })
        .map(|(h, _)| *h)
        .collect();
    hits.iter()
        .copied()
        .find(|h| m.focused_window == Some(*h) || m.last_focused.values().any(|l| l == h))
        .or_else(|| hits.first().copied())
}

// ---------- commands ----------

#[tauri::command]
pub fn wm_focus_workspace(index: usize) -> Result<(), String> {
    let out = lwm().args(["workspace", &(index + 1).to_string()]).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).into_owned()) }
}

#[tauri::command]
pub async fn wm_focus_window(hwnd: isize) -> Result<bool, String> {
    if !win::is_window(hwnd) {
        return Ok(false);
    }
    let switch_to = {
        let m = model().lock().unwrap();
        m.location_of(hwnd).filter(|(d, i)| m.monitors.get(d).map(|mon| mon.active != *i).unwrap_or(false))
    };
    if let Some((_, index)) = switch_to {
        wm_focus_workspace(index)?;
        tokio_sleep(60).await;
    }
    Ok(win::foreground(hwnd))
}

fn lwm_run(args: &[&str]) -> Result<(), String> {
    let out = lwm().args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// Poll the model (fed by the subscribe stream) until `ok` holds or `ms` passes.
async fn wait_until(ms: u64, ok: impl Fn(&Model) -> bool) -> bool {
    for _ in 0..ms / 30 {
        if ok(&model().lock().unwrap()) {
            return true;
        }
        tokio_sleep(30).await;
    }
    ok(&model().lock().unwrap())
}

impl Model {
    /// Position of a tiled window in its workspace's column order, and how many tiled
    /// windows that workspace has (the minimap's slots).
    fn slot_of(&self, hwnd: isize) -> Option<(usize, usize)> {
        let (device, i) = self.location_of(hwnd)?;
        let members = &self.monitors.get(&device)?.workspaces.get(&i)?.members;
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
        Some((ordered.iter().position(|h| *h == hwnd)?, ordered.len()))
    }
}

/// Minimap drag-and-drop (Pond's DragSession + NiriMsg.moveWindow). LeopardWM 0.3.3 can
/// only move the *focused* window, so: focus it, `move-to-workspace`, step its column
/// to `slot` with `move left/right`, then give focus back to whatever had it (Pond
/// moves without focusing). Workspaces are 0-based here.
#[tauri::command]
pub async fn wm_move_window(hwnd: isize, workspace: usize, slot: usize) -> Result<(), String> {
    if workspace >= WORKSPACE_COUNT {
        return Err("no such workspace".into());
    }
    let (device, from, previous_focus, previous_active, floating) = {
        let m = model().lock().unwrap();
        let (device, from) = m.location_of(hwnd).ok_or("window isn't managed by LeopardWM")?;
        let active = m.monitors.get(&device).map(|mon| mon.active).unwrap_or(from);
        (device, from, m.focused_window, active, m.floating.contains(&hwnd))
    };
    log::info!("minimap: move window to workspace {} slot {slot}", workspace + 1);

    if !wm_focus_window(hwnd).await? {
        return Err("couldn't focus the window".into());
    }
    wait_until(800, |m| m.focused_window == Some(hwnd)).await;

    if workspace != from {
        lwm_run(&["move-to-workspace", &(workspace + 1).to_string()])?;
        let target = (device.clone(), workspace);
        if !wait_until(1500, |m| m.location_of(hwnd).as_ref() == Some(&target)).await {
            return Err("LeopardWM didn't move the window".into());
        }
        // Follow it there so it can be positioned.
        wm_focus_window(hwnd).await?;
        wait_until(800, |m| m.focused_window == Some(hwnd)).await;
    }

    if !floating {
        // Column order for the now-visible workspace arrives with layout_changed.
        wait_until(600, |m| m.order.get(&(device.clone(), workspace)).is_some_and(|o| o.contains(&hwnd))).await;
        let position = model().lock().unwrap().slot_of(hwnd);
        if let Some((index, count)) = position {
            let target = slot.min(count.saturating_sub(1));
            let (step, times) = if target < index { ("left", index - target) } else { ("right", target - index) };
            for _ in 0..times {
                lwm_run(&["move", step])?;
                tokio_sleep(40).await;
            }
        }
    }

    // Give focus back: to the window that had it, or (if that was the dragged one) to
    // the workspace you were looking at.
    tokio_sleep(80).await;
    match previous_focus.filter(|f| *f != hwnd && win::is_window(*f)) {
        Some(f) => {
            wm_focus_window(f).await?;
        }
        None if previous_active != workspace => wm_focus_workspace(previous_active)?,
        None => {}
    }
    Ok(())
}

async fn tokio_sleep(ms: u64) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(Duration::from_millis(ms))).await;
}
