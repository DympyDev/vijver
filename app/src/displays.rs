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
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub edge: Edge,
    pub monitors: BTreeMap<String, Monitor>,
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
    fn flyouts_face_inward_at_both_edges() {
        assert_eq!(beside(true, -166., 166., 300., 10.), -476.);
        assert_eq!(beside(false, -1920., 58., 264., 10.), -1852.);
    }
}
