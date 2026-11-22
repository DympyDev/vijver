// Prevents an extra console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `vijver.exe update-worker <plan> <events>`: the elevated winget helper started by
    // "Update" in Settings (services/installs.rs). It never starts the shell.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("update-worker") && args.len() == 4 {
        std::process::exit(vijver_lib::update_worker(&args[2], &args[3]));
    }
    // `vijver.exe hook`: a Claude Code hook (services/claude_hooks.rs). Records the
    // session's state from stdin and exits at once; never starts the shell.
    if args.get(1).map(String::as_str) == Some("hook") {
        std::process::exit(vijver_lib::claude_hook());
    }
    vijver_lib::run()
}
