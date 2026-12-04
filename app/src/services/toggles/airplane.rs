//! Airplane mode: Windows' radio manager (RMApi's RadioManagementAPI, the switch the
//! quick settings flyout uses; no documented interface). Its "system radio state" is
//! "radios enabled", so airplane mode is its opposite.

#![allow(non_snake_case)]

use std::ffi::c_void;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, interface};

const CLSID_RADIO_MANAGEMENT_API: GUID = GUID::from_u128(0x581333f6_28db_41be_bc7a_ff201f12f3f6);

#[interface("db3afbfb-08e6-46c6-aa70-bf9a34c30ab7")]
unsafe trait IRadioManager: IUnknown {
    fn IsRMSupported(&self, state: *mut u32) -> HRESULT;
    fn GetUIRadioInstances(&self, instances: *mut *mut c_void) -> HRESULT;
    /// `enabled`: radios on (airplane mode off). The other two aren't understood.
    fn GetSystemRadioState(&self, enabled: *mut i32, unknown: *mut i32, reason: *mut u32) -> HRESULT;
    fn SetSystemRadioState(&self, enabled: i32) -> HRESULT;
    fn Refresh(&self) -> HRESULT;
}

fn manager() -> Option<IRadioManager> {
    // SAFETY: COM on this thread (a second call, or another model, only fails harmlessly).
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_RADIO_MANAGEMENT_API, None, CLSCTX_ALL).ok()
    }
}

/// `None` where Windows has no radio manager.
pub fn is_on() -> Option<bool> {
    let m = manager()?;
    let (mut enabled, mut unknown, mut reason) = (0i32, 0i32, 0u32);
    // SAFETY: plain out parameters.
    unsafe { m.GetSystemRadioState(&mut enabled, &mut unknown, &mut reason) }.ok().ok()?;
    Some(enabled == 0)
}

pub fn set(on: bool) -> Result<(), String> {
    let m = manager().ok_or("no radio manager")?;
    // SAFETY: a plain call.
    unsafe {
        m.SetSystemRadioState(if on { 0 } else { 1 }).ok().map_err(|e| format!("airplane mode: {e}"))?;
        let _ = m.Refresh();
    }
    Ok(())
}
