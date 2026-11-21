//! Audio devices and volume (Pond's audio/State.qml, PipeWire → Core Audio).
//! Publishes `audio` = { output, input } with devices, default device, volume, mute.
//!
//! Change notifications (device add/remove/default, volume/mute from keys or other apps)
//! come from IMMNotificationClient and IAudioEndpointVolumeCallback. Switching the
//! default device uses the undocumented IPolicyConfig (as EarTrumpet/SoundSwitch do).
#![allow(non_snake_case)] // COM method names in the IPolicyConfig declaration

use crate::state;
use serde::Serialize;
use std::ffi::c_void;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::AppHandle;
use windows::core::{implement, interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA,
    DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};

// ---------- published shape ----------

#[derive(Serialize, Clone, PartialEq, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Endpoint {
    pub available: bool,
    pub devices: Vec<Device>,
    pub default_id: Option<String>,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Serialize, Clone, PartialEq, Default)]
pub struct AudioState {
    pub output: Endpoint,
    pub input: Endpoint,
}

// ---------- IPolicyConfig (undocumented) ----------

#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    // Only SetDefaultEndpoint is used; the others just keep the vtable layout right.
    fn GetMixFormat(&self, id: PCWSTR, format: *mut *mut c_void) -> HRESULT;
    fn GetDeviceFormat(&self, id: PCWSTR, default: i32, format: *mut *mut c_void) -> HRESULT;
    fn ResetDeviceFormat(&self, id: PCWSTR) -> HRESULT;
    fn SetDeviceFormat(&self, id: PCWSTR, endpoint: *mut c_void, mix: *mut c_void) -> HRESULT;
    fn GetProcessingPeriod(&self, id: PCWSTR, default: i32, period: *mut i64, min: *mut i64) -> HRESULT;
    fn SetProcessingPeriod(&self, id: PCWSTR, period: *mut i64) -> HRESULT;
    fn GetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
    fn SetShareMode(&self, id: PCWSTR, mode: *mut c_void) -> HRESULT;
    fn GetPropertyValue(&self, id: PCWSTR, key: *const PROPERTYKEY, value: *mut c_void) -> HRESULT;
    fn SetPropertyValue(&self, id: PCWSTR, key: *const PROPERTYKEY, value: *mut c_void) -> HRESULT;
    fn SetDefaultEndpoint(&self, device_id: PCWSTR, role: ERole) -> HRESULT;
    fn SetEndpointVisibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
}
const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

// ---------- notifications ----------

enum Msg {
    Refresh,
    /// Output volume/mute changed by something other than Vijver's own sliders.
    Feedback,
    Command(Box<dyn FnOnce(&IMMDeviceEnumerator) -> Result<(), String> + Send>, Sender<Result<(), String>>),
}

#[implement(IMMNotificationClient)]
struct DeviceEvents(Sender<Msg>);

impl IMMNotificationClient_Impl for DeviceEvents_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        let _ = self.0.send(Msg::Refresh);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        let _ = self.0.send(Msg::Refresh);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        let _ = self.0.send(Msg::Refresh);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> windows::core::Result<()> {
        let _ = self.0.send(Msg::Refresh);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Event context Vijver's own sliders pass, so dragging them doesn't flash the feedback card.
const SLIDER_CONTEXT: GUID = GUID::from_u128(0x5669_6a76_6572_4f53_8000_736c69646572);

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeEvents(Sender<Msg>, /* output */ bool);

impl IAudioEndpointVolumeCallback_Impl for VolumeEvents_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        let ours = unsafe { data.as_ref() }.map(|d| d.guidEventContext == SLIDER_CONTEXT).unwrap_or(false);
        let _ = self.0.send(if self.1 && !ours { Msg::Feedback } else { Msg::Refresh });
        Ok(())
    }
}

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();

// ---------- reading ----------

unsafe fn device_id(d: &IMMDevice) -> Option<String> {
    unsafe {
        let p: PWSTR = d.GetId().ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

unsafe fn device_name(d: &IMMDevice) -> String {
    unsafe {
        d.OpenPropertyStore(STGM_READ)
            .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
            .map(|v| v.to_string())
            .unwrap_or_else(|_| "Unknown device".into())
    }
}

unsafe fn default_device(e: &IMMDeviceEnumerator, flow: EDataFlow) -> Option<IMMDevice> {
    unsafe { e.GetDefaultAudioEndpoint(flow, eMultimedia).ok() }
}

unsafe fn endpoint(e: &IMMDeviceEnumerator, flow: EDataFlow) -> Endpoint {
    unsafe {
        let mut devices = Vec::new();
        if let Ok(list) = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) {
            for i in 0..list.GetCount().unwrap_or(0) {
                if let Ok(d) = list.Item(i) {
                    if let Some(id) = device_id(&d) {
                        devices.push(Device { id, name: device_name(&d) });
                    }
                }
            }
        }
        devices.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        let default = default_device(e, flow);
        let vol = default.as_ref().and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok());
        Endpoint {
            available: default.is_some(),
            default_id: default.as_ref().and_then(|d| device_id(d)),
            volume: vol.as_ref().and_then(|v| v.GetMasterVolumeLevelScalar().ok()).unwrap_or(0.0),
            muted: vol.as_ref().and_then(|v| v.GetMute().ok()).map(|b| b.as_bool()).unwrap_or(false),
            devices,
        }
    }
}

