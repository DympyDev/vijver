//! Exact Claude Code session states through Claude Code hooks.
//!
//! Installing adds one command hook per relevant event to Claude Code's user settings
//! (`%USERPROFILE%\.claude\settings.json`): `<vijver-claude.exe> hook`. Claude Code runs
//! it with the event's JSON on stdin; `hook` writes the session's state to
//! `%LOCALAPPDATA%\vijver\claude-state\<session id>.json` and exits, printing nothing
//! and always exiting 0, so it can never block or change what Claude does. It's in the
//! background (`async`), so Claude never waits for it. The sessions (sessions.rs)
//! prefer these states over their inference from the transcript.
//!
//! Before this widget left Vijver, Vijver itself was the hook (`vijver.exe hook`);
//! installing replaces those handlers with this exe's.
//!
//! Events → state: UserPromptSubmit, PreToolUse, PostToolUse(Failure) → working;
//! PermissionRequest, Notification permission_prompt / elicitation_dialog → approval;
//! Stop, StopFailure, Notification idle_prompt, SessionStart → done; SessionEnd →
//! ended (kept, so the card knows the session isn't open anywhere and may resume it).
//! Each record also lists the processes above the hook.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// Events listened to (all without a matcher: every tool, every notification).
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
pub fn safe_id(id: &str) -> bool {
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

/// `vijver-claude.exe hook`: record the state from the event on stdin. Never fails loudly.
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
    let chain: Vec<Value> = crate::procs::ancestors(std::process::id(), 10).into_iter().map(|(pid, name)| json!([pid, name])).collect();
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

/// The command Claude Code runs: this exe with forward slashes and no spaces (Windows'
/// short path when it has some), so it works unquoted in Git Bash and PowerShell alike.
fn hook_command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut path = exe.to_string_lossy().into_owned();
    if path.contains(' ') {
        path = short_path(&exe).ok_or("couldn't get a path without spaces for vijver-claude.exe")?;
    }
    Ok(format!("{} hook", path.replace('\\', "/")))
}

fn short_path(p: &std::path::Path) -> Option<String> {
    use windows::Win32::Storage::FileSystem::GetShortPathNameW;
    use windows::core::HSTRING;
    let long = HSTRING::from(p.as_os_str());
    let mut buf = vec![0u16; 1024];
    // SAFETY: a buffer of the length given.
    let n = unsafe { GetShortPathNameW(&long, Some(&mut buf)) } as usize;
    (n > 0 && n < buf.len()).then(|| String::from_utf16_lossy(&buf[..n])).filter(|s| !s.contains(' '))
}

/// Whether a hook handler is ours: this widget's (`vijver-claude.exe hook`, from any
/// copy) or Vijver's own from before (`vijver.exe hook`).
fn is_ours(handler: &Value, current: &str, migrate: bool) -> bool {
    let Some(command) = handler["command"].as_str() else { return false };
    let command = command.trim().replace('\\', "/");
    if command.eq_ignore_ascii_case(current) {
        return true;
    }
    let Some(path) = command.strip_suffix(" hook") else { return false };
    let quoted = path.strip_prefix('"').and_then(|p| p.strip_suffix('"'));
    if quoted.is_none() && path.contains(char::is_whitespace) { return false; }
    let path = quoted.unwrap_or(path);
    if format!("{path} hook").eq_ignore_ascii_case(current) { return true; }
    // Only migrate a standalone invocation of a known executable. Never remove
    // another installation's handler when the current copy is switched off.
    if !migrate || path.contains(['"', '&', '|', ';']) || !Path::new(path).is_absolute() {
        return false;
    }
    matches!(path.rsplit('/').next().unwrap_or("").to_ascii_lowercase().as_str(), "vijver.exe" | "vijver-claude.exe")
}

fn read_original(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Couldn't read {} ({e}). Settings unchanged.", path.display())),
    }
}

