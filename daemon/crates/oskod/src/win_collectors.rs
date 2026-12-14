mod host;

use crate::rollup::CollectorResult;
use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::TemperatureSensor;
use osko_core::models::{
    AppGroup, CoreLoad, CoverageInfo, DevService, FanInfo, HardwareProfile, HostTelemetry,
    ProcessItem,
};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::ffi::OsStr;
use std::net::IpAddr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use sysinfo::{
    CpuRefreshKind, DiskRefreshKind, Disks, MemoryRefreshKind, Networks, Pid, ProcessRefreshKind,
    ProcessesToUpdate, RefreshKind, System, UpdateKind,
};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows_sys::Win32::System::Memory::{
    FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile,
    VirtualQuery,
};
use windows_sys::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE,
    PDH_RAW_COUNTER, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterValue, PdhGetRawCounterValue, PdhOpenQueryW,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
    RegOpenKeyExW,
};

const PROTECTED_SYSTEM_NAMES: &[&str] = &[
    "system",
    "registry",
    "smss",
    "csrss",
    "wininit",
    "services",
    "lsass",
    "svchost",
    "winlogon",
    "dwm",
    "fontdrvhost",
    "memory compression",
    "oskod",
];

const IGNORED_SERVER_NAMES: &[&str] = &[
    "system",
    "svchost",
    "lsass",
    "services",
    "wininit",
    "spoolsv",
    "dashost",
    "gameviewerserver",
    "gameviewerservice",
    "clash-verge",
    "verge-mihomo",
];

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn read_reg_string(subkey: &str, value: &str) -> Option<String> {
    let subkey_w = to_wide_null(subkey);
    let value_w = to_wide_null(value);
    let mut size: u32 = 0;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey_w.as_ptr(),
            value_w.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut size,
        )
    };
    if status != 0 || size < 2 {
        return None;
    }
    let mut buf: Vec<u16> = vec![0; (size as usize).div_ceil(2)];
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey_w.as_ptr(),
            value_w.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buf.as_mut_ptr() as *mut _,
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// PERF_COUNTER_BULK_COUNT and PERF_COUNTER_COUNTER have a cumulative first
/// value and a performance-clock second value. Let PDH do the rate formatting,
/// but require two consecutive valid, monotonic observations before using it.
struct RateCounter {
    handle: isize,
    previous: Option<(u64, i64)>,
}

impl RateCounter {
    fn open(query: isize, path: &str) -> Option<Self> {
        Some(Self {
            handle: add_pdh_counter(query, path)?,
            previous: None,
        })
    }

    fn update(&mut self, current: Option<(u64, i64)>) -> Option<u64> {
        let (last_total, last_clock) = std::mem::replace(&mut self.previous, current)?;
        let (total, clock) = current?;
        (total >= last_total && clock > last_clock).then_some(total)
    }

    fn sample(&mut self) -> Option<(u64, f64)> {
        let total = self.update(read_pdh_raw(self.handle))?;
        let rate = read_pdh_double(self.handle)?;
        (rate >= 0.0).then_some((total, rate))
    }
}

/// Native English PDH counters share one query. Missing providers are independent.
struct PdhSensors {
    query: isize,
    pkg_power: Option<isize>,
    pkg_energy: Option<isize>,
    cpu_user: Option<isize>,
    cpu_sys: Option<isize>,
    disk_read: Option<RateCounter>,
    disk_write: Option<RateCounter>,
    pages_in: Option<RateCounter>,
}

#[derive(Default)]
struct PdhSample {
    cpu_power_watts: Option<f64>,
    cpu_energy_wh: Option<f64>,
    cpu_user_pct: Option<f64>,
    cpu_sys_pct: Option<f64>,
    disk: Option<DiskSample>,
    pages_in_per_sec: Option<f64>,
}

#[derive(Default)]
struct DiskSample {
    read_bytes: u64,
    write_bytes: u64,
    read_bps: f64,
    write_bps: f64,
}

impl PdhSensors {
    fn open() -> Option<Self> {
        let mut query: isize = 0;
        let status = unsafe { PdhOpenQueryW(ptr::null(), 0, &mut query) };
        if status != 0 {
            return None;
        }

        let pkg_power = add_pdh_counter(query, r"\Energy Meter(RAPL_Package0_PKG)\Power");
        let pkg_energy = add_pdh_counter(query, r"\Energy Meter(RAPL_Package0_PKG)\Energy");
        let cpu_user = add_pdh_counter(query, r"\Processor(_Total)\% User Time");
        let cpu_sys = add_pdh_counter(query, r"\Processor(_Total)\% Privileged Time");
        let disk_read = RateCounter::open(query, r"\PhysicalDisk(_Total)\Disk Read Bytes/sec");
        let disk_write = RateCounter::open(query, r"\PhysicalDisk(_Total)\Disk Write Bytes/sec");
        let pages_in = RateCounter::open(query, r"\Memory\Pages Input/sec");

        if pkg_power.is_none()
            && pkg_energy.is_none()
            && cpu_user.is_none()
            && cpu_sys.is_none()
            && disk_read.is_none()
            && disk_write.is_none()
            && pages_in.is_none()
        {
            unsafe {
                PdhCloseQuery(query);
            }
            return None;
        }

        unsafe {
            PdhCollectQueryData(query);
        }

        Some(Self {
            query,
            pkg_power,
            pkg_energy,
            cpu_user,
            cpu_sys,
            disk_read,
            disk_write,
            pages_in,
        })
    }

    fn sample(&mut self) -> PdhSample {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            let rates = [
                &mut self.disk_read,
                &mut self.disk_write,
                &mut self.pages_in,
            ];
            for counter in rates.into_iter().flatten() {
                counter.previous = None;
            }
            return PdhSample::default();
        }
        let cpu_power_watts = self.pkg_power.and_then(|c| {
            let mw = read_pdh_double(c)?;
            let w = mw / 1000.0;
            (w.is_finite() && (0.0..=1000.0).contains(&w)).then_some(w)
        });
        let cpu_energy_wh = self.pkg_energy.and_then(|c| {
            let pwh = read_pdh_double(c)?;
            let wh = pwh / 1e12;
            (wh.is_finite() && wh >= 0.0).then_some(wh)
        });
        let cpu_user_pct = self
            .cpu_user
            .and_then(read_pdh_double)
            .map(|v| v.clamp(0.0, 100.0));
        let cpu_sys_pct = self
            .cpu_sys
            .and_then(read_pdh_double)
            .map(|v| v.clamp(0.0, 100.0));
        // Advance both baselines even if one direction is missing. Never publish
        // a partial disk total as though the other direction were idle.
        let read = self.disk_read.as_mut().and_then(RateCounter::sample);
        let write = self.disk_write.as_mut().and_then(RateCounter::sample);
        let disk = read.zip(write).map(|(read, write)| DiskSample {
            read_bytes: read.0,
            write_bytes: write.0,
            read_bps: read.1,
            write_bps: write.1,
        });
        let pages_in_per_sec = self
            .pages_in
            .as_mut()
            .and_then(RateCounter::sample)
            .map(|(_, rate)| rate);
        PdhSample {
            cpu_power_watts,
            cpu_energy_wh,
            cpu_user_pct,
            cpu_sys_pct,
            disk,
            pages_in_per_sec,
        }
    }
}

