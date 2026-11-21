//! Built-in display brightness through WMI (`root\WMI`: WmiMonitorBrightness for the
//! level, WmiMonitorBrightnessEvent for changes from the brightness keys, the Windows
//! slider or ambient-light adaptation, WmiMonitorBrightnessMethods to set it).
//! External monitors (DDC/CI) aren't covered.
//!
//! Publishes `brightness` = { available, value (0–1) } and flashes the feedback card
//! on changes Vijver didn't make itself (its own slider doesn't need the indicator).

use super::wmi;
use crate::{shell, state};
use serde::Serialize;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::VARIANT;

#[derive(Serialize, Clone, PartialEq)]
pub struct BrightnessState {
    pub available: bool,
    pub value: f32,
}

/// Levels set from Vijver's slider recently (they echo back as events).
static OWN: Mutex<Vec<(u8, Instant)>> = Mutex::new(Vec::new());
static SETTER: OnceLock<Mutex<Sender<u8>>> = OnceLock::new();

fn level(o: &windows::Win32::System::Wmi::IWbemClassObject, prop: &str) -> Option<u8> {
    wmi::get_i64(o, prop).map(|n| n.clamp(0, 100) as u8)
}

pub fn init(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let unavailable = BrightnessState { available: false, value: 0.0 };
        let services = match wmi::connect("ROOT\\WMI") {
            Ok(s) => s,
            Err(e) => {
                log::info!("brightness: WMI unavailable: {e}");
                return state::publish(&app, "brightness", &unavailable);
            }
        };
        let current = wmi::query(&services, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")
            .first()
            .and_then(|o| level(o, "CurrentBrightness"));
        let Some(mut value) = current else {
            log::info!("brightness: no built-in display");
            return state::publish(&app, "brightness", &unavailable);
        };
        state::publish(&app, "brightness", &BrightnessState { available: true, value: value as f32 / 100.0 });
        start_setter();
        let events = match wmi::notifications(&services, "SELECT * FROM WmiMonitorBrightnessEvent") {
            Ok(e) => e,
            Err(e) => return log::warn!("brightness: no change events: {e}"),
        };
        while let Some(o) = wmi::next(&events) {
            let Some(v) = level(&o, "Brightness") else { continue };
            if v == value {
                continue;
            }
            value = v;
            state::publish(&app, "brightness", &BrightnessState { available: true, value: v as f32 / 100.0 });
            let ours = {
                let mut own = OWN.lock().unwrap();
                own.retain(|(_, t)| t.elapsed() < Duration::from_secs(2));
                own.iter().any(|(l, _)| *l == v)
            };
            if !ours {
                shell::osd::show(&app, "brightness", 0);
            }
        }
        log::warn!("brightness: event stream ended");
    });
}

/// A worker that applies the latest requested level (slider drags send many).
fn start_setter() {
    let (tx, rx) = channel::<u8>();
    let _ = SETTER.set(Mutex::new(tx));
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(services) = wmi::connect("ROOT\\WMI") else { return };
        let Some(path) = wmi::query(&services, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")
            .first()
            .and_then(|o| wmi::get_string(o, "__PATH"))
        else {
            return log::warn!("brightness: no WmiMonitorBrightnessMethods instance");
        };
        while let Ok(mut level) = rx.recv() {
            for newer in rx.try_iter() {
                level = newer;
            }
            OWN.lock().unwrap().push((level, Instant::now()));
            let args = [("Timeout", VARIANT::from(0i32)), ("Brightness", VARIANT::from(level))];
            if let Err(e) = wmi::call(&services, "WmiMonitorBrightnessMethods", &path, "WmiSetBrightness", &args) {
                log::warn!("brightness: set failed: {e}");
            }
        }
    });
}

#[tauri::command]
pub fn brightness_set(value: f32) -> Result<(), String> {
    let level = (value.clamp(0.0, 1.0) * 100.0).round() as u8;
    SETTER.get().ok_or("brightness control unavailable")?.lock().unwrap().send(level).map_err(|e| e.to_string())
}
