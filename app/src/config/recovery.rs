//! Settings history and portable transfer. History is exact TOML, including
//! comments. A transfer contains data only, never widget code or approvals.

use super::{EDIT_LOCK, parse, publish_result, validate};
use crate::{hub, paths};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const KEEP: usize = 10;
const MAX_TRANSFER: u64 = 16 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;

fn stamp() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos()
}

fn write(dir: &Path, name: &str, data: &[u8]) -> Result<PathBuf> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(name);
    paths::write_atomic(&path, data, false).map_err(|e| format!("Can't save {}. {e}", path.display()))?;
    Ok(path)
}

pub fn export_file(label: &str, extension: &str, bytes: &[u8]) -> Result<PathBuf> {
    write(&paths::config_dir().join("exports"), &format!("vijver-{label}-{}.{extension}", stamp()), bytes)
}

fn history(root: &Path) -> Result<Vec<PathBuf>> {
    let dir = root.join("backups");
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut list = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "toml") && entry.file_type().is_ok_and(|t| t.is_file()) {
            list.push(path);
        }
    }
    list.sort_by_cached_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
    Ok(list)
}

fn automatic(path: &Path) -> Option<u128> {
    let digits = path.file_stem()?.to_str()?.strip_prefix("auto-")?;
    (digits.len() == 20 && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok()).flatten()
}

fn record(root: &Path, text: &str) -> Result<()> {
    let mut copies: Vec<_> = history(root)?.into_iter().filter_map(|p| Some((automatic(&p)?, p))).collect();
    copies.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    if copies.first().is_some_and(|(_, p)| fs::read_to_string(p).is_ok_and(|last| last == text)) {
        return Ok(());
    }
    let id = stamp().max(copies.first().map_or(0, |(n, _)| n + 1));
    write(&root.join("backups"), &format!("auto-{id:020}.toml"), text.as_bytes())?;
    for (_, path) in copies.into_iter().skip(KEEP - 1) {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// A backup failure must not stop the shell from loading valid settings.
pub(super) fn remember(root: &Path, text: &str) {
    let failure = record(root, text).err().unwrap_or_default();
    if !failure.is_empty() { log::warn!("settings backup: {failure}"); }
    hub::publish("backup-error", &failure);
}

pub fn snapshot(label: &str) -> Result<String> {
    let _guard = EDIT_LOCK.lock().unwrap();
    let text = fs::read_to_string(paths::config_file()).map_err(|e| e.to_string())?;
    validate(&text)?;
    let label = label.trim();
    if label.is_empty() || label.len() > 64 || !label.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')) {
        return Err("Give the snapshot a short name using letters, numbers, spaces, - or _.".into());
    }
    write(&paths::config_dir().join("backups"), &format!("saved-{}-{label}.toml", stamp()), text.as_bytes())?;
    Ok(format!("Saved snapshot · {label}"))
}

#[derive(Clone, PartialEq, Debug)]
pub struct Backup {
    pub path: PathBuf,
    pub label: String,
    contents: std::sync::Arc<str>,
}

pub fn backups() -> Result<Vec<Backup>> {
    let current = fs::read(paths::config_file()).ok();
    let mut out = Vec::new();
    for path in history(&paths::config_dir())? {
        let auto = automatic(&path).is_some();
        // A corrupt or concurrently rotated entry must not hide valid backups.
        let Ok(text) = fs::read_to_string(&path) else { continue };
        if auto && current.as_deref() == Some(text.as_bytes()) { continue; }
        let Ok(cfg) = validate(&text) else { continue };
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let name = if auto { "Automatic" } else {
            name.strip_prefix("saved-").and_then(|s| s.split_once('-')).map_or(name.as_ref(), |(_, label)| label)
        };
        let minutes = path.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).unwrap_or_default().as_secs() / 60;
        let age = match minutes {
            0 => "just now".into(),
            1..60 => format!("{minutes} min ago"),
            60..1440 => format!("{} h ago", minutes / 60),
            _ => format!("{} days ago", minutes / 1440),
        };
        let label = format!("{name} · {age} · {} · {}", cfg.sidebar.profile, cfg.theme);
        out.push(Backup { path, label, contents: text.into() });
    }
    Ok(out)
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    version: u32,
    config: String,
    themes: BTreeMap<String, Value>,
}

fn check_id(id: &str) -> Result<()> {
    if id.is_empty() || !id.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        || id.trim() != id || matches!(id.to_ascii_uppercase().as_str(), "CON" | "NUL" | "PRN" | "AUX")
        || (id.len() == 4 && ["COM", "LPT"].iter().any(|prefix| id.to_ascii_uppercase().starts_with(prefix)) && id.ends_with(char::is_numeric)) {
        return Err(format!("Invalid theme name {id}"));
    }
    Ok(())
}

