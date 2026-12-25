//! Widget programs and backends (API 3), for TSX widgets, with the widget side over
//! NSH's host channel (`widgets.rs` wires it):
//!
//! - `await host.call("exec", { program, args })` → `{ code, stdout, stderr, timedOut }`:
//!   a program in the manifest's `permissions.exec` (a name on PATH or an absolute .exe),
//!   no shell, no window, at most 30 s, output capped; only after you allowed it.
//! - A `"backend": { "program", "args" }` runs while the widget is in the sidebar and
//!   allowed, in its folder, without a window, in a job object that ends it with
//!   Vijver; it restarts when the widget's files change (`widget_watch`) and after a
//!   crash (1, 2, 4 … 30 s), and gives up after 5 quick crashes in a row. JSON
//!   lines (the site's Widget API page): `{"type":"state","data":…}` reaches the widget as
//!   `host.on("backend", …)`; `await host.call("backend.call", { method, params })`
//!   sends `{"type":"request",…}` and resolves with its `reply`; settings go to it at
//!   start and on every change.
//!
//! Published: `widget-backends` (status per widget).

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};

use crate::hub as state;
use crate::widgets::{Asks, Consent, Consents};

const NO_WINDOW: u32 = 0x0800_0000;
/// Most a program's output may be (more is cut off).
const OUTPUT_MAX: usize = 2 * 1024 * 1024;
const EXEC_TIMEOUT: Duration = Duration::from_secs(30);
const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// A run shorter than this counts as a crash in a row.
const QUICK: Duration = Duration::from_secs(30);
const MAX_QUICK_CRASHES: u32 = 5;

/// A widget the sidebar shows, with its folder and manifest, if you allowed it.
fn allowed(name: &str) -> Result<(PathBuf, Value), String> {
    let (dir, manifest) = crate::widgets::locate(name).ok_or("no such widget")?;
    let consents = state::get::<Consents>("widget-consents").unwrap_or_default();
    if crate::widgets::consent_of(name, &manifest, &consents) != Consent::Granted {
        return Err("allow this widget's permissions in Settings first".into());
    }
    Ok((dir, manifest))
}

// ---------- exec ----------

/// A program on PATH (`<name>.exe`).
fn on_path(name: &str) -> Option<PathBuf> {
    let file = if name.to_ascii_lowercase().ends_with(".exe") { name.to_string() } else { format!("{name}.exe") };
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(&file)).find(|p| p.is_file())
}

/// The program to start, if the widget may run `program`.
fn resolve(program: &str, allow: &[String]) -> Result<PathBuf, String> {
    let norm = |s: &str| s.replace('\\', "/").to_ascii_lowercase();
    let wanted = norm(program);
    for entry in allow {
        let e = norm(entry);
        let bare = |s: &str| s.trim_end_matches(".exe").to_string();
        if std::path::Path::new(entry).is_absolute() {
            if e == wanted {
                return Ok(PathBuf::from(entry));
            }
        } else if bare(&e) == bare(&wanted) {
            return on_path(entry).ok_or_else(|| format!("{entry} isn't installed (not found on PATH)"));
        }
    }
    Err(format!("{program} isn't in this widget's permissions.exec"))
}

/// Run an allowed program with arguments (no shell, no window), for at most 30 s.
/// Blocking: run it on a thread.
pub fn exec(name: &str, program: &str, args: &[String]) -> Result<Value, String> {
    let (_, manifest) = allowed(name)?;
    if args.len() > 64 || args.iter().any(|a| a.len() > 4096 || a.contains('\0')) {
        return Err("too many or too long arguments".into());
    }
    let exe = resolve(program, &Asks::of(&manifest).exec)?;
    let mut child = Command::new(&exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|e| format!("couldn't start {program}: {e}"))?;
    // Read both pipes while waiting, so a chatty program can't block on a full pipe.
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.by_ref().take(OUTPUT_MAX as u64).read_to_end(&mut buf);
                let _ = std::io::copy(&mut p, &mut std::io::sink()); // drain the rest
            }
            String::from_utf8_lossy(&buf).into_owned()
        })
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err = read(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let deadline = Instant::now() + EXEC_TIMEOUT;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                timed_out = true;
                break child.wait().ok();
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(30)),
            Err(e) => return Err(e.to_string()),
        }
    };
    Ok(json!({
        "code": status.and_then(|s| s.code()).unwrap_or(-1),
        "stdout": out.join().unwrap_or_default(),
        "stderr": err.join().unwrap_or_default(),
        "timedOut": timed_out,
    }))
}

