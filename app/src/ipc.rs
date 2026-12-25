//! External control:
//!
//!   vijver ipc sidebar toggle|expand|collapse
//!   vijver ipc panel calendar|battery|audio|wifi|bluetooth|notifications|installs   (toggle, on the focused screen)
//!   vijver ipc volume increase|decrease|muteOutput|muteInput
//!   vijver ipc media playPause|next|previous
//!   vijver ipc launcher toggle|show|hide
//!   vijver ipc workspace previous
//!   vijver ipc scratchpad stash|toggle
//!   vijver ipc overview toggle|show|hide   (workspace rows from all screens)
//!   vijver ipc theme set <id>   (while following Windows: the current mode's theme)
//!   vijver ipc config reload
//!   vijver ipc notifications clear
//!   vijver ipc installs update <id> <name> installing|installed|failed <percent -1..100> [message]
//!   vijver ipc updates check|start
//!   vijver ipc widget <id> <command> [args]   (a widget's commands; `widget <id>` lists them)
//!   vijver ipc feedback volume|brightness|keyboard   (flash the indicator with the current value)
//!   vijver ipc app quit
//!   vijver ipc widget link <folder> <pid> | unlink <folder>   (for `vijver widget dev`)
//!
//! Older forms of the built-in widgets' commands still work: `stopwatch …` and
//! `timer …` (now `widget stopwatch …`) and `toggle …` (now `widget toggles …`).
//!
//! A second `vijver` hands its command line to the running one through NSH's
//! single instance (`AppOptions::single_instance`: a named mutex and `WM_COPYDATA`)
//! and exits; the running one reads it with `next_second_instance`.

use std::cell::RefCell;

use nsh_core::prelude::*;

use crate::cards::SidebarCx;
use crate::services::{audio, media, stopwatch};

pub const APP_ID: &str = "dev.vijver";

/// `Some(args after "ipc")` if this command line is an IPC call.
pub fn parse<I: IntoIterator<Item = String>>(argv: I) -> Option<Vec<String>> {
    let mut it = argv.into_iter().skip(1);
    (it.next().as_deref() == Some("ipc")).then(|| it.collect())
}

/// Whether an instance runs: NSH's single-instance mutex exists.
pub fn running() -> bool {
    instance_exists(&format!("Local\\nsh-app-{APP_ID}"))
}

fn instance_exists(name: &str) -> bool {
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    // A probe must not keep the previous instance's mutex alive during updates.
    unsafe {
        let Ok(handle) = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &windows::core::HSTRING::from(name)) else { return false };
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        true
    }
}

thread_local! {
    static SIDEBARS: RefCell<Vec<SidebarCx>> = const { RefCell::new(Vec::new()) };
}

pub fn sidebars() -> Vec<SidebarCx> {
    SIDEBARS.with(|list| list.borrow().clone())
}

pub fn stable_key(device: &str) -> Option<String> {
    crate::hub::with::<Vec<(String, String)>, _>("sidebar-ids", |ids| {
        ids?.iter().find(|(d, _)| d.eq_ignore_ascii_case(device)).map(|(_, id)| id.clone())
    })
}

fn publish_screens() {
    let ids: Vec<_> = sidebars().into_iter().filter_map(|cx| Some((cx.monitor.get_untracked()?, crate::displays::key(cx.display)))).collect();
    crate::hub::publish("sidebar-ids", &ids);
    let devices: Vec<String> = SIDEBARS.with(|list| list.borrow().iter().filter_map(|cx| cx.monitor.get_untracked()).collect());
    crate::hub::publish("sidebar-devices", &devices);
}

/// A sidebar is up (attached as an AppBar, its screen known).
pub fn register(cx: SidebarCx) {
    SIDEBARS.with(|s| {
        let mut s = s.borrow_mut();
        s.retain(|c| c.display != cx.display);
        s.push(cx);
    });
    publish_screens();
    crate::services::self_update::sidebar_ready();
    if crate::config::take_welcome() && STARTUP_LINK.lock().unwrap().is_none() {
        crate::settings::open(cx, "welcome");
    }
}

