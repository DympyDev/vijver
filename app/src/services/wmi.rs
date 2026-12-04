//! Small WMI helpers (brightness, system information). Call from a thread that has
//! COM initialised (MTA).

use windows::core::{BSTR, HSTRING, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IEnumWbemClassObject, IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
};

pub fn connect(namespace: &str) -> windows::core::Result<IWbemServices> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let services =
            locator.ConnectServer(&BSTR::from(namespace), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)?;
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

pub fn next(e: &IEnumWbemClassObject) -> Option<IWbemClassObject> {
    unsafe {
        let mut objs = [None];
        let mut n = 0u32;
        e.Next(WBEM_INFINITE, &mut objs, &mut n).ok().ok()?;
        if n == 0 { None } else { objs[0].take() }
    }
}

pub fn query(services: &IWbemServices, wql: &str) -> Vec<IWbemClassObject> {
    let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
    let Ok(e) = (unsafe { services.ExecQuery(&BSTR::from("WQL"), &BSTR::from(wql), flags, None) }) else {
        return vec![];
    };
    std::iter::from_fn(|| next(&e)).collect()
}

pub fn notifications(services: &IWbemServices, wql: &str) -> windows::core::Result<IEnumWbemClassObject> {
    let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
    unsafe { services.ExecNotificationQuery(&BSTR::from("WQL"), &BSTR::from(wql), flags, None) }
}

pub fn get(o: &IWbemClassObject, prop: &str) -> Option<VARIANT> {
    let name = HSTRING::from(prop);
    let mut v = VARIANT::default();
    unsafe { o.Get(PCWSTR(name.as_ptr()), 0, &mut v, None, None).ok()? };
    Some(v)
}

pub fn get_string(o: &IWbemClassObject, prop: &str) -> Option<String> {
    let v = get(o, prop)?;
    let s = BSTR::try_from(&v).ok()?.to_string();
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

pub fn get_i64(o: &IWbemClassObject, prop: &str) -> Option<i64> {
    let v = get(o, prop)?;
    i64::try_from(&v).ok().or_else(|| get_string(o, prop)?.parse().ok())
}

/// Call an instance method: `class` is the class name, `path` the instance's __PATH.
pub fn call(services: &IWbemServices, class: &str, path: &str, method: &str, args: &[(&str, VARIANT)]) -> windows::core::Result<()> {
    unsafe {
        let mut class_obj = None;
        services.GetObject(&BSTR::from(class), Default::default(), None, Some(&mut class_obj), None)?;
        let class_obj = class_obj.ok_or_else(windows::core::Error::empty)?;
        let method_name = HSTRING::from(method);
        let mut in_sig = None;
        class_obj.GetMethod(PCWSTR(method_name.as_ptr()), 0, &mut in_sig, std::ptr::null_mut())?;
        let in_sig = in_sig.ok_or_else(windows::core::Error::empty)?;
        let params = in_sig.SpawnInstance(0)?;
        for (name, value) in args {
            let n = HSTRING::from(*name);
            params.Put(PCWSTR(n.as_ptr()), 0, value, 0)?;
        }
        services.ExecMethod(&BSTR::from(path), &BSTR::from(method), Default::default(), None, &params, None, None)
    }
}
