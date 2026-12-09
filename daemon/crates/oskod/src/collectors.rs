use crate::ffi::{self, RawCoreTicks, RawHostInfo, RawProcEntry, RawVitals};
use osko_core::db::{MinuteAppRow, MinuteSystemRow};
use osko_core::models::{
    AppGroup, CoreLoad, CoverageInfo, DevService, FanInfo, HardwareProfile, HostTelemetry,
    ProcessItem,
};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const GENERIC_HOSTS: &[&str] = &[
    "launchd",
    "xpcproxy",
    "loginwindow",
    "windowserver",
    "finder",
    "dock",
    "systemuiserver",
    "kernel_task",
    "sshd",
    "cron",
];

const PROTECTED_SYSTEM_NAMES: &[&str] = &[
    "launchd",
    "kernel_task",
    "windowserver",
    "loginwindow",
    "dock",
    "finder",
    "systemuiserver",
    "coreaudiod",
    "oskod",
];

const IGNORED_SERVER_NAMES: &[&str] = &[
    "rapportd",
    "controlcenter",
    "airplayxpchelper",
    "sharingd",
    "identityservicesd",
    "remotepairingdeviced",
    "mDNSResponder",
    "mdnsresponder",
    "launchd",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ProcKey {
    pid: i32,
    started_us: u64,
}

#[derive(Debug, Clone)]
struct CachedMeta {
    name: String,
    path: Option<String>,
    bundle_path: Option<String>,
    bundle_id: Option<String>,
    bundle_name: Option<String>,
}

#[derive(Debug, Clone)]
struct BundleInfo {
    bundle_id: Option<String>,
    display_name: String,
}

#[derive(Debug, Clone, Copy)]
struct PrevProcUsage {
    cpu_ticks: u64,
    disk_read: u64,
    disk_write: u64,
    idle_wakeups: u64,
}

#[derive(Debug, Clone, Copy)]
struct PrevPsSample {
    cpu_secs: f64,
    rss_bytes: u64,
    at: Instant,
    last_cpu_pct: f64,
}

pub struct CollectorResult {
    pub hardware: HardwareProfile,
    pub host: HostTelemetry,
    pub groups: Vec<AppGroup>,
    pub dev_services: Vec<DevService>,
    pub coverage: CoverageInfo,
    pub self_cpu_pct: f64,
    pub self_mem_bytes: u64,
}

pub struct CollectorEngine {
    hardware: HardwareProfile,
    nanos_per_tick: f64,
    current_uid: u32,
    self_pid: i32,
    tick_count: u64,

    prev_wall: Option<Instant>,
    prev_host: Option<RawHostInfo>,
    prev_cores: Vec<RawCoreTicks>,
    prev_vitals: Option<RawVitals>,

    prev_usage: HashMap<ProcKey, PrevProcUsage>,
    prev_ps: HashMap<ProcKey, PrevPsSample>,
    meta_cache: HashMap<ProcKey, CachedMeta>,
    cwd_cache: HashMap<ProcKey, (Instant, Option<String>)>,
    bundle_cache: HashMap<String, BundleInfo>,

    cpu_window: HashMap<String, VecDeque<(Instant, f64)>>,

    last_port_scan: Option<Instant>,
    last_adapter_refresh: Instant,
    last_external_power: Option<bool>,
    listening_ports: HashMap<i32, Vec<u16>>,
}

impl CollectorEngine {
    pub fn new() -> Self {
        let hardware = probe_hardware_profile();
        Self {
            hardware,
            nanos_per_tick: ffi::nanos_per_tick(),
            current_uid: ffi::current_uid(),
            self_pid: std::process::id() as i32,
            tick_count: 0,
            prev_wall: None,
            prev_host: None,
            prev_cores: Vec::new(),
            prev_vitals: None,
            prev_usage: HashMap::new(),
            prev_ps: HashMap::new(),
            meta_cache: HashMap::new(),
            cwd_cache: HashMap::new(),
            bundle_cache: HashMap::new(),
            cpu_window: HashMap::new(),
            last_port_scan: None,
            last_adapter_refresh: Instant::now(),
            last_external_power: None,
            listening_ports: HashMap::new(),
        }
    }

    pub fn sample(&mut self, client_active: bool) -> CollectorResult {
        let sample_start = Instant::now();
        self.tick_count += 1;

        let now_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let now_mono_secs = self
            .prev_wall
            .map(|w| w.elapsed().as_secs_f64())
            .unwrap_or(2.0)
            .max(0.25);
        self.prev_wall = Some(sample_start);

        // 1. Read host, per-core, vitals, and AppleSMC sensors
        let raw_host = ffi::read_host();
        let total_cores = raw_host.total_cores.max(1) as usize;
        let raw_cores = ffi::read_per_core(total_cores);
        let raw_vitals = ffi::read_vitals();
        let raw_smc = ffi::read_smc();

        let (cpu_total, cpu_user, cpu_system) = compute_host_cpu(self.prev_host, raw_host);
        let per_core = compute_per_core(
            &self.prev_cores,
            &raw_cores,
            raw_host.efficiency_cores.max(0) as usize,
        );

        let (disk_read_bps, disk_write_bps, net_in_bps, net_out_bps) =
            compute_io_rates(self.prev_vitals, raw_vitals, now_mono_secs);

        // Preserve previous valid cumulative I/O counters on transient sysctl/IOKit failures
        // so the next successful read never computes a multi-GB/s phantom rate spike.
        let mut merged_vitals = raw_vitals;
        if let Some(prev) = self.prev_vitals {
            if !merged_vitals.disk_ok && prev.disk_ok {
                merged_vitals.disk_read_bytes = prev.disk_read_bytes;
                merged_vitals.disk_write_bytes = prev.disk_write_bytes;
                merged_vitals.disk_ok = true;
            }
            if !merged_vitals.net_ok && prev.net_ok {
                merged_vitals.net_in_bytes = prev.net_in_bytes;
                merged_vitals.net_out_bytes = prev.net_out_bytes;
                merged_vitals.net_ok = true;
            }
        }

        // Refresh power adapter metadata when AC connection toggles or every 60s
        let ext_power = raw_vitals.battery_ok.then_some(raw_vitals.external_power);
        let power_changed = ext_power != self.last_external_power;
        if power_changed || self.last_adapter_refresh.elapsed().as_secs() >= 60 {
            let hw = ffi::read_hardware_info();
            let adapter_name = {
                let s = ffi::cbuf_string(&hw.adapter_name);
                (!s.is_empty()).then_some(s)
            };
            self.hardware.adapter_name = adapter_name;
            self.hardware.adapter_watts = hw.adapter_ok.then_some(hw.adapter_watts);
            self.last_external_power = ext_power;
            self.last_adapter_refresh = sample_start;
        }

        self.prev_host = Some(raw_host);
        self.prev_cores = raw_cores;
        self.prev_vitals = Some(merged_vitals);

        let net_if_raw = ffi::cbuf_string(&raw_vitals.net_interface);
        let net_interface = (!net_if_raw.is_empty()).then_some(net_if_raw.clone());
        let net_type = net_interface.as_deref().map(|iface| {
            if iface == "en0" {
                "Wi-Fi".to_string()
            } else {
                "Ethernet".to_string()
            }
        });
        let net_ip_raw = ffi::cbuf_string(&raw_vitals.net_ipv4);
        let net_ipv4 = (!net_ip_raw.is_empty()).then_some(net_ip_raw);

        let mut fans: Vec<FanInfo> = Vec::new();
        let fan_count = raw_smc.fan_count.clamp(0, 4) as usize;
        for (idx, f) in raw_smc.fans.iter().enumerate().take(fan_count) {
            let label = match (fan_count, idx) {
                (2, 0) => "Left Fan".to_string(),
                (2, 1) => "Right Fan".to_string(),
                (1, 0) => "System Fan".to_string(),
                _ => format!("Fan {}", idx + 1),
            };
            fans.push(FanInfo {
                index: idx as u32,
                name: label,
                rpm: f.rpm,
                min_rpm: f.min_rpm,
                max_rpm: f.max_rpm,
            });
        }

        let power_watts = if raw_vitals.power_ok {
            Some(raw_vitals.power_watts)
        } else if raw_smc.pstr_ok {
            Some(raw_smc.pstr_watts)
        } else {
            None
        };
        let battery_temp_c = if raw_vitals.temp_ok {
            Some(raw_vitals.battery_temp_c)
        } else if raw_smc.battery_temp_ok {
            Some(raw_smc.battery_temp_c)
        } else {
            None
        };

        let host = HostTelemetry {
            ts: now_unix,
            cpu_total,
            cpu_user,
            cpu_system,
            cores_total: raw_host.total_cores.max(1) as u32,
            cores_efficiency: raw_host.efficiency_cores.max(0) as u32,
            cores_performance: raw_host.performance_cores.max(0) as u32,
            per_core,
            mem_used: raw_host.used_mem_bytes,
            mem_app: raw_host.app_mem_bytes,
            mem_wired: raw_host.wired_mem_bytes,
            mem_compressed: raw_host.compressed_mem_bytes,
            mem_cached: raw_host.cached_mem_bytes,
            mem_physical: raw_host.physical_mem_bytes,
            swap_used: raw_host.swap_used_bytes,
            swap_total: raw_host.swap_total_bytes,
            mem_pressure: raw_host.mem_pressure,
            gpu_pct: raw_vitals.gpu_ok.then_some(raw_vitals.gpu_pct),
            gpu_renderer_pct: raw_vitals.gpu_renderer_ok.then_some(raw_vitals.gpu_renderer_pct),
            gpu_tiler_pct: raw_vitals.gpu_tiler_ok.then_some(raw_vitals.gpu_tiler_pct),
            gpu_mem: (raw_vitals.gpu_mem_bytes > 0).then_some(raw_vitals.gpu_mem_bytes),
            gpu_alloc_mem: (raw_vitals.gpu_alloc_mem_bytes > 0).then_some(raw_vitals.gpu_alloc_mem_bytes),
            disk_read_bps,
            disk_write_bps,
            disk_read_total_bytes: merged_vitals.disk_read_bytes,
            disk_write_total_bytes: merged_vitals.disk_write_bytes,
            disk_total_bytes: raw_vitals.disk_total_bytes,
            disk_used_bytes: raw_vitals.disk_used_bytes,
            disk_avail_bytes: raw_vitals.disk_avail_bytes,
            net_in_bps,
            net_out_bps,
            net_in_total_bytes: merged_vitals.net_in_bytes,
            net_out_total_bytes: merged_vitals.net_out_bytes,
            net_interface,
            net_type,
            net_ipv4,
            net_vpn_active: raw_vitals.net_vpn_active,
            power_watts,
            dc_in_watts: raw_smc.pdtr_ok.then_some(raw_smc.pdtr_watts),
            battery_pct: raw_vitals.battery_ok.then_some(raw_vitals.battery_pct),
            charging: raw_vitals.battery_ok.then_some(raw_vitals.charging),
            external_power: raw_vitals.battery_ok.then_some(raw_vitals.external_power),
            battery_temp_c,
            battery_health_pct: raw_vitals.health_ok.then_some(raw_vitals.battery_health_pct),
            battery_cycles: raw_vitals.cycles_ok.then_some(raw_vitals.battery_cycles),
            battery_design_cycles: raw_vitals.design_cycles_ok.then_some(raw_vitals.battery_design_cycles),
            cpu_temp_c: raw_smc.cpu_temp_ok.then_some(raw_smc.cpu_temp_c),
            cpu_temp_peak_c: raw_smc.cpu_temp_ok.then_some(raw_smc.cpu_temp_peak_c),
            gpu_temp_c: raw_smc.gpu_temp_ok.then_some(raw_smc.gpu_temp_c),
            ssd_temp_c: raw_smc.ssd_temp_ok.then_some(raw_smc.ssd_temp_c),
            fans,
            thermal_level: raw_host.thermal_level,
            load_1m: raw_host.load_1m,
            load_5m: raw_host.load_5m,
            load_15m: raw_host.load_15m,
        };

        // 2. Refresh listening TCP ports (30s when client active, 60s when idle)
        let port_scan_interval = if client_active { 30 } else { 60 };
        let due_port_scan = self
            .last_port_scan
            .map(|t| t.elapsed().as_secs() >= port_scan_interval)
            .unwrap_or(true);
        if due_port_scan {
            self.listening_ports = scan_listening_ports();
            self.last_port_scan = Some(sample_start);
        }

        // 3. Snapshot all processes via KERN_PROC_ALL + RUSAGE_INFO_V4
        let raw_procs = ffi::snapshot_processes();
        let mut live_keys = HashSet::with_capacity(raw_procs.len());
        let mut pid_to_raw: HashMap<i32, &RawProcEntry> = HashMap::with_capacity(raw_procs.len());
        let mut missing_rusage_pids: Vec<i32> = Vec::new();

        for p in &raw_procs {
            let key = ProcKey {
                pid: p.pid,
                started_us: p.started_us,
            };
            live_keys.insert(key);
            pid_to_raw.insert(p.pid, p);
            if !p.rusage_ok {
                missing_rusage_pids.push(p.pid);
            }
            if !self.meta_cache.contains_key(&key) {
                let meta = self.resolve_meta(p);
                self.meta_cache.insert(key, meta);
            }
        }

        // 4. Targeted /bin/ps fallback for restricted system daemons (WindowServer, coreaudiod, etc.)
        let ps_interval = if client_active { 3 } else { 5 };
        let run_ps = !missing_rusage_pids.is_empty()
            && (self.tick_count <= 2 || self.tick_count.is_multiple_of(ps_interval));
        let ps_now = Instant::now();
        if run_ps {
            let ps_rows = query_ps_targeted(&missing_rusage_pids);
            for (pid, (cpu_secs, rss_bytes, ps_comm)) in ps_rows {
                if let Some(raw_p) = pid_to_raw.get(&pid) {
                    let key = ProcKey {
                        pid,
                        started_us: raw_p.started_us,
                    };
                    if let Some(meta) = self.meta_cache.get_mut(&key)
                        && meta.name.len() < ps_comm.len()
                        && !ps_comm.contains('/')
                    {
                        meta.name = ps_comm;
                    }
                    let cpu_pct = if let Some(prev) = self.prev_ps.get(&key) {
                        let dt = ps_now.saturating_duration_since(prev.at).as_secs_f64().max(0.25);
                        let dc = (cpu_secs - prev.cpu_secs).max(0.0);
                        (dc / dt * 100.0).clamp(0.0, total_cores as f64 * 100.0)
                    } else {
                        0.0
                    };
                    self.prev_ps.insert(
                        key,
                        PrevPsSample {
                            cpu_secs,
                            rss_bytes,
                            at: ps_now,
                            last_cpu_pct: cpu_pct,
                        },
                    );
                }
            }
        }

        // 5. Compute per-process metrics and attribute to AppGroups
        let max_cpu = total_cores as f64 * 100.0;
        let mut native_count = 0u32;
        let mut ps_fallback_count = 0u32;
        let mut unavailable_count = 0u32;
        let mut self_cpu_pct = 0.0f64;
        let mut self_mem_bytes = 0u64;

        let mut proc_items: Vec<(ProcKey, ProcessItem, GroupIdentity)> =
            Vec::with_capacity(raw_procs.len());

        for p in &raw_procs {
            let key = ProcKey {
                pid: p.pid,
                started_us: p.started_us,
            };
            let meta = match self.meta_cache.get(&key) {
                Some(m) => m.clone(),
                None => continue,
            };

            let (cpu_pct, mem_bytes, mem_is_rss, wakeups_per_sec, disk_r, disk_w, source) =
                if p.rusage_ok {
                    native_count += 1;
                    let (cpu, wk, dr, dw) = if let Some(prev) = self.prev_usage.get(&key) {
                        let d_cpu = p.cpu_ticks.saturating_sub(prev.cpu_ticks);
                        let cpu_ns = d_cpu as f64 * self.nanos_per_tick;
                        let pct = (cpu_ns / (now_mono_secs * 1e9) * 100.0).clamp(0.0, max_cpu);
                        let d_wk = p.idle_wakeups.saturating_sub(prev.idle_wakeups);
                        let d_dr = p.disk_read_bytes.saturating_sub(prev.disk_read);
                        let d_dw = p.disk_write_bytes.saturating_sub(prev.disk_write);
                        (
                            Some(pct),
                            Some(d_wk as f64 / now_mono_secs),
                            Some(d_dr as f64 / now_mono_secs),
                            Some(d_dw as f64 / now_mono_secs),
                        )
                    } else {
                        (None, None, None, None)
                    };
                    self.prev_usage.insert(
                        key,
                        PrevProcUsage {
                            cpu_ticks: p.cpu_ticks,
                            disk_read: p.disk_read_bytes,
                            disk_write: p.disk_write_bytes,
                            idle_wakeups: p.idle_wakeups,
                        },
                    );
                    (
                        cpu,
                        Some(p.mem_bytes),
                        false,
                        wk,
                        dr,
                        dw,
                        "native".to_string(),
                    )
                } else if let Some(ps) = self.prev_ps.get(&key) {
                    ps_fallback_count += 1;
                    (
                        Some(ps.last_cpu_pct),
                        Some(ps.rss_bytes),
                        true,
                        None,
                        None,
                        None,
                        "system_ps".to_string(),
                    )
                } else {
                    unavailable_count += 1;
                    (
                        None,
                        None,
                        false,
                        None,
                        None,
                        None,
                        "unavailable".to_string(),
                    )
                };

            if p.pid == self.self_pid {
                self_cpu_pct = cpu_pct.unwrap_or(0.0);
                self_mem_bytes = mem_bytes.unwrap_or(0);
            }

            let ports = self
                .listening_ports
                .get(&p.pid)
                .cloned()
                .unwrap_or_default();

            let identity = self.resolve_group_identity(p, &meta, &pid_to_raw);
            let item = ProcessItem {
                pid: p.pid,
                ppid: p.ppid,
                uid: p.uid,
                started_us: p.started_us,
                name: meta.name,
                path: meta.path,
                cwd: None, // populated lazily for dev services
                cpu_pct,
                mem_bytes,
                mem_is_rss,
                wakeups_per_sec,
                disk_read_bps: disk_r,
                disk_write_bps: disk_w,
                source,
                attribution: identity.attribution.clone(),
                listening_ports: ports,
            };

            proc_items.push((key, item, identity));
        }

        // 6. Detect Dev Services and lazily query cwd only for them
        let mut dev_services: Vec<DevService> = Vec::new();
        for (key, item, ident) in &mut proc_items {
            if let Some(runtime) = classify_dev_runtime(item, self.current_uid) {
                let cwd = self.cached_cwd(*key, sample_start);
                item.cwd = cwd.clone();
                dev_services.push(DevService {
                    pid: item.pid,
                    name: item.name.clone(),
                    runtime: runtime.to_string(),
                    parent_app: if ident.category == "application" {
                        Some(ident.name.clone())
                    } else {
                        None
                    },
                    group_key: ident.key.clone(),
                    cwd,
                    ports: item.listening_ports.clone(),
                    cpu_pct: item.cpu_pct.unwrap_or(0.0),
                    mem_bytes: item.mem_bytes.unwrap_or(0),
                    wakeups_per_sec: item.wakeups_per_sec.unwrap_or(0.0),
                    started_us: item.started_us,
                    path: item.path.clone(),
                });
            }
        }
        dev_services.sort_by(|a, b| {
            a.ports
                .is_empty()
                .cmp(&b.ports.is_empty())
                .then_with(|| b.mem_bytes.cmp(&a.mem_bytes))
        });

        // 7. Fold into AppGroups
        let mut group_map: HashMap<String, GroupAcc> = HashMap::new();
        for (_key, item, ident) in proc_items {
            let entry = group_map.entry(ident.key.clone()).or_insert_with(|| GroupAcc {
                key: ident.key,
                name: ident.name,
                bundle_id: ident.bundle_id,
                bundle_path: ident.bundle_path,
                category: ident.category,
                primary_attribution: ident.attribution,
                cpu_instant: 0.0,
                footprint_bytes: 0,
                has_footprint: false,
                resident_bytes: 0,
                has_rss: false,
                has_ps_fallback: false,
                wakeups_per_sec: 0.0,
                disk_read_bps: 0.0,
                disk_write_bps: 0.0,
                can_terminate: false,
                ports: BTreeSet::new(),
                processes: Vec::new(),
            });

            entry.cpu_instant += item.cpu_pct.unwrap_or(0.0);
            if let Some(m) = item.mem_bytes {
                if item.mem_is_rss {
                    entry.resident_bytes += m;
                    entry.has_rss = true;
                } else {
                    entry.footprint_bytes += m;
                    entry.has_footprint = true;
                }
            }
            if item.source == "system_ps" {
                entry.has_ps_fallback = true;
            }
            entry.wakeups_per_sec += item.wakeups_per_sec.unwrap_or(0.0);
            entry.disk_read_bps += item.disk_read_bps.unwrap_or(0.0);
            entry.disk_write_bps += item.disk_write_bps.unwrap_or(0.0);
            for port in &item.listening_ports {
                entry.ports.insert(*port);
            }
            if can_terminate_proc(&item, self.current_uid, self.self_pid) {
                entry.can_terminate = true;
            }
            entry.processes.push(item);
        }

        // Update 30-second rolling CPU window
        let mut active_group_keys = HashSet::with_capacity(group_map.len());
        let mut groups: Vec<AppGroup> = Vec::with_capacity(group_map.len());
        for (_, mut acc) in group_map {
            active_group_keys.insert(acc.key.clone());
            let win = self.cpu_window.entry(acc.key.clone()).or_default();
            win.push_back((sample_start, acc.cpu_instant));
            while let Some(&(at, _)) = win.front() {
                if sample_start.saturating_duration_since(at).as_secs() > 30 {
                    win.pop_front();
                } else {
                    break;
                }
            }
            let cpu_30s = if win.is_empty() {
                acc.cpu_instant
            } else {
                win.iter().map(|(_, v)| *v).sum::<f64>() / win.len() as f64
            };

            acc.processes.sort_by(|a, b| {
                b.cpu_pct
                    .unwrap_or(0.0)
                    .total_cmp(&a.cpu_pct.unwrap_or(0.0))
                    .then_with(|| b.mem_bytes.unwrap_or(0).cmp(&a.mem_bytes.unwrap_or(0)))
            });

            let mem_bytes = acc.footprint_bytes + acc.resident_bytes;
            let process_count = acc.processes.len() as u32;
            groups.push(AppGroup {
                key: acc.key,
                name: acc.name,
                bundle_id: acc.bundle_id,
                bundle_path: acc.bundle_path,
                category: acc.category,
                cpu_instant: acc.cpu_instant,
                cpu_30s,
                mem_bytes,
                footprint_bytes: acc.has_footprint.then_some(acc.footprint_bytes),
                resident_bytes: acc.has_rss.then_some(acc.resident_bytes),
                has_rss: acc.has_rss,
                has_ps_fallback: acc.has_ps_fallback,
                wakeups_per_sec: acc.wakeups_per_sec,
                disk_read_bps: acc.disk_read_bps,
                disk_write_bps: acc.disk_write_bps,
                process_count,
                primary_attribution: acc.primary_attribution,
                can_terminate: acc.can_terminate,
                listening_ports: acc.ports.into_iter().collect(),
                processes: acc.processes,
            });
        }

        groups.sort_by(|a, b| {
            b.cpu_30s
                .total_cmp(&a.cpu_30s)
                .then_with(|| b.mem_bytes.cmp(&a.mem_bytes))
        });

        // 8. Prune dead process caches so daemon RSS stays flat forever
        self.prev_usage.retain(|k, _| live_keys.contains(k));
        self.prev_ps.retain(|k, _| live_keys.contains(k));
        self.meta_cache.retain(|k, _| live_keys.contains(k));
        self.cwd_cache.retain(|k, _| live_keys.contains(k));
        self.cpu_window.retain(|k, _| active_group_keys.contains(k));

        let sample_ms = sample_start.elapsed().as_secs_f64() * 1000.0;
        let coverage = CoverageInfo {
            total_processes: raw_procs.len() as u32,
            native_count,
            ps_fallback_count,
            unavailable_count,
            sample_ms,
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

    fn resolve_meta(&mut self, p: &RawProcEntry) -> CachedMeta {
        let path = ffi::proc_path(p.pid);
        let proc_name = ffi::proc_name(p.pid);
        let comm = ffi::comm_string(p);

        let base_from_path = path
            .as_deref()
            .and_then(|s| s.rsplit('/').next())
            .filter(|s| !s.is_empty());

        let name = if let Some(pn) = proc_name.as_deref().filter(|s| !s.is_empty()) {
            pn.to_string()
        } else if let Some(bp) = base_from_path {
            bp.to_string()
        } else if !comm.is_empty() {
            comm
        } else {
            format!("pid {}", p.pid)
        };

        let bundle_path = path.as_deref().and_then(extract_outer_app_bundle);
        let (bundle_id, bundle_name) = if let Some(ref bp) = bundle_path {
            let info = self.lookup_bundle_info(bp);
            (info.bundle_id, Some(info.display_name))
        } else {
            (None, None)
        };

        CachedMeta {
            name,
            path,
            bundle_path,
            bundle_id,
            bundle_name,
        }
    }

    fn lookup_bundle_info(&mut self, bundle_path: &str) -> BundleInfo {
        if let Some(info) = self.bundle_cache.get(bundle_path) {
            return info.clone();
        }
        let stem = bundle_path
            .rsplit('/')
            .next()
            .unwrap_or(bundle_path)
            .strip_suffix(".app")
            .unwrap_or(bundle_path)
            .to_string();

        let mut bundle_id = None;
        let mut display_name = stem;

        let plist_path = format!("{bundle_path}/Contents/Info.plist");
        if let Ok(bytes) = std::fs::read(&plist_path)
            && !bytes.starts_with(b"bplist")
            && let Ok(text) = std::str::from_utf8(&bytes)
        {
            if let Some(id) = extract_plist_xml_string(text, "CFBundleIdentifier") {
                bundle_id = Some(id);
            }
            if let Some(dn) = extract_plist_xml_string(text, "CFBundleDisplayName")
                .or_else(|| extract_plist_xml_string(text, "CFBundleName"))
                && !dn.trim().is_empty()
                && dn.len() <= 48
            {
                display_name = dn;
            }
        }

        let info = BundleInfo {
            bundle_id,
            display_name,
        };
        if self.bundle_cache.len() < 2048 {
            self.bundle_cache
                .insert(bundle_path.to_string(), info.clone());
        }
        info
    }

    fn resolve_group_identity(
        &self,
        p: &RawProcEntry,
        meta: &CachedMeta,
        pid_to_raw: &HashMap<i32, &RawProcEntry>,
    ) -> GroupIdentity {
        // 1. Direct outer .app bundle
        if let Some(ref bp) = meta.bundle_path {
            let is_sys_app = bp.starts_with("/System/Library/CoreServices/")
                || bp.starts_with("/System/Library/PrivateFrameworks/");
            let name = meta.bundle_name.clone().unwrap_or_else(|| meta.name.clone());
            let key = meta
                .bundle_id
                .as_ref()
                .map(|id| format!("bundle:{id}"))
                .unwrap_or_else(|| format!("app:{bp}"));
            return GroupIdentity {
                key,
                name,
                bundle_id: meta.bundle_id.clone(),
                bundle_path: Some(bp.clone()),
                category: if is_sys_app { "system" } else { "application" }.into(),
                attribution: "bundle".into(),
            };
        }

        // 2. Walk parent chain to attribute helpers/workers/CLI children to launching .app
        let mut cursor = p.ppid;
        let mut hops = 0;
        while cursor > 1 && hops < 12 {
            hops += 1;
            let Some(parent_raw) = pid_to_raw.get(&cursor) else {
                break;
            };
            let parent_key = ProcKey {
                pid: parent_raw.pid,
                started_us: parent_raw.started_us,
            };
            if let Some(pm) = self.meta_cache.get(&parent_key) {
                let lower = pm.name.to_ascii_lowercase();
                if GENERIC_HOSTS.contains(&lower.as_str()) {
                    break;
                }
                if let Some(ref bp) = pm.bundle_path {
                    let is_sys_app = bp.starts_with("/System/Library/CoreServices/")
                        || bp.starts_with("/System/Library/PrivateFrameworks/");
                    if !is_sys_app {
                        let name = pm.bundle_name.clone().unwrap_or_else(|| pm.name.clone());
                        let key = pm
                            .bundle_id
                            .as_ref()
                            .map(|id| format!("bundle:{id}"))
                            .unwrap_or_else(|| format!("app:{bp}"));
                        return GroupIdentity {
                            key,
                            name,
                            bundle_id: pm.bundle_id.clone(),
                            bundle_path: Some(bp.clone()),
                            category: "application".into(),
                            attribution: "parent_chain".into(),
                        };
                    }
                }
            }
            if parent_raw.ppid == cursor {
                break;
            }
            cursor = parent_raw.ppid;
        }

        // 3. Standalone system or background process
        let is_system = p.uid < 500
            || meta
                .path
                .as_deref()
                .map(|s| {
                    s.starts_with("/System/")
                        || s.starts_with("/usr/libexec/")
                        || s.starts_with("/sbin/")
                        || s.starts_with("/usr/sbin/")
                })
                .unwrap_or(false);

        GroupIdentity {
            key: format!("proc:{}", meta.name.to_ascii_lowercase()),
            name: meta.name.clone(),
            bundle_id: None,
            bundle_path: None,
            category: if is_system { "system" } else { "background" }.into(),
            attribution: "standalone".into(),
        }
    }

    fn cached_cwd(&mut self, key: ProcKey, now: Instant) -> Option<String> {
        if let Some((cached_at, val)) = self.cwd_cache.get(&key)
            && now.saturating_duration_since(*cached_at).as_secs() < 60
        {
            return val.clone();
        }
        let val = ffi::proc_cwd(key.pid);
        self.cwd_cache.insert(key, (now, val.clone()));
        val
    }
}

struct GroupIdentity {
    key: String,
    name: String,
    bundle_id: Option<String>,
    bundle_path: Option<String>,
    category: String,
    attribution: String,
}

struct GroupAcc {
    key: String,
    name: String,
    bundle_id: Option<String>,
    bundle_path: Option<String>,
    category: String,
    primary_attribution: String,
    cpu_instant: f64,
    footprint_bytes: u64,
    has_footprint: bool,
    resident_bytes: u64,
    has_rss: bool,
    has_ps_fallback: bool,
    wakeups_per_sec: f64,
    disk_read_bps: f64,
    disk_write_bps: f64,
    can_terminate: bool,
    ports: BTreeSet<u16>,
    processes: Vec<ProcessItem>,
}

/// Selects the union of top CPU, top Memory, top Wakeups, and top Disk apps
/// so hot/minute storage captures memory leakers and wakeup offenders even when idle on CPU.
pub fn select_top_groups_for_persistence(groups: &[AppGroup]) -> Vec<&AppGroup> {
    let mut chosen: HashSet<&str> = HashSet::new();
    let mut out: Vec<&AppGroup> = Vec::new();

    let mut by_cpu: Vec<&AppGroup> = groups.iter().collect();
    by_cpu.sort_by(|a, b| b.cpu_30s.total_cmp(&a.cpu_30s));
    for g in by_cpu.into_iter().take(15) {
        if chosen.insert(g.key.as_str()) {
            out.push(g);
        }
    }

    let mut by_mem: Vec<&AppGroup> = groups.iter().collect();
    by_mem.sort_by_key(|a| std::cmp::Reverse(a.mem_bytes));
    for g in by_mem.into_iter().take(15) {
        if chosen.insert(g.key.as_str()) {
            out.push(g);
        }
    }

    let mut by_wk: Vec<&AppGroup> = groups.iter().collect();
    by_wk.sort_by(|a, b| b.wakeups_per_sec.total_cmp(&a.wakeups_per_sec));
    for g in by_wk.into_iter().take(6) {
        if g.wakeups_per_sec >= 10.0 && chosen.insert(g.key.as_str()) {
            out.push(g);
        }
    }

    let mut by_disk: Vec<&AppGroup> = groups.iter().collect();
    by_disk.sort_by(|a, b| {
        (b.disk_read_bps + b.disk_write_bps).total_cmp(&(a.disk_read_bps + a.disk_write_bps))
    });
    for g in by_disk.into_iter().take(6) {
        if (g.disk_read_bps + g.disk_write_bps) >= 64.0 * 1024.0 && chosen.insert(g.key.as_str()) {
            out.push(g);
        }
    }

    out
}

/// Accumulates in-memory samples within a 1-minute bucket and emits compact minute rows.
pub struct MinuteAccumulator {
    bucket_ts: Option<i64>,
    count: u32,
    cpu_sum: f64,
    cpu_user_sum: f64,
    cpu_sys_sum: f64,
    cpu_peak: f64,
    mem_used_sum: u128,
    mem_app_sum: u128,
    mem_wired_sum: u128,
    mem_comp_sum: u128,
    mem_cached_sum: u128,
    mem_physical: u64,
    swap_max: u64,
    mem_pressure_max: i32,
    gpu_sum: f64,
    gpu_cnt: u32,
    disk_r_sum: f64,
    disk_w_sum: f64,
    net_in_sum: f64,
    net_out_sum: f64,
    power_sum: f64,
    power_cnt: u32,
    batt_sum: f64,
    batt_cnt: u32,
    cpu_temp_sum: f64,
    cpu_temp_cnt: u32,
    gpu_temp_sum: f64,
    gpu_temp_cnt: u32,
    fan_rpm_max: Option<f64>,
    thermal_max: i32,
    load_sum: f64,
    apps: HashMap<String, MinAppAcc>,
}

struct MinAppAcc {
    name: String,
    bundle_id: Option<String>,
    bundle_path: Option<String>,
    category: String,
    count: u32,
    cpu_sum: f64,
    cpu_peak: f64,
    mem_sum: u128,
    mem_peak: u64,
    mem_end: u64,
    wakeups_sum: f64,
    disk_bytes: u64,
    proc_count: u32,
}

impl Default for MinuteAccumulator {
    fn default() -> Self {
        Self::new()
    }
}

impl MinuteAccumulator {
    pub fn new() -> Self {
        Self {
            bucket_ts: None,
            count: 0,
            cpu_sum: 0.0,
            cpu_user_sum: 0.0,
            cpu_sys_sum: 0.0,
            cpu_peak: 0.0,
            mem_used_sum: 0,
            mem_app_sum: 0,
            mem_wired_sum: 0,
            mem_comp_sum: 0,
            mem_cached_sum: 0,
            mem_physical: 0,
            swap_max: 0,
            mem_pressure_max: 1,
            gpu_sum: 0.0,
            gpu_cnt: 0,
            disk_r_sum: 0.0,
            disk_w_sum: 0.0,
            net_in_sum: 0.0,
            net_out_sum: 0.0,
            power_sum: 0.0,
            power_cnt: 0,
            batt_sum: 0.0,
            batt_cnt: 0,
            cpu_temp_sum: 0.0,
            cpu_temp_cnt: 0,
            gpu_temp_sum: 0.0,
            gpu_temp_cnt: 0,
            fan_rpm_max: None,
            thermal_max: 0,
            load_sum: 0.0,
            apps: HashMap::new(),
        }
    }

    /// Adds a sample; if the minute boundary rolled over, returns the completed minute payload.
    pub fn push(
        &mut self,
        host: &HostTelemetry,
        groups: &[AppGroup],
        dt_secs: f64,
    ) -> Option<(MinuteSystemRow, Vec<MinuteAppRow>)> {
        let minute_ts = (host.ts / 60) * 60;
        let flushed = match self.bucket_ts {
            Some(prev_bucket) if minute_ts != prev_bucket => self.flush(),
            _ => None,
        };

        if self.bucket_ts.is_none() {
            self.bucket_ts = Some(minute_ts);
        }

        self.count += 1;
        self.cpu_sum += host.cpu_total;
        self.cpu_user_sum += host.cpu_user;
        self.cpu_sys_sum += host.cpu_system;
        if host.cpu_total > self.cpu_peak {
            self.cpu_peak = host.cpu_total;
        }
        self.mem_used_sum += host.mem_used as u128;
        self.mem_app_sum += host.mem_app as u128;
        self.mem_wired_sum += host.mem_wired as u128;
        self.mem_comp_sum += host.mem_compressed as u128;
        self.mem_cached_sum += host.mem_cached as u128;
        self.mem_physical = host.mem_physical;
        self.swap_max = self.swap_max.max(host.swap_used);
        self.mem_pressure_max = self.mem_pressure_max.max(host.mem_pressure);
        if let Some(g) = host.gpu_pct {
            self.gpu_sum += g;
            self.gpu_cnt += 1;
        }
        self.disk_r_sum += host.disk_read_bps;
        self.disk_w_sum += host.disk_write_bps;
        self.net_in_sum += host.net_in_bps;
        self.net_out_sum += host.net_out_bps;
        if let Some(w) = host.power_watts {
            self.power_sum += w;
            self.power_cnt += 1;
        }
        if let Some(b) = host.battery_pct {
            self.batt_sum += b;
            self.batt_cnt += 1;
        }
        if let Some(ct) = host.cpu_temp_c {
            self.cpu_temp_sum += ct;
            self.cpu_temp_cnt += 1;
        }
        if let Some(gt) = host.gpu_temp_c {
            self.gpu_temp_sum += gt;
            self.gpu_temp_cnt += 1;
        }
        if let Some(fmax) = host.fans.iter().map(|f| f.rpm).reduce(f64::max) {
            self.fan_rpm_max = Some(self.fan_rpm_max.map_or(fmax, |prev| prev.max(fmax)));
        }
        self.thermal_max = self.thermal_max.max(host.thermal_level);
        self.load_sum += host.load_1m;

        for g in select_top_groups_for_persistence(groups) {
            let entry = self.apps.entry(g.key.clone()).or_insert_with(|| MinAppAcc {
                name: g.name.clone(),
                bundle_id: g.bundle_id.clone(),
                bundle_path: g.bundle_path.clone(),
                category: g.category.clone(),
                count: 0,
                cpu_sum: 0.0,
                cpu_peak: 0.0,
                mem_sum: 0,
                mem_peak: 0,
                mem_end: 0,
                wakeups_sum: 0.0,
                disk_bytes: 0,
                proc_count: 0,
            });
            entry.count += 1;
            entry.cpu_sum += g.cpu_instant;
            if g.cpu_instant > entry.cpu_peak {
                entry.cpu_peak = g.cpu_instant;
            }
            entry.mem_sum += g.mem_bytes as u128;
            entry.mem_peak = entry.mem_peak.max(g.mem_bytes);
            entry.mem_end = g.mem_bytes;
            entry.wakeups_sum += g.wakeups_per_sec;
            let dbytes = ((g.disk_read_bps + g.disk_write_bps) * dt_secs).max(0.0) as u64;
            entry.disk_bytes = entry.disk_bytes.saturating_add(dbytes);
            entry.proc_count = g.process_count;
        }

        flushed
    }

    pub fn flush(&mut self) -> Option<(MinuteSystemRow, Vec<MinuteAppRow>)> {
        let ts = self.bucket_ts.take()?;
        if self.count == 0 {
            return None;
        }
        let n = self.count as f64;
        let nu = self.count as u128;
        let sys = MinuteSystemRow {
            ts,
            cpu_avg: self.cpu_sum / n,
            cpu_user: self.cpu_user_sum / n,
            cpu_system: self.cpu_sys_sum / n,
            cpu_peak: self.cpu_peak,
            mem_used: (self.mem_used_sum / nu) as u64,
            mem_app: (self.mem_app_sum / nu) as u64,
            mem_wired: (self.mem_wired_sum / nu) as u64,
            mem_compressed: (self.mem_comp_sum / nu) as u64,
            mem_cached: (self.mem_cached_sum / nu) as u64,
            mem_physical: self.mem_physical,
            swap_used: self.swap_max,
            mem_pressure_max: self.mem_pressure_max,
            gpu_pct: (self.gpu_cnt > 0).then(|| self.gpu_sum / self.gpu_cnt as f64),
            disk_read_bps: self.disk_r_sum / n,
            disk_write_bps: self.disk_w_sum / n,
            net_in_bps: self.net_in_sum / n,
            net_out_bps: self.net_out_sum / n,
            power_watts: (self.power_cnt > 0).then(|| self.power_sum / self.power_cnt as f64),
            battery_pct: (self.batt_cnt > 0).then(|| self.batt_sum / self.batt_cnt as f64),
            cpu_temp_c: (self.cpu_temp_cnt > 0).then(|| self.cpu_temp_sum / self.cpu_temp_cnt as f64),
            gpu_temp_c: (self.gpu_temp_cnt > 0).then(|| self.gpu_temp_sum / self.gpu_temp_cnt as f64),
            fan_rpm_max: self.fan_rpm_max,
            thermal_max: self.thermal_max,
            load_1m: self.load_sum / n,
            sample_count: self.count,
        };

        let mut app_rows: Vec<MinuteAppRow> = self
            .apps
            .drain()
            .map(|(app_key, a)| {
                let an = a.count.max(1) as f64;
                MinuteAppRow {
                    app_key,
                    name: a.name,
                    bundle_id: a.bundle_id,
                    bundle_path: a.bundle_path,
                    category: a.category,
                    cpu_avg: a.cpu_sum / an,
                    cpu_peak: a.cpu_peak,
                    mem_avg: (a.mem_sum / a.count.max(1) as u128) as u64,
                    mem_peak: a.mem_peak,
                    mem_end: a.mem_end,
                    wakeups_avg: a.wakeups_sum / an,
                    disk_bytes: a.disk_bytes,
                    proc_count: a.proc_count,
                }
            })
            .collect();

        // Keep top 40 most relevant apps for the minute (preserves CPU, memory, and wakeups)
        if app_rows.len() > 40 {
            app_rows.sort_by(|a, b| {
                let score_a = a.cpu_avg * 2.0 + (a.mem_peak as f64 / 500_000_000.0) + a.wakeups_avg / 200.0;
                let score_b = b.cpu_avg * 2.0 + (b.mem_peak as f64 / 500_000_000.0) + b.wakeups_avg / 200.0;
                score_b.total_cmp(&score_a)
            });
            app_rows.truncate(40);
        }

        // Reset counters
        self.count = 0;
        self.cpu_sum = 0.0;
        self.cpu_user_sum = 0.0;
        self.cpu_sys_sum = 0.0;
        self.cpu_peak = 0.0;
        self.mem_used_sum = 0;
        self.mem_app_sum = 0;
        self.mem_wired_sum = 0;
        self.mem_comp_sum = 0;
        self.mem_cached_sum = 0;
        self.swap_max = 0;
        self.mem_pressure_max = 1;
        self.gpu_sum = 0.0;
        self.gpu_cnt = 0;
        self.disk_r_sum = 0.0;
        self.disk_w_sum = 0.0;
        self.net_in_sum = 0.0;
        self.net_out_sum = 0.0;
        self.power_sum = 0.0;
        self.power_cnt = 0;
        self.batt_sum = 0.0;
        self.batt_cnt = 0;
        self.cpu_temp_sum = 0.0;
        self.cpu_temp_cnt = 0;
        self.gpu_temp_sum = 0.0;
        self.gpu_temp_cnt = 0;
        self.fan_rpm_max = None;
        self.thermal_max = 0;
        self.load_sum = 0.0;

        Some((sys, app_rows))
    }
}

fn probe_hardware_profile() -> HardwareProfile {
    let raw_hw = ffi::read_hardware_info();
    let raw_host = ffi::read_host();

    let chip_name = {
        let s = ffi::cbuf_string(&raw_hw.chip_name);
        if s.is_empty() { "Apple Silicon".to_string() } else { s }
    };
    let model_id = {
        let s = ffi::cbuf_string(&raw_hw.model_id);
        if s.is_empty() { "Mac".to_string() } else { s }
    };
    let adapter_name = {
        let s = ffi::cbuf_string(&raw_hw.adapter_name);
        (!s.is_empty()).then_some(s)
    };
    let adapter_watts = raw_hw.adapter_ok.then_some(raw_hw.adapter_watts);

    let os_version = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| format!("macOS {}", String::from_utf8_lossy(&o.stdout).trim()))
        .unwrap_or_else(|| "macOS".to_string());

    let (disk_model, disk_smart_status) = probe_disk_info();

    HardwareProfile {
        chip_name,
        model_id,
        os_version,
        cpu_cores_total: raw_host.total_cores.max(1) as u32,
        cpu_cores_efficiency: raw_host.efficiency_cores.max(0) as u32,
        cpu_cores_performance: raw_host.performance_cores.max(0) as u32,
        gpu_cores: raw_hw.gpu_cores.max(0) as u32,
        mem_physical_bytes: raw_host.physical_mem_bytes,
        boot_ts: raw_hw.boot_ts,
        disk_model,
        disk_smart_status,
        adapter_name,
        adapter_watts,
    }
}

fn probe_disk_info() -> (String, String) {
    let mut model = "Apple SSD".to_string();
    let mut smart = "Verified".to_string();
    if let Ok(out) = Command::new("/usr/sbin/diskutil").args(["info", "disk0"]).output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            if let Some(rest) = line.split_once("Device / Media Name:") {
                let v = rest.1.trim();
                if !v.is_empty() {
                    model = v.to_string();
                }
            } else if let Some(rest) = line.split_once("SMART Status:") {
                let v = rest.1.trim();
                if !v.is_empty() {
                    smart = v.to_string();
                }
            }
        }
    }
    (model, smart)
}

