//! What third-party widgets may do beyond their own card (API 2): fetch from declared
//! https hosts and run allowlisted programs, both only after you allowed exactly the
//! permissions the widget's manifest lists (stored in `widget-consent.json`).
//!
//! The card (PluginCard.svelte) calls these with its widget's id; the widget itself
//! can't reach them. Every check happens here: consent, the host or program allowlist,
//! https only, no redirects, no shell, time limits and output caps.

use crate::paths;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tauri::AppHandle;

const NO_WINDOW: u32 = 0x0800_0000;
/// Most a response or program output may be (more is cut off).
const OUTPUT_MAX: usize = 2 * 1024 * 1024;
const FETCH_TIMEOUT_SECS: u32 = 20;
const EXEC_TIMEOUT: Duration = Duration::from_secs(30);

fn consent_path() -> PathBuf {
    paths::config_dir().join("widget-consent.json")
}

/// id → the permissions signature you allowed.
pub fn consents() -> HashMap<String, String> {
    std::fs::read_to_string(consent_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Allow (or withdraw) a widget's current permissions.
#[tauri::command]
pub fn plugin_consent(app: AppHandle, id: String, allow: bool) -> Result<(), String> {
    let plugin = super::plugins::usable(&id).ok_or("no such widget")?;
    let mut all = consents();
    if allow {
        all.insert(id.clone(), plugin.permissions.signature());
    } else {
        all.remove(&id);
    }
    let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    std::fs::write(consent_path(), text).map_err(|e| e.to_string())?;
    log::info!("widgets: {} {}", if allow { "allowed" } else { "withdrew consent for" }, id);
    super::plugins::reload(&app);
    Ok(())
}

/// The widget, if you allowed its current permissions.
fn allowed(id: &str) -> Result<super::plugins::Plugin, String> {
    let plugin = super::plugins::usable(id).ok_or("no such widget")?;
    if plugin.consent != "granted" {
        return Err("allow this widget's permissions in Settings first".into());
    }
    Ok(plugin)
}

fn host_allowed(host: &str, allow: &[String]) -> bool {
    let host = host.to_ascii_lowercase();
    allow.iter().any(|a| match a.strip_prefix("*.") {
        Some(domain) => host.ends_with(&format!(".{domain}")),
        None => host == *a,
    })
}

// ---------- fetch ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchResult {
    pub status: u16,
    pub content_type: String,
    pub body: String,
    /// The body was longer than the cap and was cut off.
    pub truncated: bool,
}

const METHODS: [&str; 6] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"];

/// An https request to one of the widget's declared hosts, made by Vijver (Windows'
/// curl.exe, as for the weather). Redirects aren't followed, so the widget can't be
/// sent to another host.
#[tauri::command]
pub async fn plugin_fetch(
    id: String,
    url: String,
    method: Option<String>,
    headers: Option<HashMap<String, String>>,
    body: Option<String>,
) -> Result<FetchResult, String> {
    tauri::async_runtime::spawn_blocking(move || fetch(&id, &url, method, headers.unwrap_or_default(), body)).await.map_err(|e| e.to_string())?
}

fn fetch(id: &str, url: &str, method: Option<String>, headers: HashMap<String, String>, body: Option<String>) -> Result<FetchResult, String> {
    let plugin = allowed(id)?;
    let parsed = tauri::Url::parse(url).map_err(|_| "not a URL".to_string())?;
    if parsed.scheme() != "https" {
        return Err("only https".into());
    }
    let host = parsed.host_str().ok_or("no host")?;
    if !host_allowed(host, &plugin.permissions.fetch) {
        return Err(format!("{host} isn't in this widget's permissions.fetch"));
    }
    let method = method.unwrap_or_else(|| "GET".into()).to_ascii_uppercase();
    if !METHODS.contains(&method.as_str()) {
        return Err(format!("method {method} isn't allowed"));
    }
    let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    let mut cmd = Command::new(system.join("System32").join("curl.exe"));
    cmd.args(["-s", "-S", "--proto", "=https", "--max-time", &FETCH_TIMEOUT_SECS.to_string(), "-X", &method, "-A", "Vijver-widget"]);
    // The status and type go to stderr after the body, behind a marker.
    cmd.args(["-w", "%{stderr}\nVIJVER-RESULT %{http_code} %{content_type}\n"]);
    for (k, v) in &headers {
        let name_ok = !k.is_empty() && k.len() <= 64 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if !name_ok || v.contains(['\r', '\n']) || k.eq_ignore_ascii_case("host") {
            return Err(format!("header {k} isn't allowed"));
        }
        cmd.arg("-H").arg(format!("{k}: {v}"));
    }
    if body.is_some() {
        cmd.args(["--data-binary", "@-"]);
    }
    cmd.arg("--").arg(parsed.as_str());
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(NO_WINDOW);
    let mut child = cmd.spawn().map_err(|e| format!("curl.exe: {e}"))?;
    if let (Some(b), Some(mut stdin)) = (body, child.stdin.take()) {
        let _ = stdin.write_all(b.as_bytes());
    }
    drop(child.stdin.take());
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let err = String::from_utf8_lossy(&out.stderr);
    let Some(result) = err.lines().rev().find_map(|l| l.strip_prefix("VIJVER-RESULT ")) else {
        return Err(format!("request failed: {}", err.trim()));
    };
    let mut parts = result.splitn(2, ' ');
    let status: u16 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    if status == 0 {
        let reason = err.lines().find(|l| !l.starts_with("VIJVER-RESULT") && !l.trim().is_empty()).unwrap_or("no response");
        return Err(format!("request failed: {}", reason.trim()));
    }
    let truncated = out.stdout.len() > OUTPUT_MAX;
    let body = String::from_utf8_lossy(&out.stdout[..out.stdout.len().min(OUTPUT_MAX)]).into_owned();
    Ok(FetchResult { status, content_type: parts.next().unwrap_or("").trim().to_string(), body, truncated })
}

// ---------- exec ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecResult {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// A program on PATH (`<name>.exe`).
pub fn on_path(name: &str) -> Option<PathBuf> {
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

/// Run an allowlisted program with arguments (no shell, no window), for at most 30 s.
#[tauri::command]
pub async fn plugin_exec(id: String, program: String, args: Vec<String>) -> Result<ExecResult, String> {
    tauri::async_runtime::spawn_blocking(move || exec(&id, &program, &args)).await.map_err(|e| e.to_string())?
}

fn exec(id: &str, program: &str, args: &[String]) -> Result<ExecResult, String> {
    let plugin = allowed(id)?;
    if args.len() > 64 || args.iter().any(|a| a.len() > 4096 || a.contains('\0')) {
        return Err("too many or too long arguments".into());
    }
    let exe = resolve(program, &plugin.permissions.exec)?;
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
    Ok(ExecResult {
        code: status.and_then(|s| s.code()).unwrap_or(-1),
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
        timed_out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_match_exactly_or_as_subdomains() {
        let allow = vec!["api.github.com".to_string(), "*.example.com".to_string()];
        assert!(host_allowed("api.github.com", &allow));
        assert!(host_allowed("API.GitHub.com", &allow));
        assert!(!host_allowed("evil-api.github.com", &allow));
        assert!(!host_allowed("api.github.com.evil.io", &allow));
        assert!(host_allowed("a.example.com", &allow));
        assert!(!host_allowed("example.com", &allow));
        assert!(!host_allowed("notexample.com", &allow));
    }

    #[test]
    fn programs_must_be_listed() {
        assert!(resolve("powershell", &["docker".to_string()]).is_err());
        assert!(resolve("cmd", &[]).is_err());
        // Listed by name: found on PATH (System32's where.exe is always there).
        assert!(resolve("where", &["where".to_string()]).is_ok());
        assert!(resolve("WHERE.exe", &["where".to_string()]).is_ok());
    }
}
