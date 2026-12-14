pub mod recorder;
pub mod profiles;

use crate::models::{
    AppGroup, DailyEnergyRow, EnergyLedger, HostTelemetry, IncidentRecord, MemoryGrowthEntry,
    MonthlyEnergyRow, RangeAppSummary, TimelinePoint, WindowTotals,
};
use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, params};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub const HOT_RETENTION_SECS: i64 = 25 * 60; // 25 min of adaptive samples
pub const MINUTE_RETENTION_SECS: i64 = 48 * 3600; // 48 hours of 1m samples
// Hour, daily, and incident tiers are retained permanently (never pruned).

pub struct TelemetryDb {
    conn: Connection,
    path: PathBuf,
    app_id_cache: HashMap<String, i64>,
    last_hot_ts: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct DbStats {
    pub size_bytes: u64,
    pub hot_rows: u64,
    pub minute_rows: u64,
    pub hour_rows: u64,
    pub incident_count: u64,
}

// The sampler runs at 2 or 5 seconds. Reject long gaps rather than charging the
// first post-resume watts for the entire time the machine was asleep.
const MAX_INTERVAL_SECS: i64 = 10;
const IDLE_THRESHOLD_SECS: u64 = 300;

fn watts(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v >= 0.0)
}

fn add_optional(sum: &mut Option<f64>, value: Option<f64>) {
    if let Some(v) = value {
        *sum = Some(sum.unwrap_or_default() + v);
    }
}

fn take_peak(best: &mut Option<f64>, at: &mut Option<i64>, w: Option<f64>, ts: Option<i64>) {
    if let (Some(w), Some(ts)) = (watts(w), ts)
        && best.is_none_or(|prev| w > prev || (w == prev && Some(ts) < *at))
    {
        *best = Some(w);
        *at = Some(ts);
    }
}

/// Additive interval statistics. Keep fractional seconds through every rollup;
/// an unavailable sensor is different from an observed 0 W.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EnergyTotals {
    pub active_secs: f64,
    pub measured_secs: f64,
    pub energy_wh: f64,
    pub power_peak_w: Option<f64>,
    pub peak_ts: Option<i64>,
    pub cpu_wh: Option<f64>,
    pub gpu_wh: Option<f64>,
    pub idle_wh: Option<f64>,
    pub active_wh: Option<f64>,
    pub idle_secs: f64,
    pub busy_secs: f64,
    pub estimated_wh: f64,
    pub estimated_secs: f64,
}

impl EnergyTotals {
    pub fn power_avg_w(&self) -> Option<f64> {
        let secs = self.measured_secs + self.estimated_secs;
        (secs > 0.0).then(|| self.energy_wh * 3600.0 / secs)
    }

    pub fn merge(&mut self, other: &Self) {
        self.active_secs += other.active_secs;
        self.measured_secs += other.measured_secs;
        self.energy_wh += other.energy_wh;
        self.estimated_secs += other.estimated_secs;
        self.estimated_wh += other.estimated_wh;
        self.idle_secs += other.idle_secs;
        self.busy_secs += other.busy_secs;
        add_optional(&mut self.cpu_wh, other.cpu_wh);
        add_optional(&mut self.gpu_wh, other.gpu_wh);
        add_optional(&mut self.idle_wh, other.idle_wh);
        add_optional(&mut self.active_wh, other.active_wh);
        take_peak(&mut self.power_peak_w, &mut self.peak_ts, other.power_peak_w, other.peak_ts);
    }

    fn legacy(secs: f64, power: Option<f64>) -> Self {
        let power = watts(power);
        let wh = power.unwrap_or_default() * secs / 3600.0;
        Self {
            active_secs: secs,
            energy_wh: wh,
            estimated_wh: wh,
            estimated_secs: if power.is_some() { secs } else { 0.0 },
            ..Self::default()
        }
    }

    fn observation(
        ts: Option<i64>, secs: f64, power: Option<f64>, cpu: Option<f64>,
        gpu: Option<f64>, idle: Option<u64>,
    ) -> Self {
        let power = watts(power);
        let wh = |w| watts(w).filter(|_| secs > 0.0).map(|w| w * secs / 3600.0);
        let mut e = Self {
            active_secs: secs,
            measured_secs: if power.is_some() { secs } else { 0.0 },
            energy_wh: wh(power).unwrap_or_default(),
            cpu_wh: wh(cpu),
            gpu_wh: wh(gpu),
            power_peak_w: ts.and(power),
            peak_ts: power.and(ts),
            ..Self::default()
        };
        if let Some(idle) = idle {
            if idle >= IDLE_THRESHOLD_SECS {
                e.idle_secs = secs;
                e.idle_wh = wh(power);
            } else {
                e.busy_secs = secs;
                e.active_wh = wh(power);
            }
        }
        e
    }

    /// A reading describes the interval ending at its timestamp. Charge any
    /// cross-boundary part to the preceding minute, but never move the peak.
    pub fn split_sample(host: &HostTelemetry, prev_ts: Option<i64>, dt_secs: f64) -> (Self, Self) {
        let gap = prev_ts.map(|t| host.ts.saturating_sub(t));
        let dt = if dt_secs.is_finite() && (0.0..=MAX_INTERVAL_SECS as f64).contains(&dt_secs)
            && gap.is_none_or(|s| (1..=MAX_INTERVAL_SECS).contains(&s))
        {
            dt_secs
        } else {
            0.0
        };
        let offset = host.ts.rem_euclid(60);
        let carry = if gap.is_some_and(|s| s > offset) {
            (dt - offset as f64).max(0.0)
        } else {
            0.0
        };
        let part = |ts, secs| Self::observation(
            ts, secs, host.power_watts, host.cpu_power_watts, host.gpu_power_watts, host.idle_secs,
        );
        (part(None, carry), part(Some(host.ts), dt - carry))
    }
}

#[derive(Debug, Clone)]
pub struct MinuteSystemRow {
    pub ts: i64,
    pub cpu_avg: f64,
    pub cpu_user: f64,
    pub cpu_system: f64,
    pub cpu_peak: f64,
    pub mem_used: u64,
    pub mem_app: u64,
    pub mem_wired: u64,
    pub mem_compressed: u64,
    pub mem_cached: u64,
    pub mem_physical: u64,
    pub swap_used: u64,
    pub mem_pressure_max: i32,
    pub gpu_pct: Option<f64>,
    pub disk_secs: f64,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    pub net_in_bps: f64,
    pub net_out_bps: f64,
    pub power_watts: Option<f64>,
    pub energy: EnergyTotals,
    pub battery_pct: Option<f64>,
    pub cpu_temp_c: Option<f64>,
    pub gpu_temp_c: Option<f64>,
    pub fan_rpm_max: Option<f64>,
    pub thermal_max: i32,
    pub load_1m: f64,
    pub sample_count: u32,
}

#[derive(Debug, Clone)]
pub struct MinuteAppRow {
    pub app_key: String,
    pub name: String,
    pub bundle_id: Option<String>,
    pub bundle_path: Option<String>,
    pub category: String,
    pub cpu_avg: f64,
    pub cpu_peak: f64,
    pub mem_avg: u64,
    pub mem_peak: u64,
    pub mem_end: u64,
    pub wakeups_avg: f64,
    pub disk_bytes: u64,
    pub proc_count: u32,
}

impl MonthlyEnergyRow {
    pub fn add_day(&mut self, day: &DailyEnergyRow) {
        self.active_secs += day.active_secs;
        self.measured_secs += day.measured_secs;
        self.energy_wh += day.energy_wh;
        self.estimated_secs += day.estimated_secs;
        self.estimated_wh += day.estimated_wh;
        self.idle_secs += day.idle_secs;
        self.busy_secs += day.busy_secs;
        self.days += 1;
        add_optional(&mut self.cpu_wh, day.cpu_wh);
        add_optional(&mut self.gpu_wh, day.gpu_wh);
        add_optional(&mut self.idle_wh, day.idle_wh);
        add_optional(&mut self.active_wh, day.active_wh);
        take_peak(&mut self.power_peak_w, &mut self.peak_ts, day.power_peak_w, day.peak_ts);
    }
}

// Common additive representation for the live ledger, persisted days, and
// arbitrary windows. Only the storage adapters know a tier's nominal cadence.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Usage {
    first_ts: Option<i64>,
    energy: EnergyTotals,
    disk_secs: f64,
    disk_read: f64,
    disk_write: f64,
    net_in: f64,
    net_out: f64,
    cpu_sum: f64,
    gpu_sum: f64,
    gpu_secs: f64,
    cpu_temp: Option<f64>,
    gpu_temp: Option<f64>,
    fan: Option<f64>,
}

impl Usage {
    fn from_row(
        r: &rusqlite::Row<'_>, ts: i64, energy: EnergyTotals, disk_secs: f64,
    ) -> rusqlite::Result<Self> {
        let secs = energy.active_secs;
        let gpu = r.get::<_, Option<f64>>("gpu_pct")?;
        Ok(Self {
            first_ts: Some(ts),
            energy,
            disk_secs,
            disk_read: r.get::<_, f64>("disk_read_bps")? * disk_secs,
            disk_write: r.get::<_, f64>("disk_write_bps")? * disk_secs,
            net_in: r.get::<_, f64>("net_in_bps")? * secs,
            net_out: r.get::<_, f64>("net_out_bps")? * secs,
            cpu_sum: r.get::<_, f64>("cpu_avg")? * secs,
            gpu_sum: gpu.unwrap_or_default() * secs,
            gpu_secs: if gpu.is_some() { secs } else { 0.0 },
            cpu_temp: r.get("cpu_temp_c")?,
            gpu_temp: r.get("gpu_temp_c")?,
            fan: r.get("fan_rpm_max")?,
        })
    }

    fn merge(&mut self, other: &Self) {
        if let Some(ts) = other.first_ts {
            self.first_ts = Some(self.first_ts.map_or(ts, |old| old.min(ts)));
        }
        self.energy.merge(&other.energy);
        self.disk_secs += other.disk_secs;
        self.disk_read += other.disk_read;
        self.disk_write += other.disk_write;
        self.net_in += other.net_in;
        self.net_out += other.net_out;
        self.cpu_sum += other.cpu_sum;
        self.gpu_sum += other.gpu_sum;
        self.gpu_secs += other.gpu_secs;
        let max = |a: Option<f64>, b: Option<f64>| a.into_iter().chain(b).reduce(f64::max);
        self.cpu_temp = max(self.cpu_temp, other.cpu_temp);
        self.gpu_temp = max(self.gpu_temp, other.gpu_temp);
        self.fan = max(self.fan, other.fan);
    }