fn compute_host_cpu(prev: Option<RawHostInfo>, curr: RawHostInfo) -> (f64, f64, f64) {
    let Some(p) = prev else {
        return (0.0, 0.0, 0.0);
    };
    if !p.cpu_ok || !curr.cpu_ok {
        return (0.0, 0.0, 0.0);
    }
    let du = curr.user_ticks.wrapping_sub(p.user_ticks) as f64;
    let ds = curr.system_ticks.wrapping_sub(p.system_ticks) as f64;
    let dn = curr.nice_ticks.wrapping_sub(p.nice_ticks) as f64;
    let di = curr.idle_ticks.wrapping_sub(p.idle_ticks) as f64;
    let total = du + ds + dn + di;
    if total <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let user = ((du + dn) / total * 100.0).clamp(0.0, 100.0);
    let sys = (ds / total * 100.0).clamp(0.0, 100.0);
    ((user + sys).clamp(0.0, 100.0), user, sys)
}

fn compute_per_core(
    prev: &[RawCoreTicks],
    curr: &[RawCoreTicks],
    efficiency_cores: usize,
) -> Vec<CoreLoad> {
    curr.iter()
        .enumerate()
        .map(|(i, c)| {
            let (user, system) = if let Some(p) = prev.get(i) {
                let du = c.user_ticks.wrapping_sub(p.user_ticks) as f64;
                let ds = c.system_ticks.wrapping_sub(p.system_ticks) as f64;
                let dn = c.nice_ticks.wrapping_sub(p.nice_ticks) as f64;
                let di = c.idle_ticks.wrapping_sub(p.idle_ticks) as f64;
                let total = du + ds + dn + di;
                if total > 0.0 {
                    (
                        ((du + dn) / total * 100.0).clamp(0.0, 100.0),
                        (ds / total * 100.0).clamp(0.0, 100.0),
                    )
                } else {
                    (0.0, 0.0)
                }
            } else {
                (0.0, 0.0)
            };
            CoreLoad {
                index: i as u32,
                is_efficiency: efficiency_cores > 0 && i < efficiency_cores,
                user,
                system,
                total: (user + system).clamp(0.0, 100.0),
            }
        })
        .collect()
}

