//! Live diagnostics in Settings and a standalone recovery window.

use crate::locale::Msg;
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
            .child(pill(Msg::SettingsFolder.text(), false, move || open(paths::config_dir())))
            .child(pill(Msg::OpenLog.text(), false, move || open(paths::log_file()))))
        .child(ui(move || SharedString::from(error.get()), 13.0).text_color(tok(|t| t.status_danger)).hide_if(move || error.get().is_empty()))
}

/// Export only a fixed set of service states and counts. Never serialize hub
/// snapshots, TOML errors, live window titles, URLs or backend output.
fn report(safe: bool) -> String {
    use installs::Check;
    let saved = std::fs::read_to_string(paths::config_file()).ok().and_then(|s| config::validate(&s).ok());
    let mut lines = vec![
        format!("Vijver {}", env!("CARGO_PKG_VERSION")),
        format!("Platform · Windows {}", std::env::consts::ARCH),
        format!("Mode · {}", if safe { "safe" } else { "desktop" }),
        format!("Package · {}", if self_update::managed() { "MSI" } else { "standalone" }),
        format!("Saved configuration valid · {}", saved.is_some()),
    ];
    if let Some(c) = saved {
        lines.push(format!("Profiles · {}", c.sidebar.profile_names().len()));
        lines.push(format!("Pinned displays · {}", c.sidebar.monitor_profiles.len()));
    }
    if !safe {
        let w = hub::get::<wm::WorkspacesState>("workspaces").unwrap_or_default();
        let kind = wm::Kind::from_id(&w.manager).map_or("detecting", |m| m.id());
        lines.push(format!("Window manager · {kind}, connected {}", w.available));
        lines.push(format!("Sidebar displays · {}", hub::get::<Vec<String>>("sidebar-devices").unwrap_or_default().len()));
        let widgets = hub::get::<widget_backend::Statuses>("widget-backends").unwrap_or_default();
        let failing = widgets.0.values().filter(|s| s.status != "running" || !s.error.is_empty()).count();
        let retries: u64 = widgets.0.values().map(|s| u64::from(s.restarts)).sum();
        lines.push(format!("Widget backends · {} total, {failing} with problems, {retries} retries", widgets.0.len()));
        let check = hub::with::<installs::InstallsState, _>("installs", |s| match s.map(|i| &i.updates.check) {
            Some(Check::Failed(_)) => "failed",
            Some(Check::Unavailable(_)) => "unavailable",
            Some(Check::Checking) => "checking",
            Some(Check::Ready) => "ready",
            _ => "idle",
        });
        lines.push(format!("winget · {check}"));
        let access = hub::with::<notifications::NotificationsState, _>("notifications", |s| s.is_some_and(|n| n.status == "ok"));
        lines.push(format!("Notification access · {access}"));
        for key in ["launcher-hotkey", "overview-hotkey"] {
            let status = match hub::get::<(String, bool)>(key) {
                None => "pending",
                Some((s, _)) if s.is_empty() => "disabled",
                Some((_, true)) => "registered",
                _ => "unavailable",
            };
            lines.push(format!("{key} · {status}"));
        }
        let backup_ok = hub::get::<String>("backup-error").is_some_and(|e| e.is_empty());
        lines.push(format!("Automatic backup healthy · {backup_ok}"));
    }
    lines.join("\r\n") + "\r\n"
}

fn report_button(safe: bool) -> View {
    let result = signal(String::new());
    view().gap(px(5.0))
        .child(view().flex_row().child(pill(Msg::ExportReport.text(), false, move || {
            spawn(async move {
                let saved = blocking(move || config::recovery::export_file("diagnostics", "txt", report(safe).as_bytes())).await;
                result.set(match saved {
                    Ok(Ok(path)) => format!("{} {}", Msg::Saved.text(), path.display()),
                    Ok(Err(e)) => e,
                    Err(_) => "Couldn't export the report.".into(),
                });
            });
        })))
        .child(ui(Msg::ReportInfo.text(), 12.0).opacity(0.7).line_height(px(18.0)))
        .child(ui(move || SharedString::from(result.get()), 13.0).line_height(px(19.0)).hide_if(move || result.get().is_empty()))
}

