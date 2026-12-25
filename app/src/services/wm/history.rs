//! Last observed workspace per display, including changes made outside Vijver.
use super::{Kind, MonitorSnap, Shared, Snapshot, focus_workspace, shared};

fn remap(kind: Kind, old: &MonitorSnap, new: &MonitorSnap, index: usize) -> Option<usize> {
    let source = old.workspaces.iter().find(|w| w.index == index)?;
    if kind == Kind::Glaze {
        // GlazeWM reindexes live workspaces and offers an extra creation row.
        let name = source.name.as_ref()?;
        let mut matches = new.workspaces.iter().filter(|w| w.kept && w.name.as_ref() == Some(name));
        let target = matches.next()?;
        return matches.next().is_none().then_some(target.index);
    }
    // A desktop removal can silently reuse a numeric position.
    if kind != Kind::Leopard && old.workspaces.len() != new.workspaces.len() {
        return None;
    }
    new.workspaces.iter().find(|w| w.index == index && (w.kept || kind == Kind::Leopard)).map(|w| w.index)
}

impl Shared {
    pub(super) fn remember_previous(&mut self, next: &Snapshot) {
        let Some(kind) = self.kind else { return };
        self.previous.retain(|d, _| next.monitors.iter().any(|m| m.device == *d));
        for new in &next.monitors {
            let Some(old) = self.snapshot.monitors.iter().find(|m| m.device == new.device) else { continue };
            let target = match remap(kind, old, new, old.active) {
                Some(active) if active == new.active => self.previous.get(&new.device)
                    .and_then(|i| remap(kind, old, new, *i)),
                other => other,
            };
            if let Some(index) = target.filter(|i| *i != new.active) {
                self.previous.insert(new.device.clone(), index);
            } else {
                self.previous.remove(&new.device);
            }
        }
    }
}

pub fn has_previous(device: &str) -> bool {
    shared().lock().unwrap().previous.contains_key(device)
}

pub fn previous_workspace(device: Option<&str>) -> Result<(), String> {
    let (device, index) = {
        let state = shared().lock().unwrap();
        let device = device.unwrap_or(&state.snapshot.focused_monitor);
        let Some(&index) = state.previous.get(device) else { return Ok(()) };
        (device.to_owned(), index)
    };
    focus_workspace(&device, index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::wm::WorkspaceSnap;

    fn observe(s: &mut Shared, screens: &[(&str, usize)]) {
        let next = Snapshot {
            monitors: screens.iter().map(|&(device, active)| MonitorSnap {
                device: device.into(), active,
                workspaces: (0..3).map(|index| WorkspaceSnap { index, ..Default::default() }).collect(),
            }).collect(),
            ..Default::default()
        };
        s.remember_previous(&next);
        s.snapshot = next;
    }

    #[test]
    fn history_toggles_per_display_and_forgets_disconnected_monitors() {
        let mut s = Shared { kind: Some(Kind::Leopard), ..Default::default() };
        observe(&mut s, &[("A", 0), ("B", 2)]);
        assert!(s.previous.is_empty());
        observe(&mut s, &[("B", 0), ("A", 1)]);
        observe(&mut s, &[("A", 1), ("B", 0)]);
        assert_eq!((s.previous["A"], s.previous["B"]), (0, 2));
        observe(&mut s, &[("A", 0)]);
        assert_eq!(s.previous["A"], 1);
        observe(&mut s, &[("B", 1), ("A", 0)]);
        assert!(!s.previous.contains_key("B"));
    }

    #[test]
    fn reindex_by_name_and_never_switch_to_a_spare_row() {
        let mut m = MonitorSnap::default();
        for (index, name) in ["work", "chat"].into_iter().enumerate() {
            m.workspaces.push(WorkspaceSnap { index, name: Some(name.into()), kept: true, ..Default::default() });
        }
        let mut new = m.clone();
        new.workspaces[0].name = Some("chat".into());
        new.workspaces[1].name = Some("work".into());
        assert_eq!(remap(Kind::Glaze, &m, &new, 0), Some(1));
        new.workspaces[1].kept = false;
        assert_eq!(remap(Kind::Glaze, &m, &new, 0), None);
        new.workspaces.pop();
        assert_eq!(remap(Kind::Windows, &m, &new, 0), None);
    }
}
