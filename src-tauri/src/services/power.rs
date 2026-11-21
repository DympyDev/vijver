//! Battery (Pond's battery/State.qml, UPower → GetSystemPowerStatus). Publishes `battery`.
//! Phase 3 adds power modes and the battery popup.

use crate::state;
use serde::Serialize;
use std::time::Duration;
use tauri::AppHandle;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Serialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct BatteryState {
    pub present: bool,
    pub percentage: f64,
    /// Pond: charging *or* on AC power.
    pub charging: bool,
}

fn read() -> BatteryState {
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
        return BatteryState::default();
    }
    let present = s.BatteryFlag & 128 == 0 && s.BatteryFlag != 255 && s.BatteryLifePercent <= 100;
    BatteryState {
        present,
        percentage: if present { s.BatteryLifePercent as f64 } else { 0.0 },
        charging: present && (s.ACLineStatus == 1 || s.BatteryFlag & 8 != 0),
    }
}

pub fn init(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            let s = read();
            if last.as_ref() != Some(&s) {
                state::publish(&app, "battery", &s);
                last = Some(s);
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}
