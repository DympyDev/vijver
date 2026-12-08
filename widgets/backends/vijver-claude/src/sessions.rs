//! Claude Code sessions: which were active recently and what they're doing, read from
//! Claude Code's own transcripts (`~/.claude/projects/<project>/<session>.jsonl`).
//! Only the tail of a changed file is read (transcripts get large); nothing is sent
//! anywhere, and only a session's title, project, branch and state reach the widget.
//!
//! State comes from the newest message: a user message (a prompt or a tool result)
//! means Claude is working; an assistant message that asked for a tool means a tool is
//! running, or, once the file has been quiet for a while, that it waits for your
//! approval; an assistant message that ended its turn means it's your turn.
//!
//! With the hooks installed (hooks.rs) the state comes from them instead, exactly,
//! including permission prompts ("approval"). A hook state counts while it's at least
//! as new as the transcript; sessions that ended are left out.
//!
//! Each session also says the model it last used, its tokens today (usage.rs), and its
//! sub-agents that run: those in `<session>/subagents` whose `.meta.json` isn't
//! `finished` and whose transcript moved in the last 15 minutes.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::usage::Tokens;
use crate::{hooks, procs};

/// How much of a transcript's end is read; the newest records are always in there.
const TAIL: u64 = 256 * 1024;
/// A tool call quiet for longer than this is probably waiting for approval.
const TOOL_QUIET: Duration = Duration::from_secs(25);
/// Sessions quiet for longer than this are idle, whatever their last state.
const IDLE: Duration = Duration::from_secs(15 * 60);

/// What a transcript's tail says, cached per file until it changes.
#[derive(Clone, Default, PartialEq)]
pub struct Parsed {
    title: String,
    prompt: String,
    cwd: String,
    branch: String,
    /// "user", "tool_use", "end_turn" (or another final stop reason).
    last: String,
    /// Where the session runs: "cli", "claude-desktop", an editor…
    entrypoint: String,
    /// The model of Claude's newest reply.
    model: String,
}

/// How many sessions `scan` looks at for its counts (the newest), whatever `max` lists.
const COUNTED: usize = 40;

pub fn projects_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".claude").join("projects"))
}

fn ms(t: SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn read_tail(path: &Path) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(TAIL);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::with_capacity((len - start) as usize);
    f.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    // Drop the first, probably partial, line when starting mid-file.
    Some(if start > 0 { text.split_once('\n').map(|(_, rest)| rest.to_string()).unwrap_or_default() } else { text })
}

fn parse(text: &str) -> Parsed {
    let mut p = Parsed::default();
    // Newest first; stop once everything is known.
    for line in text.lines().rev() {
        let Ok(j) = serde_json::from_str::<Value>(line) else { continue };
        let s = |k: &str| j[k].as_str().unwrap_or("").to_string();
        match j["type"].as_str() {
            Some("custom-title") if p.title.is_empty() => p.title = s("customTitle"),
            Some("last-prompt") if p.prompt.is_empty() => p.prompt = s("lastPrompt"),
            Some(kind @ ("user" | "assistant")) if j["isSidechain"].as_bool() != Some(true) => {
                if p.last.is_empty() {
                    p.last = if kind == "user" {
                        "user".into()
                    } else {
                        match j["message"]["stop_reason"].as_str() {
                            Some("tool_use") => "tool_use".into(),
                            Some(_) => "end_turn".into(),
                            // Still streaming.
                            None => "user".into(),
                        }
                    };
                }
                if p.cwd.is_empty() {
                    p.cwd = s("cwd");
                    p.branch = s("gitBranch");
                    p.entrypoint = s("entrypoint");
                }
                if p.model.is_empty() && kind == "assistant" {
                    p.model = j["message"]["model"].as_str().filter(|m| !m.starts_with('<')).unwrap_or("").to_string();
                }
            }
            _ => {}
        }
        if !p.title.is_empty() && !p.prompt.is_empty() && !p.last.is_empty() && !p.cwd.is_empty() && !p.model.is_empty() {
            break;
        }
    }
    p
}

fn one_line(s: &str, max: usize) -> String {
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > max { format!("{}…", flat.chars().take(max - 1).collect::<String>()) } else { flat }
}

/// Transcripts seen, by file: when they were last read, how long, what they said.
pub type Cache = HashMap<PathBuf, (SystemTime, u64, Parsed)>;