fn load_settings() -> Result<(PathBuf, Option<String>, Value), String> {
    let path = settings_path().ok_or("no user profile folder")?;
    let original = read_original(&path)?;
    let settings = match &original {
        Some(text) => serde_json::from_str(text)
            .map_err(|e| format!("{} isn't valid JSON ({e}). Settings unchanged.", path.display()))?,
        None => json!({}),
    };
    if !settings.is_object() {
        return Err(format!("{} isn't a JSON object. Settings unchanged.", path.display()));
    }
    Ok((path, original, settings))
}

/// Remove our handlers everywhere, dropping groups and events left empty.
fn strip_ours(settings: &mut Value, current: &str, migrate: bool) {
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else { return };
    let mut empty_events = Vec::new();
    for (event, groups) in hooks.iter_mut() {
        let Some(list) = groups.as_array_mut() else { continue };
        if list.is_empty() { continue; }
        list.retain_mut(|group| {
            let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let existing = handlers.len();
            handlers.retain(|h| !is_ours(h, current, migrate));
            existing == 0 || !handlers.is_empty()
        });
        if list.is_empty() { empty_events.push(event.clone()); }
    }
    for event in empty_events { hooks.remove(&event); }
    if hooks.is_empty() {
        settings.as_object_mut().map(|o| o.remove("hooks"));
    }
}

fn replace(path: &Path, text: &str, overwrite: bool) -> std::io::Result<()> {
    use std::io::Write;
    use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MOVEFILE_REPLACE_EXISTING, MoveFileExW};
    use windows::core::HSTRING;
    let tmp = path.with_extension(format!("vijver-{}-{}.tmp", std::process::id(), now_ms()));
    let mut file = std::fs::File::create_new(&tmp)?;
    let result = file.write_all(text.as_bytes()).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| {
        let flags = if overwrite { MOVEFILE_REPLACE_EXISTING } else { MOVE_FILE_FLAGS(0) };
        // SAFETY: both owned paths remain alive for the call.
        unsafe { MoveFileExW(&HSTRING::from(tmp.as_path()), &HSTRING::from(path), flags) }
            .map_err(std::io::Error::other)
    });
    if result.is_err() { let _ = std::fs::remove_file(tmp); }
    result
}

fn save_settings(path: &Path, original: Option<String>, settings: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())? + "\n";
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if read_original(path)? != original {
        return Err("Claude Code settings changed during the edit. Try again.".into());
    }
    if let Some(previous) = &original {
        let first = path.with_extension("json.vijver-backup");
        if !first.try_exists().map_err(|e| e.to_string())? {
            replace(&first, previous, false).map_err(|e| format!("Can't back up settings: {e}"))?;
        }
        replace(&path.with_extension("json.vijver-previous"), previous, true)
            .map_err(|e| format!("Can't back up settings: {e}"))?;
    }
    if read_original(path)? != original {
        return Err("Claude Code settings changed during the edit. Try again.".into());
    }
    replace(path, &text, original.is_some()).map_err(|e| format!("Can't save settings: {e}"))
}

/// Whether our hooks are in Claude Code's settings, and whether they all run this exe.
pub fn status() -> Result<(bool, bool), String> {
    let (_, _, settings) = load_settings()?;
    let command = hook_command()?;
    let ours: Vec<String> = settings["hooks"]
        .as_object()
        .into_iter()
        .flat_map(|h| h.values())
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|g| g["hooks"].as_array())
        .flatten()
        .filter(|h| is_ours(h, &command, true))
        .filter_map(|h| h["command"].as_str().map(str::to_string))
        .collect();
    Ok((!ours.is_empty(), !ours.is_empty() && ours.iter().all(|c| c.eq_ignore_ascii_case(&command))))
}

