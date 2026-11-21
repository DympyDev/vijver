//! Spike B: LeopardWM bridge. Streams `lwm subscribe` NDJSON to the frontend and
//! wraps the actions the minimap needs.

use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tauri::{AppHandle, Emitter};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn lwm_path() -> PathBuf {
    let installed = PathBuf::from(r"C:\Program Files\LeopardWM\bin\lwm.exe");
    if installed.exists() { installed } else { PathBuf::from("lwm.exe") }
}

fn lwm() -> Command {
    let mut cmd = Command::new(lwm_path());
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// One-shot snapshot (`lwm query workspaces`), returned as the list of NDJSON records.
pub fn snapshot() -> Result<Vec<serde_json::Value>, String> {
    let out = lwm().args(["query", "workspaces"]).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect())
}

/// Spawn the event stream; every line becomes a `lwm-event` on the frontend.
/// Restarts the child if LeopardWM restarts or the pipe drops.
pub fn spawn_stream(app: AppHandle) {
    std::thread::spawn(move || loop {
        let child = lwm()
            .args(["subscribe", "--events", "workspace,focused_window,layout,workspace_state"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        match child {
            Ok(mut child) => {
                let stdout = child.stdout.take().unwrap();
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) {
                        let _ = app.emit("lwm-event", value);
                    }
                }
                let _ = child.wait();
                let _ = app.emit("lwm-status", "stream ended, restarting");
            }
            Err(e) => {
                let _ = app.emit("lwm-status", format!("spawn failed: {e}"));
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    });
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let out = lwm().args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).into_owned()) }
}
