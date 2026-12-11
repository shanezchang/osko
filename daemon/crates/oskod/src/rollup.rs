use osko_core::db::{MinuteAppRow, MinuteSystemRow};
use osko_core::models::{AppGroup, CoverageInfo, DevService, HardwareProfile, HostTelemetry};
use std::collections::{HashMap, HashSet};

pub struct CollectorResult {
    pub hardware: HardwareProfile,
    pub host: HostTelemetry,
    pub groups: Vec<AppGroup>,
    pub dev_services: Vec<DevService>,
    pub coverage: CoverageInfo,
    pub self_cpu_pct: f64,
    pub self_mem_bytes: u64,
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
            cpu_temp_c: (self.cpu_temp_cnt > 0)
                .then(|| self.cpu_temp_sum / self.cpu_temp_cnt as f64),
            gpu_temp_c: (self.gpu_temp_cnt > 0)
                .then(|| self.gpu_temp_sum / self.gpu_temp_cnt as f64),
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
                let score_a =
                    a.cpu_avg * 2.0 + (a.mem_peak as f64 / 500_000_000.0) + a.wakeups_avg / 200.0;
                let score_b =
                    b.cpu_avg * 2.0 + (b.mem_peak as f64 / 500_000_000.0) + b.wakeups_avg / 200.0;
                score_b.total_cmp(&score_a)
            });
            app_rows.truncate(40);
        }

        *self = Self::new();
        Some((sys, app_rows))
    }
}