/// The sub-agents of the session in `transcript` that run now: `{ type, description }`.
fn running_agents(transcript: &Path, now: SystemTime) -> Vec<Value> {
    let dir = transcript.with_extension("").join("subagents");
    let mut agents: Vec<(SystemTime, Value)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().is_none_or(|x| x != "jsonl") {
                return None;
            }
            // Its transcript moved lately (cheap), then its meta says it isn't done.
            let modified = e.metadata().ok()?.modified().ok()?;
            if now.duration_since(modified).unwrap_or_default() > IDLE {
                return None;
            }
            let meta: Value = serde_json::from_str(&std::fs::read_to_string(path.with_extension("meta.json")).ok()?).ok()?;
            if meta["finished"].as_bool() == Some(true) {
                return None;
            }
            let kind = meta["agentType"].as_str().filter(|t| !t.is_empty()).unwrap_or("agent");
            Some((modified, json!({ "type": kind, "description": one_line(meta["description"].as_str().unwrap_or(""), 80) })))
        })
        .collect();
    agents.sort_by_key(|a| std::cmp::Reverse(a.0));
    agents.into_iter().map(|a| a.1).collect()
}

/// `{ available, sessions, counts }`: sessions written to within `recent`, newest first,
/// at most `max`; `counts` (`working`, `waiting`, `agents` running) over all of them.
/// `tokens` is each session's today (usage.rs).
pub fn scan(cache: &mut Cache, tokens: &HashMap<String, Tokens>, recent: Duration, max: usize) -> Value {
    let Some(root) = projects_dir().filter(|d| d.is_dir()) else {
        return json!({ "available": false, "sessions": [], "counts": { "working": 0, "waiting": 0, "agents": 0 } });
    };
    let now = SystemTime::now();
    let mut files: Vec<(PathBuf, SystemTime, u64)> = std::fs::read_dir(&root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .flat_map(|project| std::fs::read_dir(project.path()).into_iter().flatten().flatten())
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            let modified = meta.modified().ok()?;
            (now.duration_since(modified).unwrap_or_default() <= recent).then(|| (e.path(), modified, meta.len()))
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.1));
    files.truncate(COUNTED);
    cache.retain(|p, _| files.iter().any(|f| &f.0 == p));

    let sessions: Vec<Value> = files
        .into_iter()
        .filter_map(|(path, modified, len)| {
            let fresh = matches!(cache.get(&path), Some((m, l, _)) if *m == modified && *l == len);
            if !fresh {
                let parsed = parse(&read_tail(&path)?);
                cache.insert(path.clone(), (modified, len, parsed));
            }
            let p = &cache.get(&path)?.2;
            if p.last.is_empty() {
                return None; // nothing said yet
            }
            let id = path.file_stem()?.to_string_lossy().into_owned();
            let quiet = now.duration_since(modified).unwrap_or_default();
            // A hook state counts when it's no older than the transcript's last write (with
            // a little slack: the hook and the transcript write at about the same time).
            let hook = hooks::read(&id).filter(|h| h.written + Duration::from_secs(10) >= modified);
            if hook.as_ref().is_some_and(|h| h.state == "ended") {
                return None; // closed
            }
            let (state, exact) = match &hook {
                Some(h) => {
                    let since = now.duration_since(h.written).unwrap_or_default().min(quiet);
                    let s = match h.state.as_str() {
                        "approval" => "approval",
                        "done" => "done",
                        _ if since > IDLE => "idle",
                        _ => "working",
                    };
                    (s, true)
                }
                None => {
                    let s = match p.last.as_str() {
                        "end_turn" => "done",
                        _ if quiet > IDLE => "idle",
                        "tool_use" => "tool",
                        _ => "working",
                    };
                    // A tool call that's still streaming its own output keeps the file busy.
                    (if s == "tool" && quiet < TOOL_QUIET { "working" } else { s }, false)
                }
            };
            let project = Path::new(&p.cwd).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let title = [p.title.as_str(), p.prompt.as_str(), project.as_str()].into_iter().find(|t| !t.trim().is_empty()).unwrap_or("Session");
            let agents = if state == "idle" { Vec::new() } else { running_agents(&path, now) };
            Some(json!({
                "id": id,
                "title": one_line(title, 80),
                "project": project,
                "branch": p.branch,
                "state": state,
                "updated": ms(modified),
                "exact": exact,
                "model": p.model,
                "tokens": tokens.get(&id).copied().unwrap_or_default().json(),
                "agents": agents,
            }))
        })
        .collect();
    let count = |states: &[&str]| sessions.iter().filter(|s| s["state"].as_str().is_some_and(|st| states.contains(&st))).count();
    let counts = json!({
        "working": count(&["working"]),
        // As the card's badge always counted them: your turn, an approval, or a tool that
        // may be waiting for one.
        "waiting": count(&["done", "tool", "approval"]),
        "agents": sessions.iter().map(|s| s["agents"].as_array().map_or(0, Vec::len)).sum::<usize>(),
    });
    let listed: Vec<Value> = sessions.into_iter().take(max).collect();
    json!({ "available": true, "sessions": listed, "counts": counts })
}

