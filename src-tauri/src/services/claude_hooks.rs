//! Exact Claude Code session states through Claude Code hooks.
//!
//! Installing adds one command hook per relevant event to Claude Code's user settings
//! (`%USERPROFILE%\.claude\settings.json`): `<vijver.exe> hook`. Claude Code runs it with
//! the event's JSON on stdin; `vijver.exe hook` (see main.rs) writes the session's
//! state to `%LOCALAPPDATA%\vijver\claude-state\<session id>.json` and exits, printing
//! nothing and always exiting 0, so it can never block or change what Claude does. The
//! Claude Code widget (claude.rs) prefers these states over its inference from the
//! transcript. Works whether Vijver is running or not.
//!
//! Events → state: UserPromptSubmit, PreToolUse, PostToolUse(Failure) → working;
//! PermissionRequest, Notification permission_prompt / elicitation_dialog → approval;
//! Stop, StopFailure, Notification idle_prompt, SessionStart → done; SessionEnd →
//! ended (kept, so the card knows the session isn't open anywhere and may resume it).
//! Each record also lists the processes above the hook (see procs.rs).

use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Events Vijver listens to (all without a matcher: every tool, every notification).
const EVENTS: [&str; 10] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "PostToolUseFailure",
    "Notification",
    "Stop",
    "StopFailure",
    "SessionEnd",
];

pub fn state_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("vijver").join("claude-state"))
}

fn settings_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".claude").join("settings.json"))
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Session ids are UUIDs; anything else isn't used as a file name.
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The state an event puts a session in; None leaves it as it was.
fn state_for(event: &Value) -> Option<&'static str> {
    match event["hook_event_name"].as_str()? {
        "UserPromptSubmit" | "PreToolUse" | "PostToolUse" | "PostToolUseFailure" => Some("working"),
        "PermissionRequest" => Some("approval"),
        "Notification" => match event["notification_type"].as_str() {
            Some("permission_prompt" | "elicitation_dialog") => Some("approval"),
            Some("idle_prompt") => Some("done"),
            _ => None,
        },
        // A stop hook that makes Claude continue: still working.
        "Stop" if event["stop_hook_active"].as_bool() == Some(true) => Some("working"),
        "Stop" | "StopFailure" | "SessionStart" => Some("done"),
        "SessionEnd" => Some("ended"),
        _ => None,
    }
}

/// `vijver.exe hook`: record the state from the event on stdin. Never fails loudly.
pub fn hook_main() -> i32 {
    let mut input = String::new();
    let _ = std::io::stdin().take(1 << 20).read_to_string(&mut input);
    let Ok(event) = serde_json::from_str::<Value>(&input) else { return 0 };
    let (Some(id), Some(state), Some(dir)) = (event["session_id"].as_str(), state_for(&event), state_dir()) else { return 0 };
    if !safe_id(id) {
        return 0;
    }
    let path = dir.join(format!("{id}.json"));
    let _ = std::fs::create_dir_all(&dir);
    // The processes above this hook: the shell Claude Code runs hooks in, Claude Code
    // itself, then whatever hosts it (a terminal, an editor, the Claude desktop app).
    // Lets the card check the session still runs and bring its window to the front.
    let chain: Vec<Value> = super::procs::ancestors(std::process::id(), 10).into_iter().map(|(pid, name)| json!([pid, name])).collect();
    let record = json!({
        "state": state,
        "event": event["hook_event_name"],
        "at": now_ms(),
        "cwd": event["cwd"],
        "processes": chain,
    });
    let _ = std::fs::write(path, record.to_string());
    0
}

/// What the hooks last recorded for a session.
pub struct HookState {
    /// "working", "approval", "done" or "ended".
    pub state: String,
    pub written: SystemTime,
    /// Processes above the hook, nearest first: (pid, exe name).
    pub processes: Vec<(u32, String)>,
}