impl Drop for PdhSensors {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

/// Optional read-only bridge for HWiNFO64 Shared Memory (`Global\HWiNFO_SENS_SM2`).
/// When the user runs HWiNFO in sensor-only mode (often backed by PawnIO), Osko
/// seamlessly picks up CPU Tctl/Tdie temperature, SSD temperature, and motherboard fans.
#[derive(Default)]
struct ExternalSensorBridge {
    cpu_temp_c: Option<f64>,
    ssd_temp_c: Option<f64>,
    fans: Vec<FanInfo>,
}

#[repr(C, packed)]
struct HwInfoHeader {
    dw_signature: u32,
    dw_version: u32,
    dw_revision: u32,
    poll_time: i64,
    dw_offset_of_sensor_section: u32,
    dw_size_of_sensor_element: u32,
    dw_num_sensor_elements: u32,
    dw_offset_of_reading_section: u32,
    dw_size_of_reading_element: u32,
    dw_num_reading_elements: u32,
}

#[repr(C, packed)]
struct HwInfoReading {
    t_reading: u32, // 1=Temp, 2=Volt, 3=Fan, 4=Current, 5=Power, 6=Clock, 7=Usage, 8=Other
    dw_sensor_index: u32,
    dw_reading_id: u32,
    sz_label_orig: [u8; 128],
    sz_label_user: [u8; 128],
    sz_unit: [u8; 16],
    value: f64,
    value_min: f64,
    value_max: f64,
    value_avg: f64,
}

fn cstr_bytes(buf: &[u8]) -> String {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..len]).trim().to_string()
}

fn read_hwinfo_shared_memory() -> ExternalSensorBridge {
    let mut out = ExternalSensorBridge::default();
    let name = to_wide_null(r"Global\HWiNFO_SENS_SM2");
    let handle = unsafe { OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr()) };
    if handle.is_null() {
        return out;
    }
    let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0) };
    if view.Value.is_null() {
        unsafe {
            CloseHandle(handle);
        }
        return out;
    }

    unsafe {
        let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        let qlen = VirtualQuery(
            view.Value,
            &mut mbi,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        );
        let region_size = if qlen > 0 { mbi.RegionSize } else { 0 };
        let hdr_size = std::mem::size_of::<HwInfoHeader>();
        let reading_size = std::mem::size_of::<HwInfoReading>();

        if region_size >= hdr_size {
            let base = view.Value as *const u8;
            let hdr = ptr::read_unaligned(base as *const HwInfoHeader);
            let offset = hdr.dw_offset_of_reading_section as usize;
            let stride = hdr.dw_size_of_reading_element as usize;
            let count = hdr.dw_num_reading_elements as usize;
            let total_end = count
                .checked_mul(stride)
                .and_then(|bytes| offset.checked_add(bytes));

            // 'HWiS' = 0x53695748; verify header version and full bounds inside mapped region.
            if hdr.dw_signature == 0x5369_5748
                && hdr.dw_version >= 1
                && stride >= reading_size
                && count <= 4096
                && let Some(end) = total_end
                && end <= region_size
            {
                let mut fan_idx = 0u32;
                for i in 0..count {
                    let elem_ptr = base.add(offset + i * stride) as *const HwInfoReading;
                    let r = ptr::read_unaligned(elem_ptr);
                    let val = r.value;
                    if !val.is_finite() {
                        continue;
                    }
                    let label = cstr_bytes(&r.sz_label_orig);
                    let lower = label.to_ascii_lowercase();
                    match r.t_reading {
                        1 => {
                            if out.cpu_temp_c.is_none()
                                && (lower.contains("cpu (tctl/tdie)")
                                    || lower.contains("cpu package")
                                    || lower == "cpu die (average)")
                                && (10.0..=125.0).contains(&val)
                            {
                                out.cpu_temp_c = Some(val);
                            } else if out.ssd_temp_c.is_none()
                                && (lower.contains("drive temperature") || lower.contains("nvme"))
                                && (5.0..=100.0).contains(&val)
                            {
                                out.ssd_temp_c = Some(val);
                            }
                        }
                        3 if (0.0..=12_000.0).contains(&val) && out.fans.len() < 8 => {
                            out.fans.push(FanInfo {
                                index: fan_idx,
                                name: label,
                                rpm: val,
                                min_rpm: 0.0,
                                max_rpm: 3000.0,
                            });
                            fan_idx += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
        UnmapViewOfFile(view);
        CloseHandle(handle);
    }

    out
}

fn add_pdh_counter(query: isize, path: &str) -> Option<isize> {
    let wpath = to_wide_null(path);
    let mut counter: isize = 0;
    let status = unsafe { PdhAddEnglishCounterW(query, wpath.as_ptr(), 0, &mut counter) };
    (status == 0).then_some(counter)
}

fn valid_pdh_status(status: u32, counter_status: u32) -> bool {
    status == 0
        && matches!(
            counter_status,
            PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA
        )
}

fn read_pdh_raw(counter: isize) -> Option<(u64, i64)> {
    let mut raw: PDH_RAW_COUNTER = unsafe { std::mem::zeroed() };
    let status = unsafe { PdhGetRawCounterValue(counter, ptr::null_mut(), &mut raw) };
    if !valid_pdh_status(status, raw.CStatus) || raw.SecondValue <= 0 {
        return None;
    }
    Some((u64::try_from(raw.FirstValue).ok()?, raw.SecondValue))
}

fn read_pdh_double(counter: isize) -> Option<f64> {
    let mut val: PDH_FMT_COUNTERVALUE = unsafe { std::mem::zeroed() };
    let status =
        unsafe { PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, ptr::null_mut(), &mut val) };
    if !valid_pdh_status(status, val.CStatus) {
        return None;
    }
    let v = unsafe { val.Anonymous.doubleValue };
    v.is_finite().then_some(v)
}

/// Dynamic NVIDIA NVML telemetry reader (supports DCH DriverStore fallback).
struct GpuSample {
    pct: Option<f64>,
    mem_used: Option<u64>,
    mem_total: Option<u64>,
    temp_c: Option<f64>,
    power_watts: Option<f64>,
    fans: Vec<FanInfo>,
}

struct NvmlReader {
    nvml: Nvml,
    device_index: u32,
    gpu_name: String,
}

impl NvmlReader {
    fn init() -> Option<Self> {
        let nvml = Nvml::init().ok().or_else(init_nvml_from_driverstore)?;
        let count = nvml.device_count().ok()?;
        if count == 0 {
            return None;
        }
        let device = nvml.device_by_index(0).ok()?;
        let gpu_name = device
            .name()
            .unwrap_or_else(|_| "NVIDIA GPU".to_string());
        Some(Self {
            nvml,
            device_index: 0,
            gpu_name,
        })
    }

    fn sample(&self) -> GpuSample {
        let Ok(dev) = self.nvml.device_by_index(self.device_index) else {
            return GpuSample {
                pct: None,
                mem_used: None,
                mem_total: None,
                temp_c: None,
                power_watts: None,
                fans: Vec::new(),
            };
        };

        let pct = dev.utilization_rates().ok().map(|u| u.gpu as f64);
        let (mem_used, mem_total) = match dev.memory_info() {
            Ok(m) => (Some(m.used), Some(m.total)),
            Err(_) => (None, None),
        };
        let temp_c = dev
            .temperature(TemperatureSensor::Gpu)
            .ok()
            .map(|t| t as f64);
        let power_watts = dev
            .power_usage()
            .ok()
            .map(|mw| mw as f64 / 1000.0)
            .filter(|w| w.is_finite() && *w >= 0.0);

        let mut fans: Vec<FanInfo> = Vec::new();
        let fan_count = dev.num_fans().unwrap_or(1).min(4);
        for idx in 0..fan_count {
            if let Ok(rpm) = dev.fan_speed_rpm(idx) {
                fans.push(FanInfo {
                    index: idx,
                    name: if fan_count == 1 {
                        "GPU Fan".into()
                    } else {
                        format!("GPU Fan {}", idx + 1)
                    },
                    rpm: rpm as f64,
                    min_rpm: 0.0,
                    max_rpm: 3500.0,
                });
            }
        }

        GpuSample {
            pct,
            mem_used,
            mem_total,
            temp_c,
            power_watts,
            fans,
        }
    }
}

fn init_nvml_from_driverstore() -> Option<Nvml> {
    let repo = Path::new(r"C:\Windows\System32\DriverStore\FileRepository");
    let entries = std::fs::read_dir(repo).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_ascii_lowercase();
        if lower.starts_with("nv_disp") {
            let candidate = entry.path().join("nvml.dll");
            if candidate.is_file()
                && let Ok(nvml) = Nvml::builder().lib_path(candidate.as_os_str()).init()
            {
                return Some(nvml);
            }
        }
    }
    None
}

struct PowerStatus {
    external_power: Option<bool>,
    battery_pct: Option<f64>,
    charging: Option<bool>,
}

fn read_windows_power_status() -> PowerStatus {
    let mut sps: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut sps) } == 0 {
        return PowerStatus {
            external_power: None,
            battery_pct: None,
            charging: None,
        };
    }

    let external_power = match sps.ACLineStatus {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };

    // 128 = No system battery (desktop PC), 255 = Unknown
    let has_battery = sps.BatteryFlag != 128 && sps.BatteryFlag != 255;
    let battery_pct = (has_battery && sps.BatteryLifePercent <= 100)
        .then_some(sps.BatteryLifePercent as f64);
    let charging = has_battery.then_some((sps.BatteryFlag & 8) != 0);

    PowerStatus {
        external_power,
        battery_pct,
        charging,
    }
}

