export type Lang = 'en' | 'zh';
export type ThemeMode = 'light' | 'dark';
export type NavTab =
  | 'overview'
  | 'timeline'
  | 'hardware'
  | 'memory'
  | 'storage'
  | 'power'
  | 'processes'
  | 'events'
  | 'developer'
  | 'settings';

export interface HardwareProfile {
  chip_name: string;
  model_id: string;
  os_version: string;
  cpu_cores_total: number;
  cpu_cores_efficiency: number;
  cpu_cores_performance: number;
  gpu_cores: number;
  gpu_name?: string | null;
  mem_physical_bytes: number;
  boot_ts: number;
  disk_model: string;
  disk_smart_status: string;
  adapter_name?: string | null;
  adapter_watts?: number | null;
}

export interface FanInfo {
  index: number;
  name: string;
  rpm: number;
  min_rpm: number;
  max_rpm: number;
}

export interface CoreLoad {
  index: number;
  is_efficiency: boolean;
  user: number;
  system: number;
  total: number;
}

export interface HostTelemetry {
  ts: number;
  cpu_total: number;
  cpu_user: number;
  cpu_system: number;
  cores_total: number;
  cores_efficiency: number;
  cores_performance: number;
  per_core: CoreLoad[];

  mem_used: number;
  mem_app: number;
  mem_wired: number;
  mem_compressed: number;
  mem_cached: number;
  mem_physical: number;
  swap_used: number;
  swap_total: number;
  mem_pressure: number;
  commit_bytes?: number | null;
  commit_limit_bytes?: number | null;
  pages_in_per_sec?: number | null;
  pagefile_available?: boolean | null;
  physical_disk_available?: boolean | null;
  logical_read_bps?: number | null;
  logical_write_bps?: number | null;
  idle_secs?: number | null;

  gpu_pct?: number | null;
  gpu_renderer_pct?: number | null;
  gpu_tiler_pct?: number | null;
  gpu_mem?: number | null;
  gpu_alloc_mem?: number | null;

  disk_read_bps: number;
  disk_write_bps: number;
  disk_read_total_bytes: number;
  disk_write_total_bytes: number;
  disk_total_bytes: number;
  disk_used_bytes: number;
  disk_avail_bytes: number;

  net_in_bps: number;
  net_out_bps: number;
  net_in_total_bytes: number;
  net_out_total_bytes: number;
  net_interface?: string | null;
  net_type?: string | null;
  net_ipv4?: string | null;
  net_vpn_active: boolean;

  power_watts?: number | null;
  cpu_power_watts?: number | null;
  gpu_power_watts?: number | null;
  cpu_energy_wh?: number | null;
  dc_in_watts?: number | null;
  battery_pct?: number | null;
  charging?: boolean | null;
  external_power?: boolean | null;
  battery_temp_c?: number | null;
  battery_health_pct?: number | null;
  battery_cycles?: number | null;
  battery_design_cycles?: number | null;

  cpu_temp_c?: number | null;
  cpu_temp_peak_c?: number | null;
  gpu_temp_c?: number | null;
  ssd_temp_c?: number | null;
  fans: FanInfo[];

  thermal_level: number;
  load_1m: number;
  load_5m: number;
  load_15m: number;
}

export interface ProcessItem {
  pid: number;
  ppid: number;
  uid: number;
  started_us: number;
  name: string;
  path?: string | null;
  cwd?: string | null;
  cpu_pct?: number | null;
  mem_bytes?: number | null;
  mem_is_rss: boolean;
  wakeups_per_sec?: number | null;
  disk_read_bps?: number | null;
  disk_write_bps?: number | null;
  source: string;
  attribution: string;
  listening_ports: number[];
}

export interface AppGroup {
  key: string;
  name: string;
  bundle_id?: string | null;
  bundle_path?: string | null;
  category: string;
  cpu_instant: number;
  cpu_30s: number;
  mem_bytes: number;
  footprint_bytes?: number | null;
  resident_bytes?: number | null;
  has_rss: boolean;
  has_ps_fallback: boolean;
  wakeups_per_sec: number;
  disk_read_bps: number;
  disk_write_bps: number;
  process_count: number;
  primary_attribution: string;
  can_terminate: boolean;
  listening_ports: number[];
  processes: ProcessItem[];
}