/// A reconnected display can have the same id but a new sidebar.
pub fn unregister(cx: SidebarCx) {
    SIDEBARS.with(|s| s.borrow_mut().retain(|bar| bar.hwnd != cx.hwnd));
    publish_screens();
    crate::settings::sidebar_removed(cx);
}

/// The sidebar on the screen of the foreground window (Pond: niri's focused output).
pub fn focused() -> Option<SidebarCx> {
    focused_sidebar()
}

pub(crate) fn focused_sidebar() -> Option<SidebarCx> {
    let fg = crate::win::foreground();
    let device = (fg != 0).then(|| crate::win::monitor_device(windows::Win32::Foundation::HWND(fg as *mut _)));
    SIDEBARS.with(|s| {
        let s = s.borrow();
        s.iter().find(|c| device.is_some() && c.monitor.get_untracked() == device).or(s.first()).copied()
    })
}

/// Open Settings at `page` on the screen you're working on (UI thread).
pub fn open_settings(page: &'static str) {
    match focused_sidebar() {
        Some(cx) => crate::settings::open(cx, page),
        None => log::warn!("settings: no sidebar"),
    }
}

/// A `vijver:` link (a theme link) as a launch argument.
pub fn link(arg: &str) -> Option<&str> {
    arg.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("vijver:")).then_some(arg)
}

/// The link Vijver was started with, when no Vijver ran yet: opened once a sidebar is up.
static STARTUP_LINK: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn set_startup_link(url: String) {
    *STARTUP_LINK.lock().unwrap() = Some(url);
}

/// Listen for second launches (call once, in the app root).
pub fn listen() {
    spawn(async {
        loop {
            let launch = next_second_instance().await;
            // NSH hands over the arguments without the program's path.
            if launch.args.first().map(String::as_str) == Some("ipc") {
                let args = launch.args[1..].to_vec();
                dispatch(&args);
            } else if let Some(url) = launch.args.first().and_then(|a| link(a)) {
                crate::services::theme_install::open(url);
            }
        }
    });
    // Started by a link: open it once the sidebars are there.
    if STARTUP_LINK.lock().unwrap().is_some() {
        set_timeout(std::time::Duration::from_secs(2), || {
            if let Some(url) = STARTUP_LINK.lock().unwrap().take() {
                crate::services::theme_install::open(&url);
            }
        });
    }
}

fn blocking(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = f() {
            log::warn!("ipc: {e}");
        }
    });
}

