//! Preferences keyed by NSH's persistent monitor interface ID, never by enumeration order.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    #[default]
    Left,
    Right,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Monitor {
    pub edge: Option<Edge>,
    pub visible: Option<bool>,
    pub theme: Option<String>,
    pub width: Option<u16>,
    pub expanded: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub edge: Edge,
    pub monitors: BTreeMap<String, Monitor>,
    pub setups: BTreeMap<String, Setup>,
    #[serde(skip)]
    pub active: Option<String>,
}

/// A named, editable sidebar layout for one exact set of connected monitors.
/// Keep the base preferences intact when activating a layout.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub name: String,
    pub enabled: bool,
    pub monitors: BTreeMap<String, Monitor>,
    pub pins: BTreeMap<String, String>,
}

pub fn topology(ids: impl IntoIterator<Item = u64>) -> String {
    let mut keys: Vec<_> = ids.into_iter().map(key).collect();
    keys.sort();
    keys.dedup();
    keys.join("-")
}

impl Setup {
    fn capture(name: String, screens: &[(u64, bool, String)], cfg: &crate::config::Config) -> Self {
        let mut setup = Self { name, enabled: true, ..Default::default() };
        for (id, primary, device) in screens {
            let mut monitor = cfg.displays.monitor(*id);
            monitor.edge = Some(monitor.edge.unwrap_or(cfg.displays.edge));
            monitor.visible = Some(cfg.displays.visible(*id, *primary, cfg.sidebar.screens == "primary"));
            monitor.expanded = Some(monitor.expanded.unwrap_or(cfg.sidebar.expanded));
            setup.monitors.insert(key(*id), monitor);
            if let Some(profile) = cfg.sidebar.pinned(device) {
                setup.pins.insert(key(*id), profile.clone());
            }
        }
        setup
    }
}

pub fn activate(mut cfg: crate::config::Config, connected: &str) -> crate::config::Config {
    if let Some(setup) = cfg.displays.setups.get(connected).filter(|s| s.enabled) {
        cfg.displays.active = Some(connected.into());
        cfg.displays.monitors = setup.monitors.clone();
        cfg.sidebar.monitor_profiles = setup.pins.clone();
    }
    cfg
}

pub fn write_setup(doc: &mut toml_edit::DocumentMut, id: &str, setup: &Setup) -> Result<(), String> {
    let text = toml::to_string(setup).map_err(|e| e.to_string())?;
    let table = text.parse::<toml_edit::DocumentMut>().map_err(|e| e.to_string())?.into_table();
    crate::config::put(doc, &format!("displays.setups.{id}"), toml_edit::Item::Table(table))
}

pub fn save_setup(name: String, screens: Vec<(u64, bool, String)>) -> Result<(), String> {
    let id = topology(screens.iter().map(|s| s.0));
    crate::config::edit(move |doc| {
        let cfg: crate::config::Config = toml::from_str(&doc.to_string()).map_err(|e| e.to_string())?;
        if id.is_empty() || cfg.displays.setups.contains_key(&id) { return Err("This layout already exists".into()); }
        write_setup(doc, &id, &Setup::capture(name, &screens, &cfg))
    })
}

/// Keep links valid when a sidebar profile is renamed or deleted.
pub fn relink(pins: &mut BTreeMap<String, String>, before: &[String], after: &[String]) {
    let replacement = after.iter().find(|p| !before.contains(p));
    pins.retain(|_, name| {
        if after.contains(name) { return true; }
        if let Some(next) = replacement { *name = next.clone(); return true; }
        false
    });
}

impl Monitor {
    pub fn width(&self) -> f32 { self.width.unwrap_or(crate::ui::CARD_EXPANDED as u16) as f32 }
}

pub fn key(id: u64) -> String { format!("{id:016x}") }

impl Preferences {
    /// Include inactive setups for diagnostics and settings transfers.
    pub fn all_monitors(&self) -> impl Iterator<Item = (String, &Monitor)> {
        self.monitors.iter().map(|(id, m)| (format!("displays.monitors.{id}"), m))
            .chain(self.setups.iter().flat_map(|(set, setup)| setup.monitors.iter()
                .map(move |(id, m)| (format!("displays.setups.{set}.monitors.{id}"), m))))
    }

    pub fn monitor(&self, id: u64) -> Monitor {
        self.monitors.get(&key(id)).cloned().unwrap_or_default()
    }

    pub fn right(&self, id: u64) -> bool {
        self.monitor(id).edge.unwrap_or(self.edge) == Edge::Right
    }

    pub fn visible(&self, id: u64, primary: bool, primary_only: bool) -> bool {
        self.monitor(id).visible.unwrap_or(primary || !primary_only)
    }
}

/// Windows may disconnect the last visible sidebar. Always leave a way into Settings.
pub fn visible_ids(screens: &[(u64, bool)], config: &crate::config::Config) -> Vec<u64> {
    let mut ids: Vec<_> = screens.iter().filter(|&&(id, primary)|
        config.displays.visible(id, primary, config.sidebar.screens == "primary")
    ).map(|s| s.0).collect();
    if ids.is_empty() {
        if let Some(s) = screens.iter().find(|s| s.1).or(screens.first()) { ids.push(s.0); }
    }
    ids
}

