//! Bluetooth (Pond's bluetooth/State.qml + actions.py, BlueZ → WinRT). Publishes `bluetooth`.
//!
//! - Paired devices (classic + LE) with live connection status; icons from the class of
//!   device / LE appearance.
//! - Nearby discovery with DeviceWatchers while the panel's Nearby page is open.
//! - Pairing via DeviceInformationCustomPairing; PIN comparison goes to the panel
//!   (`pairing` in the state) and waits for `bt_pair_confirm`.
//! - Not available as a public Windows API: connecting/disconnecting an already paired
//!   classic device. `bt_open_settings` hands that to Windows Settings.

use super::radios;
use crate::hub as state;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{Ref, HSTRING};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::{
    DeviceInformation, DeviceInformationCustomPairing, DeviceInformationKind, DeviceInformationUpdate, DevicePairingKinds,
    DevicePairingRequestedEventArgs, DevicePairingResultStatus, DeviceWatcher,
};
use windows::Devices::Radios::RadioKind;
use windows::Foundation::{Deferral, TypedEventHandler};

#[derive(Serialize, Clone, PartialEq)]
pub struct BtDevice {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub connected: bool,
}

#[derive(Serialize, Clone, PartialEq)]
pub struct Pairing {
    pub id: String,
    pub name: String,
    pub pin: String,
}

#[derive(Serialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothState {
    pub available: bool,
    pub enabled: bool,
    pub discovering: bool,
    pub paired: Vec<BtDevice>,
    pub nearby: Vec<BtDevice>,
    pub busy: Vec<String>,
    pub failed: Vec<String>,
    pub pairing: Option<Pairing>,
    pub error_text: String,
}

enum Msg {
    /// Something changed (a device's connection, the radio): read the paired devices
    /// again, at most every 30 s.
    Refresh,
    /// The panel opened: read them now (a device paired in Windows Settings shows).
    Reload,
    Discover(bool),
    NearbyAdded(String, String, String),
    NearbyRemoved(String),
    Busy(String, bool),
    Failed(String, String),
    PinRequest(Pairing),
}

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();
static PENDING_PIN: Mutex<Option<(DevicePairingRequestedEventArgs, Deferral)>> = Mutex::new(None);

fn send(m: Msg) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock().unwrap().send(m);
    }
}

fn classic_icon(raw: u32) -> &'static str {
    let major = (raw >> 8) & 0x1F;
    let minor = (raw >> 2) & 0x3F;
    match (major, minor) {
        (0x04, 0x05) => "speaker",
        (0x04, _) => "headphone",
        (0x02, _) => "phone",
        (0x05, m) if m & 0x10 != 0 => "keyboard",
        (0x05, m) if m & 0x20 != 0 => "mouse",
        _ => "bluetooth",
    }
}

fn le_icon(appearance: u16) -> &'static str {
    match (appearance >> 6, appearance & 0x3F) {
        (0x0F, 1) => "keyboard",
        (0x0F, 2) => "mouse",
        (0x01, _) => "phone",
        (0x25, _) | (0x29, _) => "headphone",
        _ => "bluetooth",
    }
}

/// Paired devices; also keeps the device objects (with change handlers) alive.
struct Paired {
    classic: Vec<BluetoothDevice>,
    le: Vec<BluetoothLEDevice>,
}

