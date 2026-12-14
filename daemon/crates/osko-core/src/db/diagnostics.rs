//! Read-only, allowlisted evidence for a half-open span. An interval ending at
//! `to` can contribute joules but its endpoint is not a sample *in* the span.

use super::recorder::ReplayBriefApp;
use super::{EnergyTotals, MAX_INTERVAL_SECS, TelemetryDb, usage_by_day, watts};
use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use serde::Serialize;
use std::collections::BTreeMap;
use std::ops::Range;

const MAX_SPAN: i64 = 30 * 86_400;
const WEEK: i64 = 7 * 86_400;
const GAP_LIMIT: usize = 32;
const HOT: &str = "hot";
const MINUTE: &str = "minute";
const HOUR: &str = "hour";

#[derive(Debug, Serialize)]
pub struct Gap {
    pub from_ts: i64,
    pub to_ts: i64,
}

#[derive(Debug, Serialize)]
pub struct Diagnosis {
    pub schema: &'static str,
    pub from_ts: i64,
    pub to_ts: i64,
    pub covered_secs: u64,
    pub estimated_secs: u64,
    /// Includes time that cannot be located within a surviving aggregate.
    pub unknown_secs: u64,
    pub tiers: Vec<String>,
    /// Only locatable gaps, earliest first. Not a partition of `unknown_secs`.
    pub gaps: Vec<Gap>,
    pub gap_count: usize,
    pub host_cpu_avg_pct: Option<f64>,
    pub host_cpu_peak_pct: Option<f64>,
    pub host_cpu_peak_tier: Option<&'static str>,
    /// A minute/hour value is the highest bucket *mean*, not an instantaneous reading.
    pub memory_peak_bytes: Option<u64>,
    pub memory_peak_tier: Option<&'static str>,
    pub power_peak_w: Option<f64>,
    pub power_peak_ts: Option<i64>,
    pub power_peak_tier: Option<&'static str>,
    /// Includes `estimated_wh`. Missing power is not a measurement of zero.
    pub energy_wh: Option<f64>,
    pub estimated_wh: Option<f64>,
    pub measured_secs: u64,
    pub before_cpu_pct: Option<f64>,
    pub after_cpu_pct: Option<f64>,
    pub baseline_cpu_pct: Option<f64>,
    pub apps: Vec<ReplayBriefApp>,
    pub incident_count: usize,
}

/// Validate before opening a store as well as at the shared query boundary.
pub fn validate_range(from_ts: i64, to_ts: i64) -> Result<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    ensure!(
        from_ts >= 0 && from_ts < to_ts && to_ts as u64 <= now.min(253_402_300_799),
        "expected 0 <= from < to <= now (Unix seconds or local time)"
    );
    ensure!(to_ts - from_ts <= MAX_SPAN, "maximum interval is 30 days");
    Ok(())
}

impl TelemetryDb {
    pub fn diagnose(&self, from_ts: i64, to_ts: i64) -> Result<Diagnosis> {
        validate_range(from_ts, to_ts)?;
        let span = to_ts - from_ts;
        let tx = self.conn.unchecked_transaction()?;

        // The ledger owns interval clipping, recovery after a restart, legacy
        // estimates and deduplication across materialized tiers. Do not round by day.
        let mut e = EnergyTotals::default();
        let mut estimated = 0.0;
        for day in usage_by_day(&tx, from_ts, to_ts, true)?.values() {
            e.merge(&day.energy);
            // Older cross-midnight fragments predate the sensor-independent field.
            estimated += day.legacy_active_secs.max(day.energy.estimated_secs);
        }
        let active = (e.active_secs.round() as u64).min(span as u64);
        let covered_secs = ((e.active_secs - estimated).round() as u64).min(active);

        // Point evidence needs the original endpoints. Read all four windows in
        // three bounded scans, under the same snapshot as the ledger and apps.
        let history = History::read(&tx, (from_ts - span.max(WEEK)).max(0)..to_ts + span)?;
        let mut selected = history.evidence(from_ts..to_ts);
        let (gaps, gap_count) = selected.gaps(from_ts..to_ts);
        let apps = selected.apps(&tx)?;
        // An incident end is the last recorded tick, not an exclusive deadline.
        let incident_count = tx.query_row(
            "SELECT COUNT(*) FROM incidents WHERE start_ts < ?2 AND end_ts >= ?1",
            params![from_ts, to_ts],
            |r| r.get(0),
        )?;
        tx.commit()?;
        let cpu = |range| history.evidence(range).mean_cpu();
        Ok(Diagnosis {
            schema: "osko.diagnose.v1",
            from_ts,
            to_ts,
            covered_secs,
            estimated_secs: active - covered_secs,
            unknown_secs: span as u64 - active,
            tiers: selected.tiers(),
            gaps,
            gap_count,
            host_cpu_avg_pct: selected.mean_cpu(),
            host_cpu_peak_pct: selected.cpu.map(|p| p.0),
            host_cpu_peak_tier: selected.cpu.map(|p| p.1),
            memory_peak_bytes: selected.mem.map(|p| p.0),
            memory_peak_tier: selected.mem.map(|p| p.1),
            power_peak_w: selected.power.map(|p| p.0),
            power_peak_ts: selected.power.map(|p| p.1),
            power_peak_tier: selected.power.map(|p| p.2),
            energy_wh: (e.measured_secs + e.estimated_secs > 0.0).then_some(e.energy_wh),
            estimated_wh: (e.estimated_secs > 0.0).then_some(e.estimated_wh),
            measured_secs: (e.measured_secs.round() as u64).min(covered_secs),
            before_cpu_pct: cpu((from_ts - span).max(0)..from_ts),
            after_cpu_pct: cpu(to_ts..to_ts + span),
            baseline_cpu_pct: cpu((from_ts - WEEK).max(0)..from_ts),
            apps,
            incident_count,
        })
    }
}

