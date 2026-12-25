//! Vijver on NSH: the whole shell as one native Rust process, drawn with
//! Direct2D (no WebView2).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backdrop;
mod appbar;
mod cards;
mod config;
mod displays;
mod hub;
mod icons;
mod ipc;
mod launcher;
mod logging;
mod locale;
mod osd;
mod overview;
mod paths;
mod popup;
mod popups;
mod screenshot;
mod services;
mod settings;
mod shell;
mod theme;
mod thumbnail;
mod peek;
mod toast;
mod ui;
mod widget_cli;
mod widget_host;
mod widget_ui;
mod widgets;

use nsh_core::prelude::*;

/// `vijver/ui`: the components third-party widgets import (widget_ui.rs). The
/// attribute must sit at the crate root; it also makes `registry()` here.
#[native_module("vijver/ui")]
fn native(registry: &mut Registry) {
    registry.register::<widget_ui::StepButton>();
    registry.register::<widget_ui::Meter>();
    registry.register::<widget_ui::Label>();
    registry.register::<widget_ui::Row>();
    registry.register::<widget_ui::Toggle>();
    registry.register::<widget_ui::Field>();
    registry.register::<widget_ui::Segmented>();
    registry.register::<widget_ui::Tile>();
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

/// Vijver's native components: widget views in their cards, window thumbnails.
fn components(c: &platform::Components) {
    widget_host::register(c);
    thumbnail::register(c);
}

/// A release build has no console of its own: write to the one it was run from.
fn parent_console() {
    #[cfg(not(debug_assertions))]
    // SAFETY: a plain call; failing (no parent console) only leaves the message unseen.
    unsafe {
        let _ = windows::Win32::System::Console::AttachConsole(windows::Win32::System::Console::ATTACH_PARENT_PROCESS);
    }
}

fn main() -> impl std::process::Termination {
    // `vijver update-worker <plan> <events>`: the elevated winget helper started by
    // "Update" (services/installs.rs). It never starts the shell.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--watch-update") {
        let (Some(parent), Some(token)) = (args.get(2).and_then(|s| s.parse().ok()), args.get(3).and_then(|s| s.parse().ok())) else {
            return std::process::ExitCode::FAILURE;
        };
        if let Err(e) = services::self_update::watch_update(parent, token) {
            use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
            unsafe { MessageBoxW(None, &windows::core::HSTRING::from(e), windows::core::w!("Vijver update"), MB_OK | MB_ICONERROR); }
            return std::process::ExitCode::FAILURE;
        }
        return std::process::ExitCode::SUCCESS;
    }
    if args.get(1).map(String::as_str) == Some("--uninstall-cleanup") {
        if services::self_update::managed() {
            settings::remove_autostart();
            services::cli_path::uninstall();
            services::theme_install::unregister_links();
            // The MSI deliberately skips this on a major upgrade.
            if let Err(e) = services::identity::remove_owned() {
                eprintln!("Couldn't remove notification identity. {e}");
                return std::process::ExitCode::FAILURE;
            }
        }
        return std::process::ExitCode::SUCCESS;
    }
    // A separate native root, even if the shell is hung. No service startup,
    // instance forwarding, log rotation, widget engines or registry changes.
    if args.get(1).map(String::as_str) == Some("--safe-mode") {
        // Keep recovery independent from services and configuration watchers.
        let language = std::fs::read_to_string(paths::config_file()).ok()
            .and_then(|text| config::validate(&text).ok()).map(|cfg| cfg.language).unwrap_or_default();
        locale::init(language);
        return settings::diagnostics::run_recovery();
    }
    if let Some(kind @ ("update-worker" | "update-worker-dry")) = args.get(1).map(String::as_str)
        && args.len() == 4
    {
        let dry = kind == "update-worker-dry";
        std::process::exit(services::installs::worker_main(std::path::Path::new(&args[2]), std::path::Path::new(&args[3]), dry));
    }
    // `vijver hook`: Claude Code's hooks as Vijver 0.5 and earlier installed them. The
    // Claude Code widget (widgets/claude-code) has its own hook command now and takes
    // these over; until it has, this exits at once and does nothing, so Claude Code
    // never starts a second Vijver.
    if args.get(1).map(String::as_str) == Some("hook") {
        std::process::exit(0);
    }
    // `vijver widget …`: the tools for widget authors (widget_cli.rs). They run here and
    // exit, before NSH would hand the command line to a running Vijver.
    if args.get(1).map(String::as_str) == Some("widget") {
        std::process::exit(widget_cli::main(&args[2..]));
    }
    // `vijver after-update <pid>`: the new exe a self-update put in place, started by
    // the old one (services/self_update.rs). It waits for that one to quit, then starts
    // the shell as usual.
    if args.get(1).map(String::as_str) == Some("after-update") {
        if let Some(pid) = args.get(2).and_then(|p| p.parse().ok()) {
            services::self_update::after_update(pid, args.get(3).and_then(|s| s.parse().ok()));
        }
    }
    // `vijver "vijver://theme?…"`: a theme link (services/theme_install.rs). A running
    // Vijver gets the command line from NSH's single instance; one that starts now
    // opens it once it's up.
    if let Some(url) = args.get(1).and_then(|a| ipc::link(a)) {
        if !ipc::running() {
            ipc::set_startup_link(url.to_string());
        }
    }
    // Only the launch that runs the shell writes the log file.
    logging::init(!ipc::running() && ipc::parse(std::env::args()).is_none());
    if let Some(args) = ipc::parse(std::env::args()) {
        // A mistake in a widget command shows here, in the terminal; `widget <id>` lists.
        match ipc::check(&args) {
            Ok(None) => {}
            Ok(Some(text)) => {
                parent_console();
                println!("{text}");
                std::process::exit(0);
            }
            Err(e) => {
                parent_console();
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        // No instance running: say so instead of starting a shell. (With one running,
        // NSH forwards the whole command line to it and exits.)
        if !ipc::running() {
            parent_console();
            eprintln!("Vijver is not running");
            std::process::exit(1);
        }
    }
    // The services run on their own threads and publish into
    // the hub before (and while) the UI exists.
    // A launch that will only hand its command line to the running instance starts
    // nothing (`lwm subscribe` and the other helpers would outlive it).
    if !ipc::running() {
        if services::identity::migrate(&args) {
            return std::process::ExitCode::SUCCESS;
        }
        config::init();
        locale::init(config::current().language);
        services::apps::init();
        services::first_party::adopt_claude_hooks();
        services::appmode::init();
        services::wm::init();
        services::media::init();
        services::power::init();
        services::audio::init();
        services::sysmon::init();
        services::sysmon::init_rates();
        services::wifi::init();
        services::bluetooth::init();
        services::notifications::init();
        services::installs::init();
        services::stopwatch::init();
        services::weather::init();
        services::screenshots::init();
        services::wallpaper::init();
        widgets::publish_consents();
        services::widget_watch::init(widgets::search_dirs());
        services::widget_backend::init();
        services::widget_dev::init();
        services::widget_install::init();
        services::brightness::init();
        services::keyboard::init();
        services::self_update::init();
        services::files::init();
        services::toggles::init();
        services::theme_install::register_links();
    }
    // The UI sets every widget engine serves: NSH's and Vijver's own `vijver/ui`.
    platform::set_ui_sets(widgets::ui_sets());
    // Widgets' views sit in a native component of their own (widget_host.rs).
    platform::set_components(components);
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<app::App>().capabilities_json(CAPABILITIES)),
        platform::AppOptions {
            title: "Vijver".to_owned(),
            app_id: ipc::APP_ID.to_owned(),
            single_instance: true,
            skip_taskbar: true,
            ..Default::default()
        },
    )
}
