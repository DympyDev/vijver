//! Search the same live windows as the workspace overview, without polling Win32.
use super::{Action, Item, Kind, score_all};
use crate::services::wm::WorkspacesState;

pub(super) fn items(state: &WorkspacesState) -> Vec<Item> {
    let mut seen = std::collections::HashSet::new();
    let mut items = Vec::new();
    for monitor in &state.monitors {
        for ws in &monitor.workspaces {
            let workspace = ws.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Workspace {}", ws.index + 1));
            for w in &ws.windows {
                if w.hwnd == 0 || !seen.insert(w.hwnd) {
                    continue;
                }
                let (title, subtitle) = match (w.title.trim(), w.app.trim()) {
                    ("", "") => continue,
                    ("", app) => (app, workspace.clone()),
                    (title, "") => (title, workspace.clone()),
                    (title, app) => (title, format!("{app} · {workspace}")),
                };
                items.push(Item {
                    id: format!("window:{}", w.hwnd),
                    title: title.into(),
                    subtitle: Some(subtitle),
                    kind: Kind::Window,
                    icon_key: Some(w.icon_key.clone()),
                    glyph: None,
                    keywords: "",
                    confirm: None,
                    action: Action::Window(w.hwnd),
                });
            }
        }
    }
    items
}

pub(super) fn matches(windows: &[Item], term: &str) -> Vec<Item> {
    let mut hits: Vec<_> = windows.iter().filter_map(|item| {
        let score = score_all(term, &[&item.title, item.subtitle.as_deref().unwrap_or_default()]);
        (score >= 0.0).then_some((score, item))
    }).collect();
    hits.sort_by(|a, b| b.0.total_cmp(&a.0));
    hits.into_iter().map(|(_, item)| item.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::wm::{MonitorView, WindowView, WorkspaceView};

    #[test]
    fn windows_are_unique_searchable_and_never_file_queries_in_window_mode() {
        let win = |hwnd, title: &str| WindowView { hwnd, title: title.into(), app: "Editor".into(), icon_key: "editor".into(), floating: false };
        let ws = WorkspaceView { index: 1, name: Some("Work".into()), active_window: None, kept: true,
            windows: vec![win(0, "Invalid"), win(1, "Notes"), win(1, "Notes"), win(2, "")] };
        let monitor = MonitorView { device: "test".into(), active: 0, workspaces: vec![ws] };
        let windows = items(&WorkspacesState { monitors: vec![monitor], ..Default::default() });
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[1].title, "Editor");
        assert_eq!(matches(&windows, "notes editor work")[0].action, Action::Window(1));
        assert_eq!(super::super::file_query("@notes"), None);
        let src = super::super::Sources { apps: &[], commands: &[], windows: &windows, contributions: &[], history: &Default::default(),
            search_url: "{query}", hidden: &[], show_hidden: false, files: &[] };
        assert_eq!(super::super::sections("@", &src), vec![("Windows", windows.clone())]);
        assert!(super::super::sections("@missing", &src).is_empty());
        assert!(super::super::sections("/notes", &src).is_empty());
    }
}
