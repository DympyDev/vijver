//! Battery and power mode (Pond's battery/State.qml: UPower + power-profiles-daemon).
//! Publishes `battery`.
//!
//! - Level / AC: GetSystemPowerStatus. Rate and capacities: WinRT AggregateBattery report
//!   (time to empty / to full are derived from them, like UPower does).
//! - Power mode: Windows' "power mode" overlay (Settings > System > Power), set through
//!   powrprof's PowerSetActiveOverlayScheme. Mapped to Pond's Eco / Balanced / Performance.

use crate::hub as state;
use serde::Serialize;
use std::time::Duration;
use windows::core::GUID;
use windows::Devices::Power::Battery;
use windows::System::Power::BatteryStatus;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

// Exported by powrprof.dll but absent from the SDK import library: resolve once at runtime.
type GetOverlay = unsafe extern "system" fn(*mut GUID) -> u32;
type SetOverlay = unsafe extern "system" fn(*const GUID) -> u32;

fn powrprof_fns() -> &'static (Option<GetOverlay>, Option<SetOverlay>) {
    static FNS: std::sync::OnceLock<(Option<GetOverlay>, Option<SetOverlay>)> = std::sync::OnceLock::new();
    FNS.get_or_init(|| {
        use windows::core::s;
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
        unsafe {
            let Ok(lib) = LoadLibraryA(s!("powrprof.dll")) else { return (None, None) };
            let get = GetProcAddress(lib, s!("PowerGetEffectiveOverlayScheme")).map(|f| std::mem::transmute_copy::<_, GetOverlay>(&f));
            let set = GetProcAddress(lib, s!("PowerSetActiveOverlayScheme")).map(|f| std::mem::transmute_copy::<_, SetOverlay>(&f));
            (get, set)
        }
    })
}

#[allow(non_snake_case)]
unsafe fn PowerGetEffectiveOverlayScheme(scheme: *mut GUID) -> u32 {
    match powrprof_fns().0 {
        Some(f) => unsafe { f(scheme) },
        None => 1,
    }
}

#[allow(non_snake_case)]
unsafe fn PowerSetActiveOverlayScheme(scheme: *const GUID) -> u32 {
    match powrprof_fns().1 {
        Some(f) => unsafe { f(scheme) },
        None => 1,
    }
}

const PROFILES: [(&str, GUID); 3] = [
    ("eco", GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a)),
    ("balanced", GUID::from_u128(0)),
    ("performance", GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238)),
];

#[derive(Serialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct BatteryState {
    pub present: bool,
    pub percentage: f64,
    /// Pond semantics: charging *or* plugged in.
    pub charging: bool,
    /// "charging" | "charged" | "discharging" | "unknown"
    pub status: String,
    /// Watts, positive while charging (0 when unknown).
    pub rate_watts: f64,
    pub time_to_empty: Option<u64>,
    pub time_to_full: Option<u64>,
    /// "eco" | "balanced" | "performance" | null when Windows reports another overlay.
    pub profile: Option<String>,
}

fn profile() -> Option<String> {
    let mut g = GUID::zeroed();
    if unsafe { PowerGetEffectiveOverlayScheme(&mut g) } != 0 {
        return None;
    }
    PROFILES.iter().find(|(_, id)| *id == g).map(|(n, _)| n.to_string())
}

fn read() -> BatteryState {
    let mut s = SYSTEM_POWER_STATUS::default();
    let ok = unsafe { GetSystemPowerStatus(&mut s) }.is_ok();
    let present = ok && s.BatteryFlag & 128 == 0 && s.BatteryFlag != 255 && s.BatteryLifePercent <= 100;
    let mut out = BatteryState { present, profile: profile(), status: "unknown".into(), ..Default::default() };
    if !present {
        return out;
    }
    out.percentage = s.BatteryLifePercent as f64;
    out.charging = s.ACLineStatus == 1 || s.BatteryFlag & 8 != 0;

    if let Ok(report) = Battery::AggregateBattery().and_then(|b| b.GetReport()) {
        let rate_mw = report.ChargeRateInMilliwatts().and_then(|r| r.Value()).unwrap_or(0) as f64;
        let remaining = report.RemainingCapacityInMilliwattHours().and_then(|r| r.Value()).unwrap_or(0) as f64;
        let full = report.FullChargeCapacityInMilliwattHours().and_then(|r| r.Value()).unwrap_or(0) as f64;
        out.rate_watts = rate_mw / 1000.0;
        out.status = match report.Status() {
            Ok(BatteryStatus::Charging) => "charging",
            Ok(BatteryStatus::Discharging) => "discharging",
            Ok(BatteryStatus::Idle) => "charged",
            _ => "unknown",
        }
        .into();
        if rate_mw > 0.0 && full > remaining {
            out.time_to_full = Some(((full - remaining) / rate_mw * 3600.0) as u64);
        } else if rate_mw < 0.0 && remaining > 0.0 {
            out.time_to_empty = Some((remaining / -rate_mw * 3600.0) as u64);
        }
    }
    if out.time_to_empty.is_none() && !out.charging && s.BatteryLifeTime != u32::MAX {
        out.time_to_empty = Some(s.BatteryLifeTime as u64);
    }
    out
}

pub fn init() {
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            let s = read();
            if last.as_ref() != Some(&s) {
                state::publish("battery", &s);
                last = Some(s);
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

pub fn power_set_profile(name: String) -> Result<(), String> {
    let (_, guid) = PROFILES.iter().find(|(n, _)| *n == name).ok_or("unknown profile")?;
    let rc = unsafe { PowerSetActiveOverlayScheme(guid) };
    if rc != 0 {
        return Err(format!("PowerSetActiveOverlayScheme failed ({rc})"));
    }
    state::publish("battery", &read());
    Ok(())
}
