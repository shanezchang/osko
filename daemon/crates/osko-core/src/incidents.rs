use crate::models::{AppGroup, HostTelemetry, IncidentRecord};
use serde_json::json;
use std::collections::VecDeque;

const SWAP_SURGE_WINDOW_SECS: i64 = 300;
const SWAP_SURGE_THRESHOLD_BYTES: u64 = 512 * 1_048_576;
// Active and background sampling run every 2s and 5s. Two ticks separated
// by suspend/resume or a clock jump are not a sustained incident.
const MAX_TICK_GAP_SECS: i64 = 15;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CpuScope {
    Host,
    App,
}

/// Hysteresis-guarded anomaly detector that turns raw telemetry streams into
/// concise, high-signal Incident Records (no single-tick spam).
pub struct IncidentDetector {
    last_ts: Option<i64>,
    cpu_scope: CpuScope,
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
            last_ts: None,
            cpu_scope: CpuScope::Host,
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

        if let Some(last) = self.last_ts.replace(ts) {
            if ts == last {
                return emitted;
            }
            if ts < last || ts.saturating_sub(last) > MAX_TICK_GAP_SECS {
                emitted = self.flush_active();
            }
        }

        // 1. A host percentage and an app's 100%-per-core percentage are not
        // comparable. Prefer the host event while both are hot; never pool
        // ticks, severity or peaks across scopes or across different apps.
        let cpu_groups = groups
            .iter()
            .filter(|g| g.cpu_instant.is_finite() && g.cpu_instant > 0.0);
        let top_cpu = cpu_groups
            .clone()
            .max_by(|a, b| a.cpu_instant.total_cmp(&b.cpu_instant));
        let hot = if (70.0..=100.0).contains(&host.cpu_total) {
            Some((CpuScope::Host, host.cpu_total, 88.0))
        } else {
            top_cpu
                .filter(|g| g.cpu_instant >= 200.0)
                .map(|g| (CpuScope::App, g.cpu_instant, 400.0))
        };
        let same_scope = hot.is_some_and(|(scope, _, _)| scope == self.cpu_scope);
        let active_key = self.cpu_active.as_ref().and_then(|e| e.primary_key.as_ref());
        let same_app = self.cpu_scope == CpuScope::Host || active_key == top_cpu.map(|g| &g.key);
        if (!same_scope || !same_app)
            && let Some(ev) = self.cpu_active.take()
            && let Some(rec) = finalize_cpu_incident(ev, self.cpu_scope)
        {
            emitted.push(rec);
        }
        if let Some((scope, value, critical)) = hot {
            self.cpu_scope = scope;
            let mut top3: Vec<(String, f64)> = cpu_groups
                .map(|g| (g.name.clone(), g.cpu_instant))
                .collect();
            top3.sort_by(|a, b| b.1.total_cmp(&a.1));
            top3.truncate(3);

            update_active(
                &mut self.cpu_active,
                ts,
                value,
                if value >= critical { "critical" } else { "warning" },
                top_cpu.map(|g| g.key.clone()),
                top_cpu.map(|g| g.name.clone()),
                top3,
            );
        }

        // 2. Memory Pressure (>= Warning) or Swap Surge (+512 MiB within a rolling 5m window)
        // Working-set size is useful context, not evidence that an app caused
        // memory pressure or that its pages were written to the pagefile.
        if host.mem_pressure >= 2 && host.mem_physical > 0 && host.mem_used <= host.mem_physical {
            let sev = if host.mem_pressure >= 4 { "critical" } else { "warning" };
            let used_pct = host.mem_used as f64 / host.mem_physical as f64 * 100.0;
            let mut top3: Vec<(String, f64)> = groups
                .iter()
                .filter(|g| g.mem_bytes > 0)
                .map(|g| (g.name.clone(), g.mem_bytes as f64 / 1_073_741_824.0))
                .collect();
            top3.sort_by(|a, b| b.1.total_cmp(&a.1));
            top3.truncate(3);

            update_active(&mut self.mem_active, ts, used_pct, sev, None, None, top3);
        } else if let Some(ev) = self.mem_active.take()
            && let Some(rec) = finalize_mem_incident(ev)
        {
            emitted.push(rec);
        }

        if let Some(rec) = self.observe_swap(host) {
            emitted.push(rec);
        }

