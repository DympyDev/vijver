//! Built-in display brightness through WMI (`root\WMI`: WmiMonitorBrightness for the
//! level, WmiMonitorBrightnessEvent for changes from the brightness keys, the Windows
//! slider or ambient-light adaptation, WmiMonitorBrightnessMethods to set it).
//! External displays use the on-demand DDC/CI worker below.
//!
//! Publishes `brightness` = { available, value (0–1) } and flashes the feedback card
//! on changes Vijver didn't make itself (its own slider doesn't need the indicator).

use super::wmi;
use crate::{hub as state, shell};
use serde::Serialize;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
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

pub fn init() {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let unavailable = BrightnessState { available: false, value: 0.0 };
        let services = match wmi::connect("ROOT\\WMI") {
            Ok(s) => s,
            Err(e) => {
                log::info!("brightness: WMI unavailable: {e}");
                return state::publish("brightness", &unavailable);
            }
        };
        let current = wmi::query(&services, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")
            .first()
            .and_then(|o| level(o, "CurrentBrightness"));
        let Some(mut value) = current else {
            log::info!("brightness: no built-in display");
            return state::publish("brightness", &unavailable);
        };
        state::publish("brightness", &BrightnessState { available: true, value: value as f32 / 100.0 });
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
            state::publish("brightness", &BrightnessState { available: true, value: v as f32 / 100.0 });
            let ours = {
                let mut own = OWN.lock().unwrap();
                own.retain(|(_, t)| t.elapsed() < Duration::from_secs(2));
                own.iter().any(|(l, _)| *l == v)
            };
            if !ours {
                shell::osd::show("brightness", 0);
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

/// One worker per open display control. Coalesce drags and release handles
/// after every transaction, including unsupported monitors and failed writes.
pub fn external(id: u64, reply: tokio::sync::mpsc::UnboundedSender<Result<f32, String>>) -> Sender<Option<f32>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        while let Ok(mut level) = rx.recv() {
            for next in rx.try_iter() { level = next; }
            if reply.send(transaction(id, level)).is_err() { break; }
        }
    });
    tx
}

fn raw_level(min: u32, max: u32, value: f32) -> Option<u32> {
    if max <= min || !value.is_finite() { return None; }
    Some(min + ((max-min) as f64 * value.clamp(0.,1.) as f64).round() as u32)
}

fn transaction(id: u64, level: Option<f32>) -> Result<f32, String> {
    use windows::Win32::Devices::Display::*;
    struct Physical(PHYSICAL_MONITOR);
    impl Drop for Physical {
        fn drop(&mut self) { unsafe { let _ = DestroyPhysicalMonitor(self.0.hPhysicalMonitor); } }
    }
    let unavailable = "DDC/CI unavailable. Check the monitor menu and cable.";
    let (screen, _) = crate::displays::native(id).ok_or("Display disconnected")?;
    // SAFETY: Only target an unambiguous single physical monitor. All
    // output buffers live through their calls and the handle is owned here.
    unsafe {
        let mut count = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &mut count).map_err(|_| unavailable)?;
        if count != 1 { return Err("Cannot target a mirrored or grouped display.".into()); }
        let mut physical = [PHYSICAL_MONITOR::default()];
        GetPhysicalMonitorsFromHMONITOR(screen, &mut physical).map_err(|_| unavailable)?;
        let owner = Physical(physical[0]);
        let h = owner.0.hPhysicalMonitor;
        let (mut caps, mut temperatures) = (0,0);
        if GetMonitorCapabilities(h, &mut caps, &mut temperatures) == 0 || caps & MC_CAPS_BRIGHTNESS == 0 {
            return Err(unavailable.into());
        }
        let (mut min,mut current,mut max) = (0,0,0);
        if GetMonitorBrightness(h, &mut min, &mut current, &mut max) == 0 || !(min..=max).contains(&current) || min == max {
            return Err(unavailable.into());
        }
        if let Some(value) = level {
            current = raw_level(min,max,value).ok_or(unavailable)?;
            if SetMonitorBrightness(h, current) == 0 { return Err("Monitor rejected the brightness change.".into()); }
        }
        Ok((current-min) as f32 / (max-min) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brightness_respects_monitor_range_and_rejects_bad_readings() {
        assert_eq!(raw_level(15, 215, 0.5), Some(115));
        assert_eq!(raw_level(15, 215, -0.5), Some(15));
        assert_eq!(raw_level(15, 215, 1.5), Some(215));
        assert_eq!(raw_level(15, 15, 0.), None);
        assert_eq!(raw_level(50, 0, 0.), None);
        assert_eq!(raw_level(0, 100, f32::NAN), None);
    }
}

pub fn brightness_set(value: f32) -> Result<(), String> {
    let level = (value.clamp(0.0, 1.0) * 100.0).round() as u8;
    SETTER.get().ok_or("brightness control unavailable")?.lock().unwrap().send(level).map_err(|e| e.to_string())
}
