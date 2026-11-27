mod config;
mod ipc;
mod paths;
mod services;
mod shell;
mod state;
mod theme;

use tauri::RunEvent;
use tauri_plugin_autostart::MacosLauncher;

/// The elevated winget helper (see main.rs and services/installs.rs).
pub fn update_worker(plan: &str, events: &str) -> i32 {
    services::installs::worker_main(std::path::Path::new(plan), std::path::Path::new(events))
}

pub fn claude_hook() -> i32 {
    services::claude_hooks::hook_main()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let ipc_call = ipc::parse(std::env::args());

    let app = tauri::Builder::default()
        // Third-party widget files (services/plugins.rs), loaded in sandboxed frames.
        .register_uri_scheme_protocol("vwidget", |_ctx, request| services::plugins::serve(&request))
        // Must be first: a second launch forwards its args here and exits.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| match ipc::parse(argv) {
            Some(args) => ipc::dispatch(app, &args),
            None => log::info!("already running"),
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .clear_targets()
                .level(log::LevelFilter::Info)
                .target(tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir { file_name: Some("vijver".into()) }))
                .target(tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout))
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| shell::launcher::on_shortcut(app, event.state))
                .build(),
        )
        .manage(state::Store::default())
        .invoke_handler(tauri::generate_handler![
            state::state_get,
            shell::sidebar_toggle,
            shell::sidebar_settled,
            shell::sidebar_region,
            shell::sidebar_keyboard,
            shell::sidebar_monitor,
            shell::wallpaper::wallpaper_data,
            shell::popup::popup_toggle,
            shell::popup::popup_close,
            shell::popup::popup_resize,
            theme::theme_set,
            theme::themes_list,
            theme::themes_open_folder,
            theme::theme_preview,
            theme::theme_file,
            theme::theme_save,
            theme::theme_delete,
            theme::theme_copy,
            theme::theme_paste,
            services::fonts::fonts_list,
            services::stopwatch::stopwatch_toggle,
            services::stopwatch::stopwatch_reset,
            services::stopwatch::stopwatch_label,
            services::stopwatch::stopwatch_open_log,
            services::stopwatch::timer_start,
            services::stopwatch::timer_cancel,
            services::docker::docker_action,
            services::docker::docker_desktop_start,
            services::claude_hooks::claude_hooks_status,
            services::claude::claude_open,
            services::plugins::plugin_storage_get,
            services::plugins::plugin_storage_set,
            services::plugins::plugins_open_folder,
            services::plugin_api::plugin_consent,
            services::plugin_api::plugin_fetch,
            services::plugin_api::plugin_exec,
            services::plugin_backend::plugin_backend_call,
            services::plugin_backend::plugin_log,
            services::plugin_install::plugin_pick_zip,
            services::plugin_install::plugin_zip_inspect,
            services::plugin_install::plugin_zip_install,
            services::plugin_install::plugin_zip_cancel,
            services::plugin_install::plugin_remove,
            services::plugin_install::plugin_zip_dropped,
            services::plugin_install::plugin_offer_take,
            services::plugin_updates::plugin_updates_check,
            services::plugin_updates::plugin_update_download,
            services::claude_hooks::claude_hooks_install,
            services::claude_hooks::claude_hooks_uninstall,
            services::icons::app_icon,
            services::leopard::wm_focus_workspace,
            services::leopard::wm_focus_window,
            services::leopard::wm_move_window,
            services::media::media_play_pause,
            services::media::media_next,
            services::media::media_previous,
            services::media::media_art,
            services::open_settings,
            services::audio::audio_set_volume,
            services::audio::audio_set_mute,
            services::audio::audio_set_default,
            services::power::power_set_profile,
            services::wifi::wifi_scan,
            services::wifi::wifi_set_enabled,
            services::wifi::wifi_connect,
            services::wifi::wifi_disconnect,
            services::wifi::wifi_forget,
            services::bluetooth::bt_set_enabled,
            services::bluetooth::bt_discover,
            services::bluetooth::bt_pair,
            services::bluetooth::bt_pair_confirm,
            services::bluetooth::bt_unpair,
            services::bluetooth::bt_open_settings,
            services::apps::launcher_apps,
            services::apps::launcher_history,
            services::apps::launcher_launch,
            services::apps::launcher_record,
            services::apps::open_url,
            services::apps::system_action,
            shell::launcher::launcher_hide,
            shell::launcher::launcher_show,
            shell::toast::toast_resize,
            shell::settings::settings_toggle,
            shell::settings::settings_open_page,
            shell::settings::settings_close,
            shell::settings::settings_session,
            shell::settings::settings_bluetooth,
            services::brightness::brightness_set,
            services::sysinfo::system_info,
            config::config_set,
            services::installs::installs_dismiss,
            services::installs::installs_launch,
            services::installs::updates_check,
            services::installs::updates_start,
            services::installs::updates_acknowledge,
            services::screenshots::screenshot_dismiss,
            services::screenshots::screenshot_copy,
            services::screenshots::screenshot_open,
            services::notifications::notifications_dismiss,
            services::notifications::notifications_clear,
            services::notifications::notifications_activate,
            config::open_config,
        ])
        .setup(move |app| {
            if ipc_call.is_some() {
                eprintln!("vijver is not running");
                std::process::exit(1);
            }
            let handle = app.handle();
            config::init(handle);
            services::leopard::init(handle);
            services::media::init(handle);
            services::power::init(handle);
            services::audio::init(handle);
            services::wifi::init(handle);
            services::bluetooth::init(handle);
            services::apps::init();
            // Before the sidebars exist, so their first look at the widget list finds it.
            services::plugin_install::init();
            services::plugins::init(handle);
            services::plugin_updates::init(handle);
            shell::init(handle)?;
            // These flash shell UI (toast, feedback), so they start once it exists.
            services::notifications::init(handle);
            services::brightness::init(handle);
            services::keyboard::init(handle);
            services::installs::init(handle);
            services::screenshots::init(handle);
            services::stopwatch::init(handle);
            services::sysmon::init(handle);
            services::weather::init(handle);
            services::docker::init(handle);
            services::claude::init(handle);
            services::plugin_backend::init(handle);
            log::info!("vijver started; config in {}", paths::config_dir().display());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building vijver");

    app.run(|_app, event| {
        if let RunEvent::Exit = event {
            shell::shutdown();
        }
    });
}