impl Bundle {
    pub fn preview(&self) -> Result<String> {
        if self.version != 1 { return Err("Unsupported settings export version.".into()); }
        let cfg = validate(&self.config)?;
        let mut ids = BTreeSet::new();
        for (id, file) in &self.themes {
            check_id(id)?;
            if !ids.insert(id.to_lowercase()) || !file.is_object() || file.get("tokens").is_some_and(|t| !t.is_object()) {
                return Err(format!("Invalid or duplicate theme {id}."));
            }
            if let Some(base) = file.get("extends") {
                check_id(base.as_str().ok_or("Theme base must be a name.")?)?;
            }
        }
        Ok(format!("{} profiles · {} themes · Active profile {}", cfg.sidebar.profile_names().len(), self.themes.len(), cfg.sidebar.profile))
    }

    pub fn read(path: &Path) -> Result<Self> {
        use std::io::Read;
        let mut data = Vec::new();
        fs::File::open(path).and_then(|f| f.take(MAX_TRANSFER + 1).read_to_end(&mut data)).map_err(|e| e.to_string())?;
        if data.len() as u64 > MAX_TRANSFER { return Err("Settings export exceeds 16 MB.".into()); }
        let bundle: Self = serde_json::from_slice(&data).map_err(|e| format!("Invalid settings export. {e}"))?;
        bundle.preview()?;
        Ok(bundle)
    }
}

pub fn export() -> Result<PathBuf> {
    let _guard = EDIT_LOCK.lock().unwrap();
    let config = fs::read_to_string(paths::config_file()).map_err(|e| e.to_string())?;
    let mut themes = BTreeMap::new();
    let dir = paths::config_dir().join("themes");
    if dir.try_exists().map_err(|e| e.to_string())? {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.extension().is_none_or(|x| x != "json") || !entry.file_type().is_ok_and(|t| t.is_file()) { continue; }
            let id = path.file_stem().and_then(|n| n.to_str()).ok_or("Invalid theme filename.")?;
            let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            themes.insert(id.to_owned(), serde_json::from_str(&text).map_err(|e| format!("{id}.json: {e}"))?);
        }
    }
    let bundle = Bundle { version: 1, config, themes };
    bundle.preview()?;
    let bytes = serde_json::to_vec_pretty(&bundle).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_TRANSFER { return Err("Settings export exceeds 16 MB.".into()); }
    export_file("settings", "vijver", &bytes)
}

/// Keep an exact copy even if the current file isn't readable as TOML.
fn protect_current() -> Result<Option<Vec<u8>>> {
    let old = match fs::read(paths::config_file()) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Couldn't read existing settings. {e}")),
    };
    match std::str::from_utf8(&old).ok().filter(|s| validate(s).is_ok()) {
        Some(text) => record(&paths::config_dir(), text)?,
        None => {
            write(&paths::config_dir().join("backups"), &format!("unreadable-{}.bak", stamp()), &old)?;
        }
    }
    Ok(Some(old))
}

fn commit(text: &str, prior: Option<Vec<u8>>, live: bool) -> Result<String> {
    let next = parse(text)?;
    let path = paths::config_file();
    match fs::read(&path) {
        Ok(current) if Some(current.as_slice()) == prior.as_deref() => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && prior.is_none() => {}
        _ => return Err("Settings changed while restoring. Check them and retry.".into()),
    }
    paths::write_atomic(&path, text.as_bytes(), prior.is_some()).map_err(|e| e.to_string())?;
    remember(&paths::config_dir(), text);
    if live { publish_result(Ok(next))?; }
    Ok("Settings restored. Your previous file is in backups.".into())
}

pub fn restore(backup: &Backup, live: bool) -> Result<String> {
    let _guard = EDIT_LOCK.lock().unwrap();
    if !history(&paths::config_dir())?.contains(&backup.path) { return Err("Backup no longer available.".into()); }
    let text = fs::read_to_string(&backup.path).map_err(|e| e.to_string())?;
    if text != backup.contents.as_ref() { return Err("Backup changed. Refresh the list before restoring.".into()); }
    validate(&text)?;
    commit(&text, protect_current()?, live)
}