pub fn beside(right: bool, x: f32, strip: f32, width: f32, gap: f32) -> f32 {
    if right { x - gap - width } else { x + strip + gap }
}

/// Re-enumerate on the worker making a hardware call. A cached HMONITOR can be
/// reused by Windows for an entirely different screen after undocking.
pub fn native(id: u64) -> Option<(windows::Win32::Graphics::Gdi::HMONITOR, String)> {
    use windows::Win32::{Foundation::{LPARAM, RECT}, Graphics::Gdi::*, UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME};
    use windows::core::{BOOL, PCWSTR};
    struct Search { id: u64, result: Option<(HMONITOR, String)> }
    unsafe extern "system" fn visit(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: EnumDisplayMonitors is synchronous. The buffers are local
        // and their lengths are passed through the Win32 size fields.
        unsafe {
            let search = &mut *(data.0 as *mut Search);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if !GetMonitorInfoW(h, &mut info.monitorInfo).as_bool() { return BOOL(1); }
            let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            // Same identity and fallback as NSH's Windows screen enumeration.
            let name: &[u16] = if EnumDisplayDevicesW(PCWSTR(info.szDevice.as_ptr()), 0, &mut device, EDD_GET_DEVICE_INTERFACE_NAME).as_bool()
                && device.DeviceID[0] != 0 { &device.DeviceID } else { &info.szDevice };
            let path = String::from_utf16_lossy(name.split(|c| *c == 0).next().unwrap_or_default());
            if nsh_core::desktop::DisplayId::from_name(path.as_bytes()).0 == search.id {
                search.result = Some((h, path));
                return BOOL(0);
            }
            BOOL(1)
        }
    }
    let mut search = Search { id, result: None };
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(visit), LPARAM(&mut search as *mut Search as isize)); }
    search.result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn docking_selects_exact_sets_without_mutating_the_base() {
        let mut base = crate::config::Config::default();
        let laptop = topology([7]);
        let dock = topology([8, 7]);
        assert_eq!(dock, topology([7, 8, 7]));
        let mut single = Setup::capture("Travel".into(), &[(7,true,key(7))], &base);
        single.monitors.get_mut(&key(7)).unwrap().expanded = Some(false);
        let mut desktop = Setup::capture("Desk".into(), &[(8,false,key(8)),(7,true,key(7))], &base);
        desktop.monitors.get_mut(&key(7)).unwrap().edge = Some(Edge::Right);
        desktop.pins.insert(key(8), "Default".into());
        let mut doc = toml_edit::DocumentMut::new();
        write_setup(&mut doc, &dock, &desktop).unwrap();
        write_setup(&mut doc, &laptop, &single).unwrap();
        base = crate::config::validate(&doc.to_string()).unwrap();
        let active = activate(base.clone(), &dock);
        assert!(active.displays.right(7));
        assert_eq!(active.sidebar.pinned(&key(8)).unwrap(), "Default");
        assert_eq!(activate(base.clone(), &laptop).displays.monitor(7).expanded, Some(false));
        assert_eq!(activate(base.clone(), &topology([7,8,9])), base);
        base.displays.setups.get_mut(&dock).unwrap().enabled = false;
        assert_eq!(activate(base.clone(), &dock), base);
        relink(&mut desktop.pins, &["Default".into()], &["Focus".into()]);
        assert_eq!(desktop.pins[&key(8)], "Focus");
        relink(&mut desktop.pins, &["Focus".into()], &[]);
        assert!(desktop.pins.is_empty());
    }

    #[test]
    fn overrides_follow_ids_and_disconnection_cannot_hide_every_bar() {
        let mut c = crate::config::Config::default();
        assert!(!c.displays.right(7));
        c.displays = toml::from_str("edge='right'\n[monitors.0000000000000007]\nedge='left'\nvisible=false").unwrap();
        assert!(!c.displays.right(7));
        assert!(c.displays.right(8));
        assert_eq!(visible_ids(&[(8,false),(7,true)], &c), [8]);
        assert_eq!(visible_ids(&[(7,true)], &c), [7]);
        c.sidebar.screens = "primary".into();
        assert_eq!(visible_ids(&[(8,false),(7,true)], &c), [7]);
    }

    #[test]
    fn independent_appearance_round_trips_and_rejects_bad_values() {
        let c = crate::config::validate("[displays.monitors.0000000000000001]\nwidth=196\ntheme='dark'\nexpanded=false").unwrap();
        let p: Preferences = toml::from_str(&toml::to_string(&c.displays).unwrap()).unwrap();
        assert_eq!(p.monitor(1).width(), 196.);
        assert_eq!(p.monitor(1).expanded, Some(false));
        assert_eq!(p.monitor(2).width(), crate::ui::CARD_EXPANDED);
        assert!(p.monitor(2).theme.is_none());
        for invalid in ["theme='../x'", "width=0", "width=300"] {
            assert!(crate::config::validate(&format!("[displays.monitors.0000000000000001]\n{invalid}")).is_err());
        }
    }

    #[test]
    fn flyouts_face_inward_at_both_edges() {
        assert_eq!(beside(true, -166., 166., 300., 10.), -476.);
        assert_eq!(beside(false, -1920., 58., 264., 10.), -1852.);
    }
}
