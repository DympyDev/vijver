//! Built-in display brightness through WMI (`root\WMI`: WmiMonitorBrightness for the
//! level, WmiMonitorBrightnessEvent for changes from the brightness keys, the Windows
//! slider or ambient-light adaptation). External monitors (DDC/CI) aren't covered.
//!
//! Publishes `brightness` = { available, value (0–1) } and flashes the feedback card
//! on each change.

use crate::{shell, state};
use serde::Serialize;
use tauri::AppHandle;
use windows::core::{w, BSTR};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, EOAC_NONE,
    RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Wmi::{
    IEnumWbemClassObject, IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
};

#[derive(Serialize, Clone, PartialEq)]
pub struct BrightnessState {
    pub available: bool,
    pub value: f32,
}

unsafe fn connect() -> windows::core::Result<IWbemServices> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let services =
            locator.ConnectServer(&BSTR::from("ROOT\\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)?;
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(services)
    }
}

unsafe fn next(e: &IEnumWbemClassObject) -> Option<IWbemClassObject> {
    unsafe {
        let mut objs = [None];
        let mut n = 0u32;
        e.Next(WBEM_INFINITE, &mut objs, &mut n).ok().ok()?;
        if n == 0 { None } else { objs[0].take() }
    }
}

unsafe fn level(o: &IWbemClassObject, prop: windows::core::PCWSTR) -> Option<f32> {
    unsafe {
        let mut v = VARIANT::default();
        o.Get(prop, 0, &mut v, None, None).ok()?;
        let n = i32::try_from(&v).ok()?;
        Some((n as f32 / 100.0).clamp(0.0, 1.0))
    }
}

pub fn init(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let unavailable = BrightnessState { available: false, value: 0.0 };
        let services = match connect() {
            Ok(s) => s,
            Err(e) => {
                log::info!("brightness: WMI unavailable: {e}");
                return state::publish(&app, "brightness", &unavailable);
            }
        };
        let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
        let current = services
            .ExecQuery(&BSTR::from("WQL"), &BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE"), flags, None)
            .ok()
            .and_then(|e| next(&e))
            .and_then(|o| level(&o, w!("CurrentBrightness")));
        let Some(mut value) = current else {
            log::info!("brightness: no built-in display");
            return state::publish(&app, "brightness", &unavailable);
        };
        state::publish(&app, "brightness", &BrightnessState { available: true, value });
        let events = match services.ExecNotificationQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT * FROM WmiMonitorBrightnessEvent"),
            flags,
            None,
        ) {
            Ok(e) => e,
            Err(e) => return log::warn!("brightness: no change events: {e}"),
        };
        while let Some(o) = next(&events) {
            let Some(v) = level(&o, w!("Brightness")) else { continue };
            if (v - value).abs() < 0.001 {
                continue;
            }
            value = v;
            state::publish(&app, "brightness", &BrightnessState { available: true, value });
            shell::osd::show(&app, "brightness", 0);
        }
        log::warn!("brightness: event stream ended");
    });
}