/// Zero-subprocess Win32 listening TCP port scanner (IPv4 + IPv6).
fn scan_listening_ports() -> HashMap<i32, Vec<u16>> {
    let mut map: HashMap<i32, BTreeSet<u16>> = HashMap::new();
    scan_tcp_table_v4(&mut map);
    scan_tcp_table_v6(&mut map);
    map.into_iter()
        .map(|(pid, set)| (pid, set.into_iter().collect()))
        .collect()
}

fn scan_tcp_table_v4(map: &mut HashMap<i32, BTreeSet<u16>>) {
    let mut size: u32 = 0;
    let first = unsafe {
        GetExtendedTcpTable(
            ptr::null_mut(),
            &mut size,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        )
    };
    if first != ERROR_INSUFFICIENT_BUFFER || size == 0 {
        return;
    }
    // 4-byte aligned backing buffer for Win32 MIB_TCPTABLE_OWNER_PID
    let alloc_bytes = (size as usize).saturating_add(64);
    let mut buf = vec![0u32; alloc_bytes.div_ceil(4)];
    let buf_bytes = buf.len() * 4;
    let mut actual_size = buf_bytes as u32;
    let status = unsafe {
        GetExtendedTcpTable(
            buf.as_mut_ptr() as *mut _,
            &mut actual_size,
            0,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        )
    };
    if status != 0 {
        return;
    }
    let valid_bytes = (actual_size as usize).min(buf_bytes);
    let header_bytes = std::mem::offset_of!(MIB_TCPTABLE_OWNER_PID, table);
    if valid_bytes < header_bytes {
        return;
    }
    let base = buf.as_ptr() as *const u8;
    let count = unsafe { ptr::read_unaligned(base as *const u32) } as usize;
    let row_bytes = std::mem::size_of::<MIB_TCPROW_OWNER_PID>();
    let Some(needed) = count
        .checked_mul(row_bytes)
        .and_then(|b| header_bytes.checked_add(b))
    else {
        return;
    };
    if needed > valid_bytes {
        return;
    }
    for i in 0..count {
        let row = unsafe {
            ptr::read_unaligned(base.add(header_bytes + i * row_bytes) as *const MIB_TCPROW_OWNER_PID)
        };
        let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
        if port > 0 {
            map.entry(row.dwOwningPid as i32).or_default().insert(port);
        }
    }
}

fn scan_tcp_table_v6(map: &mut HashMap<i32, BTreeSet<u16>>) {
    let mut size: u32 = 0;
    let first = unsafe {
        GetExtendedTcpTable(
            ptr::null_mut(),
            &mut size,
            0,
            AF_INET6 as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        )
    };
    if first != ERROR_INSUFFICIENT_BUFFER || size == 0 {
        return;
    }
    // 4-byte aligned backing buffer for Win32 MIB_TCP6TABLE_OWNER_PID
    let alloc_bytes = (size as usize).saturating_add(64);
    let mut buf = vec![0u32; alloc_bytes.div_ceil(4)];
    let buf_bytes = buf.len() * 4;
    let mut actual_size = buf_bytes as u32;
    let status = unsafe {
        GetExtendedTcpTable(
            buf.as_mut_ptr() as *mut _,
            &mut actual_size,
            0,
            AF_INET6 as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        )
    };
    if status != 0 {
        return;
    }
    let valid_bytes = (actual_size as usize).min(buf_bytes);
    let header_bytes = std::mem::offset_of!(MIB_TCP6TABLE_OWNER_PID, table);
    if valid_bytes < header_bytes {
        return;
    }
    let base = buf.as_ptr() as *const u8;
    let count = unsafe { ptr::read_unaligned(base as *const u32) } as usize;
    let row_bytes = std::mem::size_of::<MIB_TCP6ROW_OWNER_PID>();
    let Some(needed) = count
        .checked_mul(row_bytes)
        .and_then(|b| header_bytes.checked_add(b))
    else {
        return;
    };
    if needed > valid_bytes {
        return;
    }
    for i in 0..count {
        let row = unsafe {
            ptr::read_unaligned(base.add(header_bytes + i * row_bytes) as *const MIB_TCP6ROW_OWNER_PID)
        };
        let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
        if port > 0 {
            map.entry(row.dwOwningPid as i32).or_default().insert(port);
        }
    }
}