fn widget_status(name: &str, states: &widget_backend::Statuses, grants: &crate::widgets::Consents) -> Status {
    let Some(widget) = crate::widgets::find(name) else { return Err("Missing widget or invalid manifest.".into()) };
    if let Err(e) = widget.code {
        return Err(format!("Widget compile error. {}", e.lines().next().unwrap_or_default()));
    }
    if crate::widgets::consent_of(name, &widget.manifest, grants) == crate::widgets::Consent::Pending {
        return Err("Needs permission. Review in Sidebar.".into());
    }
    if widget.manifest.get("backend").is_none() {
        return Ok("Card compiled · No backend".into());
    }
    let Some(s) = states.0.get(name) else { return Ok("Waiting for backend…".into()) };
    let label = format!("Backend {} · {} retries", s.status, s.restarts);
    if s.error.is_empty() && s.status == "running" { Ok(label) } else { Err(format!("{label}\n{}", s.error)) }
}

fn widget_rows() -> View {
    use services::{widget_dev, widget_watch};
    let config = hub::subscribe::<config::Config>("config");
    let devices = hub::subscribe::<Vec<String>>("sidebar-devices");
    let dev = hub::subscribe::<widget_dev::DevWidgets>("dev-widgets");
    let files = hub::subscribe::<widget_watch::WidgetFiles>("widget-files");
    let revision = hub::subscribe::<u64>("widgets-revision");
    let statuses = hub::subscribe::<widget_backend::Statuses>("widget-backends");
    let grants = hub::subscribe::<crate::widgets::Consents>("widget-consents");
    let active = move || {
        let _ = devices.get();
        let mut names = config.get().unwrap_or_default().sidebar.visible_names();
        names.extend(dev.get().unwrap_or_default().0);
        names.into_iter().filter(|id| !crate::cards::is_builtin(id)).collect::<Vec<_>>()
    };
    view().gap(px(6.0)).child(each(active, |id: &String| id.clone(), move |id, _| {
        let note = signal(String::new());
        let title = id.get_untracked();
        view().p(px(12.0)).gap(px(4.0)).rounded(px(10.0)).bg(tok(|t| fade(t.panel_text, 0.06)))
            .child(view().flex_row().items_center()
                .child(ui(title.clone(), 14.0).flex_1().font_weight(FontWeight::MEDIUM))
                .child(pill("Restart", false, move || {
                    let name = id.get_untracked();
                    spawn(async move {
                        let outcome = blocking(move || widget_watch::restart(&name)).await;
                        note.set(match outcome {
                            Ok(Ok(())) => "Restart requested".into(),
                            Ok(Err(reason)) => reason,
                            Err(_) => "Restart failed.".into(),
                        });
                    });
                }).label(format!("Restart {title}"))))
            .child(item("Widget health", move || {
                let _ = (files.get(), revision.get());
                widget_status(&id.get(), &statuses.get().unwrap_or_default(), &grants.get().unwrap_or_default())
            }))
            .child(ui(move || SharedString::from(note.get()), 12.0).hide_if(move || note.get().is_empty()))
    }))
}

fn assets(c: &config::Config) -> Status {
    let mut missing = std::collections::BTreeSet::new();
    let themes = crate::theme::available();
    let active = if c.appearance.follow_windows { vec![&c.appearance.light, &c.appearance.dark] } else { vec![&c.theme] };
    for name in active.into_iter().chain(c.displays.all_monitors().filter_map(|(_, m)| m.theme.as_ref())) {
        if !themes.iter().any(|(id, _)| id == name || (id.eq_ignore_ascii_case(name) && paths::config_dir().join("themes").join(format!("{name}.json")).is_file())) { missing.insert(format!("Theme · {name}")); }
    }
    let s = &c.sidebar;
    for name in s.cards.iter().chain(&s.bottom).chain(s.profiles.values().flat_map(|l| l.cards.iter().chain(&l.bottom))) {
        if !crate::cards::is_builtin(name) && crate::widgets::locate(name).is_none() {
            missing.insert(format!("Widget · {name}"));
        }
    }
    if missing.is_empty() { Ok("Configured themes and widgets found".into()) }
    else { Err(format!("Missing or unreadable\n{}", missing.into_iter().collect::<Vec<_>>().join("\n"))) }
}

