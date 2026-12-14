//! Passive health check: never start a daemon, migrate a store, or activate live sampling.
use super::TelemetryDb;
use crate::models::{DaemonHealth, IpcRequest, IpcResponse};
use crate::{ipc, paths};
use serde::Serialize;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize)]
pub struct Doctor {
    pub schema: &'static str,
    pub status: &'static str,
    pub checked_ts: i64,
    pub daemon_online: bool,
    pub daemon_version: Option<String>,
    pub db_readable: bool,
    pub last_write_ts: Option<i64>,
    pub age_secs: Option<i64>,
    pub minutes_24h: Option<u32>,
    pub last_minute_ts: Option<i64>,
    pub sample_interval_secs: Option<u64>,
    pub total_samples: Option<u64>,
    pub write_failures: Option<u64>,
    pub issues: Vec<&'static str>,
}

fn request(socket: &Path, cmd: IpcRequest) -> Option<IpcResponse> {
    let mut stream = ipc::connect_socket(socket).ok()?;
    let timeout = Some(Duration::from_secs(1));
    stream.set_read_timeout(timeout).ok()?;
    stream.set_write_timeout(timeout).ok()?;
    let mut frame = serde_json::to_vec(&cmd).ok()?;
    frame.push(b'\n');
    stream.write_all(&frame).ok()?;
    let mut line = Vec::new();
    BufReader::new(stream.take(16 * 1024))
        .read_until(b'\n', &mut line)
        .ok()?;
    serde_json::from_slice(&line).ok()
}

pub fn doctor() -> Doctor {
    let socket = paths::socket_path();
    // Older daemons do not implement Probe. Ping is also passive; Health is not.
    let (health, version) = match request(&socket, IpcRequest::Probe) {
        Some(IpcResponse::Health { data }) => {
            let version = data.version.clone();
            (Some(data), Some(version))
        }
        Some(IpcResponse::Error { .. }) => match request(&socket, IpcRequest::Ping) {
            Some(IpcResponse::Pong { version, .. }) => (None, Some(version)),
            _ => (None, None),
        },
        _ => (None, None),
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    inspect(&paths::db_path(), now, version, health.as_ref())
}

fn inspect(
    path: &Path,
    now: i64,
    version: Option<String>,
    health: Option<&DaemonHealth>,
) -> Doctor {
    let mut report = Doctor {
        schema: "osko.doctor.v1",
        status: "ok",
        checked_ts: now,
        daemon_online: version.is_some(),
        daemon_version: version.filter(|v| {
            !v.is_empty()
                && v.len() <= 48
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
        }),
        db_readable: false,
        last_write_ts: None,
        last_minute_ts: None,
        age_secs: None,
        minutes_24h: None,
        sample_interval_secs: health.map(|h| h.sample_interval_secs),
        total_samples: health.map(|h| h.total_samples),
        write_failures: health.map(|h| h.write_failures),
        issues: Vec::new(),
    };
    if !report.daemon_online {
        report.issues.push("daemon_offline");
    } else {
        if health.is_none() {
            report.issues.push("probe_unavailable");
        }
        if report.daemon_version.as_deref() != Some(env!("CARGO_PKG_VERSION")) {
            report.issues.push("version_mismatch");
        }
        if report.write_failures.is_some_and(|n| n > 0) {
            report.issues.push("write_failures");
        }
    }
    // One snapshot. Hot rows confirm actual writes independently from IPC.
    let end = now.div_euclid(60) * 60;
    let readings = TelemetryDb::open_ro(path).and_then(|db| {
        Ok(db.conn.query_row(
            "SELECT (SELECT MAX(ts) FROM system_hot), (SELECT MAX(ts) FROM system_minute),
             (SELECT COUNT(*) FROM system_minute WHERE ts >= ?1 AND ts < ?2)",
            [end - 86400, end],
            |row| {
                Ok((
                    row.get::<_, Option<i64>>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, u32>(2)?,
                ))
            },
        )?)
    });
    match readings {
        Ok((last, minute, count)) => {
            report.db_readable = true;
            report.minutes_24h = Some(count);
            report.last_write_ts = last;
            report.last_minute_ts = minute;
            let warm = health.is_some_and(|h| h.uptime_secs < 120);
            match last {
                None => report.issues.push("empty_history"),
                Some(ts) if ts > now + 2 => report.issues.push("clock_skew"),
                Some(ts) => {
                    let age = now.saturating_sub(ts).max(0);
                    report.age_secs = Some(age);
                    if age > 15 {
                        report.issues.push("stale_writes");
                    }
                    if !warm && report.daemon_online && minute.is_none_or(|m| m < end - 120) {
                        report.issues.push("minute_rollup_stale");
                    }
                }
            }
        }
        Err(_) => report
            .issues
            .push(if matches!(path.try_exists(), Ok(false)) {
                "database_missing"
            } else {
                "database_unreadable"
            }),
    }
    report.status = if !report.db_readable
        || !report.daemon_online
        || report.issues.contains(&"stale_writes")
        || report.issues.contains(&"clock_skew")
    {
        "error"
    } else if !report.issues.is_empty() {
        "warning"
    } else {
        "ok"
    };
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::sample_host;

    #[test]
    fn no_creation_or_disclosure_on_missing_database() {
        let dir = std::env::temp_dir().join(format!("doctor-missing-{}", std::process::id()));
        let report = inspect(&dir.join("telemetry.sqlite"), 86400, None, None);
        assert_eq!(report.issues, ["daemon_offline", "database_missing"]);
        assert_eq!(report.status, "error");
        assert!(!dir.exists());
        assert!(
            !serde_json::to_string(&report)
                .unwrap()
                .contains("doctor-missing")
        );
    }

    #[test]
    fn independent_failures_and_freshness_boundaries() -> anyhow::Result<()> {
        let dir = std::env::temp_dir().join(format!("osko-doctor-{}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let path = dir.join("test.sqlite");
        let mut db = TelemetryDb::open_rw(&path)?;
        let now = 1_780_000_000;
        let check = |time| inspect(&path, time, Some("0.0.1".to_owned()), None);
        let old = check(now);
        assert_eq!(
            old.issues,
            ["probe_unavailable", "version_mismatch", "empty_history"]
        );
        assert_eq!(old.write_failures, None);
        db.write_hot(&sample_host(now, 20.0, 0, 1), &[])?;
        assert_eq!(check(now + 15).age_secs, Some(15));
        assert!(!check(now + 15).issues.contains(&"stale_writes"));
        assert!(check(now + 16).issues.contains(&"stale_writes"));
        assert!(check(now - 3).issues.contains(&"clock_skew"));
        assert!(check(now).issues.contains(&"minute_rollup_stale"));
        drop(db);
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