/// A transfer never replaces local themes. Give conflicting files new IDs
/// and carry the remap into dependent themes and both appearance slots.
fn plan(bundle: &Bundle, dir: &Path) -> Result<(String, Vec<(String, Vec<u8>)>)> {
    let mut ids = BTreeMap::new();
    let mut taken: BTreeSet<_> = bundle.themes.keys().map(|n| n.to_lowercase()).collect();
    for id in bundle.themes.keys() {
        let path = dir.join(format!("{id}.json"));
        let exists = path.try_exists().map_err(|e| e.to_string())?;
        let bundled = crate::theme::BUNDLED.iter().any(|(b, _)| b.eq_ignore_ascii_case(id));
        if exists || bundled {
            for n in 1.. {
                let name = format!("{id}-import-{n}");
                if taken.insert(name.to_lowercase()) && !dir.join(format!("{name}.json")).try_exists().map_err(|e| e.to_string())? {
                    ids.insert(id.to_lowercase(), name);
                    break;
                }
            }
        }
    }
    let mut files = Vec::new();
    for (id, mut file) in bundle.themes.clone() {
        if let Some(base) = file["extends"].as_str().and_then(|b| ids.get(&b.to_lowercase())) {
            file["extends"] = Value::String(base.clone());
        }
        let target = ids.get(&id.to_lowercase()).unwrap_or(&id);
        files.push((format!("{target}.json"), serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?));
    }
    let mut doc = bundle.config.parse::<toml_edit::DocumentMut>().map_err(|e| e.to_string())?;
    let cfg = validate(&bundle.config)?;
    for (key, name) in [("theme", cfg.theme), ("appearance.light", cfg.appearance.light), ("appearance.dark", cfg.appearance.dark)] {
        if let Some(id) = ids.get(&name.to_lowercase()) {
            super::put(&mut doc, key, toml_edit::value(id.as_str()))?;
        }
    }
    for (path, monitor) in cfg.displays.all_monitors() {
        if let Some(id) = monitor.theme.as_ref().and_then(|name| ids.get(&name.to_lowercase())) {
            super::put(&mut doc, &format!("{path}.theme"), toml_edit::value(id.as_str()))?;
        }
    }
    // A transfer from another PC must not opt this PC into logon or PATH.
    let startup = super::current().startup;
    super::put(&mut doc, "startup.autostart", toml_edit::value(startup.autostart))?;
    super::put(&mut doc, "startup.path", toml_edit::value(startup.path))?;
    Ok((doc.to_string(), files))
}