pub fn read(id: &str) -> Option<HookState> {
    if !safe_id(id) {
        return None;
    }
    let path = state_dir()?.join(format!("{id}.json"));
    let written = std::fs::metadata(&path).ok()?.modified().ok()?;
    let j: Value = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
    let processes = j["processes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p[0].as_u64()? as u32, p[1].as_str()?.to_string())))
        .collect();
    Some(HookState { state: j["state"].as_str()?.to_string(), written, processes })
}

/// A session's hook state and when it was written.
pub fn read_state(id: &str) -> Option<(String, SystemTime)> {
    read(id).map(|h| (h.state, h.written))
}

/// Shells Claude Code runs hooks through; the process above them is Claude Code.
const SHELLS: [&str; 6] = ["bash.exe", "sh.exe", "cmd.exe", "powershell.exe", "pwsh.exe", "conhost.exe"];

/// Claude Code's own process from a recorded chain: the first one that isn't a shell.
pub fn claude_process(chain: &[(u32, String)]) -> Option<&(u32, String)> {
    chain.iter().find(|(_, name)| !SHELLS.iter().any(|s| name.eq_ignore_ascii_case(s)))
}

/// Drop state files of sessions not touched for two days.
pub fn prune() {
    let Some(dir) = state_dir() else { return };
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let old = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|age| age > Duration::from_secs(48 * 3600));
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

// ---------- installing into Claude Code's settings ----------

/// The command Claude Code runs: the exe with forward slashes and no spaces (Windows'
/// short path when it has some), so it works unquoted in Git Bash and PowerShell alike.
fn hook_command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut path = exe.to_string_lossy().into_owned();
    if path.contains(' ') {
        path = short_path(&exe).ok_or("couldn't get a path without spaces for vijver.exe")?;
    }
    Ok(format!("{} hook", path.replace('\\', "/")))
}

fn short_path(p: &std::path::Path) -> Option<String> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetShortPathNameW;
    let long = HSTRING::from(p.as_os_str());
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetShortPathNameW(&long, Some(&mut buf)) } as usize;
    (n > 0 && n < buf.len()).then(|| String::from_utf16_lossy(&buf[..n])).filter(|s| !s.contains(' '))
}

/// Whether a hook handler is one of Vijver's (from any copy of vijver.exe).
fn is_ours(handler: &Value) -> bool {
    handler["command"].as_str().is_some_and(|c| {
        let c = c.to_ascii_lowercase();
        c.contains("vijver") && c.trim_end().ends_with(" hook")
    })
}

fn load_settings() -> Result<(PathBuf, Value), String> {
    let path = settings_path().ok_or("no user profile folder")?;
    let settings = match std::fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => {
            serde_json::from_str(&text).map_err(|e| format!("{} isn't valid JSON ({e}); not touching it", path.display()))?
        }
        _ => json!({}),
    };
    if !settings.is_object() {
        return Err(format!("{} isn't a JSON object; not touching it", path.display()));
    }
    Ok((path, settings))
}

/// Remove Vijver's handlers everywhere, dropping groups and events left empty.
fn strip_ours(settings: &mut Value) {
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else { return };
    for groups in hooks.values_mut() {
        if let Some(list) = groups.as_array_mut() {
            for group in list.iter_mut() {
                if let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                    handlers.retain(|h| !is_ours(h));
                }
            }
            list.retain(|g| g["hooks"].as_array().is_none_or(|h| !h.is_empty()));
        }
    }
    hooks.retain(|_, groups| groups.as_array().is_none_or(|l| !l.is_empty()));
    if hooks.is_empty() {
        settings.as_object_mut().map(|o| o.remove("hooks"));
    }
}

