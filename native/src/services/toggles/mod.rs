//! Quick toggles (cards/toggles.rs): the switches that have no service of their own.
//! Wi-Fi, Bluetooth and mute come from theirs (`wifi`, `bluetooth`, `audio`); this
//! publishes `toggles` with the rest, `None` where the PC has no such thing.
//!
//! - Mobile data: the mobile broadband radio (Windows.Devices.Radios).
//! - Airplane mode: Windows' radio manager (undocumented COM, airplane.rs).
//! - Mobile hotspot: NetworkOperatorTetheringManager on the internet connection.
//! - Do Not Disturb: Windows' quiet hours (undocumented, dnd.rs).
//! - Night light: its CloudStore registry state, which Windows watches (night_light.rs).
//! - Dark mode: Windows' app and system modes in the registry, then a broadcast.
//! - Keep awake: SetThreadExecutionState on this service's thread, until turned off or
//!   Vijver quits.
//!
//! Read only while the widget is in a sidebar: every 3 s, and at once after a change.

mod airplane;
mod dnd;
mod night_light;

use crate::config;
use crate::hub::{self, AppHandle};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows::Devices::Radios::RadioKind;

#[derive(Clone, PartialEq, Default, Debug)]
pub struct TogglesState {
    pub mobile: Option<bool>,
    pub airplane: Option<bool>,
    pub hotspot: Option<bool>,
    pub dnd: Option<bool>,
    pub night_light: Option<bool>,
    pub dark_mode: Option<bool>,
    pub keep_awake: bool,
}

enum Msg {
    Refresh,
    KeepAwake(bool),
}

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();

fn send(msg: Msg) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock().unwrap().send(msg);
    }
}

fn shown(app: &AppHandle) -> bool {
    config::current(app).sidebar.shows("toggles")
}

/// Keep awake is on (the request lives on this service's thread).
static KEEP_AWAKE: AtomicBool = AtomicBool::new(false);

fn read() -> TogglesState {
    TogglesState {
        mobile: super::radios::is_on(RadioKind::MobileBroadband),
        airplane: airplane::is_on(),
        hotspot: hotspot::is_on(),
        dnd: dnd::is_on(),
        night_light: night_light::is_on(),
        dark_mode: Some(!crate::services::appmode::light()),
        keep_awake: KEEP_AWAKE.load(Ordering::Relaxed),
    }
}

/// Whether `id` is on now; `None` for one this PC doesn't have (a blocking call).
pub fn is_on(id: &str) -> Option<bool> {
    let audio = || hub::get::<crate::services::audio::AudioState>("audio");
    match id {
        "wifi" => hub::get::<crate::services::wifi::WifiState>("wifi").filter(|w| w.available).map(|w| w.enabled),
        "bluetooth" => hub::get::<crate::services::bluetooth::BluetoothState>("bluetooth").filter(|b| b.available).map(|b| b.enabled),
        "mute" => audio().filter(|a| a.output.available).map(|a| a.output.muted),
        "mic_mute" => audio().filter(|a| a.input.available).map(|a| a.input.muted),
        "mobile" => super::radios::is_on(RadioKind::MobileBroadband),
        "airplane" => airplane::is_on(),
        "hotspot" => hotspot::is_on(),
        "dnd" => dnd::is_on(),
        "night_light" => night_light::is_on(),
        "dark_mode" => Some(!crate::services::appmode::light()),
        "keep_awake" => Some(KEEP_AWAKE.load(Ordering::Relaxed)),
        _ => None,
    }
}

pub fn init(app: &AppHandle) {
    let app = *app;
    let (tx, rx) = channel();
    let _ = TX.set(Mutex::new(tx));
    std::thread::spawn(move || run(app, rx));
}

