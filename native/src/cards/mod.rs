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
    /// The display's top left corner, in screen points (popups add where the strip sits on it).
    pub origin: Signal<Point<Points>>,
}

pub fn card_for(name: &str, cx: SidebarCx) -> AnyElement {
    match name {
        "clock" => clock::clock(cx).into_element(),
        "workspaces" => workspaces::workspaces(cx).into_element(),
        "media" => media::media().into_element(),
        "system" => system::system().into_element(),
        "shortcuts" => shortcuts::shortcuts().into_element(),
        "installs" => installs::installs_card().into_element(),
        "stopwatch" => stopwatch::stopwatch_card(cx).into_element(),
        "weather" => weather::weather_card(cx).into_element(),
        "notifications" => notifications::notifications_card(cx).into_element(),
        "profiles" => profiles::profiles_card().into_element(),
        "toggles" => toggles::toggles_card(cx).into_element(),
        other => crate::widgets::widget_card(other.to_string(), cx),
    }
}

/// A widget with only an HTML form: it needs a native (TSX) version.
pub fn needs_native_card(title: String) -> AnyElement {
    placeholder::needs_native(title).into_element()
}

/// One of Vijver's own widgets, not installed: Install.
pub fn first_party_card(title: String, id: &'static str) -> AnyElement {
    placeholder::first_party(title, id).into_element()
}

pub fn placeholder_card(name: String) -> AnyElement {
    placeholder::placeholder(name).into_element()
}
