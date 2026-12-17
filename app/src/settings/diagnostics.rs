//! Live diagnostics in Settings and a standalone, read-only recovery window.

use super::controls::{heading, nav_row, pill, row, ui};
use crate::services::{self, installs, notifications, self_update, widget_backend, wm};
use crate::ui::*;
use crate::{config, hub, paths};
use nsh_core::prelude::*;

type Status = Result<String, String>;

fn item(label: &'static str, read: impl Fn() -> Status + 'static) -> View {
    let status = computed(read);
    view()
        .gap(px(4.0))
        .px(px(18.0))
        .py(px(12.0))
        .rounded(move || px(theme().panel_radius))
        .bg(tok(|t| fade(t.panel_text, 0.06)))
        .child(ui(label, 14.0).font_weight(FontWeight::MEDIUM))
        .child(ui(move || SharedString::from(status.get().unwrap_or_else(|e| e)), 13.0)
            .line_height(px(19.0))
            .text_color(move || if status.with(Result::is_err) { theme().status_danger } else { fade(theme().panel_text, 0.75) }))
}

fn shortcut(result: Option<(String, bool)>) -> Status {
    match result {
        None => Ok("Registering…".into()),
        Some((keys, _)) if keys.is_empty() => Ok("Disabled".into()),
        Some((keys, true)) => Ok(format!("{keys} registered")),
        Some((keys, false)) => Err(format!("{keys} unavailable. Choose another shortcut in System.")),
    }
}

fn notification_access(status: &str) -> Status {
    match status {
        "ok" => Ok("Access allowed".into()),
        "no-identity" => Err("Run identity.ps1 from the release folder and restart Vijver.".into()),
        "denied" => Err("Allow notification access in Windows Settings.".into()),
        "error" => Err("Windows notification listener unavailable. See the log.".into()),
        _ => Ok("Starting…".into()),
    }
}

fn backends(statuses: &widget_backend::Statuses) -> Status {
    let errors: Vec<_> = statuses.0.iter().filter(|(_, s)| s.status != "running" || !s.error.is_empty())
        .map(|(name, s)| format!("{name} ({}). {}", s.status, s.error)).collect();
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    if statuses.0.is_empty() {
        return Ok("No active backends".into());
    }
    Ok(format!("Running · {}", statuses.0.keys().cloned().collect::<Vec<_>>().join(", ")))
}

fn winget(updates: &installs::Updates) -> Status {
    match updates.error() {
        Some(e) => Err(format!("{}. {e}", updates.summary().trim_end_matches('.'))),
        None => Ok(updates.summary()),
    }
}

fn files() -> View {
    let error = signal(String::new());
    let open = move |path: std::path::PathBuf| {
        spawn(async move {
            let result = blocking(move || services::open_uri(&path.to_string_lossy())).await;
            error.set(match result {
                Ok(Ok(())) => String::new(),
                Ok(Err(e)) => e,
                Err(_) => "Couldn't open the file.".into(),
            });
        });
    };
    view()
        .gap(px(8.0))
        .child(view().flex_row().flex_wrap().gap(px(8.0))
            .child(pill("Open config.toml", false, move || open(paths::config_file())))
            .child(pill("Settings folder", false, move || open(paths::config_dir())))
            .child(pill("Open log", false, move || open(paths::log_file()))))
        .child(ui(move || SharedString::from(error.get()), 13.0).text_color(tok(|t| t.status_danger)).hide_if(move || error.get().is_empty()))
}

pub fn page() -> View {
    let config_error = hub::subscribe::<String>("config-error");
    let wm = hub::subscribe::<wm::WorkspacesState>("workspaces");
    let notifications = hub::subscribe::<notifications::NotificationsState>("notifications");
    let launcher = hub::subscribe::<(String, bool)>("launcher-hotkey");
    let overview = hub::subscribe::<(String, bool)>("overview-hotkey");
    let widgets = hub::subscribe::<widget_backend::Statuses>("widget-backends");
    let installs = hub::subscribe::<installs::InstallsState>("installs");
    let release = hub::subscribe::<self_update::SelfUpdate>("self-update");
    view().px(px(30.0)).gap(px(5.0))
        .child(item("Configuration", move || match config_error.get() {
            Some(e) if !e.is_empty() => Err(e),
            _ => Ok("Loaded".into()),
        }))
        .child(item("Window manager", move || wm.with(|state| match state {
            Some(w) if w.available => Ok(format!("{} connected", w.manager_name)),
            Some(w) => Err(format!("{} unavailable. Check your window manager selection in System.", w.manager_name)),
            None => Ok("Starting…".into()),
        })))
        .child(item("Notifications", move || notifications.with(|s| notification_access(s.as_ref().map_or("starting", |n| n.status)))))
        .child(item("Launcher shortcut", move || shortcut(launcher.get())))
        .child(item("Overview shortcut", move || shortcut(overview.get())))
        .child(item("Widget backends", move || backends(&widgets.get().unwrap_or_default())))
        .child(item("App updates", move || installs.with(|s| s.as_ref().map_or_else(|| Ok("Starting…".into()), |i| winget(&i.updates)))))
        .child(row(nav_row("Review app updates", "winget", true, || false, || super::open_page("updates"))))
        .child(item("Vijver updates", move || {
            let s = release.get().unwrap_or_default();
            if !s.error.is_empty() { return Err(s.error); }
            Ok(format!("Version {} · {}", s.current, s.status))
        }))
        .child(heading("Recovery"))
        .child(ui("If the shell won't start, run vijver --safe-mode from its folder.", 13.0).line_height(px(19.0)))
        .child(files())
}

