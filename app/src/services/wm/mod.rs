//! Window managers. Vijver's minimap, peek and window focus work through an adapter per
//! window manager: LeopardWM, GlazeWM, komorebi, or Windows' own virtual desktops when
//! none of those runs. `window_manager` in config.toml picks one ("auto" by default:
//! whichever of the three is running, else Windows desktops).
//!
//! An adapter runs on a thread of its own and hands over [`Snapshot`]s: per screen, the
//! workspaces with their windows in order. This module adds what every adapter shares
//! (each window's title and app, the window focused last per workspace) and publishes
//! `workspaces` for the cards. Commands go to the active adapter; what it can't do its
//! [`Caps`] say, and the cards leave out (Windows can't move another app's window to a
//! desktop, so the minimap has no drag there).

pub mod actions;
mod follow;
mod history;
pub use history::{has_previous, previous_workspace};
pub mod glaze;
pub mod komorebi;
pub mod leopard;
pub mod windows;

use super::win;
use crate::hub;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

// ---------- published shape ----------

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WindowView {
    pub hwnd: isize,
    pub title: String,
    pub app: String,
    pub icon_key: String,
    pub floating: bool,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceView {
    pub index: usize,
    pub name: Option<String>,
    pub windows: Vec<WindowView>,
    /// Last focused window on this workspace (Pond keeps it in view in the carousel).
    pub active_window: Option<isize>,
    /// It exists while empty (a Windows desktop, a komorebi workspace), so the minimap
    /// lists it; LeopardWM's nine fixed workspaces show only when in use.
    pub kept: bool,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MonitorView {
    pub device: String,
    pub active: usize,
    pub workspaces: Vec<WorkspaceView>,
}

#[derive(Serialize, Clone, Default, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WorkspacesState {
    pub available: bool,
    /// The adapter in use (`Kind::id`) and its name, for the cards and Settings.
    pub manager: String,
    pub manager_name: String,
    /// The minimap can drag windows between workspaces and slots.
    pub can_move: bool,
    pub focused_monitor: String,
    pub focused_window: Option<isize>,
    pub monitors: Vec<MonitorView>,
}

// ---------- adapters ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Leopard,
    Glaze,
    Komorebi,
    Windows,
}

/// What an adapter can do beyond showing workspaces and focusing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Caps {
    /// Move a window to another workspace and slot (the minimap's drag).
    pub moves: bool,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Leopard, Kind::Glaze, Kind::Komorebi, Kind::Windows];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Leopard => "leopardwm",
            Kind::Glaze => "glazewm",
            Kind::Komorebi => "komorebi",
            Kind::Windows => "windows",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Leopard => "LeopardWM",
            Kind::Glaze => "GlazeWM",
            Kind::Komorebi => "komorebi",
            Kind::Windows => "Windows desktops",
        }
    }

    pub fn from_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }

    /// The process that tells it's running (auto-detection).
    const fn process(self) -> Option<&'static str> {
        match self {
            Kind::Leopard => Some("leopardwm.exe"),
            Kind::Glaze => Some("glazewm.exe"),
            Kind::Komorebi => Some("komorebi.exe"),
            Kind::Windows => None,
        }
    }

    pub fn caps(self) -> Caps {
        Caps { moves: self != Kind::Windows }
    }

    fn run(self, generation: u64) {
        match self {
            Kind::Leopard => leopard::run(generation),
            Kind::Glaze => glaze::run(generation),
            Kind::Komorebi => komorebi::run(generation),
            Kind::Windows => windows::run(generation),
        }
    }
}

/// The adapter `window_manager` asks for: a named one, or with "auto" the first of the
/// tiling WMs whose process runs, else Windows desktops.
#[cfg(test)]
fn wanted(setting: &str, running: &HashSet<String>) -> Kind {
    if let Some(k) = Kind::from_id(setting) {
        return k;
    }
    Kind::ALL
        .into_iter()
        .find(|k| k.process().is_some_and(|p| running.contains(p)))
        .unwrap_or(Kind::Windows)
}

