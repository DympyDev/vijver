//! External control, like Pond's `qs -c pond-shell ipc call <target> <fn>`:
//!
//!   vijver ipc sidebar toggle|expand|collapse
//!   vijver ipc panel wifi|audio|bluetooth|calendar|battery|notifications   (toggle, on the focused monitor)
//!   vijver ipc notifications clear
//!   vijver ipc settings toggle|open [appearance|system|information]   (on the focused monitor)
//!   vijver ipc installs update <id> <name> installing|installed|failed <percent -1..100> [message]
//!   vijver ipc updates check|start
//!   vijver ipc volume increase|decrease|muteOutput|muteInput
//!   vijver ipc media playPause|next|previous
//!   vijver ipc launcher toggle|show|hide
//!   vijver ipc stopwatch toggle|reset|label <text>
//!   vijver ipc timer start [minutes]|cancel
//!   vijver ipc theme set <id>
//!   vijver ipc config reload
//!   vijver ipc app quit
//!
//! The second `vijver` process hands its arguments to the running one through
//! tauri-plugin-single-instance and exits. Bind these from LeopardWM, AutoHotkey, etc.

use crate::services::{audio, media, notifications, stopwatch};
use crate::{config, shell, theme};
use tauri::AppHandle;

/// `Some(args after "ipc")` if this command line is an IPC call.
pub fn parse<I: IntoIterator<Item = String>>(argv: I) -> Option<Vec<String>> {
    let mut it = argv.into_iter().skip(1);
    (it.next().as_deref() == Some("ipc")).then(|| it.collect())
}

pub fn dispatch(app: &AppHandle, args: &[String]) {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    log::info!("ipc: {}", a.join(" "));
    let result = match a.as_slice() {
        ["sidebar", "toggle"] => Ok(shell::sidebar_toggle(app.clone())),
        ["sidebar", "expand"] => Ok(shell::set_expanded(app, true)),
        ["sidebar", "collapse"] => Ok(shell::set_expanded(app, false)),
        ["panel", name @ ("wifi" | "audio" | "bluetooth" | "calendar" | "battery" | "notifications")] => {
            match shell::focused_sidebar(app) {
                Some((sidebar, _)) => shell::popup::toggle(app, &sidebar, name, None),
                None => Err("no sidebar".into()),
            }
        }
        // Pond steps 5% per key press.
        ["volume", "increase"] => audio::step("output", 0.05),
        ["volume", "decrease"] => audio::step("output", -0.05),
        ["volume", "muteOutput"] => audio::toggle_mute("output"),
        ["volume", "muteInput"] => audio::toggle_mute("input"),
        ["notifications", "clear"] => notifications::notifications_clear(),
        ["stopwatch", "toggle"] => Ok(stopwatch::stopwatch_toggle(app.clone())),
        ["stopwatch", "reset"] => Ok(stopwatch::stopwatch_reset(app.clone())),
        ["stopwatch", "label", words @ ..] => Ok(stopwatch::stopwatch_label(app.clone(), words.join(" "))),
        ["timer", "start"] => Ok(stopwatch::timer_start(app.clone(), config::widget_number(app, "stopwatch", "minutes", 25.0))),
        ["timer", "start", minutes] => match minutes.parse::<f64>() {
            Ok(m) => Ok(stopwatch::timer_start(app.clone(), m)),
            Err(_) => Err(format!("not a number of minutes: {minutes}")),
        },
        ["timer", "cancel"] => Ok(stopwatch::timer_cancel(app.clone())),
        ["installs", "update", id, name, status, percent, message @ ..] => match percent.parse::<i32>() {
            Ok(p) => crate::services::installs::set_job(app, id, name, status, p, &message.join(" ")),
            Err(_) => Err("percent must be a number".into()),
        },
        ["updates", "check"] => {
            let app = app.clone();
            tauri::async_runtime::spawn(crate::services::installs::updates_check(app));
            Ok(())
        }
        ["updates", "start"] => crate::services::installs::updates_start(app.clone()),
        ["settings", "toggle"] => match shell::focused_sidebar(app) {
            Some((sidebar, _)) => Ok(shell::settings::spawn_open(app, sidebar, None)),
            None => Err("no sidebar".into()),
        },
        ["settings", "open", rest @ ..] if rest.len() <= 1 => {
            let page = rest.first().copied().unwrap_or("");
            if !matches!(page, "" | "appearance" | "system" | "information") {
                Err(format!("unknown settings page {page}"))
            } else {
                match shell::focused_sidebar(app) {
                    Some((sidebar, _)) => Ok(shell::settings::spawn_open(app, sidebar, Some(page.to_string()))),
                    None => Err("no sidebar".into()),
                }
            }
        }
        ["media", "playPause"] => media::media_play_pause(),
        ["media", "next"] => media::media_next(),
        ["media", "previous"] => media::media_previous(),
        ["launcher", "toggle"] => Ok(shell::launcher::toggle(app)),
        ["launcher", "show"] => Ok(shell::launcher::show(app)),
        ["launcher", "hide"] => Ok(shell::launcher::hide(app, true)),
        ["theme", "set", id] => theme::theme_set(app.clone(), id.to_string()),
        ["config", "reload"] => Ok(config::reload(app)),
        ["app", "quit"] => Ok(app.exit(0)),
        _ => Err(format!("unknown ipc call: {}", a.join(" "))),
    };
    if let Err(e) = result {
        log::warn!("{e}");
    }
}