fn migration_status() -> View {
    use services::cli_path::Migration;
    let identity = hub::subscribe::<Status>("identity-migration");
    let path = hub::subscribe::<Migration>("path-migration");
    let candidate = move || match path.get() {
        Some(Migration::Offer(entry)) => Some(entry),
        _ => None,
    };
    let reviewing = signal(None::<String>);
    let confirming = move || reviewing.get().is_some_and(|entry| Some(entry) == candidate());
    view().gap(px(5.0))
        .child(item("Notification migration", move || identity.get().unwrap_or_else(|| Ok(String::new())))
            .hide_if(move || identity.get().is_none()))
        .child(item("Portable installation · PATH", move || match path.get() {
            Some(Migration::Offer(entry)) => Ok(format!(
                "Your user PATH still includes this older folder. Other programs may use it too. Removing the entry leaves all files in place.\n{entry}"
            )),
            Some(Migration::Removed) => Ok("Removed the entry. Open a new terminal to use the updated PATH.".into()),
            Some(Migration::Failed(e)) => Err(format!("Couldn't migrate PATH. {e}")),
            _ => Ok(String::new()),
        }).hide_if(move || matches!(path.get(), None | Some(Migration::None))))
        .child(view().flex_row().gap(px(8.0))
            .child(pill(move || SharedString::from(if confirming() { "Confirm removal" } else { "Remove old PATH entry" }), false, move || {
                let Some(entry) = candidate() else { return };
                if confirming() {
                    reviewing.set(None);
                    blocking(move || services::cli_path::remove_legacy(&entry));
                } else {
                    reviewing.set(Some(entry));
                }
            }))
            .child(pill("Cancel", false, move || reviewing.set(None)).hide_if(move || !confirming()))
            .hide_if(move || candidate().is_none()))
}

pub fn page() -> View {
    let saved = hub::subscribe::<config::Config>("config");
    let revision = hub::subscribe::<u64>("widgets-revision");
    let themes = hub::subscribe::<u64>("themes-revision");
    let files_changed = hub::subscribe::<services::widget_watch::WidgetFiles>("widget-files");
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
        .child(item("Themes and widgets", move || {
            let _ = (themes.get(), revision.get(), files_changed.get());
            saved.with(|cfg| cfg.as_ref().map_or_else(|| Err("Waiting for valid settings.".into()), assets))
        }))
        .child(item("Window manager", move || wm.with(|state| match state {
            Some(w) if w.available => Ok(format!("{} connected", w.manager_name)),
            Some(w) => Err(format!("{} unavailable. Check your window manager selection in System.", w.manager_name)),
            None => Ok("Starting…".into()),
        })))
        .child(item("Notifications", move || notifications.with(|s| notification_access(s.as_ref().map_or("starting", |n| n.status)))))
        .child(migration_status())
        .child(item("Launcher shortcut", move || shortcut(launcher.get())))
        .child(item("Overview shortcut", move || shortcut(overview.get())))
        .child(item("Widget backends", move || backends(&widgets.get().unwrap_or_default())))
        .child(widget_rows())
        .child(item("App updates", move || installs.with(|s| s.as_ref().map_or_else(|| Ok("Starting…".into()), |i| winget(&i.updates)))))
        .child(row(nav_row("Review app updates", "winget", true, || false, || super::open_page("updates"))))
        .child(item("Vijver updates", move || {
            let s = release.get().unwrap_or_default();
            if !s.error.is_empty() { return Err(s.error); }
            Ok(format!("Version {} · {}", s.current, s.status))
        }))
        .child(report_button(false))
        .child(heading("Recovery"))
        .child(row(nav_row(Msg::Recovery.text(), "Restore or import", true, || false, || super::open_page("recovery"))))
        .child(ui("If the shell won't start, run vijver --safe-mode from its folder.", 13.0).line_height(px(19.0)))
        .child(files())
}