/// Read the file for diagnosis only. Do not initialize the configuration hub,
/// follow theme references or load code from any configured widget.
fn inspect_config() -> Status {
    let text = std::fs::read_to_string(paths::config_file()).map_err(|e| format!("Couldn't read config.toml. {e}"))?;
    let saved: config::Config = toml::from_str(&text).map_err(|e| e.to_string())?;
    let external: Vec<_> = saved.sidebar.cards.iter().chain(&saved.sidebar.bottom)
        .filter(|id| !crate::cards::is_builtin(id)).cloned().collect();
    let themes = if saved.appearance.follow_windows {
        format!("{} (light), {} (dark)", saved.appearance.light, saved.appearance.dark)
    } else {
        saved.theme
    };
    let widgets = if external.is_empty() { "none".into() } else { external.join(", ") };
    Ok(format!("Valid configuration\nSaved theme · {themes}\nExternal widgets · {widgets}"))
}

#[component]
pub fn Recovery() -> impl IntoElement {
    register_fonts();
    install_theme_value(crate::theme::recovery_theme());
    let status = signal(Ok("Reading config.toml…".to_string()));
    let refresh = move || {
        spawn(async move {
            status.set(blocking(inspect_config).await.unwrap_or_else(|_| Err("Configuration check failed.".into())));
        });
    };
    refresh();
    view().flex_1().bg(tok(|t| t.panel_fill))
        .child(scroll().flex_1().child(view().p(px(28.0)).gap(px(16.0))
            .child(ui("Vijver safe mode", 30.0).font_weight(FontWeight::MEDIUM))
            .child(ui("This window uses the bundled theme. It runs without widgets or shell services and leaves your settings unchanged.", 14.0).line_height(px(21.0)))
            .child(item("Saved configuration", move || status.get()))
            .child(files())
            .child(ui("Fix any errors in config.toml. To isolate a theme or widget, move its file or folder out of the settings folder. Close this window and start Vijver normally to try again.", 13.0).line_height(px(20.0)))
            .child(view().flex_row().gap(px(8.0))
                .child(pill("Check again", true, refresh))
                .child(pill("Close", false, || { nsh_core::element::desktop::quit(); })))))
}

pub fn run_recovery() -> std::process::ExitCode {
    use nsh_platform_windows as platform;
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<Recovery>()),
        platform::AppOptions {
            app_id: "dev.vijver.recovery".into(),
            title: "Vijver safe mode".into(),
            size: (580, 510),
            ..Default::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_ignores_theme_overrides_and_never_activates_or_rewrites_config() {
        if !config::in_private_process() { return; }
        let themes = paths::config_dir().join("themes");
        std::fs::create_dir_all(&themes).unwrap();
        std::fs::write(themes.join("unthemed.json"), r#"{"label":"User override"}"#).unwrap();
        assert_eq!(crate::theme::recovery_theme().label, "Unthemed");
        let file = paths::config_file();
        assert!(inspect_config().is_err() && !file.exists());
        std::fs::write(&file, "theme = 123").unwrap();
        assert!(inspect_config().is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "theme = 123");
        let saved = "theme = 'custom'\n[sidebar]\ncards = ['clock', 'demo']\n[startup]\npath = true\n";
        std::fs::write(&file, saved).unwrap();
        let report = inspect_config().unwrap();
        assert!(report.contains("custom") && report.contains("demo") && !report.contains("clock"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), saved);
        assert!(hub::get::<config::Config>("config").is_none());
        assert!(!paths::widgets_dir().exists());
    }

    #[test]
    fn diagnostics_distinguish_disabled_missing_and_failing_services() {
        assert_eq!(super::super::page_name("diagnostics"), Some("diagnostics"));
        assert!(shortcut(Some((String::new(), false))).is_ok());
        assert!(shortcut(Some(("alt+space".into(), false))).is_err());
        assert!(notification_access("no-identity").unwrap_err().contains("identity.ps1"));
        assert!(notification_access("ok").is_ok());
        let updates = installs::Updates { check: installs::Check::Unavailable("missing".into()), ..Default::default() };
        assert!(winget(&updates).unwrap_err().contains("missing"));
        let mut states = widget_backend::Statuses::default();
        assert!(backends(&states).is_ok());
        states.0.insert("demo".into(), widget_backend::Status { status: "failed".into(), error: "missing exe".into(), restarts: 5 });
        let report = backends(&states).unwrap_err();
        assert!(report.contains("demo") && report.contains("missing exe"));
        states.0.clear();
        states.0.insert("claude".into(), widget_backend::Status { status: "running".into(), error: "Cannot read settings".into(), restarts: 0 });
        assert!(backends(&states).unwrap_err().contains("Cannot read settings"));
    }
}