pub fn proc_cmdline(pid: i32) -> Option<String> {
    if pid <= 0 {
        return None;
    }
    let mut sys = System::new();
    let target = Pid::from_u32(pid as u32);
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[target]),
        false,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
    );
    let proc_info = sys.process(target)?;
    let cmd = proc_info
        .cmd()
        .iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    (!cmd.trim().is_empty()).then_some(cmd)
}

#[derive(Clone, Copy)]
struct ProcessIo {
    read: u64,
    write: u64,
}

impl ProcessIo {
    fn rates(self, previous: Self, secs: f64) -> Option<(f64, f64)> {
        if !(secs.is_finite() && secs > 0.0) {
            return None;
        }
        let read = self.read.checked_sub(previous.read)? as f64 / secs;
        let write = self.write.checked_sub(previous.write)? as f64 / secs;
        (read.is_finite() && write.is_finite()).then_some((read, write))
    }
}

pub struct CollectorEngine {
    sys: System,
    disks: Disks,
    networks: Networks,
    pdh: Option<PdhSensors>,
    nvml: Option<NvmlReader>,
    hardware: HardwareProfile,
    self_pid: i32,

    prev_wall: Option<Instant>,
    prev_process_io: HashMap<(Pid, u64), ProcessIo>,
    grouping: Grouping,

    last_port_scan: Option<Instant>,
    listening_ports: HashMap<i32, Vec<u16>>,
}

impl CollectorEngine {
    pub fn new() -> Self {
        let sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
                .with_memory(MemoryRefreshKind::nothing().with_ram()),
        );
        let disks = Disks::new();
        let networks = Networks::new_with_refreshed_list();
        let pdh = PdhSensors::open();
        let nvml = NvmlReader::init();
        let hardware = probe_hardware_profile(&sys, nvml.as_ref());