// ---------- backends ----------

type Pending = Arc<Mutex<HashMap<u64, Sender<Result<Value, String>>>>>;

#[derive(Clone, PartialEq, Debug)]
struct BackendKey {
    dir: PathBuf,
    program: String,
    args: Vec<String>,
    generation: u64,
    revision: u64,
}

impl BackendKey {
    fn new(name: &str, dir: PathBuf, manifest: &Value, files: &super::widget_watch::WidgetFiles) -> Option<Self> {
        let (program, args) = backend_of(manifest)?;
        Some(Self { dir, program, args, generation: files.of(name), revision: super::widget_install::revision(name) })
    }
}

struct Proc {
    child: Child,
    stdin: Outbox,
    pending: Pending,
    key: BackendKey,
    started: Instant,
    /// The settings last sent, to send changes only.
    settings: Value,
}

/// A backend's state, for the card ("failed": it gave up).
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Status {
    /// "running", "restarting" (waiting to start again) or "failed" (gave up).
    pub status: String,
    pub error: String,
    pub restarts: u32,
}

/// Every widget's backend status by widget name, published as `widget-backends`.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Statuses(pub BTreeMap<String, Status>);

#[derive(Default)]
struct Supervisor {
    running: HashMap<String, Proc>,
    status: BTreeMap<String, Status>,
    /// Crashes in a row, when to try again, and for which command line.
    crashes: HashMap<String, (u32, Instant, BackendKey)>,
}

static SUP: Mutex<Option<Supervisor>> = Mutex::new(None);
// Reconcile drops SUP while starting and stopping children. Serialize the whole
// pass with folder changes so an in-flight start or exit wake can't race a swap.
static LIFECYCLE: Mutex<()> = Mutex::new(());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// The job every backend runs in: closing Vijver closes it, which ends them all.
fn job() -> Option<HANDLE> {
    static JOB: OnceLock<Option<isize>> = OnceLock::new();
    JOB.get_or_init(|| {
        // SAFETY: a job object of our own, with an info struct of the size we pass.
        unsafe {
            let job = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as _, std::mem::size_of_val(&info) as u32).ok()?;
            Some(job.0 as isize)
        }
    })
    .map(|h| HANDLE(h as *mut _))
}

/// Settings as the widget sees them: saved values, else the manifest's defaults.
fn settings_for(name: &str, manifest: &Value) -> Value {
    let saved = crate::config::with(|c| c.widgets.get(name).cloned()).unwrap_or_default();
    let mut out = serde_json::Map::new();
    for s in manifest.get("settings").and_then(Value::as_array).into_iter().flatten() {
        let Some(key) = s["key"].as_str() else { continue };
        let value = saved.get(key).and_then(|v| serde_json::to_value(v).ok()).unwrap_or_else(|| s["default"].clone());
        out.insert(key.to_string(), value);
    }
    Value::Object(out)
}

/// Only this backend's writer thread can block in the OS pipe. No I/O under
/// the supervisor lock. The watchdog also covers the initial settings write.
#[derive(Clone)]
struct Outbox {
    queue: std::sync::mpsc::SyncSender<Value>,
    health: Arc<Mutex<Health>>,
    wake: state::Waiter,
}

#[derive(Default)]
struct Health {
    writing: Option<Instant>,
    failure: Option<String>,
    warning: String,
}

impl Outbox {
    fn new(mut pipe: impl Write + Send + 'static, wake: state::Waiter) -> Self {
        let (queue, rx) = std::sync::mpsc::sync_channel::<Value>(16);
        let out = Self { queue, health: Default::default(), wake: wake.clone() };
        let health = out.health.clone();
        std::thread::spawn(move || {
            for message in rx {
                health.lock().unwrap().writing = Some(Instant::now());
                let result = writeln!(pipe, "{message}").and_then(|_| pipe.flush());
                let mut h = health.lock().unwrap();
                h.writing = None;
                if let Err(e) = result {
                    h.failure = Some(format!("backend isn't listening: {e}"));
                    wake.notify();
                    break;
                }
            }
        });
        out
    }

    fn send(&self, message: Value) -> Result<(), String> {
        self.queue.try_send(message).map_err(|e| {
            let error = format!("backend queue unavailable: {e}");
            self.fail(error.clone());
            error
        })
    }

    fn fail(&self, error: String) {
        self.health.lock().unwrap().failure = Some(error);
        self.wake.notify();
    }