fn dispatch(args: &[String]) {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    log::info!("ipc: {}", a.join(" "));
    match a.as_slice() {
        ["sidebar", "toggle"] => crate::app::set_collapsed(None),
        ["sidebar", "expand"] => crate::app::set_collapsed(Some(false)),
        ["sidebar", "collapse"] => crate::app::set_collapsed(Some(true)),
        ["panel", name @ ("calendar" | "battery" | "audio" | "wifi" | "bluetooth" | "notifications" | "installs")] => match focused_sidebar() {
            Some(cx) => {
                let name: &'static str = match *name {
                    "calendar" => "calendar",
                    "battery" => "battery",
                    "audio" => "audio",
                    "wifi" => "wifi",
                    "bluetooth" => "bluetooth",
                    "installs" => "installs",
                    _ => "notifications",
                };
                crate::popup::toggle(name, cx);
            }
            None => log::warn!("ipc: no sidebar"),
        },
        // Pond steps 5% per key press.
        ["volume", "increase"] => blocking(|| audio::step("output", 0.05)),
        ["volume", "decrease"] => blocking(|| audio::step("output", -0.05)),
        ["volume", "muteOutput"] => blocking(|| audio::toggle_mute("output")),
        ["volume", "muteInput"] => blocking(|| audio::toggle_mute("input")),
        ["media", "playPause"] => blocking(media::media_play_pause),
        ["media", "next"] => blocking(media::media_next),
        ["media", "previous"] => blocking(media::media_previous),
        ["settings", "toggle"] => match focused_sidebar() {
            Some(cx) => crate::settings::toggle(cx),
            None => log::warn!("ipc: no sidebar"),
        },
        ["settings", "close"] => crate::settings::close(true),
        ["settings", "open", page @ ..] => match (focused_sidebar(), crate::settings::page_name(page.first().copied().unwrap_or(""))) {
            (Some(cx), Some(page)) => crate::settings::open(cx, page),
            (None, _) => log::warn!("ipc: no sidebar"),
            (_, None) => log::warn!("ipc: no settings page {page:?}"),
        },
        ["launcher", "toggle"] => crate::launcher::toggle(),
        ["launcher", "show"] => crate::launcher::show(),
        ["launcher", "hide"] => crate::launcher::hide(true),
        ["overview", "toggle"] => crate::overview::toggle(),
        ["overview", "show"] => crate::overview::show(),
        ["overview", "hide"] => crate::overview::hide(),
        ["scratchpad", "stash"] => {
            let hwnd = crate::win::foreground();
            blocking(move || crate::services::wm::actions::stash_foreground(hwnd));
        }
        ["scratchpad", "toggle"] => blocking(crate::services::wm::actions::toggle_scratchpad),
        ["workspace", "previous"] => {
            let fg = crate::win::foreground();
            let device = (fg != 0).then(|| crate::win::monitor_device(windows::Win32::Foundation::HWND(fg as *mut _)));
            blocking(move || crate::services::wm::previous_workspace(device.as_deref()));
        }
        ["theme", "set", id] => {
            let id = id.to_string();
            // While following Windows: the current mode's theme.
            blocking(move || crate::config::use_theme(&id));
        }
        // Sidebar profiles: by name (spaces allowed), or the next / previous one.
        ["profile", "set", name @ ..] if !name.is_empty() => {
            let name = name.join(" ");
            blocking(move || crate::config::use_profile(&name));
        }
        ["profile", "next"] => blocking(|| crate::config::change_profiles(|s| s.stepped(1))),
        ["profile", "previous"] => blocking(|| crate::config::change_profiles(|s| s.stepped(-1))),
        ["notifications", "clear"] => blocking(crate::services::notifications::notifications_clear),
        ["config", "reload"] => blocking(|| {
            crate::config::reload();
            Ok(())
        }),
        ["installs", "update", id, name, status, percent, message @ ..] => match percent.parse::<i32>() {
            Ok(p) => {
                let (id, name, status, message) = (id.to_string(), name.to_string(), status.to_string(), message.join(" "));
                blocking(move || crate::services::installs::set_job(&id, &name, &status, p, &message));
            }
            Err(_) => log::warn!("ipc: percent must be a number"),
        },
        ["updates", "check"] => {
            std::thread::spawn(|| crate::services::installs::updates_check());
        }
        // Every listed app, or the ones named by their winget id.
        ["updates", "start", ids @ ..] => {
            let ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
            blocking(move || {
                let ids = if ids.is_empty() { crate::services::installs::package_ids() } else { ids };
                crate::services::installs::updates_start(ids)
            })
        }
        ["feedback", kind @ ("volume" | "brightness" | "keyboard")] => {
            let kind: &'static str = match *kind {
                "volume" => "volume",
                "brightness" => "brightness",
                _ => "keyboard",
            };
            crate::shell::osd::show(kind, 0);
        }
        // The older forms of the built-in widgets' commands.
        ["stopwatch", command, args @ ..] => widget_command("stopwatch", command, args),
        ["timer", args @ ..] => widget_command("stopwatch", "timer", args),
        ["toggle", id, args @ ..] => widget_command("toggles", id, args),
        // `vijver widget dev` (widget_cli.rs): load a widget from its folder while that runs.
        ["widget", "link", dir, pid] => match pid.parse::<u32>() {
            Ok(pid) => {
                if let Err(e) = crate::services::widget_dev::link(std::path::Path::new(dir), pid) {
                    log::warn!("widget dev: {e}");
                }
            }
            Err(_) => log::warn!("ipc: widget link: not a process id: {pid}"),
        },
        ["widget", "unlink", dir] => crate::services::widget_dev::unlink(std::path::Path::new(dir)),
        ["widget", id, command, args @ ..] => widget_command(id, command, args),
        ["app", "quit"] => nsh_core::element::desktop::quit(),
        _ => log::warn!("ipc: unknown command: {}", a.join(" ")),
    }
}

