//! Pond's settings/information page rows (it runs fastfetch): OS, host, board, CPU,
//! GPU, memory and disk, read from WMI and Win32.

use super::wmi;
use serde::Serialize;
use std::sync::OnceLock;
use windows::core::{w, HSTRING};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

#[derive(Serialize, Clone, PartialEq)]
pub struct SystemInfo {
    pub os: String,
    pub host: String,
    pub board: String,
    pub cpu: String,
    pub gpu: String,
    pub memory: String,
    pub disk: String,
    pub version: String,
}

struct StaticHardware {
    os: String,
    host: String,
    board: String,
    cpu: String,
    gpu: String,
}

fn gib(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / (1u64 << 30) as f64)
}

fn usage(used: u64, total: u64) -> String {
    if total == 0 {
        return "Unknown".into();
    }
    format!("{} / {} ({}%)", gib(used), gib(total), (used as f64 / total as f64 * 100.0).round())
}

fn display_version() -> Option<String> {
    let mut buf = [0u16; 64];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            w!("DisplayVersion"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
        .ok()
        .ok()?;
    }
    Some(String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
}

fn hardware() -> &'static StaticHardware {
    static HW: OnceLock<StaticHardware> = OnceLock::new();
    HW.get_or_init(|| {
        let _com = super::win::ComGuard::mta();
        let unknown = || "Unknown".to_string();
        let services = wmi::connect("ROOT\\CIMV2").ok();
        let first = |wql: &str| services.as_ref().map(|s| wmi::query(s, wql)).unwrap_or_default().into_iter().next();

        let os = first("SELECT Caption, BuildNumber FROM Win32_OperatingSystem")
            .map(|o| {
                let caption = wmi::get_string(&o, "Caption").unwrap_or_default().replace("Microsoft ", "");
                let build = wmi::get_string(&o, "BuildNumber").unwrap_or_default();
                match display_version() {
                    Some(v) => format!("{caption} {v} (build {build})"),
                    None => format!("{caption} (build {build})"),
                }
            })
            .unwrap_or_else(unknown);
        // Lenovo keeps the marketing name in Version; others in Name.
        let host = first("SELECT Vendor, Name, Version FROM Win32_ComputerSystemProduct")
            .map(|o| {
                let vendor = wmi::get_string(&o, "Vendor").unwrap_or_default();
                let version = wmi::get_string(&o, "Version").filter(|v| v.len() > 3 && !v.eq_ignore_ascii_case("none"));
                let name = version.or_else(|| wmi::get_string(&o, "Name")).unwrap_or_default();
                format!("{vendor} {name}").trim().to_string()
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(unknown);
        let board = first("SELECT Manufacturer, Product FROM Win32_BaseBoard")
            .map(|o| {
                format!(
                    "{} {}",
                    wmi::get_string(&o, "Manufacturer").unwrap_or_default(),
                    wmi::get_string(&o, "Product").unwrap_or_default()
                )
                .trim()
                .to_string()
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(unknown);
        let cpu = first("SELECT Name FROM Win32_Processor").and_then(|o| wmi::get_string(&o, "Name")).unwrap_or_else(unknown);
        let gpu = services
            .as_ref()
            .map(|s| wmi::query(s, "SELECT Name FROM Win32_VideoController"))
            .unwrap_or_default()
            .iter()
            .filter_map(|o| wmi::get_string(o, "Name"))
            .collect::<Vec<_>>()
            .join(", ");

        StaticHardware { os, host, board, cpu, gpu: if gpu.is_empty() { unknown() } else { gpu } }
    })
}

fn read() -> SystemInfo {
    let hw = hardware();
    let unknown = || "Unknown".to_string();
    let memory = unsafe {
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GlobalMemoryStatusEx(&mut m).is_ok() { usage(m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys) } else { unknown() }
    };
    let disk = unsafe {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let (mut free, mut total) = (0u64, 0u64);
        if GetDiskFreeSpaceExW(&HSTRING::from(format!("{drive}\\")), None, Some(&mut total), Some(&mut free)).is_ok() {
            format!("{} ({drive})", usage(total - free, total))
        } else {
            unknown()
        }
    };
    SystemInfo {
        os: hw.os.clone(),
        host: hw.host.clone(),
        board: hw.board.clone(),
        cpu: hw.cpu.clone(),
        gpu: hw.gpu.clone(),
        memory,
        disk,
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

/// Blocking: WMI and the registry (run it off the UI thread).
pub fn system_info() -> Option<SystemInfo> {
    Some(read())
}