fn compute_io_rates(prev: Option<RawVitals>, curr: RawVitals, dt: f64) -> (f64, f64, f64, f64) {
    let Some(p) = prev else {
        return (0.0, 0.0, 0.0, 0.0);
    };
    let (dr, dw) = if p.disk_ok && curr.disk_ok {
        (
            curr.disk_read_bytes.saturating_sub(p.disk_read_bytes) as f64 / dt,
            curr.disk_write_bytes.saturating_sub(p.disk_write_bytes) as f64 / dt,
        )
    } else {
        (0.0, 0.0)
    };
    let (ni, no) = if p.net_ok && curr.net_ok {
        (
            curr.net_in_bytes.saturating_sub(p.net_in_bytes) as f64 / dt,
            curr.net_out_bytes.saturating_sub(p.net_out_bytes) as f64 / dt,
        )
    } else {
        (0.0, 0.0)
    };
    (dr, dw, ni, no)
}

fn extract_outer_app_bundle(path: &str) -> Option<String> {
    if let Some(idx) = path.find(".app/") {
        return Some(path[..idx + 4].to_string());
    }
    if path.ends_with(".app") {
        return Some(path.to_string());
    }
    None
}

fn extract_plist_xml_string(xml: &str, key: &str) -> Option<String> {
    let needle = format!("<key>{key}</key>");
    let start = xml.find(&needle)?;
    let rest = xml[start + needle.len()..].trim_start();
    // Only match an immediate <string>...</string> value so missing/empty keys never bleed into later keys.
    let after_open = rest.strip_prefix("<string>")?;
    let s_close = after_open.find("</string>")?;
    let val = after_open[..s_close].trim();
    if val.is_empty() {
        None
    } else {
        Some(val.to_string())
    }
}

