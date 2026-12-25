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
}

impl Monitor {
    pub fn width(&self) -> f32 { self.width.unwrap_or(crate::ui::CARD_EXPANDED as u16) as f32 }
}

pub fn key(id: u64) -> String { format!("{id:016x}") }

impl Preferences {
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
            assert!(crate::config::validate(&format!("[displays.monitors.test]\n{invalid}")).is_err());
        }
    }

    #[test]
    fn flyouts_face_inward_at_both_edges() {
        assert_eq!(beside(true, -166., 166., 300., 10.), -476.);
        assert_eq!(beside(false, -1920., 58., 264., 10.), -1852.);
    }
}
