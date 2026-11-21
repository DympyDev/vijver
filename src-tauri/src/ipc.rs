//! External control, like Pond's `qs -c pond-shell ipc call <target> <fn>`:
//!
//!   vijver ipc sidebar toggle|expand|collapse
//!   vijver ipc theme set <id>
//!   vijver ipc config reload
//!   vijver ipc app quit
//!
//! The second `vijver` process hands its arguments to the running one through
//! tauri-plugin-single-instance and exits. Bind these from LeopardWM, AutoHotkey, etc.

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
        ["theme", "set", id] => theme::theme_set(app.clone(), id.to_string()),
        ["config", "reload"] => Ok(config::reload(app)),
        ["app", "quit"] => Ok(app.exit(0)),
        _ => Err(format!("unknown ipc call: {}", a.join(" "))),
    };
    if let Err(e) = result {
        log::warn!("{e}");
    }
}
