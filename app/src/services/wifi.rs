//! Wi-Fi (Pond's wifi/State.qml, NetworkManager → native WLAN API). Publishes `wifi`.
//!
//! - Scan / list / connect / disconnect / forget: wlanapi on one thread that owns the
//!   handle. Joining a new network writes a WLAN profile; if that attempt fails, the
//!   profile is deleted again so a wrong password isn't remembered.
//! - On/off: Windows.Devices.Radios. Internet + wired status: NetworkInformation.
//! - Windows 11 24H2+ hides SSIDs from apps without Location access; that shows up as
//!   ERROR_ACCESS_DENIED from WlanGetAvailableNetworkList and is reported as
//!   `locationBlocked` so the panel can send the user to the privacy setting.
//! - Enterprise (802.1X) networks are joined through Windows Settings for now.

use super::radios;
use crate::hub as state;
use serde::Serialize;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{GUID, HSTRING, PCWSTR};
use windows::Devices::Radios::RadioKind;
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::WiFi::*;

const ERROR_ACCESS_DENIED: u32 = 5;
const REASON_PSK_MISMATCH: u32 = 0x48017; // WLAN_REASON_CODE_MSMSEC_PSK_MISMATCH_SUSPECTED

#[derive(Serialize, Clone, PartialEq)]
pub struct Network {
    pub ssid: String,
    pub signal: u32,
    pub bars: u8,
    pub secure: bool,
    pub known: bool,
    pub connected: bool,
    /// "open" | "psk" | "sae" | "owe" | "wep" | "enterprise"
    pub auth: String,
}

#[derive(Serialize, Clone, PartialEq)]
pub struct Wired {
    pub name: String,
}

#[derive(Serialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct WifiState {
    pub available: bool,
    pub enabled: bool,
    pub location_blocked: bool,
    pub networks: Vec<Network>,
    pub connected: Option<String>,
    pub wired: Option<Wired>,
    pub internet: bool,
    /// "idle" | "connecting" | "connected" | "failed"
    pub phase: String,
    pub status_text: String,
}

enum Msg {
    Refresh,
    Scan,
    /// WLAN notification: (code, reason, ssid)
    Notify(u32, u32, String),
    Connect { ssid: String, password: Option<String>, reply: Sender<Result<(), String>> },
    Disconnect(Sender<Result<(), String>>),
    Forget(String, Sender<Result<(), String>>),
}

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();

fn send(m: Msg) -> Result<(), String> {
    TX.get().ok_or("wifi service not running")?.lock().unwrap().send(m).map_err(|e| e.to_string())
}

fn ask(f: impl FnOnce(Sender<Result<(), String>>) -> Msg) -> Result<(), String> {
    let (tx, rx) = channel();
    send(f(tx))?;
    rx.recv_timeout(Duration::from_secs(10)).map_err(|e| e.to_string())?
}

unsafe extern "system" fn on_wlan(data: *mut L2_NOTIFICATION_DATA, _: *mut c_void) {
    unsafe {
        let Some(d) = data.as_ref() else { return };
        if d.NotificationSource != WLAN_NOTIFICATION_SOURCE_ACM {
            return;
        }
        let (mut reason, mut ssid) = (0, String::new());
        let code = d.NotificationCode;
        if (code == wlan_notification_acm_connection_complete.0 as u32
            || code == wlan_notification_acm_connection_attempt_fail.0 as u32)
            && !d.pData.is_null()
        {
            let c = &*(d.pData as *const WLAN_CONNECTION_NOTIFICATION_DATA);
            reason = c.wlanReasonCode;
            ssid = String::from_utf8_lossy(&c.dot11Ssid.ucSSID[..c.dot11Ssid.uSSIDLength.min(32) as usize]).into_owned();
        }
        if let Some(tx) = TX.get() {
            let _ = tx.lock().unwrap().send(Msg::Notify(code, reason, ssid));
        }
    }
}