    fn day(&self, day: String) -> DailyEnergyRow {
        let e = &self.energy;
        DailyEnergyRow {
            day,
            day_ts: self.first_ts.unwrap_or_default(),
            active_secs: e.active_secs.round() as u64,
            measured_secs: e.measured_secs.round() as u64,
            energy_wh: e.energy_wh,
            estimated_wh: e.estimated_wh,
            estimated_secs: e.estimated_secs.round() as u64,
            power_avg_w: e.power_avg_w(),
            power_peak_w: e.power_peak_w,
            peak_ts: e.peak_ts,
            cpu_wh: e.cpu_wh,
            gpu_wh: e.gpu_wh,
            idle_wh: e.idle_wh,
            active_wh: e.active_wh,
            idle_secs: e.idle_secs.round() as u64,
            // Round the known total once so two half-seconds cannot become
            // more classified time than was actually observed.
            busy_secs: ((e.idle_secs + e.busy_secs).round() - e.idle_secs.round()) as u64,
            cpu_avg: if e.active_secs > 0.0 { self.cpu_sum / e.active_secs } else { 0.0 },
            gpu_avg: (self.gpu_secs > 0.0).then(|| self.gpu_sum / self.gpu_secs),
            disk_bytes: (self.disk_read + self.disk_write).round() as u64,
            net_bytes: (self.net_in + self.net_out).round() as u64,
        }
    }
}

#[derive(Default)]
struct Bucket {
    day: String,
    usage: Usage,
    count: i64,
    minute_mask: Option<u64>,
    // A UTC hour can straddle local midnight (e.g. India or Nepal). Retain
    // the exact local-day fragments only for such hours, even after pruning.
    day_parts: Option<String>,
}

struct AppMeta<'a> {
    key: &'a str,
    name: &'a str,
    bundle_id: Option<&'a str>,
    bundle_path: Option<&'a str>,
    category: &'a str,
}

/// Null duration, not a zero duration, means a legacy estimate. SELECT t.* also
/// works against a v1.4 read-only database without attempting any migration.
fn visit_buckets(
    db: &Connection, hours: bool, from: i64, to: i64,
    mut visit: impl FnMut(i64, Bucket) -> Result<()>,
) -> Result<()> {
    let table = if hours { "system_hour" } else { "system_minute" };
    let mut stmt = db.prepare(&format!(
        "SELECT t.*, date(ts, 'unixepoch', 'localtime') AS local_day
         FROM {table} t WHERE ts BETWEEN ?1 AND ?2 ORDER BY ts"
    ))?;
    let modern = stmt.column_index("measured_secs").is_ok();
    let mut rows = stmt.query(params![from, to])?;
    while let Some(r) = rows.next()? {
        let ts = r.get("ts")?;
        let count: i64 = r.get(if hours { "minutes" } else { "sample_count" })?;
        let measured = if modern { r.get("measured_secs")? } else { None };
        let (e, disk_secs) = if let Some(measured_secs) = measured {
            let e = EnergyTotals {
                active_secs: r.get("active_secs")?,
                measured_secs,
                energy_wh: r.get("energy_wh")?,
                estimated_wh: r.get("estimated_wh")?,
                estimated_secs: r.get("estimated_secs")?,
                power_peak_w: r.get("power_peak_w")?,
                peak_ts: r.get("peak_ts")?,
                cpu_wh: r.get("cpu_wh")?,
                gpu_wh: r.get("gpu_wh")?,
                idle_wh: r.get("idle_wh")?,
                active_wh: r.get("active_wh")?,
                idle_secs: r.get("idle_secs")?,
                busy_secs: r.get("busy_secs")?,
            };
            (e, r.get("disk_secs")?)
        } else {
            let secs = if hours { count as f64 * 60.0 } else { count.min(12) as f64 * 5.0 };
            (EnergyTotals::legacy(secs, r.get("power_watts")?), secs)
        };
        visit(ts, Bucket {
            day: r.get("local_day")?,
            usage: Usage::from_row(r, ts, e, disk_secs)?,
            count,
            minute_mask: if hours && modern { r.get("minute_mask")? } else { None },
            day_parts: if hours && modern { r.get("day_parts")? } else { None },
        })?;
    }
    Ok(())
}

/// Hot samples are grouped by the minute receiving the interval, not just the
/// minute containing the endpoint. This is also the crash-recovery path.
fn hot_minutes(db: &Connection, from: i64, to: i64) -> Result<BTreeMap<i64, Bucket>> {
    let mut result = BTreeMap::<i64, Bucket>::new();
    let mut stmt = db.prepare(
        "SELECT t.*, cpu_total AS cpu_avg, date(ts,'unixepoch','localtime') AS local_day,
                date(ts-60,'unixepoch','localtime') AS prev_day
         FROM system_hot t WHERE ts BETWEEN ?1 AND ?2 ORDER BY ts",
    )?;
    let modern = stmt.column_index("dt_secs").is_ok();
    let mut rows = stmt.query(params![from.saturating_sub(60), to.saturating_add(70)])?;
    while let Some(r) = rows.next()? {
        let ts: i64 = r.get("ts")?;
        let minute = ts.div_euclid(60) * 60;
        let dt: Option<f64> = if modern { r.get("dt_secs")? } else { None };
        let carry = if dt.is_some() { r.get("carry_secs")? } else { 0.0 };
        let power = r.get("power_watts")?;
        for (bucket, end, secs, is_sample) in [
            (minute, ts, dt.unwrap_or(5.0) - carry, true),
            (minute - 60, minute, carry, false),
        ] {
            if (!is_sample && secs <= 0.0) || bucket > to || bucket + 60 < from {
                continue;
            }
            let b = result.entry(bucket).or_default();
            if b.day.is_empty() {
                b.day = r.get(if is_sample { "local_day" } else { "prev_day" })?;
            }
            b.count += i64::from(is_sample);
            let inside = is_sample && (from..=to).contains(&ts);
            let secs = secs.min(end.saturating_sub(from) as f64)
                - end.saturating_sub(to).max(0) as f64;
            if secs <= 0.0 && !inside {
                continue;
            }
            let secs = secs.max(0.0);
            let e = if dt.is_some() {
                EnergyTotals::observation(
                    inside.then_some(ts), secs, power, r.get("cpu_power_watts")?,
                    r.get("gpu_power_watts")?, r.get("idle_secs")?,
                )
            } else {
                EnergyTotals::legacy(secs, power)
            };
            let disk_secs = if modern && r.get::<_, Option<bool>>("physical_disk_available")? == Some(false) {
                0.0
            } else {
                secs
            };
            let mut usage = Usage::from_row(r, if is_sample { ts } else { bucket }, e, disk_secs)?;
            if !inside {
                usage.cpu_temp = None;
                usage.gpu_temp = None;
                usage.fan = None;
            }
            b.usage.merge(&usage);
        }
    }
    Ok(result)
}

/// Prefer the permanent tier, except at a window edge where the complete
/// finer tier still exists. Never prorate a sparse hour across a sleep gap.
fn usage_by_day(
    db: &Connection, from: i64, to: i64, include_live: bool,
) -> Result<BTreeMap<String, Usage>> {
    let mut days = BTreeMap::<String, Usage>::new();
    if to < from {
        return Ok(days);
    }
    let mut minutes = BTreeMap::new();
    let mut hot = BTreeMap::new();
    if include_live {
        visit_buckets(db, false, from.saturating_sub(3599), to.saturating_add(3599), |ts, b| {
            minutes.insert(ts, b);
            Ok(())
        })?;
        hot = hot_minutes(db, from, to)?;
    }
    let mut add = |day: String, u: Usage, whole: bool| {
        if whole {
            days.entry(day).or_default().merge(&u);
        } else if let Some(ts) = u.energy.peak_ts
            && (from..=to).contains(&ts)
        {
            // No remaining sub-buckets: only the observed peak is locatable.
            let e = &mut days.entry(day).or_default().energy;
            take_peak(&mut e.power_peak_w, &mut e.peak_ts, u.energy.power_peak_w, Some(ts));
        }
    };
    visit_buckets(db, true, from.saturating_sub(3599), to, |ts, h| {
        let end = ts + 3600;
        let whole = (from <= ts && end <= to) || h.minute_mask.is_some_and(|mask| {
            // A short window can still contain every observed minute in a
            // sparse hour. This remains provable after the minute tier expires.
            mask != 0 && from <= ts + i64::from(mask.trailing_zeros()) * 60
                && ts + i64::from(64 - mask.leading_zeros()) * 60 <= to
        });
        if !whole && minutes.range(ts..end).count() as i64 == h.count {
            return Ok(());
        }
        // Removing the lower tiers also handles a partially-pruned first hour.
        if !minutes.is_empty() && minutes.range(ts..end).next().is_some() {
            for m in (ts..end).step_by(60) {
                minutes.remove(&m);
            }
        }
        if !hot.is_empty() && hot.range(ts..end).next().is_some() {
            for m in (ts..end).step_by(60) {
                hot.remove(&m);
            }
        }
        if let Some(parts) = h.day_parts {
            for (day, u) in serde_json::from_str::<BTreeMap<String, Usage>>(&parts)? {
                let covered = whole || db.query_row(
                    "SELECT MAX(?1,unixepoch(?3,'utc'))>=?4 AND MIN(?2,unixepoch(?3,'+1 day','utc'))<=?5",
                    params![ts, end, day, from, to], |r| r.get::<_,bool>(0),
                )?;
                add(day, u, covered);
            }
        } else {
            add(h.day, h.usage, whole);
        }
        Ok(())
    })?;
    for (ts, m) in minutes {
        if ts > to || ts + 60 <= from {
            continue;
        }
        let whole = from <= ts && ts + 60 <= to;
        if hot.get(&ts).is_some_and(|b| b.count > m.count || (!whole && b.count == m.count)) {
            continue;
        }
        hot.remove(&ts);
        add(m.day, m.usage, whole);
    }
    for b in hot.into_values() {
        if b.usage.first_ts.is_some() {
            add(b.day, b.usage, true);
        }
    }
    Ok(days)
}

