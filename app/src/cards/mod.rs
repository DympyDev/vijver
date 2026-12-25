//! Sidebar cards. Each is a function of the services' signals and the theme;
//! `progress` (ui.rs) drives the collapse. Names that aren't built in are
//! third-party widgets (widgets.rs).

mod clock;
mod installs;
mod media;
mod notifications;
mod placeholder;
pub mod profiles;
mod shortcuts;
mod stopwatch;
pub mod system;
mod toggles;
mod weather;
mod workspaces;

use nsh_core::prelude::*;

/// What a sidebar knows about itself.
#[derive(Clone, Copy)]
pub struct SidebarCx {
    /// LeopardWM's name for this sidebar's screen (`\.\DISPLAY1`), once known.
    pub monitor: Signal<Option<String>>,
    /// The sidebar's window, once attached (widgets are child windows of it).
    pub hwnd: Signal<Option<isize>>,
    /// Its display (popups open beside the sidebar that asked).
    pub display: u64,
    pub right: Signal<bool>,
    pub reserved: Signal<f32>,
    pub progress: Signal<f32>,
    /// The display's top left corner, in screen points (popups add where the strip sits on it).
    pub origin: Signal<Point<Points>>,
}

pub fn is_builtin(name: &str) -> bool {
    matches!(
        name,
        "clock" | "workspaces" | "media" | "system" | "shortcuts" | "installs" | "stopwatch" | "weather" | "notifications" | "profiles" | "toggles"
    )
}

pub fn card_for(name: &str, cx: SidebarCx) -> AnyElement {
    match name {
        "clock" => clock::clock(cx).into_element(),
        "workspaces" => workspaces::workspaces(cx).into_element(),
        "media" => media::media().into_element(),
        "system" => system::system().into_element(),
        "shortcuts" => shortcuts::shortcuts(cx).into_element(),
        "installs" => installs::installs_card(cx).into_element(),
        "stopwatch" => stopwatch::stopwatch_card(cx).into_element(),
        "weather" => weather::weather_card(cx).into_element(),
        "notifications" => notifications::notifications_card(cx).into_element(),
        "profiles" => profiles::profiles_card().into_element(),
        "toggles" => toggles::toggles_card(cx).into_element(),
        other => crate::widgets::widget_card(other.to_string(), cx),
    }
}

/// A widget that can't run: its name, and why.
pub fn problem_card(title: String, note: &'static str) -> AnyElement {
    placeholder::problem(title, note).into_element()
}

/// Every quick toggle: (id, title).
pub fn toggle_names() -> Vec<(&'static str, &'static str)> {
    toggles::names()
}

/// One of Vijver's own widgets, not installed: Install.
pub fn first_party_card(title: String, id: &'static str) -> AnyElement {
    placeholder::first_party(title, id).into_element()
}
