//! Live system load for the System monitor widget: CPU, memory, GPU and network
//! throughput, sampled every `[widgets.system] interval` seconds, and only while the
//! widget is in the sidebar (otherwise the thread just waits).
//!
//! Published as `sysmon`: { cpu, gpu, memUsed, memTotal, down, up, interval }. CPU and
//! GPU are 0..1 (GPU None when the counter isn't available), down/up bytes per second.

use crate::{config, hub as state};
use serde::Serialize;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W,
    PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Serialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SysMon {
    pub cpu: f64,
    pub gpu: Option<f64>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub down: f64,
    pub up: f64,
    /// Seconds between samples (the card's graphs use it for their time span).
    pub interval: f64,
}

const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

/// (idle, kernel + user) in 100 ns ticks since boot; kernel time includes idle.
fn cpu_times() -> Option<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
    Some((ticks(idle), ticks(kernel) + ticks(user)))
}

fn memory() -> (u64, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() {
        return (0, 0);
    }
    (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys)
}

/// Bytes received and sent so far on physical adapters (not loopback, not the filter
/// and virtual layers stacked on them, which would count the same traffic twice).
fn network_octets() -> Option<(u64, u64)> {
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        GetIfTable2(&mut table).ok().ok()?;
        let t = &*table;
        let rows = std::slice::from_raw_parts(t.Table.as_ptr(), t.NumEntries as usize);
        let (mut down, mut up) = (0u64, 0u64);
        for r in rows {
            let flags = r.InterfaceAndOperStatusFlags._bitfield;
            let hardware = flags & 0b1 != 0;
            let filter = flags & 0b10 != 0;
            if r.Type != IF_TYPE_SOFTWARE_LOOPBACK && hardware && !filter {
                down += r.InOctets;
                up += r.OutOctets;
            }
        }
        FreeMibTable(table as *const _);
        Some((down, up))
    }
}

/// Total 3D engine utilisation across processes (what Task Manager shows for the GPU).
struct Gpu {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    buf: Vec<u8>,
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            let _ = PdhCloseQuery(self.query);
        }
    }
}

impl Gpu {
    fn open() -> Option<Self> {
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return None;
            }
            let mut counter = PDH_HCOUNTER::default();
            if PdhAddEnglishCounterW(query, w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage"), 0, &mut counter) != 0 {
                let _ = PdhCloseQuery(query);
                return None;
            }
            PdhCollectQueryData(query);
            Some(Self { query, counter, buf: Vec::new() })
        }
    }

    fn sample(&mut self) -> Option<f64> {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let (mut size, mut count) = (0u32, 0u32);
            // First call: how big the array is.
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if size == 0 {
                return Some(0.0);
            }
            if self.buf.len() < size as usize {
                self.buf.resize(size as usize, 0);
            }
            let items = self.buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 {
                return None;
            }
            let total: f64 = std::slice::from_raw_parts(items, count as usize).iter().map(|i| i.FmtValue.Anonymous.doubleValue).sum();
            Some((total / 100.0).clamp(0.0, 1.0))
        }
    }
}

fn shown() -> bool {
    config::sidebar_shows("system")
}

pub fn init() {
    std::thread::spawn(move || {
        let waiter = state::wake_on(&["config", "sidebar-devices"]);
        let mut gpu: Option<Option<Gpu>> = None; // opened on first use
        let mut last: Option<(Instant, (u64, u64), Option<(u64, u64)>)> = None;
        loop {
            let seen = waiter.seq();
            if !shown() {
                last = None;
                gpu = None;
                waiter.wait(seen);
                continue;
            }
            let interval = config::widget_number("system", "interval", 2.0).clamp(1.0, 10.0);
            let delay = Duration::from_secs_f64(if last.is_some() { interval } else { 0.5 });
            if waiter.wait_timeout(seen, delay) {
                continue;
            }
            if !shown() {
                last = None;
                continue;
            }
            let now = Instant::now();
            let Some(cpu_now) = cpu_times() else { continue };
            let net_now = network_octets();
            let gpu_value = gpu.get_or_insert_with(Gpu::open).as_mut().and_then(Gpu::sample);
            if let Some((then, cpu_then, net_then)) = last {
                let secs = now.duration_since(then).as_secs_f64().max(0.001);
                let (idle, total) = (cpu_now.0.saturating_sub(cpu_then.0), cpu_now.1.saturating_sub(cpu_then.1));
                let cpu = if total > 0 { 1.0 - idle as f64 / total as f64 } else { 0.0 };
                let (down, up) = match (net_now, net_then) {
                    (Some(n), Some(t)) => (n.0.saturating_sub(t.0) as f64 / secs, n.1.saturating_sub(t.1) as f64 / secs),
                    _ => (0.0, 0.0),
                };
                let (mem_used, mem_total) = memory();
                state::publish(
                    "sysmon",
                    &SysMon { cpu: cpu.clamp(0.0, 1.0), gpu: gpu_value, mem_used, mem_total, down, up, interval },
                );
            }
            last = Some((now, cpu_now, net_now));
        }
    });
}

// ---------- rates for the Wi-Fi button's hover ----------

/// Download and upload in bytes per second, published as `net-rates` (None until the
/// first second's sample).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct NetRates {
    pub down: f64,
    pub up: f64,
}

static RATES_STATE: (std::sync::Mutex<bool>, std::sync::Condvar) = (std::sync::Mutex::new(false), std::sync::Condvar::new());

/// The Wi-Fi button is hovered (`true`) or not: rates are sampled every second only
/// while it is (zero wakeups while idle).
pub fn want_rates(on: bool) {
    let mut wanted = RATES_STATE.0.lock().unwrap();
    if *wanted != on {
        *wanted = on;
        RATES_STATE.1.notify_one();
    }
}

pub fn init_rates() {
    state::publish("net-rates", &None::<NetRates>);
    std::thread::spawn(move || {
        let mut last: Option<(Instant, (u64, u64))> = None;
        let mut published = false;
        loop {
            {
                let mut wanted = RATES_STATE.0.lock().unwrap();
                while !*wanted {
                    if last.take().is_some() || published {
                        published = false;
                        state::publish("net-rates", &None::<NetRates>);
                    }
                    wanted = RATES_STATE.1.wait(wanted).unwrap();
                }
            }
            let now = Instant::now();
            if let Some(octets) = network_octets() {
                if let Some((then, before)) = last {
                    let secs = now.duration_since(then).as_secs_f64().max(0.001);
                    let rates = NetRates { down: octets.0.saturating_sub(before.0) as f64 / secs, up: octets.1.saturating_sub(before.1) as f64 / secs };
                    state::publish("net-rates", &Some(rates));
                    published = true;
                }
                last = Some((now, octets));
            }
            // Short at first, so the first rates show within half a second.
            let wait = Duration::from_millis(if last.is_some() && !published { 500 } else { 1000 });
            let wanted = RATES_STATE.0.lock().unwrap();
            if *wanted {
                let _ = RATES_STATE.1.wait_timeout(wanted, wait).unwrap();
            }
        }
    });
}