// ---------- widget commands ----------

/// What a built-in widget's command asks for, checked.
#[derive(Debug, PartialEq)]
enum Builtin {
    StopwatchToggle,
    StopwatchReset,
    StopwatchLabel(String),
    /// Minutes, or the widget's own setting.
    TimerStart(Option<f64>),
    TimerCancel,
    /// A quick toggle: on, off, or (None) the other way round.
    Toggle(String, Option<bool>),
}

/// The Stopwatch widget's commands, as `vijver ipc widget stopwatch` lists them.
const STOPWATCH: [(&str, &str); 4] = [
    ("toggle", "start or pause the stopwatch"),
    ("reset", "stop it and set it back to zero"),
    ("label", "label <text>: what you're working on"),
    ("timer", "timer start [minutes] | timer cancel"),
];

/// A built-in widget's command (Stopwatch, Quick toggles), checked; None for any other
/// widget.
fn builtin(id: &str, command: &str, args: &[&str]) -> Option<Result<Builtin, String>> {
    let bad = |what: &str| Err(format!("{id} {command}: {what}"));
    Some(match (id, command, args) {
        ("stopwatch", "toggle", []) => Ok(Builtin::StopwatchToggle),
        ("stopwatch", "reset", []) => Ok(Builtin::StopwatchReset),
        ("stopwatch", "label", words) => Ok(Builtin::StopwatchLabel(words.join(" "))),
        ("stopwatch", "timer", ["start"]) => Ok(Builtin::TimerStart(None)),
        ("stopwatch", "timer", ["start", minutes]) => match minutes.parse::<f64>() {
            Ok(m) if m > 0.0 && m.is_finite() => Ok(Builtin::TimerStart(Some(m))),
            _ => bad(&format!("not a number of minutes: {minutes}")),
        },
        ("stopwatch", "timer", ["cancel"]) => Ok(Builtin::TimerCancel),
        ("stopwatch", "timer", _) => bad("start [minutes] or cancel"),
        ("stopwatch", "toggle" | "reset", _) => bad("takes no arguments"),
        ("stopwatch", _, _) => Err(unknown(id, command, &list(id)?)),
        ("toggles", toggle, to) => {
            if !crate::cards::toggle_names().iter().any(|(t, _)| *t == toggle) {
                return Some(Err(unknown(id, command, &list(id)?)));
            }
            match to {
                [] => Ok(Builtin::Toggle(toggle.to_string(), None)),
                ["on"] => Ok(Builtin::Toggle(toggle.to_string(), Some(true))),
                ["off"] => Ok(Builtin::Toggle(toggle.to_string(), Some(false))),
                _ => bad("on, off, or nothing to switch it"),
            }
        }
        _ => return None,
    })
}

/// A built-in widget's commands, listed; None for any other widget.
pub(crate) fn builtin_commands(id: &str) -> Option<Vec<(String, String)>> {
    Some(match id {
        "stopwatch" => STOPWATCH.iter().map(|(n, w)| (n.to_string(), w.to_string())).collect(),
        "toggles" => crate::cards::toggle_names().into_iter().map(|(n, t)| (n.to_string(), format!("{t}: on, off, or the other way round"))).collect(),
        _ => return None,
    })
}

fn list(id: &str) -> Option<String> {
    Some(crate::widgets::command_list(id, &builtin_commands(id)?))
}

pub(crate) fn valid_widget_args(id: &str, command: &str, args: &[&str]) -> bool {
    builtin(id, command, args).is_none_or(|result| result.is_ok())
}

fn unknown(id: &str, command: &str, list: &str) -> String {
    format!("{id} has no command \"{command}\"\n\n{list}")
}