        // 3. Only measured physical throughput can start or sustain a disk
        // storm. Per-process logical transfers cannot identify the source.
        let disk_mbps = (host.disk_read_bps + host.disk_write_bps) / 1_048_576.0;
        if host.physical_disk_available == Some(true)
            && host.disk_read_bps >= 0.0
            && host.disk_write_bps >= 0.0
            && disk_mbps.is_finite()
            && disk_mbps >= 250.0
        {
            update_active(
                &mut self.disk_active,
                ts,
                disk_mbps,
                if disk_mbps >= 800.0 { "critical" } else { "warning" },
                None,
                None,
                vec![],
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
                None,
                None,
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

    fn observe_swap(&mut self, host: &HostTelemetry) -> Option<IncidentRecord> {
        // A failed read must not become a zero baseline and trigger a surge
        // on recovery. An absent or disabled pagefile has no usable baseline.
        if host.pagefile_available != Some(true)
            || host.swap_total == 0
            || host.swap_used > host.swap_total
        {
            self.swap_window.clear();
            return None;
        }
        let ts = host.ts;
        if self.swap_window.back().is_some_and(|&(last, _)| ts < last) {
            self.swap_window.clear();
        }
        while self
            .swap_window
            .front()
            .is_some_and(|&(old, _)| ts.saturating_sub(old) > SWAP_SURGE_WINDOW_SECS)
        {
            self.swap_window.pop_front();
        }
        self.swap_window.push_back((ts, host.swap_used));
        let &(base_ts, min_swap) = self.swap_window.iter().min_by_key(|(_, bytes)| *bytes)?;
        let delta_bytes = host.swap_used.saturating_sub(min_swap);
        if delta_bytes < SWAP_SURGE_THRESHOLD_BYTES {
            return None;
        }
        self.swap_window.clear();
        self.swap_window.push_back((ts, host.swap_used));
        let delta_mb = delta_bytes as f64 / 1_048_576.0;
        let total_gb = host.swap_used as f64 / 1_073_741_824.0;
        let elapsed_secs = ts.saturating_sub(base_ts).max(1);
        Some(IncidentRecord {
            id: 0,
            start_ts: base_ts,
            end_ts: ts,
            kind: "swap_surge".into(),
            severity: if total_gb >= 4.0 { "critical" } else { "warning" }.into(),
            title: format!("Swap Grew to {total_gb:.1} GiB"),
            summary: format!("+{delta_mb:.0} MiB in {}", fmt_short_window(elapsed_secs)),
            peak_value: total_gb,
            primary_app_key: None,
            primary_app_name: None,
            details_json: json!({
                "scope": "host",
                "delta_mb": delta_mb,
                "swap_gb": total_gb,
                "elapsed_secs": elapsed_secs,
                "commit_bytes": host.commit_bytes,
                "commit_limit_bytes": host.commit_limit_bytes,
                "pages_in_per_sec": host.pages_in_per_sec
            }).to_string(),
        })
    }

    /// Flushes any sustained in-flight incidents on daemon shutdown so anomalies are not lost.
    pub fn flush_active(&mut self) -> Vec<IncidentRecord> {
        let mut emitted = Vec::new();
        if let Some(ev) = self.cpu_active.take()
            && let Some(rec) = finalize_cpu_incident(ev, self.cpu_scope)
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

fn finalize_cpu_incident(ev: ActiveEvent, scope: CpuScope) -> Option<IncidentRecord> {
    if ev.ticks < 3 {
        return None;
    }
    let end_ts = ev.last_ts.max(ev.start_ts);
    let dur = end_ts.saturating_sub(ev.start_ts);
    let (scope, title) = match scope {
        CpuScope::Host => ("host", format!("Host CPU Spike {:.0}%", ev.peak_value)),
        CpuScope::App => ("app", format!("App CPU Spike {:.0}% (100% = one core)", ev.peak_value)),
    };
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
        title,
        summary: if top_desc.is_empty() {
            format!("Sustained {dur}s")
        } else {
            format!("Sustained {dur}s · {top_desc} (100% = one core)")
        },
        peak_value: ev.peak_value,
        primary_app_key: ev.primary_key,
        primary_app_name: ev.primary_name,
        details_json: json!({ "scope": scope, "top": ev.top_contributors }).to_string(),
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
        title: format!("Memory Pressure ({:.0}% RAM used)", ev.peak_value),
        summary: if top_desc.is_empty() {
            "System memory pressure".into()
        } else {
            format!("Memory at peak (context only): {top_desc}")
        },
        peak_value: ev.peak_value,
        primary_app_key: None,
        primary_app_name: None,
        details_json: json!({ "scope": "host", "top_gb": ev.top_contributors }).to_string(),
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
        title: format!("Heavy Physical Disk I/O {:.0} MiB/s", ev.peak_value),
        summary: format!("Sustained {}s", end_ts.saturating_sub(ev.start_ts)),
        peak_value: ev.peak_value,
        primary_app_key: None,
        primary_app_name: None,
        details_json: json!({ "scope": "host", "metric": "physical_disk" }).to_string(),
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
        title: "Thermal pressure".into(),
        summary: format!("Elevated thermal level for {}s", end_ts.saturating_sub(ev.start_ts)),
        peak_value: ev.peak_value,
        primary_app_key: None,
        primary_app_name: None,
        details_json: json!({ "scope": "host" }).to_string(),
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
        ev.ticks = ev.ticks.saturating_add(1);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{sample_group, sample_host};

    fn details(record: &IncidentRecord) -> serde_json::Value {
        serde_json::from_str(&record.details_json).unwrap()
    }

    #[test]
    fn cpu_scopes_do_not_mix_peaks_ticks_or_severity() {
        let mut detector = IncidentDetector::new();
        let groups = [sample_group("build", "Build", 420.0, 0)];
        for ts in [100, 105, 110] {
            assert!(detector.observe(&sample_host(ts, 76.0, 0, 1), &groups).is_empty());
        }
        let host = detector.observe(&sample_host(115, 45.0, 0, 1), &groups);
        assert_eq!(host.len(), 1);
        assert_eq!(host[0].severity, "warning");
        assert_eq!(host[0].peak_value, 76.0);
        assert_eq!(details(&host[0])["scope"], "host");
        for ts in [120, 125] {
            assert!(detector.observe(&sample_host(ts, 45.0, 0, 1), &groups).is_empty());
        }
        let app = detector.flush_active();
        assert_eq!(app.len(), 1);
        assert_eq!(app[0].severity, "critical");
        assert_eq!(app[0].start_ts, 115);
        assert_eq!(app[0].peak_value, 420.0);
        assert_eq!(details(&app[0])["scope"], "app");
    }

    #[test]
    fn unrelated_apps_and_clock_gaps_do_not_make_a_sustained_spike() {
        let mut detector = IncidentDetector::new();
        for (ts, name) in [(0, "a"), (5, "b"), (10, "a"), (10, "a"), (15, "a"), (200, "a"), (1, "a")] {
            let groups = [sample_group(name, name, 250.0, 0)];
            assert!(detector.observe(&sample_host(ts, 27.0, 0, 1), &groups).is_empty());
        }
        assert!(detector.flush_active().is_empty());
    }

    #[test]
    fn swap_recovery_is_not_a_surge_and_large_working_sets_are_not_culprits() {
        let mut detector = IncidentDetector::new();
        let groups = [sample_group("big", "Big", 0.0, 8 * 1_073_741_824)];
        let gib = 1_073_741_824;
        assert!(detector.observe(&sample_host(100, 5.0, 0, 1), &groups).is_empty());
        for (ts, available, used) in [(105, Some(false), 0), (110, None, 0), (115, Some(true), u64::MAX)] {
            let mut h = sample_host(ts, 5.0, used, 1);
            h.pagefile_available = available;
            assert!(detector.observe(&h, &groups).is_empty());
        }
        assert!(detector.observe(&sample_host(120, 5.0, gib, 2), &groups).is_empty());
        let swap = detector.observe(&sample_host(125, 5.0, 2 * gib, 2), &groups);
        assert_eq!(swap.len(), 1);
        assert_eq!(swap[0].kind, "swap_surge");
        assert_eq!(swap[0].start_ts, 120);
        let mem = detector.flush_active();
        assert_eq!(mem.len(), 1);
        assert_eq!(mem[0].kind, "memory_pressure");
        assert_eq!(details(&mem[0])["top_gb"][0][0], "Big");
        for record in [&swap[0], &mem[0]] {
            assert!(record.primary_app_name.is_none() && record.primary_app_key.is_none());
        }
    }

    #[test]
    fn only_measured_physical_disk_throughput_triggers_a_storm() {
        let mut detector = IncidentDetector::new();
        let mut group = sample_group("cached", "Cached", 0.0, 0);
        group.disk_read_bps = 2_000.0 * 1_048_576.0;
        let mut h = sample_host(10, 1.0, 0, 1);
        h.logical_read_bps = Some(group.disk_read_bps);
        for (availability, read) in [
            (Some(true), 0.0),
            (Some(true), 0.0),
            (Some(false), group.disk_read_bps),
            (None, group.disk_read_bps),
            (Some(true), f64::NAN),
            (Some(true), f64::INFINITY),
        ] {
            h.ts += 5;
            h.physical_disk_available = availability;
            h.disk_read_bps = read;
            assert!(detector.observe(&h, std::slice::from_ref(&group)).is_empty());
        }
        assert!(detector.flush_active().is_empty());
        h.disk_read_bps = 250.0 * 1_048_576.0;
        h.disk_write_bps = 0.0;
        for _ in 0..2 {
            h.ts += 5;
            assert!(detector.observe(&h, std::slice::from_ref(&group)).is_empty());
        }
        let storm = detector.flush_active();
        assert_eq!(storm.len(), 1);
        assert_eq!(storm[0].kind, "disk_storm");
        assert_eq!(storm[0].peak_value, 250.0);
        assert!(storm[0].primary_app_key.is_none());
    }

    #[test]
    fn old_host_snapshots_do_not_claim_new_sensors() {
        let mut old = serde_json::to_value(sample_host(0, 1.0, 0, 1)).unwrap();
        for field in [
            "physical_disk_available", "pagefile_available", "logical_read_bps", "logical_write_bps",
            "commit_bytes", "commit_limit_bytes", "pages_in_per_sec", "idle_secs",
        ] {
            old.as_object_mut().unwrap().remove(field);
        }
        let h: HostTelemetry = serde_json::from_value(old).unwrap();
        assert_eq!((h.physical_disk_available, h.pagefile_available), (None, None));
        assert_eq!((h.logical_read_bps, h.logical_write_bps), (None, None));
        assert_eq!((h.commit_bytes, h.commit_limit_bytes), (None, None));
        assert_eq!((h.pages_in_per_sec, h.idle_secs), (None, None));
    }
}