fn load_paired(tx: &Sender<Msg>) -> Paired {
    let mut out = Paired { classic: vec![], le: vec![] };
    let changed = |tx: Sender<Msg>| move || {
        let _ = tx.send(Msg::Refresh);
    };
    if let Ok(list) = BluetoothDevice::GetDeviceSelectorFromPairingState(true)
        .and_then(|sel| DeviceInformation::FindAllAsyncAqsFilter(&sel))
        .and_then(|op| op.join())
    {
        for info in list {
            if let Ok(d) = info.Id().and_then(|id| BluetoothDevice::FromIdAsync(&id)).and_then(|op| op.join()) {
                let f = changed(tx.clone());
                let _ = d.ConnectionStatusChanged(&TypedEventHandler::new(move |_: Ref<BluetoothDevice>, _: Ref<_>| {
                    f();
                    Ok(())
                }));
                out.classic.push(d);
            }
        }
    }
    if let Ok(list) = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)
        .and_then(|sel| DeviceInformation::FindAllAsyncAqsFilter(&sel))
        .and_then(|op| op.join())
    {
        for info in list {
            if let Ok(d) = info.Id().and_then(|id| BluetoothLEDevice::FromIdAsync(&id)).and_then(|op| op.join()) {
                let f = changed(tx.clone());
                let _ = d.ConnectionStatusChanged(&TypedEventHandler::new(move |_: Ref<BluetoothLEDevice>, _: Ref<_>| {
                    f();
                    Ok(())
                }));
                out.le.push(d);
            }
        }
    }
    out
}

fn paired_view(p: &Paired) -> Vec<BtDevice> {
    let mut v: Vec<BtDevice> = p
        .classic
        .iter()
        .filter_map(|d| {
            Some(BtDevice {
                id: d.DeviceId().ok()?.to_string(),
                name: d.Name().ok()?.to_string(),
                icon: classic_icon(d.ClassOfDevice().and_then(|c| c.RawValue()).unwrap_or(0)).into(),
                connected: d.ConnectionStatus().map(|s| s == BluetoothConnectionStatus::Connected).unwrap_or(false),
            })
        })
        .chain(p.le.iter().filter_map(|d| {
            Some(BtDevice {
                id: d.DeviceId().ok()?.to_string(),
                name: d.Name().ok()?.to_string(),
                icon: le_icon(d.Appearance().and_then(|a| a.RawValue()).unwrap_or(0)).into(),
                connected: d.ConnectionStatus().map(|s| s == BluetoothConnectionStatus::Connected).unwrap_or(false),
            })
        }))
        .collect();
    // Dual-mode devices (phones, some headsets) are registered twice, classic + LE:
    // show one row per name, keeping the connected / classic entry.
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(b.connected.cmp(&a.connected)));
    v.dedup_by(|later, kept| later.name == kept.name);
    v.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    v
}

const COD_PROPS: [&str; 1] = ["System.Devices.Aep.Bluetooth.Cod.Major"];

fn start_watchers() -> Vec<DeviceWatcher> {
    let mut watchers = Vec::new();
    for selector in [
        BluetoothDevice::GetDeviceSelectorFromPairingState(false),
        BluetoothLEDevice::GetDeviceSelectorFromPairingState(false),
    ]
    .into_iter()
    .flatten()
    {
        let props: Vec<HSTRING> = COD_PROPS.iter().map(|p| HSTRING::from(*p)).collect();
        let props = windows_collections::IIterable::<HSTRING>::from(props);
        let Ok(w) = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
            &selector,
            &props,
            DeviceInformationKind::AssociationEndpoint,
        ) else {
            continue;
        };
        let _ = w.Added(&TypedEventHandler::new(|_: Ref<DeviceWatcher>, info: Ref<DeviceInformation>| {
            if let Some(info) = info.as_ref() {
                let name = info.Name().map(|n| n.to_string()).unwrap_or_default();
                if !name.trim().is_empty() {
                    send(Msg::NearbyAdded(info.Id()?.to_string(), name, "bluetooth".into()));
                }
            }
            Ok(())
        }));
        // DeviceWatcher requires an Updated handler for advertisements to stream,
        // but we only act on Added/Removed; don't wake the worker loop on every packet.
        let _ = w.Updated(&TypedEventHandler::new(|_: Ref<DeviceWatcher>, _: Ref<DeviceInformationUpdate>| Ok(())));
        let _ = w.Removed(&TypedEventHandler::new(|_: Ref<DeviceWatcher>, u: Ref<DeviceInformationUpdate>| {
            if let Some(u) = u.as_ref() {
                send(Msg::NearbyRemoved(u.Id()?.to_string()));
            }
            Ok(())
        }));
        if w.Start().is_ok() {
            watchers.push(w);
        }
    }
    watchers
}

