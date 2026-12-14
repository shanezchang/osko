use osko_core::db::{EnergyTotals, MinuteAppRow, MinuteSystemRow};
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

/// One union per sample for both history tiers. Both collectors already return
/// groups in descending 30-second CPU order. Keep that order for ties, too.
pub fn select_top_groups_for_persistence(groups: &[AppGroup]) -> Vec<&AppGroup> {
    let capacity = groups.len().min(15 + 15 + 6 + 6);
    let mut chosen = HashSet::with_capacity(capacity);
    let mut out = Vec::with_capacity(capacity);
    let mut add = |i: usize| {
        let g = &groups[i];
        if chosen.insert(g.key.as_str()) {
            out.push(g);
        }
    };
    (0..groups.len().min(15)).for_each(&mut add);

    // Partition only the eligible candidates, then order the small prefix.
    let mut ranked = Vec::with_capacity(groups.len());
    let mut top = |limit,
                   eligible: fn(&AppGroup) -> bool,
                   cmp: fn(&AppGroup, &AppGroup) -> std::cmp::Ordering| {
        ranked.clear();
        ranked.extend((0..groups.len()).filter(|&i| eligible(&groups[i])));
        let order = |&a: &usize, &b: &usize| cmp(&groups[a], &groups[b]).then(a.cmp(&b));
        if ranked.len() > limit {
            ranked.select_nth_unstable_by(limit, order);
            ranked.truncate(limit);
        }
        ranked.sort_unstable_by(order);
        ranked.iter().copied().for_each(&mut add);
    };
    top(15, |_| true, |a, b| b.mem_bytes.cmp(&a.mem_bytes));
    top(
        6,
        |g| g.wakeups_per_sec >= 10.0,
        |a, b| b.wakeups_per_sec.total_cmp(&a.wakeups_per_sec),
    );
    top(
        6,
        |g| g.disk_read_bps + g.disk_write_bps >= 64.0 * 1024.0,
        |a, b| {
            (b.disk_read_bps + b.disk_write_bps).total_cmp(&(a.disk_read_bps + a.disk_write_bps))
        },
    );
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
    disk_secs: f64,
    last_ts: Option<i64>,
    energy: EnergyTotals,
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

#[derive(Default)]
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
            disk_secs: 0.0,
            last_ts: None,
            energy: EnergyTotals::default(),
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

    fn add_interval(&mut self, host: &HostTelemetry, energy: &EnergyTotals) {
        let secs = energy.active_secs;
        self.energy.merge(energy);
        if host.physical_disk_available != Some(false) {
            self.disk_secs += secs;
            self.disk_r_sum += host.disk_read_bps * secs;
            self.disk_w_sum += host.disk_write_bps * secs;
        }
        self.net_in_sum += host.net_in_bps * secs;
        self.net_out_sum += host.net_out_bps * secs;
    }

    /// Adds a sample; if the minute boundary rolled over, returns the completed minute payload.
    pub fn push(
        &mut self,
        host: &HostTelemetry,
        top_groups: &[&AppGroup],
        dt_secs: f64,
    ) -> Option<(MinuteSystemRow, Vec<MinuteAppRow>)> {
        if self.last_ts.is_some_and(|ts| host.ts <= ts) {
            return None;
        }
        let minute_ts = host.ts.div_euclid(60) * 60;
        let (prev, current) = EnergyTotals::split_sample(host, self.last_ts, dt_secs);
        let dt_secs = prev.active_secs + current.active_secs;
        let flushed = if self.bucket_ts.is_some_and(|ts| ts != minute_ts) {
            self.add_interval(host, &prev);
            self.flush()
        } else {
            None
        };
        self.bucket_ts = Some(minute_ts);
        self.last_ts = Some(host.ts);
        self.add_interval(host, &current);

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
        if host.pagefile_available != Some(false) {
            self.swap_max = self.swap_max.max(host.swap_used);
        }
        self.mem_pressure_max = self.mem_pressure_max.max(host.mem_pressure);
        if let Some(g) = host.gpu_pct {
            self.gpu_sum += g;
            self.gpu_cnt += 1;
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

        for g in top_groups {
            let entry = if let Some(entry) = self.apps.get_mut(&g.key) {
                entry
            } else {
                self.apps.entry(g.key.clone()).or_insert_with(|| MinAppAcc {
                    name: g.name.clone(),
                    bundle_id: g.bundle_id.clone(),
                    bundle_path: g.bundle_path.clone(),
                    category: g.category.clone(),
                    ..Default::default()
                })
            };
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
        let rate = |bytes: f64, secs: f64| if secs > 0.0 { bytes / secs } else { 0.0 };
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
            disk_secs: self.disk_secs,
            disk_read_bps: rate(self.disk_r_sum, self.disk_secs),
            disk_write_bps: rate(self.disk_w_sum, self.disk_secs),
            net_in_bps: rate(self.net_in_sum, self.energy.active_secs),
            net_out_bps: rate(self.net_out_sum, self.energy.active_secs),
            power_watts: self.energy.power_avg_w(),
            energy: std::mem::take(&mut self.energy),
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

#[cfg(test)]
mod tests {
    use super::*;
    use osko_core::db::TelemetryDb;
    use std::path::Path;

    const HOUR: i64 = 1_760_000_400;

    fn host() -> HostTelemetry {
        serde_json::from_value(serde_json::json!({
            "ts": HOUR, "cpu_total": 10, "cpu_user": 8, "cpu_system": 2,
            "cores_total": 1, "cores_efficiency": 0, "cores_performance": 1, "per_core": [],
            "mem_used": 1, "mem_app": 1, "mem_wired": 0, "mem_compressed": 0, "mem_cached": 0,
            "mem_physical": 10, "swap_used": 0, "swap_total": 0, "mem_pressure": 1,
            "disk_read_bps": 100, "disk_write_bps": 0, "net_in_bps": 30, "net_out_bps": 0,
            "thermal_level": 0, "load_1m": 0, "load_5m": 0, "load_15m": 0
        })).unwrap()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    #[test]
    fn top_union_preserves_rank_limits_ties_thresholds_and_deduplication() {
        let groups: Vec<AppGroup> = (0..64)
            .map(|i| {
                serde_json::from_value(serde_json::json!({
                    "key": i.to_string(), "name": "test", "category": "application",
                    "cpu_30s": 64 - i, "cpu_instant": 1,
                    "mem_bytes": if i == 0 || (15..32).contains(&i) { 100 } else { 0 },
                    "wakeups_per_sec": if (32..40).contains(&i) { 10.0 } else { 9.9 },
                    "disk_read_bps": if (55..58).contains(&i) { 65535 } else { 65534 },
                    "disk_write_bps": 1, "has_rss": true, "has_ps_fallback": false,
                    "process_count": 1, "primary_attribution": "exe", "can_terminate": true,
                    "listening_ports": [], "processes": []
                }))
                .unwrap()
            })
            .collect();
        let selected = select_top_groups_for_persistence(&groups);
        let expected = (0..29).chain(32..38).chain(55..58).map(|i| i.to_string());
        assert!(selected.iter().map(|g| g.key.as_str()).eq(expected));
        let mut acc = MinuteAccumulator::new();
        acc.push(&host(), &selected, 0.0);
        assert_eq!(acc.flush().unwrap().1.len(), selected.len());
    }

    #[test]
    fn weighted_partial_minutes_match_hot_hour_and_pruned_ledger() -> anyhow::Result<()> {
        let mut db = TelemetryDb::open_rw(Path::new(":memory:"))?;
        let mut acc = MinuteAccumulator::new();
        let mut h = host();
        for (offset, dt, w, idle) in [
            (7, 0.0, Some(10.0), None),
            (9, 2.0, Some(200.0), Some(299)),
            (14, 5.0, Some(20.0), Some(300)),
            (19, 5.0, None, Some(305)),
            (21, 2.0, Some(100.0), None),
            (56, 35.0, Some(40.0), None), // gap: power observation but no billed interval
            (62, 6.0, Some(50.0), Some(300)), // 4 s in first minute, 2 in second
        ] {
            h.ts = HOUR + offset;
            h.power_watts = w;
            h.cpu_power_watts = w.map(|w| w * 0.4);
            h.gpu_power_watts = w.map(|w| w * 0.6);
            h.idle_secs = idle;
            h.physical_disk_available = Some(offset != 19);
            db.write_hot_with_interval(&h, &[], dt)?;
            if let Some((m, apps)) = acc.push(&h, &[], dt) {
                assert_eq!(m.ts, HOUR);
                assert_eq!(m.sample_count, 6);
                assert_eq!(m.energy.active_secs, 18.0);
                assert_eq!(m.energy.measured_secs, 13.0);
                assert_eq!(m.energy.idle_secs, 14.0);
                assert_eq!(m.energy.busy_secs, 2.0);
                assert_eq!(m.disk_secs, 13.0);
                assert_eq!(m.energy.peak_ts, Some(HOUR + 9));
                near(m.power_watts.unwrap(), 900.0 / 13.0);
                near(m.energy.energy_wh, 900.0 / 3600.0);
                let hot = db.query_energy_ledger(1, h.ts)?;
                near(hot.all_time_wh, 1000.0 / 3600.0);
                db.write_minute(&m, &apps)?;
                let mixed = db.query_energy_ledger(1, h.ts)?;
                near(mixed.all_time_wh, hot.all_time_wh);
                assert_eq!(mixed.all_time_measured_secs, hot.all_time_measured_secs);
                let window = db.query_window_totals(HOUR + 58, HOUR + 61)?;
                near(window.energy_wh, 150.0 / 3600.0);
                assert_eq!(window.peak_power_watts, None);
            }
        }
        let (last, apps) = acc.flush().unwrap();
        assert_eq!(last.energy.measured_secs, 2.0);
        near(last.energy.energy_wh, 100.0 / 3600.0);
        db.write_minute(&last, &apps)?;
        let verify = |db: &TelemetryDb| -> anyhow::Result<()> {
            let ledger = db.query_energy_ledger(1, h.ts)?;
            let d = &ledger.daily[0];
            assert_eq!(d.active_secs, 20);
            assert_eq!(d.measured_secs, 15);
            assert_eq!(d.idle_secs, 16);
            assert_eq!(d.busy_secs, 2);
            assert_eq!(d.power_peak_w, Some(200.0));
            assert_eq!(d.peak_ts, Some(HOUR + 9));
            near(d.power_avg_w.unwrap(), 1000.0 / 15.0);
            near(d.energy_wh, 1000.0 / 3600.0);
            near(d.cpu_wh.unwrap(), 400.0 / 3600.0);
            near(d.gpu_wh.unwrap(), 600.0 / 3600.0);
            near(d.active_wh.unwrap(), 400.0 / 3600.0);
            near(d.idle_wh.unwrap(), 400.0 / 3600.0);
            let w = db.query_window_totals(HOUR, HOUR + 7200)?;
            near(w.energy_wh, d.energy_wh);
            assert_eq!(w.peak_power_watts, d.power_peak_w);
            assert_eq!(w.disk_read_bytes, 1500);
            assert_eq!(w.net_in_bytes, 600);
            // Both observed minutes fit; a pruned hour need not be padded to 3600 s.
            let compact = db.query_window_totals(HOUR, HOUR + 120)?;
            near(compact.energy_wh, d.energy_wh);
            let gap = db.query_window_totals(HOUR + 120, HOUR + 240)?;
            assert_eq!(gap.energy_wh, 0.0);
            assert_eq!(gap.peak_power_watts, None);
            Ok(())
        };
        verify(&db)?;
        db.rollup_hour(HOUR)?;
        db.rollup_hour(HOUR)?;
        verify(&db)?;
        db.prune(HOUR + 7 * 86_400)?;
        verify(&db)
    }

    #[test]
    fn restarting_in_an_open_minute_keeps_both_partial_flushes() -> anyhow::Result<()> {
        let mut db = TelemetryDb::open_rw(Path::new(":memory:"))?;
        let mut h = host();
        for (offset, w) in [(1, 200.0), (20, 20.0)] {
            let mut acc = MinuteAccumulator::new();
            h.power_watts = Some(w);
            for (s, dt) in [(offset, 0.0), (offset + 5, 5.0)] {
                h.ts = HOUR + s;
                db.write_hot_with_interval(&h, &[], dt)?;
                acc.push(&h, &[], dt);
            }
            let (m, apps) = acc.flush().unwrap();
            db.write_minute(&m, &apps)?;
        }
        let ledger = db.query_energy_ledger(1, h.ts)?;
        near(ledger.all_time_wh, 1100.0 / 3600.0);
        assert_eq!(ledger.all_time_measured_secs, 10);
        // Another restart, this time interrupted before its in-memory flush.
        h.ts = HOUR + 40;
        h.power_watts = Some(30.0);
        db.write_hot_with_interval(&h, &[], 0.0)?;
        h.ts += 5;
        db.write_hot_with_interval(&h, &[], 5.0)?;
        db.prune(HOUR + 7 * 86_400)?;
        let ledger = db.query_energy_ledger(1, h.ts)?;
        near(ledger.all_time_wh, 1250.0 / 3600.0);
        assert_eq!(ledger.all_time_measured_secs, 15);
        assert_eq!(ledger.peak_ts, Some(HOUR + 1));
        Ok(())
    }
}
