use crate::models::{AppGroup, HostTelemetry, IncidentRecord};
use serde_json::json;
use std::collections::VecDeque;

const SWAP_SURGE_WINDOW_SECS: i64 = 300;
const SWAP_SURGE_THRESHOLD_BYTES: u64 = 512 * 1_048_576;

/// Hysteresis-guarded anomaly detector that turns raw telemetry streams into
/// concise, high-signal Incident Records (no single-tick spam).
pub struct IncidentDetector {
    cpu_active: Option<ActiveEvent>,
    mem_active: Option<ActiveEvent>,
    disk_active: Option<ActiveEvent>,
    thermal_active: Option<ActiveEvent>,
    wakeup_active: Option<ActiveEvent>,
    swap_window: VecDeque<(i64, u64)>,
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
            swap_window: VecDeque::new(),
        }
    }

    /// Evaluates the current tick and returns any newly completed (or notable) incidents.
    pub fn observe(&mut self, host: &HostTelemetry, groups: &[AppGroup]) -> Vec<IncidentRecord> {
        let mut emitted = Vec::new();
        let ts = host.ts;

        // 1. Sustained CPU spike: host CPU >= 70% OR single app >= 200% for >= 3 consecutive ticks (~10–15s)
        let host_cpu = finite_or_zero(host.cpu_total);
        let top_cpu = groups
            .iter()
            .filter(|g| g.cpu_instant.is_finite())
            .max_by(|a, b| a.cpu_instant.total_cmp(&b.cpu_instant));
        let top_cpu_val = top_cpu.map(|g| g.cpu_instant).unwrap_or(0.0);
        let cpu_hot = host_cpu >= 70.0 || top_cpu_val >= 200.0;
        if cpu_hot {
            let sev = if host_cpu >= 88.0 || top_cpu_val >= 400.0 {
                "critical"
            } else {
                "warning"
            };
            let peak_metric = if host_cpu >= 70.0 { host_cpu } else { top_cpu_val };
            let mut top3: Vec<(String, f64)> = groups
                .iter()
                .filter(|g| g.cpu_instant.is_finite())
                .map(|g| (g.name.clone(), g.cpu_instant))
                .collect();
            top3.sort_by(|a, b| b.1.total_cmp(&a.1));
            top3.truncate(3);

            update_active(
                &mut self.cpu_active,
                ts,
                peak_metric,
                sev,
                top_cpu.map(|g| g.key.clone()),
                top_cpu.map(|g| g.name.clone()),
                top3,
            );
        } else if let Some(ev) = self.cpu_active.take()
            && let Some(rec) = finalize_cpu_incident(ev)
        {
            emitted.push(rec);
        }

        // 2. Memory Pressure (>= Warning) or Swap Surge (+512 MiB within a rolling 5m window)
        let top_mem = groups.iter().max_by_key(|g| g.mem_bytes);
        let mem_hot = host.mem_pressure >= 2;
        if mem_hot {
            let sev = if host.mem_pressure >= 4 { "critical" } else { "warning" };
            let used_pct = if host.mem_physical > 0 {
                (host.mem_used as f64 / host.mem_physical as f64 * 100.0).clamp(0.0, 100.0)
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
            && let Some(rec) = finalize_mem_incident(ev)
        {
            emitted.push(rec);
        }

        // Rolling 5-minute swap surge detection (resilient to boundary crossings and backward clock jumps)
        if let Some(&(last_ts, _)) = self.swap_window.back()
            && ts < last_ts
        {
            self.swap_window.clear();
        }
        while let Some(&(old_ts, _)) = self.swap_window.front() {
            if ts.saturating_sub(old_ts) > SWAP_SURGE_WINDOW_SECS {
                self.swap_window.pop_front();
            } else {
                break;
            }
        }
        if let Some(&(base_ts, min_swap)) = self
            .swap_window
            .iter()
            .min_by_key(|(_, bytes)| *bytes)
        {
            let delta_bytes = host.swap_used.saturating_sub(min_swap);
            if delta_bytes >= SWAP_SURGE_THRESHOLD_BYTES {
                let delta_mb = delta_bytes as f64 / 1_048_576.0;
                let total_gb = host.swap_used as f64 / 1_073_741_824.0;
                let elapsed_secs = (ts - base_ts).max(1);
                emitted.push(IncidentRecord {
                    id: 0,
                    start_ts: base_ts,
                    end_ts: ts.max(base_ts),
                    kind: "swap_surge".into(),
                    severity: if total_gb >= 4.0 {
                        "critical".into()
                    } else {
                        "warning".into()
                    },
                    title: format!("Swap Grew to {:.1} GiB", total_gb),
                    summary: format!(
                        "+{:.0} MiB in {} · Top app: {}",
                        delta_mb,
                        fmt_short_window(elapsed_secs),
                        top_mem.map(|g| g.name.as_str()).unwrap_or("Unknown")
                    ),
                    peak_value: total_gb,
                    primary_app_key: top_mem.map(|g| g.key.clone()),
                    primary_app_name: top_mem.map(|g| g.name.clone()),
                    details_json: json!({
                        "delta_mb": delta_mb,
                        "swap_gb": total_gb,
                        "elapsed_secs": elapsed_secs
                    })
                    .to_string(),
                });
                self.swap_window.clear();
            }
        }
        self.swap_window.push_back((ts, host.swap_used));

        // 3. Disk I/O storm (>= 250 MB/s sustained)
        let disk_mbps = (finite_or_zero(host.disk_read_bps) + finite_or_zero(host.disk_write_bps)) / 1_048_576.0;
        let top_disk = groups
            .iter()
            .filter(|g| g.disk_read_bps.is_finite() && g.disk_write_bps.is_finite())
            .max_by(|a, b| {
                (a.disk_read_bps + a.disk_write_bps).total_cmp(&(b.disk_read_bps + b.disk_write_bps))
            });
        if disk_mbps >= 250.0 {
            let contributors = top_disk
                .map(|g| {
                    vec![(
                        g.name.clone(),
                        (g.disk_read_bps + g.disk_write_bps) / 1_048_576.0,
                    )]
                })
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
            && let Some(rec) = finalize_disk_incident(ev)
        {
            emitted.push(rec);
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
            && let Some(rec) = finalize_thermal_incident(ev)
        {
            emitted.push(rec);
        }

        // 5. Idle Wakeups storm (a single app >= 1200 wakeups/s sustained)
        let top_wk = groups
            .iter()
            .filter(|g| g.wakeups_per_sec.is_finite())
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
            && let Some(rec) = finalize_wakeup_incident(ev)
        {
            emitted.push(rec);
        }

        emitted
    }

    /// Flushes any sustained in-flight incidents on daemon shutdown so anomalies are not lost.
    pub fn flush_active(&mut self) -> Vec<IncidentRecord> {
        let mut emitted = Vec::new();
        if let Some(ev) = self.cpu_active.take()
            && let Some(rec) = finalize_cpu_incident(ev)
        {
            emitted.push(rec);
        }
        if let Some(ev) = self.mem_active.take()
            && let Some(rec) = finalize_mem_incident(ev)
        {
            emitted.push(rec);
        }
        if let Some(ev) = self.disk_active.take()
            && let Some(rec) = finalize_disk_incident(ev)
        {
            emitted.push(rec);
        }
        if let Some(ev) = self.thermal_active.take()
            && let Some(rec) = finalize_thermal_incident(ev)
        {
            emitted.push(rec);
        }
        if let Some(ev) = self.wakeup_active.take()
            && let Some(rec) = finalize_wakeup_incident(ev)
        {
            emitted.push(rec);
        }
        emitted
    }
}

fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

fn fmt_short_window(secs: i64) -> String {
    if secs >= 60 {
        format!("{}m", (secs + 30) / 60)
    } else {
        format!("{secs}s")
    }
}

fn finalize_cpu_incident(ev: ActiveEvent) -> Option<IncidentRecord> {
    let end_ts = ev.last_ts.max(ev.start_ts);
    if !(ev.ticks >= 3 || (end_ts - ev.start_ts) >= 10) {
        return None;
    }
    let dur = (end_ts - ev.start_ts).max(5);
    let top_desc = ev
        .top_contributors
        .iter()
        .take(2)
        .map(|(n, v)| format!("{n} {v:.0}%"))
        .collect::<Vec<_>>()
        .join(", ");
    Some(IncidentRecord {
        id: 0,
        start_ts: ev.start_ts,
        end_ts,
        kind: "cpu_spike".into(),
        severity: ev.severity,
        title: format!("CPU Spike {:.0}%", ev.peak_value),
        summary: format!("Sustained {}s · {}", dur, top_desc),
        peak_value: ev.peak_value,
        primary_app_key: ev.primary_key,
        primary_app_name: ev.primary_name,
        details_json: json!({ "top": ev.top_contributors }).to_string(),
    })
}

fn finalize_mem_incident(ev: ActiveEvent) -> Option<IncidentRecord> {
    if ev.ticks < 2 {
        return None;
    }
    let end_ts = ev.last_ts.max(ev.start_ts);
    let top_desc = ev
        .top_contributors
        .iter()
        .take(2)
        .map(|(n, v)| format!("{n} {v:.1}G"))
        .collect::<Vec<_>>()
        .join(", ");
    Some(IncidentRecord {
        id: 0,
        start_ts: ev.start_ts,
        end_ts,
        kind: "memory_pressure".into(),
        severity: ev.severity,
        title: format!("Memory Pressure ({:.0}% used)", ev.peak_value),
        summary: format!("Top consumers: {}", top_desc),
        peak_value: ev.peak_value,
        primary_app_key: ev.primary_key,
        primary_app_name: ev.primary_name,
        details_json: json!({ "top_gb": ev.top_contributors }).to_string(),
    })
}

fn finalize_disk_incident(ev: ActiveEvent) -> Option<IncidentRecord> {
    if ev.ticks < 2 {
        return None;
    }
    let end_ts = ev.last_ts.max(ev.start_ts);
    Some(IncidentRecord {
        id: 0,
        start_ts: ev.start_ts,
        end_ts,
        kind: "disk_storm".into(),
        severity: ev.severity,
        title: format!("Heavy Disk I/O {:.0} MB/s", ev.peak_value),
        summary: format!(
            "Sustained {}s · Primary: {}",
            (end_ts - ev.start_ts).max(5),
            ev.primary_name.as_deref().unwrap_or("System I/O")
        ),
        peak_value: ev.peak_value,
        primary_app_key: ev.primary_key,
        primary_app_name: ev.primary_name,
        details_json: json!({ "top_mbps": ev.top_contributors }).to_string(),
    })
}

fn finalize_thermal_incident(ev: ActiveEvent) -> Option<IncidentRecord> {
    if ev.ticks < 2 {
        return None;
    }
    let end_ts = ev.last_ts.max(ev.start_ts);
    Some(IncidentRecord {
        id: 0,
        start_ts: ev.start_ts,
        end_ts,
        kind: "thermal_throttle".into(),
        severity: ev.severity,
        title: "Thermal Throttling".into(),
        summary: format!(
            "Sustained {}s · Primary: {}",
            (end_ts - ev.start_ts).max(5),
            ev.primary_name.as_deref().unwrap_or("Heavy load")
        ),
        peak_value: ev.peak_value,
        primary_app_key: ev.primary_key,
        primary_app_name: ev.primary_name,
        details_json: "{}".into(),
    })
}

fn finalize_wakeup_incident(ev: ActiveEvent) -> Option<IncidentRecord> {
    if ev.ticks < 4 {
        return None;
    }
    let end_ts = ev.last_ts.max(ev.start_ts);
    Some(IncidentRecord {
        id: 0,
        start_ts: ev.start_ts,
        end_ts,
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
    })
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
    let safe_val = finite_or_zero(value);
    if let Some(ev) = slot.as_mut() {
        ev.last_ts = ts.max(ev.start_ts);
        ev.ticks += 1;
        if safe_val > ev.peak_value {
            ev.peak_value = safe_val;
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
            peak_value: safe_val,
            severity: severity.into(),
            primary_key,
            primary_name,
            top_contributors: contributors,
            ticks: 1,
        });
    }
}