// ---------- opening a session ----------

fn find_transcript(id: &str) -> Option<PathBuf> {
    let file = format!("{id}.jsonl");
    std::fs::read_dir(projects_dir()?).ok()?.flatten().map(|d| d.path().join(&file)).find(|p| p.is_file())
}

/// The Claude desktop app's main window (the claude.exe that owns one).
fn desktop_window() -> Option<isize> {
    procs::table().into_iter().filter(|(_, (_, name))| name.eq_ignore_ascii_case("claude.exe")).find_map(|(pid, _)| procs::main_window(pid))
}

/// A new terminal in the session's folder running `claude --resume <id>` (Windows
/// Terminal when it's there, a console window otherwise).
fn resume_in_terminal(id: &str, cwd: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let dir = Some(PathBuf::from(cwd)).filter(|d| d.is_dir()).or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from)).ok_or("no folder to start in")?;
    let wt = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Microsoft\\WindowsApps\\wt.exe")).filter(|p| p.exists());
    let result = match wt {
        Some(wt) => std::process::Command::new(wt).arg("-d").arg(&dir).args(["cmd", "/k", "claude", "--resume", id]).spawn(),
        // `start` opens a console window of its own; the cmd running it stays hidden.
        None => std::process::Command::new("cmd")
            .args(["/c", "start", "", "/D"])
            .arg(&dir)
            .args(["cmd", "/k", "claude", "--resume", id])
            .creation_flags(0x0800_0000)
            .spawn(),
    };
    result.map(|_| ()).map_err(|e| format!("couldn't open a terminal: {e}"))
}

/// Open a session from the card:
/// - still running (per the hooks): bring the window hosting it to the front (its
///   terminal, editor or the Claude desktop app);
/// - not running: desktop sessions bring up the Claude app (no link opens a specific
///   session there); other sessions resume in a new terminal, but only when the hooks
///   say they aren't open anywhere, since two processes on one session lose messages.
pub fn open(id: &str) -> Result<String, String> {
    if !hooks::safe_id(id) {
        return Err("not a session id".into());
    }
    let path = find_transcript(id).ok_or("session not found")?;
    let p = parse(&read_tail(&path).ok_or("can't read the session")?);
    let desktop = p.entrypoint == "claude-desktop";
    let hook = hooks::read(id);
    if let Some(h) = &hook {
        let table = procs::table();
        let alive = |pid: u32, name: &str| table.get(&pid).is_some_and(|(_, n)| n.eq_ignore_ascii_case(name));
        let running = h.state != "ended" && hooks::claude_process(&h.processes).is_some_and(|(pid, name)| alive(*pid, name));
        if running {
            // From Claude Code's own process up: the first live one with a window.
            let from = hooks::claude_process(&h.processes).and_then(|c| h.processes.iter().position(|x| x == c)).unwrap_or(0);
            let window = h.processes[from..].iter().filter(|(pid, name)| alive(*pid, name)).find_map(|(pid, _)| procs::main_window(*pid));
            return match window.or_else(|| desktop.then(desktop_window).flatten()) {
                Some(w) => {
                    procs::foreground(w);
                    Ok("focused".into())
                }
                None => Err("It's running, but its window wasn't found".into()),
            };
        }
    }
    if desktop {
        let w = desktop_window().ok_or("The Claude app isn't open")?;
        procs::foreground(w);
        return Ok("desktop".into());
    }
    if hook.is_none() {
        return Err("Turn on Exact states in its settings, so it can tell the session isn't open elsewhere".into());
    }
    resume_in_terminal(id, &p.cwd)?;
    Ok("resumed".into())
}
