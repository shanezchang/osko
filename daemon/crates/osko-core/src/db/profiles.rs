//! Coverage of complete collector snapshots, independent of the Top-N history tiers.
//! Intervals are right-closed: the rates at `ts` describe the interval ending at `ts`.
use super::{MINUTE_RETENTION_SECS, TelemetryDb};
use crate::models::{AppGroup, DevService};
use anyhow::Result;
use rusqlite::{OptionalExtension, Transaction, params};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, mpsc};

#[derive(Debug, Clone, Serialize)]
pub struct Profile {
    pub kind: String,
    pub key: String,
    pub name: String,
    pub observed_secs: u64,
    pub starts: u64,
    pub cpu_avg: f64,
    pub cpu_peak: f64,
    pub mem_avg: u64,
    pub mem_peak: u64,
    pub io_bytes: u64,
    pub last_ts: i64,
    pub version: Option<String>,
    pub version_changes: u64,
    pub previous_cpu_avg: Option<f64>,
    pub previous_mem_avg: Option<u64>,
    pub previous_version: Option<String>,
}

impl TelemetryDb {
    pub(super) fn migrate_profiles(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS profile_entities (
                id INTEGER PRIMARY KEY, kind TEXT NOT NULL, key TEXT NOT NULL, name TEXT NOT NULL,
                UNIQUE(kind, key)
            );
            CREATE TABLE IF NOT EXISTS profile_versions (
                id INTEGER PRIMARY KEY, entity INTEGER NOT NULL, version TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS profile_versions_entity ON profile_versions(entity, id);
            CREATE TABLE IF NOT EXISTS profile_usage (
                hourly INTEGER NOT NULL, last_ts INTEGER NOT NULL, entity INTEGER NOT NULL,
                first_ts INTEGER NOT NULL, seconds REAL NOT NULL, starts INTEGER NOT NULL,
                cpu_seconds REAL NOT NULL, cpu_peak REAL NOT NULL,
                mem_seconds REAL NOT NULL, mem_peak INTEGER NOT NULL, io_bytes REAL NOT NULL,
                version_id INTEGER, changes INTEGER NOT NULL,
                PRIMARY KEY (hourly, last_ts, entity)
            ) WITHOUT ROWID;",
        )?;
        Ok(())
    }

