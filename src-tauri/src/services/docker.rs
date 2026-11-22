//! Docker containers for the Docker widget, through the `docker` CLI (Docker Desktop
//! or any engine the CLI is set up for): `docker ps -a` every `[widgets.docker]
//! interval` seconds while the widget is in the sidebar, plus start/stop/restart.
//!
//! Published as `docker`: { status, containers }. status: "ok", "stopped" (the CLI is
//! there but the engine isn't running), "missing" (no docker CLI) or "off" (widget hidden).

use crate::{config, state};
use serde::Serialize;
use serde_json::Value;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::AppHandle;

const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    /// running, exited, paused, restarting, created, dead.
    pub state: String,
    /// Docker's own line: "Up 2 hours", "Exited (0) 3 days ago".
    pub status: String,
    /// The compose project, if it belongs to one.
    pub project: String,
    pub ports: String,
}

#[derive(Serialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DockerState {
    pub status: String,
    pub containers: Vec<Container>,
    /// The last action that failed, shown on the card for a moment.
    pub error: String,
}

/// Wakes the poller right away (after an action).
static WAKE: OnceLock<Mutex<Sender<()>>> = OnceLock::new();

fn docker_exe() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join("docker.exe")).find(|p| p.is_file()).or_else(|| {
        let p = PathBuf::from(std::env::var_os("ProgramFiles")?).join("Docker\\Docker\\resources\\bin\\docker.exe");
        p.is_file().then_some(p)
    })
}

fn run(args: &[&str]) -> Result<String, String> {
    let exe = docker_exe().ok_or("docker isn't installed")?;
    let out = std::process::Command::new(exe).args(args).creation_flags(NO_WINDOW).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn label(labels: &str, key: &str) -> String {
    labels.split(',').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('=')).unwrap_or("").to_string()
}

fn list() -> DockerState {
    if docker_exe().is_none() {
        return DockerState { status: "missing".into(), ..Default::default() };
    }
    match run(&["ps", "-a", "--no-trunc", "--format", "{{json .}}"]) {
        Ok(text) => {
            let mut containers: Vec<Container> = text
                .lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .map(|j| {
                    let s = |k: &str| j[k].as_str().unwrap_or("").to_string();
                    Container {
                        id: s("ID").chars().take(12).collect(),
                        name: s("Names"),
                        image: s("Image"),
                        state: s("State"),
                        status: s("Status"),
                        project: label(j["Labels"].as_str().unwrap_or(""), "com.docker.compose.project"),
                        ports: s("Ports"),
                    }
                })
                .collect();
            // Running first, then by name.
            containers.sort_by(|a, b| (a.state != "running", &a.name).cmp(&(b.state != "running", &b.name)));
            DockerState { status: "ok".into(), containers, error: String::new() }
        }
        // The CLI is there but can't reach an engine (Docker Desktop not started).
        Err(_) => DockerState { status: "stopped".into(), ..Default::default() },
    }
}

fn wake() {
    if let Some(tx) = WAKE.get() {
        let _ = tx.lock().unwrap().send(());
    }
}

/// start / stop / restart one container (by id).
#[tauri::command]
pub async fn docker_action(id: String, action: String) -> Result<(), String> {
    if !matches!(action.as_str(), "start" | "stop" | "restart") || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("can't {action} {id}"));
    }
    let result = tauri::async_runtime::spawn_blocking(move || run(&[action.as_str(), id.as_str()]))
        .await
        .map_err(|e| e.to_string())?
        .map(|_| ());
    wake();
    result
}

/// Start Docker Desktop (it sits two folders up from its bundled docker.exe).
#[tauri::command]
pub fn docker_desktop_start() -> Result<(), String> {
    let pf = PathBuf::from(std::env::var_os("ProgramFiles").ok_or("no Program Files")?);
    let exe = pf.join("Docker\\Docker\\Docker Desktop.exe");
    if !exe.is_file() {
        return Err("Docker Desktop isn't installed".into());
    }
    std::process::Command::new(exe).creation_flags(NO_WINDOW).spawn().map_err(|e| e.to_string())?;
    wake();
    Ok(())
}

pub fn init(app: &AppHandle) {
    let (tx, rx) = channel::<()>();
    let _ = WAKE.set(Mutex::new(tx));
    let app = app.clone();
    std::thread::spawn(move || {
        let mut last: Option<DockerState> = None;
        loop {
            let shown = config::current(&app).sidebar.cards.iter().any(|c| c == "docker");
            let next = if shown { list() } else { DockerState { status: "off".into(), ..Default::default() } };
            if last.as_ref() != Some(&next) {
                state::publish(&app, "docker", &next);
                last = Some(next);
            }
            let interval = config::widget_number(&app, "docker", "interval", 5.0).clamp(2.0, 60.0);
            let wait = if shown { Duration::from_secs_f64(interval) } else { Duration::from_secs(3) };
            // An action wakes this early; drain extra wakes so one refresh covers them.
            if rx.recv_timeout(wait).is_ok() {
                std::thread::sleep(Duration::from_millis(400));
                while rx.try_recv().is_ok() {}
            }
        }
    });
}