fn auth_of(algo: DOT11_AUTH_ALGORITHM) -> &'static str {
    match algo.0 {
        1 => "open",
        2 => "wep",
        4 | 7 => "psk",
        9 => "sae",
        10 => "owe",
        _ => "enterprise", // WPA / RSNA / WPA3-Enterprise
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

fn profile_xml(ssid: &str, auth: &str, password: Option<&str>) -> Result<String, String> {
    let hex: String = ssid.bytes().map(|b| format!("{b:02X}")).collect();
    let (authentication, encryption) = match auth {
        "open" => ("open", "none"),
        "owe" => ("OWE", "AES"),
        "psk" => ("WPA2PSK", "AES"),
        "sae" => ("WPA3SAE", "AES"),
        other => return Err(format!("{other} networks are joined from Windows Settings")),
    };
    let key = match password {
        Some(p) if authentication != "open" && authentication != "OWE" => format!(
            "<sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>",
            xml_escape(p)
        ),
        _ => String::new(),
    };
    Ok(format!(
        r#"<?xml version="1.0"?><WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1"><name>{n}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{n}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security><authEncryption><authentication>{authentication}</authentication><encryption>{encryption}</encryption><useOneX>false</useOneX></authEncryption>{key}</security></MSM></WLANProfile>"#,
        n = xml_escape(ssid)
    ))
}

struct Wlan {
    handle: HANDLE,
    iface: Option<GUID>,
    /// Raw list entries from the last read: ssid -> (auth, profile name)
    profiles: BTreeMap<String, (String, Option<String>)>,
}

impl Wlan {
    fn open() -> Result<Self, String> {
        unsafe {
            let mut version = 0;
            let mut handle = HANDLE::default();
            let rc = WlanOpenHandle(2, None, &mut version, &mut handle);
            if rc != 0 {
                return Err(format!("WlanOpenHandle {rc}"));
            }
            let _ = WlanRegisterNotification(handle, WLAN_NOTIFICATION_SOURCE_ACM, true, Some(on_wlan), None, None, None);
            let mut w = Wlan { handle, iface: None, profiles: BTreeMap::new() };
            w.iface = w.first_interface();
            Ok(w)
        }
    }

    fn first_interface(&self) -> Option<GUID> {
        unsafe {
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            if WlanEnumInterfaces(self.handle, None, &mut list) != 0 || list.is_null() {
                return None;
            }
            let l = &*list;
            let guid = (l.dwNumberOfItems > 0).then(|| l.InterfaceInfo[0].InterfaceGuid);
            WlanFreeMemory(list as *const c_void);
            guid
        }
    }

    fn scan(&self) {
        if let Some(g) = self.iface {
            unsafe {
                let _ = WlanScan(self.handle, &g, None, None, None);
            }
        }
    }

    /// (networks, access denied)
    fn networks(&mut self) -> (Vec<Network>, bool) {
        let Some(g) = self.iface else { return (vec![], false) };
        unsafe {
            let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
            let rc = WlanGetAvailableNetworkList(self.handle, &g, 0, None, &mut list);
            if rc != 0 || list.is_null() {
                return (vec![], rc == ERROR_ACCESS_DENIED);
            }
            let l = &*list;
            let entries = std::slice::from_raw_parts(l.Network.as_ptr(), l.dwNumberOfItems as usize);
            let mut by_ssid: BTreeMap<String, Network> = BTreeMap::new();
            self.profiles.clear();
            for n in entries {
                let len = n.dot11Ssid.uSSIDLength.min(32) as usize;
                if len == 0 {
                    continue; // hidden network
                }
                let ssid = String::from_utf8_lossy(&n.dot11Ssid.ucSSID[..len]).into_owned();
                let profile = {
                    let end = n.strProfileName.iter().position(|&c| c == 0).unwrap_or(0);
                    (end > 0).then(|| String::from_utf16_lossy(&n.strProfileName[..end]))
                };
                let auth = if n.bSecurityEnabled.as_bool() { auth_of(n.dot11DefaultAuthAlgorithm) } else { "open" };
                let connected = n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0;
                let known = n.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0;
                let entry = by_ssid.entry(ssid.clone()).or_insert(Network {
                    ssid: ssid.clone(),
                    signal: 0,
                    bars: 1,
                    secure: auth != "open" && auth != "owe",
                    known: false,
                    connected: false,
                    auth: auth.into(),
                });
                entry.signal = entry.signal.max(n.wlanSignalQuality);
                entry.bars = if entry.signal >= 67 { 3 } else if entry.signal >= 34 { 2 } else { 1 };
                entry.known |= known;
                entry.connected |= connected;
                let slot = self.profiles.entry(ssid).or_insert((auth.into(), None));
                if profile.is_some() {
                    slot.1 = profile;
                }
            }
            WlanFreeMemory(list as *const c_void);
            let mut out: Vec<Network> = by_ssid.into_values().collect();
            // Pond: connected first, then known, then by signal.
            out.sort_by(|a, b| b.connected.cmp(&a.connected).then(b.known.cmp(&a.known)).then(b.signal.cmp(&a.signal)));
            (out, false)
        }
    }

    fn connect_profile(&self, profile: &str) -> Result<(), String> {
        let g = self.iface.ok_or("no Wi-Fi adapter")?;
        let name = HSTRING::from(profile);
        let params = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(name.as_ptr()),
            pDot11Ssid: std::ptr::null_mut(),
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: dot11_BSS_type_infrastructure,
            dwFlags: 0,
        };
        let rc = unsafe { WlanConnect(self.handle, &g, &params, None) };
        if rc == 0 { Ok(()) } else { Err(format!("WlanConnect {rc}")) }
    }

    fn set_profile(&self, xml: &str) -> Result<(), String> {
        let g = self.iface.ok_or("no Wi-Fi adapter")?;
        let xml = HSTRING::from(xml);
        let mut reason = 0;
        let rc = unsafe { WlanSetProfile(self.handle, &g, 0, PCWSTR(xml.as_ptr()), None, true, None, &mut reason) };
        if rc == 0 { Ok(()) } else { Err(format!("WlanSetProfile {rc} (reason {reason})")) }
    }

    fn delete_profile(&self, name: &str) -> Result<(), String> {
        let g = self.iface.ok_or("no Wi-Fi adapter")?;
        let n = HSTRING::from(name);
        let rc = unsafe { WlanDeleteProfile(self.handle, &g, PCWSTR(n.as_ptr()), None) };
        if rc == 0 { Ok(()) } else { Err(format!("WlanDeleteProfile {rc}")) }
    }

    fn disconnect(&self) -> Result<(), String> {
        let g = self.iface.ok_or("no Wi-Fi adapter")?;
        let rc = unsafe { WlanDisconnect(self.handle, &g, None) };
        if rc == 0 { Ok(()) } else { Err(format!("WlanDisconnect {rc}")) }
    }
}