/// A third-party widget's command, against what its manifest declares.
fn declared(id: &str, manifest: &serde_json::Value, command: &str) -> Result<(), String> {
    let commands = crate::widgets::commands_of(manifest).map_err(|e| format!("{id}'s widget.json: {e}"))?;
    if commands.iter().any(|(n, _)| n == command) {
        Ok(())
    } else {
        Err(unknown(id, command, &crate::widgets::command_list(id, &commands)))
    }
}

/// `vijver ipc widget …` checked where it was typed, before it goes to the running
/// Vijver, so a mistake shows in the terminal: Ok(None) to send it on, Ok(Some(text))
/// to print instead (`widget <id>` lists the commands), Err for a mistake. A widget
/// this process can't find (one linked with `vijver widget dev`) is sent on as it is.
pub fn check(args: &[String]) -> Result<Option<String>, String> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["widget"] => Err("vijver ipc widget <id> <command> [args]   (vijver ipc widget <id> lists its commands)".into()),
        ["widget", "link" | "unlink", ..] => Ok(None),
        ["widget", id] => match list(id) {
            Some(text) => Ok(Some(text)),
            None => {
                let manifest = crate::widgets::manifest_of(id).ok_or(format!("No widget \"{id}\" is installed"))?;
                let commands = crate::widgets::commands_of(&manifest).map_err(|e| format!("{id}'s widget.json: {e}"))?;
                Ok(Some(crate::widgets::command_list(id, &commands)))
            }
        },
        ["widget", id, command, args @ ..] => match builtin(id, command, args) {
            Some(result) => result.map(|_| None),
            None => match crate::widgets::manifest_of(id) {
                Some(manifest) => declared(id, &manifest, command).map(|_| None),
                None => Ok(None),
            },
        },
        _ => Ok(None),
    }
}

/// Run a widget's command (UI thread); a mistake goes to the log.
fn widget_command(id: &str, command: &str, args: &[&str]) {
    if let Err(e) = run_widget_command(id, command, args) {
        log::warn!("ipc: {}", e.lines().next().unwrap_or(&e));
    }
}

pub(crate) fn run_widget_command(id: &str, command: &str, args: &[&str]) -> Result<(), String> {
    if let Some(checked) = builtin(id, command, args) {
        match checked? {
            Builtin::StopwatchToggle => blocking(|| Ok(stopwatch::stopwatch_toggle())),
            Builtin::StopwatchReset => blocking(|| Ok(stopwatch::stopwatch_reset())),
            Builtin::StopwatchLabel(label) => blocking(move || Ok(stopwatch::stopwatch_label(label))),
            Builtin::TimerStart(minutes) => blocking(move || {
                let minutes = minutes.unwrap_or_else(|| crate::config::widget_number("stopwatch", "minutes", 25.0));
                Ok(stopwatch::timer_start(minutes))
            }),
            Builtin::TimerCancel => blocking(|| Ok(stopwatch::timer_cancel())),
            Builtin::Toggle(toggle, to) => blocking(move || {
                use crate::services::toggles;
                let on = match to {
                    Some(on) => on,
                    None => !toggles::is_on(&toggle).ok_or(format!("toggle {toggle}: not on this PC"))?,
                };
                toggles::set(&toggle, on)
            }),
        }
        return Ok(());
    }
    let manifest = crate::widgets::manifest_of(id).ok_or(format!("no widget \"{id}\""))?;
    declared(id, &manifest, command)?;
    let sidebar = focused_sidebar().and_then(|cx| cx.hwnd.get_untracked());
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    crate::widgets::send_command(id, command, &args, sidebar)
}

/// The NSH display id of the sidebar on the screen named `device`, if one is up there.
pub fn display_of(device: &str) -> Option<u64> {
    SIDEBARS.with(|s| s.borrow().iter().find(|c| c.monitor.get_untracked().as_deref() == Some(device)).map(|c| c.display))
}