fn can_terminate_proc(item: &ProcessItem, current_uid: u32, self_pid: i32) -> bool {
    if item.pid <= 1 || item.pid == self_pid || item.uid != current_uid {
        return false;
    }
    let lower = item.name.to_ascii_lowercase();
    if PROTECTED_SYSTEM_NAMES.contains(&lower.as_str()) {
        return false;
    }
    if let Some(ref p) = item.path
        && p.starts_with("/System/Library/CoreServices/")
    {
        return false;
    }
    true
}

fn classify_dev_runtime(item: &ProcessItem, current_uid: u32) -> Option<&'static str> {
    if item.uid != current_uid {
        return None;
    }
    let lower = item.name.to_ascii_lowercase();
    if lower == "node" || lower == "bun" || lower == "deno" || lower == "esbuild" || lower == "tsx" {
        return Some("node");
    }
    if lower == "python"
        || lower == "python3"
        || lower.starts_with("python3.")
        || lower == "uvicorn"
        || lower == "gunicorn"
    {
        return Some("python");
    }
    if lower == "cargo" || lower == "rustc" || lower == "rust-analyzer" {
        return Some("rust");
    }
    if lower == "swift"
        || lower == "swiftc"
        || lower == "swift-frontend"
        || lower == "sourcekit-lsp"
        || lower == "xcodebuild"
    {
        return Some("swift");
    }
    if lower == "go" || lower == "gopls" {
        return Some("go");
    }
    if lower == "java" || lower == "gradle" {
        return Some("java");
    }
    if lower.contains("docker")
        || lower.contains("orbstack")
        || lower == "colima"
        || lower.starts_with("qemu-system")
    {
        return Some("docker");
    }
    if lower == "postgres"
        || lower == "mysqld"
        || lower == "redis-server"
        || lower == "mongod"
        || lower == "clickhouse"
    {
        return Some("db");
    }
    if lower.contains("language_server")
        || lower == "tsserver"
        || lower == "clangd"
        || lower == "pyright"
    {
        return Some("lsp");
    }
    if lower == "ssh" && !item.listening_ports.is_empty() {
        return Some("tunnel");
    }
    if lower == "sccache" || lower == "nginx" || lower == "caddy" || lower == "caddy2" || lower == "cloudflared" {
        return Some("server");
    }
    if !item.listening_ports.is_empty() && !IGNORED_SERVER_NAMES.contains(&lower.as_str()) {
        // Skip consumer GUI desktop apps opening internal IPC sockets (WeChat, QQ, NeteaseMusic, etc.)
        let is_gui_bundle_main = item
            .path
            .as_deref()
            .map(|p| p.contains(".app/Contents/"))
            .unwrap_or(false);
        if !is_gui_bundle_main {
            return Some("server");
        }
    }
    None
}

