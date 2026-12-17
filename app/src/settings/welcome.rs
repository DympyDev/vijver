//! A single, dismissible setup guide. Opening it never grants permissions.

use super::controls::{heading, nav_row, pill, row, ui};
use crate::{config::Config, hub, services::wm::WorkspacesState};
use nsh_core::prelude::*;

fn shortcuts(c: &Config) -> String {
    let key = |s: &str| if s.trim().is_empty() { "disabled".to_owned() } else { s.to_owned() };
    format!("Launcher · {}\nWorkspace overview · {}", key(&c.launcher.hotkey), key(&c.overview.hotkey))
}

pub fn page() -> View {
    let config = hub::subscribe::<Config>("config");
    let workspaces = hub::subscribe::<WorkspacesState>("workspaces");
    let manager = move || SharedString::from(workspaces.with(|state| match state {
        Some(w) if w.available => format!("{} connected", w.manager_name),
        Some(w) => format!("{} unavailable", w.manager_name),
        None => "Detecting window manager…".to_string(),
    }));
    view().px(px(30.0)).gap(px(8.0))
        .child(ui("The sidebar reserves the left edge of your screen. The gear opens Settings. Press Esc to go back.", 15.0).line_height(px(22.0)))
        .child(heading("Your desktop"))
        .child(ui(move || SharedString::from(shortcuts(&config.get().unwrap_or_default())), 15.0).line_height(px(23.0)))
        .child(row(nav_row("System", manager, true, || false, || super::open_page("system"))))
        .child(row(nav_row("Windows taskbar", "Optional auto-hide", true, || false, || super::navigate("ms-settings:taskbar"))))
        .child(heading("Permissions"))
        .child(ui("Notifications need Windows package identity and your permission. Diagnostics shows the setup steps and any shortcut conflicts.", 14.0).line_height(px(21.0)))
        .child(row(nav_row("Diagnostics", "Check connections", true, || false, || super::open_page("diagnostics"))))
        .child(ui("Choose widgets and screens in Sidebar. Review permissions before allowing a widget to run programs on your PC.", 14.0).line_height(px(21.0)))
        .child(row(nav_row("Sidebar", "Choose widgets", true, || false, || super::open_page("sidebar"))))
        .child(view().flex_row().mt(px(12.0)).child(pill("Get started", true, || super::close(true))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_uses_the_configured_keys_and_can_be_reopened() {
        assert_eq!(super::super::page_name("welcome"), Some("welcome"));
        let mut c = Config::default();
        c.launcher.hotkey = "Ctrl+Alt+K".into();
        c.overview.hotkey.clear();
        let text = shortcuts(&c);
        assert!(text.contains("Ctrl+Alt+K") && text.contains("disabled"));
    }
}
