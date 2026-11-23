//! Widget backends (API 3): a helper program a third-party widget declares in its
//! manifest (`"backend": { "program", "args" }`), which Vijver keeps running while the
//! widget is shown and allowed, and talks to in JSON lines.
//!
//! - Runs only after you allowed the widget's permissions, which include the backend's
//!   command line; stops when the widget is hidden or consent is withdrawn; restarts
//!   when the widget's files change (live reload) or after a crash, with back-off
//!   (1, 2, 4 … 30 s), giving up after 5 crashes in a row within 30 s of starting.
//! - Started in the widget's folder, without a window, in a job object that kills it
//!   (and anything it starts) when Vijver exits.
//! - Backend → Vijver (stdout): {"type":"state","data":…} (pushed to the widget page,
//!   kept for pages that load later), {"type":"reply","id":n,"result":…} or with
//!   "error", {"type":"log","message":…}. stderr goes to Vijver's log.
//! - Vijver → backend (stdin): {"type":"settings","data":{…}} at start and on every
//!   change (defaults filled in), {"type":"request","id":n,"method":…,"params":…}.
//!
//! Published: `plugin-backends` (status per widget) and `plugin/<id>` (its state; Tauri
//! event names allow no dots).

use crate::{config, state};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

const NO_WINDOW: u32 = 0x0800_0000;
const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// A run shorter than this counts as a crash in a row.
const QUICK: Duration = Duration::from_secs(30);
const MAX_QUICK_CRASHES: u32 = 5;

type Pending = Arc<Mutex<HashMap<u64, Sender<Result<Value, String>>>>>;

struct Proc {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    pending: Pending,
    /// What it was started for: the widgets revision and its command line.
    key: String,
    started: Instant,
    /// The settings last sent, to send changes only.
    settings: Value,
}

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// "running", "restarting" (waiting to start again) or "failed" (gave up).
    pub status: String,
    pub error: String,
    pub restarts: u32,
}

struct Supervisor {
    running: HashMap<String, Proc>,
    status: HashMap<String, Status>,
    /// Crashes in a row, and when to try again.
    crashes: HashMap<String, (u32, Instant, String)>,
}

static SUP: Mutex<Option<Supervisor>> = Mutex::new(None);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// The job every backend runs in: closing Vijver closes it, which kills them all.
fn job() -> Option<HANDLE> {
    static JOB: OnceLock<Option<isize>> = OnceLock::new();
    JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as _, std::mem::size_of_val(&info) as u32).ok()?;
        Some(job.0 as isize)
    })
    .map(|h| HANDLE(h as *mut _))
}

/// Settings as the widget sees them: saved values, else the manifest's defaults.
fn settings_for(app: &AppHandle, plugin: &super::plugins::Plugin) -> Value {
    let saved = config::current(app).widgets.get(&plugin.id).cloned().unwrap_or_default();
    let mut out = serde_json::Map::new();
    for s in &plugin.settings {
        let Some(key) = s["key"].as_str() else { continue };
        let value = saved.get(key).and_then(|v| serde_json::to_value(v).ok()).unwrap_or_else(|| s["default"].clone());
        out.insert(key.to_string(), value);
    }
    Value::Object(out)
}

fn send(stdin: &Arc<Mutex<ChildStdin>>, message: &Value) -> Result<(), String> {
    let mut w = stdin.lock().unwrap();
    writeln!(w, "{message}").and_then(|_| w.flush()).map_err(|e| format!("backend isn't listening: {e}"))
}