/// The sidebar on the screen named `device`, if one is up there.
pub fn sidebar_on(device: &str) -> Option<SidebarCx> {
    SIDEBARS.with(|s| s.borrow().iter().find(|c| c.monitor.get_untracked().as_deref() == Some(device)).copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn checking_an_instance_releases_the_mutex() {
        use windows::Win32::System::Threading::CreateMutexW;
        let name = format!("Local\\vijver-probe-test-{}", std::process::id());
        let handle = unsafe { CreateMutexW(None, false, &windows::core::HSTRING::from(&name)) }.unwrap();
        assert!(instance_exists(&name));
        unsafe { windows::Win32::Foundation::CloseHandle(handle) }.unwrap();
        assert!(!instance_exists(&name));
    }

    #[test]
    fn unregister_only_removes_the_disposed_sidebar() {
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let (_owner, ()) = nsh_core::element::create_root(|| {
            let bar = || SidebarCx {
                monitor: signal(Some("screen".to_string())),
                hwnd: signal(None),
                display: 17,
                right: signal(false),
                reserved: signal(166.0),
                progress: signal(0.0),
                origin: signal(Default::default()),
            };
            let old = bar();
            let replacement = bar();
            register(old);
            register(replacement);
            let pinned = crate::config::SidebarConfig::default().pin("screen", Some("Default")).unwrap();
            assert_eq!(pinned.monitor_profiles.get(&crate::displays::key(17)).unwrap(), "Default");
            assert_eq!(pinned.pinned("screen").unwrap(), "Default");
            unregister(old);
            assert_eq!(display_of("screen"), Some(17));
            unregister(replacement);
            assert!(sidebar_on("screen").is_none());
        });
    }

    #[test]
    fn checks_builtin_commands() {
        assert_eq!(builtin("stopwatch", "label", &["Deep", "work"]), Some(Ok(Builtin::StopwatchLabel("Deep work".into()))));
        assert_eq!(builtin("stopwatch", "timer", &["start"]), Some(Ok(Builtin::TimerStart(None))));
        assert_eq!(builtin("stopwatch", "timer", &["start", "10"]), Some(Ok(Builtin::TimerStart(Some(10.0)))));
        assert!(matches!(builtin("stopwatch", "timer", &["start", "soon"]), Some(Err(_))));
        assert!(matches!(builtin("stopwatch", "toggle", &["now"]), Some(Err(_))));
        assert!(matches!(builtin("stopwatch", "lap", &[]), Some(Err(_))));
        assert_eq!(builtin("toggles", "wifi", &["off"]), Some(Ok(Builtin::Toggle("wifi".into(), Some(false)))));
        assert_eq!(builtin("toggles", "night_light", &[]), Some(Ok(Builtin::Toggle("night_light".into(), None))));
        assert!(matches!(builtin("toggles", "wlan", &[]), Some(Err(_))));
        assert!(matches!(builtin("toggles", "wifi", &["maybe"]), Some(Err(_))));
        assert_eq!(builtin("counter", "add", &[]), None);
    }

    #[test]
    fn checks_widget_commands_where_typed() {
        assert!(check(&args(&["widget", "stopwatch"])).unwrap().unwrap().contains("timer start"));
        assert!(check(&args(&["widget", "toggles"])).unwrap().unwrap().contains("dark_mode"));
        assert!(check(&args(&["widget", "stopwatch", "lap"])).unwrap_err().contains("has no command \"lap\""));
        assert!(check(&args(&["widget"])).is_err());
        assert_eq!(check(&args(&["widget", "toggles", "dnd", "on"])), Ok(None));
        assert_eq!(check(&args(&["widget", "link", "w", "12"])), Ok(None));
        assert_eq!(check(&args(&["sidebar", "toggle"])), Ok(None));
        // A widget this process can't find (linked with `vijver widget dev`) goes on as it is.
        assert_eq!(check(&args(&["widget", "not-installed-anywhere", "go"])), Ok(None));
    }

    #[test]
    fn third_party_commands_must_be_declared() {
        let m = serde_json::json!({ "commands": { "add": "Count up" } });
        assert!(declared("counter", &m, "add").is_ok());
        let e = declared("counter", &m, "sub").unwrap_err();
        assert!(e.contains("has no command \"sub\"") && e.contains("add  Count up"));
    }
}