export interface DevService {
  pid: number;
  name: string;
  runtime: string;
  parent_app?: string | null;
  group_key: string;
  cwd?: string | null;
  ports: number[];
  cpu_pct: number;
  mem_bytes: number;
  wakeups_per_sec: number;
  started_us: number;
  path?: string | null;
}

export interface CoverageInfo {
  total_processes: number;
  native_count: number;
  ps_fallback_count: number;
  unavailable_count: number;
  sample_ms: number;
}

export interface DaemonHealth {
  pid: number;
  version: string;
  started_ts: number;
  uptime_secs: number;
  self_cpu_pct: number;
  self_mem_bytes: number;
  sample_interval_secs: number;
  total_samples: number;
  last_persisted_ts?: number | null;
  write_failures?: number;
  recent?: {
    minutes: number;
    mean_cpu: number | null;
    mean_ram: number | null;
    max_pressure: number | null;
  } | null;
  db_path: string;
  db_size_bytes: number;
  hot_rows: number;
  minute_rows: number;
  hour_rows: number;
  incident_count: number;
}

export interface IncidentRecord {
  id: number;
  start_ts: number;
  end_ts: number;
  kind: string;
  severity: string;
  title: string;
  summary: string;
  peak_value: number;
  primary_app_key?: string | null;
  primary_app_name?: string | null;
  details_json: string;
}

export interface LiveSnapshot {
  hardware: HardwareProfile;
  host: HostTelemetry;
  coverage: CoverageInfo;
  daemon: DaemonHealth;
  groups: AppGroup[];
  dev_services: DevService[];
  recent_incidents: IncidentRecord[];
}

export interface TimelinePoint {
  ts: number;
  cpu_total: number;
  cpu_user: number;
  cpu_system: number;
  mem_used: number;
  mem_app: number;
  mem_wired: number;
  mem_compressed: number;
  mem_physical: number;
  swap_used: number;
  pagefile_available: boolean | null;
  physical_disk_available: boolean | null;
  mem_pressure: number;
  gpu_pct?: number | null;
  disk_read_bps: number;
  disk_write_bps: number;
  net_in_bps: number;
  net_out_bps: number;
  power_watts?: number | null;
  battery_pct?: number | null;
  cpu_temp_c?: number | null;
  gpu_temp_c?: number | null;
  fan_rpm_max?: number | null;
  thermal_level: number;
}

export interface WindowTotals {
  disk_read_bytes: number;
  disk_write_bytes: number;
  net_in_bytes: number;
  net_out_bytes: number;
  energy_wh: number;
  peak_cpu_temp_c?: number | null;
  peak_gpu_temp_c?: number | null;
  peak_fan_rpm?: number | null;
  peak_power_watts?: number | null;
}

export interface RangeAppSummary {
  app_key: string;
  name: string;
  bundle_path?: string | null;
  category: string;
  cpu_avg: number;
  cpu_peak: number;
  mem_avg: number;
  mem_peak: number;
  wakeups_avg: number;
  disk_bytes: number;
  sample_count: number;
}

export interface MemoryGrowthEntry {
  app_key: string;
  name: string;
  bundle_path?: string | null;
  category: string;
  start_bytes: number;
  end_bytes: number;
  peak_bytes: number;
  delta_bytes: number;
  growth_ratio: number;
  sample_points: number[];
}

export interface TimelineBundle {
  points: TimelinePoint[];
  totals: WindowTotals;
  top_apps: RangeAppSummary[];
  from_ts: number;
  to_ts: number;
}

export interface Episode {
  id: number;
  start_ts: number;
  end_ts: number;
  kind: string;
  scope?: string | null;
  severity: string;
  title: string;
  summary: string;
  count: number;
  peak_value: number;
  primary_app_name: string | null;
}