fn save_settings(path: &PathBuf, settings: &Value) -> Result<(), String> {
    // Keep the user's version once, before Vijver first changes it.
    let backup = path.with_extension("json.vijver-backup");
    if path.exists() && !backup.exists() {
        std::fs::copy(path, &backup).map_err(|e| format!("couldn't back up {}: {e}", path.display()))?;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(path, text + "\n").map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HooksStatus {
    /// Any Vijver hook is in the settings.
    pub installed: bool,
    /// They run this copy of vijver.exe.
    pub current: bool,
    pub settings_path: String,
    pub command: String,
}

#[tauri::command]
pub fn claude_hooks_status() -> Result<HooksStatus, String> {
    let (path, settings) = load_settings()?;
    let command = hook_command()?;
    let ours: Vec<String> = settings["hooks"]
        .as_object()
        .into_iter()
        .flat_map(|h| h.values())
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|g| g["hooks"].as_array())
        .flatten()
        .filter(|h| is_ours(h))
        .filter_map(|h| h["command"].as_str().map(str::to_string))
        .collect();
    Ok(HooksStatus {
        installed: !ours.is_empty(),
        current: !ours.is_empty() && ours.iter().all(|c| c.eq_ignore_ascii_case(&command)),
        settings_path: path.display().to_string(),
        command,
    })
}

#[tauri::command]
pub fn claude_hooks_install() -> Result<(), String> {
    let (path, mut settings) = load_settings()?;
    let command = hook_command()?;
    strip_ours(&mut settings);
    let obj = settings.as_object_mut().ok_or("settings aren't an object")?;
    let hooks = obj.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or("\"hooks\" in Claude Code's settings isn't an object; not touching it")?;
    for event in EVENTS {
        let groups = hooks.entry(event).or_insert_with(|| json!([]));
        let groups = groups.as_array_mut().ok_or_else(|| format!("hooks.{event} isn't a list; not touching it"))?;
        // In the background (async), so Claude never waits on Vijver.
        groups.push(json!({ "hooks": [{ "type": "command", "command": command, "async": true, "timeout": 10 }] }));
    }
    save_settings(&path, &settings)?;
    log::info!("claude: hooks installed in {}", path.display());
    Ok(())
}

#[tauri::command]
pub fn claude_hooks_uninstall() -> Result<(), String> {
    let (path, mut settings) = load_settings()?;
    strip_ours(&mut settings);
    save_settings(&path, &settings)?;
    log::info!("claude: hooks removed from {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_keeps_other_hooks_and_strips_cleanly() {
        let mut s = json!({
            "theme": "dark",
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "notify-send done" }] }] }
        });
        let ours = json!({ "hooks": [{ "type": "command", "command": "C:/x/vijver.exe hook" }] });
        s["hooks"]["Stop"].as_array_mut().unwrap().push(ours.clone());
        s["hooks"]["PreToolUse"] = json!([ours]);
        strip_ours(&mut s);
        assert_eq!(s["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert!(s["hooks"].get("PreToolUse").is_none());
        assert_eq!(s["theme"], "dark");
        let mut only = json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "C:/x/vijver.exe hook" }] }] } });
        strip_ours(&mut only);
        assert!(only.get("hooks").is_none());
    }

    #[test]
    fn events_map_to_states() {
        let e = |v: Value| state_for(&v);
        assert_eq!(e(json!({"hook_event_name": "PermissionRequest"})), Some("approval"));
        assert_eq!(e(json!({"hook_event_name": "Notification", "notification_type": "permission_prompt"})), Some("approval"));
        assert_eq!(e(json!({"hook_event_name": "Notification", "notification_type": "idle_prompt"})), Some("done"));
        assert_eq!(e(json!({"hook_event_name": "Notification", "notification_type": "auth_success"})), None);
        assert_eq!(e(json!({"hook_event_name": "Stop", "stop_hook_active": true})), Some("working"));
        assert_eq!(e(json!({"hook_event_name": "Stop"})), Some("done"));
        assert_eq!(e(json!({"hook_event_name": "PostToolUse"})), Some("working"));
        assert_eq!(e(json!({"hook_event_name": "SessionEnd"})), Some("ended"));
        assert!(!safe_id("../../evil"));
        assert!(safe_id("ade6aa3d-0e10-404b-af86-8a853a99d33c"));
    }
}