pub fn init() {
    let (tx, rx) = channel::<Msg>();
    let _ = TX.set(Mutex::new(tx.clone()));
    std::thread::spawn(move || {
        // Keep the WinRT Radio alive so StateChanged stays subscribed and State() is cheap.
        let mut radio = radios::find(RadioKind::Bluetooth);
        if let Some(r) = &radio {
            let t = tx.clone();
            let _ = r.StateChanged(&TypedEventHandler::new(move |_, _| {
                let _ = t.send(Msg::Refresh);
                Ok(())
            }));
        }
        let mut paired = load_paired(&tx);
        let mut last_reload = Instant::now();
        let mut nearby: BTreeMap<String, BtDevice> = BTreeMap::new();
        let mut watchers: Vec<DeviceWatcher> = Vec::new();
        let mut discover_until: Option<Instant> = None;
        let (mut busy, mut failed): (Vec<String>, Vec<String>) = (vec![], vec![]);
        let mut pairing: Option<Pairing> = None;
        let mut error_text = String::new();
        let mut last: Option<BluetoothState> = None;
        loop {
            let enabled = radio
                .as_ref()
                .and_then(|r| r.State().ok())
                .map(|s| s == windows::Devices::Radios::RadioState::On)
                .or_else(|| {
                    radio = radios::find(RadioKind::Bluetooth);
                    radio.as_ref().and_then(|r| r.State().ok()).map(|s| s == windows::Devices::Radios::RadioState::On)
                });
            let paired_list = paired_view(&paired);
            let s = BluetoothState {
                available: enabled.is_some(),
                enabled: enabled.unwrap_or(false),
                discovering: !watchers.is_empty(),
                nearby: nearby.values().filter(|d| !paired_list.iter().any(|p| p.name == d.name)).cloned().collect(),
                paired: paired_list,
                busy: busy.clone(),
                failed: failed.clone(),
                pairing: pairing.clone(),
                error_text: error_text.clone(),
            };
            if last.as_ref() != Some(&s) {
                state::publish("bluetooth", &s);
                last = Some(s);
            }
            let msg = rx.recv_timeout(Duration::from_secs(if !watchers.is_empty() { 10 } else { 30 }));
            if discover_until.map(|t| Instant::now() > t).unwrap_or(false) {
                watchers.drain(..).for_each(|w| drop(w.Stop()));
                discover_until = None;
            }
            match msg {
                Err(_) => {
                    // Only re-enumerate all WinRT paired devices while the Bluetooth panel is open.
                    if crate::popup::open_name() == Some("bluetooth") && last_reload.elapsed() > Duration::from_secs(30) {
                        paired = load_paired(&tx);
                        last_reload = Instant::now();
                    }
                }
                Ok(Msg::Refresh) => {
                    if last_reload.elapsed() > Duration::from_secs(30) {
                        paired = load_paired(&tx);
                        last_reload = Instant::now();
                    }
                }
                Ok(Msg::Reload) => {
                    paired = load_paired(&tx);
                    last_reload = Instant::now();
                }
                Ok(Msg::Discover(on)) => {
                    watchers.drain(..).for_each(|w| drop(w.Stop()));
                    if on {
                        nearby.clear();
                        watchers = start_watchers();
                        discover_until = Some(Instant::now() + Duration::from_secs(60));
                    }
                }
                Ok(Msg::NearbyAdded(id, name, icon)) => {
                    nearby.insert(id.clone(), BtDevice { id, name, icon, connected: false });
                }
                Ok(Msg::NearbyRemoved(id)) => {
                    nearby.remove(&id);
                }
                Ok(Msg::Busy(id, on)) => {
                    busy.retain(|b| *b != id);
                    if on {
                        failed.retain(|f| *f != id);
                        error_text.clear();
                        busy.push(id);
                    } else {
                        pairing = None;
                        paired = load_paired(&tx);
                        last_reload = Instant::now();
                    }
                }
                Ok(Msg::Failed(id, text)) => {
                    busy.retain(|b| *b != id);
                    failed.push(id);
                    error_text = text;
                    pairing = None;
                }
                Ok(Msg::PinRequest(p)) => pairing = Some(p),
            }
        }
    });
}