pub fn install() -> Result<(), String> {
    let (path, original, mut settings) = load_settings()?;
    let command = hook_command()?;
    strip_ours(&mut settings, &command, true);
    let obj = settings.as_object_mut().ok_or("settings aren't an object")?;
    let hooks = obj.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or("\"hooks\" in Claude Code's settings isn't an object; not touching it")?;
    for event in EVENTS {
        let groups = hooks.entry(event).or_insert_with(|| json!([]));
        let groups = groups.as_array_mut().ok_or_else(|| format!("hooks.{event} isn't a list; not touching it"))?;
        groups.push(json!({ "hooks": [{ "type": "command", "command": command, "async": true, "timeout": 10 }] }));
    }
    save_settings(&path, original, &settings)
}

pub fn uninstall() -> Result<(), String> {
    let (path, original, mut settings) = load_settings()?;
    let before = settings.clone();
    strip_ours(&mut settings, &hook_command()?, false);
    if before == settings { return Ok(()); }
    save_settings(&path, original, &settings)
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
        let old = json!({ "hooks": [{ "type": "command", "command": "C:/x/vijver.exe hook" }] });
        let new = json!({ "hooks": [{ "type": "command", "command": "C:/Users/me/AppData/Roaming/vijver/widgets/claude/vijver-claude.exe hook" }] });
        s["hooks"]["Stop"].as_array_mut().unwrap().push(old.clone());
        s["hooks"]["PreToolUse"] = json!([old, new]);
        strip_ours(&mut s, "C:/current/vijver-claude.exe hook", true);
        assert_eq!(s["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert!(s["hooks"].get("PreToolUse").is_none());
        assert_eq!(s["theme"], "dark");
    }

    #[test]
    fn exact_names_and_uninstall_ownership() {
        let current = "C:/me/vijver-claude.exe hook";
        let handler = |s: &str| json!({"command":s});
        assert!(is_ours(&handler(current), current, false));
        assert!(!is_ours(&handler("C:/tools/vijver-reports.exe hook"), current, true));
        assert!(!is_ours(&handler("C:/other/vijver-claude.exe hook"), current, false));
        assert!(!is_ours(&handler("C:/vijver/custom.exe hook"), current, true));
        assert!(!is_ours(&handler("C:/tools/other.exe C:/vijver.exe hook"), current, true));
        let mut settings = json!({"hooks":{"Stop":[{"hooks":[]},{"hooks":[handler(current)]}],"Other":[]}});
        strip_ours(&mut settings, current, false);
        assert_eq!(settings, json!({"hooks":{"Stop":[{"hooks":[]}],"Other":[]}}));
    }

    #[test]
    fn unreadable_settings_and_concurrent_changes_survive() {
        let dir = std::env::temp_dir().join(format!("vijver-hooks-{}-{}", std::process::id(), now_ms()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.json");
        assert_eq!(read_original(&path).unwrap(), None);
        std::fs::write(&path, [255, 254, 123, 0, 125, 0]).unwrap();
        assert!(read_original(&path).is_err());
        assert!(save_settings(&path, None, &json!({})).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), [255, 254, 123, 0, 125, 0]);
        std::fs::write(&path, "{}").unwrap();
        save_settings(&path, Some("{}".into()), &json!({"next":1})).unwrap();
        let next = read_original(&path).unwrap().unwrap();
        save_settings(&path, Some(next.clone()), &json!({"next":2})).unwrap();
        assert_eq!(read_original(&path.with_extension("json.vijver-backup")).unwrap().unwrap(), "{}");
        assert_eq!(read_original(&path.with_extension("json.vijver-previous")).unwrap().unwrap(), next);
        std::fs::write(&path, r#"{"user":1}"#).unwrap();
        assert!(save_settings(&path, Some(next), &json!({})).is_err());
        assert_eq!(read_original(&path).unwrap().unwrap(), r#"{"user":1}"#);
        std::fs::remove_dir_all(dir).unwrap();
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
        assert_eq!(e(json!({"hook_event_name": "SessionEnd"})), Some("ended"));
        assert!(!safe_id("../../evil"));
        assert!(safe_id("ade6aa3d-0e10-404b-af86-8a853a99d33c"));
    }
}