fn run(app: AppHandle, rx: Receiver<Msg>) {
    let mut last: Option<TogglesState> = None;
    loop {
        if shown(&app) {
            let now = read();
            if last.as_ref() != Some(&now) {
                hub::publish(&app, "toggles", &now);
                last = Some(now);
            }
        }
        match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Msg::Refresh) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Msg::KeepAwake(on)) => {
                KEEP_AWAKE.store(on, Ordering::Relaxed);
                awake(on);
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Keep the PC and its screens awake from this thread (the request is per thread and
/// ends with it).
fn awake(on: bool) {
    use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    let flags = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS };
    // SAFETY: a plain call.
    unsafe { SetThreadExecutionState(flags) };
    log::info!("keep awake: {}", if on { "on" } else { "off" });
}

/// Windows' Do Not Disturb is on: Vijver holds its toasts back too.
pub fn quiet() -> bool {
    dnd::is_on() == Some(true)
}

/// Turn `id` on or off (a blocking call: run it off the UI thread).
pub fn set(id: &str, on: bool) -> Result<(), String> {
    let result = match id {
        "wifi" => crate::services::wifi::wifi_set_enabled(on),
        "bluetooth" => crate::services::bluetooth::bt_set_enabled(on),
        "mute" | "mic_mute" => {
            let kind = if id == "mute" { "output" } else { "input" };
            let muted = hub::get::<crate::services::audio::AudioState>("audio").map(|a| if id == "mute" { a.output.muted } else { a.input.muted });
            if muted == Some(on) { Ok(()) } else { crate::services::audio::toggle_mute(kind) }
        }
        "mobile" => super::radios::set(RadioKind::MobileBroadband, on),
        "airplane" => airplane::set(on),
        "hotspot" => hotspot::set(on),
        "dnd" => dnd::set(on),
        "night_light" => night_light::set(on),
        "dark_mode" => dark_mode(on),
        "keep_awake" => {
            send(Msg::KeepAwake(on));
            Ok(())
        }
        other => Err(format!("unknown toggle {other}")),
    };
    if result.is_ok() {
        log::info!("toggle {id}: {}", if on { "on" } else { "off" });
    }
    send(Msg::Refresh);
    result
}

/// Windows' app and system modes, then the broadcast Settings sends so apps, the
/// taskbar and Explorer follow at once.
fn dark_mode(on: bool) -> Result<(), String> {
    use windows::Win32::Foundation::{ERROR_SUCCESS, LPARAM, WPARAM};
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, RegSetKeyValueW};
    use windows::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};
    use windows::core::w;
    let light: u32 = if on { 0 } else { 1 };
    for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
        // SAFETY: `light` outlives the call and the size is its own.
        let r = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                name,
                REG_DWORD.0,
                Some((&light as *const u32).cast()),
                4,
            )
        };
        if r != ERROR_SUCCESS {
            return Err(format!("dark mode: {r:?}"));
        }
    }
    let area = w!("ImmersiveColorSet");
    // SAFETY: `area` is a static string; the call waits at most 200 ms per window.
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(area.0 as isize), SMTO_ABORTIFHUNG, 200, None);
    }
    Ok(())
}

/// Mobile hotspot: sharing the internet connection over Wi-Fi.
mod hotspot {
    use windows::Networking::Connectivity::{ConnectionProfile, NetworkInformation};
    use windows::Networking::NetworkOperators::{NetworkOperatorTetheringManager, TetheringCapability, TetheringOperationStatus, TetheringOperationalState};

    fn manager() -> Option<NetworkOperatorTetheringManager> {
        let profile: ConnectionProfile = NetworkInformation::GetInternetConnectionProfile().ok()?;
        let capable = NetworkOperatorTetheringManager::GetTetheringCapabilityFromConnectionProfile(&profile).ok()?;
        if capable != TetheringCapability::Enabled {
            return None;
        }
        NetworkOperatorTetheringManager::CreateFromConnectionProfile(&profile).ok()
    }

    /// `None` without an internet connection to share, or a PC that can't.
    pub fn is_on() -> Option<bool> {
        let state = manager()?.TetheringOperationalState().ok()?;
        Some(state == TetheringOperationalState::On || state == TetheringOperationalState::InTransition)
    }

    pub fn set(on: bool) -> Result<(), String> {
        let m = manager().ok_or("no internet connection to share")?;
        let op = if on { m.StartTetheringAsync() } else { m.StopTetheringAsync() };
        let result = op.and_then(|op| op.join()).map_err(|e| e.to_string())?;
        let status = result.Status().map_err(|e| e.to_string())?;
        if status == TetheringOperationStatus::Success {
            Ok(())
        } else {
            let message = result.AdditionalErrorMessage().map(|m| m.to_string()).unwrap_or_default();
            Err(format!("hotspot {status:?} {message}"))
        }
    }
}