/// Resolve the wanted adapter without snapshotting all processes unless `setting == "auto"`,
/// and without allocating per-process Strings when auto-detecting.
fn resolve_wanted(setting: &str) -> Kind {
    if let Some(k) = Kind::from_id(setting) {
        return k;
    }
    let mut kinds = [Kind::Windows; Kind::ALL.len()];
    let mut procs = [""; Kind::ALL.len()];
    let mut n = 0;
    for k in Kind::ALL {
        if let Some(p) = k.process() {
            kinds[n] = k;
            procs[n] = p;
            n += 1;
        }
    }
    super::procs::first_running(&procs[..n]).map(|i| kinds[i]).unwrap_or(Kind::Windows)
}

/// The folder of a running process's exe (a WM's CLI sits next to it).
pub(crate) fn process_dir(exe: &str) -> Option<std::path::PathBuf> {
    let pid = super::procs::table().into_iter().find(|(_, (_, e))| e.eq_ignore_ascii_case(exe)).map(|(pid, _)| pid)?;
    let path = win::process_path(pid)?;
    std::path::Path::new(&path).parent().map(|p| p.to_path_buf())
}

// ---------- the shared model ----------

/// What an adapter reports: per screen (its `\\.\DISPLAYn` device name), the workspaces
/// in the WM's order, each with its windows in tiling order (floating ones flagged).
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Snapshot {
    pub focused_monitor: String,
    pub focused_window: Option<isize>,
    pub monitors: Vec<MonitorSnap>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct MonitorSnap {
    pub device: String,
    pub active: usize,
    pub workspaces: Vec<WorkspaceSnap>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct WorkspaceSnap {
    pub index: usize,
    pub name: Option<String>,
    pub kept: bool,
    /// (hwnd, floating), tiled ones first in their order.
    pub windows: Vec<(isize, bool)>,
}

/// All live adapters must agree with the connected Windows display names,
/// including after a reconnect. Never switch desktops to exercise this.
#[cfg(test)]
fn assert_live_snapshot(snapshot: &Snapshot) {
    let screens = windows::monitors();
    let mut seen = HashSet::new();
    assert!(!snapshot.monitors.is_empty());
    for screen in &snapshot.monitors {
        assert!(screens.contains(&screen.device), "Disconnected monitor {}", screen.device);
        assert!(seen.insert(screen.device.to_ascii_lowercase()), "Duplicate monitor {}", screen.device);
        assert!(screen.active < screen.workspaces.len());
        assert_eq!(snapshot.active_on(&screen.device), Some(screen.active));
    }
    assert!(snapshot.active_on(&snapshot.focused_monitor).is_some());
}

impl Snapshot {
    /// Where a window is: its screen and workspace.
    pub fn location_of(&self, hwnd: isize) -> Option<(String, usize)> {
        self.monitors.iter().find_map(|m| {
            m.workspaces.iter().find(|w| w.windows.iter().any(|(h, _)| *h == hwnd)).map(|w| (m.device.clone(), w.index))
        })
    }

    pub fn active_on(&self, device: &str) -> Option<usize> {
        self.monitors.iter().find(|m| m.device == device).map(|m| m.active)
    }
}

struct Info {
    title: String,
    identity: win::AppIdentity,
}

#[derive(Default)]
struct Shared {
    kind: Option<Kind>,
    available: bool,
    snapshot: Snapshot,
    previous: HashMap<String, usize>,
    last_focused: HashMap<(String, usize), isize>,
    info: HashMap<isize, Info>,
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
fn shared() -> &'static Mutex<Shared> {
    SHARED.get_or_init(Default::default)
}

/// Bumps when the adapter changes; an adapter whose generation is past stops.
static GENERATION: AtomicU64 = AtomicU64::new(0);

pub fn current(generation: u64) -> bool {
    GENERATION.load(Ordering::SeqCst) == generation
}

/// The adapter in use.
pub fn kind() -> Option<Kind> {
    shared().lock().unwrap().kind
}

pub fn caps() -> Caps {
    kind().map(Kind::caps).unwrap_or(Caps { moves: false })
}

/// The latest snapshot (adapters use it for their commands).
pub fn snapshot() -> Snapshot {
    shared().lock().unwrap().snapshot.clone()
}

/// An adapter's new state. Ignored from an adapter that's no longer in use.
pub fn publish(generation: u64, snapshot: Snapshot) {
    // Serialize the generation check, state change and publication with switching.
    let mut s = shared().lock().unwrap();
    if !current(generation) { return; }
    let view = {
        if s.available && s.snapshot == snapshot && snapshot.focused_window.is_none_or(|f| s.info.get(&f).is_some_and(|i| i.title == win::title(f))) {
            return;
        }
        s.available = true;
        if let Some(f) = snapshot.focused_window {
            if let Some(loc) = snapshot.location_of(f) {
                s.last_focused.insert(loc, f);
            }
        }
        s.remember_previous(&snapshot);
        s.snapshot = snapshot.clone();
        s.view()
    };
    hub::publish("workspaces", &view);
    follow::follow(&snapshot);
}

/// The adapter can't reach its WM (not running, or gone).
pub fn unavailable(generation: u64) {
    let mut s = shared().lock().unwrap();
    if !current(generation) {
        return;
    }
    let view = {
        if !s.available && s.snapshot.monitors.is_empty() && hub::with::<WorkspacesState, _>("workspaces", |w| w.is_some_and(|w| !w.available && w.manager == s.kind.unwrap_or(Kind::Windows).id())) {
            return;
        }
        s.available = false;
        s.previous.clear();
        s.last_focused.clear();
        follow::reset();
        s.snapshot = Snapshot::default();
        s.view()
    };
    hub::publish("workspaces", &view);
}

impl Shared {
    fn view(&mut self) -> WorkspacesState {
        let all: HashSet<isize> = self.snapshot.monitors.iter().flat_map(|m| m.workspaces.iter().flat_map(|w| w.windows.iter().map(|(h, _)| *h))).collect();
        self.info.retain(|h, _| all.contains(h));
        for &h in &all {
            let info = self.info.entry(h).or_insert_with(|| Info { title: win::title(h), identity: win::identity(h) });
            // Its process couldn't be read when it appeared (it was still starting): again.
            if info.identity.exe.is_empty() {
                info.identity = win::identity(h);
            }
        }
        if let Some(f) = self.snapshot.focused_window {
            if let Some(info) = self.info.get_mut(&f) {
                info.title = win::title(f);
            }
        }
        let kind = self.kind.unwrap_or(Kind::Windows);
        let monitors = self
            .snapshot
            .monitors
            .iter()
            .map(|m| MonitorView {
                device: m.device.clone(),
                active: m.active,
                workspaces: m
                    .workspaces
                    .iter()
                    .map(|w| WorkspaceView {
                        index: w.index,
                        name: w.name.clone(),
                        kept: w.kept,
                        windows: w
                            .windows
                            .iter()
                            .filter_map(|(h, floating)| {
                                self.info.get(h).map(|info| WindowView {
                                    hwnd: *h,
                                    title: info.title.clone(),
                                    app: info.identity.app.clone(),
                                    icon_key: info.identity.icon_key.clone(),
                                    floating: *floating,
                                })
                            })
                            .collect(),
                        active_window: self.last_focused.get(&(m.device.clone(), w.index)).copied().filter(|h| w.windows.iter().any(|(x, _)| x == h)),
                    })
                    .collect(),
            })
            .collect();
        WorkspacesState {
            available: self.available,
            manager: kind.id().into(),
            manager_name: kind.name().into(),
            can_move: kind.caps().moves,
            focused_monitor: self.snapshot.focused_monitor.clone(),
            focused_window: self.snapshot.focused_window,
            monitors,
        }
    }
}

fn switch_to(want: Kind) -> u64 {
    let mut s = shared().lock().unwrap();
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    *s = Shared { kind: Some(want), ..Default::default() };
    follow::reset();
    hub::publish("workspaces", &s.view());
    generation
}

/// Starts the adapter `window_manager` asks for, and switches when that setting changes
/// or (on "auto") when a tiling WM starts or stops.
pub fn init() {
    std::thread::spawn(move || {
        let mut active: Option<Kind> = None;
        loop {
            let setting = crate::config::with(|c| c.window_manager.clone());
            let want = resolve_wanted(&setting);
            if active != Some(want) {
                let generation = switch_to(want);
                log::info!("window manager: {}", want.name());
                std::thread::spawn(move || want.run(generation));
                active = Some(want);
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

// ---------- commands (any adapter) ----------

/// Switch `device`'s screen to workspace `index` (an index past the last one starts a
/// new workspace where the WM can).
pub fn focus_workspace(device: &str, index: usize) -> Result<(), String> {
    match kind() {
        Some(Kind::Leopard) => leopard::focus_workspace(device, index),
        Some(Kind::Glaze) => glaze::focus_workspace(device, index),
        Some(Kind::Komorebi) => komorebi::focus_workspace(device, index),
        Some(Kind::Windows) => windows::focus_workspace(index),
        None => Err("no window manager".into()),
    }
}

/// Bring a window to the front, switching to its workspace first when it's on one that
/// isn't shown (a tiling WM hides those windows).
pub fn focus_window(hwnd: isize) -> Result<bool, String> {
    if !win::is_window(hwnd) {
        return Ok(false);
    }
    let switch_to = {
        let s = shared().lock().unwrap();
        s.snapshot.location_of(hwnd).filter(|(d, i)| s.snapshot.active_on(d).is_some_and(|a| a != *i))
    };
    // Windows switches desktops itself when a window on another one comes to the front.
    if let (Some((device, index)), false) = (switch_to, kind() == Some(Kind::Windows)) {
        focus_workspace(&device, index)?;
        sleep(60);
    }
    Ok(win::foreground(hwnd))
}

/// The minimap's drag: move a window to workspace `workspace` on its screen, at tiled
/// position `slot`.
pub fn move_window(hwnd: isize, workspace: usize, slot: usize) -> Result<(), String> {
    match kind() {
        Some(Kind::Leopard) => leopard::move_window(hwnd, workspace, slot),
        Some(Kind::Glaze) => glaze::move_window(hwnd, workspace, slot),
        Some(Kind::Komorebi) => komorebi::move_window(hwnd, workspace, slot),
        _ => Err(format!("{} can't move windows", kind().map_or("No window manager", Kind::name))),
    }
}

/// A managed window of the app with this AppUserModelID (or, for shortcut-based Win32
/// apps, this executable), preferring one that was focused last on its workspace.
pub fn find_app_window(aumid: &str, exe: Option<&str>) -> Option<isize> {
    let s = shared().lock().unwrap();
    let aumid_key = format!("aumid:{aumid}").to_lowercase();
    let exe = exe.map(str::to_lowercase);
    let hits: Vec<isize> = s
        .info
        .iter()
        .filter(|(h, i)| {
            win::is_window(**h)
                && (i.identity.icon_key.to_lowercase() == aumid_key || exe.as_deref().is_some_and(|e| i.identity.exe.to_lowercase() == e))
        })
        .map(|(h, _)| *h)
        .collect();
    hits.iter()
        .copied()
        .find(|h| s.snapshot.focused_window == Some(*h) || s.last_focused.values().any(|l| l == h))
        .or_else(|| hits.first().copied())
}

/// The tiled windows' order on a workspace: (position of `hwnd`, how many).
pub(crate) fn slot_of(snapshot: &Snapshot, hwnd: isize) -> Option<(usize, usize)> {
    let (device, index) = snapshot.location_of(hwnd)?;
    let ws = snapshot.monitors.iter().find(|m| m.device == device)?.workspaces.iter().find(|w| w.index == index)?;
    let tiled: Vec<isize> = ws.windows.iter().filter(|(_, f)| !f).map(|(h, _)| *h).collect();
    Some((tiled.iter().position(|h| *h == hwnd)?, tiled.len()))
}

/// Poll the shared snapshot until `ok` holds or `ms` passes.
pub(crate) fn wait_until(ms: u64, ok: impl Fn(&Snapshot) -> bool) -> bool {
    for _ in 0..ms / 30 {
        if ok(&shared().lock().unwrap().snapshot) {
            return true;
        }
        sleep(30);
    }
    ok(&shared().lock().unwrap().snapshot)
}

/// Step a window to `slot` among its workspace's tiled windows with `step(left)`, the
/// WM's "move left/right" for the focused window.
pub(crate) fn step_to_slot(hwnd: isize, slot: usize, step: impl Fn(bool) -> Result<(), String>) -> Result<(), String> {
    if let Some((index, count)) = slot_of(&snapshot(), hwnd) {
        let target = slot.min(count.saturating_sub(1));
        let (left, times) = if target < index { (true, index - target) } else { (false, target - index) };
        for _ in 0..times {
            step(left)?;
            sleep(40);
        }
    }
    Ok(())
}

pub(crate) fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Run a CLI (a WM's), no console window; its stdout, or stderr as the error.
pub(crate) fn cli(exe: &std::path::Path, args: &[&str]) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new(exe).args(args).creation_flags(0x0800_0000).output().map_err(|e| format!("{}: {e}", exe.display()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { String::from_utf8_lossy(&out.stdout).trim().to_string() } else { err })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnect_and_switch_ignore_late_frames_and_disconnects() {
        let frame = |device: &str| Snapshot {
            focused_monitor: device.into(),
            monitors: vec![MonitorSnap { device: device.into(), ..Default::default() }],
            ..Default::default()
        };
        let first = switch_to(Kind::Glaze);
        publish(first, frame("left"));
        unavailable(first);
        assert!(snapshot().monitors.is_empty());
        publish(first, frame("right"));
        assert_eq!(snapshot(), frame("right"));
        let next = switch_to(Kind::Komorebi);
        assert!(snapshot().monitors.is_empty());
        publish(next, frame("main"));
        publish(first, frame("left"));
        unavailable(first);
        let view = hub::get::<WorkspacesState>("workspaces").unwrap();
        assert!(view.available && view.manager == "komorebi" && view.focused_monitor == "main");
        unavailable(next);
    }

    #[test]
    fn picks_the_named_or_the_running_manager() {
        let running = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<HashSet<_>>();
        assert_eq!(wanted("glazewm", &running(&[])), Kind::Glaze);
        assert_eq!(wanted("auto", &running(&["komorebi.exe"])), Kind::Komorebi);
        assert_eq!(wanted("auto", &running(&["leopardwm.exe", "komorebi.exe"])), Kind::Leopard);
        assert_eq!(wanted("auto", &running(&["explorer.exe"])), Kind::Windows);
        assert_eq!(wanted("nonsense", &running(&[])), Kind::Windows);
    }

    #[test]
    fn finds_a_windows_slot() {
        let snapshot = Snapshot {
            monitors: vec![MonitorSnap {
                device: "D".into(),
                active: 0,
                workspaces: vec![WorkspaceSnap { index: 0, windows: vec![(1, false), (2, false), (3, true), (4, false)], ..Default::default() }],
            }],
            ..Default::default()
        };
        assert_eq!(slot_of(&snapshot, 4), Some((2, 3)));
        assert_eq!(slot_of(&snapshot, 3), None);
        assert_eq!(snapshot.location_of(2), Some(("D".into(), 0)));
    }
}
