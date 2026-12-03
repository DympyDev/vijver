//! Do Not Disturb: Windows' quiet hours settings (wpnapps.dll's QuietHoursSettings, an
//! out-of-process COM class with no documented interface). The profile the user picked
//! is "Unrestricted" while it's off and "PriorityOnly" while it's on, as the quick
//! settings flyout sets it. (Writing the WNF state or the CloudStore record instead
//! doesn't take on current builds.)

#![allow(non_snake_case)]

use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, PCWSTR, PWSTR, interface};

const CLSID_QUIET_HOURS_SETTINGS: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
const OFF: &str = "Microsoft.QuietHoursProfile.Unrestricted";
const ON: &str = "Microsoft.QuietHoursProfile.PriorityOnly";

#[interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuietHoursSettings: IUnknown {
    /// The string is CoTaskMemAlloc'd.
    fn get_UserSelectedProfile(&self, profile: *mut PWSTR) -> HRESULT;
    fn put_UserSelectedProfile(&self, profile: PCWSTR) -> HRESULT;
}

fn settings() -> Option<IQuietHoursSettings> {
    // SAFETY: COM on this thread (a second call, or another model, only fails harmlessly).
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_QUIET_HOURS_SETTINGS, None, CLSCTX_LOCAL_SERVER).ok()
    }
}

/// `None` where Windows has no quiet hours settings.
pub fn is_on() -> Option<bool> {
    let s = settings()?;
    let mut profile = PWSTR::null();
    // SAFETY: the out string is ours to free with CoTaskMemFree.
    unsafe {
        s.get_UserSelectedProfile(&mut profile).ok().ok()?;
        if profile.is_null() {
            return None;
        }
        let id = profile.to_string().unwrap_or_default();
        CoTaskMemFree(Some(profile.0 as *const _));
        Some(id != OFF)
    }
}

pub fn set(on: bool) -> Result<(), String> {
    let s = settings().ok_or("no quiet hours settings")?;
    let id = HSTRING::from(if on { ON } else { OFF });
    // SAFETY: `id` is a NUL-terminated string that outlives the call.
    unsafe { s.put_UserSelectedProfile(PCWSTR(id.as_ptr())) }.ok().map_err(|e| format!("do not disturb: {e}"))
}