fn query_ps_targeted(pids: &[i32]) -> HashMap<i32, (f64, u64, String)> {
    let mut out = HashMap::new();
    for chunk in pids.chunks(250) {
        let arg = chunk
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let Ok(output) = Command::new("/bin/ps")
            .args(["-p", &arg, "-o", "pid=,time=,rss=,comm="])
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let mut fields = trimmed.split_whitespace();
            let Some(pid_s) = fields.next() else {
                continue;
            };
            let Some(time_s) = fields.next() else {
                continue;
            };
            let Some(rss_s) = fields.next() else {
                continue;
            };
            let comm_raw = fields.collect::<Vec<_>>().join(" ");
            let comm = comm_raw
                .rsplit('/')
                .next()
                .unwrap_or(&comm_raw)
                .to_string();

            if let (Ok(pid), Some(secs), Ok(rss_kb)) = (
                pid_s.parse::<i32>(),
                parse_ps_time(time_s),
                rss_s.parse::<u64>(),
            ) {
                out.insert(pid, (secs, rss_kb * 1024, comm));
            }
        }
    }
    out
}

fn parse_ps_time(s: &str) -> Option<f64> {
    let (days, rest) = if let Some((d, r)) = s.split_once('-') {
        (d.parse::<f64>().ok()?, r)
    } else {
        (0.0, s)
    };
    let parts: Vec<&str> = rest.split(':').collect();
    match parts.len() {
        2 => {
            let m = parts[0].parse::<f64>().ok()?;
            let sec = parts[1].parse::<f64>().ok()?;
            Some(days * 86_400.0 + m * 60.0 + sec)
        }
        3 => {
            let h = parts[0].parse::<f64>().ok()?;
            let m = parts[1].parse::<f64>().ok()?;
            let sec = parts[2].parse::<f64>().ok()?;
            Some(days * 86_400.0 + h * 3600.0 + m * 60.0 + sec)
        }
        _ => None,
    }
}

