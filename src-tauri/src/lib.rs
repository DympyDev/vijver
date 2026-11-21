mod config;
mod ipc;
mod paths;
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
            shell::wallpaper::wallpaper_data,
            theme::theme_set,
        ])
        .setup(move |app| {
            if ipc_call.is_some() {
                eprintln!("vijver is not running");
                std::process::exit(1);
            }
            let handle = app.handle();
            config::init(handle);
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
