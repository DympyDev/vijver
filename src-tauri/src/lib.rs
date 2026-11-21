mod config;
mod ipc;
mod paths;
mod services;
mod shell;
mod state;
mod theme;

use tauri::RunEvent;
use tauri_plugin_autostart::MacosLauncher;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let ipc_call = ipc::parse(std::env::args());

    let app = tauri::Builder::default()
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
        .manage(state::Store::default())
        .invoke_handler(tauri::generate_handler![
            state::state_get,
            shell::sidebar_toggle,
            shell::sidebar_settled,
            shell::sidebar_monitor,
            shell::wallpaper::wallpaper_data,
            shell::popup::popup_toggle,
            shell::popup::popup_close,
            shell::popup::popup_resize,
            theme::theme_set,
            services::icons::app_icon,
            services::leopard::wm_focus_workspace,
            services::leopard::wm_focus_window,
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
            shell::init(handle)?;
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