fn scan_listening_ports() -> HashMap<i32, Vec<u16>> {
    let mut map: HashMap<i32, BTreeSet<u16>> = HashMap::new();
    let Ok(output) = Command::new("/usr/sbin/lsof")
        .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pn"])
        .output()
    else {
        return HashMap::new();
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut current_pid: Option<i32> = None;
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix('p') {
            current_pid = rest.parse::<i32>().ok();
        } else if let Some(rest) = line.strip_prefix('n')
            && let Some(pid) = current_pid
            && let Some(port_str) = rest.rsplit(':').next()
            && let Ok(port) = port_str.parse::<u16>()
        {
            map.entry(pid).or_default().insert(port);
        }
    }
    map.into_iter()
        .map(|(k, v)| (k, v.into_iter().collect()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ps_time_variants() {
        assert!((parse_ps_time("0:12.34").unwrap() - 12.34).abs() < 1e-6);
        assert!((parse_ps_time("2:05.50").unwrap() - 125.5).abs() < 1e-6);
        assert!((parse_ps_time("1:02:03.00").unwrap() - 3723.0).abs() < 1e-6);
        assert!((parse_ps_time("2-01:00:00").unwrap() - (2.0 * 86400.0 + 3600.0)).abs() < 1e-6);
    }

    #[test]
    fn outer_app_bundle_prefers_outermost() {
        assert_eq!(
            extract_outer_app_bundle(
                "/Applications/Cursor.app/Contents/Frameworks/Cursor Helper.app/Contents/MacOS/Cursor Helper"
            )
            .as_deref(),
            Some("/Applications/Cursor.app")
        );
        assert_eq!(extract_outer_app_bundle("/usr/bin/env"), None);
    }

    #[test]
    fn plist_xml_extract() {
        let xml = r#"<dict><key>CFBundleIdentifier</key><string>com.todesktop.230313mzl4w4u92</string><key>EmptyKey</key><string/><key>CFBundleDisplayName</key><string>Cursor</string></dict>"#;
        assert_eq!(
            extract_plist_xml_string(xml, "CFBundleIdentifier").as_deref(),
            Some("com.todesktop.230313mzl4w4u92")
        );
        assert_eq!(
            extract_plist_xml_string(xml, "EmptyKey"),
            None
        );
        assert_eq!(
            extract_plist_xml_string(xml, "CFBundleDisplayName").as_deref(),
            Some("Cursor")
        );
    }

    #[test]
    fn proc_cmdline_does_not_leak_env_on_empty_argv() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "sleep 5; true", "osko-test-sh", "", "trailing-arg"])
            .env("OSKO_SECRET_SENTINEL_TEST", "DO_NOT_LEAK_ENVP")
            .spawn()
            .expect("spawn sh");
        let pid = child.id() as i32;
        std::thread::sleep(std::time::Duration::from_millis(60));
        let cmdline = ffi::proc_cmdline(pid).expect("expected live cmdline");
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            cmdline.contains("trailing-arg"),
            "expected trailing-arg in cmdline: {cmdline}"
        );
        assert!(
            !cmdline.contains("DO_NOT_LEAK_ENVP") && !cmdline.contains("OSKO_SECRET_SENTINEL_TEST"),
            "envp leaked into cmdline: {cmdline}"
        );
    }

    #[test]
    fn vitals_reports_ok_flags_for_disk_and_network() {
        let v = ffi::read_vitals();
        assert!(v.net_ok, "expected net_ok == true");
        assert!(v.disk_ok, "expected disk_ok == true");
    }
}