    fn failure(&self, now: Instant) -> Option<String> {
        let h = self.health.lock().unwrap();
        h.failure.clone().or_else(|| {
            h.writing.filter(|at| now.saturating_duration_since(*at) >= CALL_TIMEOUT)
                .map(|_| "backend stopped reading for 30 s".into())
        })
    }
}

/// (program, args) of a manifest's backend.
fn backend_of(manifest: &Value) -> Option<(String, Vec<String>)> {
    let b = manifest.get("backend")?;
    let program = b.get("program")?.as_str()?.to_string();
    let args = b.get("args").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    Some((program, args))
}

/// Why a backend can't be used, if it can't: the program must be a name on PATH or an
/// .exe inside the widget's folder, with at most 32 short arguments (as plugins.rs).
fn backend_problem(program: &str, args: &[String], dir: &std::path::Path) -> Option<String> {
    let name = !program.is_empty() && program.len() <= 64 && program.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'));
    let inside = crate::widgets::inside_folder(program);
    let local = inside && program.to_ascii_lowercase().ends_with(".exe") && dir.join(program).is_file();
    if !name && !local {
        return Some(format!("\"{program}\" isn't a program name or an .exe in the widget's folder"));
    }
    if args.len() > 32 || args.iter().any(|a| a.len() > 1024 || a.contains('\0')) {
        return Some("at most 32 arguments of 1024 characters".into());
    }
    None
}

fn executable(dir: &std::path::Path, program: &str, args: &[String]) -> Result<(PathBuf, bool), String> {
    if let Some(problem) = backend_problem(program, args, dir) { return Err(problem); }
    let local = dir.join(program);
    if program.to_ascii_lowercase().ends_with(".exe") && local.is_file() {
        Ok((local, true))
    } else {
        on_path(program).map(|p| (p, false)).ok_or_else(|| format!("{program} isn't installed (not found on PATH)"))
    }
}

/// Hash in chunks. Interpreters on PATH are not subject to the widget ZIP size limit.
fn digest(path: &std::path::Path) -> Result<String, String> {
    use windows::Win32::Security::Cryptography::{
        BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash,
        BCryptFinishHash, BCryptHashData,
    };
    let mut file = std::fs::File::open(path).map_err(|e| format!("Can't verify {}: {e}", path.display()))?;
    let mut hash = BCRYPT_HASH_HANDLE::default();
    // SAFETY: CNG owns the hash storage until BCryptDestroyHash. Each slice
    // remains valid until its synchronous call returns, including on error.
    unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut hash, None, None, 0) }.ok().map_err(|e| e.to_string())?;
    let result = (|| {
        let mut buf = [0; 32768];
        loop {
            let n = file.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 { break; }
            unsafe { BCryptHashData(hash, &buf[..n], 0) }.ok().map_err(|e| e.to_string())?;
        }
        let mut out = [0; 32];
        unsafe { BCryptFinishHash(hash, &mut out, 0) }.ok().map_err(|e| e.to_string())?;
        Ok(out.iter().map(|b| format!("{b:02x}")).collect())
    })();
    let _ = unsafe { BCryptDestroyHash(hash) };
    result
}

/// Compare the actual helper bytes, including when inspecting an unpacked
/// update in a different directory. Keep argument boundaries in the grant.
pub fn approval_in(dir: &std::path::Path, manifest: &Value) -> Result<String, String> {
    let asks = Asks::of(manifest);
    let Some((program, args)) = backend_of(manifest) else { return Ok(asks.signature()) };
    let (exe, local) = executable(dir, &program, &args)?;
    let source = if local { "bundled".to_owned() } else { exe.display().to_string() };
    let mut files = vec![digest(&exe)?];
    // Include local script operands of interpreter backends.
    for arg in &args {
        if crate::widgets::inside_folder(arg) && dir.join(arg).is_file() {
            files.push(digest(&dir.join(arg))?);
        }
    }
    Ok(json!(["backend-v2", asks.signature(), program, args, source, files]).to_string())
}