fn reason_text(reason: u32) -> String {
    if reason == REASON_PSK_MISMATCH {
        return "Incorrect password".into();
    }
    let mut buf = [0u16; 256];
    unsafe {
        if WlanReasonCodeToString(reason, &mut buf, None) == 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            return String::from_utf16_lossy(&buf[..end]);
        }
    }
    format!("Couldn't connect ({reason:#x})")
}

/// Internet profile: (internet reachable, wired profile name if the active link is wired)
fn connectivity() -> (bool, Option<Wired>) {
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else { return (false, None) };
    let level = profile.GetNetworkConnectivityLevel().unwrap_or(NetworkConnectivityLevel::None);
    let internet = level == NetworkConnectivityLevel::InternetAccess;
    let wireless = profile.IsWlanConnectionProfile().unwrap_or(false) || profile.IsWwanConnectionProfile().unwrap_or(false);
    let wired = (!wireless && level != NetworkConnectivityLevel::None)
        .then(|| Wired { name: profile.ProfileName().map(|s| s.to_string()).unwrap_or_else(|_| "Ethernet".into()) });
    (internet, wired)
}

struct Attempt {
    ssid: String,
    created_profile: Option<String>,
    started: Instant,
}

pub fn init() {
    let (tx, rx) = channel::<Msg>();
    let _ = TX.set(Mutex::new(tx.clone()));
    {
        let tx = tx.clone();
        let _ = NetworkInformation::NetworkStatusChanged(&windows::Networking::Connectivity::NetworkStatusChangedEventHandler::new(move |_| {
            let _ = tx.send(Msg::Refresh);
            Ok(())
        }));
    }
    let radio = radios::find(RadioKind::WiFi);
    if let Some(radio) = &radio {
        let tx = tx.clone();
        let _ = radio.StateChanged(&windows::Foundation::TypedEventHandler::new(move |_, _| {
            let _ = tx.send(Msg::Refresh);
            Ok(())
        }));
    }

    std::thread::spawn(move || {
        // Keep the WinRT Radio alive so its StateChanged handler stays subscribed, and read
        // its State() directly instead of re-enumerating all radios every loop iteration.
        let mut radio = radio;
        let mut wlan = match Wlan::open() {
            Ok(w) => Some(w),
            Err(e) => {
                log::warn!("wifi: {e}");
                None
            }
        };
        let mut phase = ("idle".to_string(), String::new());
        let mut attempt: Option<Attempt> = None;
        let mut last: Option<WifiState> = None;
        if let Some(w) = &wlan {
            w.scan();
        }
        loop {
            let enabled = radio
                .as_ref()
                .and_then(|r| r.State().ok())
                .map(|s| s == windows::Devices::Radios::RadioState::On)
                .or_else(|| {
                    radio = radios::find(RadioKind::WiFi);
                    radio.as_ref().and_then(|r| r.State().ok()).map(|s| s == windows::Devices::Radios::RadioState::On)
                })
                .unwrap_or(wlan.as_ref().map(|w| w.iface.is_some()).unwrap_or(false));
            let (networks, location_blocked) = match (&mut wlan, enabled) {
                (Some(w), true) => w.networks(),
                _ => (vec![], false),
            };
            let (internet, wired) = connectivity();
            let connected = networks.iter().find(|n| n.connected).map(|n| n.ssid.clone());
            let s = WifiState {
                available: wlan.as_ref().map(|w| w.iface.is_some()).unwrap_or(false),
                enabled,
                location_blocked,
                networks,
                connected,
                wired,
                internet,
                phase: phase.0.clone(),
                status_text: phase.1.clone(),
            };
            if last.as_ref() != Some(&s) {
                state::publish("wifi", &s);
                last = Some(s);
            }

            let msg = rx.recv_timeout(Duration::from_secs(if attempt.is_some() { 1 } else { 20 }));
            if let Some(a) = &attempt {
                if a.started.elapsed() > Duration::from_secs(25) {
                    if let (Some(w), Some(p)) = (&wlan, &a.created_profile) {
                        let _ = w.delete_profile(p);
                    }
                    phase = ("failed".into(), "Couldn't connect".into());
                    attempt = None;
                }
            }
            let Ok(msg) = msg else {
                // Only run active off-channel WlanScan while the Wi-Fi panel is open
                // (avoids laptop battery drain and periodic game/call ping spikes at idle).
                if crate::popup::open_name() == Some("wifi") {
                    if let Some(w) = &wlan {
                        w.scan();
                    }
                }
                continue;
            };
            let Some(w) = wlan.as_mut() else {
                if let Msg::Connect { reply, .. } | Msg::Disconnect(reply) | Msg::Forget(_, reply) = msg {
                    let _ = reply.send(Err("no Wi-Fi adapter".into()));
                }
                continue;
            };
            match msg {
                Msg::Refresh => {}
                Msg::Scan => w.scan(),
                Msg::Notify(code, reason, ssid) => {
                    let complete = code == wlan_notification_acm_connection_complete.0 as u32;
                    let failed = code == wlan_notification_acm_connection_attempt_fail.0 as u32;
                    if let Some(a) = attempt.as_ref().filter(|a| a.ssid == ssid && (complete || failed)) {
                        if complete && reason == 0 {
                            phase = ("connected".into(), format!("Connected to {}", a.ssid));
                        } else {
                            if let Some(p) = &a.created_profile {
                                let _ = w.delete_profile(p);
                            }
                            phase = ("failed".into(), reason_text(reason));
                        }
                        attempt = None;
                    }
                }
                Msg::Connect { ssid, password, reply } => {
                    let (auth, profile) = w.profiles.get(&ssid).cloned().unwrap_or(("psk".into(), None));
                    let result = (|| {
                        let mut created = None;
                        let name = match (&profile, &password) {
                            (Some(p), None) => p.clone(),
                            _ => {
                                w.set_profile(&profile_xml(&ssid, &auth, password.as_deref())?)?;
                                created = Some(ssid.clone());
                                ssid.clone()
                            }
                        };
                        w.connect_profile(&name)?;
                        Ok::<_, String>(created)
                    })();
                    match result {
                        Ok(created) => {
                            phase = ("connecting".into(), format!("Connecting to {ssid}…"));
                            attempt = Some(Attempt { ssid, created_profile: created, started: Instant::now() });
                            let _ = reply.send(Ok(()));
                        }
                        Err(e) => {
                            phase = ("failed".into(), e.clone());
                            let _ = reply.send(Err(e));
                        }
                    }
                }
                Msg::Disconnect(reply) => {
                    let _ = reply.send(w.disconnect());
                }
                Msg::Forget(ssid, reply) => {
                    let name = w.profiles.get(&ssid).and_then(|(_, p)| p.clone()).unwrap_or(ssid);
                    let _ = reply.send(w.delete_profile(&name));
                }
            }
        }
    });
}

pub fn wifi_scan() -> Result<(), String> {
    send(Msg::Scan)
}

pub fn wifi_set_enabled(enabled: bool) -> Result<(), String> {
    radios::set(RadioKind::WiFi, enabled)?;
    send(Msg::Refresh)
}

pub fn wifi_connect(ssid: String, password: Option<String>) -> Result<(), String> {
    ask(|reply| Msg::Connect { ssid, password: password.filter(|p| !p.is_empty()), reply })
}

pub fn wifi_disconnect() -> Result<(), String> {
    ask(Msg::Disconnect)
}

pub fn wifi_forget(ssid: String) -> Result<(), String> {
    ask(|reply| Msg::Forget(ssid, reply))
}