pub fn import(bundle: &Bundle) -> Result<String> {
    let _guard = EDIT_LOCK.lock().unwrap();
    bundle.preview()?;
    let dir = paths::config_dir().join("themes");
    let (text, files) = plan(bundle, &dir)?;
    let next = validate(&text)?;
    let prior = protect_current()?;
    let mut created = Vec::new();
    let result = (|| {
        for (name, bytes) in &files {
            created.push((write(&dir, name, bytes)?, bytes));
        }
        crate::widgets::with_import_permissions(&next, || commit(&text, prior, true))
    })();
    if result.is_err() {
        for (path, bytes) in &created {
            if fs::read(path).as_ref().ok() == Some(*bytes) { let _ = fs::remove_file(path); }
        }
    }
    if result.is_ok() && !created.is_empty() { crate::services::theme_install::changed(); }
    result.map(|_| "Imported settings. Review external widgets in Sidebar.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> bool {
        if !super::super::in_private_process() { return false; }
        super::super::prepare(&paths::config_dir()).unwrap();
        super::super::reload();
        true
    }

    #[test]
    fn history_rotates_only_automatic_copies_and_never_saves_invalid_edits() {
        if !setup() { return; }
        snapshot("My setup").unwrap();
        assert!(snapshot("../bad").is_err());
        let root = paths::config_dir();
        for n in 0..15 {
            super::super::set_string("theme", &format!("theme-{n}")).unwrap();
        }
        let before = history(&root).unwrap();
        assert_eq!(before.len(), KEEP + 1);
        assert!(before.iter().any(|p| p.to_string_lossy().contains("My setup")));
        super::super::reload();
        std::fs::write(paths::config_file(), "[broken").unwrap();
        super::super::reload();
        assert_eq!(before, history(&root).unwrap());
        let saved = backups().unwrap().into_iter().find(|b| b.label.contains("My setup")).unwrap();
        restore(&saved, false).unwrap();
        assert_eq!(super::super::current().theme, "theme-14", "safe mode never publishes restored settings");
        assert_eq!(fs::read_to_string(paths::config_file()).unwrap(), super::super::INITIAL);
        assert!(fs::read_dir(root.join("backups")).unwrap().flatten().any(|e| fs::read(e.path()).unwrap() == b"[broken"));
    }

    #[test]
    fn restore_skips_damaged_files_and_rejects_replaced_snapshots() {
        if !setup() { return; }
        snapshot("Original").unwrap();
        fs::write(paths::config_dir().join("backups/broken.toml"), [0xff]).unwrap();
        let original = backups().unwrap().pop().unwrap();
        fs::write(&original.path, "theme='unexpected'").unwrap();
        assert!(restore(&original, true).unwrap_err().contains("changed"));
        assert_eq!(fs::read_to_string(paths::config_file()).unwrap(), super::super::INITIAL);
    }

    #[test]
    fn failed_import_restores_previous_grants_and_removes_new_themes() {
        if !setup() { return; }
        let root = paths::config_dir();
        crate::widgets::set_consent("demo", Some("prior".into())).unwrap();
        let path = root.join("widget-consent.json");
        let before = fs::read(&path).unwrap();
        let b = Bundle { version: 1, config: "[sidebar]\ncards=['demo']".into(),
            themes: BTreeMap::from([("new".into(), serde_json::json!({}))]) };
        use std::os::windows::fs::OpenOptionsExt;
        // Allow reads but block the atomic replacement of config.toml.
        let _held = fs::OpenOptions::new().read(true).share_mode(1).open(paths::config_file()).unwrap();
        assert!(import(&b).is_err());
        assert_eq!(fs::read(path).unwrap(), before);
        assert!(!root.join("themes/new.json").exists());
        assert_eq!(fs::read_to_string(paths::config_file()).unwrap(), super::super::INITIAL);
    }

    #[test]
    fn supplying_a_missing_theme_refreshes_the_desktop_even_if_config_is_unchanged() {
        if !setup() { return; }
        super::super::set_string("theme", "ocean").unwrap();
        let config = fs::read_to_string(paths::config_file()).unwrap();
        let original = super::super::current();
        let b = Bundle { version: 1, config,
            themes: BTreeMap::from([("ocean".into(), serde_json::json!({"label":"Ocean"}))]) };
        import(&b).unwrap();
        assert_eq!(super::super::current(), original);
        assert_eq!(hub::get::<u64>("themes-revision"), Some(1));
        assert_eq!(crate::theme::load("ocean").label, "Ocean");
    }

    #[test]
    fn transferable_settings_round_trip_without_code_or_grants() {
        if !setup() { return; }
        let root = paths::config_dir();
        let theme = root.join("themes/ocean.json");
        fs::write(&theme, r#"{"label":"Ocean","tokens":{}}"#).unwrap();
        fs::write(root.join("themes/child.json"), r#"{"extends":"Ocean"}"#).unwrap();
        fs::write(paths::config_file(), "theme='Ocean' # original\n[sidebar]\ncards=['demo']\n[sidebar.profiles.Other]\ncards=['clock']\n[displays.monitors.0000000000000001]\ntheme='ocean'\n[displays.setups.0000000000000001]\nname='Desk'\n[displays.setups.0000000000000001.monitors.0000000000000001]\ntheme='Ocean'\n[startup]\npath=true").unwrap();
        crate::widgets::set_consent("demo", Some("private-grant".into())).unwrap();
        fs::write(root.join("widgets/private.exe"), "never export").unwrap();
        let path = export().unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("private-grant") && !raw.contains("never export"));
        let bundle = Bundle::read(&path).unwrap();
        fs::write(&theme, "{}").unwrap();
        fs::write(paths::config_file(), "theme='dark'").unwrap();
        super::super::reload();
        import(&bundle).unwrap();
        let cfg = super::super::current();
        assert_eq!(cfg.theme, "ocean-import-1");
        assert_eq!(cfg.displays.all_monitors().count(), 2);
        assert!(cfg.displays.all_monitors().all(|(_,m)| m.theme.as_deref() == Some("ocean-import-1")));
        assert!(cfg.sidebar.profiles.contains_key("Other"));
        assert!(!cfg.startup.path);
        assert_eq!(fs::read_to_string(theme).unwrap(), "{}");
        assert!(fs::read_to_string(root.join("themes/child-import-1.json")).unwrap().contains("ocean-import-1"));
        assert!(!fs::read_to_string(root.join("widget-consent.json")).unwrap().contains("private-grant"));
        let dark = backups().unwrap().into_iter().find(|b| b.label.ends_with("dark")).unwrap();
        restore(&dark, true).unwrap();
        assert_eq!(super::super::current().theme, "dark");
    }

    #[test]
    fn bad_imports_cannot_touch_settings_or_write_outside_themes() {
        if !setup() { return; }
        let mut b = Bundle { version: 1, config: "theme='dark'".into(), themes: Default::default() };
        for id in ["../escape", "C:drive", "bad/name", "CON"] {
            b.themes = BTreeMap::from([(id.into(), serde_json::json!({}))]);
            assert!(import(&b).is_err());
        }
        b.themes.clear();
        b.version = 2;
        assert!(import(&b).is_err());
        b.version = 1;
        b.config = "window_manager='unknown'".into();
        assert!(import(&b).is_err());
        assert_eq!(fs::read_to_string(paths::config_file()).unwrap(), super::super::INITIAL);
        assert!(!paths::config_dir().join("escape.json").exists());
    }
}
