#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct RawHostInfo {
    pub user_ticks: u32,
    pub system_ticks: u32,
    pub nice_ticks: u32,
    pub idle_ticks: u32,

    pub app_mem_bytes: u64,
    pub wired_mem_bytes: u64,
    pub compressed_mem_bytes: u64,
    pub cached_mem_bytes: u64,
    pub used_mem_bytes: u64,
    pub physical_mem_bytes: u64,

    pub swap_used_bytes: u64,
    pub swap_total_bytes: u64,

    pub load_1m: f64,
    pub load_5m: f64,
    pub load_15m: f64,

    pub mem_pressure: i32,
    pub thermal_level: i32,
    pub total_cores: i32,
    pub efficiency_cores: i32,
    pub performance_cores: i32,
    pub cpu_ok: bool,
    pub mem_ok: bool,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct RawCoreTicks {
    pub user_ticks: u32,
    pub system_ticks: u32,
    pub nice_ticks: u32,
    pub idle_ticks: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawHardwareInfo {
    pub chip_name: [libc::c_char; 128],
    pub model_id: [libc::c_char; 64],
    pub gpu_cores: i32,
    pub boot_ts: i64,
    pub adapter_name: [libc::c_char; 128],
    pub adapter_watts: u32,
    pub adapter_ok: bool,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct RawFanInfo {
    pub rpm: f64,
    pub min_rpm: f64,
    pub max_rpm: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct RawSmcInfo {
    pub cpu_temp_c: f64,
    pub cpu_temp_peak_c: f64,
    pub cpu_temp_ok: bool,

    pub gpu_temp_c: f64,
    pub gpu_temp_ok: bool,

    pub ssd_temp_c: f64,
    pub ssd_temp_ok: bool,

    pub battery_temp_c: f64,
    pub battery_temp_ok: bool,

    pub pstr_watts: f64,
    pub pstr_ok: bool,

    pub pdtr_watts: f64,
    pub pdtr_ok: bool,

    pub fan_count: i32,
    pub fans: [RawFanInfo; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawVitals {
    pub gpu_pct: f64,
    pub gpu_renderer_pct: f64,
    pub gpu_tiler_pct: f64,
    pub gpu_mem_bytes: u64,
    pub gpu_alloc_mem_bytes: u64,
    pub gpu_ok: bool,
    pub gpu_renderer_ok: bool,
    pub gpu_tiler_ok: bool,

    pub disk_read_bytes: u64,
    pub disk_write_bytes: u64,
    pub disk_total_bytes: u64,
    pub disk_used_bytes: u64,
    pub disk_avail_bytes: u64,
    pub disk_ok: bool,

    pub net_in_bytes: u64,
    pub net_out_bytes: u64,
    pub net_interface: [libc::c_char; 32],
    pub net_ipv4: [libc::c_char; 48],
    pub net_vpn_active: bool,
    pub net_ok: bool,

    pub power_watts: f64,
    pub power_ok: bool,

    pub battery_pct: f64,
    pub battery_ok: bool,
    pub charging: bool,
    pub external_power: bool,

    pub battery_temp_c: f64,
    pub temp_ok: bool,

    pub battery_health_pct: f64,
    pub health_ok: bool,

    pub battery_cycles: u32,
    pub cycles_ok: bool,
    pub battery_design_cycles: u32,
    pub design_cycles_ok: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawProcEntry {
    pub pid: i32,
    pub ppid: i32,
    pub uid: u32,
    pub started_us: u64,
    pub cpu_ticks: u64,
    pub mem_bytes: u64,
    pub disk_read_bytes: u64,
    pub disk_write_bytes: u64,
    pub idle_wakeups: u64,
    pub rusage_ok: bool,
    pub comm: [libc::c_char; 64],
}

#[repr(C)]
struct RawProcList {
    entries: *mut RawProcEntry,
    count: i32,
}

unsafe extern "C" {
    fn ls_nanos_per_tick() -> f64;
    fn ls_current_uid() -> u32;
    fn ls_read_host() -> RawHostInfo;
    fn ls_read_per_core(out_cores: *mut RawCoreTicks, max_cores: i32) -> i32;
    fn ls_read_hardware_info() -> RawHardwareInfo;
    fn ls_read_smc() -> RawSmcInfo;
    fn ls_read_vitals() -> RawVitals;
    fn ls_snapshot_processes() -> RawProcList;
    fn ls_free_processes(list: RawProcList);
    fn ls_proc_name(pid: i32, buf: *mut libc::c_char, cap: u32) -> bool;
    fn ls_proc_path(pid: i32, buf: *mut libc::c_char, cap: u32) -> bool;
    fn ls_proc_cwd(pid: i32, buf: *mut libc::c_char, cap: u32) -> bool;
    fn ls_proc_cmdline(pid: i32, buf: *mut libc::c_char, cap: u32) -> bool;
}

pub fn nanos_per_tick() -> f64 {
    unsafe { ls_nanos_per_tick() }
}

pub fn current_uid() -> u32 {
    unsafe { ls_current_uid() }
}

pub fn read_host() -> RawHostInfo {
    unsafe { ls_read_host() }
}

pub fn read_hardware_info() -> RawHardwareInfo {
    unsafe { ls_read_hardware_info() }
}

pub fn read_smc() -> RawSmcInfo {
    unsafe { ls_read_smc() }
}

pub fn read_per_core(max_cores: usize) -> Vec<RawCoreTicks> {
    let cap = max_cores.clamp(1, 128);
    let mut buf = vec![RawCoreTicks::default(); cap];
    let n = unsafe { ls_read_per_core(buf.as_mut_ptr(), cap as i32) };
    buf.truncate(n.max(0) as usize);
    buf
}

pub fn read_vitals() -> RawVitals {
    unsafe { ls_read_vitals() }
}

pub fn snapshot_processes() -> Vec<RawProcEntry> {
    unsafe {
        let list = ls_snapshot_processes();
        if list.entries.is_null() || list.count <= 0 {
            ls_free_processes(list);
            return Vec::new();
        }
        let slice = std::slice::from_raw_parts(list.entries, list.count as usize);
        let out = slice.to_vec();
        ls_free_processes(list);
        out
    }
}

pub fn cbuf_string(buf: &[libc::c_char]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let bytes: Vec<u8> = buf[..len].iter().map(|&c| c as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn comm_string(entry: &RawProcEntry) -> String {
    cbuf_string(&entry.comm)
}

pub fn proc_name(pid: i32) -> Option<String> {
    let mut buf = [0 as libc::c_char; 64];
    if unsafe { ls_proc_name(pid, buf.as_mut_ptr(), buf.len() as u32) } {
        let s = cbuf_string(&buf);
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

pub fn proc_path(pid: i32) -> Option<String> {
    let mut buf = [0 as libc::c_char; 4096];
    if unsafe { ls_proc_path(pid, buf.as_mut_ptr(), buf.len() as u32) } {
        let s = cbuf_string(&buf);
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

pub fn proc_cwd(pid: i32) -> Option<String> {
    let mut buf = [0 as libc::c_char; 4096];
    if unsafe { ls_proc_cwd(pid, buf.as_mut_ptr(), buf.len() as u32) } {
        let s = cbuf_string(&buf);
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

pub fn proc_cmdline(pid: i32) -> Option<String> {
    let mut buf = [0 as libc::c_char; 4096];
    if unsafe { ls_proc_cmdline(pid, buf.as_mut_ptr(), buf.len() as u32) } {
        let s = cbuf_string(&buf);
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}