        Self {
            sys,
            disks,
            networks,
            pdh,
            nvml,
            hardware,
            self_pid: std::process::id() as i32,
            prev_wall: None,
            prev_process_io: HashMap::new(),
            grouping: Grouping::default(),
            last_port_scan: None,
            listening_ports: HashMap::new(),
        }
    }

    pub fn sample(&mut self, client_active: bool) -> CollectorResult {
        let sample_start = Instant::now();
        let now_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let dt_secs = self
            .prev_wall
            .map(|w| w.elapsed().as_secs_f64())
            .unwrap_or(1.0)
            .max(0.25);
        self.prev_wall = Some(sample_start);

        // 1. Refresh host CPU, memory, disks, networks, processes
        self.sys.refresh_cpu_usage();
        self.sys
            .refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());
        // Physical rates come from PDH; sysinfo only supplies volume capacity.
        self.disks
            .refresh_specifics(true, DiskRefreshKind::nothing().with_storage());
        self.networks.refresh(true);
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cwd(UpdateKind::OnlyIfNotSet),
        );

        let cpus = self.sys.cpus();
        let cores_total = cpus.len().max(1) as u32;
        let cpu_total = (self.sys.global_cpu_usage() as f64).clamp(0.0, 100.0);
        let per_core: Vec<CoreLoad> = cpus
            .iter()
            .enumerate()
            .map(|(idx, c)| {
                let total = (c.cpu_usage() as f64).clamp(0.0, 100.0);
                CoreLoad {
                    index: idx as u32,
                    is_efficiency: false,
                    user: total,
                    system: 0.0,
                    total,
                }
            })
            .collect();

        // Memory
        let mem_physical = self.sys.total_memory();
        let mem_used = self.sys.used_memory();
        let mem_avail = self.sys.available_memory();
        let mem_cached = mem_physical.saturating_sub(mem_used).min(mem_avail);
        let pdh_sample = self
            .pdh
            .as_mut()
            .map(PdhSensors::sample)
            .unwrap_or_default();
        let vm = host::virtual_memory();
        let pagefile = vm.pagefile.unwrap_or_default();
        let mem_pressure = host::memory_pressure(
            host::Usage {
                used: mem_used,
                total: mem_physical,
            },
            vm.commit,
            pdh_sample.pages_in_per_sec,
        );

        // Disk capacity across fixed local volumes
        let mut disk_total_bytes: u64 = 0;
        let mut disk_avail_bytes: u64 = 0;
        for d in self.disks.list() {
            disk_total_bytes = disk_total_bytes.saturating_add(d.total_space());
            disk_avail_bytes = disk_avail_bytes.saturating_add(d.available_space());
        }
        let disk_used_bytes = disk_total_bytes.saturating_sub(disk_avail_bytes);

        // Network interface selection & live rates
        let (
            net_in_bps,
            net_out_bps,
            net_in_total_bytes,
            net_out_total_bytes,
            net_interface,
            net_type,
            net_ipv4,
            net_vpn_active,
        ) = self.collect_network(dt_secs);

        // Hardware power & thermal sensors: PDH (RAPL + User/Sys split) + NVML + optional HWiNFO bridge
        let cpu_power_watts = pdh_sample.cpu_power_watts;
        let cpu_energy_wh = pdh_sample.cpu_energy_wh;
        let (cpu_user, cpu_system) = match (pdh_sample.cpu_user_pct, pdh_sample.cpu_sys_pct) {
            (Some(u), Some(s)) if u + s > 0.01 => {
                let scale = cpu_total / (u + s);
                ((u * scale).clamp(0.0, cpu_total), (s * scale).clamp(0.0, cpu_total))
            }
            _ => (cpu_total, 0.0),
        };

        let gpu_sample = self.nvml.as_ref().map(|n| n.sample());
        let gpu_power_watts = gpu_sample.as_ref().and_then(|g| g.power_watts);
        let power_watts = match (cpu_power_watts, gpu_power_watts) {
            (Some(c), Some(g)) => Some(c + g),
            (Some(c), None) => Some(c),
            (None, Some(g)) => Some(g),
            (None, None) => None,
        };

        let ext = read_hwinfo_shared_memory();
        let mut all_fans = ext.fans;
        if let Some(ref g) = gpu_sample {
            for f in &g.fans {
                all_fans.push(FanInfo {
                    index: all_fans.len() as u32,
                    name: f.name.clone(),
                    rpm: f.rpm,
                    min_rpm: f.min_rpm,
                    max_rpm: f.max_rpm,
                });
            }
        }

        let pwr = read_windows_power_status();
        let gpu_temp_c = gpu_sample.as_ref().and_then(|g| g.temp_c);
        let peak_temp = [ext.cpu_temp_c, gpu_temp_c]
            .into_iter()
            .flatten()
            .reduce(f64::max);
        let thermal_level = match peak_temp {
            Some(t) if t >= 92.0 => 3,
            Some(t) if t >= 82.0 => 2,
            Some(t) if t >= 74.0 => 1,
            _ => 0,
        };

        // 2. Listening TCP ports (20s active / 60s idle)
        let port_scan_interval = if client_active { 20 } else { 60 };
        let due_port_scan = self
            .last_port_scan
            .map(|t| t.elapsed().as_secs() >= port_scan_interval)
            .unwrap_or(true);
        if due_port_scan {
            self.listening_ports = scan_listening_ports();
            self.last_port_scan = Some(sample_start);
        }

        // 3. GetProcessIoCounters measures logical transfers, including cached,
        // network and device I/O. Keep these separate from PhysicalDisk(_Total).
        let mut process_io = HashMap::with_capacity(self.sys.processes().len());
        let mut logical_io = None;
        let mut self_cpu_pct = 0.0;
        let mut self_mem_bytes = 0u64;
        let mut total_processes = 0u32;
        let items = self.sys.processes().iter().map(|(pid, proc_info)| {
            let pid_i32 = pid.as_u32() as i32;
            total_processes += 1;

            // sysinfo already uses 100% per logical core; do not normalize by cores_total.
            let cpu_pct = proc_info.cpu_usage() as f64;
            let mem_bytes = proc_info.memory();
            let disk = proc_info.disk_usage();
            let io = ProcessIo {
                read: disk.total_read_bytes,
                write: disk.total_written_bytes,
            };
            // A newly observed PID has lifetime totals, not an interval's traffic.
            let key = (*pid, proc_info.start_time());
            let rates = self
                .prev_process_io
                .get(&key)
                .and_then(|prev| io.rates(*prev, dt_secs));
            process_io.insert(key, io);
            if let Some((read, write)) = rates {
                let sums = logical_io.get_or_insert((0.0, 0.0));
                sums.0 += read;
                sums.1 += write;
            }

            if pid_i32 == self.self_pid {
                self_cpu_pct = cpu_pct;
                self_mem_bytes = mem_bytes;
            }

            let name = proc_info.name().to_string_lossy().into_owned();
            let path = proc_info
                .exe()
                .map(|p| p.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty());
            let cwd = proc_info
                .cwd()
                .map(|p| p.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty());
            let ppid = proc_info.parent().map(|p| p.as_u32() as i32).unwrap_or(0);
            let started_us = proc_info.start_time().saturating_mul(1_000_000);
            let ports = self
                .listening_ports
                .get(&pid_i32)
                .cloned()
                .unwrap_or_default();

            ProcessItem {
                pid: pid_i32,
                ppid,
                uid: 0,
                started_us,
                name,
                path,
                cwd,
                cpu_pct: Some(cpu_pct),
                mem_bytes: Some(mem_bytes),
                mem_is_rss: true,
                wakeups_per_sec: None,
                disk_read_bps: rates.map(|r| r.0),
                disk_write_bps: rates.map(|r| r.1),
                source: "native".into(),
                attribution: "exe".into(),
                listening_ports: ports,
            }
        });
        let (groups, dev_services) = self.grouping.build(items, sample_start);
        self.prev_process_io = process_io;
        let physical_disk_available = Some(pdh_sample.disk.is_some());
        let disk = pdh_sample.disk.unwrap_or_default();

        let host = HostTelemetry {
            ts: now_unix,
            cpu_total,
            cpu_user,
            cpu_system,
            cores_total,
            cores_efficiency: 0,
            cores_performance: cores_total,
            per_core,
            mem_used,
            mem_app: mem_used,
            mem_wired: 0,
            mem_compressed: 0,
            mem_cached,
            mem_physical,
            swap_used: pagefile.used,
            swap_total: pagefile.total,
            pagefile_available: Some(vm.pagefile.is_some()),
            commit_bytes: vm.commit.map(|u| u.used),
            commit_limit_bytes: vm.commit.map(|u| u.total),
            pages_in_per_sec: pdh_sample.pages_in_per_sec,
            mem_pressure,
            idle_secs: host::idle_secs(),
            gpu_pct: gpu_sample.as_ref().and_then(|g| g.pct),
            gpu_renderer_pct: None,
            gpu_tiler_pct: None,
            gpu_mem: gpu_sample.as_ref().and_then(|g| g.mem_used),
            gpu_alloc_mem: gpu_sample.as_ref().and_then(|g| g.mem_total),
            physical_disk_available,
            logical_read_bps: logical_io.map(|r| r.0),
            logical_write_bps: logical_io.map(|r| r.1),
            disk_read_bps: disk.read_bps,
            disk_write_bps: disk.write_bps,
            disk_read_total_bytes: disk.read_bytes,
            disk_write_total_bytes: disk.write_bytes,
            disk_total_bytes,
            disk_used_bytes,
            disk_avail_bytes,
            net_in_bps,
            net_out_bps,
            net_in_total_bytes,
            net_out_total_bytes,
            net_interface,
            net_type,
            net_ipv4,
            net_vpn_active,
            power_watts,
            cpu_power_watts,
            gpu_power_watts,
            cpu_energy_wh,
            dc_in_watts: None,
            battery_pct: pwr.battery_pct,
            charging: pwr.charging,
            external_power: pwr.external_power,
            battery_temp_c: None,
            battery_health_pct: None,
            battery_cycles: None,
            battery_design_cycles: None,
            cpu_temp_c: ext.cpu_temp_c,
            cpu_temp_peak_c: ext.cpu_temp_c,
            gpu_temp_c,
            ssd_temp_c: ext.ssd_temp_c,
            fans: all_fans,
            thermal_level,
            load_1m: (cpu_total / 100.0) * (cores_total as f64),
            load_5m: 0.0,
            load_15m: 0.0,
        };

        let coverage = CoverageInfo {
            total_processes,
            native_count: total_processes,
            ps_fallback_count: 0,
            unavailable_count: 0,
            sample_ms: sample_start.elapsed().as_secs_f64() * 1000.0,
        };

        CollectorResult {
            hardware: self.hardware.clone(),
            host,
            groups,
            dev_services,
            coverage,
            self_cpu_pct,
            self_mem_bytes,
        }
    }

    #[allow(clippy::type_complexity)]
    fn collect_network(
        &self,
        dt_secs: f64,
    ) -> (
        f64,
        f64,
        u64,
        u64,
        Option<String>,
        Option<String>,
        Option<String>,
        bool,
    ) {
        let mut total_in_delta = 0u64;
        let mut total_out_delta = 0u64;
        let mut total_in = 0u64;
        let mut total_out = 0u64;
        let mut best_iface: Option<(u64, String, Option<String>, Option<String>)> = None;
        let mut vpn_active = false;

        for (name, data) in self.networks.list() {
            let lower = name.to_ascii_lowercase();
            let is_vpn = lower.contains("wintun")
                || lower.contains("wireguard")
                || lower.contains("tailscale")
                || lower.contains("clash")
                || lower.contains("mihomo")
                || lower.contains("tun")
                || lower.contains("tap")
                || lower.contains("openvpn");
            if is_vpn {
                if data.total_received() > 0 || data.total_transmitted() > 0 {
                    vpn_active = true;
                }
                // Do not double-count virtual tunnel traffic alongside the underlying physical NIC.
                continue;
            }
            if lower.contains("loopback") || lower.contains("vethernet") {
                continue;
            }

            let rx_d = data.received();
            let tx_d = data.transmitted();
            let rx_tot = data.total_received();
            let tx_tot = data.total_transmitted();
            total_in_delta = total_in_delta.saturating_add(rx_d);
            total_out_delta = total_out_delta.saturating_add(tx_d);
            total_in = total_in.saturating_add(rx_tot);
            total_out = total_out.saturating_add(tx_tot);

            let ipv4 = data.ip_networks().iter().find_map(|net| match net.addr {
                IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() => Some(v4.to_string()),
                _ => None,
            });
            let score = rx_tot
                .saturating_add(tx_tot)
                .saturating_add(if ipv4.is_some() { 1 << 40 } else { 0 });
            let iface_type = if is_vpn {
                Some("VPN".into())
            } else if lower.contains("wi-fi") || lower.contains("wlan") || lower.contains("wireless")
            {
                Some("Wi-Fi".into())
            } else {
                Some("Ethernet".into())
            };

            if !is_vpn
                && best_iface
                    .as_ref()
                    .map(|(best_s, _, _, _)| score > *best_s)
                    .unwrap_or(true)
            {
                best_iface = Some((score, name.clone(), iface_type, ipv4));
            }
        }

        let (net_interface, net_type, net_ipv4) = match best_iface {
            Some((_, n, t, ip)) => (Some(n), t, ip),
            None => (None, None, None),
        };

        (
            total_in_delta as f64 / dt_secs,
            total_out_delta as f64 / dt_secs,
            total_in,
            total_out,
            net_interface,
            net_type,
            net_ipv4,
            vpn_active,
        )
    }
}

