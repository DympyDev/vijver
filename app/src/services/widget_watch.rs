//! Live reload for widget authors: the widget folders are watched, and a change to a
//! widget's files bumps its generation in `widget-files`. Its cards build again (the
//! TSX compiles anew) and its backend restarts (`widget_backend` keys it by the
//! generation). Folders linked for development
//! (`widget_dev`, `vijver widget dev`) are watched too, while they're linked.
//!
//! What a backend writes for itself shouldn't restart it: changes under a dot folder,
//! `data`, `cache`, `logs`, `node_modules` or `__pycache__`, and `.log` / `.tmp` /
//! `.zip` / editor swap files, don't count.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::time::Duration;

use notify::{EventKind, RecursiveMode, Watcher};

use crate::hub;

/// Editors and unzips write in bursts: a change counts once it's this quiet.
const SETTLE: Duration = Duration::from_millis(300);
const IGNORED_DIRS: [&str; 6] = ["data", "cache", "logs", "node_modules", "__pycache__", "target"];
/// Also `zip`: what `vijver widget pack` writes into the folder.
const IGNORED_EXTENSIONS: [&str; 6] = ["log", "tmp", "swp", "swo", "bak", "zip"];

/// Generation per widget (folder) name; a widget not in it is at 0.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct WidgetFiles(pub BTreeMap<String, u64>);

impl WidgetFiles {
    pub fn of(&self, name: &str) -> u64 {
        self.0.get(name).copied().unwrap_or(0)
    }
}

/// A path inside a widget's folder (its parts below the folder): whether a change
/// there counts.
pub fn counts(inside: &[&str]) -> bool {
    let Some((file, dirs)) = inside.split_last() else { return false };
    let ignored_dir = |d: &&str| d.starts_with('.') || IGNORED_DIRS.iter().any(|i| d.eq_ignore_ascii_case(i));
    // The ignored folder itself too: a backend making its `data` folder is no change.
    if dirs.iter().any(ignored_dir) || ignored_dir(file) {
        return false;
    }
    let ext = Path::new(file).extension().and_then(|e| e.to_str()).unwrap_or("");
    !(file.starts_with('.') || file.ends_with('~') || IGNORED_EXTENSIONS.iter().any(|i| ext.eq_ignore_ascii_case(i)))
}

fn parts(path: &Path) -> Vec<&str> {
    path.components().filter_map(|c| if let Component::Normal(s) = c { s.to_str() } else { None }).collect()
}

/// The widget a changed path belongs to, if the change counts: a folder linked for
/// development, or the first folder under one of `roots`, with nothing ignored on the
/// way down.
fn widget_of(path: &Path, roots: &[PathBuf], linked: &[(PathBuf, String)]) -> Option<String> {
    if let Some((rest, id)) = linked.iter().find_map(|(dir, id)| path.strip_prefix(dir).ok().map(|r| (r, id))) {
        return counts(&parts(rest)).then(|| id.clone());
    }
    let rest = roots.iter().find_map(|r| path.strip_prefix(r).ok())?;
    let parts = parts(rest);
    let (name, inside) = parts.split_first()?;
    // A file right in the widgets folder, or a widget folder made or removed: the
    // installer handles those (`widgets-revision`).
    if name.starts_with('.') || inside.is_empty() || !counts(inside) {
        return None;
    }
    Some(name.to_string())
}

