//! Live reload for widget authors: the widget folders are watched, and a change to a
//! widget's files bumps its generation in `widget-files`. Its cards build again (the
//! TSX compiles anew) and its backend restarts (`widget_backend` keys it by the
//! generation), as the Tauri app did.
//!
//! What a backend writes for itself shouldn't restart it: changes under a dot folder,
//! `data`, `cache`, `logs`, `node_modules` or `__pycache__`, and `.log` / `.tmp` /
//! editor swap files, don't count.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use notify::{EventKind, RecursiveMode, Watcher};

use crate::hub::{self, AppHandle};

/// Editors and unzips write in bursts: a change counts once it's this quiet.
const SETTLE: Duration = Duration::from_millis(300);
const IGNORED_DIRS: [&str; 5] = ["data", "cache", "logs", "node_modules", "__pycache__"];
const IGNORED_EXTENSIONS: [&str; 5] = ["log", "tmp", "swp", "swo", "bak"];

/// Generation per widget (folder) name; a widget not in it is at 0.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct WidgetFiles(pub BTreeMap<String, u64>);

impl WidgetFiles {
    pub fn of(&self, name: &str) -> u64 {
        self.0.get(name).copied().unwrap_or(0)
    }
}

/// The current generation of a widget's files.
pub fn generation(name: &str) -> u64 {
    hub::get::<WidgetFiles>("widget-files").map_or(0, |f| f.of(name))
}

/// The widget a changed path belongs to, if the change counts: the first folder under
/// one of `roots`, with nothing ignored on the way down.
fn widget_of(path: &Path, roots: &[PathBuf]) -> Option<String> {
    let rest = roots.iter().find_map(|r| path.strip_prefix(r).ok())?;
    let parts: Vec<&str> = rest.components().filter_map(|c| if let Component::Normal(s) = c { s.to_str() } else { None }).collect();
    let (name, inside) = parts.split_first()?;
    // A file right in the widgets folder, or a widget folder made or removed: the
    // installer handles those (`widgets-revision`).
    let (file, dirs) = inside.split_last()?;
    if name.starts_with('.') || dirs.iter().any(|d| d.starts_with('.') || IGNORED_DIRS.iter().any(|i| d.eq_ignore_ascii_case(i))) {
        return None;
    }
    let ext = Path::new(file).extension().and_then(|e| e.to_str()).unwrap_or("");
    if file.starts_with('.') || file.ends_with('~') || IGNORED_EXTENSIONS.iter().any(|i| ext.eq_ignore_ascii_case(i)) {
        return None;
    }
    Some(name.to_string())
}

pub fn init(app: &AppHandle, roots: Vec<PathBuf>) {
    hub::publish(app, "widget-files", &WidgetFiles::default());
    let app = *app;
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let Ok(mut watcher) = notify::recommended_watcher(tx) else { return };
        let roots: Vec<PathBuf> = roots.into_iter().filter(|r| r.is_dir()).map(|r| r.canonicalize().unwrap_or(r)).collect();
        for root in &roots {
            if let Err(e) = watcher.watch(root, RecursiveMode::Recursive) {
                log::warn!("widgets: can't watch {}: {e}", root.display());
            }
        }
        // `canonicalize` gives \\?\ paths; the events may come without.
        let plain: Vec<PathBuf> = roots.iter().map(|r| PathBuf::from(r.to_string_lossy().trim_start_matches(r"\\?\"))).collect();
        let all: Vec<PathBuf> = roots.iter().cloned().chain(plain).collect();
        let mut changed = BTreeSet::new();
        loop {
            match rx.recv_timeout(SETTLE) {
                Ok(Ok(event)) => {
                    let counts = matches!(event.kind, EventKind::Create(_) | EventKind::Remove(_))
                        || matches!(event.kind, EventKind::Modify(m) if !matches!(m, notify::event::ModifyKind::Metadata(_)));
                    if counts {
                        changed.extend(event.paths.iter().filter_map(|p| widget_of(p, &all)));
                    }
                }
                Ok(Err(_)) => {}
                Err(RecvTimeoutError::Timeout) if !changed.is_empty() => {
                    let mut files = hub::get::<WidgetFiles>("widget-files").unwrap_or_default();
                    for name in std::mem::take(&mut changed) {
                        log::info!("widget {name}: files changed, reloading");
                        *files.0.entry(name).or_default() += 1;
                    }
                    hub::publish(&app, "widget-files", &files);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_a_widgets_own_files_only() {
        let roots = [PathBuf::from(r"C:\w")];
        let of = |p: &str| widget_of(Path::new(p), &roots);
        assert_eq!(of(r"C:\w\clock2\widget.tsx").as_deref(), Some("clock2"));
        assert_eq!(of(r"C:\w\clock2\src\backend.py").as_deref(), Some("clock2"));
        assert_eq!(of(r"C:\w\clock2\data\cache.json"), None);
        assert_eq!(of(r"C:\w\clock2\Logs\today.txt"), None);
        assert_eq!(of(r"C:\w\clock2\.git\index"), None);
        assert_eq!(of(r"C:\w\clock2\run.log"), None);
        assert_eq!(of(r"C:\w\clock2\widget.tsx~"), None);
        assert_eq!(of(r"C:\w\clock2"), None);
        assert_eq!(of(r"C:\w\notes.txt"), None);
        assert_eq!(of(r"C:\elsewhere\clock2\widget.tsx"), None);
    }
}