/// Read the file for diagnosis only. Do not initialize the configuration hub,
/// follow theme references or load code from any configured widget.
pub(super) fn inspect_config() -> Status {
    let text = std::fs::read_to_string(paths::config_file()).map_err(|e| format!("Couldn't read config.toml. {e}"))?;
    let saved = config::validate(&text)?;
    let external: Vec<_> = saved.sidebar.cards.iter().chain(&saved.sidebar.bottom)
        .filter(|id| !crate::cards::is_builtin(id)).cloned().collect();
    let themes = if saved.appearance.follow_windows {
        format!("{} (light), {} (dark)", saved.appearance.light, saved.appearance.dark)
    } else {
        saved.theme
    };
    let widgets = if external.is_empty() { Msg::NoWidgets.text().into() } else { external.join(", ") };
    Ok(format!("{}\n{} · {themes}\n{} · {widgets}", Msg::Valid.text(), Msg::SavedTheme.text(), Msg::ExternalWidgets.text()))
}

#[component]
pub fn Recovery() -> impl IntoElement {
    register_fonts();
    install_theme_value(crate::theme::recovery_theme());
    let status = signal(Ok(Msg::Reading.text().to_string()));
    let refresh = move || {
        spawn(async move {
            status.set(blocking(inspect_config).await.unwrap_or_else(|_| Err("Configuration check failed.".into())));
        });
    };
    refresh();
    view().flex_1().bg(tok(|t| t.panel_fill))
        .child(scroll().flex_1().child(view().p(px(28.0)).gap(px(16.0))
            .child(ui(Msg::SafeMode.text(), 30.0).font_weight(FontWeight::MEDIUM))
            .child(ui(Msg::SafeIntro.text(), 14.0).line_height(px(21.0)))
            .child(item(Msg::SavedConfig.text(), move || status.get()))
            .child(files())
            .child(ui(Msg::SafeHelp.text(), 13.0).line_height(px(20.0)))
            .child(view().flex_row().gap(px(8.0))
                .child(pill(Msg::CheckAgain.text(), true, refresh))
                .child(pill(Msg::Close.text(), false, || { nsh_core::element::desktop::quit(); })))
            .child(report_button(true))
            .child(super::recovery::controls(Some(status)))))
}

pub fn run_recovery() -> std::process::ExitCode {
    use nsh_platform_windows as platform;
    platform::run_app(
        platform::AppSource::Rust(platform::Root::of::<Recovery>()),
        platform::AppOptions {
            app_id: "dev.vijver.recovery".into(),
            title: Msg::SafeMode.text().into(),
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
    fn asset_warnings_and_backend_errors_stay_out_of_exported_reports() {
        if !config::in_private_process() { return; }
        std::fs::create_dir_all(paths::config_dir()).unwrap();
        let saved = "theme = 'private-theme'\n[sidebar]\ncards = ['private-card']\n[widgets.demo]\ntoken = 'private-token'";
        std::fs::write(paths::config_file(), saved).unwrap();
        let warning = assets(&config::validate(saved).unwrap()).unwrap_err();
        assert!(warning.contains("private-theme") && warning.contains("private-card"));
        let mut states = widget_backend::Statuses::default();
        assert!(widget_status("private-card", &states, &Default::default()).is_err());
        states.0.insert("private-card".into(), widget_backend::Status {
            status: "failed".into(), error: "private-backend-log".into(), restarts: 3,
        });
        hub::publish("widget-backends", &states);
        hub::publish("config-error", &"private-error".to_string());
        let text = report(false);
        assert!(text.contains("1 with problems, 3 retries") && !text.contains("private"));
        let path = config::recovery::export_file("diagnostics", "txt", text.as_bytes()).unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), text);
        std::fs::write(paths::config_file(), "private-invalid = ").unwrap();
        let safe = report(true);
        assert!(safe.contains("valid · false") && !safe.contains("private") && !safe.contains("Widget backends"));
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