// ---------- commands ----------

pub fn bt_set_enabled(enabled: bool) -> Result<(), String> {
    radios::set(RadioKind::Bluetooth, enabled)?;
    send(Msg::Refresh);
    Ok(())
}

pub fn bt_discover(on: bool) {
    send(Msg::Discover(on));
}

/// Read the paired devices again now (the panel opening).
pub fn bt_reload() {
    send(Msg::Reload);
}

pub fn bt_pair(id: String, name: String) -> Result<(), String> {
    send(Msg::Busy(id.clone(), true));
    let result = ({
        let id = id.clone();
        move || -> Result<DevicePairingResultStatus, String> {
            let info = DeviceInformation::CreateFromIdAsync(&HSTRING::from(&id)).and_then(|op| op.join()).map_err(|e| e.to_string())?;
            let custom: DeviceInformationCustomPairing = info.Pairing().and_then(|p| p.Custom()).map_err(|e| e.to_string())?;
            let (pid, pname) = (id.clone(), name.clone());
            let _ = custom.PairingRequested(&TypedEventHandler::new(
                move |_: Ref<DeviceInformationCustomPairing>, args: Ref<DevicePairingRequestedEventArgs>| {
                    let Some(args) = args.as_ref() else { return Ok(()) };
                    match args.PairingKind()? {
                        DevicePairingKinds::ConfirmOnly => args.Accept()?,
                        _ => {
                            // Show the PIN and wait for the user (bt_pair_confirm).
                            let deferral = args.GetDeferral()?;
                            let pin = args.Pin().map(|p| p.to_string()).unwrap_or_default();
                            *PENDING_PIN.lock().unwrap() = Some((args.clone(), deferral));
                            send(Msg::PinRequest(Pairing { id: pid.clone(), name: pname.clone(), pin }));
                        }
                    }
                    Ok(())
                },
            ));
            let kinds = DevicePairingKinds::ConfirmOnly | DevicePairingKinds::DisplayPin | DevicePairingKinds::ConfirmPinMatch;
            let r = custom.PairAsync(kinds).and_then(|op| op.join()).map_err(|e| e.to_string())?;
            r.Status().map_err(|e| e.to_string())
        }
    })
    ();
    match result {
        Ok(DevicePairingResultStatus::Paired) | Ok(DevicePairingResultStatus::AlreadyPaired) => {
            send(Msg::Busy(id, false));
            Ok(())
        }
        Ok(status) => {
            let text = format!("Pairing failed ({status:?})");
            send(Msg::Failed(id, text.clone()));
            Err(text)
        }
        Err(e) => {
            send(Msg::Failed(id, e.clone()));
            Err(e)
        }
    }
}

pub fn bt_pair_confirm(accept: bool) {
    if let Some((args, deferral)) = PENDING_PIN.lock().unwrap().take() {
        if accept {
            let _ = args.Accept();
        }
        let _ = deferral.Complete();
    }
}

pub fn bt_unpair(id: String) -> Result<(), String> {
    send(Msg::Busy(id.clone(), true));
    let r = ({
        let id = id.clone();
        move || {
            DeviceInformation::CreateFromIdAsync(&HSTRING::from(&id))
                .and_then(|op| op.join())
                .and_then(|info| info.Pairing())
                .and_then(|p| p.UnpairAsync())
                .and_then(|op| op.join())
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
    })
    ();
    match &r {
        Ok(()) => send(Msg::Busy(id, false)),
        Err(e) => send(Msg::Failed(id, e.clone())),
    }
    r
}

/// Connecting a paired classic device has no public API; Windows Settings does it.
pub fn bt_open_settings() -> Result<(), String> {
    super::open_uri("ms-settings:bluetooth")
}