fn flow_of(kind: &str) -> Result<EDataFlow, String> {
    match kind {
        "output" => Ok(eRender),
        "input" => Ok(eCapture),
        _ => Err(format!("unknown audio kind {kind}")),
    }
}

/// Run `f` on the audio thread (COM objects live there) and wait for the result.
fn run(f: impl FnOnce(&IMMDeviceEnumerator) -> Result<(), String> + Send + 'static) -> Result<(), String> {
    let tx = TX.get().ok_or("audio service not running")?.lock().unwrap().clone();
    let (rtx, rrx) = channel();
    tx.send(Msg::Command(Box::new(f), rtx)).map_err(|e| e.to_string())?;
    rrx.recv_timeout(Duration::from_secs(3)).map_err(|e| e.to_string())?
}

pub fn init(app: &AppHandle) {
    let app = app.clone();
    let (tx, rx): (Sender<Msg>, Receiver<Msg>) = channel();
    let _ = TX.set(Mutex::new(tx.clone()));
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator = match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            Ok(e) => e,
            Err(e) => return log::error!("audio: {e}"),
        };
        let device_events: IMMNotificationClient = DeviceEvents(tx.clone()).into();
        let _ = enumerator.RegisterEndpointNotificationCallback(&device_events);
        let output_events: IAudioEndpointVolumeCallback = VolumeEvents(tx.clone(), true).into();
        let input_events: IAudioEndpointVolumeCallback = VolumeEvents(tx.clone(), false).into();
        // Volume callbacks are per device: re-register on the current defaults after each refresh.
        let mut watched: Vec<(IAudioEndpointVolume, bool)> = Vec::new();
        let mut feedback = false;
        let mut last: Option<AudioState> = None;
        loop {
            for (v, output) in watched.drain(..) {
                let _ = v.UnregisterControlChangeNotify(if output { &output_events } else { &input_events });
            }
            for (flow, output) in [(eRender, true), (eCapture, false)] {
                if let Some(v) = default_device(&enumerator, flow).and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()) {
                    if v.RegisterControlChangeNotify(if output { &output_events } else { &input_events }).is_ok() {
                        watched.push((v, output));
                    }
                }
            }
            let s = AudioState { output: endpoint(&enumerator, eRender), input: endpoint(&enumerator, eCapture) };
            let changed = last.as_ref() != Some(&s);
            if changed {
                state::publish(&app, "audio", &s);
                last = Some(s);
            }
            // The change event can arrive after the new level was already published (an
            // IPC step runs on this thread), so don't require a change in this round.
            if std::mem::take(&mut feedback) {
                crate::shell::osd::show(&app, "volume", 0);
            }
            // Block for the next event; drain bursts (a volume drag fires dozens).
            let mut msgs = vec![match rx.recv() { Ok(m) => m, Err(_) => break }];
            std::thread::sleep(Duration::from_millis(16));
            msgs.extend(rx.try_iter());
            for m in msgs {
                match m {
                    Msg::Command(f, reply) => {
                        let _ = reply.send(f(&enumerator));
                    }
                    Msg::Feedback => feedback = true,
                    Msg::Refresh => {}
                }
            }
        }
    });
}

// ---------- commands ----------

#[tauri::command]
pub fn audio_set_volume(kind: String, volume: f32) -> Result<(), String> {
    let flow = flow_of(&kind)?;
    run(move |e| unsafe {
        let d = default_device(e, flow).ok_or("no device")?;
        let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())?;
        v.SetMasterVolumeLevelScalar(volume.clamp(0.0, 1.0), &SLIDER_CONTEXT).map_err(|e| e.to_string())?;
        if volume > 0.0 {
            let _ = v.SetMute(false, &SLIDER_CONTEXT);
        }
        Ok(())
    })
}

#[tauri::command]
pub fn audio_set_mute(kind: String, muted: bool) -> Result<(), String> {
    let flow = flow_of(&kind)?;
    run(move |e| unsafe {
        let d = default_device(e, flow).ok_or("no device")?;
        let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())?;
        v.SetMute(muted, &SLIDER_CONTEXT).map_err(|e| e.to_string())
    })
}

#[tauri::command]
pub fn audio_set_default(id: String) -> Result<(), String> {
    run(move |_| unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
        for role in [eConsole, eMultimedia, eCommunications] {
            policy.SetDefaultEndpoint(PCWSTR(wide.as_ptr()), role).ok().map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}

/// Pond's keyboard volume IPC (`volume increase|decrease|muteOutput|muteInput`).
pub fn step(kind: &str, delta: f32) -> Result<(), String> {
    let flow = flow_of(kind)?;
    run(move |e| unsafe {
        let d = default_device(e, flow).ok_or("no device")?;
        let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())?;
        let now = v.GetMasterVolumeLevelScalar().unwrap_or(0.0);
        v.SetMasterVolumeLevelScalar((now + delta).clamp(0.0, 1.0), std::ptr::null()).map_err(|e| e.to_string())
    })
}

pub fn toggle_mute(kind: &str) -> Result<(), String> {
    let flow = flow_of(kind)?;
    run(move |e| unsafe {
        let d = default_device(e, flow).ok_or("no device")?;
        let v: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())?;
        let muted = v.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        v.SetMute(!muted, std::ptr::null()).map_err(|e| e.to_string())
    })
}