struct Tick {
    ts: i64,
    dt: Option<f64>,
    cpu: f64,
    mem: u64,
    power: Option<f64>,
}

struct Rollup {
    count: usize,
    mask: Option<u64>,
    through: Option<i64>,
    secs: Option<f64>,
    cpu: f64,
    cpu_peak: f64,
    mem: u64,
    power: Option<f64>,
    peak_ts: Option<i64>,
}

struct History {
    hours: BTreeMap<i64, Rollup>,
    minutes: BTreeMap<i64, Rollup>,
    ticks: BTreeMap<i64, Vec<Tick>>,
}

impl History {
    fn read(db: &Connection, window: Range<i64>) -> Result<Self> {
        // Load complete edge buckets for completeness checks, never for padding
        // the selection. Legacy read-only stores lack all interval columns.
        let start = window.start / 3600 * 3600;
        let end = ((window.end - 1) / 3600 + 1) * 3600;
        let rollups = |table: &str, count: &str| -> Result<BTreeMap<i64, Rollup>> {
            let mut stmt = db.prepare(&format!(
                "SELECT * FROM {table} WHERE ts >= ?1 AND ts < ?2 ORDER BY ts"
            ))?;
            let modern = stmt.column_index("measured_secs").is_ok();
            let mask = stmt.column_index("minute_mask").ok();
            let through = stmt.column_index("through_ts").ok();
            let rows = stmt.query_map(params![start, end], |r| {
                Ok((
                    r.get("ts")?,
                    Rollup {
                        count: r.get(count)?,
                        mask: mask.map(|i| r.get(i)).transpose()?.flatten(),
                        through: through.map(|i| r.get(i)).transpose()?.flatten(),
                        secs: if modern { r.get("active_secs")? } else { None },
                        cpu: r.get("cpu_avg")?,
                        cpu_peak: r.get("cpu_peak")?,
                        mem: r.get("mem_used")?,
                        power: if modern { r.get("power_peak_w")? } else { None },
                        peak_ts: if modern { r.get("peak_ts")? } else { None },
                    },
                ))
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        let mut ticks = BTreeMap::<i64, Vec<Tick>>::new();
        let mut stmt =
            db.prepare("SELECT * FROM system_hot WHERE ts >= ?1 AND ts < ?2 ORDER BY ts")?;
        let dt = stmt.column_index("dt_secs").ok();
        let mut rows = stmt.query(params![start, end + MAX_INTERVAL_SECS])?;
        while let Some(r) = rows.next()? {
            let ts: i64 = r.get("ts")?;
            ticks.entry(ts / 60 * 60).or_default().push(Tick {
                ts,
                dt: dt.map(|i| r.get(i)).transpose()?.flatten(),
                cpu: r.get("cpu_total")?,
                mem: r.get("mem_used")?,
                power: r.get("power_watts")?,
            });
        }
        Ok(Self {
            hours: rollups("system_hour", "minutes")?,
            minutes: rollups("system_minute", "sample_count")?,
            ticks,
        })
    }

    fn evidence(&self, window: Range<i64>) -> Evidence {
        let mut out = Evidence::default();
        let first = window.start / 3600 * 3600;
        for hour in (first..window.end).step_by(3600) {
            let end = hour + 3600;
            let archived = self.hours.get(&hour);
            let mut uncertain = 0;
            if let Some(h) = archived {
                let mask = self
                    .minutes
                    .range(hour..end)
                    .fold(0u64, |bits, (&m, _)| bits | (1 << ((m - hour) / 60)));
                // A pruned prefix must not shrink an archive or turn its missing
                // minutes into outages. Without a bitmap any minute is possible.
                if mask.count_ones() as usize != h.count || h.mask.is_some_and(|m| m != mask) {
                    let all = h.mask.unwrap_or((1u64 << 60) - 1);
                    let whole = all != 0
                        && window.start <= hour + i64::from(all.trailing_zeros()) * 60
                        && hour + i64::from(64 - all.leading_zeros()) * 60 <= window.end;
                    if whole {
                        out.record_rollup(hour, HOUR, h, &window);
                        out.support_mask(hour, all);
                        continue;
                    }
                    out.power_peak(h.power, h.peak_ts, HOUR, &window);
                    uncertain = all & !mask;
                }
            }
            for m in (hour..end).step_by(60) {
                if m >= window.end || m + 60 <= window.start {
                    continue;
                }
                let ticks = self.ticks.get(&m).map_or(&[][..], Vec::as_slice);
                if let Some(row) = self.minutes.get(&m) {
                    // A restart may leave an unflushed suffix in this same
                    // minute. Its count cannot prove that the prefix survives.
                    let prefix = match row.through {
                        Some(last) => ticks.partition_point(|s| s.ts <= last),
                        None if row.secs.is_none() => ticks.partition_point(|s| s.dt.is_none()),
                        // Read-only 1.7: a longer hot history supersedes the stale flush.
                        None if ticks.len() > row.count => {
                            out.record_ticks(ticks, &window);
                            continue;
                        }
                        None => ticks.len(),
                    };
                    if prefix < row.count {
                        out.has_minute = true;
                        out.possible.push(m..m + 60);
                    }
                    if window.start <= m && m + 60 <= window.end {
                        // An app minute covers more observations than the sparse
                        // app_hot cadence. Retain the finer system peaks, but
                        // never add those prefix rows a second time to a mean.
                        for t in &ticks[..prefix] {
                            out.tick_peaks(t, &window);
                        }
                        out.record_rollup(m, MINUTE, row, &window);
                        out.record_ticks(&ticks[prefix..], &window);
                        continue;
                    }
                    out.power_peak(row.power, row.peak_ts, MINUTE, &window);
                } else if uncertain & (1 << ((m - hour) / 60)) != 0 {
                    out.has_hour = true;
                    out.possible.push(m..m + 60);
                }
                out.record_ticks(ticks, &window);
            }
        }
        // A tick in the next minute may close an interval in the selection.
        // Round outwards only when excluding potential gaps, not in the ledger.
        for (&minute, ticks) in self.ticks.range(first..window.end + MAX_INTERVAL_SECS) {
            for t in ticks {
                if let Some(dt) = t.dt {
                    let start = t.ts - dt.clamp(0.0, MAX_INTERVAL_SECS as f64).ceil() as i64;
                    if start < t.ts && start < window.end && t.ts > window.start {
                        out.possible.push(start..t.ts);
                        out.has_hot = true;
                    } else if dt == 0.0 && window.contains(&t.ts) {
                        // Never label a known startup tick an outage. It still
                        // contributes zero elapsed seconds to the ledger.
                        out.possible.push(t.ts..t.ts + 1);
                        out.has_hot = true;
                    }
                } else if t.ts >= window.start && (t.ts - 5).max(minute) < window.end {
                    // The legacy ledger can estimate the five seconds preceding
                    // a tick, even if the endpoint itself lies beyond our cut.
                    out.possible.push(minute..minute + 60);
                    out.has_hot = true;
                }
            }
        }
        out
    }
}

#[derive(Default)]
struct Evidence {
    cpu_sum: f64,
    weight: f64,
    unweighted_cpu: f64,
    startup_count: usize,
    cpu: Option<(f64, &'static str)>,
    mem: Option<(u64, &'static str)>,
    power: Option<(f64, i64, &'static str)>,
    // Mutually exclusive bucket starts also form the plan for app attribution.
    hours: Vec<i64>,
    minutes: Vec<i64>,
    hot: Vec<i64>,
    // A partial bucket can establish uncertainty without supplying app data.
    has_hot: bool,
    has_minute: bool,
    has_hour: bool,
    possible: Vec<Range<i64>>,
}

impl Evidence {
    fn tiers(&self) -> Vec<String> {
        [
            (HOT, self.has_hot),
            (MINUTE, self.has_minute || !self.minutes.is_empty()),
            (HOUR, self.has_hour || !self.hours.is_empty()),
        ]
        .into_iter()
        .filter(|&(tier, used)| used || self.power.is_some_and(|p| p.2 == tier))
        .map(|(tier, _)| tier.to_owned())
        .collect()
    }

    fn add_cpu(&mut self, avg: f64, secs: f64) {
        if secs > 0.0 {
            self.cpu_sum += avg * secs;
            self.weight += secs;
        } else {
            // Startup-only buckets have samples but no integration time.
            self.unweighted_cpu += avg;
            self.startup_count += 1;
        }
    }

    fn mean_cpu(&self) -> Option<f64> {
        if self.weight > 0.0 {
            Some(self.cpu_sum / self.weight)
        } else {
            (self.startup_count > 0).then(|| self.unweighted_cpu / self.startup_count as f64)
        }
    }

    fn peaks(&mut self, cpu: f64, mem: u64, tier: &'static str) {
        if self.cpu.is_none_or(|p| cpu > p.0) {
            self.cpu = Some((cpu, tier));
        }
        if self.mem.is_none_or(|p| mem > p.0) {
            self.mem = Some((mem, tier));
        }
    }

    fn power_peak(
        &mut self,
        w: Option<f64>,
        ts: Option<i64>,
        tier: &'static str,
        window: &Range<i64>,
    ) {
        if let (Some(w), Some(ts)) = (watts(w), ts)
            && window.contains(&ts)
            && self.power.is_none_or(|p| w > p.0 || (w == p.0 && ts < p.1))
        {
            self.power = Some((w, ts, tier));
        }
    }

    fn record_rollup(&mut self, ts: i64, tier: &'static str, r: &Rollup, window: &Range<i64>) {
        let nominal = if tier == HOUR {
            self.hours.push(ts);
            r.count * 60
        } else {
            self.minutes.push(ts);
            r.count.min(12) * 5
        };
        self.add_cpu(r.cpu, r.secs.unwrap_or(nominal as f64));
        self.peaks(r.cpu_peak, r.mem, tier);
        self.power_peak(r.power, r.peak_ts, tier, window);
    }

    fn tick_peaks(&mut self, t: &Tick, window: &Range<i64>) {
        self.has_hot = true;
        self.peaks(t.cpu, t.mem, HOT);
        // Pre-interval power only contributes to the estimated ledger, never
        // to its measured peak, even before the minute has been promoted.
        if t.dt.is_some() {
            self.power_peak(t.power, Some(t.ts), HOT, window);
        }
    }

    fn record_ticks(&mut self, ticks: &[Tick], window: &Range<i64>) {
        let mut count = 0;
        let mut sum = 0.0;
        let mut secs = 0.0;
        for t in ticks.iter().filter(|t| window.contains(&t.ts)) {
            self.hot.push(t.ts);
            count += 1;
            sum += t.cpu;
            secs += t.dt.unwrap_or(5.0);
            self.tick_peaks(t, window);
        }
        if count > 0 {
            // Match the collector's per-minute sample mean.
            self.add_cpu(sum / f64::from(count), secs);
        }
    }

    fn support_mask(&mut self, hour: i64, mut mask: u64) {
        while mask != 0 {
            let m = hour + i64::from(mask.trailing_zeros()) * 60;
            self.possible.push(m..m + 60);
            mask &= mask - 1;
        }
    }

    fn gaps(&mut self, window: Range<i64>) -> (Vec<Gap>, usize) {
        let mut occupied = std::mem::take(&mut self.possible);
        occupied.sort_unstable_by_key(|r| r.start);
        let mut cursor = window.start;
        let mut gaps = Vec::new();
        let mut count = 0;
        for block in occupied
            .into_iter()
            .chain(std::iter::once(window.end..window.end))
        {
            if cursor < block.start {
                count += 1;
                if count <= GAP_LIMIT {
                    gaps.push(Gap {
                        from_ts: cursor,
                        to_ts: block.start,
                    });
                }
            }
            cursor = cursor.max(block.end);
        }
        (gaps, count)
    }

    fn apps(&self, db: &Connection) -> Result<Vec<ReplayBriefApp>> {
        // One query regardless of the number of tier changes. Reduce hot observations
        // to app-minutes before merging with minute and weighted hour rows. Never
        // select the app key, path, process identity, or any free-form event text.
        let mut stmt = db.prepare(
            "WITH bins(id, cpu, n, mem) AS (
                SELECT a.app_id, a.cpu_avg, a.minutes, a.mem_peak
                FROM json_each(?1) b CROSS JOIN app_hour a ON a.ts = b.value
                UNION ALL
                SELECT a.app_id, a.cpu_avg, 1, a.mem_peak
                FROM json_each(?2) b CROSS JOIN app_minute a ON a.ts = b.value
                UNION ALL
                SELECT a.app_id, AVG(a.cpu), 1, MAX(a.mem)
                FROM json_each(?3) b CROSS JOIN app_hot a ON a.ts = b.value
                GROUP BY a.app_id, a.ts / 60
            ) SELECT a.name, SUM(b.cpu * b.n) / SUM(b.n), MAX(b.mem)
              FROM bins b JOIN apps a ON a.app_id = b.id
              WHERE b.n > 0 AND length(a.name) BETWEEN 1 AND 96
              GROUP BY b.id ORDER BY 2 DESC, 3 DESC, b.id LIMIT 64",
        )?;
        let rows = stmt.query_map(
            params![
                serde_json::to_string(&self.hours)?,
                serde_json::to_string(&self.minutes)?,
                serde_json::to_string(&self.hot)?,
            ],
            |r| {
                Ok(ReplayBriefApp::from_reading(
                    r.get_ref(0)?.as_str()?,
                    r.get(1)?,
                    r.get(2)?,
                ))
            },
        )?;
        Ok(rows
            .filter_map(Result::transpose)
            .take(5)
            .collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{sample_group, sample_host};
    use std::path::Path;

    const T: i64 = 1_760_000_400; // UTC hour boundary

    fn db() -> Result<TelemetryDb> {
        TelemetryDb::open_rw(Path::new(":memory:"))
    }

    fn old_minute(db: &TelemetryDb, ts: i64, cpu: f64, power: Option<f64>) -> Result<()> {
        db.conn.execute(
            "INSERT INTO system_minute(ts, cpu_avg, cpu_user, cpu_system, cpu_peak, mem_used,
                mem_app, mem_wired, mem_compressed, mem_cached, mem_physical, swap_used,
                mem_pressure_max, disk_read_bps, disk_write_bps, net_in_bps, net_out_bps,
                thermal_max, load_1m, sample_count, power_watts)
             VALUES (?1, ?2, 0, 0, ?2, 100, 80, 10, 10, 5, 200, 0, 1, 0, 0, 0, 0, 0, 0, 1, ?3)",
            params![ts, cpu, power],
        )?;
        Ok(())
    }

    fn gaps(d: &Diagnosis) -> Vec<(i64, i64)> {
        d.gaps
            .iter()
            .map(|g| (g.from_ts - T, g.to_ts - T))
            .collect()
    }

    #[test]
    fn bounded_read_only_empty_and_overflow() -> Result<()> {
        let db = db()?;
        db.conn.execute_batch("PRAGMA query_only = ON")?;
        for (a, b) in [
            (0, 0),
            (-1, 5),
            (5, 4),
            (0, MAX_SPAN + 1),
            (i64::MIN, i64::MAX),
            (i64::MAX - 1, i64::MAX),
            (253_402_300_798, 253_402_300_799),
        ] {
            assert!(db.diagnose(a, b).is_err());
        }
        let d = db.diagnose(0, MAX_SPAN)?;
        assert_eq!(d.schema, "osko.diagnose.v1");
        assert_eq!(
            (d.covered_secs, d.estimated_secs, d.unknown_secs),
            (0, 0, MAX_SPAN as u64)
        );
        assert_eq!((d.gaps[0].from_ts, d.gaps[0].to_ts), (0, MAX_SPAN));
        assert!(d.tiers.is_empty() && d.apps.is_empty());
        assert_eq!(
            (d.host_cpu_avg_pct, d.energy_wh, d.memory_peak_bytes),
            (None, None, None)
        );
        assert_eq!(d.baseline_cpu_pct, None);
        Ok(())
    }

    #[test]
    fn endpoints_separate_sample_peaks_and_apps_from_interval_energy() -> Result<()> {
        let mut db = db()?;
        let names = [
            "Editor",
            "worker --private",
            "C:\\private",
            "/private",
            "app:private",
            "PID 4444",
            "4444",
            "A",
            "B",
            "C",
            "D",
            "E",
        ];
        let apps: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(i, name)| sample_group(&format!("private:{i}"), name, 150.0 - i as f64, 42))
            .collect();
        let future = sample_group("future", "Future", 500.0, 800);
        for (dt, cpu, power, mem) in [
            (-5, 10., 20., 500),
            (0, 20., 12., 110),
            (5, 40., 0., 120),
            (10, 99., 900., 999),
        ] {
            let mut h = sample_host(T + dt, cpu, 0, 1);
            h.mem_used = mem;
            h.power_watts = Some(power);
            let groups = match dt {
                0 => apps.iter().collect(),
                10 => vec![&future],
                _ => vec![],
            };
            db.write_hot(&h, &groups)?;
        }
        db.mark_recent(T, "private bookmark")?;
        for (start, end) in [(-10, 0), (0, 5), (10, 12), (-7, -1)] {
            db.conn.execute(
                "INSERT INTO incidents(start_ts, end_ts, kind, severity, title, summary, peak_value, details_json)
                 VALUES (?1, ?2, 'cpu', 'warning', 'private', 'private', 88, 'private')",
                params![T + start, T + end],
            )?;
        }
        db.conn.execute_batch("PRAGMA query_only = ON")?;
        let d = db.diagnose(T, T + 10)?;
        assert_eq!(
            (d.covered_secs, d.measured_secs, d.unknown_secs),
            (10, 10, 0)
        );
        assert_eq!(d.host_cpu_avg_pct, Some(30.0));
        assert_eq!(d.host_cpu_peak_pct, Some(40.0));
        assert_eq!(d.memory_peak_bytes, Some(120));
        assert_eq!(d.memory_peak_tier, Some(HOT));
        assert_eq!((d.power_peak_w, d.power_peak_ts), (Some(12.0), Some(T)));
        assert_eq!(d.energy_wh, Some(1.25));
        assert_eq!(
            (d.before_cpu_pct, d.after_cpu_pct, d.baseline_cpu_pct),
            (Some(10.), Some(99.), Some(10.))
        );
        assert_eq!(d.incident_count, 2);
        assert_eq!(d.apps.len(), 5);
        assert_eq!(d.apps[0].name, "Editor");
        let json = serde_json::to_string(&d)?;
        for forbidden in [
            "Future",
            "private",
            "app_key",
            "path",
            "pid",
            "4444",
            "note",
            "details_json",
        ] {
            assert!(!json.contains(forbidden), "{forbidden} in {json}");
        }
        Ok(())
    }

    #[test]
    fn window_totals_keep_endpoint_energy_but_exclude_endpoint_peaks() -> Result<()> {
        let mut db = db()?;
        for (dt, power, temp) in [(0, 12., 45.), (5, 0., 40.), (10, 900., 95.)] {
            let mut h = sample_host(T + dt, 10., 0, 1);
            h.power_watts = Some(power);
            h.cpu_temp_c = Some(temp);
            db.write_hot(&h, &[])?;
        }
        let check = |db: &TelemetryDb| -> Result<()> {
            let w = db.query_window_totals(T, T + 10)?;
            let d = db.diagnose(T, T + 10)?;
            assert_eq!(w.energy_wh, 1.25);
            assert_eq!(Some(w.energy_wh), d.energy_wh);
            assert_eq!(w.peak_power_watts, d.power_peak_w);
            assert_eq!(w.peak_power_watts, Some(12.));
            assert_eq!(w.peak_cpu_temp_c, Some(45.));
            let next = db.query_window_totals(T + 10, T + 11)?;
            assert_eq!(next.peak_power_watts, Some(900.));
            assert_eq!(db.query_window_totals(T + 10, T + 10)?, Default::default());
            Ok(())
        };
        check(&db)?;
        db.rollup_hour(T)?;
        check(&db)?;
        db.conn.execute("DELETE FROM system_hot", [])?;
        let settled = db.query_window_totals(T, T + 10)?;
        assert_eq!(settled.energy_wh, 1.25);
        assert_eq!(settled.peak_power_watts, None);
        assert_eq!(settled.peak_cpu_temp_c, None);
        db.conn.execute("DELETE FROM system_minute", [])?;
        assert_eq!(db.query_window_totals(T, T + 10)?.peak_power_watts, None);
        let next = db.query_window_totals(T + 10, T + 11)?;
        assert_eq!(next.peak_power_watts, Some(900.));
        Ok(())
    }

    #[test]
    fn hot_carry_restarts_sensor_gaps_and_zero_watts() -> Result<()> {
        let mut db = db()?;
        for dt in [-2, 3, 40, 45] {
            let mut h = sample_host(T + dt, 0.0, 0, 1);
            h.power_watts = (dt == 3).then_some(0.0);
            db.write_hot(&h, &[])?;
        }
        let d = db.diagnose(T - 2, T + 45)?;
        assert_eq!(
            (d.covered_secs, d.measured_secs, d.unknown_secs),
            (10, 5, 37)
        );
        assert_eq!(gaps(&d), [(3, 40)]);
        assert_eq!(
            (d.energy_wh, d.power_peak_w, d.host_cpu_avg_pct),
            (Some(0.0), Some(0.0), Some(0.0))
        );
        let left = db.diagnose(T - 2, T)?;
        assert_eq!(left.measured_secs, 2);
        assert_eq!(left.power_peak_w, None);
        let right = db.diagnose(T + 40, T + 45)?;
        assert_eq!(
            (right.energy_wh, right.measured_secs, right.covered_secs),
            (None, 0, 5)
        );
        Ok(())
    }

    #[test]
    fn sparse_hour_mask_and_partially_pruned_edges_do_not_invent_precision() -> Result<()> {
        let mut db = db()?;
        for (dt, cpu, mem, power) in [
            (62, 15., 120, 70.),
            (67, 20., 120, 50.),
            (182, 30., 240, 40.),
            (187, 80., 240, 35.),
        ] {
            let mut h = sample_host(T + dt, cpu, 0, 1);
            h.mem_used = mem;
            h.power_watts = Some(power);
            db.write_hot(&h, &[])?;
        }
        db.rollup_hour(T)?;
        let live = db.diagnose(T, T + 3600)?;
        assert_eq!(live.covered_secs, 10);
        assert_eq!(live.memory_peak_tier, Some(HOT));
        db.conn.execute("DELETE FROM system_hot", [])?;
        db.conn
            .execute("DELETE FROM system_minute WHERE ts < ?1", [T + 180])?;
        let tail = db.diagnose(T + 180, T + 240)?;
        assert_eq!((tail.covered_secs, tail.unknown_secs), (5, 55));
        assert_eq!(tail.tiers, [MINUTE]);
        assert!(tail.gaps.is_empty());
        db.conn.execute("DELETE FROM system_minute", [])?;
        let full = db.diagnose(T, T + 3600)?;
        assert_eq!((full.covered_secs, full.unknown_secs), (10, 3590));
        assert_eq!(gaps(&full), [(0, 60), (120, 180), (240, 3600)]);
        assert_eq!(full.tiers, [HOUR]);
        assert_eq!(
            (full.memory_peak_bytes, full.memory_peak_tier),
            (Some(180), Some(HOUR))
        );
        assert_eq!(full.host_cpu_peak_pct, Some(80.));
        assert_eq!(db.diagnose(T + 60, T + 240)?.covered_secs, 10);
        let edge = db.diagnose(T + 60, T + 120)?;
        assert_eq!((edge.covered_secs, edge.unknown_secs), (0, 60));
        assert!(edge.gaps.is_empty());
        assert_eq!((edge.host_cpu_peak_pct, edge.energy_wh), (None, None));
        assert_eq!(
            (edge.power_peak_w, edge.power_peak_ts),
            (Some(70.), Some(T + 62))
        );
        let edge = db.diagnose(T + 60, T + 62)?;
        assert_eq!(edge.power_peak_w, None);
        assert_eq!(edge.tiers, [HOUR]);
        assert_eq!(gaps(&db.diagnose(T + 120, T + 180)?), [(120, 180)]);
        Ok(())
    }

    #[test]
    fn legacy_no_bitmap_or_sensor_is_not_measured_or_a_locatable_outage() -> Result<()> {
        let old = TelemetryDb {
            conn: Connection::open_in_memory()?,
            path: Default::default(),
            app_id_cache: Default::default(),
            last_hot_ts: None,
        };
        old.create_base_tables()?;
        old.conn.execute(
            "INSERT INTO system_hour VALUES(?1, 20, 15, 5, 30, 10, 9, 1, 0, 20, 0, 1, NULL,
                15, 0, 0, 0, NULL, NULL, 0, 15, NULL, NULL, NULL)",
            [T],
        )?;
        old.conn.execute_batch("PRAGMA query_only = ON")?;
        let d = old.diagnose(T, T + 3600)?;
        assert_eq!(
            (d.covered_secs, d.estimated_secs, d.unknown_secs),
            (0, 900, 2700)
        );
        assert_eq!((d.energy_wh, d.estimated_wh), (None, None));
        assert!(d.gaps.is_empty());
        let cut = old.diagnose(T + 10, T + 20)?;
        assert_eq!(
            (cut.estimated_secs, cut.unknown_secs, cut.host_cpu_avg_pct),
            (0, 10, None)
        );
        assert!(cut.gaps.is_empty());
        Ok(())
    }

    #[test]
    fn a_clipped_legacy_tick_is_not_a_measured_peak_or_confirmed_outage() -> Result<()> {
        let mut db = db()?;
        let mut old = sample_host(T + 5, 90., 0, 1);
        old.power_watts = Some(900.);
        db.write_hot(&old, &[])?;
        db.conn
            .execute_batch("UPDATE system_hot SET dt_secs=NULL, carry_secs=NULL")?;
        let cut = db.diagnose(T + 1, T + 4)?;
        assert_eq!(
            (cut.covered_secs, cut.estimated_secs, cut.unknown_secs),
            (0, 3, 0)
        );
        assert_eq!(cut.estimated_wh, Some(0.75));
        assert_eq!((cut.host_cpu_peak_pct, cut.power_peak_w), (None, None));
        assert!(cut.gaps.is_empty());
        assert_eq!(cut.tiers, [HOT]);
        db.write_hot(&sample_host(T + 20, 20., 0, 1), &[])?;
        let mixed = db.diagnose(T, T + 21)?;
        assert_eq!(mixed.power_peak_w, Some(14.5));
        let tick = db.diagnose(T + 20, T + 21)?;
        assert_eq!((tick.covered_secs, tick.unknown_secs), (0, 1));
        assert!(tick.gaps.is_empty());
        assert_eq!(tick.host_cpu_avg_pct, Some(20.));
        Ok(())
    }

    #[test]
    fn mixed_tiers_select_apps_once_and_keep_estimated_energy_separate() -> Result<()> {
        let mut db = db()?;
        let app = sample_group("private-key", "Editor", 90., 500);
        let id = db.ensure_app_id(&app.key, &app.name, None, None, "application")?;
        for (dt, cpu, w) in [(60, 30., Some(120.)), (3600, 60., None)] {
            old_minute(&db, T + dt, cpu, w)?;
            db.conn.execute("INSERT INTO app_minute(ts, app_id, cpu_avg, cpu_peak, mem_avg, mem_peak, mem_end, wakeups_avg, disk_bytes, proc_count)
                             VALUES (?1, ?2, ?3, ?3, 100, 100, 100, 0, 0, 1)", params![T + dt, id, cpu])?;
        }
        db.rollup_hour(T)?;
        db.conn
            .execute("DELETE FROM system_minute WHERE ts < ?1", [T + 3600])?;
        for dt in [7200, 7205] {
            let mut h = sample_host(T + dt, 40., 0, 1);
            h.power_watts = Some(60.);
            db.write_hot(&h, &[&app])?;
        }
        let d = db.diagnose(T, T + 7206)?;
        assert_eq!(d.tiers, [HOT, MINUTE, HOUR]);
        assert_eq!(
            (d.covered_secs, d.estimated_secs, d.measured_secs),
            (5, 10, 5)
        );
        assert!((d.estimated_wh.unwrap() - 120. * 5. / 3600.).abs() < 1e-9);
        assert!((d.energy_wh.unwrap() - 0.25).abs() < 1e-9);
        assert_eq!(d.power_peak_w, Some(60.));
        assert_eq!(d.apps.len(), 1);
        assert_eq!((d.apps[0].cpu_avg, d.apps[0].mem_peak), (60., 500));
        Ok(())
    }

    #[test]
    fn upgrade_inside_minute_preserves_estimates_and_only_charges_new_ticks_once() -> Result<()> {
        let mut db = db()?;
        old_minute(&db, T, 10., Some(120.))?;
        let app = sample_group("new-key", "Renderer", 275., 500);
        for dt in [30, 35] {
            let mut h = sample_host(T + dt, 90., 0, 1);
            h.power_watts = Some(60.);
            db.write_hot(&h, &[&app])?;
        }
        let check = |db: &TelemetryDb| -> Result<()> {
            let d = db.diagnose(T, T + 60)?;
            assert_eq!(
                (d.covered_secs, d.estimated_secs, d.unknown_secs),
                (5, 5, 50)
            );
            assert_eq!(d.measured_secs, 5);
            assert!((d.energy_wh.unwrap() - 0.25).abs() < 1e-9);
            assert!((d.estimated_wh.unwrap() - 1. / 6.).abs() < 1e-9);
            assert_eq!(
                (d.power_peak_w, d.host_cpu_peak_pct),
                (Some(60.), Some(90.))
            );
            assert_eq!(d.apps[0].name, "Renderer");
            Ok(())
        };
        check(&db)?;
        let slice = db.diagnose(T + 31, T + 34)?;
        assert_eq!(
            (
                slice.covered_secs,
                slice.estimated_secs,
                slice.measured_secs
            ),
            (3, 0, 3)
        );
        assert_eq!((slice.host_cpu_peak_pct, slice.power_peak_w), (None, None));
        assert!(slice.apps.is_empty());
        db.rollup_hour(T)?;
        check(&db)?;
        db.conn
            .execute_batch("DELETE FROM system_hot; DELETE FROM system_minute;")?;
        check(&db)
    }

    #[test]
    fn gap_list_is_bounded_but_count_is_not_truncated() -> Result<()> {
        let mut db = db()?;
        for i in 0..40 {
            for dt in [0, 5] {
                db.write_hot(&sample_host(T + 30 * i + dt, 0., 0, 1), &[])?;
            }
        }
        let d = db.diagnose(T, T + 1200)?;
        assert_eq!((d.gap_count, d.gaps.len()), (40, GAP_LIMIT));
        assert_eq!(d.covered_secs, 200);
        assert_eq!(d.unknown_secs, 1000);
        Ok(())
    }
}