fn store_energy(db: &Connection, table: &str, ts: i64, e: &EnergyTotals, disk_secs: f64) -> Result<()> {
    let (source, width) = match table {
        "system_minute" => ("system_hot", 60),
        "system_hour" => ("system_minute", 3600),
        _ => unreachable!("unexpected rollup tier"),
    };
    db.execute(
        &format!("UPDATE {table} SET active_secs=?2, measured_secs=?3, energy_wh=?4,
             estimated_wh=?5, estimated_secs=?6, power_watts=?7, power_peak_w=?8, peak_ts=?9,
             cpu_wh=?10, gpu_wh=?11, idle_wh=?12, active_wh=?13, idle_secs=?14, busy_secs=?15,
             disk_secs=?16, pagefile_available=(
                 SELECT CASE WHEN COUNT(pagefile_available)=COUNT(*) THEN MAX(pagefile_available) END
                 FROM {source} WHERE ts>=?1 AND ts<?1+{width}
             ) WHERE ts=?1"),
        params![ts, e.active_secs, e.measured_secs, e.energy_wh, e.estimated_wh, e.estimated_secs,
                e.power_avg_w(), e.power_peak_w, e.peak_ts, e.cpu_wh, e.gpu_wh,
                e.idle_wh, e.active_wh, e.idle_secs, e.busy_secs, disk_secs],
    )?;
    Ok(())
}

fn store_usage(db: &Connection, table: &str, ts: i64, u: &Usage) -> Result<()> {
    store_energy(db, table, ts, &u.energy, u.disk_secs)?;
    let rate = |sum: f64, secs: f64| (secs > 0.0).then(|| sum / secs);
    db.execute(
        &format!("UPDATE {table} SET disk_read_bps=?2, disk_write_bps=?3, net_in_bps=?4,
             net_out_bps=?5, cpu_avg=COALESCE(?6,cpu_avg), gpu_pct=COALESCE(?7,gpu_pct) WHERE ts=?1"),
        params![ts, rate(u.disk_read,u.disk_secs).unwrap_or_default(),
                rate(u.disk_write,u.disk_secs).unwrap_or_default(),
                rate(u.net_in,u.energy.active_secs).unwrap_or_default(),
                rate(u.net_out,u.energy.active_secs).unwrap_or_default(),
                rate(u.cpu_sum,u.energy.active_secs), rate(u.gpu_sum,u.gpu_secs)],
    )?;
    Ok(())
}

/// Promote orphaned hot samples (interrupted process or failed flush) before
/// pruning/archiving. Never replace a finalized minute with a pruned tail.
fn recover_hot_minutes(db: &Connection, before_ts: i64) -> Result<()> {
    let mut stmt = db.prepare(
        "SELECT (s.ts / 60) * 60 AS bucket FROM system_hot s
         LEFT JOIN system_minute m ON m.ts=(s.ts / 60) * 60
         WHERE s.ts < ?1
           AND NOT EXISTS (SELECT 1 FROM system_hour WHERE ts=(s.ts / 3600) * 3600)
         GROUP BY bucket
         HAVING MAX(m.ts) IS NULL OR
                (MAX(m.measured_secs) IS NOT NULL AND COUNT(s.dt_secs)>MAX(m.sample_count))",
    )?;
    let missing: Vec<i64> = stmt.query_map([before_ts], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if missing.is_empty() {
        return Ok(());
    }
    let hot = hot_minutes(db, i64::MIN, before_ts)?;
    for ts in missing {
        let bucket = hot.get(&ts).context("missing hot minute during recovery")?;
        db.execute(
            "INSERT OR REPLACE INTO system_minute (
                ts, cpu_avg, cpu_user, cpu_system, cpu_peak,
                mem_used, mem_app, mem_wired, mem_compressed, mem_cached, mem_physical,
                swap_used, mem_pressure_max, gpu_pct,
                disk_read_bps, disk_write_bps, net_in_bps, net_out_bps,
                battery_pct, thermal_max, load_1m, sample_count, cpu_temp_c, gpu_temp_c, fan_rpm_max
             ) SELECT ?1, AVG(cpu_total), AVG(cpu_user), AVG(cpu_system), MAX(cpu_total),
                CAST(AVG(mem_used) AS INTEGER), CAST(AVG(mem_app) AS INTEGER),
                CAST(AVG(mem_wired) AS INTEGER), CAST(AVG(mem_compressed) AS INTEGER),
                CAST(AVG(mem_cached) AS INTEGER), MAX(mem_physical),
                MAX(CASE WHEN pagefile_available=0 THEN 0 ELSE swap_used END), MAX(mem_pressure), AVG(gpu_pct),
                0, 0, 0, 0, AVG(battery_pct), MAX(thermal), AVG(load_1m), COUNT(*),
                AVG(cpu_temp_c), AVG(gpu_temp_c), MAX(fan_rpm_max)
             FROM system_hot WHERE ts>=?1 AND ts<?1+60 HAVING COUNT(*)>0",
            [ts],
        )?;
        store_usage(db, "system_minute", ts, &bucket.usage)?;
    }
    Ok(())
}

impl TelemetryDb {
    pub fn open_rw(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create data dir {}", parent.display()))?;
        }
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .with_context(|| format!("failed to open sqlite db {}", path.display()))?;

        conn.busy_timeout(std::time::Duration::from_millis(3000))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA temp_store = MEMORY;
            PRAGMA foreign_keys = ON;
            PRAGMA journal_size_limit = 16777216;
            ",
        )?;
        #[cfg(unix)]
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));

        let mut db = Self {
            conn,
            path: path.to_path_buf(),
            app_id_cache: HashMap::new(),
            last_hot_ts: None,
        };
        db.migrate()?;
        db.load_app_cache()?;
        Ok(db)
    }

    pub fn open_ro(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .with_context(|| format!("failed to open sqlite db read-only {}", path.display()))?;
        conn.busy_timeout(std::time::Duration::from_millis(2000))?;
        Ok(Self {
            conn,
            path: path.to_path_buf(),
            app_id_cache: HashMap::new(),
            last_hot_ts: None,
        })
    }

    fn create_base_tables(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS apps (
                app_id INTEGER PRIMARY KEY AUTOINCREMENT,
                app_key TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                bundle_id TEXT,
                bundle_path TEXT,
                category TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS system_hot (
                ts INTEGER PRIMARY KEY,
                cpu_total REAL NOT NULL,
                cpu_user REAL NOT NULL,
                cpu_system REAL NOT NULL,
                mem_used INTEGER NOT NULL,
                mem_app INTEGER NOT NULL,
                mem_wired INTEGER NOT NULL,
                mem_compressed INTEGER NOT NULL,
                mem_cached INTEGER NOT NULL,
                mem_physical INTEGER NOT NULL,
                swap_used INTEGER NOT NULL,
                mem_pressure INTEGER NOT NULL,
                gpu_pct REAL,
                gpu_mem INTEGER,
                disk_read_bps REAL NOT NULL,
                disk_write_bps REAL NOT NULL,
                net_in_bps REAL NOT NULL,
                net_out_bps REAL NOT NULL,
                power_watts REAL,
                battery_pct REAL,
                charging INTEGER,
                thermal INTEGER NOT NULL,
                load_1m REAL NOT NULL,
                cores_json TEXT,
                cpu_temp_c REAL,
                gpu_temp_c REAL,
                fan_rpm_max REAL
            );

            CREATE TABLE IF NOT EXISTS app_hot (
                ts INTEGER NOT NULL,
                app_id INTEGER NOT NULL,
                cpu REAL NOT NULL,
                mem INTEGER NOT NULL,
                has_rss INTEGER NOT NULL,
                wakeups REAL NOT NULL,
                disk_bps REAL NOT NULL,
                proc_count INTEGER NOT NULL,
                PRIMARY KEY (ts, app_id)
            ) WITHOUT ROWID;
            DROP INDEX IF EXISTS idx_app_hot_ts;

            CREATE TABLE IF NOT EXISTS system_minute (
                ts INTEGER PRIMARY KEY,
                cpu_avg REAL NOT NULL,
                cpu_user REAL NOT NULL,
                cpu_system REAL NOT NULL,
                cpu_peak REAL NOT NULL,
                mem_used INTEGER NOT NULL,
                mem_app INTEGER NOT NULL,
                mem_wired INTEGER NOT NULL,
                mem_compressed INTEGER NOT NULL,
                mem_cached INTEGER NOT NULL,
                mem_physical INTEGER NOT NULL,
                swap_used INTEGER NOT NULL,
                mem_pressure_max INTEGER NOT NULL,
                gpu_pct REAL,
                disk_read_bps REAL NOT NULL,
                disk_write_bps REAL NOT NULL,
                net_in_bps REAL NOT NULL,
                net_out_bps REAL NOT NULL,
                power_watts REAL,
                battery_pct REAL,
                thermal_max INTEGER NOT NULL,
                load_1m REAL NOT NULL,
                sample_count INTEGER NOT NULL,
                cpu_temp_c REAL,
                gpu_temp_c REAL,
                fan_rpm_max REAL
            );

            CREATE TABLE IF NOT EXISTS app_minute (
                ts INTEGER NOT NULL,
                app_id INTEGER NOT NULL,
                cpu_avg REAL NOT NULL,
                cpu_peak REAL NOT NULL,
                mem_avg INTEGER NOT NULL,
                mem_peak INTEGER NOT NULL,
                mem_end INTEGER NOT NULL,
                wakeups_avg REAL NOT NULL,
                disk_bytes INTEGER NOT NULL,
                proc_count INTEGER NOT NULL,
                PRIMARY KEY (ts, app_id)
            ) WITHOUT ROWID;
            DROP INDEX IF EXISTS idx_app_minute_ts;
            CREATE INDEX IF NOT EXISTS idx_app_minute_app ON app_minute(app_id, ts);

            CREATE TABLE IF NOT EXISTS system_hour (
                ts INTEGER PRIMARY KEY,
                cpu_avg REAL NOT NULL,
                cpu_user REAL NOT NULL,
                cpu_system REAL NOT NULL,
                cpu_peak REAL NOT NULL,
                mem_used INTEGER NOT NULL,
                mem_app INTEGER NOT NULL,
                mem_wired INTEGER NOT NULL,
                mem_compressed INTEGER NOT NULL,
                mem_physical INTEGER NOT NULL,
                swap_used INTEGER NOT NULL,
                mem_pressure_max INTEGER NOT NULL,
                gpu_pct REAL,
                disk_read_bps REAL NOT NULL,
                disk_write_bps REAL NOT NULL,
                net_in_bps REAL NOT NULL,
                net_out_bps REAL NOT NULL,
                power_watts REAL,
                battery_pct REAL,
                thermal_max INTEGER NOT NULL,
                minutes INTEGER NOT NULL,
                cpu_temp_c REAL,
                gpu_temp_c REAL,
                fan_rpm_max REAL
            );

            CREATE TABLE IF NOT EXISTS app_hour (
                ts INTEGER NOT NULL,
                app_id INTEGER NOT NULL,
                cpu_avg REAL NOT NULL,
                cpu_peak REAL NOT NULL,
                mem_avg INTEGER NOT NULL,
                mem_peak INTEGER NOT NULL,
                mem_end INTEGER NOT NULL,
                wakeups_avg REAL NOT NULL,
                disk_bytes INTEGER NOT NULL,
                minutes INTEGER NOT NULL,
                PRIMARY KEY (ts, app_id)
            ) WITHOUT ROWID;
            DROP INDEX IF EXISTS idx_app_hour_ts;
            CREATE INDEX IF NOT EXISTS idx_app_hour_app ON app_hour(app_id, ts);

            CREATE TABLE IF NOT EXISTS incidents (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                start_ts INTEGER NOT NULL,
                end_ts INTEGER NOT NULL,
                kind TEXT NOT NULL,
                severity TEXT NOT NULL,
                title TEXT NOT NULL,
                summary TEXT NOT NULL,
                peak_value REAL NOT NULL,
                primary_app_id INTEGER,
                details_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_incidents_start ON incidents(start_ts DESC);

            CREATE TABLE IF NOT EXISTS system_daily (
                day TEXT PRIMARY KEY,
                day_ts INTEGER NOT NULL,
                active_secs INTEGER NOT NULL,
                energy_wh REAL NOT NULL,
                power_avg_w REAL,
                power_peak_w REAL,
                cpu_avg REAL NOT NULL,
                gpu_avg REAL,
                disk_bytes INTEGER NOT NULL,
                net_bytes INTEGER NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    fn migrate(&self) -> Result<()> {
        self.create_base_tables()?;
        // NULL coverage identifies pre-interval rows. Do not rewrite old hour
        // averages as measured energy, component readings, or observed peaks.
        let tx = self.conn.unchecked_transaction()?;
        for table in ["system_hot", "system_minute", "system_hour", "system_daily"] {
            let columns: HashSet<String> = tx.prepare("SELECT name FROM pragma_table_info(?1)")?
                .query_map([table], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let add = |definition: &str| -> Result<()> {
                let name = definition.split_ascii_whitespace().next().unwrap();
                if !columns.contains(name) {
                    tx.execute(&format!("ALTER TABLE {table} ADD COLUMN {definition}"), [])
                        .with_context(|| format!("schema migration failed: {table}.{name}"))?;
                }
                Ok(())
            };
            if table != "system_daily" {
                for column in ["cpu_temp_c REAL", "gpu_temp_c REAL", "fan_rpm_max REAL"] {
                    add(column)?;
                }
            }
            if table == "system_hot" {
                for column in [
                    "dt_secs REAL", "carry_secs REAL", "cpu_power_watts REAL",
                    "gpu_power_watts REAL", "idle_secs INTEGER",
                    "physical_disk_available INTEGER", "pagefile_available INTEGER",
                ] {
                    add(column)?;
                }
                continue;
            }
            for column in [
                "active_secs REAL", "measured_secs REAL", "energy_wh REAL", "power_peak_w REAL",
                "peak_ts INTEGER", "cpu_wh REAL", "gpu_wh REAL", "idle_wh REAL", "active_wh REAL",
                "idle_secs REAL", "busy_secs REAL", "estimated_wh REAL", "estimated_secs REAL",
            ] {
                add(column)?;
            }
            if table != "system_daily" {
                add("pagefile_available INTEGER")?;
                add("disk_secs REAL")?;
            }
            if table == "system_hour" {
                add("day_parts TEXT")?;
                add("minute_mask INTEGER")?;
            }
            if table == "system_daily" && !columns.contains("peak_ts") {
                add("legacy_peak_avg_w REAL")?;
                tx.execute_batch(
                    "UPDATE system_daily SET legacy_peak_avg_w = power_peak_w, power_peak_w = NULL,
                         estimated_wh = energy_wh, measured_secs = 0,
                         estimated_secs = CASE WHEN power_avg_w > 0 THEN energy_wh*3600/power_avg_w
                                               WHEN power_avg_w = 0 THEN active_secs ELSE 0 END;",
                )?;
            }
        }
        tx.commit()?;
        self.migrate_recorder()?;
        self.migrate_profiles()?;
        Ok(())
    }

    fn load_app_cache(&mut self) -> Result<()> {
        let mut stmt = self.conn.prepare("SELECT app_id, app_key FROM apps")?;
        let rows = stmt.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))?;
        for r in rows {
            let (id, key) = r?;
            self.app_id_cache.insert(key, id);
        }
        Ok(())
    }

    pub fn ensure_app_id(
        &mut self,
        key: &str,
        name: &str,
        bundle_id: Option<&str>,
        bundle_path: Option<&str>,
        category: &str,
    ) -> Result<i64> {
        if let Some(&id) = self.app_id_cache.get(key) {
            return Ok(id);
        }
        self.conn.execute(
            "INSERT INTO apps (app_key, name, bundle_id, bundle_path, category)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(app_key) DO UPDATE SET name = excluded.name, bundle_id = COALESCE(excluded.bundle_id, apps.bundle_id), bundle_path = COALESCE(excluded.bundle_path, apps.bundle_path)",
            params![key, name, bundle_id, bundle_path, category],
        )?;
        let id: i64 = self.conn.query_row(
            "SELECT app_id FROM apps WHERE app_key = ?1",
            params![key],
            |row| row.get(0),
        )?;
        self.app_id_cache.insert(key.to_string(), id);
        Ok(id)
    }

    fn resolve_app_id_in_tx(
        tx: &rusqlite::Transaction<'_>,
        cache: &HashMap<String, i64>,
        pending: &mut HashMap<String, i64>,
        meta: AppMeta<'_>,
    ) -> Result<i64> {
        if let Some(&id) = cache.get(meta.key).or_else(|| pending.get(meta.key)) {
            return Ok(id);
        }
        tx.execute(
            "INSERT INTO apps (app_key, name, bundle_id, bundle_path, category)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(app_key) DO UPDATE SET name = excluded.name, bundle_id = COALESCE(excluded.bundle_id, apps.bundle_id), bundle_path = COALESCE(excluded.bundle_path, apps.bundle_path)",
            params![meta.key, meta.name, meta.bundle_id, meta.bundle_path, meta.category],
        )?;
        let id: i64 = tx.query_row(
            "SELECT app_id FROM apps WHERE app_key = ?1",
            params![meta.key],
            |row| row.get(0),
        )?;
        pending.insert(meta.key.to_string(), id);
        Ok(id)
    }

    /// Compatibility entry point for callers with only wall timestamps.
    pub fn write_hot(&mut self, host: &HostTelemetry, top_groups: &[&AppGroup]) -> Result<()> {
        let dt = self.last_hot_ts.map_or(0, |prev| host.ts.saturating_sub(prev));
        self.write_hot_with_interval(host, top_groups, dt as f64)
    }

    /// Every system sample carries its monotonic interval. Top apps may have a
    /// slower cadence; never infer a system duration from the app rows.
    pub fn write_hot_with_interval(
        &mut self, host: &HostTelemetry, top_groups: &[&AppGroup], dt_secs: f64,
    ) -> Result<()> {
        if self.last_hot_ts.is_some_and(|ts| host.ts <= ts) {
            return Ok(());
        }
        let (prev, current) = EnergyTotals::split_sample(host, self.last_hot_ts, dt_secs);
        let cores_compact: Vec<u8> = host
            .per_core
            .iter()
            .map(|c| c.total.clamp(0.0, 100.0).round() as u8)
            .collect();
        let cores_json = serde_json::to_string(&cores_compact).unwrap_or_else(|_| "[]".into());

        let fan_max = host
            .fans
            .iter()
            .map(|f| f.rpm)
            .filter(|v| v.is_finite())
            .reduce(f64::max);

        let tx = self.conn.transaction()?;
        let mut pending_cache: HashMap<String, i64> = HashMap::new();
        let mut resolved_ids: Vec<(i64, &AppGroup)> = Vec::with_capacity(top_groups.len());
        for g in top_groups {
            let id = Self::resolve_app_id_in_tx(
                &tx,
                &self.app_id_cache,
                &mut pending_cache,
                AppMeta {
                    key: &g.key,
                    name: &g.name,
                    bundle_id: g.bundle_id.as_deref(),
                    bundle_path: g.bundle_path.as_deref(),
                    category: &g.category,
                },
            )?;
            resolved_ids.push((id, *g));
        }

        tx.execute(
            "INSERT OR REPLACE INTO system_hot (
                ts, cpu_total, cpu_user, cpu_system,
                mem_used, mem_app, mem_wired, mem_compressed, mem_cached, mem_physical,
                swap_used, mem_pressure, gpu_pct, gpu_mem,
                disk_read_bps, disk_write_bps, net_in_bps, net_out_bps,
                power_watts, battery_pct, charging, thermal, load_1m, cores_json,
                cpu_temp_c, gpu_temp_c, fan_rpm_max,
                dt_secs, carry_secs, cpu_power_watts, gpu_power_watts, idle_secs,
                physical_disk_available, pagefile_available
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24,
                ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34
            )",
            params![
                host.ts,
                host.cpu_total,
                host.cpu_user,
                host.cpu_system,
                host.mem_used as i64,
                host.mem_app as i64,
                host.mem_wired as i64,
                host.mem_compressed as i64,
                host.mem_cached as i64,
                host.mem_physical as i64,
                host.swap_used as i64,
                host.mem_pressure,
                host.gpu_pct,
                host.gpu_mem.map(|v| v as i64),
                host.disk_read_bps,
                host.disk_write_bps,
                host.net_in_bps,
                host.net_out_bps,
                watts(host.power_watts),
                host.battery_pct,
                host.charging.map(|b| if b { 1 } else { 0 }),
                host.thermal_level,
                host.load_1m,
                cores_json,
                host.cpu_temp_c,
                host.gpu_temp_c,
                fan_max,
                prev.active_secs + current.active_secs,
                prev.active_secs,
                watts(host.cpu_power_watts),
                watts(host.gpu_power_watts),
                host.idle_secs,
                host.physical_disk_available,
                host.pagefile_available
            ],
        )?;

        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO app_hot (ts, app_id, cpu, mem, has_rss, wakeups, disk_bps, proc_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for (app_id, g) in resolved_ids {
                stmt.execute(params![
                    host.ts,
                    app_id,
                    g.cpu_30s,
                    g.mem_bytes as i64,
                    if g.has_rss { 1 } else { 0 },
                    g.wakeups_per_sec,
                    g.disk_read_bps + g.disk_write_bps,
                    g.process_count as i64
                ])?;
            }
        }
        tx.commit()?;
        self.last_hot_ts = Some(host.ts);
        self.app_id_cache.extend(pending_cache);
        Ok(())
    }

    pub fn write_minute(&mut self, sys: &MinuteSystemRow, apps: &[MinuteAppRow]) -> Result<()> {
        let tx = self.conn.transaction()?;
        let mut pending_cache: HashMap<String, i64> = HashMap::new();
        let mut resolved: Vec<(i64, &MinuteAppRow)> = Vec::with_capacity(apps.len());
        for a in apps {
            let id = Self::resolve_app_id_in_tx(
                &tx,
                &self.app_id_cache,
                &mut pending_cache,
                AppMeta {
                    key: &a.app_key,
                    name: &a.name,
                    bundle_id: a.bundle_id.as_deref(),
                    bundle_path: a.bundle_path.as_deref(),
                    category: &a.category,
                },
            )?;
            resolved.push((id, a));
        }

        tx.execute(
            "INSERT OR REPLACE INTO system_minute (
                ts, cpu_avg, cpu_user, cpu_system, cpu_peak,
                mem_used, mem_app, mem_wired, mem_compressed, mem_cached, mem_physical,
                swap_used, mem_pressure_max, gpu_pct,
                disk_read_bps, disk_write_bps, net_in_bps, net_out_bps,
                power_watts, battery_pct, thermal_max, load_1m, sample_count,
                cpu_temp_c, gpu_temp_c, fan_rpm_max
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
                ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23,
                ?24, ?25, ?26
            )",
            params![
                sys.ts,
                sys.cpu_avg,
                sys.cpu_user,
                sys.cpu_system,
                sys.cpu_peak,
                sys.mem_used as i64,
                sys.mem_app as i64,
                sys.mem_wired as i64,
                sys.mem_compressed as i64,
                sys.mem_cached as i64,
                sys.mem_physical as i64,
                sys.swap_used as i64,
                sys.mem_pressure_max,
                sys.gpu_pct,
                sys.disk_read_bps,
                sys.disk_write_bps,
                sys.net_in_bps,
                sys.net_out_bps,
                sys.power_watts,
                sys.battery_pct,
                sys.thermal_max,
                sys.load_1m,
                sys.sample_count as i64,
                sys.cpu_temp_c,
                sys.gpu_temp_c,
                sys.fan_rpm_max
            ],
        )?;

        // A restart can produce two partial flushes for the same minute. The
        // retained hot rows then contain more samples than this process saw.
        let hot_count: u32 = tx.query_row(
            "SELECT count(*) FROM system_hot WHERE ts>=?1 AND ts<?1+60 AND dt_secs IS NOT NULL",
            [sys.ts], |r| r.get(0),
        )?;
        if hot_count > sys.sample_count {
            let mut hot = hot_minutes(&tx, sys.ts, sys.ts + 60)?;
            let full = hot.remove(&sys.ts).context("missing retained partial minute")?;
            store_usage(&tx, "system_minute", sys.ts, &full.usage)?;
            tx.execute("UPDATE system_minute SET sample_count=?2 WHERE ts=?1", params![sys.ts, full.count])?;
        } else {
            store_energy(&tx, "system_minute", sys.ts, &sys.energy, sys.disk_secs)?;
        }

        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO app_minute (
                    ts, app_id, cpu_avg, cpu_peak, mem_avg, mem_peak, mem_end,
                    wakeups_avg, disk_bytes, proc_count
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            for (app_id, a) in resolved {
                stmt.execute(params![
                    sys.ts,
                    app_id,
                    a.cpu_avg,
                    a.cpu_peak,
                    a.mem_avg as i64,
                    a.mem_peak as i64,
                    a.mem_end as i64,
                    a.wakeups_avg,
                    a.disk_bytes as i64,
                    a.proc_count as i64
                ])?;
            }
        }
        tx.commit()?;
        self.app_id_cache.extend(pending_cache);
        Ok(())
    }

    pub fn rollup_hour(&mut self, hour_start_ts: i64) -> Result<()> {
        let hour_end_ts = hour_start_ts + 3600;
        let tx = self.conn.transaction()?;
        recover_hot_minutes(&tx, hour_end_ts)?;
        let mut hour = Usage::default();
        let mut days = BTreeMap::<String, Usage>::new();
        let mut count = 0;
        let mut minute_mask = 0_i64;
        visit_buckets(&tx, false, hour_start_ts, hour_end_ts - 1, |ts, b| {
            minute_mask |= 1_i64 << ((ts - hour_start_ts) / 60);
            hour.merge(&b.usage);
            days.entry(b.day).or_default().merge(&b.usage);
            count += 1;
            Ok(())
        })?;
        let previous: i64 = tx.query_row(
            "SELECT COALESCE(MAX(minutes),0) FROM system_hour WHERE ts=?1",
            [hour_start_ts], |r| r.get(0),
        )?;
        if count == 0 || count < previous {
            // A partially pruned minute tier must not truncate permanent history.
            tx.commit()?;
            return Ok(());
        }
        tx.execute(
            "INSERT OR REPLACE INTO system_hour (
                ts, cpu_avg, cpu_user, cpu_system, cpu_peak,
                mem_used, mem_app, mem_wired, mem_compressed, mem_physical,
                swap_used, mem_pressure_max, gpu_pct,
                disk_read_bps, disk_write_bps, net_in_bps, net_out_bps,
                power_watts, battery_pct, thermal_max, minutes,
                cpu_temp_c, gpu_temp_c, fan_rpm_max, minute_mask
            )
            SELECT
                ?1,
                AVG(cpu_avg), AVG(cpu_user), AVG(cpu_system), MAX(cpu_peak),
                CAST(AVG(mem_used) AS INTEGER), CAST(AVG(mem_app) AS INTEGER),
                CAST(AVG(mem_wired) AS INTEGER), CAST(AVG(mem_compressed) AS INTEGER),
                MAX(mem_physical), MAX(swap_used), MAX(mem_pressure_max),
                AVG(gpu_pct), AVG(disk_read_bps), AVG(disk_write_bps),
                AVG(net_in_bps), AVG(net_out_bps), NULL,
                AVG(battery_pct), MAX(thermal_max), COUNT(*),
                AVG(cpu_temp_c), AVG(gpu_temp_c), MAX(fan_rpm_max), ?3
            FROM system_minute
            WHERE ts >= ?1 AND ts < ?2
            HAVING COUNT(*) > 0",
            params![hour_start_ts, hour_end_ts, minute_mask],
        )?;

        store_usage(&tx, "system_hour", hour_start_ts, &hour)?;
        let hour_day: String = tx.query_row(
            "SELECT date(?1,'unixepoch','localtime')", [hour_start_ts], |r| r.get(0),
        )?;
        if days.len() > 1 || !days.contains_key(&hour_day) {
            tx.execute(
                "UPDATE system_hour SET day_parts=?2 WHERE ts=?1",
                params![hour_start_ts, serde_json::to_string(&days)?],
            )?;
        }

        tx.execute(
            "INSERT OR REPLACE INTO app_hour (
                ts, app_id, cpu_avg, cpu_peak, mem_avg, mem_peak, mem_end,
                wakeups_avg, disk_bytes, minutes
            )
            SELECT
                ?1,
                m.app_id,
                AVG(m.cpu_avg), MAX(m.cpu_peak),
                CAST(AVG(m.mem_avg) AS INTEGER), MAX(m.mem_peak),
                COALESCE(
                    (SELECT m2.mem_end FROM app_minute m2
                     WHERE m2.app_id = m.app_id AND m2.ts >= ?1 AND m2.ts < ?2
                     ORDER BY m2.ts DESC LIMIT 1),
                    MAX(m.mem_end)
                ),
                AVG(m.wakeups_avg), SUM(m.disk_bytes), COUNT(*)
            FROM app_minute m
            WHERE m.ts >= ?1 AND m.ts < ?2
            GROUP BY m.app_id",
            params![hour_start_ts, hour_end_ts],
        )?;
        // A crash between two commits must not leave an archived hour missing
        // from system_daily. Read only the surrounding days (including DST),
        // not the entire permanent history on every hourly promotion.
        let mut affected = usage_by_day(
            &tx, hour_start_ts - 2 * 86_400, hour_end_ts + 2 * 86_400, false,
        )?;
        affected.retain(|day, _| days.contains_key(day));
        Self::store_days(&tx, affected)?;
        tx.commit()?;
        Ok(())
    }

    /// Backfills any completed hours present in `system_minute` that are not yet in `system_hour`.
    pub fn rollup_pending_hours(&mut self, current_hour_ts: i64) -> Result<usize> {
        let tx = self.conn.transaction()?;
        recover_hot_minutes(&tx, current_hour_ts)?;
        tx.commit()?;
        let missing_hours: Vec<i64> = {
            let mut stmt = self.conn.prepare(
                "SELECT DISTINCT (ts / 3600) * 3600 AS h
                 FROM system_minute
                 WHERE ts < ?1
                 EXCEPT
                 SELECT ts FROM system_hour
                 ORDER BY h ASC",
            )?;
            let rows = stmt.query_map(params![current_hour_ts], |r| r.get::<_, i64>(0))?;
            let mut out = Vec::new();
            for item in rows {
                out.push(item?);
            }
            out
        };
        for h in &missing_hours {
            self.rollup_hour(*h)?;
        }
        Ok(missing_hours.len())
    }

    /// Materializes permanent daily energy & usage summaries from permanent `system_hour` rows.
    pub fn rollup_daily(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        let days = usage_by_day(&tx, i64::MIN, i64::MAX, false)?;
        Self::store_days(&tx, days)?;
        tx.commit()?;
        Ok(())
    }

    fn store_days(tx: &Connection, days: BTreeMap<String, Usage>) -> Result<()> {
        for (day, usage) in days {
            let d = usage.day(day);
            tx.execute(
                "INSERT INTO system_daily (
                    day, day_ts, active_secs, energy_wh, power_avg_w, power_peak_w,
                    cpu_avg, gpu_avg, disk_bytes, net_bytes, peak_ts, cpu_wh, gpu_wh,
                    idle_wh, active_wh, measured_secs, idle_secs, busy_secs, estimated_wh, estimated_secs
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20)
                 ON CONFLICT(day) DO UPDATE SET
                    day_ts=?2, active_secs=?3, energy_wh=?4, power_avg_w=?5, power_peak_w=?6,
                    cpu_avg=?7, gpu_avg=?8, disk_bytes=?9, net_bytes=?10, peak_ts=?11, cpu_wh=?12,
                    gpu_wh=?13, idle_wh=?14, active_wh=?15, measured_secs=?16, idle_secs=?17,
                    busy_secs=?18, estimated_wh=?19, estimated_secs=?20",
                params![d.day, d.day_ts, d.active_secs, d.energy_wh, d.power_avg_w, d.power_peak_w,
                        d.cpu_avg, d.gpu_avg, d.disk_bytes, d.net_bytes, d.peak_ts, d.cpu_wh, d.gpu_wh,
                        d.idle_wh, d.active_wh, d.measured_secs, d.idle_secs, d.busy_secs,
                        d.estimated_wh, d.estimated_secs],
            )?;
        }
        Ok(())
    }

    pub fn insert_incident(&mut self, inc: &IncidentRecord) -> Result<i64> {
        let tx = self.conn.transaction()?;
        let mut pending_cache: HashMap<String, i64> = HashMap::new();
        let app_id = if let (Some(key), Some(name)) = (&inc.primary_app_key, &inc.primary_app_name) {
            Some(Self::resolve_app_id_in_tx(
                &tx,
                &self.app_id_cache,
                &mut pending_cache,
                AppMeta {
                    key,
                    name,
                    bundle_id: None,
                    bundle_path: None,
                    category: "application",
                },
            )?)
        } else {
            None
        };
        tx.execute(
            "INSERT INTO incidents (
                start_ts, end_ts, kind, severity, title, summary, peak_value, primary_app_id, details_json
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                inc.start_ts,
                inc.end_ts,
                inc.kind,
                inc.severity,
                inc.title,
                inc.summary,
                inc.peak_value,
                app_id,
                inc.details_json
            ],
        )?;
        let row_id = tx.last_insert_rowid();
        tx.commit()?;
        self.app_id_cache.extend(pending_cache);
        Ok(row_id)
    }

    pub fn prune(&mut self, now_ts: i64) -> Result<()> {
        // Ensure all completed hours are permanently archived before pruning minute rows;
        // abort pruning if rollup fails so minute history is never lost.
        let current_hour = (now_ts / 3600) * 3600;
        self.rollup_pending_hours(current_hour)?;

        let tx = self.conn.transaction()?;
        recover_hot_minutes(&tx, now_ts.div_euclid(60) * 60)?;
        tx.execute("DELETE FROM system_hot WHERE ts < ?1", params![now_ts - HOT_RETENTION_SECS])?;
        tx.execute("DELETE FROM app_hot WHERE ts < ?1", params![now_ts - HOT_RETENTION_SECS])?;
        tx.execute("DELETE FROM system_minute WHERE ts < ?1", params![now_ts - MINUTE_RETENTION_SECS])?;
        tx.execute("DELETE FROM app_minute WHERE ts < ?1", params![now_ts - MINUTE_RETENTION_SECS])?;
        // Permanent retention: `system_hour`, `app_hour`, `system_daily`, and `incidents` never expire.
        tx.execute(
            "DELETE FROM apps
             WHERE app_id NOT IN (
                 SELECT DISTINCT app_id FROM app_hot
                 UNION
                 SELECT DISTINCT app_id FROM app_minute
                 UNION
                 SELECT DISTINCT app_id FROM app_hour
                 UNION
                 SELECT DISTINCT primary_app_id FROM incidents WHERE primary_app_id IS NOT NULL
             )",
            [],
        )?;
        tx.commit()?;

        let mut stmt = self.conn.prepare("SELECT app_id FROM apps")?;
        let live_ids: HashSet<i64> = stmt
            .query_map([], |r| r.get::<_, i64>(0))?
            .filter_map(std::result::Result::ok)
            .collect();
        self.app_id_cache.retain(|_, id| live_ids.contains(id));

        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
        Ok(())
    }

    // MARK: - Read Queries (used by CLI & Daemon health)

    pub fn query_stats(&self) -> DbStats {
        let mut wal_path = OsString::from(self.path.as_os_str());
        wal_path.push("-wal");
        let size_bytes = std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0)
            + std::fs::metadata(PathBuf::from(wal_path))
                .map(|m| m.len())
                .unwrap_or(0);
        let count = |table: &str| -> u64 {
            self.conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get::<_, i64>(0))
                .unwrap_or(0) as u64
        };
        DbStats {
            size_bytes,
            hot_rows: count("system_hot"),
            minute_rows: count("system_minute"),
            hour_rows: count("system_hour"),
            incident_count: count("incidents"),
        }
    }

    pub fn query_recent_incidents(&self, since_ts: i64, limit: i64) -> Result<Vec<IncidentRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT i.id, i.start_ts, i.end_ts, i.kind, i.severity, i.title, i.summary,
                    i.peak_value, a.app_key, a.name, i.details_json
             FROM incidents i
             LEFT JOIN apps a ON a.app_id = i.primary_app_id
             WHERE i.end_ts >= ?1
             ORDER BY i.start_ts DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![since_ts, limit], |r| {
            Ok(IncidentRecord {
                id: r.get(0)?,
                start_ts: r.get(1)?,
                end_ts: r.get(2)?,
                kind: r.get(3)?,
                severity: r.get(4)?,
                title: r.get(5)?,
                summary: r.get(6)?,
                peak_value: r.get(7)?,
                primary_app_key: r.get(8)?,
                primary_app_name: r.get(9)?,
                details_json: r.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn query_timeline(&self, from_ts: i64, to_ts: i64, max_points: i64) -> Result<Vec<TimelinePoint>> {
        let span = (to_ts - from_ts).max(1);
        let prefer_hot = span <= 20 * 60;
        let prefer_hour = span > 48 * 3600;

        if prefer_hot {
            let hot = self.query_timeline_tier("system_hot", from_ts, to_ts, max_points, 5)?;
            if hot.len() >= 2 {
                return Ok(hot);
            }
            let mins = self.query_timeline_tier("system_minute", from_ts, to_ts, max_points, 60)?;
            if !mins.is_empty() {
                return Ok(mins);
            }
            if !hot.is_empty() {
                return Ok(hot);
            }
            return self.query_timeline_tier("system_hour", from_ts, to_ts, max_points, 3600);
        }
        if prefer_hour {
            let pts = self.query_timeline_tier("system_hour", from_ts, to_ts, max_points, 3600)?;
            if pts.len() >= 2 {
                return Ok(pts);
            }
        }
        let pts = self.query_timeline_tier("system_minute", from_ts, to_ts, max_points, 60)?;
        if pts.len() >= 2 {
            return Ok(pts);
        }
        let hot = self.query_timeline_tier("system_hot", from_ts, to_ts, max_points, 5)?;
        if !hot.is_empty() {
            return Ok(hot);
        }
        Ok(pts)
    }

    fn query_timeline_tier(
        &self,
        table: &str,
        from_ts: i64,
        to_ts: i64,
        max_points: i64,
        min_bucket: i64,
    ) -> Result<Vec<TimelinePoint>> {
        let span = (to_ts - from_ts).max(1);
        let bucket = (span / max_points.max(20)).max(min_bucket);

        let (cpu, pressure, thermal, disk) = match table {
            "system_hot" => ("cpu_total", "mem_pressure", "thermal", "physical_disk_available"),
            "system_minute" | "system_hour" => (
                "cpu_avg", "mem_pressure_max", "thermal_max",
                "CASE WHEN COALESCE(estimated_secs, 0) = 0 THEN disk_secs > 0 END",
            ),
            _ => unreachable!("unknown timeline tier"),
        };
        let flags = if self.conn.prepare(&format!("SELECT * FROM {table} LIMIT 0"))?
            .column_index("pagefile_available").is_ok() {
            // Never combine an old Windows counter and a physical one in a chart point.
            format!("CASE WHEN COUNT(pagefile_available)=COUNT(*) THEN MIN(pagefile_available) END,
                     CASE WHEN COUNT({disk})=COUNT(*) THEN MIN({disk}) END")
        } else {
            "NULL, NULL".to_string()
        };
        let sql = format!("SELECT (ts / ?1) * ?1 AS b,
                AVG({cpu}), AVG(cpu_user), AVG(cpu_system),
                CAST(AVG(mem_used) AS INTEGER), CAST(AVG(mem_app) AS INTEGER),
                CAST(AVG(mem_wired) AS INTEGER), CAST(AVG(mem_compressed) AS INTEGER),
                MAX(mem_physical), MAX(swap_used), MAX({pressure}),
                AVG(gpu_pct), AVG(disk_read_bps), AVG(disk_write_bps),
                AVG(net_in_bps), AVG(net_out_bps), AVG(power_watts), AVG(battery_pct),
                AVG(cpu_temp_c), AVG(gpu_temp_c), MAX(fan_rpm_max), MAX({thermal}), {flags}
            FROM {table} WHERE ts BETWEEN ?2 AND ?3 GROUP BY b ORDER BY b");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![bucket, from_ts, to_ts], |r| {
            Ok(TimelinePoint {
                ts: r.get(0)?,
                cpu_total: r.get(1)?,
                cpu_user: r.get(2)?,
                cpu_system: r.get(3)?,
                mem_used: r.get::<_, i64>(4)?.max(0) as u64,
                mem_app: r.get::<_, i64>(5)?.max(0) as u64,
                mem_wired: r.get::<_, i64>(6)?.max(0) as u64,
                mem_compressed: r.get::<_, i64>(7)?.max(0) as u64,
                mem_physical: r.get::<_, i64>(8)?.max(0) as u64,
                swap_used: r.get::<_, i64>(9)?.max(0) as u64,
                mem_pressure: r.get(10)?,
                gpu_pct: r.get(11)?,
                disk_read_bps: r.get(12)?,
                disk_write_bps: r.get(13)?,
                net_in_bps: r.get(14)?,
                net_out_bps: r.get(15)?,
                power_watts: r.get(16)?,
                battery_pct: r.get(17)?,
                cpu_temp_c: r.get(18)?,
                gpu_temp_c: r.get(19)?,
                fan_rpm_max: r.get(20)?,
                thermal_level: r.get(21)?,
                pagefile_available: r.get(22)?,
                physical_disk_available: r.get(23)?,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn query_range_top_apps(&self, from_ts: i64, to_ts: i64, limit: i64) -> Result<Vec<RangeAppSummary>> {
        let span = (to_ts - from_ts).max(1);
        if span <= 20 * 60 {
            let hot = self.query_range_top_apps_tier("app_hot", from_ts, to_ts, limit)?;
            if !hot.is_empty() {
                return Ok(hot);
            }
            let mins = self.query_range_top_apps_tier("app_minute", from_ts, to_ts, limit)?;
            if !mins.is_empty() {
                return Ok(mins);
            }
            return self.query_range_top_apps_tier("app_hour", from_ts, to_ts, limit);
        }
        if span > 48 * 3600 {
            let res = self.query_range_top_apps_tier("app_hour", from_ts, to_ts, limit)?;
            if !res.is_empty() {
                return Ok(res);
            }
        }
        let res = self.query_range_top_apps_tier("app_minute", from_ts, to_ts, limit)?;
        if !res.is_empty() {
            return Ok(res);
        }
        self.query_range_top_apps_tier("app_hot", from_ts, to_ts, limit)
    }

    fn query_range_top_apps_tier(
        &self,
        table: &str,
        from_ts: i64,
        to_ts: i64,
        limit: i64,
    ) -> Result<Vec<RangeAppSummary>> {
        let sql = match table {
            "app_hot" => {
                "SELECT a.app_key, a.name, a.bundle_path, a.category,
                        AVG(h.cpu), MAX(h.cpu), CAST(AVG(h.mem) AS INTEGER), MAX(h.mem),
                        AVG(h.wakeups), CAST(SUM(h.disk_bps * 5) AS INTEGER), COUNT(*)
                 FROM app_hot h
                 JOIN apps a ON a.app_id = h.app_id
                 WHERE h.ts BETWEEN ?1 AND ?2
                 GROUP BY h.app_id
                 ORDER BY AVG(h.cpu) DESC
                 LIMIT ?3"
            }
            "app_hour" => {
                "SELECT a.app_key, a.name, a.bundle_path, a.category,
                        AVG(h.cpu_avg), MAX(h.cpu_peak), CAST(AVG(h.mem_avg) AS INTEGER), MAX(h.mem_peak),
                        AVG(h.wakeups_avg), SUM(h.disk_bytes), SUM(h.minutes)
                 FROM app_hour h
                 JOIN apps a ON a.app_id = h.app_id
                 WHERE h.ts BETWEEN ?1 AND ?2
                 GROUP BY h.app_id
                 ORDER BY AVG(h.cpu_avg) DESC
                 LIMIT ?3"
            }
            _ => {
                "SELECT a.app_key, a.name, a.bundle_path, a.category,
                        AVG(m.cpu_avg), MAX(m.cpu_peak), CAST(AVG(m.mem_avg) AS INTEGER), MAX(m.mem_peak),
                        AVG(m.wakeups_avg), SUM(m.disk_bytes), COUNT(*)
                 FROM app_minute m
                 JOIN apps a ON a.app_id = m.app_id
                 WHERE m.ts BETWEEN ?1 AND ?2
                 GROUP BY m.app_id
                 ORDER BY AVG(m.cpu_avg) DESC
                 LIMIT ?3"
            }
        };

        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params![from_ts, to_ts, limit], |r| {
            Ok(RangeAppSummary {
                app_key: r.get(0)?,
                name: r.get(1)?,
                bundle_path: r.get(2)?,
                category: r.get(3)?,
                cpu_avg: r.get(4)?,
                cpu_peak: r.get(5)?,
                mem_avg: r.get::<_, i64>(6)?.max(0) as u64,
                mem_peak: r.get::<_, i64>(7)?.max(0) as u64,
                wakeups_avg: r.get(8)?,
                disk_bytes: r.get::<_, i64>(9)?.max(0) as u64,
                sample_count: r.get::<_, i64>(10)?.max(0) as u32,
            })
        })?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item?);
        }
        Ok(out)
    }

    pub fn query_memory_growth(&self, from_ts: i64, to_ts: i64, limit: usize) -> Result<Vec<MemoryGrowthEntry>> {
        let span = (to_ts - from_ts).max(1);
        if span <= 20 * 60 {
            let hot = self.query_memory_growth_tier("app_hot", from_ts, to_ts, limit)?;
            if !hot.is_empty() {
                return Ok(hot);
            }
            let min_res = self.query_memory_growth_tier("app_minute", from_ts, to_ts, limit)?;
            if !min_res.is_empty() {
                return Ok(min_res);
            }
            return self.query_memory_growth_tier("app_hour", from_ts, to_ts, limit);
        }
        if span > MINUTE_RETENTION_SECS {
            let hour_res = self.query_memory_growth_tier("app_hour", from_ts, to_ts, limit)?;
            if !hour_res.is_empty() {
                return Ok(hour_res);
            }
        }
        let min_res = self.query_memory_growth_tier("app_minute", from_ts, to_ts, limit)?;
        if !min_res.is_empty() {
            return Ok(min_res);
        }
        let hour_res = self.query_memory_growth_tier("app_hour", from_ts, to_ts, limit)?;
        if !hour_res.is_empty() {
            return Ok(hour_res);
        }
        self.query_memory_growth_tier("app_hot", from_ts, to_ts, limit)
    }

    fn query_memory_growth_tier(
        &self,
        table: &str,
        from_ts: i64,
        to_ts: i64,
        limit: usize,
    ) -> Result<Vec<MemoryGrowthEntry>> {
        let sql = match table {
            "app_hot" => {
                "SELECT a.app_key, a.name, a.bundle_path, a.category, h.ts, h.mem
                 FROM app_hot h
                 JOIN apps a ON a.app_id = h.app_id
                 WHERE h.ts BETWEEN ?1 AND ?2
                 ORDER BY a.app_id, h.ts ASC"
            }
            "app_hour" => {
                "SELECT a.app_key, a.name, a.bundle_path, a.category, h.ts, h.mem_end
                 FROM app_hour h
                 JOIN apps a ON a.app_id = h.app_id
                 WHERE h.ts BETWEEN ?1 AND ?2
                 ORDER BY a.app_id, h.ts ASC"
            }
            _ => {
                "SELECT a.app_key, a.name, a.bundle_path, a.category, m.ts, m.mem_end
                 FROM app_minute m
                 JOIN apps a ON a.app_id = m.app_id
                 WHERE m.ts BETWEEN ?1 AND ?2
                 ORDER BY a.app_id, m.ts ASC"
            }
        };

        let mut stmt = self.conn.prepare(sql)?;
        let mut grouped: HashMap<String, (String, Option<String>, String, Vec<u64>)> = HashMap::new();
        let rows = stmt.query_map(params![from_ts, to_ts], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(5)?.max(0) as u64,
            ))
        })?;

        for row in rows {
            let (key, name, path, cat, mem) = row?;
            let entry = grouped.entry(key).or_insert_with(|| (name, path, cat, Vec::new()));
            entry.3.push(mem);
        }

        let mut results: Vec<MemoryGrowthEntry> = grouped
            .into_iter()
            .filter_map(|(key, (name, path, cat, pts))| {
                if pts.len() < 2 {
                    return None;
                }
                let start = *pts.first()?;
                let end = *pts.last()?;
                let peak = *pts.iter().max()?;
                let delta = end as i64 - start as i64;
                let growth_ratio = if delta <= 0 {
                    0.0
                } else {
                    let non_dec = pts.windows(2).filter(|w| w[1] >= w[0]).count();
                    non_dec as f64 / (pts.len() - 1) as f64
                };
                let stride = (pts.len() / 24).max(1);
                let sampled: Vec<u64> = pts.iter().step_by(stride).copied().collect();
                Some(MemoryGrowthEntry {
                    app_key: key,
                    name,
                    bundle_path: path,
                    category: cat,
                    start_bytes: start,
                    end_bytes: end,
                    peak_bytes: peak,
                    delta_bytes: delta,
                    growth_ratio,
                    sample_points: sampled,
                })
            })
            .collect();

        results.sort_by_key(|a| std::cmp::Reverse(a.delta_bytes));
        results.truncate(limit);
        Ok(results)
    }

    pub fn query_window_totals(&self, from_ts: i64, to_ts: i64) -> Result<WindowTotals> {
        // All tiers must come from the same SQLite snapshot while the daemon
        // is flushing a minute, promoting an hour, or pruning old samples.
        let tx = self.conn.unchecked_transaction()?;
        let days = usage_by_day(&tx, from_ts, to_ts, true)?;
        tx.commit()?;
        let mut u = Usage::default();
        for day in days.values() {
            u.merge(day);
        }
        Ok(WindowTotals {
            disk_read_bytes: u.disk_read.round() as u64,
            disk_write_bytes: u.disk_write.round() as u64,
            net_in_bytes: u.net_in.round() as u64,
            net_out_bytes: u.net_out.round() as u64,
            energy_wh: u.energy.energy_wh,
            peak_cpu_temp_c: u.cpu_temp,
            peak_gpu_temp_c: u.gpu_temp,
            peak_fan_rpm: u.fan,
            peak_power_watts: u.energy.power_peak_w,
        })
    }

    /// Queries the permanent, non-expiring energy ledger across all recorded history
    /// (seamless union of permanent `system_hour` + unrolled `system_minute` + unrolled `system_hot`).
    pub fn query_energy_ledger(&self, recent_days: usize, now_ts: i64) -> Result<EnergyLedger> {
        let (today_str, month_str, year_str): (String, String, String) = self.conn.query_row(
            "SELECT date(?1, 'unixepoch', 'localtime'),
                    strftime('%Y-%m', ?1, 'unixepoch', 'localtime'),
                    strftime('%Y', ?1, 'unixepoch', 'localtime')",
            params![now_ts],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;

        let tx = self.conn.unchecked_transaction()?;
        let days = usage_by_day(&tx, i64::MIN, i64::MAX, true)?;
        tx.commit()?;
        let mut all_days: Vec<_> = days.into_iter().map(|(day, usage)| usage.day(day)).collect();

        let mut ledger = EnergyLedger::default();
        let mut month_map = BTreeMap::<String, MonthlyEnergyRow>::new();

        for d in &all_days {
            ledger.all_time_wh += d.energy_wh;
            ledger.all_time_active_secs = ledger.all_time_active_secs.saturating_add(d.active_secs);
            if ledger.first_record_ts.is_none() {
                ledger.first_record_ts = Some(d.day_ts);
            }
            ledger.all_time_measured_secs += d.measured_secs;
            ledger.all_time_estimated_secs += d.estimated_secs;
            ledger.all_time_estimated_wh += d.estimated_wh;
            take_peak(&mut ledger.peak_power_watts, &mut ledger.peak_ts, d.power_peak_w, d.peak_ts);
            if d.day == today_str {
                ledger.today_wh += d.energy_wh;
                ledger.today_active_secs = ledger.today_active_secs.saturating_add(d.active_secs);
            }
            if d.day.starts_with(&month_str) {
                ledger.month_wh += d.energy_wh;
                ledger.month_active_secs = ledger.month_active_secs.saturating_add(d.active_secs);
            }
            if d.day.starts_with(&year_str) {
                ledger.year_wh += d.energy_wh;
                ledger.year_active_secs = ledger.year_active_secs.saturating_add(d.active_secs);
            }

            let m_key = if d.day.len() >= 7 {
                d.day[..7].to_string()
            } else {
                d.day.clone()
            };
            month_map.entry(m_key.clone()).or_insert_with(|| MonthlyEnergyRow {
                month: m_key,
                ..Default::default()
            }).add_day(d);
        }

        let keep = recent_days.max(1);
        if all_days.len() > keep {
            ledger.daily = all_days.split_off(all_days.len() - keep);
        } else {
            ledger.daily = all_days;
        }
        ledger.monthly = month_map.into_values().collect();

        Ok(ledger)
    }
}

#[cfg(test)]
mod energy_tests {
    use super::*;
    use crate::tests::sample_host;

    const HOUR: i64 = 1_760_000_400;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    #[test]
    fn read_only_v14_and_repeated_migration_preserve_estimates_not_fake_peaks() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "osko-energy-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos(),
        ));
        std::fs::create_dir(&dir)?;
        let path = dir.join("old.sqlite");
        {
            let old = TelemetryDb {
                conn: Connection::open(&path)?,
                path: path.clone(),
                app_id_cache: HashMap::new(),
                last_hot_ts: None,
            };
            old.create_base_tables()?;
            old.conn.execute(
                "INSERT INTO system_hour VALUES(
                    ?1, 20, 15, 5, 30, 10, 9, 1, 0, 20, 0, 1, NULL,
                    15, 0, 0, 0, 240, NULL, 0, 15, NULL, NULL, NULL)", [HOUR],
            )?;
            old.conn.execute(
                "INSERT INTO system_daily VALUES(date(?1,'unixepoch','localtime'),
                    ?1,900,60,240,240,20,NULL,13500,0)", [HOUR],
            )?;
        }
        let check = |db: &TelemetryDb| -> Result<()> {
            let ledger = db.query_energy_ledger(30, HOUR + 3600)?;
            close(ledger.all_time_wh, 60.0);
            close(ledger.all_time_estimated_wh, 60.0);
            assert_eq!(ledger.all_time_estimated_secs, 900);
            assert_eq!(ledger.all_time_measured_secs, 0);
            assert_eq!(ledger.peak_power_watts, None);
            assert_eq!(ledger.peak_ts, None);
            assert_eq!(ledger.daily[0].power_avg_w, Some(240.0));
            assert_eq!(ledger.daily[0].cpu_wh, None);
            assert_eq!(ledger.monthly[0].power_peak_w, None);
            let w = db.query_window_totals(HOUR, HOUR + 3600)?;
            close(w.energy_wh, 60.0);
            assert_eq!(w.peak_power_watts, None);
            assert_eq!(w.disk_read_bytes, 13_500);
            Ok(())
        };
        {
            let ro = TelemetryDb::open_ro(&path)?;
            check(&ro)?;
            assert!(ro.conn.prepare("SELECT measured_secs FROM system_hour").is_err());
        }
        {
            let mut db = TelemetryDb::open_rw(&path)?;
            db.migrate()?;
            db.rollup_daily()?;
            check(&db)?;
            let stored: (Option<f64>, f64, f64) = db.conn.query_row(
                "SELECT power_peak_w, legacy_peak_avg_w, estimated_wh FROM system_daily", [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            assert_eq!(stored, (None, 240.0, 60.0));
            let mut host = sample_host(HOUR + 3601, 20.0, 0, 1);
            host.power_watts = Some(30.0);
            db.write_hot(&host, &[])?;
            host.ts += 5;
            db.write_hot(&host, &[])?;
            let mixed = db.query_energy_ledger(30, host.ts)?;
            close(mixed.all_time_wh, 60.0 + 150.0 / 3600.0);
            assert_eq!(mixed.all_time_measured_secs, 5);
            assert_eq!(mixed.all_time_estimated_secs, 900);
            assert_eq!(mixed.peak_power_watts, Some(30.0));
            assert_eq!(mixed.peak_ts, Some(host.ts - 5));
        }
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn hot_only_crash_recovery_midnight_and_sparse_hours_survive_prune() -> Result<()> {
        let mut db = TelemetryDb::open_rw(Path::new(":memory:"))?;
        let midnight: i64 = db.conn.query_row(
            "SELECT unixepoch('2026-02-01 00:00:00','utc')", [], |r| r.get(0),
        )?;
        let mut host = sample_host(midnight - 3, 20.0, 0, 1);
        host.power_watts = Some(10.0);
        host.cpu_power_watts = Some(10.0);
        host.idle_secs = Some(299);
        db.write_hot(&host, &[])?;
        host.ts += 5;
        host.power_watts = Some(90.0);
        host.cpu_power_watts = Some(60.0);
        host.gpu_power_watts = Some(30.0);
        host.idle_secs = Some(300);
        db.write_hot(&host, &[])?;
        host.ts += 7200;
        host.power_watts = None;
        host.cpu_power_watts = None;
        host.gpu_power_watts = None;
        host.idle_secs = None;
        db.write_hot(&host, &[])?;
        let check = |db: &TelemetryDb| -> Result<()> {
            let ledger = db.query_energy_ledger(usize::MAX, host.ts)?;
            assert_eq!(ledger.daily.len(), 2);
            assert_eq!(ledger.monthly.len(), 2);
            assert_eq!(ledger.all_time_active_secs, 5);
            assert_eq!(ledger.all_time_measured_secs, 5);
            assert_eq!(ledger.daily[0].day, "2026-01-31");
            assert_eq!(ledger.daily[1].day, "2026-02-01");
            assert_eq!(ledger.daily[0].peak_ts, Some(midnight - 3));
            assert_eq!(ledger.daily[0].power_peak_w, Some(10.0));
            assert_eq!(ledger.peak_ts, Some(midnight + 2));
            assert_eq!(ledger.monthly[1].power_peak_w, Some(90.0));
            assert_eq!(ledger.monthly[1].idle_secs, 2);
            assert_eq!(ledger.monthly[0].idle_secs, 3);
            close(ledger.daily[0].energy_wh, 270.0 / 3600.0);
            close(ledger.month_wh, 180.0 / 3600.0);
            close(ledger.daily[0].cpu_wh.unwrap(), 180.0 / 3600.0);
            close(ledger.daily[0].gpu_wh.unwrap(), 90.0 / 3600.0);
            close(ledger.daily[1].idle_wh.unwrap(), 180.0 / 3600.0);
            assert_eq!(ledger.daily[0].active_wh, None);
            let w = db.query_window_totals(midnight - 86400, midnight + 86400)?;
            close(w.energy_wh, ledger.all_time_wh);
            assert_eq!(w.peak_power_watts, ledger.peak_power_watts);
            close(db.query_window_totals(midnight, midnight + 86400)?.energy_wh, ledger.month_wh);
            Ok(())
        };
        check(&db)?;
        db.prune(midnight + 7 * 86_400)?;
        check(&db)?;
        assert_eq!(db.query_stats().hot_rows, 0);
        assert_eq!(db.query_stats().minute_rows, 0);
        let permanent: (f64, f64, i64) = db.conn.query_row(
            "SELECT SUM(energy_wh), SUM(measured_secs), MAX(peak_ts) FROM system_daily", [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        close(permanent.0, 450.0 / 3600.0);
        assert_eq!((permanent.1, permanent.2), (5.0, midnight + 2));
        Ok(())
    }

    #[test]
    fn fractional_intervals_invalid_sensors_and_unknown_idle_are_not_extrapolated() -> Result<()> {
        let mut db = TelemetryDb::open_rw(Path::new(":memory:"))?;
        let mut h = sample_host(HOUR + 10, 30.0, 0, 1);
        for (offset, dt, w, idle) in [
            (10, 0.0, Some(15.0), None),
            (12, 2.25, Some(80.0), None),
            (17, 4.75, Some(0.0), Some(0)),
            (19, 2.0, Some(-1.0), Some(301)),
            (21, 2.0, Some(f64::INFINITY), Some(301)),
            (23, 2.0, None, None),
            (25, f64::NAN, Some(80.0), None),
            (51, 2.0, Some(40.0), Some(300)),
        ] {
            h.ts = HOUR + offset;
            h.power_watts = w;
            h.idle_secs = idle;
            db.write_hot_with_interval(&h, &[], dt)?;
        }
        db.write_hot_with_interval(&h, &[], 5.0)?;
        let ledger = db.query_energy_ledger(1, h.ts)?;
        let d = &ledger.daily[0];
        assert_eq!(d.active_secs, 13);
        assert_eq!(d.measured_secs, 7);
        assert_eq!(d.idle_secs, 4);
        assert_eq!(d.busy_secs, 5);
        assert_eq!(d.active_wh, Some(0.0));
        assert_eq!(d.idle_wh, None);
        assert_eq!(d.cpu_wh, None);
        assert_eq!(d.peak_ts, Some(HOUR + 12));
        close(d.energy_wh, 180.0 / 3600.0);
        close(d.power_avg_w.unwrap(), 180.0 / 7.0);
        let slice = db.query_window_totals(HOUR + 11, HOUR + 12)?;
        close(slice.energy_wh, 80.0 / 3600.0);
        let gap = db.query_window_totals(HOUR + 26, HOUR + 50)?;
        assert_eq!(gap, WindowTotals::default());
        Ok(())
    }
}