fn start(name: &str, manifest: &Value, key: BackendKey, on_exit: &state::Waiter) -> Result<Proc, String> {
    let BackendKey { dir, program, args, .. } = &key;
    let (exe, _) = executable(dir, program, args)?;
    let (approved_dir, approved_manifest) = allowed(name)?;
    if approved_dir != *dir || &approved_manifest != manifest {
        return Err("Widget changed while starting".into());
    }
    let mut child = Command::new(exe)
        .args(args)
        .current_dir(dir)
        .env("VIJVER_WIDGET_ID", crate::widgets::widget_id(name, manifest))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|e| format!("couldn't start {program}: {e}"))?;
    if let Some(job) = job() {
        // SAFETY: the child's process handle is valid while `child` lives.
        unsafe {
            let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
        }
    }
    let stdin = Outbox::new(child.stdin.take().ok_or("no stdin")?, on_exit.clone());
    let health = stdin.health.clone();
    let pending: Pending = Arc::new(Mutex::new(HashMap::new()));

    // stdout: JSON lines.
    let (out, pend, id, exit_tx) = (child.stdout.take().ok_or("no stdout")?, pending.clone(), name.to_string(), on_exit.clone());
    let run = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    crate::widgets::begin_backend(name, run);
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            let Ok(m) = serde_json::from_str::<Value>(line.trim()) else {
                if !line.trim().is_empty() {
                    log::warn!("widget {id} backend: not JSON: {}", line.chars().take(200).collect::<String>());
                }
                continue;
            };
            match m["type"].as_str() {
                Some("state") => {
                    if id == "claude" {
                        let warning: String = m["data"]["hooks"]["error"].as_str().unwrap_or("").chars().take(400).collect();
                        let mut h = health.lock().unwrap();
                        if h.warning != warning {
                            h.warning = warning;
                            exit_tx.notify();
                        }
                    }
                    crate::widgets::backend_state(&id, run, m["data"].clone());
                }
                Some("reply") => {
                    if let Some(tx) = m["id"].as_u64().and_then(|n| pend.lock().unwrap().remove(&n)) {
                        let _ = tx.send(match m.get("error") {
                            Some(e) if !e.is_null() => Err(e.as_str().map(str::to_string).unwrap_or_else(|| e.to_string())),
                            _ => Ok(m["result"].clone()),
                        });
                    }
                }
                Some("log") => log::info!("widget {id}: {}", m["message"].as_str().unwrap_or("").chars().take(500).collect::<String>()),
                _ => {}
            }
        }
        // Gone: fail whatever is still waiting and wake the supervisor right away.
        for (_, tx) in pend.lock().unwrap().drain() {
            let _ = tx.send(Err("the backend stopped".into()));
        }
        // Give the child a moment to finish exiting so `try_wait` sees its code.
        std::thread::sleep(Duration::from_millis(20));
        exit_tx.notify();
    });
    // stderr: to the log (the first 200 lines of a run).
    let (err, id) = (child.stderr.take().ok_or("no stderr")?, name.to_string());
    std::thread::spawn(move || {
        for (n, line) in BufReader::new(err).lines().map_while(Result::ok).enumerate() {
            if n < 200 { log::warn!("widget {id} backend: {}", line.chars().take(500).collect::<String>()); }
        }
    });

    let settings = settings_for(name, manifest);
    if let Err(e) = stdin.send(json!({ "type": "settings", "data": settings })) {
        crate::widgets::forget_backend(name);
        let _ = child.kill();
        let _ = child.wait();
        return Err(e);
    }
    log::info!("widget {name}: backend started ({program})");
    Ok(Proc { child, stdin, pending, key, started: Instant::now(), settings })
}

fn stop(name: &str, mut p: Proc) {
    crate::widgets::forget_backend(name);
    let _ = p.child.kill();
    let _ = p.child.wait();
    for (_, tx) in p.pending.lock().unwrap().drain() {
        let _ = tx.send(Err("the backend stopped".into()));
    }
    log::info!("widget {name}: backend stopped");
}

/// A helper's executable and working directory can both prevent a Windows
/// rename. Match by folder so a linked development copy stays out of the way.
pub(super) fn change_folder(id: &str, folder: &std::path::Path, change: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let _lifecycle = LIFECYCLE.lock().unwrap();
    let running: Vec<_> = SUP.lock().unwrap().iter()
        .flat_map(|sup| sup.running.iter().map(|(name, p)| (name.clone(), p.key.dir.clone())))
        .collect();
    let resolved = folder.canonicalize().ok();
    let same_folder = |dir: &std::path::Path| dir == folder || resolved.as_ref().is_some_and(|p| dir.canonicalize().is_ok_and(|d| d == *p));
    let mut stopped = false;
    for (name, dir) in running {
        if !same_folder(&dir) {
            continue;
        }
        let proc = SUP.lock().unwrap().as_mut().and_then(|sup| sup.running.remove(&name));
        if let Some(p) = proc {
            stop(&name, p);
            stopped = true;
        }
    }
    let result = change();
    // Reconcile from disk, including after a failed move or rollback. The
    // normal consent check decides whether the helper may run again.
    if result.is_ok() || stopped {
        super::widget_install::changed(id);
    }
    result
}

