//! Wi-Fi / Bluetooth radio on/off through Windows.Devices.Radios (the same switches as
//! the quick settings flyout; no admin rights needed).

use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};

pub fn find(kind: RadioKind) -> Option<Radio> {
    let radios = Radio::GetRadiosAsync().ok()?.join().ok()?;
    radios.into_iter().find(|r| r.Kind().map(|k| k == kind).unwrap_or(false))
}

pub fn is_on(kind: RadioKind) -> Option<bool> {
    find(kind).and_then(|r| r.State().ok()).map(|s| s == RadioState::On)
}

pub fn set(kind: RadioKind, on: bool) -> Result<(), String> {
    let access = Radio::RequestAccessAsync().and_then(|op| op.join()).map_err(|e| e.to_string())?;
    if access != RadioAccessStatus::Allowed {
        return Err(format!("radio access {access:?}"));
    }
    let radio = find(kind).ok_or("no radio")?;
    let result = radio
        .SetStateAsync(if on { RadioState::On } else { RadioState::Off })
        .and_then(|op| op.join())
        .map_err(|e| e.to_string())?;
    if result == RadioAccessStatus::Allowed { Ok(()) } else { Err(format!("radio {result:?}")) }
}