    /// Compare (from_ts, to_ts] with (from_ts - span, from_ts]. Only include
    /// fully covered batches at a cut edge: never prorate a peak, launch or idle
    /// gap. For exact historical edges align to hours (minutes for recent data).
    pub fn query_profiles(&self, from_ts: i64, to_ts: i64) -> Result<Vec<Profile>> {
        if to_ts <= from_ts || !self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='profile_usage')",
            [], |row| row.get::<_, bool>(0),
        )? {
            // A read-only client can be newer than the daemon. Top-N is not coverage.
            return Ok(Vec::new());
        }
        let prior = from_ts.saturating_sub(to_ts.saturating_sub(from_ts));
        let mut stmt = self.conn.prepare(
            "WITH totals AS (
                SELECT entity, last_ts > ?1 AS current_window,
                       SUM(seconds) AS secs, SUM(starts) AS starts,
                       SUM(cpu_seconds) / NULLIF(SUM(seconds), 0) AS cpu_avg,
                       MAX(cpu_peak) AS cpu_peak,
                       SUM(mem_seconds) / NULLIF(SUM(seconds), 0) AS mem_avg,
                       MAX(mem_peak) AS mem_peak, SUM(io_bytes) AS io_bytes,
                       MAX(last_ts) AS last_seen, MAX(version_id) AS version_id,
                       SUM(changes) AS changes
                FROM profile_usage
                WHERE hourly IN (0, 1) AND last_ts > ?3 AND last_ts <= ?2
                  AND first_ts >= CASE WHEN last_ts > ?1 THEN ?1 ELSE ?3 END
                GROUP BY entity, current_window
            )
            SELECT e.kind, e.key, e.name, c.secs, c.starts, c.cpu_avg, c.cpu_peak,
                   c.mem_avg, c.mem_peak, c.io_bytes, c.last_seen, v.version, c.changes,
                   p.cpu_avg, p.mem_avg, pv.version
            FROM totals c
            JOIN profile_entities e ON e.id = c.entity
            LEFT JOIN totals p ON p.entity = c.entity AND p.current_window = 0
            LEFT JOIN profile_versions v ON v.id = c.version_id
            LEFT JOIN profile_versions pv ON pv.id = p.version_id
            WHERE c.current_window = 1
            ORDER BY c.secs DESC, c.last_seen DESC, e.kind, e.key",
        )?;
        let rows = stmt.query_map(params![from_ts, to_ts, prior], |r| {
            Ok(Profile {
                kind: r.get(0)?,
                key: r.get(1)?,
                name: r.get(2)?,
                observed_secs: r.get::<_, f64>(3)?.round() as u64,
                starts: r.get(4)?,
                cpu_avg: r.get::<_, Option<f64>>(5)?.unwrap_or_default(),
                cpu_peak: r.get(6)?,
                mem_avg: r.get::<_, Option<f64>>(7)?.unwrap_or_default().round() as u64,
                mem_peak: r.get(8)?,
                io_bytes: r.get::<_, f64>(9)?.round() as u64,
                last_ts: r.get(10)?,
                version: r.get(11)?,
                version_changes: r.get(12)?,
                previous_cpu_avg: r.get(13)?,
                previous_mem_avg: r.get::<_, Option<f64>>(14)?.map(|n| n.round() as u64),
                previous_version: r.get(15)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

type Identity = (&'static str, String);
type Process = (i32, u64); // PID, creation time in microseconds

#[derive(Default)]
struct Sample<'a> {
    name: &'a str,
    processes: Vec<Process>,
    cpu: f64,
    mem: u64,
    bps: f64,
    executable: Option<&'a str>,
    executables: Vec<&'a str>,
    package_version: Option<&'a str>,
}

fn eq_path(a: &str, b: &str) -> bool {
    #[cfg(windows)]
    {
        a.eq_ignore_ascii_case(b)
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

// WindowsApps paths include <name>_<version>_<arch>_<resource>_<publisher>.
// Package family, not the versioned installation directory, survives an upgrade.
fn msix(path: &str) -> Option<(String, &str)> {
    let mut parts = path.split(['/', '\\']);
    parts.find(|p| p.eq_ignore_ascii_case("WindowsApps"))?;
    let mut package = parts.next()?.split('_');
    let (name, version, arch, _, publisher) = (
        package.next()?,
        package.next()?,
        package.next()?,
        package.next()?,
        package.next()?,
    );
    if name.is_empty()
        || publisher.is_empty()
        || arch.is_empty()
        || package.next().is_some()
        || version.split('.').count() != 4
        || !version.split('.').all(|s| s.parse::<u16>().is_ok())
    {
        return None;
    }
    Some((
        format!("msix:{name}_{publisher}").to_ascii_lowercase(),
        version,
    ))
}

fn rate(n: f64) -> f64 {
    if n.is_finite() { n.max(0.0) } else { 0.0 }
}

// Normalize collector-provided absolute paths without touching the filesystem.
// Unix case is significant. A project key is a directory, never a command line.
fn project(cwd: &str) -> Option<(String, &str)> {
    let cwd = cwd.strip_prefix(r"\\?\").unwrap_or(cwd);
    if cwd.starts_with('/') {
        let path = cwd.trim_end_matches('/');
        return (!path.is_empty()).then(|| (path.to_owned(), path.rsplit('/').next().unwrap()));
    }
    let bytes = cwd.as_bytes();
    if !cwd.starts_with(r"\\")
        && !matches!(bytes, [b'a'..=b'z' | b'A'..=b'Z', b':', b'/' | b'\\', ..])
    {
        return None;
    }
    let path = cwd.trim_end_matches(['/', '\\']);
    let (_, name) = path.rsplit_once(['/', '\\'])?;
    Some((path.replace('/', "\\").to_ascii_lowercase(), name))
}

fn snapshot<'a>(
    groups: &'a [AppGroup],
    services: &'a [DevService],
) -> HashMap<Identity, Sample<'a>> {
    let mut out = HashMap::with_capacity(groups.len() + services.len());
    let mut io: HashMap<_, _> = services.iter().map(|s| (s.pid, None)).collect();
    let mut seen = std::collections::HashSet::with_capacity(groups.len());
    for group in groups {
        if group.key.is_empty() || !seen.insert(&group.key) {
            continue;
        }
        let (key, package_version) = group
            .bundle_path
            .as_deref()
            .or_else(|| group.key.strip_prefix("app:"))
            .and_then(msix)
            .map_or_else(|| (group.key.clone(), None), |(key, v)| (key, Some(v)));
        let sample = out.entry(("app", key)).or_insert_with(|| {
            let executables = if package_version.is_some() {
                Vec::new()
            } else {
                version_candidates(group)
            };
            let executable = executables.first().copied();
            Sample {
                name: &group.name,
                processes: Vec::with_capacity(group.processes.len()),
                executable,
                executables,
                package_version,
                ..Default::default()
            }
        });
        // Old and new package processes can overlap during an update.
        if sample.package_version != package_version {
            sample.package_version = None;
        }
        sample.cpu += rate(group.cpu_instant);
        sample.mem = sample.mem.saturating_add(group.mem_bytes);
        sample.bps += rate(group.disk_read_bps) + rate(group.disk_write_bps);
        for p in &group.processes {
            let process = (p.pid, p.started_us);
            sample.processes.push(process);
            if let Some(measured) = io.get_mut(&p.pid) {
                let bps = rate(p.disk_read_bps.unwrap_or_default())
                    + rate(p.disk_write_bps.unwrap_or_default());
                *measured = Some((p.started_us, bps));
            }
        }
    }
    for s in services {
        let Some((path, name)) = s.cwd.as_deref().and_then(project) else {
            continue;
        };
        let process = (s.pid, s.started_us);
        // Ignore stale service rows for a recycled PID. Consume each matched
        // process once even if it advertises several services or ports.
        if let Some(Some((born, _))) = io.get(&s.pid)
            && *born != s.started_us
        {
            continue;
        }
        let Some(measured) = io.remove(&s.pid) else {
            continue;
        };
        let bps = measured.map_or(0.0, |(_, value)| value);
        let entry = out.entry(("project", path)).or_insert_with(|| Sample {
            name,
            ..Default::default()
        });
        entry.processes.push(process);
        entry.cpu += rate(s.cpu_pct);
        entry.mem = entry.mem.saturating_add(s.mem_bytes);
        entry.bps += bps;
    }
    out
}

#[derive(Default)]
struct Batch {
    name: String,
    first_ts: i64,
    last_ts: i64,
    seconds: f64,
    starts: u64,
    cpu_seconds: f64,
    cpu_peak: f64,
    mem_seconds: f64,
    mem_peak: u64,
    io_bytes: f64,
    versions: Vec<Arc<str>>,
}

impl Batch {
    fn add(
        &mut self,
        sample: &Sample<'_>,
        ts: i64,
        seconds: f64,
        start: bool,
        version: Option<Arc<str>>,
    ) {
        self.last_ts = ts;
        self.seconds += seconds;
        self.starts += u64::from(start);
        self.cpu_seconds += sample.cpu * seconds;
        self.cpu_peak = self.cpu_peak.max(sample.cpu);
        self.mem_seconds += sample.mem as f64 * seconds;
        self.mem_peak = self.mem_peak.max(sample.mem);
        self.io_bytes += sample.bps * seconds;
        if let Some(v) = version
            && self.versions.last() != Some(&v)
        {
            self.versions.push(v);
        }
    }

    // A version ID is monotone, so MAX(id) is the last *observed* version,
    // including downgrades. Unknown versions neither erase history nor imply a change.
    fn versions(&self, tx: &Transaction<'_>, entity: &mut Entity) -> Result<(Option<i64>, u64)> {
        if self.versions.is_empty() {
            return Ok((None, 0));
        }
        if entity.version.is_none() {
            entity.version = tx.prepare_cached(
                "SELECT id, version FROM profile_versions WHERE entity = ?1 ORDER BY id DESC LIMIT 1"
            )?.query_row([entity.id], |r| Ok((r.get(0)?, r.get::<_, String>(1)?.into()))).optional()?;
        }
        let mut changes = 0;
        for version in &self.versions {
            if entity.version.as_ref().is_some_and(|(_, s)| s == version) {
                continue;
            }
            changes += u64::from(entity.version.is_some());
            let id = tx
                .prepare_cached(
                    "INSERT INTO profile_versions(entity, version) VALUES (?1, ?2) RETURNING id",
                )?
                .query_row(params![entity.id, version.as_ref()], |r| r.get(0))?;
            entity.version = Some((id, version.clone()));
        }
        Ok((entity.version.as_ref().map(|v| v.0), changes))
    }
}

struct Entity {
    id: i64,
    name: String,
    version: Option<(i64, Arc<str>)>,
}

/// Only the current collector session can establish continuity. No PID or
/// process command line is needed in the database.
#[derive(Default)]
pub struct ProfileTracker {
    last_ts: Option<i64>,
    previous: HashMap<Identity, Vec<Process>>,
    active_exe: HashMap<Identity, Arc<str>>,
    pending: BTreeMap<i64, HashMap<Identity, Batch>>,
    entities: HashMap<Identity, Entity>,
    compacted_until: Option<i64>,
    versions: VersionCache,
}

impl ProfileTracker {
    pub fn observe(
        &mut self,
        db: &mut TelemetryDb,
        ts: i64,
        dt_secs: f64,
        groups: &[AppGroup],
        services: &[DevService],
    ) -> Result<()> {
        if ts < 0 {
            return Ok(());
        }
        if self.pending.len() > 2 {
            // A persistently failing store must not turn into an unbounded
            // in-memory history. Retry the backlog before admitting more ticks.
            self.previous.clear();
            self.flush(db)?;
        }
        if self.last_ts.is_none() {
            // Two indexed seeks. Do not replay an already committed interval
            // after a restart or a wall-clock correction.
            self.last_ts = db.conn.query_row(
                "SELECT MAX(t) FROM (SELECT MAX(last_ts) AS t FROM profile_usage WHERE hourly=0
                 UNION ALL SELECT MAX(last_ts) FROM profile_usage WHERE hourly=1)",
                [],
                |r| r.get(0),
            )?;
        }
        if self.last_ts.is_some_and(|last| ts <= last) {
            return Ok(());
        }
        let last = self.last_ts.unwrap_or(ts);
        let wall = ts.saturating_sub(last);
        // The collector normally ticks every 2 or 5 seconds. A suspended host,
        // empty enumeration, invalid delta or clock jump establishes a new baseline.
        let valid = !self.previous.is_empty()
            && (1..=15).contains(&wall)
            && dt_secs.is_finite()
            && dt_secs > 0.0
            && dt_secs <= 15.0
            && (dt_secs - wall as f64).abs() <= 2.0;
        let mut next = HashMap::with_capacity(groups.len() + services.len());
        let mut next_exe = HashMap::with_capacity(self.active_exe.len());
        let samples = snapshot(groups, services);
        self.versions.poll(ts, &samples);
        for (key, sample) in samples {
            let previous = self.previous.get(&key);
            let continuous = previous.is_some_and(|ids| {
                ids.is_empty()
                    || sample.processes.is_empty()
                    || sample.processes.iter().any(|p| ids.contains(p))
            });
            // A launch belongs to the *group*, not each helper. A new key,
            // changed cwd or disjoint PID set alone is not evidence of launch.
            let oldest = sample.processes.iter().map(|p| p.1).min().unwrap_or(0);
            let born = (oldest / 1_000_000) as i64;
            let start = valid && !continuous && oldest > 0 && (last..=ts).contains(&born);
            let version = if let Some(pkg) = sample.package_version {
                Some(Arc::<str>::from(pkg))
            } else if let Some(prev) = continuous.then(|| self.active_exe.get(&key)).flatten() {
                // Keep the version source pinned during a continuous session so
                // short-lived helpers or sibling binaries (e.g. Docker Desktop
                // spawning docker.exe, or WSL mixing msrdc.exe and wsl.exe) do
                // not record spurious version flips.
                let prev = prev.clone();
                let resolved = if sample.executables.iter().any(|p| eq_path(p, &prev)) {
                    self.versions.get(&prev, ts, false)
                } else {
                    None
                };
                next_exe.insert(key.clone(), prev);
                resolved
            } else {
                let mut resolved = None;
                for path in &sample.executables {
                    if self.versions.is_known_missing(path, ts, start) {
                        continue;
                    }
                    if let Some(v) = self.versions.get(path, ts, start) {
                        next_exe.insert(key.clone(), Arc::<str>::from(*path));
                        resolved = Some(v);
                    }
                    // Wait for the highest-priority pending candidate before falling back.
                    break;
                }
                resolved
            };
            if valid && (continuous || start) {
                let age = if start {
                    ((ts - born) as f64 - (oldest % 1_000_000) as f64 / 1_000_000.0).max(0.0)
                } else {
                    wall as f64
                };
                let seconds = dt_secs.min(age);
                let begin = ts - seconds.ceil() as i64;
                let minute = (ts - 1).div_euclid(60) * 60;
                // Split a tick crossing a minute/hour edge, counting a launch once.
                let right = seconds.min((ts - minute) as f64);
                if seconds > right {
                    self.batch(minute - 60, &key, sample.name, begin).add(
                        &sample,
                        minute,
                        seconds - right,
                        start,
                        None,
                    );
                }
                self.batch(minute, &key, sample.name, begin.max(minute))
                    .add(&sample, ts, right, start && seconds == right, version);
            }
            next.insert(key, sample.processes);
        }
        self.previous = next;
        self.active_exe = next_exe;
        self.last_ts = Some(ts);
        // Keep the leading fraction of the new minute in memory; otherwise a
        // non-aligned sampling cadence would double the number of stored rows.
        self.flush_before(db, ts.div_euclid(60) * 60)
    }

    fn batch(&mut self, minute: i64, key: &Identity, name: &str, first_ts: i64) -> &mut Batch {
        self.pending
            .entry(minute)
            .or_default()
            .entry(key.clone())
            .or_insert_with(|| Batch {
                name: name.to_string(),
                first_ts,
                ..Default::default()
            })
    }

    pub fn flush(&mut self, db: &mut TelemetryDb) -> Result<()> {
        self.flush_before(db, i64::MAX)
    }

    fn flush_before(&mut self, db: &mut TelemetryDb, before: i64) -> Result<()> {
        if self.pending.range(..before).next().is_none() {
            return Ok(());
        }
        let tx = db.conn.transaction()?;
        // On any error drop the cache, including IDs issued by a rolled-back
        // transaction. The pending batches remain available for an exact retry.
        let mut entities = std::mem::take(&mut self.entities);
        {
            let mut lookup = tx.prepare_cached(
                "SELECT id FROM profile_entities WHERE kind = ?1 AND key = ?2 AND name = ?3",
            )?;
            let mut upsert = tx.prepare_cached(
                "INSERT INTO profile_entities(kind, key, name) VALUES (?1, ?2, ?3)
                 ON CONFLICT(kind, key) DO UPDATE SET name = excluded.name RETURNING id",
            )?;
            let mut insert = tx.prepare_cached(
                "INSERT INTO profile_usage(hourly, last_ts, entity, first_ts, seconds, starts,
                   cpu_seconds, cpu_peak, mem_seconds, mem_peak, io_bytes, version_id, changes)
                 VALUES (0, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )?;
            let mut usage = Vec::new();
            for (_, rows) in self.pending.range(..before) {
                for (key, b) in rows {
                    let entity = if let Some(e) = entities.get_mut(key).filter(|e| e.name == b.name)
                    {
                        e
                    } else {
                        let args = params![key.0, key.1, b.name];
                        let id = match lookup.query_row(args, |r| r.get(0)).optional()? {
                            Some(id) => id,
                            None => upsert.query_row(args, |r| r.get(0))?,
                        };
                        entities
                            .entry(key.clone())
                            .insert_entry(Entity {
                                id,
                                name: b.name.clone(),
                                version: None,
                            })
                            .into_mut()
                    };
                    let (version, changes) = b.versions(&tx, entity)?;
                    usage.push((entity.id, b, version, changes));
                }
                // Append in WITHOUT ROWID primary-key order, not HashMap order.
                usage.sort_unstable_by_key(|(id, b, ..)| (b.last_ts, *id));
                for (id, b, version, changes) in usage.drain(..) {
                    insert.execute(params![
                        b.last_ts,
                        id,
                        b.first_ts,
                        b.seconds,
                        b.starts,
                        b.cpu_seconds,
                        b.cpu_peak,
                        b.mem_seconds,
                        b.mem_peak.min(i64::MAX as u64),
                        b.io_bytes,
                        version,
                        changes
                    ])?;
                }
            }
        }
        // Move only whole hours. This also catches up after downtime. The two
        // resolutions never overlap, even if the transaction is retried.
        let cutoff = self
            .last_ts
            .unwrap_or_default()
            .saturating_sub(MINUTE_RETENTION_SECS)
            .div_euclid(3600)
            * 3600;
        if self.compacted_until != Some(cutoff) {
            tx.execute(
                "INSERT INTO profile_usage(hourly, last_ts, entity, first_ts, seconds, starts,
                    cpu_seconds, cpu_peak, mem_seconds, mem_peak, io_bytes, version_id, changes)
                 SELECT 1, MAX(last_ts), entity, MIN(first_ts), SUM(seconds), SUM(starts),
                    SUM(cpu_seconds), MAX(cpu_peak), SUM(mem_seconds), MAX(mem_peak),
                    SUM(io_bytes), MAX(version_id), SUM(changes)
                 FROM profile_usage WHERE hourly=0 AND last_ts <= ?1
                 GROUP BY (last_ts-1)/3600, entity",
                [cutoff],
            )?;
            tx.execute(
                "DELETE FROM profile_usage WHERE hourly=0 AND last_ts <= ?1",
                [cutoff],
            )?;
        }
        tx.commit()?;
        self.compacted_until = Some(cutoff);
        entities.retain(|key, _| self.previous.contains_key(key));
        self.entities = entities;
        self.pending.retain(|minute, _| *minute >= before);
        Ok(())
    }
}

// Resolve metadata on one bounded worker, never on the collector thread. Both
// positive and negative lookups are cached; a busy queue can retry next tick.
type VersionEntry = (i64, bool, Option<Arc<str>>);

#[derive(Default)]
struct VersionCache {
    worker: Option<VersionWorker>,
    // (requested_ts, resolved, version)
    entries: HashMap<Arc<str>, VersionEntry>,
}

struct VersionWorker {
    requests: mpsc::SyncSender<(Arc<str>, i64)>,
    results: mpsc::Receiver<(Arc<str>, i64, Option<Arc<str>>)>,
}

impl VersionWorker {
    fn spawn() -> Option<Self> {
        let (requests, rx) = mpsc::sync_channel::<(Arc<str>, i64)>(64);
        let (tx, results) = mpsc::channel();
        std::thread::Builder::new()
            .name("osko-versions".into())
            .spawn(move || {
                for (path, requested) in rx {
                    let value = read_version(&path).map(Arc::<str>::from);
                    if tx.send((path, requested, value)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { requests, results })
    }
}

impl VersionCache {
    fn poll(&mut self, ts: i64, samples: &HashMap<Identity, Sample<'_>>) {
        if let Some(worker) = &self.worker {
            for (path, requested, version) in worker.results.try_iter() {
                if let Some((time, resolved, value)) = self.entries.get_mut(&path)
                    && *time == requested
                {
                    *resolved = true;
                    *value = version;
                }
            }
        }
        // Bound churn from short-lived executables without evicting a large
        // live set (a hard admission cap would starve version discovery).
        let live = (self.entries.len() > 1024).then(|| {
            samples
                .values()
                .filter_map(|s| s.executable)
                .collect::<std::collections::HashSet<_>>()
        });
        self.entries.retain(|path, (time, _, _)| {
            ts.saturating_sub(*time) < 1800
                && live.as_ref().is_none_or(|set| set.contains(path.as_ref()))
        });
    }

    fn is_known_missing(&self, path: &str, ts: i64, restarted: bool) -> bool {
        !restarted
            && self.entries.get(path).is_some_and(|(time, resolved, value)| {
                *resolved && value.is_none() && ts.saturating_sub(*time) < 900
            })
    }

    fn get(&mut self, path: &str, ts: i64, restarted: bool) -> Option<Arc<str>> {
        if restarted {
            self.entries.remove(path);
        }
        let old = self.entries.get(path);
        let value = old.and_then(|(_, _, v)| v.clone());
        if old.is_some_and(|(time, _, _)| ts.saturating_sub(*time) < 900) {
            return value;
        }
        if self.worker.is_none() {
            self.worker = VersionWorker::spawn();
        }
        let path: Arc<str> = path.into();
        if self
            .worker
            .as_ref()?
            .requests
            .try_send((path.clone(), ts))
            .is_ok()
        {
            self.entries.insert(path, (ts, false, value.clone()));
        }
        value
    }
}

#[cfg(any(windows, test))]
fn is_valid_windows_exe(path: &str) -> bool {
    let p = path.as_bytes();
    let has_drive = p.len() >= 3 && p[0].is_ascii_alphabetic() && p[1] == b':' && matches!(p[2], b'\\' | b'/');
    has_drive
        && !path.starts_with(r"\\")
        && path
            .rsplit(['\\', '/'])
            .next()
            .is_some_and(|name| name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(".exe"))
}

#[cfg(any(windows, test))]
fn windows_version_candidates(group: &AppGroup) -> Vec<&str> {
    // Prefer the shallowest executable in the install tree so nested CLI tools
    // (e.g. resources\bin\docker.exe) do not outrank the top-level app binary
    // (e.g. Docker Desktop.exe) solely by matching the folder name. Within the
    // same depth, prefer a matching stem, then the oldest known start time.
    let mut ranked: Vec<_> = group
        .processes
        .iter()
        .filter_map(|p| {
            let path = p.path.as_deref()?;
            if !is_valid_windows_exe(path) {
                return None;
            }
            let file_name = path.rsplit(['\\', '/']).next()?;
            let stem = &file_name[..file_name.len() - 4];
            let matches = stem.eq_ignore_ascii_case(&group.name);
            let depth = path.split(['\\', '/']).filter(|s| !s.is_empty()).count();
            Some((depth, !matches, p.started_us == 0, p.started_us, path))
        })
        .collect();
    ranked.sort_unstable();
    let mut out: Vec<&str> = Vec::with_capacity(ranked.len());
    for (_, _, _, _, path) in ranked {
        if !out.iter().any(|p| p.eq_ignore_ascii_case(path)) {
            out.push(path);
        }
    }
    if out.is_empty()
        && let Some(bundle) = group.bundle_path.as_deref().filter(|p| is_valid_windows_exe(p))
    {
        out.push(bundle);
    }
    out
}

#[cfg(windows)]
fn version_candidates(group: &AppGroup) -> Vec<&str> {
    windows_version_candidates(group)
}

#[cfg(windows)]
fn read_version(path: &str) -> Option<String> {
    use std::ffi::c_void;
    #[link(name = "version")]
    unsafe extern "system" {
        fn GetFileVersionInfoSizeW(path: *const u16, handle: *mut u32) -> u32;
        fn GetFileVersionInfoW(path: *const u16, handle: u32, len: u32, data: *mut c_void) -> i32;
        fn VerQueryValueW(
            data: *const c_void,
            key: *const u16,
            out: *mut *mut c_void,
            len: *mut u32,
        ) -> i32;
    }
    let wide: Vec<_> = path.encode_utf16().chain([0]).collect();
    // SAFETY: the NUL-terminated inputs and owned metadata buffer outlive all
    // calls. The root value points into that buffer; copy the fixed DWORDs
    // unaligned only after checking the returned size and signature.
    unsafe {
        let mut handle = 0;
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), &mut handle);
        if !(1..=1024 * 1024).contains(&size) {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut root = std::ptr::null_mut();
        let mut len = 0;
        if VerQueryValueW(
            data.as_ptr().cast(),
            [b'\\' as u16, 0].as_ptr(),
            &mut root,
            &mut len,
        ) == 0
            || root.is_null()
            || len < 16
        {
            return None;
        }
        let offset = root.addr().checked_sub(data.as_ptr().addr())?;
        let fixed = data.get(offset..)?.get(..16)?;
        let [signature, _, hi, lo] = fixed.as_ptr().cast::<[u32; 4]>().read_unaligned();
        if signature != 0xfeef04bd || (hi == 0 && lo == 0) {
            return None;
        }
        Some(format!(
            "{}.{}.{}.{}",
            hi >> 16,
            hi & 0xffff,
            lo >> 16,
            lo & 0xffff
        ))
    }
}

#[cfg(target_os = "macos")]
fn version_candidates(group: &AppGroup) -> Vec<&str> {
    group
        .bundle_path
        .as_deref()
        .filter(|p| p.starts_with('/') && p.ends_with(".app"))
        .into_iter()
        .collect()
}

#[cfg(target_os = "macos")]
fn read_version(path: &str) -> Option<String> {
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr::null;
    type Ref = *const c_void;
    const UTF8: u32 = 0x08000100;
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(
            alloc: Ref,
            path: *const u8,
            len: isize,
            directory: u8,
        ) -> Ref;
        fn CFBundleCopyInfoDictionaryForURL(url: Ref) -> Ref;
        fn CFStringCreateWithCString(alloc: Ref, bytes: *const c_char, encoding: u32) -> Ref;
        fn CFDictionaryGetValue(dict: Ref, key: Ref) -> Ref;
        fn CFGetTypeID(value: Ref) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFStringGetCString(value: Ref, buffer: *mut c_char, len: isize, encoding: u32) -> u8;
        fn CFRelease(value: Ref);
    }
    // SAFETY: only non-null Create/Copy results are released. Dictionary
    // values are borrowed, type checked and copied before the dictionary dies.
    unsafe {
        let url =
            CFURLCreateFromFileSystemRepresentation(null(), path.as_ptr(), path.len() as isize, 1);
        if url.is_null() {
            return None;
        }
        let info = CFBundleCopyInfoDictionaryForURL(url);
        CFRelease(url);
        if info.is_null() {
            return None;
        }
        let version = [c"CFBundleShortVersionString", c"CFBundleVersion"]
            .into_iter()
            .find_map(|field| {
                let key = CFStringCreateWithCString(null(), field.as_ptr(), UTF8);
                if key.is_null() {
                    return None;
                }
                let value = CFDictionaryGetValue(info, key);
                CFRelease(key);
                let mut buffer = [0 as c_char; 128];
                if value.is_null()
                    || CFGetTypeID(value) != CFStringGetTypeID()
                    || CFStringGetCString(value, buffer.as_mut_ptr(), buffer.len() as isize, UTF8)
                        == 0
                {
                    return None;
                }
                let text = CStr::from_ptr(buffer.as_ptr()).to_str().ok()?.trim();
                (!text.is_empty() && !text.chars().any(char::is_control)).then(|| text.to_owned())
            });
        CFRelease(info);
        version
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn version_candidates(_: &AppGroup) -> Vec<&str> {
    Vec::new()
}
#[cfg(not(any(windows, target_os = "macos")))]
fn read_version(_: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ProcessItem;
    use std::path::Path;

    fn db() -> TelemetryDb {
        TelemetryDb::open_rw(Path::new(":memory:")).unwrap()
    }

    fn process(pid: i32, born: u64) -> ProcessItem {
        ProcessItem {
            pid,
            ppid: 0,
            uid: 1,
            started_us: born * 1_000_000,
            name: "dev".into(),
            path: None,
            cwd: None,
            cpu_pct: None,
            mem_bytes: None,
            mem_is_rss: true,
            wakeups_per_sec: None,
            disk_read_bps: Some(1.0),
            disk_write_bps: Some(2.0),
            source: "native".into(),
            attribution: "exe".into(),
            listening_ports: vec![],
        }
    }

    fn app() -> AppGroup {
        AppGroup {
            key: "app:dev".into(),
            name: "dev".into(),
            bundle_id: None,
            bundle_path: None,
            category: "application".into(),
            cpu_instant: 10.0,
            cpu_30s: 900.0,
            mem_bytes: 100,
            footprint_bytes: None,
            resident_bytes: None,
            has_rss: true,
            has_ps_fallback: false,
            wakeups_per_sec: 0.0,
            disk_read_bps: 5.0,
            disk_write_bps: 10.0,
            process_count: 1,
            primary_attribution: "exe".into(),
            can_terminate: true,
            listening_ports: vec![],
            processes: vec![process(1, 1)],
        }
    }

    fn service(pid: i32, cwd: &str) -> DevService {
        DevService {
            pid,
            name: "dev".into(),
            runtime: "node".into(),
            parent_app: None,
            group_key: "app:dev".into(),
            cwd: Some(cwd.into()),
            ports: vec![],
            cpu_pct: 5.0,
            mem_bytes: 200,
            wakeups_per_sec: 0.0,
            started_us: 1_000_000,
            path: None,
        }
    }

    #[test]
    fn time_weighted_full_groups_and_distinct_project_processes() -> Result<()> {
        let mut db = db();
        let mut tracker = ProfileTracker::default();
        let mut group = app();
        group.processes.push(process(2, 1));
        let services = [
            DevService {
                started_us: 500_000,
                ..service(1, "/stale")
            },
            service(1, r"D:\Code\osko\"),
            service(1, "D:/code/osko"),
            service(2, "d:/code/OSKO"),
            service(3, ""),
        ];
        tracker.observe(&mut db, 120, 5.0, std::slice::from_ref(&group), &services)?;
        tracker.observe(
            &mut db,
            122,
            2.0,
            &[group.clone(), group.clone()],
            &services,
        )?;
        group.cpu_instant = 24.0;
        group.mem_bytes = 240;
        tracker.observe(&mut db, 127, 5.0, &[group], &services)?;
        tracker.flush(&mut db)?;
        tracker.flush(&mut db)?;
        let profiles = db.query_profiles(120, 127)?;
        assert_eq!(profiles.len(), 2);
        let app = &profiles[0];
        assert_eq!(
            (app.kind.as_str(), app.observed_secs, app.starts),
            ("app", 7, 0)
        );
        assert_eq!(
            (app.cpu_avg, app.cpu_peak, app.mem_avg, app.mem_peak),
            (20.0, 24.0, 200, 240)
        );
        assert_eq!(app.io_bytes, 105);
        assert!(app.version.is_none() && app.previous_cpu_avg.is_none());
        let project = &profiles[1];
        assert_eq!(
            (project.kind.as_str(), project.key.as_str()),
            ("project", r"d:\code\osko")
        );
        assert_eq!(
            (project.observed_secs, project.starts, project.io_bytes),
            (7, 0, 42)
        );
        assert_eq!((project.cpu_avg, project.mem_avg), (10.0, 400));
        Ok(())
    }

    #[test]
    fn pid_reuse_not_helper_churn_and_no_coverage_across_restarts_or_gaps() -> Result<()> {
        let mut db = db();
        let mut tracker = ProfileTracker::default();
        let mut group = app();
        for ts in [100, 105] {
            tracker.observe(&mut db, ts, 5.0, std::slice::from_ref(&group), &[])?;
        }
        group.processes.push(process(2, 109)); // helper joining an existing app
        tracker.observe(&mut db, 110, 5.0, std::slice::from_ref(&group), &[])?;
        group.processes = vec![process(1, 113)]; // recycled PID, only two observed seconds
        let groups = [group];
        for ts in [115, 115, 114] {
            tracker.observe(&mut db, ts, 5.0, &groups, &[])?;
        }
        tracker.observe(&mut db, 120, 5.0, &[], &[])?;
        for ts in [125, 130, 1000] {
            tracker.observe(&mut db, ts, 5.0, &groups, &[])?;
        }
        tracker.observe(&mut db, 1005, f64::NAN, &groups, &[])?;
        tracker.observe(&mut db, 1010, 5.0, &groups, &[])?;
        tracker.flush(&mut db)?;
        let mut restarted = ProfileTracker::default();
        for ts in [1000, 1005, 1010, 2000, 2005] {
            restarted.observe(&mut db, ts, 5.0, &groups, &[])?;
        }
        restarted.flush(&mut db)?;
        let profiles = db.query_profiles(0, 2005)?;
        assert_eq!(profiles.len(), 1);
        let p = &profiles[0];
        assert_eq!((p.observed_secs, p.starts, p.last_ts), (27, 1, 2005));
        assert!(db.query_profiles(130, 1000)?.is_empty());
        assert!(db.query_profiles(1010, 2000)?.is_empty());
        Ok(())
    }

    #[test]
    fn equal_windows_and_package_downgrade_survive_hour_compaction() -> Result<()> {
        let mut db = db();
        let mut tracker = ProfileTracker::default();
        let mut group = app();
        group.bundle_path =
            Some(r"C:\Program Files\WindowsApps\Dev.App_10.1.0.0_x64__publisher".into());
        group.cpu_instant = 20.0;
        for ts in [3593, 3598, 3603] {
            tracker.observe(&mut db, ts, 5.0, std::slice::from_ref(&group), &[])?;
        }
        group.key = "app:updated".into();
        group.bundle_path =
            Some(r"C:\Program Files\WindowsApps\Dev.App_1.0.0.0_x64__publisher".into());
        group.cpu_instant = 60.0;
        group.mem_bytes = 500;
        group.processes = vec![process(3, 3604)];
        let groups = [group];
        tracker.observe(&mut db, 3605, 2.0, &groups, &[])?;
        tracker.flush(&mut db)?;
        for compact in [false, true] {
            if compact {
                let later = MINUTE_RETENTION_SECS + 10800;
                for ts in [later, later + 5] {
                    tracker.observe(&mut db, ts, 5.0, &groups, &[])?;
                }
                tracker.flush(&mut db)?;
                assert_eq!(
                    db.conn.query_row(
                        "SELECT COUNT(*) FROM profile_usage WHERE hourly=1",
                        [],
                        |r| r.get::<_, i64>(0)
                    )?,
                    2
                );
            }
            let current = db.query_profiles(3600, 3610)?;
            assert_eq!(current.len(), 1);
            let p = &current[0];
            assert_eq!(p.key, "msix:dev.app_publisher");
            assert_eq!((p.observed_secs, p.starts, p.version_changes), (4, 1, 1));
            assert_eq!((p.cpu_avg, p.mem_avg, p.io_bytes), (30.0, 200, 60));
            assert_eq!(
                (p.previous_cpu_avg, p.previous_mem_avg),
                (Some(20.0), Some(100))
            );
            assert_eq!(p.previous_version.as_deref(), Some("10.1.0.0"));
            assert_eq!(p.version.as_deref(), Some("1.0.0.0"));
            assert_eq!(db.query_profiles(3590, 3600)?[0].observed_secs, 7);
            assert!(db.query_profiles(3605, 3610)?.is_empty());
            assert!(db.query_profiles(3605, 3605)?.is_empty());
            assert!(db.query_profiles(3610, 3600)?.is_empty());
        }
        Ok(())
    }

    #[test]
    fn steady_minutes_only_write_usage_and_keep_all_groups() -> Result<()> {
        let mut db = db();
        let mut tracker = ProfileTracker::default();
        let mut groups: Vec<_> = (0..128)
            .map(|i| AppGroup {
                key: format!("app:{i}"),
                ..app()
            })
            .collect();
        tracker.observe(&mut db, 60, 0.0, &groups, &[])?;
        // First batch creates each entity; steady state inserts usage
        // only. A subsequent rename changes just that entity.
        for (start, writes) in [(60, 256), (120, 128), (180, 129)] {
            if start == 180 {
                groups[0].name = "renamed".into();
            }
            let before = db.conn.total_changes();
            for ts in (start + 5..=start + 60).step_by(5) {
                tracker.observe(&mut db, ts, 5.0, &groups, &[])?;
            }
            assert_eq!(db.conn.total_changes() - before, writes);
        }
        let profiles = db.query_profiles(60, 240)?;
        assert_eq!(profiles.len(), groups.len());
        assert!(profiles.iter().all(|p| p.observed_secs == 180));
        assert_eq!(profiles[0].name, "renamed");
        tracker.observe(&mut db, 245, 5.0, &groups[..1], &[])?;
        tracker.flush(&mut db)?;
        assert_eq!(tracker.entities.len(), 1);
        Ok(())
    }

    #[test]
    fn version_cache_pressure_evicts_inactive_paths_only() {
        let mut cache = VersionCache::default();
        for i in 0..1100 {
            cache.entries.insert(format!("p{i}").into(), (1, true, None));
        }
        let samples = HashMap::from([(
            ("app", "foo".into()),
            Sample {
                executable: Some("p1"),
                ..Default::default()
            },
        )]);
        cache.poll(2, &samples);
        assert_eq!(cache.entries.len(), 1);
        assert!(cache.entries.contains_key("p1"));
    }

    #[test]
    fn failed_batch_is_atomic_retryable_and_legacy_read_is_empty() -> Result<()> {
        let mut db = db();
        let mut tracker = ProfileTracker::default();
        for ts in [5, 10] {
            tracker.observe(&mut db, ts, 5.0, &[app()], &[])?;
        }
        db.conn.execute_batch(
            "CREATE TRIGGER fail_profiles BEFORE INSERT ON profile_usage
            BEGIN SELECT RAISE(ABORT, 'test rollback'); END;",
        )?;
        assert!(tracker.flush(&mut db).is_err());
        assert!(db.query_profiles(0, 10)?.is_empty());
        db.conn.execute_batch("DROP TRIGGER fail_profiles;")?;
        tracker.flush(&mut db)?;
        assert_eq!(db.query_profiles(0, 10)?[0].observed_secs, 5);
        db.conn.execute_batch("DROP TABLE profile_usage;")?;
        assert!(db.query_profiles(0, 10)?.is_empty());
        Ok(())
    }

    #[test]
    fn windows_version_candidates_prefer_shallow_main_over_nested_cli() {
        let mut desktop = process(10, 100);
        desktop.path = Some(r"C:\Program Files\Docker\Docker\Docker Desktop.exe".into());
        let mut backend = process(11, 101);
        backend.path = Some(r"C:\Program Files\Docker\Docker\resources\com.docker.backend.exe".into());
        let mut cli = process(12, 200);
        cli.path = Some(r"C:\Program Files\Docker\Docker\resources\bin\docker.exe".into());
        let mut unknown_birth = process(13, 0);
        unknown_birth.path = Some(r"C:\Program Files\Docker\Docker\zzz-helper.exe".into());
        let group = AppGroup {
            key: r"app:c:\program files\docker".into(),
            name: "Docker".into(),
            processes: vec![cli, backend, unknown_birth, desktop],
            ..app()
        };
        assert_eq!(
            windows_version_candidates(&group),
            vec![
                r"C:\Program Files\Docker\Docker\Docker Desktop.exe",
                r"C:\Program Files\Docker\Docker\zzz-helper.exe",
                r"C:\Program Files\Docker\Docker\resources\com.docker.backend.exe",
                r"C:\Program Files\Docker\Docker\resources\bin\docker.exe",
            ]
        );
    }

    #[cfg(windows)]
    #[test]
    fn continuous_session_pins_version_across_sibling_executables() -> Result<()> {
        let mut db = db();
        let mut tracker = ProfileTracker::default();
        let desktop_exe = r"C:\Program Files\Docker\Docker\Docker Desktop.exe";
        let cli_exe = r"C:\Program Files\Docker\Docker\resources\bin\docker.exe";
        let agent_exe = r"C:\Program Files\Docker\cli-plugins\docker-agent.exe";
        let wsl_rdc = r"C:\Program Files\WSL\msrdc.exe";
        let wsl_cli = r"C:\Program Files\WSL\wsl.exe";
        tracker
            .versions
            .entries
            .insert(agent_exe.into(), (100, true, None));
        tracker
            .versions
            .entries
            .insert(desktop_exe.into(), (100, true, Some("4.102.0.0".into())));
        tracker
            .versions
            .entries
            .insert(cli_exe.into(), (100, true, Some("29.10.1.0".into())));
        tracker
            .versions
            .entries
            .insert(wsl_rdc.into(), (100, true, Some("1.2.6676.0".into())));
        tracker
            .versions
            .entries
            .insert(wsl_cli.into(), (100, true, Some("2.7.8.0".into())));

        let mk = |pid, born, path: &str| ProcessItem {
            path: Some(path.into()),
            ..process(pid, born)
        };
        let docker_base = AppGroup {
            key: r"app:c:\program files\docker".into(),
            name: "Docker".into(),
            processes: vec![mk(1, 50, agent_exe), mk(2, 60, desktop_exe)],
            ..app()
        };
        let mut docker_with_cli = docker_base.clone();
        docker_with_cli.processes.push(mk(3, 105, cli_exe));

        // Same-depth sibling executables in WSL: msrdc stays pinned even when wsl.exe runs and exits.
        let wsl_rdc_only = AppGroup {
            key: r"app:c:\program files\wsl".into(),
            name: "WSL".into(),
            processes: vec![mk(20, 70, wsl_rdc)],
            ..app()
        };
        let mut wsl_both = wsl_rdc_only.clone();
        wsl_both.processes.push(mk(21, 105, wsl_cli));
        let wsl_cli_only = AppGroup {
            key: r"app:c:\program files\wsl".into(),
            name: "WSL".into(),
            processes: vec![mk(21, 105, wsl_cli)],
            ..app()
        };

        tracker.observe(&mut db, 100, 5.0, &[docker_base.clone(), wsl_rdc_only.clone()], &[])?;
        tracker.observe(&mut db, 105, 5.0, &[docker_with_cli, wsl_both], &[])?;
        tracker.observe(&mut db, 110, 5.0, &[docker_base, wsl_cli_only], &[])?;
        tracker.flush(&mut db)?;

        let profiles = db.query_profiles(100, 110)?;
        let docker = profiles.iter().find(|p| p.name == "Docker").unwrap();
        assert_eq!(docker.version.as_deref(), Some("4.102.0.0"));
        assert_eq!(docker.version_changes, 0);
        let wsl = profiles.iter().find(|p| p.name == "WSL").unwrap();
        assert_eq!(wsl.version.as_deref(), Some("1.2.6676.0"));
        assert_eq!(wsl.version_changes, 0);

        let version_rows: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM profile_versions", [], |r| r.get(0))?;
        assert_eq!(version_rows, 2);

        // Full exit and restart refreshes the executable cache and picks up the new version.
        tracker.observe(&mut db, 115, 5.0, &[], &[])?;
        let wsl_restarted = AppGroup {
            key: r"app:c:\program files\wsl".into(),
            name: "WSL".into(),
            processes: vec![mk(30, 118, wsl_cli)],
            ..app()
        };
        tracker.observe(&mut db, 120, 5.0, std::slice::from_ref(&wsl_restarted), &[])?;
        // Simulate async VersionWorker resolving the restarted binary on the next tick.
        // Drop the worker handle so no late lookup for the synthetic path races the test entry.
        tracker.versions.worker = None;
        tracker
            .versions
            .entries
            .insert(wsl_cli.into(), (121, true, Some("2.7.8.0".into())));
        tracker.observe(&mut db, 125, 5.0, &[wsl_restarted], &[])?;
        tracker.flush(&mut db)?;
        let wsl_after = db
            .query_profiles(100, 125)?
            .into_iter()
            .find(|p| p.name == "WSL")
            .unwrap();
        assert_eq!(wsl_after.version.as_deref(), Some("2.7.8.0"));
        assert_eq!(wsl_after.version_changes, 1);
        Ok(())
    }
}