/// One pass: start what should run, stop what shouldn't, notice crashes.
/// Releases `SUP` around blocking process stop/start so `call()` isn't stalled.
/// Returns the next backoff retry instant, if any backend is waiting to restart.
fn reconcile(on_exit: &state::Waiter) -> (Statuses, Option<Instant>) {
    let _lifecycle = LIFECYCLE.lock().unwrap();
    let dev = super::widget_dev::ids();
    // Skip built-in cards so we never hit the filesystem for them.
    let names: Vec<String> = crate::config::with(|c| {
        c.sidebar.visible_names()
            .iter()
            .chain(&dev)
            .filter(|n| !crate::cards::is_builtin(n))
            .cloned()
            .collect()
    });
    let consents = state::get::<Consents>("widget-consents").unwrap_or_default();
    let files = state::get::<super::widget_watch::WidgetFiles>("widget-files").unwrap_or_default();
    let wanted: HashMap<String, (Value, BackendKey)> = names
        .into_iter()
        .filter_map(|name| {
            let (dir, manifest) = crate::widgets::locate(&name)?;
            let key = BackendKey::new(&name, dir, &manifest, &files)?;
            (crate::widgets::consent_of(&name, &manifest, &consents) == Consent::Granted).then_some((name, (manifest, key)))
        })
        .collect();

    // Collect outdated/crashed processes and candidates to start under the lock, then
    // drop the lock before killing/waiting/spawning child processes.
    let mut to_stop: Vec<(String, Proc)> = Vec::new();
    let mut to_start = Vec::new();
    {
        let mut guard = SUP.lock().unwrap();
        let sup = guard.as_mut().unwrap();
        // A failed backend may no longer be running. Forget its backoff on
        // replacement, unlink, or permission withdrawal as well.
        sup.crashes.retain(|name, (_, _, k)| wanted.get(name).is_some_and(|(_, key)| k == key));
        let running_names: Vec<String> = sup.running.keys().cloned().collect();
        for name in running_names {
            let outdated = wanted.get(&name).is_none_or(|(_, key)| *key != sup.running[&name].key);
            if outdated {
                if let Some(p) = sup.running.remove(&name) {
                    to_stop.push((name.clone(), p));
                }
                sup.crashes.remove(&name);
                sup.status.remove(&name);
                continue;
            }
            let proc = sup.running.get_mut(&name).unwrap();
            let failure = proc.stdin.failure(Instant::now());
            if let Some(status) = sup.status.get_mut(&name) {
                status.error = proc.stdin.health.lock().unwrap().warning.clone();
            }
            let exited = proc.child.try_wait().ok().flatten();
            let stalled = failure.is_some();
            if let Some(error) = failure.or_else(|| exited.map(|code| format!("stopped with exit code {}", code.code().unwrap_or(-1)))) {
                let p = sup.running.remove(&name).unwrap();
                let quick = stalled || p.started.elapsed() < QUICK;
                let n = sup.crashes.get(&name).map_or(0, |c| c.0);
                let n = if quick { n + 1 } else { 1 };
                log::warn!("widget {name}: backend {error}");
                let delay = Duration::from_secs(1u64 << (n - 1).min(5)).min(Duration::from_secs(30));
                sup.crashes.insert(name.clone(), (n, Instant::now() + delay, p.key.clone()));
                to_stop.push((name.clone(), p));
                let failed = n >= MAX_QUICK_CRASHES;
                sup.status.insert(name.clone(), Status { status: if failed { "failed" } else { "restarting" }.into(), error, restarts: n });
            }
        }
        for (name, (manifest, key)) in &wanted {
            if sup.running.contains_key(name) {
                continue;
            }
            if let Some((n, at, _)) = sup.crashes.get(name)
                && (*n >= MAX_QUICK_CRASHES || Instant::now() < *at)
            {
                continue;
            }
            to_start.push((name.clone(), manifest.clone(), key.clone()));
        }
        // Settings changes go to running backends.
        for (name, p) in sup.running.iter_mut() {
            if let Some((manifest, _)) = wanted.get(name) {
                let now = settings_for(name, manifest);
                if now != p.settings {
                    if p.stdin.send(json!({ "type": "settings", "data": now })).is_ok() {
                        p.settings = now;
                    }
                }
            }
        }
        sup.status.retain(|name, _| wanted.contains_key(name));
    }

    for (name, p) in to_stop {
        stop(&name, p);
    }

    let mut started = Vec::new();
    for (name, manifest, key) in to_start {
        let res = start(&name, &manifest, key.clone(), on_exit);
        started.push((name, key, res));
    }

    let mut guard = SUP.lock().unwrap();
    let sup = guard.as_mut().unwrap();
    for (name, key, res) in started {
        match res {
            Ok(p) => {
                let restarts = sup.crashes.get(&name).map_or(0, |c| c.0);
                sup.running.insert(name.clone(), p);
                sup.status.insert(name.clone(), Status { status: "running".into(), error: String::new(), restarts });
            }
            Err(e) => {
                log::warn!("widget {name}: {e}");
                let n = sup.crashes.get(&name).map_or(0, |c| c.0) + 1;
                sup.crashes.insert(name.clone(), (n, Instant::now() + Duration::from_secs(30), key));
                sup.status.insert(name.clone(), Status { status: if n >= MAX_QUICK_CRASHES { "failed" } else { "restarting" }.into(), error: e, restarts: n });
            }
        }
    }
    let next_retry = sup
        .crashes
        .iter()
        .filter(|(name, (n, _, _))| *n < MAX_QUICK_CRASHES && wanted.contains_key(*name) && !sup.running.contains_key(*name))
        .map(|(_, (_, at, _))| *at)
        .min();
    (Statuses(sup.status.clone()), next_retry)
}

