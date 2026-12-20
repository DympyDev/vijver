//! A single, dismissible setup guide. Opening it never grants permissions.

use crate::locale::Msg;
use super::controls::{heading, nav_row, pill, row, ui};
use crate::{config::Config, hub, services::wm::WorkspacesState};
use nsh_core::prelude::*;

fn shortcuts(c: &Config) -> String {
    let key = |s: &str| if s.trim().is_empty() { Msg::Disabled.text().to_owned() } else { s.to_owned() };
    format!("{} · {}\n{} · {}", Msg::Launcher.text(), key(&c.launcher.hotkey), Msg::Overview.text(), key(&c.overview.hotkey))
}

pub fn page() -> View {
    let config = hub::subscribe::<Config>("config");
    let workspaces = hub::subscribe::<WorkspacesState>("workspaces");
    let manager = move || SharedString::from(workspaces.with(|state| match state {
        Some(w) if w.available => format!("{} {}", w.manager_name, Msg::Connected.text()),
        Some(w) => format!("{} {}", w.manager_name, Msg::Unavailable.text()),
        None => Msg::Detecting.text().to_string(),
    }));
    view().px(px(30.0)).gap(px(8.0))
        .child(ui(Msg::Intro.text(), 15.0).line_height(px(22.0)))
        .child(heading(Msg::Desktop.text()))
        .child(ui(move || SharedString::from(shortcuts(&config.get().unwrap_or_default())), 15.0).line_height(px(23.0)))
        .child(row(nav_row(Msg::System.text(), manager, true, || false, || super::open_page("system"))))
        .child(row(nav_row(Msg::Taskbar.text(), Msg::AutoHide.text(), true, || false, || super::navigate("ms-settings:taskbar"))))
        .child(heading(Msg::Permissions.text()))
        .child(ui(Msg::NotificationsHelp.text(), 14.0).line_height(px(21.0)))
        .child(row(nav_row(Msg::Diagnostics.text(), Msg::CheckConnections.text(), true, || false, || super::open_page("diagnostics"))))
        .child(ui(Msg::ChooseHelp.text(), 14.0).line_height(px(21.0)))
        .child(row(nav_row(Msg::Sidebar.text(), Msg::ChooseWidgets.text(), true, || false, || super::open_page("sidebar"))))
        .child(view().flex_row().mt(px(12.0)).child(pill(Msg::Start.text(), true, || super::close(true))))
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
