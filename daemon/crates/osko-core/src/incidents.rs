use crate::models::{AppGroup, HostTelemetry, IncidentRecord};
use serde_json::json;

/// Hysteresis-guarded anomaly detector that turns raw telemetry streams into
/// concise, high-signal Incident Records (no single-tick spam).
pub struct IncidentDetector {
    cpu_active: Option<ActiveEvent>,
    mem_active: Option<ActiveEvent>,
    disk_active: Option<ActiveEvent>,
    thermal_active: Option<ActiveEvent>,
    wakeup_active: Option<ActiveEvent>,
    last_swap_bytes: u64,
    last_swap_ts: i64,
}

struct ActiveEvent {
    start_ts: i64,
    last_ts: i64,
    peak_value: f64,
    severity: String,
    primary_key: Option<String>,
    primary_name: Option<String>,
    top_contributors: Vec<(String, f64)>,
    ticks: u32,
}

impl Default for IncidentDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl IncidentDetector {
    pub fn new() -> Self {
        Self {
            cpu_active: None,
            mem_active: None,
            disk_active: None,
            thermal_active: None,
            wakeup_active: None,
            last_swap_bytes: 0,
            last_swap_ts: 0,
        }
    }

    /// Evaluates the current tick and returns any newly completed (or notable) incidents.
    pub fn observe(&mut self, host: &HostTelemetry, groups: &[AppGroup]) -> Vec<IncidentRecord> {
        let mut emitted = Vec::new();
        let ts = host.ts;

        // 1. Sustained CPU spike: host CPU >= 70% OR single app >= 200% for >= 3 consecutive ticks (~10–15s)
        let top_cpu = groups
            .iter()
            .max_by(|a, b| a.cpu_instant.total_cmp(&b.cpu_instant));
        let cpu_hot = host.cpu_total >= 70.0
            || top_cpu.map(|g| g.cpu_instant >= 200.0).unwrap_or(false);
        if cpu_hot {
            let sev = if host.cpu_total >= 88.0 { "critical" } else { "warning" };
            let mut top3: Vec<(String, f64)> = groups
                .iter()
                .map(|g| (g.name.clone(), g.cpu_instant))
                .collect();
            top3.sort_by(|a, b| b.1.total_cmp(&a.1));
            top3.truncate(3);

            update_active(
                &mut self.cpu_active,
                ts,
                host.cpu_total,
                sev,
                top_cpu.map(|g| g.key.clone()),
                top_cpu.map(|g| g.name.clone()),
                top3,
            );
        } else if let Some(ev) = self.cpu_active.take()
            && (ev.ticks >= 3 || (ev.last_ts - ev.start_ts) >= 10)
        {
            let dur = (ev.last_ts - ev.start_ts).max(5);
            let top_desc = ev
                .top_contributors
                .iter()
                .take(2)
                .map(|(n, v)| format!("{n} {v:.0}%"))
                .collect::<Vec<_>>()
                .join(", ");
            emitted.push(IncidentRecord {
                id: 0,
                start_ts: ev.start_ts,
                end_ts: ev.last_ts,
                kind: "cpu_spike".into(),
                severity: ev.severity,
                title: format!("CPU Spike {:.0}%", ev.peak_value),
                summary: format!("Sustained {}s · {}", dur, top_desc),
                peak_value: ev.peak_value,
                primary_app_key: ev.primary_key,
                primary_app_name: ev.primary_name,
                details_json: json!({ "top": ev.top_contributors }).to_string(),
            });
        }

        // 2. Memory Pressure (>= Warning) or Swap Surge (+512 MiB in <= 5 min)
        let top_mem = groups.iter().max_by_key(|g| g.mem_bytes);
        let mem_hot = host.mem_pressure >= 2;
        if mem_hot {
            let sev = if host.mem_pressure >= 4 { "critical" } else { "warning" };
            let used_pct = if host.mem_physical > 0 {
                host.mem_used as f64 / host.mem_physical as f64 * 100.0
            } else {
                0.0
            };
            let mut top3: Vec<(String, f64)> = groups
                .iter()
                .map(|g| (g.name.clone(), g.mem_bytes as f64 / 1_073_741_824.0))
                .collect();
            top3.sort_by(|a, b| b.1.total_cmp(&a.1));
            top3.truncate(3);

            update_active(
                &mut self.mem_active,
                ts,
                used_pct,
                sev,
                top_mem.map(|g| g.key.clone()),
                top_mem.map(|g| g.name.clone()),
                top3,
            );
        } else if let Some(ev) = self.mem_active.take()
            && ev.ticks >= 2
        {
            let top_desc = ev
                .top_contributors
                .iter()
                .take(2)
                .map(|(n, v)| format!("{n} {v:.1}G"))
                .collect::<Vec<_>>()
                .join(", ");
            emitted.push(IncidentRecord {
                id: 0,
                start_ts: ev.start_ts,
                end_ts: ev.last_ts,
                kind: "memory_pressure".into(),
                severity: ev.severity,
                title: format!("Memory Pressure ({:.0}% used)", ev.peak_value),
                summary: format!("Top consumers: {}", top_desc),
                peak_value: ev.peak_value,
                primary_app_key: ev.primary_key,
                primary_app_name: ev.primary_name,
                details_json: json!({ "top_gb": ev.top_contributors }).to_string(),
            });
        }

        // Swap surge detection
        if self.last_swap_ts == 0 {
            self.last_swap_ts = ts;
            self.last_swap_bytes = host.swap_used;
        } else if ts - self.last_swap_ts <= 300 && host.swap_used >= self.last_swap_bytes + 512 * 1_048_576 {
            let delta_mb = (host.swap_used - self.last_swap_bytes) as f64 / 1_048_576.0;
            let total_gb = host.swap_used as f64 / 1_073_741_824.0;
            emitted.push(IncidentRecord {
                id: 0,
                start_ts: self.last_swap_ts,
                end_ts: ts,
                kind: "swap_surge".into(),
                severity: if total_gb >= 4.0 { "critical".into() } else { "warning".into() },
                title: format!("Swap Grew to {:.1} GiB", total_gb),
                summary: format!(
                    "+{:.0} MiB in 5m · Top app: {}",
                    delta_mb,
                    top_mem.map(|g| g.name.as_str()).unwrap_or("Unknown")
                ),
                peak_value: total_gb,
                primary_app_key: top_mem.map(|g| g.key.clone()),
                primary_app_name: top_mem.map(|g| g.name.clone()),
                details_json: json!({ "delta_mb": delta_mb, "swap_gb": total_gb }).to_string(),
            });
            self.last_swap_ts = ts;
            self.last_swap_bytes = host.swap_used;
        } else if ts - self.last_swap_ts > 300 || host.swap_used < self.last_swap_bytes {
            self.last_swap_ts = ts;
            self.last_swap_bytes = host.swap_used;
        }

        // 3. Disk I/O storm (>= 250 MB/s sustained)
        let disk_mbps = (host.disk_read_bps + host.disk_write_bps) / 1_048_576.0;
        let top_disk = groups
            .iter()
            .max_by(|a, b| (a.disk_read_bps + a.disk_write_bps).total_cmp(&(b.disk_read_bps + b.disk_write_bps)));
        if disk_mbps >= 250.0 {
            let contributors = top_disk
                .map(|g| vec![(g.name.clone(), (g.disk_read_bps + g.disk_write_bps) / 1_048_576.0)])
                .unwrap_or_default();
            update_active(
                &mut self.disk_active,
                ts,
                disk_mbps,
                if disk_mbps >= 800.0 { "critical" } else { "warning" },
                top_disk.map(|g| g.key.clone()),
                top_disk.map(|g| g.name.clone()),
                contributors,
            );
        } else if let Some(ev) = self.disk_active.take()
            && ev.ticks >= 2
        {
            emitted.push(IncidentRecord {
                id: 0,
                start_ts: ev.start_ts,
                end_ts: ev.last_ts,
                kind: "disk_storm".into(),
                severity: ev.severity,
                title: format!("Heavy Disk I/O {:.0} MB/s", ev.peak_value),
                summary: format!(
                    "Sustained {}s · Primary: {}",
                    (ev.last_ts - ev.start_ts).max(5),
                    ev.primary_name.as_deref().unwrap_or("System I/O")
                ),
                peak_value: ev.peak_value,
                primary_app_key: ev.primary_key,
                primary_app_name: ev.primary_name,
                details_json: json!({ "top_mbps": ev.top_contributors }).to_string(),
            });
        }

        // 4. Thermal throttle (serious or critical)
        if host.thermal_level >= 2 {
            update_active(
                &mut self.thermal_active,
                ts,
                host.thermal_level as f64,
                if host.thermal_level >= 3 { "critical" } else { "warning" },
                top_cpu.map(|g| g.key.clone()),
                top_cpu.map(|g| g.name.clone()),
                vec![],
            );
        } else if let Some(ev) = self.thermal_active.take()
            && ev.ticks >= 2
        {
            emitted.push(IncidentRecord {
                id: 0,
                start_ts: ev.start_ts,
                end_ts: ev.last_ts,
                kind: "thermal_throttle".into(),
                severity: ev.severity,
                title: "Thermal Throttling".into(),
                summary: format!(
                    "Sustained {}s · Primary: {}",
                    (ev.last_ts - ev.start_ts).max(5),
                    ev.primary_name.as_deref().unwrap_or("Heavy load")
                ),
                peak_value: ev.peak_value,
                primary_app_key: ev.primary_key,
                primary_app_name: ev.primary_name,
                details_json: "{}".into(),
            });
        }

        // 5. Idle Wakeups storm (a single app >= 1200 wakeups/s sustained)
        let top_wk = groups
            .iter()
            .max_by(|a, b| a.wakeups_per_sec.total_cmp(&b.wakeups_per_sec));
        if let Some(wk) = top_wk.filter(|g| g.wakeups_per_sec >= 1200.0) {
            update_active(
                &mut self.wakeup_active,
                ts,
                wk.wakeups_per_sec,
                if wk.wakeups_per_sec >= 3000.0 { "critical" } else { "warning" },
                Some(wk.key.clone()),
                Some(wk.name.clone()),
                vec![(wk.name.clone(), wk.wakeups_per_sec)],
            );
        } else if let Some(ev) = self.wakeup_active.take()
            && ev.ticks >= 4
        {
            emitted.push(IncidentRecord {
                id: 0,
                start_ts: ev.start_ts,
                end_ts: ev.last_ts,
                kind: "wakeup_storm".into(),
                severity: ev.severity,
                title: format!("High Wakeups {:.0}/s", ev.peak_value),
                summary: format!(
                    "{} frequently waking CPU",
                    ev.primary_name.as_deref().unwrap_or("Unknown app")
                ),
                peak_value: ev.peak_value,
                primary_app_key: ev.primary_key,
                primary_app_name: ev.primary_name,
                details_json: json!({ "wakeups": ev.top_contributors }).to_string(),
            });
        }

        emitted
    }
}

fn update_active(
    slot: &mut Option<ActiveEvent>,
    ts: i64,
    value: f64,
    severity: &str,
    primary_key: Option<String>,
    primary_name: Option<String>,
    contributors: Vec<(String, f64)>,
) {
    if let Some(ev) = slot.as_mut() {
        ev.last_ts = ts;
        ev.ticks += 1;
        if value > ev.peak_value {
            ev.peak_value = value;
            ev.primary_key = primary_key;
            ev.primary_name = primary_name;
            ev.top_contributors = contributors;
        }
        if severity == "critical" {
            ev.severity = "critical".into();
        }
    } else {
        *slot = Some(ActiveEvent {
            start_ts: ts,
            last_ts: ts,
            peak_value: value,
            severity: severity.into(),
            primary_key,
            primary_name,
            top_contributors: contributors,
            ticks: 1,
        });
    }
}