pub fn init() {
    *SUP.lock().unwrap() = Some(Supervisor::default());
    std::thread::spawn(move || {
        let waiter = state::wake_on(&["config", "sidebar-devices", "widget-consents", "widget-files", "dev-widgets", "widgets-revision"]);
        let mut last: Option<Statuses> = None;
        loop {
            let seen = waiter.seq();
            let (status, next_retry) = reconcile(&waiter);
            if last.as_ref() != Some(&status) {
                state::publish("widget-backends", &status);
                last = Some(status);
            }
            // A backend's exit is noticed when its output closes; one whose own child keeps
            // that open, or that is slow to exit after closing it, is caught by a look every
            // 5 s while any backend runs.
            let running = SUP.lock().unwrap().as_ref().is_some_and(|s| !s.running.is_empty());
            let fallback = running.then(|| Instant::now() + Duration::from_secs(5));
            match next_retry.into_iter().chain(fallback).min() {
                Some(at) => {
                    waiter.wait_until(seen, at);
                }
                None => {
                    waiter.wait(seen);
                }
            }
        }
    });
}

/// Call a method on a widget's backend: its reply's result (or its error). Blocking.
pub fn call(name: &str, method: &str, params: Value) -> Result<Value, String> {
    let (dir, manifest) = allowed(name)?;
    let files = state::get::<super::widget_watch::WidgetFiles>("widget-files").unwrap_or_default();
    let key = BackendKey::new(name, dir, &manifest, &files).ok_or("no backend")?;
    let (stdin, pending) = {
        let guard = SUP.lock().unwrap();
        let p = guard.as_ref().and_then(|s| s.running.get(name)).ok_or("the backend isn't running")?;
        if p.key != key {
            return Err("the backend is restarting".into());
        }
        (p.stdin.clone(), p.pending.clone())
    };
    let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = channel();
    pending.lock().unwrap().insert(n, tx);
    if let Err(e) = stdin.send(json!({ "type": "request", "id": n, "method": method, "params": params })) {
        pending.lock().unwrap().remove(&n);
        return Err(e);
    }
    match rx.recv_timeout(CALL_TIMEOUT) {
        Ok(r) => r,
        Err(_) => {
            pending.lock().unwrap().remove(&n);
            stdin.fail("the backend didn't answer within 30 s".into());
            Err("the backend didn't answer within 30 s".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_releases_the_running_widget_and_rechecks_consent() {
        if !crate::config::in_private_process() { return; }
        use crate::services::widget_install;
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;

        const ID: &str = "test-update";
        const OTHER: &str = "test-other";
        let installed = crate::paths::widgets_dir().join(ID);
        let manifest = |id: &str| json!({"id":id,"name":"Test","backend":{"program":"powershell.exe",
            "args":["-NoProfile", "-NonInteractive", "-Command", "[Console]::In.ReadToEnd() | Out-Null"]}});
        for id in [ID, OTHER] {
            let dir = crate::paths::widgets_dir().join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("widget.json"), manifest(id).to_string()).unwrap();
            std::fs::write(dir.join("index.tsx"), "original").unwrap();
            crate::widgets::set_consent(id, Some(approval_in(&dir, &manifest(id)).unwrap())).unwrap();
        }
        std::fs::write(crate::paths::config_file(), "[sidebar]\ncards = ['test-update', 'test-other']\n").unwrap();
        crate::config::reload();
        *SUP.lock().unwrap() = Some(Supervisor::default());
        let waiter = state::Waiter::new();
        let revisions = state::wake_on(&["widgets-revision"]);
        let pid = |id: &str| SUP.lock().unwrap().as_ref().unwrap().running.get(id).map(|p| p.child.id());
        let update = |m: &Value| {
            let zip = crate::paths::config_dir().join("update.zip");
            let mut z = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
            z.start_file("widget.json", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(m.to_string().as_bytes()).unwrap();
            z.start_file("index.tsx", zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"updated").unwrap();
            z.finish().unwrap();
            widget_install::install(&widget_install::inspect(&zip).unwrap().token)
        };
        reconcile(&waiter);
        assert!(pid(ID).is_some());
        let other = pid(OTHER).unwrap();

        // Simulate another program denying delete sharing even after our helper exits.
        let lock = std::fs::File::options().read(true).share_mode(3)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(&installed).unwrap();
        let seen = revisions.seq();
        assert!(update(&manifest(ID)).unwrap_err().contains("in use"));
        drop(lock);
        assert_eq!(std::fs::read_to_string(installed.join("index.tsx")).unwrap(), "original");
        assert_eq!(pid(ID), None);
        assert!(revisions.seq() > seen, "a failed swap must wake the supervisor");
        reconcile(&waiter);
        assert!(pid(ID).is_some());

        update(&manifest(ID)).unwrap();
        assert_eq!(pid(ID), None);
        assert_eq!(std::fs::read_to_string(installed.join("index.tsx")).unwrap(), "updated");
        reconcile(&waiter);
        assert!(pid(ID).is_some());
        let mut changed = manifest(ID);
        changed["backend"]["args"][3] = json!("[Console]::In.ReadLine() | Out-Null");
        update(&changed).unwrap();
        reconcile(&waiter);
        assert_eq!(pid(ID), None, "changed helpers require fresh consent");
        assert_eq!(pid(OTHER), Some(other));
        crate::widgets::set_consent(OTHER, None).unwrap();
        reconcile(&waiter);
    }

    #[test]
    fn backend_tracks_install_link_unlink_and_revocation() {
        if !crate::config::in_private_process() {
            return;
        }
        use crate::services::{widget_dev, widget_install};
        const ID: &str = "test-backend";
        let installed = crate::paths::widgets_dir().join(ID);
        // Exercise an alias even on volumes without Windows 8.3 short names.
        // The installed widget creates the widgets directory before we use it.
        let linked = crate::paths::widgets_dir().join("..").join("development");
        // A local stand-in that waits for EOF. No user profiles or real widgets.
        let manifest = json!({"id":ID,"name":"Test","backend":{"program":"powershell.exe",
            "args":["-NoProfile", "-NonInteractive", "-Command", "[Console]::In.ReadToEnd() | Out-Null"]}});
        for dir in [&installed, &linked] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("widget.json"), manifest.to_string()).unwrap();
            std::fs::write(dir.join("index.tsx"), "").unwrap();
        }
        std::fs::write(crate::paths::config_file(), "[sidebar]\ncards = ['test-backend']\n").unwrap();
        crate::config::reload();
        crate::widgets::set_consent(ID, Some(approval_in(&installed, &manifest).unwrap())).unwrap();
        *SUP.lock().unwrap() = Some(Supervisor::default());
        let waiter = state::Waiter::new();
        let running = || {
            let (statuses, _) = reconcile(&waiter);
            assert_eq!(statuses.0[ID].status, "running", "{statuses:?}");
            let guard = SUP.lock().unwrap();
            let p = &guard.as_ref().unwrap().running[ID];
            (p.child.id(), p.key.dir.clone())
        };
        let first = running();
        super::super::widget_watch::restart(ID).unwrap();
        let initial = running();
        assert_ne!(first.0, initial.0);
        let files = state::get::<super::super::widget_watch::WidgetFiles>("widget-files").unwrap();
        assert_eq!(files.of(ID), 1);
        assert_eq!(files.of("unrelated"), 0);
        assert_eq!(initial.1, installed);
        widget_install::changed("unrelated");
        assert_eq!(running(), initial);
        widget_install::changed(ID);
        assert!(call(ID, "stale", Value::Null).unwrap_err().contains("restarting"));
        let updated = running();
        assert_ne!(updated.0, initial.0);
        widget_dev::link(&linked, std::process::id()).unwrap();
        assert!(reconcile(&waiter).0.0.is_empty(), "a dev link cannot inherit installed consent");
        crate::widgets::set_consent(&crate::widgets::consent_key(ID, &manifest), Some(approval_in(&linked, &manifest).unwrap())).unwrap();
        let dev = running();
        // Linking resolves aliases, including RUNNER~1 in the CI runner's temp path.
        assert_eq!(dev.1.canonicalize().unwrap(), linked.canonicalize().unwrap());
        widget_dev::unlink(&linked);
        assert_eq!(running().1, installed);
        crate::widgets::set_consent(ID, None).unwrap();
        assert!(super::super::widget_watch::restart(ID).is_err());
        assert!(reconcile(&waiter).0.0.is_empty());
        assert!(SUP.lock().unwrap().as_ref().unwrap().running.is_empty());
    }

    #[test]
    fn backend_identity_preserves_argument_boundaries_and_file_generation() {
        let mut files = super::super::widget_watch::WidgetFiles::default();
        let key = |args: &[&str], files: &super::super::widget_watch::WidgetFiles| {
            BackendKey::new("x", "dir".into(), &json!({"backend":{"program":"demo","args":args}}), files).unwrap()
        };
        let before = key(&["a b"], &files);
        assert_ne!(before, key(&["a", "b"], &files));
        files.0.insert("x".into(), 1);
        assert_ne!(before, key(&["a b"], &files));
    }

    #[test]
    fn native_consent_tracks_bytes_and_argument_boundaries() {
        let dir = crate::paths::TestDir::new();
        let exe = dir.join("demo.exe");
        let grant = |args: &[&str]| approval_in(&dir, &json!({"backend":{"program":"demo.exe","args":args}})).unwrap();
        let payload = vec![42; 70000];
        std::fs::write(&exe, &payload).unwrap();
        assert_eq!(digest(&exe).unwrap(), super::super::self_update::sha256(&payload).unwrap());
        std::fs::write(&exe, b"one").unwrap();
        let initial = grant(&["a b"]);
        assert_eq!(initial, grant(&["a b"]));
        assert_ne!(initial, grant(&["a", "b"]));
        std::fs::write(&exe, b"two").unwrap();
        assert_ne!(initial, grant(&["a b"]));
        std::fs::write(dir.join("script.ps1"), b"one").unwrap();
        let script = grant(&["script.ps1"]);
        std::fs::write(dir.join("script.ps1"), b"two").unwrap();
        assert_ne!(script, grant(&["script.ps1"]));
    }

    #[test]
    fn blocked_writer_does_not_hold_up_other_backends() {
        struct Blocked(std::sync::mpsc::Receiver<()>, Sender<()>);
        impl Write for Blocked {
            fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
                let _ = self.1.send(());
                let _ = self.0.recv();
                Ok(data.len())
            }
            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }
        let (release, rx) = channel();
        let (tx, entered) = channel();
        let waiter = state::Waiter::new();
        let blocked = Outbox::new(Blocked(rx, tx), waiter.clone());
        blocked.send(Value::Null).unwrap();
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(blocked.failure(Instant::now() + CALL_TIMEOUT).is_some());
        for _ in 0..16 { blocked.send(Value::Null).unwrap(); }
        assert!(blocked.send(Value::Null).is_err());
        assert!(waiter.seq() > 0);
        Outbox::new(std::io::sink(), waiter).send(Value::Null).unwrap();
        drop(release);
    }

    #[test]
    fn programs_must_be_listed() {
        assert!(resolve("powershell", &["docker".to_string()]).is_err());
        assert!(resolve("cmd", &[]).is_err());
        // Listed by name: found on PATH (System32's where.exe is always there).
        assert!(resolve("where", &["where".to_string()]).is_ok());
        assert!(resolve("WHERE.exe", &["where".to_string()]).is_ok());
    }

    #[test]
    fn backends_are_a_name_or_a_local_exe() {
        let dir = std::env::temp_dir();
        assert!(backend_problem("powershell", &["-File".into(), "b.ps1".into()], &dir).is_none());
        assert!(backend_problem("..\\evil.exe", &[], &dir).is_some());
        assert!(backend_problem("C:\\Windows\\System32\\cmd.exe", &[], &dir).is_some());
    }
}
