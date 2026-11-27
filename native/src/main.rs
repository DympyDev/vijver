//! Vijver on NSH: the whole shell as one native Rust process, drawn with
//! Direct2D (no WebView2). An experiment on `feature/rust-experiment`; the
//! Tauri app in `src-tauri/` stays the real one until this proves itself.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod appbar;
mod cards;
mod config;
mod hub;
mod paths;
mod popup;
mod popups;
mod services;
mod theme;
mod ui;
mod widget_ui;
mod widgets;

use nsh_core::prelude::*;

/// `vijver/ui`: the components third-party widgets import (widget_ui.rs). The
/// attribute must sit at the crate root; it also makes `registry()` here.
#[native_module("vijver/ui")]
fn native(registry: &mut Registry) {
    registry.register::<widget_ui::StepButton>();
    registry.register::<widget_ui::Meter>();
}
mod win;

use nsh_platform_windows as platform;

/// The shell is first-party native code, so it may reach everything; declaring
/// capabilities at all is only needed for `windows.overlay`, which NSH never grants
/// implicitly and the click-through sidebar (`pointerEvents: box-none`) needs.
/// Third-party widgets get their own, much smaller, grants.
const CAPABILITIES: &str = r#"{
  "network": { "hosts": ["*"] },
  "clipboard": true,
  "notifications": true,
  "application": true,
  "homeDir": true,
  "audio": true,
  "openUrl": true,
  "windows": { "overlay": true }
}"#;

fn main() -> impl std::process::Termination {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    // The services run on their own threads, as in the Tauri app, and publish into
    // the hub before (and while) the UI exists.
    let app = hub::AppHandle;
    config::init(&app);
    services::leopard::init(&app);
    services::media::init(&app);
    services::power::init(&app);
    services::audio::init(&app);
    services::sysmon::init(&app);
    services::wifi::init(&app);
    // The UI sets every widget engine serves: NSH's and Vijver's own `vijver/ui`.
    platform::set_ui_sets(widgets::ui_sets());
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<app::App>().capabilities_json(CAPABILITIES)),
        platform::AppOptions {
            title: "Vijver".to_owned(),
            app_id: "dev.vijver.native".to_owned(),
            skip_taskbar: true,
            ..Default::default()
        },
    )
}