/// A path as given and as `canonicalize` gives it (`\\?\` first): events may come either way.
fn both_forms(path: &Path) -> Vec<PathBuf> {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let plain = PathBuf::from(canonical.to_string_lossy().trim_start_matches(r"\\?\"));
    vec![canonical, plain]
}

enum Msg {
    Fs(notify::Result<notify::Event>),
    Add(PathBuf, String),
    Remove(PathBuf),
}

static TX: Mutex<Option<Sender<Msg>>> = Mutex::new(None);

/// Watch a folder linked for development as the widget `id`.
pub fn watch_linked(dir: PathBuf, id: String) {
    if let Some(tx) = TX.lock().unwrap().as_ref() {
        let _ = tx.send(Msg::Add(dir, id));
    }
}

/// Stop watching a folder linked for development.
pub fn unwatch_linked(dir: PathBuf) {
    if let Some(tx) = TX.lock().unwrap().as_ref() {
        let _ = tx.send(Msg::Remove(dir));
    }
}

/// Manual restarts use the same per-widget generation as live edits. This
/// rebuilds all its cards and resets the supervisor's crash backoff without
/// altering any grant, saved preferences, or other running helper.
fn bump(names: BTreeSet<String>) {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap();
    let mut files = hub::get::<WidgetFiles>("widget-files").unwrap_or_default();
    for name in names {
        crate::widgets::forget_backend(&name);
        *files.0.entry(name).or_default() += 1;
    }
    hub::publish("widget-files", &files);
}

pub fn restart(name: &str) -> Result<(), String> {
    if crate::cards::is_builtin(name) || !crate::widgets::inside_folder(name)
        || (!crate::config::sidebar_shows(name) && super::widget_dev::dir_of(name).is_none()) {
        return Err("The widget is no longer active.".into());
    }
    let (_, manifest) = crate::widgets::locate(name).ok_or("Widget not installed.")?;
    let grants = hub::get::<crate::widgets::Consents>("widget-consents").unwrap_or_default();
    if crate::widgets::consent_of(name, &manifest, &grants) == crate::widgets::Consent::Pending {
        return Err("Review the widget's permissions in Sidebar first.".into());
    }
    bump(BTreeSet::from([name.to_owned()]));
    Ok(())
}

pub fn init(roots: Vec<PathBuf>) {
    hub::publish("widget-files", &WidgetFiles::default());
    let (tx, rx) = std::sync::mpsc::channel::<Msg>();
    *TX.lock().unwrap() = Some(tx.clone());
    std::thread::spawn(move || {
        let fs_tx = tx;
        let Ok(mut watcher) = notify::recommended_watcher(move |res| {
            let _ = fs_tx.send(Msg::Fs(res));
        }) else {
            return;
        };
        let roots: Vec<PathBuf> = roots.into_iter().filter(|r| r.is_dir()).collect();
        for root in &roots {
            if let Err(e) = watcher.watch(root, RecursiveMode::Recursive) {
                log::warn!("widgets: can't watch {}: {e}", root.display());
            }
        }
        let all: Vec<PathBuf> = roots.iter().flat_map(|r| both_forms(r)).collect();
        let mut linked: Vec<(PathBuf, String)> = Vec::new();
        let mut changed = BTreeSet::new();
        loop {
            // Block indefinitely when idle; only wait with `SETTLE` timeout while coalescing a burst.
            let msg = if changed.is_empty() {
                match rx.recv() {
                    Ok(m) => Ok(m),
                    Err(_) => return,
                }
            } else {
                rx.recv_timeout(SETTLE)
            };
            match msg {
                Ok(Msg::Add(dir, id)) => {
                    if let Err(e) = watcher.watch(&dir, RecursiveMode::Recursive) {
                        log::warn!("widget {id}: can't watch {}: {e}", dir.display());
                    }
                    let forms = both_forms(&dir);
                    linked.retain(|(d, _)| !forms.contains(d));
                    linked.extend(forms.into_iter().map(|d| (d, id.clone())));
                }
                Ok(Msg::Remove(dir)) => {
                    let _ = watcher.unwatch(&dir);
                    let forms = both_forms(&dir);
                    linked.retain(|(d, _)| !forms.contains(d));
                }
                Ok(Msg::Fs(Ok(event))) => {
                    let counts = matches!(event.kind, EventKind::Create(_) | EventKind::Remove(_))
                        || matches!(event.kind, EventKind::Modify(m) if !matches!(m, notify::event::ModifyKind::Metadata(_)));
                    if counts {
                        changed.extend(event.paths.iter().filter_map(|p| widget_of(p, &all, &linked)));
                    }
                }
                Ok(Msg::Fs(Err(_))) => {}
                Err(RecvTimeoutError::Timeout) if !changed.is_empty() => {
                    bump(std::mem::take(&mut changed));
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
        let of = |p: &str| widget_of(Path::new(p), &roots, &[]);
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

    #[test]
    fn a_linked_folder_is_its_widget() {
        let linked = [(PathBuf::from(r"C:\code\my-clock"), "clock2".to_string())];
        let of = |p: &str| widget_of(Path::new(p), &[], &linked);
        assert_eq!(of(r"C:\code\my-clock\index.tsx").as_deref(), Some("clock2"));
        assert_eq!(of(r"C:\code\my-clock\src\backend.mjs").as_deref(), Some("clock2"));
        assert_eq!(of(r"C:\code\my-clock\.vijver\types\nsh\index.d.ts"), None);
        assert_eq!(of(r"C:\code\my-clock\clock2-0.1.0.zip"), None);
        assert_eq!(of(r"C:\code\other\index.tsx"), None);
        assert_eq!(of(r"C:\code\my-clock\data"), None);
        assert_eq!(of(r"C:\code\my-clock\target"), None);
    }
}
