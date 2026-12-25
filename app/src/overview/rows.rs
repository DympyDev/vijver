//! Row identity is independent of monitor order and workspace names.
use super::{Sel, WorkspaceView, WorkspacesState};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct RowKey {
    pub display: u64,
    pub index: usize,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Row {
    pub key: RowKey,
    pub device: String,
    pub label: String,
    pub active: bool,
    pub workspace: WorkspaceView,
}

pub(super) fn collect(state: WorkspacesState, preferred: Option<&str>) -> Vec<Row> {
    let mut monitors = state.monitors;
    monitors.sort_by_key(|m| Some(m.device.as_str()) != preferred);
    let multiple = monitors.len() > 1;
    let mut rows = Vec::new();
    for m in monitors {
        let display = nsh_core::desktop::DisplayId::from_name(m.device.as_bytes()).0;
        let label = if !multiple {
            String::new()
        } else if let Some(number) = m.device.strip_prefix(r"\\.\DISPLAY") {
            format!("Display {number}")
        } else {
            m.device.clone()
        };
        for workspace in m.workspaces {
            let active = workspace.index == m.active;
            if active || workspace.kept || !workspace.windows.is_empty() {
                rows.push(Row {
                    key: RowKey { display, index: workspace.index },
                    device: m.device.clone(), label: label.clone(), active, workspace,
                });
            }
        }
    }
    rows
}

/// Preserve a valid selection across live updates, including moving a window
/// between rows. Fall back to the first display's active row after unplugging.
pub(super) fn select(rows: &[Row], old: Option<Sel>) -> Option<Sel> {
    if let Some(s) = old {
        if let Some(hwnd) = s.win {
            if let Some(row) = rows.iter().find(|r| r.workspace.windows.iter().any(|w| w.hwnd == hwnd)) {
                return Some(Sel { ws: row.key, win: Some(hwnd) });
            }
        } else if rows.iter().any(|r| r.key == s.ws) {
            return Some(s);
        }
    }
    let row = rows.iter().find(|r| r.active).or(rows.first())?;
    let ws = &row.workspace;
    let win = ws.active_window.filter(|h| ws.windows.iter().any(|v| v.hwnd == *h))
        .or_else(|| ws.windows.first().map(|v| v.hwnd));
    Some(Sel { ws: row.key, win })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::wm::MonitorView;

    fn monitor(device: &str) -> MonitorView {
        MonitorView {
            device: device.into(), active: 0,
            workspaces: (0..3).map(|index| WorkspaceView {
                index, name: None, kept: index == 2, windows: vec![], active_window: None,
            }).collect(),
        }
    }

    #[test]
    fn identical_workspace_numbers_stay_distinct_and_keep_their_device() {
        let state = WorkspacesState {
            monitors: vec![monitor(r"\\.\DISPLAY1"), monitor(r"\\.\DISPLAY2")], ..Default::default()
        };
        let rows = collect(state.clone(), Some(r"\\.\DISPLAY2"));
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].label, "Display 2");
        assert_eq!(rows[1].key.index, 2);
        assert_ne!(rows[0].key, rows[2].key);
        let selection = select(&rows, None).unwrap();
        let reordered = collect(state, None);
        assert_eq!(select(&reordered, Some(selection)), Some(selection));
        assert_eq!(reordered[2].key, selection.ws);
    }

    #[test]
    fn unplugging_the_selected_monitor_recovers_or_clears_selection() {
        let mut state = WorkspacesState { monitors: vec![monitor("a"), monitor("b")], ..Default::default() };
        let old = select(&collect(state.clone(), Some("b")), None);
        state.monitors.pop();
        let rows = collect(state, None);
        assert_eq!(rows[0].label, "");
        assert_eq!(select(&rows, old).unwrap().ws, rows[0].key);
        assert_eq!(select(&[], old), None);
    }
}
