use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HardwareProfile {
    pub chip_name: String,
    pub model_id: String,
    pub os_version: String,
    pub cpu_cores_total: u32,
    pub cpu_cores_efficiency: u32,
    pub cpu_cores_performance: u32,
    pub gpu_cores: u32,
    #[serde(default)]
    pub gpu_name: Option<String>,
    pub mem_physical_bytes: u64,
    pub boot_ts: i64,
    pub disk_model: String,
    pub disk_smart_status: String,
    pub adapter_name: Option<String>,
    pub adapter_watts: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FanInfo {
    pub index: u32,
    pub name: String,
    pub rpm: f64,
    pub min_rpm: f64,
    pub max_rpm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CoreLoad {
    pub index: u32,
    pub is_efficiency: bool,
    pub user: f64,
    pub system: f64,
    pub total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HostTelemetry {
    pub ts: i64,
    pub cpu_total: f64,
    pub cpu_user: f64,
    pub cpu_system: f64,
    pub cores_total: u32,
    pub cores_efficiency: u32,
    pub cores_performance: u32,
    pub per_core: Vec<CoreLoad>,

    pub mem_used: u64,
    pub mem_app: u64,
    pub mem_wired: u64,
    pub mem_compressed: u64,
    pub mem_cached: u64,
    pub mem_physical: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    /// False invalidates both swap counters; None means the source did not report availability.
    #[serde(default)]
    pub pagefile_available: Option<bool>,
    #[serde(default)]
    pub commit_bytes: Option<u64>,
    #[serde(default)]
    pub commit_limit_bytes: Option<u64>,
    #[serde(default)]
    pub pages_in_per_sec: Option<f64>,
    pub mem_pressure: i32, // 1=normal, 2=warning, 4=critical

    pub gpu_pct: Option<f64>,
    #[serde(default)]
    pub gpu_renderer_pct: Option<f64>,
    #[serde(default)]
    pub gpu_tiler_pct: Option<f64>,
    pub gpu_mem: Option<u64>,
    #[serde(default)]
    pub gpu_alloc_mem: Option<u64>,
    /// False invalidates the physical disk rates and cumulative I/O counters, not volume sizes.
    #[serde(default)]
    pub physical_disk_available: Option<bool>,
    /// Process transfer counters can include cache, network and device I/O.
    #[serde(default)]
    pub logical_read_bps: Option<f64>,
    #[serde(default)]
    pub logical_write_bps: Option<f64>,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    #[serde(default)]
    pub disk_read_total_bytes: u64,
    #[serde(default)]
    pub disk_write_total_bytes: u64,
    #[serde(default)]
    pub disk_total_bytes: u64,
    #[serde(default)]
    pub disk_used_bytes: u64,
    #[serde(default)]
    pub disk_avail_bytes: u64,
    pub net_in_bps: f64,
    pub net_out_bps: f64,
    #[serde(default)]
    pub net_in_total_bytes: u64,
    #[serde(default)]
    pub net_out_total_bytes: u64,
    #[serde(default)]
    pub net_interface: Option<String>,
    #[serde(default)]
    pub net_type: Option<String>,
    #[serde(default)]
    pub net_ipv4: Option<String>,
    #[serde(default)]
    pub net_vpn_active: bool,

    /// Seconds since the last input in the collector's interactive session.
    #[serde(default)]
    pub idle_secs: Option<u64>,
    pub power_watts: Option<f64>,
    #[serde(default)]
    pub cpu_power_watts: Option<f64>,
    #[serde(default)]
    pub gpu_power_watts: Option<f64>,
    #[serde(default)]
    pub cpu_energy_wh: Option<f64>,
    #[serde(default)]
    pub dc_in_watts: Option<f64>,
    pub battery_pct: Option<f64>,
    pub charging: Option<bool>,
    pub external_power: Option<bool>,
    pub battery_temp_c: Option<f64>,
    pub battery_health_pct: Option<f64>,
    pub battery_cycles: Option<u32>,
    #[serde(default)]
    pub battery_design_cycles: Option<u32>,

    #[serde(default)]
    pub cpu_temp_c: Option<f64>,
    #[serde(default)]
    pub cpu_temp_peak_c: Option<f64>,
    #[serde(default)]
    pub gpu_temp_c: Option<f64>,
    #[serde(default)]
    pub ssd_temp_c: Option<f64>,
    #[serde(default)]
    pub fans: Vec<FanInfo>,

    pub thermal_level: i32, // 0=nominal, 1=fair, 2=serious, 3=critical
    pub load_1m: f64,
    pub load_5m: f64,
    pub load_15m: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProcessItem {
    pub pid: i32,
    pub ppid: i32,
    pub uid: u32,
    pub started_us: u64,
    pub name: String,
    pub path: Option<String>,
    pub cwd: Option<String>,
    pub cpu_pct: Option<f64>,
    pub mem_bytes: Option<u64>,
    pub mem_is_rss: bool,
    pub wakeups_per_sec: Option<f64>,
    pub disk_read_bps: Option<f64>,
    pub disk_write_bps: Option<f64>,
    pub source: String, // "native" | "system_ps" | "unavailable"
    pub attribution: String,
    pub listening_ports: Vec<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppGroup {
    pub key: String,
    pub name: String,
    pub bundle_id: Option<String>,
    pub bundle_path: Option<String>,
    pub category: String, // "application" | "system" | "background"
    pub cpu_instant: f64,
    pub cpu_30s: f64,
    pub mem_bytes: u64,
    pub footprint_bytes: Option<u64>,
    pub resident_bytes: Option<u64>,
    pub has_rss: bool,
    pub has_ps_fallback: bool,
    pub wakeups_per_sec: f64,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    pub process_count: u32,
    pub primary_attribution: String,
    pub can_terminate: bool,
    pub listening_ports: Vec<u16>,
    pub processes: Vec<ProcessItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DevService {
    pub pid: i32,
    pub name: String,
    pub runtime: String, // "node" | "python" | "rust" | "swift" | "go" | "java" | "docker" | "lsp" | "db" | "server"
    pub parent_app: Option<String>,
    pub group_key: String,
    pub cwd: Option<String>,
    pub ports: Vec<u16>,
    pub cpu_pct: f64,
    pub mem_bytes: u64,
    pub wakeups_per_sec: f64,
    pub started_us: u64,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CoverageInfo {
    pub total_processes: u32,
    pub native_count: u32,
    pub ps_fallback_count: u32,
    pub unavailable_count: u32,
    pub sample_ms: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct RecentCoverage {
    pub minutes: u32,
    pub mean_cpu: Option<f64>,
    pub mean_ram: Option<f64>,
    pub max_pressure: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DaemonHealth {
    pub pid: i32,
    pub version: String,
    pub started_ts: i64,
    pub uptime_secs: u64,
    pub self_cpu_pct: f64,
    pub self_mem_bytes: u64,
    pub sample_interval_secs: u64,
    pub total_samples: u64,
    #[serde(default)]
    pub last_persisted_ts: Option<i64>,
    #[serde(default)]
    pub write_failures: u64,
    #[serde(default)]
    pub recent: Option<RecentCoverage>,
    pub db_path: String,
    pub db_size_bytes: u64,
    pub hot_rows: u64,
    pub minute_rows: u64,
    pub hour_rows: u64,
    pub incident_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LiveSnapshot {
    pub hardware: HardwareProfile,
    pub host: HostTelemetry,
    pub coverage: CoverageInfo,
    pub daemon: DaemonHealth,
    pub groups: Vec<AppGroup>,
    pub dev_services: Vec<DevService>,
    pub recent_incidents: Vec<IncidentRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IncidentRecord {
    pub id: i64,
    pub start_ts: i64,
    pub end_ts: i64,
    pub kind: String,     // "cpu_spike" | "memory_pressure" | "swap_surge" | "disk_storm" | "thermal_throttle" | "wakeup_storm"
    pub severity: String, // "warning" | "critical"
    pub title: String,
    pub summary: String,
    pub peak_value: f64,
    pub primary_app_key: Option<String>,
    pub primary_app_name: Option<String>,
    pub details_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimelinePoint {
    pub ts: i64,
    pub cpu_total: f64,
    pub cpu_user: f64,
    pub cpu_system: f64,
    pub mem_used: u64,
    pub mem_app: u64,
    pub mem_wired: u64,
    pub mem_compressed: u64,
    pub mem_physical: u64,
    pub swap_used: u64,
    pub pagefile_available: Option<bool>,
    pub physical_disk_available: Option<bool>,
    pub mem_pressure: i32,
    pub gpu_pct: Option<f64>,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    pub net_in_bps: f64,
    pub net_out_bps: f64,
    pub power_watts: Option<f64>,
    pub battery_pct: Option<f64>,
    #[serde(default)]
    pub cpu_temp_c: Option<f64>,
    #[serde(default)]
    pub gpu_temp_c: Option<f64>,
    #[serde(default)]
    pub fan_rpm_max: Option<f64>,
    pub thermal_level: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct WindowTotals {
    pub disk_read_bytes: u64,
    pub disk_write_bytes: u64,
    pub net_in_bytes: u64,
    pub net_out_bytes: u64,
    pub energy_wh: f64,
    pub peak_cpu_temp_c: Option<f64>,
    pub peak_gpu_temp_c: Option<f64>,
    pub peak_fan_rpm: Option<f64>,
    pub peak_power_watts: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct DailyEnergyRow {
    pub day: String, // YYYY-MM-DD (local time)
    pub day_ts: i64,
    /// Telemetry coverage; not a measurement of user input.
    pub active_secs: u64,
    /// Includes estimated_wh from pre-interval records.
    pub energy_wh: f64,
    pub power_avg_w: Option<f64>,
    pub power_peak_w: Option<f64>,
    pub peak_ts: Option<i64>,
    pub cpu_wh: Option<f64>,
    pub gpu_wh: Option<f64>,
    pub idle_wh: Option<f64>,
    pub active_wh: Option<f64>,
    #[serde(default)]
    pub measured_secs: u64,
    #[serde(default)]
    pub estimated_wh: f64,
    #[serde(default)]
    pub estimated_secs: u64,
    // Input status coverage is independent of power availability.
    #[serde(default)]
    pub idle_secs: u64,
    #[serde(default)]
    pub busy_secs: u64,
    pub cpu_avg: f64,
    pub gpu_avg: Option<f64>,
    pub disk_bytes: u64,
    pub net_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct MonthlyEnergyRow {
    pub month: String, // YYYY-MM (local time)
    pub active_secs: u64,
    pub energy_wh: f64,
    pub power_peak_w: Option<f64>,
    pub peak_ts: Option<i64>,
    pub cpu_wh: Option<f64>,
    pub gpu_wh: Option<f64>,
    pub idle_wh: Option<f64>,
    pub active_wh: Option<f64>,
    #[serde(default)]
    pub measured_secs: u64,
    #[serde(default)]
    pub estimated_wh: f64,
    #[serde(default)]
    pub estimated_secs: u64,
    #[serde(default)]
    pub idle_secs: u64,
    #[serde(default)]
    pub busy_secs: u64,
    pub days: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct EnergyLedger {
    pub today_wh: f64,
    pub today_active_secs: u64,
    pub month_wh: f64,
    pub month_active_secs: u64,
    pub year_wh: f64,
    pub year_active_secs: u64,
    pub all_time_wh: f64,
    pub all_time_active_secs: u64,
    #[serde(default)]
    pub all_time_measured_secs: u64,
    #[serde(default)]
    pub all_time_estimated_wh: f64,
    #[serde(default)]
    pub all_time_estimated_secs: u64,
    pub peak_power_watts: Option<f64>,
    pub peak_ts: Option<i64>,
    pub first_record_ts: Option<i64>,
    pub daily: Vec<DailyEnergyRow>,
    pub monthly: Vec<MonthlyEnergyRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RangeAppSummary {
    pub app_key: String,
    pub name: String,
    pub bundle_path: Option<String>,
    pub category: String,
    pub cpu_avg: f64,
    pub cpu_peak: f64,
    pub mem_avg: u64,
    pub mem_peak: u64,
    pub wakeups_avg: f64,
    pub disk_bytes: u64,
    pub sample_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MemoryGrowthEntry {
    pub app_key: String,
    pub name: String,
    pub bundle_path: Option<String>,
    pub category: String,
    pub start_bytes: u64,
    pub end_bytes: u64,
    pub peak_bytes: u64,
    pub delta_bytes: i64,
    pub growth_ratio: f64, // fraction of intervals where memory increased (0..1)
    pub sample_points: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum IpcRequest {
    Live,
    Health,
    /// Read the latest health snapshot without changing the sampling cadence.
    Probe,
    Cmdlines { pids: Vec<i32> },
    Ping,
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum IpcResponse {
    Live { data: Box<LiveSnapshot> },
    Health { data: DaemonHealth },
    Cmdlines { map: std::collections::HashMap<i32, String> },
    Pong { pid: i32, version: String },
    Error { message: String },
}