struct Classification {
    seen: Instant,
    process_name: String,
    group: (String, String, Option<String>, String),
}

#[derive(Default)]
struct Grouping {
    classes: HashMap<String, Classification>,
    cpu_window: HashMap<String, VecDeque<(Instant, f64)>>,
}

impl Grouping {
    fn build(
        &mut self,
        items: impl Iterator<Item = ProcessItem>,
        now: Instant,
    ) -> (Vec<AppGroup>, Vec<DevService>) {
        #[derive(Default)]
        struct GroupBuilder {
            name: String,
            bundle_path: Option<String>,
            category: String,
            cpu_instant: f64,
            mem_bytes: u64,
            disk_read_bps: f64,
            disk_write_bps: f64,
            ports: BTreeSet<u16>,
            processes: Vec<ProcessItem>,
        }

        let mut map: HashMap<String, GroupBuilder> = HashMap::with_capacity(self.cpu_window.len());
        let mut dev_services: Vec<DevService> = Vec::new();

        for item in items {
            // Only classification is static. Recheck the actual name/path (not
            // just PID), and always evaluate ports, cwd and rates on this tick.
            let source = item.path.as_deref().unwrap_or(&item.name);
            let class = if let Some(c) = self.classes.get_mut(source).filter(|c| {
                c.process_name == item.name && c.group.2.is_some() == item.path.is_some()
            }) {
                c.seen = now;
                c
            } else {
                self.classes
                    .entry(source.to_owned())
                    .insert_entry(Classification {
                        seen: now,
                        process_name: item.name.clone(),
                        group: classify_windows_process(&item.name, item.path.as_deref()),
                    })
                    .into_mut()
            };
            let (key, name, bundle_path, category) = &class.group;
            if let Some(runtime) = classify_dev_runtime(&item) {
                dev_services.push(DevService {
                    pid: item.pid,
                    name: item.name.clone(),
                    runtime: runtime.to_string(),
                    parent_app: Some(name.clone()),
                    group_key: key.clone(),
                    cwd: item.cwd.clone(),
                    ports: item.listening_ports.clone(),
                    cpu_pct: item.cpu_pct.unwrap_or(0.0),
                    mem_bytes: item.mem_bytes.unwrap_or(0),
                    wakeups_per_sec: 0.0,
                    started_us: item.started_us,
                    path: item.path.clone(),
                });
            }

            let entry = if let Some(group) = map.get_mut(key) {
                group
            } else {
                map.entry(key.clone()).or_insert_with(|| GroupBuilder {
                    name: name.clone(),
                    bundle_path: bundle_path.clone(),
                    category: category.clone(),
                    processes: Vec::with_capacity(1),
                    ..Default::default()
                })
            };

            entry.cpu_instant += item.cpu_pct.unwrap_or(0.0);
            entry.mem_bytes = entry.mem_bytes.saturating_add(item.mem_bytes.unwrap_or(0));
            entry.disk_read_bps += item.disk_read_bps.unwrap_or(0.0);
            entry.disk_write_bps += item.disk_write_bps.unwrap_or(0.0);
            for &p in &item.listening_ports {
                entry.ports.insert(p);
            }
            entry.processes.push(item);
        }

        self.classes.retain(|_, c| c.seen == now);
        self.cpu_window.retain(|key, _| map.contains_key(key));
        let mut groups: Vec<AppGroup> = Vec::with_capacity(map.len());
        for (key, mut gb) in map {
            let q = if let Some(q) = self.cpu_window.get_mut(&key) {
                q
            } else {
                self.cpu_window.entry(key.clone()).or_default()
            };
            q.push_back((now, gb.cpu_instant));
            while let Some((ts, _)) = q.front() {
                if now.duration_since(*ts).as_secs() > 30 {
                    q.pop_front();
                } else {
                    break;
                }
            }
            let cpu_30s = if q.is_empty() {
                gb.cpu_instant
            } else {
                q.iter().map(|(_, v)| *v).sum::<f64>() / q.len() as f64
            };

            gb.processes.sort_by(|a, b| {
                b.cpu_pct
                    .unwrap_or(0.0)
                    .total_cmp(&a.cpu_pct.unwrap_or(0.0))
                    .then_with(|| b.mem_bytes.unwrap_or(0).cmp(&a.mem_bytes.unwrap_or(0)))
            });

            let lower_name = gb.name.to_ascii_lowercase();
            let stem = lower_name.strip_suffix(".exe").unwrap_or(&lower_name);
            let can_terminate =
                gb.category != "system" && !PROTECTED_SYSTEM_NAMES.contains(&stem);

            groups.push(AppGroup {
                key,
                name: gb.name,
                bundle_id: None,
                bundle_path: gb.bundle_path,
                category: gb.category,
                cpu_instant: gb.cpu_instant,
                cpu_30s,
                mem_bytes: gb.mem_bytes,
                footprint_bytes: None,
                resident_bytes: Some(gb.mem_bytes),
                has_rss: true,
                has_ps_fallback: false,
                wakeups_per_sec: 0.0,
                disk_read_bps: gb.disk_read_bps,
                disk_write_bps: gb.disk_write_bps,
                process_count: gb.processes.len() as u32,
                primary_attribution: "exe".into(),
                can_terminate,
                listening_ports: gb.ports.into_iter().collect(),
                processes: gb.processes,
            });
        }

        groups.sort_by(|a, b| {
            b.cpu_30s
                .total_cmp(&a.cpu_30s)
                .then_with(|| b.mem_bytes.cmp(&a.mem_bytes))
        });

        dev_services.sort_by(|a, b| {
            (!a.ports.is_empty())
                .cmp(&(!b.ports.is_empty()))
                .reverse()
                .then_with(|| b.cpu_pct.total_cmp(&a.cpu_pct))
                .then_with(|| b.mem_bytes.cmp(&a.mem_bytes))
        });

        (groups, dev_services)
    }
}

