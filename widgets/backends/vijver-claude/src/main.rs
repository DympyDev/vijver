//! The Claude Code widget's backend (vijver-claude.exe). Two ways it runs:
//!
//! - `vijver-claude.exe hook`: Claude Code runs it for each hook event (hooks.rs);
//!   it records the session's state and exits at once.
//! - With no arguments: Vijver runs it beside the widget while the widget is in the
//!   sidebar, in the widget's folder, and talks JSON lines over stdin and stdout
//!   (https://vijver-shell.app/build/widget-api/#programs-and-backends):
//!   - in: `settings` (`recent` hours, `max` sessions, `hooks` on or off) and the
//!     request `open` (`{ id }`);
//!   - out: `state` every few seconds when it changed: `{ available, sessions, counts,
//!     usage, hooks: { installed, current } }`, and the reply to `open` (what it did,
//!     or why not). `usage` is today's tokens (usage.rs), counted every 30 s.
//!
//! The `hooks` setting installs or removes the hooks when it changes. The value last
//! applied is kept in `data\hooks.txt`, so an unchanged setting leaves Claude Code's
//! settings alone, and turning it off only removes this copy's own hooks.

mod hooks;
mod procs;
mod sessions;
mod usage;

use std::io::{BufRead, Write};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use serde_json::{Value, json};

/// How often the transcripts are looked at.
const TICK: Duration = Duration::from_secs(3);
/// How often today's tokens are counted again (a walk over every transcript of today).
const USAGE_EVERY: Duration = Duration::from_secs(30);

fn send(message: Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{message}");
    let _ = out.flush();
}

fn log(message: impl Into<String>) {
    send(json!({ "type": "log", "message": message.into() }));
}

struct Settings {
    recent: f64,
    max: usize,
    hooks: Option<bool>,
}

impl Settings {
    fn from(data: &Value) -> Self {
        let number = |k: &str, default: f64| data[k].as_f64().unwrap_or(default);
        Settings {
            recent: number("recent", 3.0).clamp(0.25, 48.0),
            max: number("max", 4.0).clamp(1.0, 10.0) as usize,
            hooks: data["hooks"].as_bool(),
        }
    }
}

/// The hooks setting last applied (`data\hooks.txt` in the widget's folder).
fn applied() -> Option<bool> {
    std::fs::read_to_string("data/hooks.txt").ok().and_then(|s| s.trim().parse().ok())
}

fn remember(on: bool) {
    let _ = std::fs::create_dir_all("data");
    let _ = std::fs::write("data/hooks.txt", on.to_string());
}

/// Install or remove the hooks when the setting changed since it was last applied, and
/// point hooks of an older copy (or of Vijver itself, from before) at this one.
fn apply_hooks(wanted: Option<bool>) -> Result<(), String> {
    let Some(on) = wanted else { return Ok(()) };
    let before = applied();
    let (installed, current) = hooks::status()?;
    let result = if on && (!installed || !current) {
        hooks::install().map(|()| "installed the hooks in Claude Code's settings")
    } else if !on && (before == Some(true) || current) && installed {
        hooks::uninstall().map(|()| "removed the hooks from Claude Code's settings")
    } else {
        Ok("")
    };
    let done = result?;
    if !done.is_empty() { log(done); }
    remember(on);
    Ok(())
}

fn reply(id: &Value, result: Result<String, String>) {
    match result {
        Ok(r) => send(json!({ "type": "reply", "id": id, "result": r })),
        Err(e) => send(json!({ "type": "reply", "id": id, "error": e })),
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("hook") {
        std::process::exit(hooks::hook_main());
    }
    hooks::prune();

    // Vijver's messages, read on a thread of their own; its end means Vijver let go.
    let (tx, rx) = channel::<Value>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Ok(message) = serde_json::from_str::<Value>(&line)
                && tx.send(message).is_err()
            {
                break;
            }
        }
    });

    let mut settings = Settings::from(&json!({}));
    let mut cache = sessions::Cache::new();
    let mut usage = usage::Usage::new();
    let (mut today, mut by_session) = (usage::Tokens::default(), std::collections::HashMap::new());
    let mut counted: Option<std::time::Instant> = None;
    let mut last: Option<Value> = None;
    let mut hook_error = None;
    loop {
        match rx.recv_timeout(TICK) {
            Ok(message) => match message["type"].as_str() {
                Some("settings") => {
                    settings = Settings::from(&message["data"]);
                    hook_error = apply_hooks(settings.hooks).err();
                    if let Some(e) = &hook_error { log(format!("hooks: {e}")); }
                }
                Some("request") => {
                    let id = &message["id"];
                    match message["method"].as_str() {
                        Some("open") => reply(id, sessions::open(message["params"]["id"].as_str().unwrap_or(""))),
                        other => reply(id, Err(format!("no method {}", other.unwrap_or("")))),
                    }
                    continue;
                }
                _ => continue,
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if counted.is_none_or(|t| t.elapsed() >= USAGE_EVERY)
            && let Some(root) = sessions::projects_dir().filter(|d| d.is_dir())
        {
            (today, by_session) = usage.scan(&root);
            counted = Some(std::time::Instant::now());
        }
        let mut state = sessions::scan(&mut cache, &by_session, Duration::from_secs_f64(settings.recent * 3600.0), settings.max);
        state["usage"] = today.json();
        let status = hooks::status();
        let error = hook_error.as_ref().or(status.as_ref().err()).cloned();
        let (installed, current) = status.unwrap_or_default();
        state["hooks"] = json!({ "installed": installed, "current": current, "error": error });
        if last.as_ref() != Some(&state) {
            send(json!({ "type": "state", "data": state }));
            last = Some(state);
        }
    }
}
