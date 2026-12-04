//! External control, as the Tauri app's `ipc.rs` (same syntax, the commands the
//! native app has so far):
//!
//!   vijver ipc sidebar toggle|expand|collapse
//!   vijver ipc panel calendar|battery|audio|wifi|bluetooth|notifications   (toggle, on the focused screen)
//!   vijver ipc volume increase|decrease|muteOutput|muteInput
//!   vijver ipc media playPause|next|previous
//!   vijver ipc launcher toggle|show|hide
//!   vijver ipc theme set <id>   (while following Windows: the current mode's theme)
//!   vijver ipc config reload
//!   vijver ipc notifications clear
//!   vijver ipc installs update <id> <name> installing|installed|failed <percent -1..100> [message]
//!   vijver ipc updates check|start
//!   vijver ipc stopwatch toggle|reset|label <text>
//!   vijver ipc timer start [minutes]|cancel
//!   vijver ipc feedback volume|brightness|keyboard   (flash the indicator with the current value)
//!   vijver ipc app quit
//!   vijver ipc widget link <folder> <pid> | unlink <folder>   (for `vijver widget dev`)
//!
//! A second `vijver` hands its command line to the running one through NSH's
//! single instance (`AppOptions::single_instance`: a named mutex and `WM_COPYDATA`)
//! and exits; the running one reads it with `next_second_instance`.

use std::cell::RefCell;

use nsh_core::prelude::*;

use crate::cards::SidebarCx;
use crate::hub::AppHandle;
use crate::services::{audio, media, stopwatch};

pub const APP_ID: &str = "dev.vijver";

/// `Some(args after "ipc")` if this command line is an IPC call.
pub fn parse<I: IntoIterator<Item = String>>(argv: I) -> Option<Vec<String>> {
    let mut it = argv.into_iter().skip(1);
    (it.next().as_deref() == Some("ipc")).then(|| it.collect())
}

/// Whether an instance runs: NSH's single-instance mutex exists.
pub fn running() -> bool {
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    let name = windows::core::HSTRING::from(format!("Local\\nsh-app-{APP_ID}"));
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name).is_ok() }
}

thread_local! {
    static SIDEBARS: RefCell<Vec<SidebarCx>> = const { RefCell::new(Vec::new()) };
}

/// A sidebar is up (attached as an AppBar, its screen known).
pub fn register(cx: SidebarCx) {
    SIDEBARS.with(|s| {
        let mut s = s.borrow_mut();
        s.retain(|c| c.display != cx.display);
        s.push(cx);
    });
}

/// The sidebar on the screen of the foreground window (Pond: niri's focused output).
fn focused_sidebar() -> Option<SidebarCx> {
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
        ["panel", name @ ("calendar" | "battery" | "audio" | "wifi" | "bluetooth" | "notifications")] => match focused_sidebar() {
            Some(cx) => {
                let name: &'static str = match *name {
                    "calendar" => "calendar",
                    "battery" => "battery",
                    "audio" => "audio",
                    "wifi" => "wifi",
                    "bluetooth" => "bluetooth",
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
        ["theme", "set", id] => {
            let id = id.to_string();
            // While following Windows: the current mode's theme.
            blocking(move || crate::config::use_theme(&crate::hub::AppHandle, &id));
        }
        // Sidebar profiles: by name (spaces allowed), or the next / previous one.
        ["profile", "set", name @ ..] if !name.is_empty() => {
            let name = name.join(" ");
            blocking(move || crate::config::use_profile(&AppHandle, &name));
        }
        ["profile", "next"] => blocking(|| crate::config::change_profiles(&AppHandle, |s| s.stepped(1))),
        ["profile", "previous"] => blocking(|| crate::config::change_profiles(&AppHandle, |s| s.stepped(-1))),
        ["notifications", "clear"] => blocking(crate::services::notifications::notifications_clear),
        // A quick toggle (cards/toggles.rs): on, off, or the other way round.
        ["toggle", id, to @ ..] if to.len() <= 1 => {
            let (id, to) = (id.to_string(), to.first().map(|s| s.to_string()));
            blocking(move || {
                use crate::services::toggles;
                let on = match to.as_deref() {
                    Some("on") => true,
                    Some("off") => false,
                    None => !toggles::is_on(&id).ok_or(format!("toggle {id}: not on this PC"))?,
                    Some(other) => return Err(format!("toggle {id} {other}: on or off")),
                };
                toggles::set(&id, on)
            });
        }
        ["config", "reload"] => blocking(|| {
            crate::config::reload(&AppHandle);
            Ok(())
        }),
        ["installs", "update", id, name, status, percent, message @ ..] => match percent.parse::<i32>() {
            Ok(p) => {
                let (id, name, status, message) = (id.to_string(), name.to_string(), status.to_string(), message.join(" "));
                blocking(move || crate::services::installs::set_job(&crate::hub::AppHandle, &id, &name, &status, p, &message));
            }
            Err(_) => log::warn!("ipc: percent must be a number"),
        },
        ["updates", "check"] => {
            std::thread::spawn(|| crate::services::installs::updates_check(crate::hub::AppHandle));
        }
        // Every listed app, or the ones named by their winget id.
        ["updates", "start", ids @ ..] => {
            let ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
            blocking(move || {
                let ids = if ids.is_empty() { crate::services::installs::package_ids() } else { ids };
                crate::services::installs::updates_start(crate::hub::AppHandle, ids)
            })
        }
        ["feedback", kind @ ("volume" | "brightness" | "keyboard")] => {
            let kind: &'static str = match *kind {
                "volume" => "volume",
                "brightness" => "brightness",
                _ => "keyboard",
            };
            crate::shell::osd::show(&crate::hub::AppHandle, kind, 0);
        }
        ["stopwatch", "toggle"] => blocking(|| Ok(stopwatch::stopwatch_toggle(AppHandle))),
        ["stopwatch", "reset"] => blocking(|| Ok(stopwatch::stopwatch_reset(AppHandle))),
        ["stopwatch", "label", words @ ..] => {
            let label = words.join(" ");
            blocking(move || Ok(stopwatch::stopwatch_label(AppHandle, label)));
        }
        ["timer", "start"] => blocking(|| Ok(stopwatch::timer_start(AppHandle, crate::config::widget_number(&AppHandle, "stopwatch", "minutes", 25.0)))),
        ["timer", "start", minutes] => match minutes.parse::<f64>() {
            Ok(m) => blocking(move || Ok(stopwatch::timer_start(AppHandle, m))),
            Err(_) => log::warn!("ipc: not a number of minutes: {minutes}"),
        },
        ["timer", "cancel"] => blocking(|| Ok(stopwatch::timer_cancel(AppHandle))),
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
        ["app", "quit"] => nsh_core::element::desktop::quit(),
        _ => log::warn!("ipc: unknown command: {}", a.join(" ")),
    }
}

/// The NSH display id of the sidebar on the screen named `device`, if one is up there.
pub fn display_of(device: &str) -> Option<u64> {
    SIDEBARS.with(|s| s.borrow().iter().find(|c| c.monitor.get_untracked().as_deref() == Some(device)).map(|c| c.display))
}

/// The sidebar on the screen named `device`, if one is up there.
pub fn sidebar_on(device: &str) -> Option<SidebarCx> {
    SIDEBARS.with(|s| s.borrow().iter().find(|c| c.monitor.get_untracked().as_deref() == Some(device)).copied())
}