fn start(app: &AppHandle, plugin: &super::plugins::Plugin, key: String) -> Result<Proc, String> {
    let backend = plugin.permissions.backend.as_ref().ok_or("no backend")?;
    let folder = crate::paths::widgets_dir().join(&plugin.folder);
    let local = folder.join(&backend.program);
    let exe = if backend.program.to_ascii_lowercase().ends_with(".exe") && local.is_file() {
        local
    } else {
        super::plugin_api::on_path(&backend.program).ok_or_else(|| format!("{} isn't installed (not found on PATH)", backend.program))?
    };
    let mut child = Command::new(exe)
        .args(&backend.args)
        .current_dir(&folder)
        .env("VIJVER_WIDGET_ID", &plugin.id)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|e| format!("couldn't start {}: {e}", backend.program))?;
    if let Some(job) = job() {
        unsafe {
            let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
        }
    }
    let stdin = Arc::new(Mutex::new(child.stdin.take().ok_or("no stdin")?));
    let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
    let id = plugin.id.clone();

    // stdout: JSON lines.
    let (out, app2, pend, id2) = (child.stdout.take().ok_or("no stdout")?, app.clone(), pending.clone(), id.clone());
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            let Ok(m) = serde_json::from_str::<Value>(line.trim()) else {
                if !line.trim().is_empty() {
                    log::warn!("widget {id2} backend: not JSON: {}", line.chars().take(200).collect::<String>());
                }
                continue;
            };
            match m["type"].as_str() {
                Some("state") => state::publish(&app2, &format!("plugin/{id2}"), &m["data"]),
                Some("reply") => {
                    if let Some(tx) = m["id"].as_u64().and_then(|n| pend.lock().unwrap().remove(&n)) {
                        let _ = tx.send(match m.get("error") {
                            Some(e) if !e.is_null() => Err(e.as_str().map(str::to_string).unwrap_or_else(|| e.to_string())),
                            _ => Ok(m["result"].clone()),
                        });
                    }
                }
                Some("log") => log::info!("widget {id2}: {}", m["message"].as_str().unwrap_or("").chars().take(500).collect::<String>()),
                _ => {}
            }
        }
        // Gone: fail whatever is still waiting.
        for (_, tx) in pend.lock().unwrap().drain() {
            let _ = tx.send(Err("the backend stopped".into()));
        }
    });
    // stderr: to the log (the first 200 lines of a run).
    let (err, id3) = (child.stderr.take().ok_or("no stderr")?, id.clone());
    std::thread::spawn(move || {
        for line in BufReader::new(err).lines().map_while(Result::ok).take(200) {
            log::warn!("widget {id3} backend: {}", line.chars().take(500).collect::<String>());
        }
    });

    let settings = settings_for(app, plugin);
    send(&stdin, &json!({ "type": "settings", "data": settings }))?;
    log::info!("widget {id}: backend started ({})", backend.display());
    Ok(Proc { child, stdin, pending, key, started: Instant::now(), settings })
}

fn stop(id: &str, mut p: Proc) {
    let _ = p.child.kill();
    let _ = p.child.wait();
    for (_, tx) in p.pending.lock().unwrap().drain() {
        let _ = tx.send(Err("the backend stopped".into()));
    }
    log::info!("widget {id}: backend stopped");
}