fn classify_windows_process(
    name: &str,
    path: Option<&str>,
) -> (String, String, Option<String>, String) {
    let stem = name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name);
    let lower_stem = stem.to_ascii_lowercase();

    if let Some(p) = path {
        let lower_p = p.to_ascii_lowercase();
        let is_system_dir = lower_p.starts_with(r"c:\windows\system32")
            || lower_p.starts_with(r"c:\windows\syswow64")
            || lower_p.starts_with(r"c:\windows\systemapps")
            || lower_p.starts_with(r"c:\windows\immersivecontrolpanel");

        if is_system_dir || PROTECTED_SYSTEM_NAMES.contains(&lower_stem.as_str()) {
            return (
                format!("sys:{lower_stem}"),
                stem.to_string(),
                Some(p.to_string()),
                "system".into(),
            );
        }

        if let Some((app_dir, app_name)) = extract_windows_app_root(Path::new(p)) {
            return (
                format!("app:{}", app_dir.to_ascii_lowercase()),
                app_name,
                Some(app_dir),
                "application".into(),
            );
        }

        return (
            format!("exe:{}", lower_p),
            stem.to_string(),
            Some(p.to_string()),
            "application".into(),
        );
    }

    let category = if PROTECTED_SYSTEM_NAMES.contains(&lower_stem.as_str()) {
        "system"
    } else {
        "background"
    };
    (
        format!("proc:{lower_stem}"),
        stem.to_string(),
        None,
        category.into(),
    )
}

fn extract_windows_app_root(exe_path: &Path) -> Option<(String, String)> {
    let raw = exe_path.to_string_lossy();
    let lower = raw.to_ascii_lowercase();
    let markers = [
        r"\program files\windowsapps\",
        r"\program files\",
        r"\program files (x86)\",
        r"\appdata\local\programs\",
        r"\app\",
    ];
    let vendor_containers = [
        "google",
        "microsoft",
        "citro labs",
        "jetbrains",
        "tencent",
        "adobe",
        "nvidia corporation",
        "amd",
        "intel",
    ];
    for marker in markers {
        if let Some(idx) = lower.find(marker) {
            let prefix_end = idx + marker.len();
            let rest = &raw[prefix_end..];
            let mut segs = rest.split('\\');
            let first_seg = segs.next()?;
            if first_seg.is_empty() || first_seg.ends_with(".exe") {
                continue;
            }
            if marker == r"\program files\windowsapps\" {
                // e.g. "OpenAI.Codex_26.1201.5006.0_x64__..." -> "OpenAI.Codex"
                let clean = first_seg.split('_').next().unwrap_or(first_seg);
                let root = PathBuf::from(&raw[..prefix_end]).join(first_seg);
                return Some((root.to_string_lossy().into_owned(), clean.to_string()));
            }
            if vendor_containers.contains(&first_seg.to_ascii_lowercase().as_str())
                && let Some(second_seg) = segs.next()
                && !second_seg.is_empty()
                && !second_seg.ends_with(".exe")
            {
                let root = PathBuf::from(&raw[..prefix_end])
                    .join(first_seg)
                    .join(second_seg);
                return Some((root.to_string_lossy().into_owned(), second_seg.to_string()));
            }
            let root = PathBuf::from(&raw[..prefix_end]).join(first_seg);
            return Some((root.to_string_lossy().into_owned(), first_seg.to_string()));
        }
    }
    None
}

fn classify_dev_runtime(item: &ProcessItem) -> Option<&'static str> {
    let stem = item
        .name
        .strip_suffix(".exe")
        .or_else(|| item.name.strip_suffix(".EXE"))
        .unwrap_or(&item.name);
    let lower = stem.to_ascii_lowercase();

    if matches!(lower.as_str(), "node" | "bun" | "deno" | "tsx") {
        return Some("node");
    }
    if lower == "python" || lower == "python3" || lower == "uv" || lower.starts_with("python3.") {
        return Some("python");
    }
    if matches!(
        lower.as_str(),
        "cargo" | "rustc" | "rust-analyzer" | "rust-analyzer-proc-macro-srv"
    ) {
        return Some("rust");
    }
    if matches!(lower.as_str(), "go" | "gopls") {
        return Some("go");
    }
    if matches!(lower.as_str(), "java" | "javaw" | "gradle") {
        return Some("java");
    }
    if lower == "docker"
        || lower == "dockerd"
        || lower.starts_with("com.docker")
        || lower == "vmmemwsl"
    {
        return Some("docker");
    }
    if matches!(
        lower.as_str(),
        "postgres" | "mysqld" | "redis-server" | "mongod" | "clickhouse"
    ) {
        return Some("db");
    }
    if lower.contains("language_server")
        || matches!(lower.as_str(), "tsserver" | "clangd" | "pyright")
    {
        return Some("lsp");
    }
    if lower == "ssh" && !item.listening_ports.is_empty() {
        return Some("tunnel");
    }
    if matches!(
        lower.as_str(),
        "sccache" | "nginx" | "caddy" | "cloudflared"
    ) {
        return Some("server");
    }
    if !item.listening_ports.is_empty() && !IGNORED_SERVER_NAMES.contains(&lower.as_str()) {
        return Some("server");
    }
    None
}

fn probe_hardware_profile(sys: &System, nvml: Option<&NvmlReader>) -> HardwareProfile {
    let chip_name = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Windows x86_64 CPU".to_string());

    let model_id = read_reg_string(
        r"HARDWARE\DESCRIPTION\System\BIOS",
        "BaseBoardProduct",
    )
    .or_else(|| {
        read_reg_string(
            r"HARDWARE\DESCRIPTION\System\BIOS",
            "SystemProductName",
        )
    })
    .unwrap_or_else(|| "Windows PC".to_string());

    let os_version = probe_windows_os_version();
    let cores_total = sys.cpus().len().max(1) as u32;

    let boot_ts = System::boot_time() as i64;
    let gpu_name = nvml.map(|n| n.gpu_name.clone());

    HardwareProfile {
        chip_name,
        model_id,
        os_version,
        cpu_cores_total: cores_total,
        cpu_cores_efficiency: 0,
        cpu_cores_performance: cores_total,
        gpu_cores: 0,
        gpu_name,
        mem_physical_bytes: sys.total_memory(),
        boot_ts,
        disk_model: probe_primary_disk_model().unwrap_or_else(|| "NVMe / Local Storage".into()),
        disk_smart_status: "Unknown".into(),
        adapter_name: None,
        adapter_watts: None,
    }
}

fn probe_primary_disk_model() -> Option<String> {
    let root = r"SYSTEM\CurrentControlSet\Enum\SCSI";
    for dev_key in enum_hklm_subkeys(root) {
        let dev_path = format!(r"{root}\{dev_key}");
        for inst_key in enum_hklm_subkeys(&dev_path) {
            let inst_path = format!(r"{dev_path}\{inst_key}");
            if let Some(name) = read_reg_string(&inst_path, "FriendlyName") {
                return Some(name);
            }
        }
    }
    None
}

