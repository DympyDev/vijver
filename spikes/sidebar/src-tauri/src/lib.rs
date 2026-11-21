mod appbar;
mod lwm;
mod wallpaper;
mod wininfo;

use std::sync::Mutex;
use tauri::{Manager, RunEvent, WebviewWindow};

/// Pond: outer margin 10 + expanded card 156 = 166, collapsed 10 + 48 = 58 (logical px).
const EXPANDED_LOGICAL: f64 = 166.0;

struct Bar(Mutex<Option<isize>>);

fn hwnd_of(window: &WebviewWindow) -> isize {
    window.hwnd().expect("hwnd").0 as isize
}

#[tauri::command]
fn set_bar_width(window: WebviewWindow, logical: f64) -> appbar::AppBarReport {
    let scale = window.scale_factor().unwrap_or(1.0);
    appbar::set_width(wininfo::hwnd(hwnd_of(&window)), (logical * scale).round() as i32)
}

#[tauri::command]
fn lwm_snapshot() -> Result<Vec<serde_json::Value>, String> {
    lwm::snapshot()
}

#[tauri::command]
fn lwm_workspace(index: u32) -> Result<(), String> {
    lwm::run(&["workspace", &(index + 1).to_string()])
}

#[tauri::command]
fn window_infos(hwnds: Vec<isize>) -> Vec<wininfo::WindowInfo> {
    hwnds.into_iter().map(wininfo::info).collect()
}

/// Switch workspace first if needed, then foreground the window.
#[tauri::command]
async fn focus_window(hwnd: isize, workspace: Option<u32>) -> Result<bool, String> {
    if let Some(index) = workspace {
        lwm::run(&["workspace", &(index + 1).to_string()])?;
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    Ok(wininfo::focus(hwnd))
}

#[tauri::command]
fn wallpaper() -> Result<wallpaper::Wallpaper, String> {
    wallpaper::current()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .manage(Bar(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![
            set_bar_width, lwm_snapshot, lwm_workspace, window_infos, focus_window, wallpaper
        ])
        .setup(|app| {
            let window = app.get_webview_window("sidebar").expect("sidebar window");
            let hwnd = hwnd_of(&window);
            let h = wininfo::hwnd(hwnd);
            appbar::make_tool_window(h);
            appbar::register(h);
            *app.state::<Bar>().0.lock().unwrap() = Some(hwnd);
            let scale = window.scale_factor().unwrap_or(1.0);
            let report = appbar::set_width(h, (EXPANDED_LOGICAL * scale).round() as i32);
            println!("[appbar] {report:?}");
            appbar::make_tool_window(h);
            appbar::show_no_activate(h);
            lwm::spawn_stream(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            if let Some(hwnd) = handle.state::<Bar>().0.lock().unwrap().take() {
                appbar::remove(wininfo::hwnd(hwnd));
                println!("[appbar] removed");
            }
        }
    });
}