export interface ReplayBrief {
  schema: 'osko.replay.v1';
  ts: number;
  sample_ts: number | null;
  apps_from_ts: number | null;
  apps_to_ts: number | null;
  resolution_secs: number;
  saved: boolean;
  host_cpu_pct: number | null;
  memory_bytes: number | null;
  gpu_pct: number | null;
  power_watts: number | null;
  before_cpu: number | null;
  after_cpu: number | null;
  baseline_cpu: number | null;
  apps: { name: string; cpu_avg: number; mem_peak: number }[];
}

export interface Diagnosis {
  schema: 'osko.diagnose.v1';
  from_ts: number;
  to_ts: number;
  covered_secs: number;
  estimated_secs: number;
  unknown_secs: number;
  tiers: string[];
  gaps: { from_ts: number; to_ts: number }[];
  gap_count: number;
  host_cpu_avg_pct: number | null;
  host_cpu_peak_pct: number | null;
  host_cpu_peak_tier: string | null;
  before_cpu_pct: number | null;
  after_cpu_pct: number | null;
  baseline_cpu_pct: number | null;
  memory_peak_bytes: number | null;
  memory_peak_tier: string | null;
  power_peak_w: number | null;
  power_peak_tier: string | null;
  power_peak_ts: number | null;
  energy_wh: number | null;
  estimated_wh: number | null;
  measured_secs: number;
  apps: ReplayBrief['apps'];
  incident_count: number;
}

export interface Doctor {
  schema: 'osko.doctor.v1';
  status: 'ok' | 'warning' | 'error';
  checked_ts: number;
  daemon_online: boolean;
  daemon_version: string | null;
  sample_interval_secs: number | null;
  total_samples: number | null;
  db_readable: boolean;
  last_write_ts: number | null;
  age_secs: number | null;
  minutes_24h: number | null;
  last_minute_ts: number | null;
  write_failures: number | null;
  issues: string[];
}

export interface Replay {
  brief: ReplayBrief;
  ts: number;
  resolution_secs: number;
  points: TimelinePoint[];
  apps: RangeAppSummary[];
  before_cpu: number | null;
  after_cpu: number | null;
  baseline_cpu: number | null;
  saved: boolean;
}

export interface SystemEvent {
  ts: number;
  provider: string;
  event_id: number;
  level: string;
  summary: string;
}

export interface Profile {
  kind: 'app' | 'project';
  key: string;
  name: string;
  observed_secs: number;
  starts: number;
  cpu_avg: number;
  cpu_peak: number;
  mem_avg: number;
  mem_peak: number;
  io_bytes: number;
  last_ts: number;
  version: string | null;
  version_changes: number;
  previous_cpu_avg: number | null;
  previous_mem_avg: number | null;
  previous_version: string | null;
}

interface EnergyBreakdown {
  peak_ts: number | null;
  cpu_wh: number | null;
  gpu_wh: number | null;
  idle_wh: number | null;
  active_wh: number | null;
  measured_secs: number;
  idle_secs: number;
  busy_secs: number;
  estimated_wh: number;
  estimated_secs: number;
}

export interface DailyEnergyRow extends EnergyBreakdown {
  day: string;
  day_ts: number;
  active_secs: number;
  energy_wh: number;
  power_avg_w?: number | null;
  power_peak_w?: number | null;
  cpu_avg: number;
  gpu_avg?: number | null;
  disk_bytes: number;
  net_bytes: number;
}

export interface MonthlyEnergyRow extends EnergyBreakdown {
  month: string;
  active_secs: number;
  energy_wh: number;
  power_peak_w?: number | null;
  days: number;
}

export interface EnergyLedger {
  peak_ts: number | null;
  all_time_measured_secs: number;
  all_time_estimated_secs: number;
  all_time_estimated_wh: number;
  today_wh: number;
  today_active_secs: number;
  month_wh: number;
  month_active_secs: number;
  year_wh: number;
  year_active_secs: number;
  all_time_wh: number;
  all_time_active_secs: number;
  peak_power_watts?: number | null;
  first_record_ts?: number | null;
  daily: DailyEnergyRow[];
  monthly: MonthlyEnergyRow[];
}
