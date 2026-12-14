//! Durable, deduplicated hot samples for bookmarks and critical incidents.
//! Captures are independent of the rolling tables, including their app dictionary:
//! `prune` may remove an app which only appeared in a single hot sample.

use super::TelemetryDb;
use crate::models::{IncidentRecord, RangeAppSummary, TimelinePoint};
use anyhow::{Result, ensure};
use rusqlite::{Transaction, TransactionBehavior, params};
use serde::Serialize;
use std::collections::HashMap;

const CONTEXT: i64 = 5 * 60;
const CLUSTER_GAP: i64 = 5 * 60;
const HOT_TOLERANCE: i64 = 15;
const NOTE_LIMIT: usize = 200;
const TOP_APPS: i64 = 12;

#[derive(Debug, Clone, Serialize)]
pub struct Episode {
    /// Incident IDs are positive. Bookmarks have their own negative ID space.
    pub id: i64,
    pub start_ts: i64,
    pub end_ts: i64,
    pub kind: String,
    pub severity: String,
    pub title: String,
    pub summary: String,
    pub count: u64,
    pub peak_value: f64,
    pub primary_app_name: Option<String>,
    /// CPU percentages measured against the whole host and against one core
    /// are not comparable. Legacy incidents have no declared scope.
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Replay {
    pub ts: i64,
    /// Nominal sampling interval near the cursor; zero when the cursor is uncovered.
    pub resolution_secs: i64,
    pub points: Vec<TimelinePoint>,
    pub apps: Vec<RangeAppSummary>,
    pub before_cpu: Option<f64>,
    pub after_cpu: Option<f64>,
    pub baseline_cpu: Option<f64>,
    /// The sample at the cursor is archived, not just somewhere in the context window.
    pub saved: bool,
    pub brief: ReplayBrief,
}

/// Allowlisted local evidence. CPU fields here are percentages of the whole host.
#[derive(Debug, Clone, Serialize)]
pub struct ReplayBrief {
    pub schema: &'static str,
    /// Requested Unix second, not a local wall-clock string.
    pub ts: i64,
    /// Last covered tick at or before `ts`, or start of the containing aggregate bucket.
    pub sample_ts: Option<i64>,
    pub resolution_secs: i64,
    pub saved: bool,
    pub host_cpu_pct: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub gpu_pct: Option<f64>,
    pub power_watts: Option<f64>,
    pub before_cpu: Option<f64>,
    pub after_cpu: Option<f64>,
    pub baseline_cpu: Option<f64>,
    /// Inclusive Unix seconds searched, not a guarantee of continuous coverage.
    pub apps_from_ts: Option<i64>,
    pub apps_to_ts: Option<i64>,
    pub apps: Vec<ReplayBriefApp>,
}

impl Default for ReplayBrief {
    fn default() -> Self {
        Self {
            schema: "osko.replay.v1",
            ts: 0,
            sample_ts: None,
            resolution_secs: 0,
            saved: false,
            host_cpu_pct: None,
            memory_bytes: None,
            gpu_pct: None,
            power_watts: None,
            before_cpu: None,
            after_cpu: None,
            baseline_cpu: None,
            apps_from_ts: None,
            apps_to_ts: None,
            apps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ReplayBriefApp {
    pub name: String,
    /// 100% means one CPU core. Concurrent use is not proof of causation.
    pub cpu_avg: f64,
    pub mem_peak: u64,
}

impl ReplayBriefApp {
    // The point and interval exports must apply exactly the same allowlist,
    // including when a historical app label resembles a PID or a command line.
    pub(super) fn from_reading(name: &str, cpu_avg: f64, mem_peak: u64) -> Option<Self> {
        let name = name.trim();
        if !cpu_avg.is_finite()
            || name.chars().nth(96).is_some()
            || !name.chars().any(char::is_alphabetic)
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || " ._+-()".contains(c))
            || name.split(' ').any(|w| w.starts_with('-') && w != "-")
            || name
                .split(|c: char| !c.is_alphabetic())
                .any(|w| w.eq_ignore_ascii_case("pid"))
        {
            return None;
        }
        Some(Self {
            name: name.to_owned(),
            cpu_avg,
            mem_peak,
        })
    }
}

fn brief_apps(apps: &[RangeAppSummary]) -> Vec<ReplayBriefApp> {
    apps.iter()
        .filter_map(|app| ReplayBriefApp::from_reading(&app.name, app.cpu_avg, app.mem_peak))
        .take(5)
        .collect()
}

// Explicit projection keeps upgrades of the rolling schema (including ALTER TABLE
// column order) from changing the archive format or silently shifting metrics.
const POINT_COLUMNS: &str = "ts, cpu_total, cpu_user, cpu_system, mem_used, mem_app,
    mem_wired, mem_compressed, mem_physical, swap_used, mem_pressure, gpu_pct,
    disk_read_bps, disk_write_bps, net_in_bps, net_out_bps, power_watts, battery_pct,
    cpu_temp_c, gpu_temp_c, fan_rpm_max, thermal";
const EXTRA_COLUMNS: &str = "mem_cached, gpu_mem, charging, load_1m, cores_json,
    dt_secs, carry_secs, cpu_power_watts, gpu_power_watts, idle_secs,
    pagefile_available, physical_disk_available";

/// The CLI and tray only write bookmarks. They must not create or migrate a
/// database owned by an older daemon, or reload the entire app dictionary.
pub fn save_bookmark(path: &std::path::Path, ts: i64, note: &str) -> Result<i64> {
    let conn =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    let mut db = TelemetryDb {
        conn,
        path: path.to_owned(),
        app_id_cache: HashMap::new(),
        last_hot_ts: None,
    };
    ensure!(
        db.has_recorder()?,
        "Start the updated oskod before marking a scene"
    );
    db.mark_recent(ts, note)
}

impl TelemetryDb {
    pub(super) fn migrate_recorder(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS recorder_system (
                ts INTEGER PRIMARY KEY,
                cpu_total REAL NOT NULL, cpu_user REAL NOT NULL, cpu_system REAL NOT NULL,
                mem_used INTEGER NOT NULL, mem_app INTEGER NOT NULL, mem_wired INTEGER NOT NULL,
                mem_compressed INTEGER NOT NULL, mem_physical INTEGER NOT NULL,
                swap_used INTEGER NOT NULL, mem_pressure INTEGER NOT NULL, gpu_pct REAL,
                disk_read_bps REAL NOT NULL, disk_write_bps REAL NOT NULL,
                net_in_bps REAL NOT NULL, net_out_bps REAL NOT NULL,
                power_watts REAL, battery_pct REAL, cpu_temp_c REAL, gpu_temp_c REAL,
                fan_rpm_max REAL, thermal INTEGER NOT NULL, mem_cached INTEGER NOT NULL,
                gpu_mem INTEGER, charging INTEGER, load_1m REAL NOT NULL, cores_json TEXT,
                dt_secs REAL, carry_secs REAL, cpu_power_watts REAL, gpu_power_watts REAL, idle_secs INTEGER,
                pagefile_available INTEGER, physical_disk_available INTEGER
            );
            CREATE TABLE IF NOT EXISTS recorder_apps (
                app_id INTEGER PRIMARY KEY, app_key TEXT NOT NULL, name TEXT NOT NULL,
                bundle_path TEXT, category TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS recorder_app_hot (
                ts INTEGER NOT NULL, app_id INTEGER NOT NULL, cpu REAL NOT NULL,
                mem INTEGER NOT NULL, has_rss INTEGER NOT NULL, wakeups REAL NOT NULL,
                disk_bps REAL NOT NULL, proc_count INTEGER NOT NULL,
                PRIMARY KEY (ts, app_id)
            ) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS recorder_pending (
                start_ts INTEGER PRIMARY KEY, end_ts INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS recorder_bookmarks (
                id INTEGER PRIMARY KEY, ts INTEGER NOT NULL, note TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_recorder_bookmarks_ts ON recorder_bookmarks(ts);
            CREATE INDEX IF NOT EXISTS idx_incidents_end ON incidents(end_ts);",
        )?;
        Ok(())
    }

    // Read-only clients can run before an upgraded daemon has migrated the database.
    fn has_recorder(&self) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='recorder_bookmarks')",
            [],
            |row| row.get(0),
        )?)
    }

