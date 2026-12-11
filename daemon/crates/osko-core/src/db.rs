use crate::models::{
    AppGroup, DailyEnergyRow, EnergyLedger, HostTelemetry, IncidentRecord, MemoryGrowthEntry,
    MonthlyEnergyRow, RangeAppSummary, TimelinePoint, WindowTotals,
};
use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, params};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub const HOT_RETENTION_SECS: i64 = 25 * 60; // 25 min of 5s samples
pub const MINUTE_RETENTION_SECS: i64 = 48 * 3600; // 48 hours of 1m samples
// Hour, daily, and incident tiers are retained permanently (never pruned).

pub struct TelemetryDb {
    conn: Connection,
    path: PathBuf,
    app_id_cache: HashMap<String, i64>,
}

#[derive(Debug, Clone, Default)]
pub struct DbStats {
    pub size_bytes: u64,
    pub hot_rows: u64,
    pub minute_rows: u64,
    pub hour_rows: u64,
    pub incident_count: u64,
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
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    pub net_in_bps: f64,
    pub net_out_bps: f64,
    pub power_watts: Option<f64>,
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

struct AppMeta<'a> {
    key: &'a str,
    name: &'a str,
    bundle_id: Option<&'a str>,
    bundle_path: Option<&'a str>,
    category: &'a str,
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
        })
    }

    fn migrate(&self) -> Result<()> {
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
        // Non-destructive v1.1 schema migrations for pre-v1.1 SQLite databases.
        // Only tolerate "duplicate column name"; propagate all other SQLite errors.
        for stmt in [
            "ALTER TABLE system_hot ADD COLUMN cpu_temp_c REAL",
            "ALTER TABLE system_hot ADD COLUMN gpu_temp_c REAL",
            "ALTER TABLE system_hot ADD COLUMN fan_rpm_max REAL",
            "ALTER TABLE system_minute ADD COLUMN cpu_temp_c REAL",
            "ALTER TABLE system_minute ADD COLUMN gpu_temp_c REAL",
            "ALTER TABLE system_minute ADD COLUMN fan_rpm_max REAL",
            "ALTER TABLE system_hour ADD COLUMN cpu_temp_c REAL",
            "ALTER TABLE system_hour ADD COLUMN gpu_temp_c REAL",
            "ALTER TABLE system_hour ADD COLUMN fan_rpm_max REAL",
        ] {
            if let Err(err) = self.conn.execute(stmt, []) {
                let msg = err.to_string().to_ascii_lowercase();
                if !msg.contains("duplicate column name") {
                    return Err(err).with_context(|| format!("schema migration failed: {stmt}"));
                }
            }
        }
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

    /// Writes a 5-second high-resolution sample + Top active apps into hot tables atomically.
    pub fn write_hot(&mut self, host: &HostTelemetry, top_groups: &[&AppGroup]) -> Result<()> {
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
                cpu_temp_c, gpu_temp_c, fan_rpm_max
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24,
                ?25, ?26, ?27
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
                host.power_watts,
                host.battery_pct,
                host.charging.map(|b| if b { 1 } else { 0 }),
                host.thermal_level,
                host.load_1m,
                cores_json,
                host.cpu_temp_c,
                host.gpu_temp_c,
                fan_max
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
        tx.execute(
            "INSERT OR REPLACE INTO system_hour (
                ts, cpu_avg, cpu_user, cpu_system, cpu_peak,
                mem_used, mem_app, mem_wired, mem_compressed, mem_physical,
                swap_used, mem_pressure_max, gpu_pct,
                disk_read_bps, disk_write_bps, net_in_bps, net_out_bps,
                power_watts, battery_pct, thermal_max, minutes,
                cpu_temp_c, gpu_temp_c, fan_rpm_max
            )
            SELECT
                ?1,
                AVG(cpu_avg), AVG(cpu_user), AVG(cpu_system), MAX(cpu_peak),
                CAST(AVG(mem_used) AS INTEGER), CAST(AVG(mem_app) AS INTEGER),
                CAST(AVG(mem_wired) AS INTEGER), CAST(AVG(mem_compressed) AS INTEGER),
                MAX(mem_physical), MAX(swap_used), MAX(mem_pressure_max),
                AVG(gpu_pct), AVG(disk_read_bps), AVG(disk_write_bps),
                AVG(net_in_bps), AVG(net_out_bps), AVG(power_watts),
                AVG(battery_pct), MAX(thermal_max), COUNT(*),
                AVG(cpu_temp_c), AVG(gpu_temp_c), MAX(fan_rpm_max)
            FROM system_minute
            WHERE ts >= ?1 AND ts < ?2
            HAVING COUNT(*) > 0",
            params![hour_start_ts, hour_end_ts],
        )?;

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
        tx.commit()?;
        Ok(())
    }

    /// Backfills any completed hours present in `system_minute` that are not yet in `system_hour`.
    pub fn rollup_pending_hours(&mut self, current_hour_ts: i64) -> Result<usize> {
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
        if !missing_hours.is_empty() {
            self.rollup_daily()?;
        }
        Ok(missing_hours.len())
    }

    /// Materializes permanent daily energy & usage summaries from permanent `system_hour` rows.
    pub fn rollup_daily(&mut self) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO system_daily (
                day, day_ts, active_secs, energy_wh, power_avg_w, power_peak_w,
                cpu_avg, gpu_avg, disk_bytes, net_bytes
             )
             SELECT
                date(ts, 'unixepoch', 'localtime') AS day,
                MIN(ts) AS day_ts,
                SUM(minutes * 60) AS active_secs,
                COALESCE(SUM(CASE WHEN power_watts IS NOT NULL THEN power_watts * (minutes / 60.0) ELSE 0.0 END), 0.0) AS energy_wh,
                CASE
                    WHEN SUM(CASE WHEN power_watts IS NOT NULL THEN minutes ELSE 0 END) > 0
                    THEN SUM(CASE WHEN power_watts IS NOT NULL THEN power_watts * minutes ELSE 0.0 END)
                         / SUM(CASE WHEN power_watts IS NOT NULL THEN minutes ELSE 0 END)
                    ELSE NULL
                END AS power_avg_w,
                MAX(power_watts) AS power_peak_w,
                COALESCE(SUM(cpu_avg * minutes) / NULLIF(SUM(minutes), 0), 0.0) AS cpu_avg,
                AVG(gpu_pct) AS gpu_avg,
                CAST(COALESCE(SUM((disk_read_bps + disk_write_bps) * minutes * 60.0), 0.0) AS INTEGER) AS disk_bytes,
                CAST(COALESCE(SUM((net_in_bps + net_out_bps) * minutes * 60.0), 0.0) AS INTEGER) AS net_bytes
             FROM system_hour
             GROUP BY date(ts, 'unixepoch', 'localtime')",
            [],
        )?;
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

        let sql = match table {
            "system_hot" => {
                "SELECT (ts / ?1) * ?1 AS b,
                        AVG(cpu_total), AVG(cpu_user), AVG(cpu_system),
                        CAST(AVG(mem_used) AS INTEGER), CAST(AVG(mem_app) AS INTEGER),
                        CAST(AVG(mem_wired) AS INTEGER), CAST(AVG(mem_compressed) AS INTEGER),
                        MAX(mem_physical), MAX(swap_used), MAX(mem_pressure),
                        AVG(gpu_pct), AVG(disk_read_bps), AVG(disk_write_bps),
                        AVG(net_in_bps), AVG(net_out_bps), AVG(power_watts), AVG(battery_pct),
                        AVG(cpu_temp_c), AVG(gpu_temp_c), MAX(fan_rpm_max), MAX(thermal)
                 FROM system_hot WHERE ts BETWEEN ?2 AND ?3 GROUP BY b ORDER BY b"
            }
            "system_hour" => {
                "SELECT (ts / ?1) * ?1 AS b,
                        AVG(cpu_avg), AVG(cpu_user), AVG(cpu_system),
                        CAST(AVG(mem_used) AS INTEGER), CAST(AVG(mem_app) AS INTEGER),
                        CAST(AVG(mem_wired) AS INTEGER), CAST(AVG(mem_compressed) AS INTEGER),
                        MAX(mem_physical), MAX(swap_used), MAX(mem_pressure_max),
                        AVG(gpu_pct), AVG(disk_read_bps), AVG(disk_write_bps),
                        AVG(net_in_bps), AVG(net_out_bps), AVG(power_watts), AVG(battery_pct),
                        AVG(cpu_temp_c), AVG(gpu_temp_c), MAX(fan_rpm_max), MAX(thermal_max)
                 FROM system_hour WHERE ts BETWEEN ?2 AND ?3 GROUP BY b ORDER BY b"
            }
            _ => {
                "SELECT (ts / ?1) * ?1 AS b,
                        AVG(cpu_avg), AVG(cpu_user), AVG(cpu_system),
                        CAST(AVG(mem_used) AS INTEGER), CAST(AVG(mem_app) AS INTEGER),
                        CAST(AVG(mem_wired) AS INTEGER), CAST(AVG(mem_compressed) AS INTEGER),
                        MAX(mem_physical), MAX(swap_used), MAX(mem_pressure_max),
                        AVG(gpu_pct), AVG(disk_read_bps), AVG(disk_write_bps),
                        AVG(net_in_bps), AVG(net_out_bps), AVG(power_watts), AVG(battery_pct),
                        AVG(cpu_temp_c), AVG(gpu_temp_c), MAX(fan_rpm_max), MAX(thermal_max)
                 FROM system_minute WHERE ts BETWEEN ?2 AND ?3 GROUP BY b ORDER BY b"
            }
        };

        let mut stmt = self.conn.prepare(sql)?;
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
        let span = (to_ts - from_ts).max(1);
        let hour_count: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM system_hour WHERE ts BETWEEN ?1 AND ?2",
                params![from_ts, to_ts],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let min_count: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM system_minute WHERE ts BETWEEN ?1 AND ?2",
                params![from_ts, to_ts],
                |r| r.get(0),
            )
            .unwrap_or(0);

        if (span > MINUTE_RETENTION_SECS && hour_count >= 1) || (min_count < 2 && hour_count >= 1) {
            let totals = self.conn.query_row(
                "SELECT COALESCE(SUM(disk_read_bps * minutes * 60.0), 0),
                        COALESCE(SUM(disk_write_bps * minutes * 60.0), 0),
                        COALESCE(SUM(net_in_bps * minutes * 60.0), 0),
                        COALESCE(SUM(net_out_bps * minutes * 60.0), 0),
                        COALESCE(SUM(COALESCE(power_watts, 0) * minutes * 60.0 / 3600.0), 0),
                        MAX(cpu_temp_c), MAX(gpu_temp_c), MAX(fan_rpm_max), MAX(power_watts)
                 FROM system_hour WHERE ts BETWEEN ?1 AND ?2",
                params![from_ts, to_ts],
                |r| {
                    Ok(WindowTotals {
                        disk_read_bytes: r.get::<_, f64>(0)?.max(0.0) as u64,
                        disk_write_bytes: r.get::<_, f64>(1)?.max(0.0) as u64,
                        net_in_bytes: r.get::<_, f64>(2)?.max(0.0) as u64,
                        net_out_bytes: r.get::<_, f64>(3)?.max(0.0) as u64,
                        energy_wh: r.get::<_, f64>(4)?.max(0.0),
                        peak_cpu_temp_c: r.get(5)?,
                        peak_gpu_temp_c: r.get(6)?,
                        peak_fan_rpm: r.get(7)?,
                        peak_power_watts: r.get(8)?,
                    })
                },
            )?;
            return Ok(totals);
        }

        let (table, secs_per_row) = if min_count >= 2 {
            ("system_minute", 60.0)
        } else {
            ("system_hot", 5.0)
        };
        let sql = format!(
            "SELECT COALESCE(SUM(disk_read_bps) * ?3, 0),
                    COALESCE(SUM(disk_write_bps) * ?3, 0),
                    COALESCE(SUM(net_in_bps) * ?3, 0),
                    COALESCE(SUM(net_out_bps) * ?3, 0),
                    COALESCE(SUM(COALESCE(power_watts, 0)) * ?3 / 3600.0, 0),
                    MAX(cpu_temp_c), MAX(gpu_temp_c), MAX(fan_rpm_max), MAX(power_watts)
             FROM {table} WHERE ts BETWEEN ?1 AND ?2"
        );
        let totals = self.conn.query_row(&sql, params![from_ts, to_ts, secs_per_row], |r| {
            Ok(WindowTotals {
                disk_read_bytes: r.get::<_, f64>(0)?.max(0.0) as u64,
                disk_write_bytes: r.get::<_, f64>(1)?.max(0.0) as u64,
                net_in_bytes: r.get::<_, f64>(2)?.max(0.0) as u64,
                net_out_bytes: r.get::<_, f64>(3)?.max(0.0) as u64,
                energy_wh: r.get::<_, f64>(4)?.max(0.0),
                peak_cpu_temp_c: r.get(5)?,
                peak_gpu_temp_c: r.get(6)?,
                peak_fan_rpm: r.get(7)?,
                peak_power_watts: r.get(8)?,
            })
        })?;
        Ok(totals)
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

        let sql = "
            WITH combined AS (
                SELECT
                    ts,
                    minutes * 60.0 AS secs,
                    power_watts,
                    cpu_avg AS cpu_val,
                    gpu_pct,
                    (disk_read_bps + disk_write_bps) * minutes * 60.0 AS disk_b,
                    (net_in_bps + net_out_bps) * minutes * 60.0 AS net_b
                FROM system_hour
                UNION ALL
                SELECT
                    m.ts,
                    60.0 AS secs,
                    m.power_watts,
                    m.cpu_avg AS cpu_val,
                    m.gpu_pct,
                    (m.disk_read_bps + m.disk_write_bps) * 60.0 AS disk_b,
                    (m.net_in_bps + m.net_out_bps) * 60.0 AS net_b
                FROM system_minute m
                WHERE NOT EXISTS (
                    SELECT 1 FROM system_hour h WHERE h.ts = (m.ts / 3600) * 3600
                )
                UNION ALL
                SELECT
                    s.ts,
                    5.0 AS secs,
                    s.power_watts,
                    s.cpu_total AS cpu_val,
                    s.gpu_pct,
                    (s.disk_read_bps + s.disk_write_bps) * 5.0 AS disk_b,
                    (s.net_in_bps + s.net_out_bps) * 5.0 AS net_b
                FROM system_hot s
                WHERE NOT EXISTS (
                    SELECT 1 FROM system_minute m WHERE m.ts = (s.ts / 60) * 60
                )
                AND NOT EXISTS (
                    SELECT 1 FROM system_hour h WHERE h.ts = (s.ts / 3600) * 3600
                )
            )
            SELECT
                date(ts, 'unixepoch', 'localtime') AS day,
                MIN(ts) AS day_ts,
                CAST(SUM(secs) AS INTEGER) AS active_secs,
                COALESCE(SUM(CASE WHEN power_watts IS NOT NULL THEN power_watts * secs / 3600.0 ELSE 0.0 END), 0.0) AS energy_wh,
                CASE
                    WHEN SUM(CASE WHEN power_watts IS NOT NULL THEN secs ELSE 0.0 END) > 0
                    THEN SUM(CASE WHEN power_watts IS NOT NULL THEN power_watts * secs ELSE 0.0 END)
                         / SUM(CASE WHEN power_watts IS NOT NULL THEN secs ELSE 0.0 END)
                    ELSE NULL
                END AS power_avg_w,
                MAX(power_watts) AS power_peak_w,
                COALESCE(SUM(cpu_val * secs) / NULLIF(SUM(secs), 0.0), 0.0) AS cpu_avg,
                CASE
                    WHEN SUM(CASE WHEN gpu_pct IS NOT NULL THEN secs ELSE 0.0 END) > 0
                    THEN SUM(CASE WHEN gpu_pct IS NOT NULL THEN gpu_pct * secs ELSE 0.0 END)
                         / SUM(CASE WHEN gpu_pct IS NOT NULL THEN secs ELSE 0.0 END)
                    ELSE NULL
                END AS gpu_avg,
                CAST(COALESCE(SUM(disk_b), 0.0) AS INTEGER) AS disk_bytes,
                CAST(COALESCE(SUM(net_b), 0.0) AS INTEGER) AS net_bytes
            FROM combined
            GROUP BY date(ts, 'unixepoch', 'localtime')
            ORDER BY day ASC
        ";

        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([], |r| {
            Ok(DailyEnergyRow {
                day: r.get(0)?,
                day_ts: r.get(1)?,
                active_secs: r.get::<_, i64>(2)?.max(0) as u64,
                energy_wh: r.get::<_, f64>(3)?.max(0.0),
                power_avg_w: r.get(4)?,
                power_peak_w: r.get(5)?,
                cpu_avg: r.get::<_, f64>(6)?.max(0.0),
                gpu_avg: r.get(7)?,
                disk_bytes: r.get::<_, i64>(8)?.max(0) as u64,
                net_bytes: r.get::<_, i64>(9)?.max(0) as u64,
            })
        })?;

        let mut all_days = Vec::new();
        for row in rows {
            all_days.push(row?);
        }

        let mut ledger = EnergyLedger::default();
        let mut month_map: std::collections::BTreeMap<String, MonthlyEnergyRow> =
            std::collections::BTreeMap::new();

        for d in &all_days {
            ledger.all_time_wh += d.energy_wh;
            ledger.all_time_active_secs = ledger.all_time_active_secs.saturating_add(d.active_secs);
            if ledger.first_record_ts.is_none() {
                ledger.first_record_ts = Some(d.day_ts);
            }
            if let Some(pk) = d.power_peak_w {
                ledger.peak_power_watts = Some(
                    ledger
                        .peak_power_watts
                        .map_or(pk, |prev| prev.max(pk)),
                );
            }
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
            let entry = month_map.entry(m_key.clone()).or_insert_with(|| MonthlyEnergyRow {
                month: m_key,
                active_secs: 0,
                energy_wh: 0.0,
                power_peak_w: None,
                days: 0,
            });
            entry.active_secs = entry.active_secs.saturating_add(d.active_secs);
            entry.energy_wh += d.energy_wh;
            entry.days += 1;
            if let Some(pk) = d.power_peak_w {
                entry.power_peak_w = Some(entry.power_peak_w.map_or(pk, |prev| prev.max(pk)));
            }
        }

        let keep = recent_days.clamp(1, 3650);
        if all_days.len() > keep {
            ledger.daily = all_days.split_off(all_days.len() - keep);
        } else {
            ledger.daily = all_days;
        }
        ledger.monthly = month_map.into_values().collect();

        Ok(ledger)
    }
}
