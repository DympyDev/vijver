//! Vijver's own widgets that aren't built in (the repo's `widgets/` folder): made with
//! the widget SDK and installed like anyone's, so Vijver itself stays lean. They need
//! software not everyone has (Claude Code, Docker). Until 0.6 they were built-in cards;
//! their ids stayed the same, so a sidebar that had them, their settings and their
//! stored data carry over once they're installed.
//!
//! Each Vijver release attaches `<id>.zip` and `<id>.json` (the update file:
//! `{ version, download, notes }`), so `releases/latest/download/<id>.json` always
//! names the newest; the widgets' own `updates` point there too. Installing reads it,
//! downloads the zip and offers it in Settings → Sidebar like a picked .zip
//! (widget_install.rs), with what it asks for.

use serde_json::Value;
use std::path::{Path, PathBuf};

/// One of Vijver's own external widgets.
pub struct FirstParty {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub access: &'static str,
}

pub const WIDGETS: [FirstParty; 2] = [
    FirstParty {
        id: "claude",
        name: "Claude Code",
        access: "Runs a native backend as you. Reads local Claude Code sessions.",
        description: "Your Claude Code sessions at a glance: working, waiting, sub-agents and today's tokens, with a panel of every recent session.",
    },
    FirstParty {
        id: "docker",
        name: "Docker",
        access: "Runs the Docker CLI and can open links. Requires Docker.",
        description: "Docker's containers in the sidebar (running count, CPU, RAM), with a panel to start, stop and restart them.",
    },
];

pub fn known(id: &str) -> Option<&'static FirstParty> {
    WIDGETS.iter().find(|w| w.id == id)
}

pub fn search(query: &str) -> impl Iterator<Item = &'static FirstParty> {
    let q = query.trim().to_lowercase();
    WIDGETS.iter().filter(move |w| [w.name, w.id, w.description, w.access].iter().any(|s| s.to_lowercase().contains(&q)))
}

/// The update file of widget `id` in Vijver's newest release.
pub fn update_url(id: &str) -> String {
    format!("{}/releases/latest/download/{id}.json", env!("CARGO_PKG_REPOSITORY"))
}

/// Download widget `id` from Vijver's newest release and offer it in Settings → Sidebar
/// (or say why not, there). Blocking: run it on a thread.
pub fn install(id: &str) {
    super::widget_install::download_and_offer(id, || {
        let name = known(id).ok_or("unknown catalog widget")?.name;
        let file = super::widget_install::fetch(&update_url(id), 64 * 1024).map_err(|e| format!("Couldn't get {name} from Vijver's releases: {e}"))?;
        let v: Value = serde_json::from_slice(&file).map_err(|_| "its update file isn't JSON".to_string())?;
        let download = super::widget_install::Download::parse(&v)?;
        if download.url != format!("{}/releases/latest/download/{id}.zip", env!("CARGO_PKG_REPOSITORY")) {
            return Err("unexpected catalog download location".into());
        }
        Ok(download)
    });
}

fn claude_settings() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".claude").join("settings.json"))
}

/// Check the actual handlers, since changing Exact states is asynchronous and the
/// backend may be offline. Never edit Claude Code's settings during removal.
pub fn check_removal(id: &str, folder: &Path) -> Result<(), String> {
    if id != "claude" {
        return Ok(());
    }
    let path = claude_settings().ok_or("Can't locate Claude Code's settings. Check USERPROFILE.")?;
    check_claude_hooks(&path, &folder.join("vijver-claude.exe"))
}

fn check_claude_hooks(path: &Path, exe: &Path) -> Result<(), String> {
    use windows::Win32::Storage::FileSystem::GetShortPathNameW;
    use windows::core::HSTRING;
    let text = match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("Can't check Claude Code's hooks. {e}")),
        Ok(text) if text.trim().is_empty() => return Ok(()),
        Ok(text) => text,
    };
    let settings: Value = serde_json::from_str(&text).map_err(|e| format!("Check Claude Code's settings.json. {e}"))?;
    // The backend uses the short path when the full path contains spaces.
    // Compare strings locally, without following arbitrary paths from settings.json.
    let mut buf = [0u16; 1024];
    let n = unsafe { GetShortPathNameW(&HSTRING::from(exe.as_os_str()), Some(&mut buf)) } as usize;
    let short = (n > 0 && n < buf.len()).then(|| String::from_utf16_lossy(&buf[..n]));
    let active = settings["hooks"].as_object().into_iter().flat_map(|events| events.values())
        .filter_map(Value::as_array).flatten()
        .filter_map(|group| group["hooks"].as_array()).flatten()
        .filter_map(|h| h["command"].as_str()?.trim().strip_suffix(" hook"))
        .any(|cmd| {
            let target = cmd.trim_matches('"').replace('/', "\\");
            target.eq_ignore_ascii_case(&exe.to_string_lossy()) || short.as_ref().is_some_and(|s| target.eq_ignore_ascii_case(s))
        });
    if active {
        return Err("Turn off Exact states with the Claude Code widget running in the sidebar, then retry removal.".into());
    }
    Ok(())
}

/// Claude Code's hooks were Vijver's own before 0.6 (`vijver.exe hook` in Claude Code's
/// settings): turn the widget's Exact states setting on once, so the widget takes them
/// over (pointing them at its backend) instead of a first `false` leaving them stale.
pub fn adopt_claude_hooks() {
    let config = crate::config::current();
    if config.widgets.get("claude").and_then(|w| w.get("hooks")).is_some() {
        return;
    }
    let Some(path) = claude_settings() else { return };
    let legacy = std::fs::read_to_string(path).is_ok_and(|text| text.to_ascii_lowercase().contains("vijver.exe hook"));
    if legacy {
        log::info!("claude: hooks from Vijver 0.5 found; the Claude Code widget takes them over");
        if let Err(e) = crate::config::set_value("widgets.claude.hooks", toml_edit::value(true)) {
            log::warn!("claude: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_search_includes_programs_and_permissions() {
        assert_eq!(search("  CONTAINERS ").next().unwrap().id, "docker");
        assert_eq!(search("native backend").next().unwrap().id, "claude");
        assert_eq!(search("").count(), WIDGETS.len());
        assert_eq!(search("not a widget").count(), 0);
        for manifest in [include_str!("../../../widgets/claude-code/widget.json"), include_str!("../../../widgets/docker/widget.json")] {
            let manifest: Value = serde_json::from_str(manifest).unwrap();
            let item = known(manifest["id"].as_str().unwrap()).unwrap();
            assert_eq!(item.name, manifest["name"]);
            assert_eq!(update_url(item.id), manifest["updates"]);
        }
    }

    #[test]
    fn removal_waits_only_for_hooks_targeting_this_copy() {
        let dir = crate::paths::TestDir::new();
        let file = dir.join("settings.json");
        let exe = Path::new(r"C:\Widgets\Claude\vijver-claude.exe");
        assert!(check_claude_hooks(&file, exe).is_ok());
        std::fs::write(&file, "{").unwrap();
        assert!(check_claude_hooks(&file, exe).is_err());
        let handlers = |cmd| serde_json::json!({"hooks":{"Stop":[{"hooks":[{"command":cmd}]}]}}).to_string();
        let saved = handlers("C:/widgets/claude/vijver-claude.exe hook");
        std::fs::write(&file, &saved).unwrap();
        assert!(check_claude_hooks(&file, exe).unwrap_err().contains("Exact states"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), saved);
        std::fs::write(&file, handlers("C:/dev/vijver-claude.exe hook")).unwrap();
        assert!(check_claude_hooks(&file, exe).is_ok());
    }
}