    /// Save the last five minutes, never borrowing future or stale samples to make a mark.
    pub fn mark_recent(&mut self, ts: i64, note: &str) -> Result<i64> {
        let note = note.trim();
        ensure!(
            note.chars().nth(NOTE_LIMIT).is_none(),
            "Bookmark note exceeds {NOTE_LIMIT} characters"
        );
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let fresh: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM system_hot WHERE ts BETWEEN ?1 AND ?2)",
            params![ts.saturating_sub(HOT_TOLERANCE), ts],
            |row| row.get(0),
        )?;
        ensure!(
            fresh,
            "No recent telemetry to save; check that the daemon is running"
        );
        copy_hot(&tx, ts.saturating_sub(CONTEXT), ts)?;
        tx.execute(
            "INSERT INTO recorder_bookmarks(ts, note) VALUES (?1, ?2)",
            params![ts, note],
        )?;
        let id = -tx.last_insert_rowid();
        tx.commit()?;
        Ok(id)
    }

    /// Called on completion, so the prelude and the event itself are available now.
    /// Persist the postlude deadline too, so a process restart does not lose it.
    pub fn preserve_incident(&mut self, inc: &IncidentRecord) -> Result<()> {
        if inc.severity != "critical" {
            return Ok(());
        }
        ensure!(inc.start_ts <= inc.end_ts, "Invalid incident time range");
        let tx = self.conn.transaction()?;
        copy_hot(&tx, inc.start_ts.saturating_sub(CONTEXT), inc.end_ts)?;
        schedule(&tx, inc.end_ts, inc.end_ts.saturating_add(CONTEXT))?;
        tx.commit()?;
        Ok(())
    }

    /// Save newly available post-event rows before pruning. Overlapping windows
    /// share one copy, but an offline gap between disjoint events is never filled.
    pub fn finish_captures(&mut self, now: i64) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut windows: Vec<(i64, i64)> = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT start_ts, end_ts FROM recorder_pending WHERE start_ts <= ?1 ORDER BY start_ts",
            )?;
            let mut rows = stmt.query([now])?;
            while let Some(row) = rows.next()? {
                let (start, end) = (row.get::<_, i64>(0)?, row.get::<_, i64>(1)?);
                if let Some(last) = windows.last_mut()
                    && start <= last.1
                {
                    last.1 = last.1.max(end);
                } else {
                    windows.push((start, end));
                }
            }
        }
        if !windows.is_empty() {
            tx.execute("DELETE FROM recorder_pending WHERE start_ts <= ?1", [now])?;
            for (start, end) in windows {
                copy_hot(&tx, start, now.min(end))?;
                if end > now {
                    schedule(&tx, now, end)?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Count the preceding 1,440 completed minute buckets. A partial bucket
    /// confirms a recording, not 60 seconds of uninterrupted sampling.
    pub fn recent_coverage(&self, now: i64) -> Result<crate::models::RecentCoverage> {
        let end = now.div_euclid(60) * 60;
        Ok(self.conn.query_row(
            "SELECT COUNT(*), AVG(cpu_avg), AVG(mem_used), MAX(mem_pressure_max)
             FROM system_minute WHERE ts >= ?1 AND ts < ?2",
            params![end - 86_400, end],
            |row| {
                Ok(crate::models::RecentCoverage {
                    minutes: row.get(0)?,
                    mean_cpu: row.get(1)?,
                    mean_ram: row.get(2)?,
                    max_pressure: row.get(3)?,
                })
            },
        )?)
    }

    /// Inclusive overlap with [from_ts, to_ts]. Only the presentation is clustered;
    /// no original incident is rewritten or dropped. Interleaved kinds stay independent.
    pub fn query_episodes(&self, from_ts: i64, to_ts: i64) -> Result<Vec<Episode>> {
        if from_ts > to_ts {
            return Ok(Vec::new());
        }
        let marks = if self.has_recorder()? {
            "UNION ALL SELECT -id, ts, ts, 'bookmark', 'info', 'Bookmark', note, 0.0, NULL, NULL
             FROM recorder_bookmarks WHERE ts BETWEEN ?1 AND ?2"
        } else {
            ""
        };
        let mut stmt = self.conn.prepare(&format!(
            "SELECT i.id, i.start_ts, i.end_ts, i.kind, i.severity, i.title, i.summary,
                    i.peak_value, CASE WHEN i.kind NOT IN ('disk_storm','swap_surge','memory_pressure','thermal_throttle') THEN a.name END,
                    CASE WHEN json_valid(i.details_json) THEN
                      CASE json_extract(i.details_json, '$.scope')
                        WHEN 'host' THEN 'host' WHEN 'app' THEN 'app' END
                    END
             FROM incidents i LEFT JOIN apps a ON a.app_id = i.primary_app_id
             WHERE i.end_ts >= ?1 AND i.start_ts <= ?2
             {marks} ORDER BY 2, 1"
        ))?;
        let rows = stmt.query_map(params![from_ts, to_ts], |r| {
            Ok(Episode {
                id: r.get(0)?,
                start_ts: r.get(1)?,
                end_ts: r.get(2)?,
                kind: r.get(3)?,
                severity: r.get(4)?,
                title: r.get(5)?,
                summary: r.get(6)?,
                count: 1,
                peak_value: r.get(7)?,
                primary_app_name: r.get(8)?,
                scope: r.get(9)?,
            })
        })?;
        let mut episodes: Vec<Episode> = Vec::new();
        let mut active: HashMap<(String, Option<String>), usize> = HashMap::new();
        for row in rows {
            let next = row?;
            if next.kind != "bookmark" {
                let key = (next.kind.clone(), next.scope.clone());
                if let Some(&index) = active.get(&key)
                    && next.start_ts <= episodes[index].end_ts.saturating_add(CLUSTER_GAP)
                {
                    let group = &mut episodes[index];
                    group.end_ts = group.end_ts.max(next.end_ts);
                    group.count += 1;
                    if next.severity == "critical" {
                        group.severity = next.severity;
                    }
                    if next.peak_value > group.peak_value {
                        group.peak_value = next.peak_value;
                        group.title = next.title;
                        group.summary = next.summary;
                        group.primary_app_name = next.primary_app_name;
                    }
                    continue;
                }
                active.insert(key, episodes.len());
            }
            episodes.push(next);
        }
        episodes.reverse();
        Ok(episodes)
    }

    pub fn replay_at(&self, ts: i64) -> Result<Replay> {
        // Pin one read snapshot across tier selection, context, apps and baseline:
        // the daemon may concurrently roll up or prune the very same data.
        let tx = self.conn.unchecked_transaction()?;
        let mut replay = Replay {
            ts,
            ..Replay::default()
        };
        replay.brief.ts = ts;
        let archived = self.has_recorder()?;
        let mut pivot = ts;
        if let Some((points, saved)) = self.hot_context(ts, archived)? {
            replay.resolution_secs = hot_interval(&points, ts);
            replay.points = points;
            replay.saved = saved;
            // Keep the full replay's ±30s window for sparsely sampled apps, but
            // don't let a later launch or spike change the brief's app evidence.
            let from = ts.saturating_sub(30);
            let apps_until = |to| {
                if archived {
                    self.hot_apps(from, to)
                } else {
                    self.query_range_top_apps_tier("app_hot", from, to, TOP_APPS)
                }
            };
            replay.apps = apps_until(ts.saturating_add(30))?;
            replay.brief.apps_from_ts = Some(from);
            replay.brief.apps_to_ts = Some(ts);
            if !replay.apps.is_empty() {
                replay.brief.apps = brief_apps(&apps_until(ts)?);
            }
        } else {
            // A short range in old history can still require an hour bucket. Probe
            // the actual containing bucket, not the span or presence of neighbours.
            for (system, apps, step, radius) in [
                ("system_minute", "app_minute", 60, CONTEXT),
                ("system_hour", "app_hour", 3600, 3 * 3600),
            ] {
                let bucket = ts / step * step;
                let context = self.query_timeline_tier(
                    system,
                    bucket.saturating_sub(radius),
                    bucket.saturating_add(radius),
                    100,
                    step,
                )?;
                if context.iter().any(|p| p.ts == bucket) {
                    // A partial archived hour does not cover a missing minute
                    // (e.g. a reboot). Old archives have no coverage bitmap.
                    if step == 3600 {
                        let mut stmt = tx.prepare("SELECT * FROM system_hour WHERE ts=?1")?;
                        let mask = if let Ok(col) = stmt.column_index("minute_mask") {
                            stmt.query_row([bucket], |r| r.get::<_, Option<i64>>(col))?
                        } else {
                            None
                        };
                        if let Some(mask) = mask {
                            if mask & (1_i64 << ((ts - bucket) / 60)) == 0 {
                                break;
                            }
                        } else if tx.query_row(
                            "SELECT ?1 BETWEEN MIN(ts) AND MAX(ts) FROM system_minute",
                            [ts / 60 * 60],
                            |r| r.get::<_, Option<bool>>(0),
                        )? == Some(true)
                        {
                            // A legacy hour cannot fill a known hole in surviving minutes.
                            break;
                        }
                    }
                    pivot = bucket;
                    replay.resolution_secs = step;
                    replay.points = context;
                    replay.apps = self.query_range_top_apps_tier(apps, bucket, bucket, TOP_APPS)?;
                    replay.brief.apps_from_ts = Some(bucket);
                    replay.brief.apps_to_ts = Some(bucket.saturating_add(step - 1));
                    replay.brief.apps = brief_apps(&replay.apps);
                    break;
                }
            }
        }
        // The ordered context is only populated after confirming a recent hot
        // tick or the exact containing bucket (including the hour's minute mask).
        if let Some(point) = replay.points.iter().rfind(|p| p.ts <= pivot) {
            // The bucket containing the cursor belongs to neither comparison side.
            replay.before_cpu = mean_cpu(replay.points.iter().filter(|p| p.ts < pivot));
            replay.after_cpu = mean_cpu(replay.points.iter().filter(|p| p.ts > pivot));
            replay.baseline_cpu = self.prior_week_cpu(ts)?;
            let brief = &mut replay.brief;
            brief.sample_ts = Some(point.ts);
            brief.resolution_secs = replay.resolution_secs;
            brief.saved = replay.saved;
            brief.host_cpu_pct = Some(point.cpu_total);
            brief.memory_bytes = Some(point.mem_used);
            brief.gpu_pct = point.gpu_pct;
            brief.power_watts = point.power_watts;
            brief.before_cpu = replay.before_cpu;
            brief.after_cpu = replay.after_cpu;
            brief.baseline_cpu = replay.baseline_cpu;
        }
        tx.commit()?;
        Ok(replay)
    }

    fn prior_week_cpu(&self, ts: i64) -> Result<Option<f64>> {
        // Hour timestamps are bucket starts. Even when replaying in the past,
        // exclude the entire straddling hour and use only completed minutes from it.
        // Do not count those minutes a second time once their hour is eligible.
        Ok(self.conn.query_row(
            "WITH history(cpu, weight) AS (
                SELECT cpu_avg, minutes FROM system_hour WHERE ts BETWEEN ?1 AND ?2
                UNION ALL
                SELECT m.cpu_avg, 1 FROM system_minute m
                WHERE m.ts BETWEEN ?1 AND ?3 AND NOT EXISTS (
                    SELECT 1 FROM system_hour h WHERE h.ts = (m.ts / 3600) * 3600
                    AND h.ts BETWEEN ?1 AND ?2
                )
             ) SELECT SUM(cpu * weight) / NULLIF(SUM(weight), 0) FROM history",
            params![
                ts.saturating_sub(7 * 86400),
                ts.saturating_sub(3600),
                ts.saturating_sub(60)
            ],
            |r| r.get(0),
        )?)
    }

    fn hot_context(&self, ts: i64, archived: bool) -> Result<Option<(Vec<TimelinePoint>, bool)>> {
        let flags = if archived {
            "pagefile_available, physical_disk_available"
        } else {
            "NULL, NULL"
        };
        let saved = if archived {
            format!(
                "SELECT {POINT_COLUMNS}, 1, {flags} FROM recorder_system WHERE ts BETWEEN ?1 AND ?2 UNION ALL"
            )
        } else {
            String::new()
        };
        let dedup = if archived {
            "AND NOT EXISTS (SELECT 1 FROM recorder_system s WHERE s.ts = h.ts)"
        } else {
            ""
        };
        let mut stmt = self.conn.prepare(&format!(
            "{saved} SELECT {POINT_COLUMNS}, 0, {flags} FROM system_hot h WHERE ts BETWEEN ?1 AND ?2 {dedup} ORDER BY 1"
        ))?;
        let mut rows = stmt.query(params![
            ts.saturating_sub(CONTEXT),
            ts.saturating_add(CONTEXT)
        ])?;
        let mut points = Vec::new();
        let mut at_cursor = None;
        while let Some(r) = rows.next()? {
            let sample: i64 = r.get(0)?;
            // A bookmark can fall between ticks. The next live tick must not
            // displace the last archived one or fabricate coverage before startup.
            if (ts.saturating_sub(HOT_TOLERANCE)..=ts).contains(&sample) {
                at_cursor = Some(r.get::<_, bool>(22)?);
            }
            points.push(TimelinePoint {
                ts: sample,
                cpu_total: r.get(1)?,
                cpu_user: r.get(2)?,
                cpu_system: r.get(3)?,
                mem_used: r.get(4)?,
                mem_app: r.get(5)?,
                mem_wired: r.get(6)?,
                mem_compressed: r.get(7)?,
                mem_physical: r.get(8)?,
                swap_used: r.get(9)?,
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
                pagefile_available: r.get(23)?,
                physical_disk_available: r.get(24)?,
            });
        }
        Ok(at_cursor.map(|saved| (points, saved)))
    }

    fn hot_apps(&self, from: i64, to: i64) -> Result<Vec<RangeAppSummary>> {
        let mut stmt = self.conn.prepare(
            "WITH samples AS (
                SELECT a.app_key, a.name, a.bundle_path, a.category, h.cpu, h.mem, h.wakeups, h.disk_bps
                FROM recorder_app_hot h JOIN recorder_apps a ON a.app_id = h.app_id
                WHERE h.ts BETWEEN ?1 AND ?2
                UNION ALL
                SELECT a.app_key, a.name, a.bundle_path, a.category, h.cpu, h.mem, h.wakeups, h.disk_bps
                FROM app_hot h JOIN apps a ON a.app_id = h.app_id
                WHERE h.ts BETWEEN ?1 AND ?2
                  AND NOT EXISTS (SELECT 1 FROM recorder_system s WHERE s.ts = h.ts)
             ) SELECT app_key, name, bundle_path, category, AVG(cpu), MAX(cpu),
                      CAST(AVG(mem) AS INTEGER), MAX(mem), AVG(wakeups),
                      CAST(SUM(disk_bps * 5) AS INTEGER), COUNT(*)
               FROM samples GROUP BY app_key ORDER BY AVG(cpu) DESC, app_key LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![from, to, TOP_APPS], |r| {
            Ok(RangeAppSummary {
                app_key: r.get(0)?,
                name: r.get(1)?,
                bundle_path: r.get(2)?,
                category: r.get(3)?,
                cpu_avg: r.get(4)?,
                cpu_peak: r.get(5)?,
                mem_avg: r.get(6)?,
                mem_peak: r.get(7)?,
                wakeups_avg: r.get(8)?,
                disk_bytes: r.get(9)?,
                sample_count: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn copy_hot(tx: &Transaction<'_>, from: i64, to: i64) -> Result<()> {
    let inserted = tx.execute(
        &format!(
            "INSERT INTO recorder_system ({POINT_COLUMNS}, {EXTRA_COLUMNS})
             SELECT {POINT_COLUMNS}, {EXTRA_COLUMNS} FROM system_hot WHERE ts BETWEEN ?1 AND ?2
             ON CONFLICT(ts) DO NOTHING"
        ),
        params![from, to],
    )?;
    if inserted == 0 {
        return Ok(());
    }
    tx.execute(
        "INSERT INTO recorder_apps(app_id, app_key, name, bundle_path, category)
         SELECT app_id, app_key, name, bundle_path, category FROM apps
         WHERE app_id IN (SELECT app_id FROM app_hot WHERE ts BETWEEN ?1 AND ?2)
         ON CONFLICT(app_id) DO NOTHING",
        params![from, to],
    )?;
    tx.execute(
        "INSERT INTO recorder_app_hot(ts, app_id, cpu, mem, has_rss, wakeups, disk_bps, proc_count)
         SELECT ts, app_id, cpu, mem, has_rss, wakeups, disk_bps, proc_count FROM app_hot
         WHERE ts BETWEEN ?1 AND ?2 ON CONFLICT(ts, app_id) DO NOTHING",
        params![from, to],
    )?;
    Ok(())
}

fn schedule(tx: &Transaction<'_>, start: i64, end: i64) -> Result<()> {
    tx.execute(
        "INSERT INTO recorder_pending(start_ts, end_ts) VALUES (?1, ?2)
         ON CONFLICT(start_ts) DO UPDATE SET end_ts = MAX(end_ts, excluded.end_ts)",
        params![start, end],
    )?;
    Ok(())
}

fn hot_interval(points: &[TimelinePoint], ts: i64) -> i64 {
    let mut intervals: Vec<_> = points
        .windows(2)
        .filter(|w| w[1].ts.abs_diff(ts) <= 30)
        .map(|w| w[1].ts - w[0].ts)
        .filter(|&gap| gap <= HOT_TOLERANCE)
        .collect();
    intervals.sort_unstable();
    intervals.get(intervals.len() / 2).copied().unwrap_or(5)
}

fn mean_cpu<'a>(points: impl Iterator<Item = &'a TimelinePoint>) -> Option<f64> {
    let (sum, count) = points.fold((0.0, 0), |(sum, n), p| (sum + p.cpu_total, n + 1));
    (count > 0).then(|| sum / f64::from(count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    const T: i64 = 10 * 86_400;

    #[test]
    fn marking_cannot_create_or_upgrade_a_database() -> Result<()> {
        let path =
            std::env::temp_dir().join(format!("osko-no-upgrade-{}.sqlite", std::process::id()));
        assert!(!path.exists());
        assert!(save_bookmark(&path, T, "empty").is_err());
        assert!(!path.exists());
        let conn = Connection::open(&path)?;
        conn.execute_batch("CREATE TABLE legacy (ts INTEGER);")?;
        assert!(save_bookmark(&path, T, "legacy").is_err());
        let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
        assert_eq!(tables, 1);
        drop(conn);
        std::fs::remove_file(path)?;
        Ok(())
    }

    fn database() -> Result<TelemetryDb> {
        let db = TelemetryDb {
            conn: Connection::open_in_memory()?,
            path: Default::default(),
            app_id_cache: Default::default(),
            last_hot_ts: None,
        };
        db.migrate()?;
        Ok(db)
    }

    fn hot(db: &TelemetryDb, ts: i64, cpu: f64) -> Result<()> {
        db.conn.execute(
            "INSERT INTO system_hot(ts, cpu_total, cpu_user, cpu_system, mem_used, mem_app,
                mem_wired, mem_compressed, mem_cached, mem_physical, swap_used, mem_pressure,
                disk_read_bps, disk_write_bps, net_in_bps, net_out_bps, thermal, load_1m, cpu_temp_c)
             VALUES (?1, ?2, 1, 2, 100, 80, 10, 10, 5, 200, 0, 1, 0, 0, 0, 0, 0, 0, 54.5)",
            params![ts, cpu],
        )?;
        Ok(())
    }

    fn incident(start_ts: i64, severity: &str, peak_value: f64) -> IncidentRecord {
        IncidentRecord {
            id: 0,
            start_ts,
            end_ts: start_ts + 10,
            kind: "cpu_spike".into(),
            severity: severity.into(),
            title: format!("CPU {peak_value}"),
            summary: String::new(),
            peak_value,
            primary_app_key: None,
            primary_app_name: None,
            details_json: r#"{"scope":"host"}"#.into(),
        }
    }

    #[test]
    fn bookmarks_keep_exact_ticks_and_sparse_app_metadata_after_prune() -> Result<()> {
        let mut db = database()?;
        for offset in [-301, -300, -6, -4, -2, 0, 2] {
            hot(&db, T + offset, 25.0)?;
        }
        let id = db.ensure_app_id("editor", "Editor", None, Some("/editor"), "application")?;
        db.conn.execute(
            "INSERT INTO app_hot(ts, app_id, cpu, mem, has_rss, wakeups, disk_bps, proc_count)
             VALUES (?1, ?2, 145, 400, 1, 3, 100, 2)",
            params![T - 6, id],
        )?;
        assert!(db.mark_recent(T - 302, "future only").is_err());
        assert!(db.mark_recent(T + 18, "offline").is_err());
        assert!(db.mark_recent(T, &"界".repeat(NOTE_LIMIT + 1)).is_err());
        let note = "界".repeat(NOTE_LIMIT);
        let mark = db.mark_recent(T, &note)?;
        assert!(mark < 0);
        assert_ne!(mark, db.mark_recent(T, " another ")?);
        let live = db.replay_at(T)?;
        assert_eq!(live.points.len(), 6);
        assert_eq!(live.apps[0].sample_count, 1);
        assert!(!db.replay_at(T + 2)?.saved);
        db.prune(T + 10 * 86_400)?;
        db.migrate_recorder()?;
        let marks = db.query_episodes(T, T)?;
        assert_eq!(marks.len(), 2);
        assert!(
            marks
                .iter()
                .any(|m| m.id == mark && m.kind == "bookmark" && m.summary == note)
        );
        assert!(marks.iter().any(|m| m.summary == "another"));
        let replay = db.replay_at(T)?;
        assert!(replay.saved);
        assert_eq!(replay.resolution_secs, 2);
        assert_eq!(
            replay.points.iter().map(|p| p.ts - T).collect::<Vec<_>>(),
            [-300, -6, -4, -2, 0]
        );
        assert_eq!(replay.points[0].cpu_temp_c, Some(54.5));
        assert_eq!(replay.apps[0].name, "Editor");
        assert_eq!(replay.apps[0].bundle_path.as_deref(), Some("/editor"));
        assert_eq!(replay.apps[0].cpu_peak, 145.0);
        assert_eq!(replay.before_cpu, Some(25.0));
        assert_eq!(replay.after_cpu, None);
        let gap = db.replay_at(T + 100)?;
        assert!(!gap.saved && gap.points.is_empty() && gap.apps.is_empty());
        Ok(())
    }

    #[test]
    fn brief_uses_covered_tick_and_never_borrows_later_app_samples() -> Result<()> {
        use crate::tests::{sample_group, sample_host};
        let mut db = database()?;
        let mut editor = sample_group("app:/private/key", "Editor", 145.0, 400);
        editor.bundle_path = Some("/private/bundle".into());
        // Exactly 30 seconds before the target T + 4, still inside the app window.
        db.write_hot(&sample_host(T - 26, 20.0, 0, 1), &[&editor])?;
        let mut zero = sample_host(T, 0.0, 0, 1);
        zero.mem_used = 0;
        zero.gpu_pct = Some(0.0);
        zero.power_watts = Some(0.0);
        db.write_hot(&zero, &[])?;
        db.mark_recent(T, "private note")?;
        editor.cpu_30s = 755.0;
        editor.mem_bytes = 900;
        let later = sample_group("later", "Later", 500.0, 600);
        db.write_hot(&sample_host(T + 5, 80.0, 0, 1), &[&editor, &later])?;

        let replay = db.replay_at(T + 4)?;
        let full = serde_json::to_value(&replay)?;
        assert_eq!(replay.apps.len(), 2);
        assert_eq!(replay.apps[0].name, "Later");
        assert_eq!(replay.apps[1].cpu_avg, 450.0);
        assert_eq!(full["apps"][1]["bundle_path"], "/private/bundle");
        assert_eq!(full["brief"], serde_json::to_value(&replay.brief)?);
        assert_eq!(
            full["brief"],
            serde_json::json!({
                "schema": "osko.replay.v1", "ts": T + 4, "sample_ts": T,
                "resolution_secs": 5, "saved": true, "host_cpu_pct": 0.0,
                "memory_bytes": 0, "gpu_pct": 0.0, "power_watts": 0.0,
                "before_cpu": 10.0, "after_cpu": 80.0, "baseline_cpu": null,
                "apps_from_ts": T - 26, "apps_to_ts": T + 4,
                "apps": [{"name": "Editor", "cpu_avg": 145.0, "mem_peak": 400}]
            })
        );
        let empty = db.replay_at(T - 6)?.brief;
        assert_eq!(empty.ts, T - 6);
        assert_eq!(empty.resolution_secs, 0);
        assert_eq!(empty.sample_ts, None);
        assert_eq!(empty.host_cpu_pct, None);
        assert_eq!(empty.memory_bytes, None);
        assert_eq!(empty.apps_from_ts, None);
        assert_eq!(empty.apps_to_ts, None);
        assert!(empty.apps.is_empty());
        Ok(())
    }

    #[test]
    fn brief_rejects_identifiers_and_nonfinite_cpu() {
        for label in [
            "12345",
            "PID 1382",
            "helper (pid 902)",
            "C:\\Users\\private",
            "--secret",
        ] {
            assert!(ReplayBriefApp::from_reading(label, 0.0, 0).is_none());
        }
        assert!(ReplayBriefApp::from_reading("Editor", f64::NAN, 0).is_none());
        assert!(ReplayBriefApp::from_reading("Editor", 0.0, 0).is_some());
    }

    #[test]
    fn brief_filters_unsafe_names_before_limiting_to_five_apps() -> Result<()> {
        let mut db = database()?;
        let names = [
            r"C:\Users\private\app.exe",
            "/Users/private/app",
            "app:private",
            "worker --secret",
            "line\nbreak",
            &"X".repeat(97),
            "应用 A - Beta",
            "B",
            "C",
            "D",
            "E",
            "F",
        ];
        let groups: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                crate::tests::sample_group(&format!("key:{i}"), name, 100.0 - i as f64, 10)
            })
            .collect();
        db.write_hot(
            &crate::tests::sample_host(T, 30.0, 0, 1),
            &groups.iter().collect::<Vec<_>>(),
        )?;
        let replay = db.replay_at(T)?;
        assert_eq!(replay.apps.len(), names.len());
        assert_eq!(
            replay
                .brief
                .apps
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>(),
            ["应用 A - Beta", "B", "C", "D", "E"]
        );
        Ok(())
    }

    #[test]
    fn replay_distinguishes_missing_counters_from_measured_zero() -> Result<()> {
        let mut db = database()?;
        let mut sample = crate::tests::sample_host(T, 12.0, 0, 1);
        sample.pagefile_available = Some(true);
        sample.physical_disk_available = Some(false);
        db.write_hot(&sample, &[])?;
        sample.ts += 5;
        db.write_hot(&sample, &[])?;
        db.mark_recent(sample.ts, "zero")?;
        db.prune(T + 7 * 86_400)?;
        let replay = db.replay_at(T)?;
        assert!(replay.saved);
        assert_eq!(replay.points[0].pagefile_available, Some(true));
        assert_eq!(replay.points[0].physical_disk_available, Some(false));
        let hourly = db.query_timeline_tier("system_hour", T, T + 3600, 20, 3600)?;
        assert_eq!(hourly[0].pagefile_available, Some(true));
        assert_eq!(hourly[0].physical_disk_available, Some(false));
        Ok(())
    }

    #[test]
    fn marks_between_ticks_never_use_a_future_sample() -> Result<()> {
        let mut db = database()?;
        hot(&db, T, 24.0)?;
        assert!(db.replay_at(T - 1)?.points.is_empty());
        assert!(db.mark_recent(T + HOT_TOLERANCE + 1, "stale").is_err());
        db.mark_recent(T + HOT_TOLERANCE, "on boundary")?;
        hot(&db, T + HOT_TOLERANCE + 1, 65.0)?;
        let replay = db.replay_at(T + HOT_TOLERANCE)?;
        assert!(replay.saved);
        assert_eq!(replay.before_cpu, Some(24.0));
        assert_eq!(replay.after_cpu, Some(65.0));
        assert_eq!(db.query_episodes(T, T + 30)?.len(), 1);
        Ok(())
    }

    #[test]
    fn critical_postludes_resume_merge_and_stop_at_the_deadline() -> Result<()> {
        let mut db = database()?;
        hot(&db, T - 900, 40.0)?;
        db.preserve_incident(&incident(T - 900, "warning", 78.0))?;
        for offset in [-301, -300, 0, 10] {
            hot(&db, T + offset, 90.0)?;
        }
        db.preserve_incident(&incident(T, "critical", 90.0))?;
        hot(&db, T + 20, 35.0)?;
        db.finish_captures(T + 30)?;
        db.migrate_recorder()?;
        hot(&db, T + 50, 91.0)?;
        db.preserve_incident(&incident(T + 50, "critical", 91.0))?;
        hot(&db, T + 60, 91.0)?;
        hot(&db, T + 360, 10.0)?;
        hot(&db, T + 361, 11.0)?;
        db.finish_captures(T + 65)?;
        assert!(!db.replay_at(T + 360)?.saved);
        db.finish_captures(T + 450)?;
        db.finish_captures(T + 510)?;
        db.prune(T + 86_400)?;
        let mut stmt = db
            .conn
            .prepare("SELECT ts FROM recorder_system ORDER BY ts")?;
        let saved = stmt
            .query_map([], |r| Ok(r.get::<_, i64>(0)? - T))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(saved, [-300, 0, 10, 20, 50, 60, 360]);
        assert!(db.replay_at(T + 360)?.saved);
        Ok(())
    }

    #[test]
    fn old_cursor_uses_containing_bucket_and_only_prior_complete_baseline_data() -> Result<()> {
        let mut db = database()?;
        for (delta, cpu) in [
            (-8 * 86_400, 98),
            (-3600, 10),
            (-3540, 30),
            (0, 40),
            (60, 60),
            (120, 90),
            (3600, 95),
        ] {
            db.conn.execute(
                "INSERT INTO system_minute(ts, cpu_avg, cpu_user, cpu_system, cpu_peak, mem_used,
                    mem_app, mem_wired, mem_compressed, mem_cached, mem_physical, swap_used,
                    mem_pressure_max, disk_read_bps, disk_write_bps, net_in_bps, net_out_bps,
                    thermal_max, load_1m, sample_count)
                 VALUES (?1, ?2, 0, 0, ?2, 100, 80, 10, 10, 5, 200, 0, 1, 0, 0, 0, 0, 0, 0, 12)",
                params![T + delta, cpu],
            )?;
        }
        let id = db.ensure_app_id("render", "Render", None, None, "application")?;
        db.conn.execute(
            "INSERT INTO app_minute(ts, app_id, cpu_avg, cpu_peak, mem_avg, mem_peak, mem_end,
                wakeups_avg, disk_bytes, proc_count) VALUES (?1, ?2, 135, 180, 10, 12, 10, 1, 0, 2)",
            params![T + 60, id],
        )?;
        db.rollup_pending_hours(T + 7200)?;
        hot(&db, T + 170, 100.0)?;
        hot(&db, T + 172, 100.0)?;
        let recent = db.recent_coverage(T + 81)?;
        assert_eq!(recent.minutes, 3);
        assert_eq!(recent.mean_cpu, Some(80.0 / 3.0));
        assert_eq!(recent.mean_ram, Some(100.0));
        assert_eq!(recent.max_pressure, Some(1));
        let minute = db.replay_at(T + 81)?;
        assert_eq!(minute.resolution_secs, 60);
        assert_eq!(minute.apps[0].name, "Render");
        assert_eq!(minute.before_cpu, Some(40.0));
        assert_eq!(minute.after_cpu, Some(90.0));
        assert_eq!(minute.baseline_cpu, Some(80.0 / 3.0));
        assert_eq!(minute.brief.sample_ts, Some(T + 60));
        assert_eq!(minute.brief.host_cpu_pct, Some(60.0));
        assert_eq!(minute.brief.apps_from_ts, Some(T + 60));
        assert_eq!(minute.brief.apps_to_ts, Some(T + 119));
        assert_eq!(minute.brief.apps[0].cpu_avg, 135.0);
        db.prune(T + 10 * 86_400)?;
        // Minute 59 was never recorded. Minute 1 must still be available
        // from the coarser archive after its minute record expires.
        let gap = db.replay_at(T + 3599)?;
        assert_eq!(gap.resolution_secs, 0);
        assert_eq!(gap.brief.sample_ts, None);
        assert!(gap.brief.apps.is_empty());
        let hourly = db.replay_at(T + 81)?;
        assert_eq!(hourly.resolution_secs, 3600);
        assert_eq!(hourly.brief.sample_ts, Some(T));
        assert_eq!(hourly.brief.apps_from_ts, Some(T));
        assert_eq!(hourly.brief.apps_to_ts, Some(T + 3599));
        assert_eq!(hourly.brief.apps[0].mem_peak, 12);
        assert_eq!(hourly.brief.baseline_cpu, Some(20.0));
        assert_eq!(hourly.apps[0].cpu_peak, 180.0);
        assert_eq!(hourly.before_cpu, Some(20.0));
        assert_eq!(hourly.after_cpu, Some(95.0));
        assert_eq!(hourly.baseline_cpu, Some(20.0));
        assert_eq!(db.replay_at(T + 7200)?.resolution_secs, 0);
        Ok(())
    }

    #[test]
    fn clusters_are_inclusive_and_keep_interleaved_cpu_scopes_separate() -> Result<()> {
        let mut db = database()?;
        let first = db.insert_incident(&incident(T - 10, "warning", 79.0))?;
        let mut app = incident(T + 2, "critical", 501.0);
        app.details_json = r#"{"scope":"app"}"#.into();
        db.insert_incident(&app)?;
        let mut legacy = incident(T + 5, "warning", 320.0);
        legacy.details_json = "invalid legacy JSON".into();
        db.insert_incident(&legacy)?;
        let mut peak = incident(T + 300, "critical", 98.0);
        peak.primary_app_key = Some("app:build".into());
        peak.primary_app_name = Some("Build".into());
        db.insert_incident(&peak)?;
        db.insert_incident(&incident(T + 611, "warning", 70.0))?;
        let episodes = db.query_episodes(T, T + 611)?;
        assert_eq!(episodes.len(), 4);
        assert_eq!(episodes[0].start_ts, T + 611);
        let group = episodes.last().unwrap();
        assert_eq!(
            (group.id, group.start_ts, group.end_ts, group.count),
            (first, T - 10, T + 310, 2)
        );
        assert_eq!(group.scope.as_deref(), Some("host"));
        assert_eq!(group.severity, "critical");
        assert_eq!(group.primary_app_name.as_deref(), Some("Build"));
        assert_eq!(group.peak_value, 98.0);
        assert_eq!(db.query_episodes(T, T)?.len(), 1);
        assert!(db.query_episodes(T + 1, T)?.is_empty());
        assert_eq!(db.query_stats().incident_count, 5);
        Ok(())
    }

    #[test]
    fn read_only_pre_migration_clients_can_still_replay() -> Result<()> {
        let mut db = database()?;
        hot(&db, T, 52.0)?;
        db.insert_incident(&incident(T, "warning", 75.0))?;
        db.conn.execute_batch(
            "DROP TABLE recorder_bookmarks; DROP TABLE recorder_system;
             DROP TABLE recorder_app_hot; DROP TABLE recorder_apps; PRAGMA query_only = ON;",
        )?;
        assert_eq!(db.query_episodes(T, T)?.len(), 1);
        let replay = db.replay_at(T)?;
        assert!(!replay.saved);
        assert_eq!(replay.points[0].cpu_total, 52.0);
        assert_eq!(replay.brief.host_cpu_pct, Some(52.0));
        assert_eq!(replay.brief.gpu_pct, None);
        assert_eq!(replay.brief.power_watts, None);
        assert_eq!(replay.brief.apps_to_ts, Some(T));
        Ok(())
    }
}