fn enum_hklm_subkeys(subkey: &str) -> Vec<String> {
    let subkey_w = to_wide_null(subkey);
    let mut hkey = ptr::null_mut();
    let status = unsafe {
        RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey)
    };
    if status != 0 || hkey.is_null() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut idx = 0u32;
    loop {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        let rc = unsafe {
            RegEnumKeyExW(
                hkey,
                idx,
                buf.as_mut_ptr(),
                &mut len,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if rc != 0 {
            break;
        }
        out.push(String::from_utf16_lossy(&buf[..len as usize]));
        idx += 1;
    }
    unsafe {
        RegCloseKey(hkey);
    }
    out
}

fn probe_windows_os_version() -> String {
    let subkey = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = read_reg_string(subkey, "CurrentBuildNumber").unwrap_or_default();
    let build_num: u32 = build.parse().unwrap_or(0);
    let display = read_reg_string(subkey, "DisplayVersion").unwrap_or_default();
    let major = if build_num >= 22000 {
        "Windows 11"
    } else {
        "Windows 10"
    };
    match (display.is_empty(), build.is_empty()) {
        (false, false) => format!("{major} {display} (Build {build})"),
        (true, false) => format!("{major} (Build {build})"),
        _ => major.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_app_root_grouping() {
        assert_eq!(
            extract_windows_app_root(Path::new(r"D:\App\BaoCode\baocode.exe")),
            Some((r"D:\App\BaoCode".into(), "BaoCode".into()))
        );
        assert_eq!(
            extract_windows_app_root(Path::new(
                r"C:\Program Files\Google\Chrome\Application\chrome.exe"
            )),
            Some((r"C:\Program Files\Google\Chrome".into(), "Chrome".into()))
        );
        assert_eq!(
            extract_windows_app_root(Path::new(
                r"C:\Program Files\WindowsApps\OpenAI.Codex_26.1201.5006.0_x64__abc\app\node.exe"
            )),
            Some((
                r"C:\Program Files\WindowsApps\OpenAI.Codex_26.1201.5006.0_x64__abc".into(),
                "OpenAI.Codex".into()
            ))
        );
    }

    #[test]
    fn grouping_caches_only_live_classification_not_ports_or_rates() {
        let mut grouping = Grouping::default();
        let mut item: ProcessItem = serde_json::from_value(serde_json::json!({
            "pid": 1, "ppid": 0, "uid": 0, "started_us": 1, "name": "test.exe",
            "path": "D:\\App\\First\\test.exe", "cpu_pct": 10, "mem_is_rss": true,
            "source": "native", "attribution": "exe", "listening_ports": []
        }))
        .unwrap();
        let start = Instant::now();
        let mut sample = |p: &ProcessItem, s| {
            grouping.build(
                std::iter::once(p.clone()),
                start + std::time::Duration::from_secs(s),
            )
        };
        let (first, services) = sample(&item, 0);
        assert!(services.is_empty());
        item.listening_ports.push(8000);
        item.cpu_pct = Some(30.0);
        let (next, services) = sample(&item, 5);
        assert_eq!(next[0].key, first[0].key);
        assert_eq!(next[0].cpu_30s, 20.0);
        assert_eq!(services[0].ports, [8000]);
        item.path = Some(r"D:\App\Second\test.exe".into());
        let (changed, _) = sample(&item, 10);
        assert_eq!(changed[0].name, "Second");
        assert_eq!(changed[0].cpu_30s, 30.0);
        assert_eq!((grouping.classes.len(), grouping.cpu_window.len()), (1, 1));
    }

    #[test]
    fn windows_tcp_listener_scan_succeeds() {
        let map = scan_listening_ports();
        assert!(!map.is_empty(), "expected active Windows TCP listeners");
    }

    #[test]
    fn rates_rebaseline_after_invalid_pdh_data_or_counter_resets() {
        assert!(valid_pdh_status(0, PDH_CSTATUS_NEW_DATA));
        assert!(valid_pdh_status(0, PDH_CSTATUS_VALID_DATA));
        assert!(!valid_pdh_status(1, PDH_CSTATUS_VALID_DATA));
        assert!(!valid_pdh_status(0, u32::MAX));
        let mut c = RateCounter {
            handle: 0,
            previous: None,
        };
        assert_eq!(c.update(Some((100, 1))), None);
        assert_eq!(c.update(Some((150, 2))), Some(150));
        assert_eq!(c.update(Some((150, 2))), None);
        assert_eq!(c.update(Some((3, 3))), None);
        assert_eq!(c.update(Some((4, 4))), Some(4));
        assert_eq!(c.update(None), None);
        assert_eq!(c.update(Some((1000, 6))), None);
        assert_eq!(c.update(Some((1000, 7))), Some(1000));
    }

    #[test]
    fn logical_io_rejects_resets_and_uses_interval_not_lifetime_bytes() {
        let old = ProcessIo {
            read: u64::MAX - 10,
            write: 8,
        };
        let new = ProcessIo {
            read: u64::MAX,
            write: 20,
        };
        assert_eq!(new.rates(old, 2.0), Some((5.0, 6.0)));
        assert_eq!(old.rates(new, 2.0), None);
        assert_eq!(new.rates(old, 0.0), None);
        assert_eq!(new.rates(old, f64::NAN), None);
        assert_eq!(new.rates(old, f64::MIN_POSITIVE), None);
    }

    #[test]
    fn windows_collector_smoke_sample() {
        let mut engine = CollectorEngine::new();
        let first = engine.sample(true);
        assert_eq!(first.host.logical_read_bps, None);
        assert_eq!(first.host.physical_disk_available, Some(false));
        assert_eq!(first.host.pages_in_per_sec, None);
        std::thread::sleep(std::time::Duration::from_millis(300));
        let res = engine.sample(true);
        assert!(res.hardware.cpu_cores_total >= 1);
        assert!(res.host.mem_physical > 0);
        assert!(res.coverage.total_processes > 0);
        assert!(!res.groups.is_empty());
        let h = &res.host;
        assert!(h.pagefile_available.is_some() && h.physical_disk_available.is_some());
        assert!(h.swap_used <= h.swap_total);
        assert_eq!(h.commit_bytes.is_some(), h.commit_limit_bytes.is_some());
        if let Some((used, limit)) = h.commit_bytes.zip(h.commit_limit_bytes) {
            assert!(limit > 0 && used <= limit);
        }
        assert!(h.pages_in_per_sec.is_none_or(|v| v.is_finite() && v >= 0.0));
        let logical_read: f64 = res.groups.iter().map(|g| g.disk_read_bps).sum();
        assert!((h.logical_read_bps.unwrap() - logical_read).abs() <= logical_read * 1e-10);
        if h.physical_disk_available == Some(false) {
            assert_eq!((h.disk_read_bps, h.disk_write_bps), (0.0, 0.0));
        }
    }
}