/// One pass: start what should run, stop what shouldn't, notice crashes.
fn reconcile(app: &AppHandle, sup: &mut Supervisor) {
    let cards = config::current(app).sidebar.cards;
    let revision = super::plugins::revision();
    let wanted: HashMap<String, (super::plugins::Plugin, String)> = super::plugins::all_usable()
        .into_iter()
        .filter(|p| p.consent == "granted" && cards.contains(&p.id))
        .filter_map(|p| {
            let key = format!("{revision}|{}", p.permissions.backend.as_ref()?.display());
            Some((p.id.clone(), (p, key)))
        })
        .collect();

    // Stop the unwanted and the outdated; collect the crashed.
    let ids: Vec<String> = sup.running.keys().cloned().collect();
    for id in ids {
        let outdated = wanted.get(&id).is_none_or(|(_, key)| *key != sup.running[&id].key);
        if outdated {
            if let Some(p) = sup.running.remove(&id) {
                stop(&id, p);
            }
            sup.crashes.remove(&id);
            sup.status.remove(&id);
            continue;
        }
        let exited = sup.running.get_mut(&id).and_then(|p| p.child.try_wait().ok().flatten());
        if let Some(code) = exited {
            let p = sup.running.remove(&id).unwrap();
            let quick = p.started.elapsed() < QUICK;
            let (n, _, _) = sup.crashes.get(&id).cloned().unwrap_or((0, Instant::now(), String::new()));
            let n = if quick { n + 1 } else { 1 };
            let error = format!("stopped with exit code {}", code.code().unwrap_or(-1));
            log::warn!("widget {id}: backend {error}");
            let delay = Duration::from_secs(1u64 << (n - 1).min(5)).min(Duration::from_secs(30));
            sup.crashes.insert(id.clone(), (n, Instant::now() + delay, p.key.clone()));
            let failed = n >= MAX_QUICK_CRASHES;
            sup.status.insert(id.clone(), Status { status: if failed { "failed" } else { "restarting" }.into(), error, restarts: n });
        }
    }
    // Start the wanted that aren't running (after any back-off).
    for (id, (plugin, key)) in &wanted {
        if sup.running.contains_key(id) {
            continue;
        }
        if let Some((n, at, k)) = sup.crashes.get(id) {
            if *k == *key && (*n >= MAX_QUICK_CRASHES || Instant::now() < *at) {
                continue;
            }
        }
        match start(app, plugin, key.clone()) {
            Ok(p) => {
                let restarts = sup.crashes.get(id).map_or(0, |c| c.0);
                sup.running.insert(id.clone(), p);
                sup.status.insert(id.clone(), Status { status: "running".into(), error: String::new(), restarts });
            }
            Err(e) => {
                log::warn!("widget {id}: {e}");
                let n = sup.crashes.get(id).map_or(0, |c| c.0) + 1;
                sup.crashes.insert(id.clone(), (n, Instant::now() + Duration::from_secs(30), key.clone()));
                sup.status.insert(id.clone(), Status { status: if n >= MAX_QUICK_CRASHES { "failed" } else { "restarting" }.into(), error: e, restarts: n });
            }
        }
    }
    // Settings changes go to running backends.
    for (id, p) in sup.running.iter_mut() {
        if let Some((plugin, _)) = wanted.get(id) {
            let now = settings_for(app, plugin);
            if now != p.settings {
                let _ = send(&p.stdin, &json!({ "type": "settings", "data": now }));
                p.settings = now;
            }
        }
    }
    sup.status.retain(|id, _| wanted.contains_key(id));
}

pub fn init(app: &AppHandle) {
    *SUP.lock().unwrap() = Some(Supervisor { running: HashMap::new(), status: HashMap::new(), crashes: HashMap::new() });
    let app = app.clone();
    std::thread::spawn(move || {
        let mut last: Option<HashMap<String, Status>> = None;
        loop {
            let status = {
                let mut guard = SUP.lock().unwrap();
                let sup = guard.as_mut().unwrap();
                reconcile(&app, sup);
                sup.status.clone()
            };
            if last.as_ref() != Some(&status) {
                state::publish(&app, "plugin-backends", &status);
                last = Some(status);
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Call a method on a widget's backend; the reply's result (or its error).
#[tauri::command]
pub async fn plugin_backend_call(id: String, method: String, params: Value) -> Result<Value, String> {
    let (stdin, pending) = {
        let guard = SUP.lock().unwrap();
        let p = guard.as_ref().and_then(|s| s.running.get(&id)).ok_or("the backend isn't running")?;
        (p.stdin.clone(), p.pending.clone())
    };
    let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = channel();
    pending.lock().unwrap().insert(n, tx);
    send(&stdin, &json!({ "type": "request", "id": n, "method": method, "params": params }))?;
    tauri::async_runtime::spawn_blocking(move || match rx.recv_timeout(CALL_TIMEOUT) {
        Ok(r) => r,
        Err(_) => {
            pending.lock().unwrap().remove(&n);
            Err("the backend didn't answer within 30 s".into())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A line from a widget's page (vijver.log) into Vijver's log.
#[tauri::command]
pub fn plugin_log(id: String, message: String) {
    static COUNT: Mutex<Option<(Instant, u32)>> = Mutex::new(None);
    let mut c = COUNT.lock().unwrap();
    let (since, n) = c.get_or_insert((Instant::now(), 0));
    if since.elapsed() > Duration::from_secs(60) {
        *since = Instant::now();
        *n = 0;
    }
    *n += 1;
    if *n <= 200 {
        log::info!("widget {}: {}", id.chars().take(40).collect::<String>(), message.chars().take(500).collect::<String>());
    }
}
