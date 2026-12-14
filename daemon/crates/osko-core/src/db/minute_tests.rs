use super::*;
use crate::tests::{sample_group, sample_host};

const HOUR: i64 = 1_760_000_400;
const T: i64 = HOUR + 3540;

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}

fn with_database(test: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "osko-minute-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    std::fs::create_dir(&dir)?;
    let result = test(&dir.join("test.sqlite"));
    std::fs::remove_dir_all(dir)?;
    result
}

fn legacy_minute(path: &Path, old_hot: bool) -> Result<()> {
    let db = TelemetryDb {
        conn: Connection::open(path)?,
        path: path.to_owned(),
        app_id_cache: HashMap::new(),
        last_hot_ts: None,
    };
    db.create_base_tables()?;
    db.conn.execute(
        "INSERT INTO system_minute VALUES(
            ?1,80,60,20,99,100,80,10,0,0,200,99999,3,50,9000,9000,5,0,180,90,3,1,15,70,55,3000)",
        [T],
    )?;
    for (id, key) in [(1, "shared"), (2, "old-only")] {
        db.conn.execute(
            "INSERT INTO apps VALUES(?1,?2,?2,NULL,NULL,'application')",
            params![id, key],
        )?;
        db.conn.execute(
            "INSERT INTO app_minute VALUES(?1,?2,80,220,300,500,400,10,1000,3)",
            params![T, id],
        )?;
    }
    if old_hot {
        for i in 1..=15 {
            db.conn.execute(
                "INSERT INTO system_hot VALUES(
                    ?1,80,60,20,100,80,10,0,0,200,99999,3,50,NULL,9000,9000,5,0,180,90,NULL,3,1,NULL,70,55,3000)",
                [T + i * 2],
            )?;
        }
    }
    Ok(())
}

// The application accumulator has more precise data than the sampled app_hot rows.
fn segment(
    db: &mut TelemetryDb,
    offset: i64,
    count: u32,
    power: f64,
    mem: u64,
) -> Result<(MinuteSystemRow, MinuteAppRow)> {
    let mut energy = EnergyTotals::default();
    let mut app = sample_group("shared", "Shared", 1.0, mem);
    app.disk_read_bps = 10.0;
    for i in 0..count {
        let mut h = sample_host(T + offset + 2 * i64::from(i), 10.0, 7, 1);
        h.power_watts = Some(power);
        h.cpu_power_watts = Some(power / 2.0);
        h.idle_secs = Some(10);
        h.disk_read_bps = 100.0;
        h.disk_write_bps = 0.0;
        db.write_hot_with_interval(&h, &[&app], 2.0)?;
        energy.merge(&EnergyTotals::split_sample(&h, None, 2.0).1);
    }
    let secs = energy.active_secs;
    Ok((
        MinuteSystemRow {
            ts: T,
            cpu_avg: 10.0,
            cpu_user: 7.5,
            cpu_system: 2.5,
            cpu_peak: 12.0,
            mem_used: 50,
            mem_app: 10,
            mem_wired: 1,
            mem_compressed: 0,
            mem_cached: 2,
            mem_physical: 200,
            swap_used: 7,
            mem_pressure_max: 1,
            gpu_pct: None,
            disk_secs: secs,
            disk_read_bps: 100.0,
            disk_write_bps: 0.0,
            net_in_bps: 5000.0,
            net_out_bps: 2000.0,
            power_watts: Some(power),
            energy,
            battery_pct: None,
            cpu_temp_c: None,
            gpu_temp_c: None,
            fan_rpm_max: None,
            thermal_max: 0,
            load_1m: 0.5,
            sample_count: count,
        },
        MinuteAppRow {
            app_key: app.key,
            name: app.name,
            bundle_id: None,
            bundle_path: None,
            category: app.category,
            cpu_avg: 10.0,
            cpu_peak: 70.0,
            mem_avg: mem,
            mem_peak: mem,
            mem_end: mem,
            wakeups_avg: 5.0,
            disk_bytes: 30 * u64::from(count),
            proc_count: 1,
        },
    ))
}

#[test]
fn v14_boundary_keeps_15_old_and_14_new_samples_and_apps() -> Result<()> {
    for old_hot in [true, false] {
        with_database(|path| {
            legacy_minute(path, old_hot)?;
            let mut db = TelemetryDb::open_rw(path)?;
            db.migrate()?;
            let (sys, app) = segment(&mut db, 32, 14, 40.0, 30)?;
            let check = |db: &TelemetryDb| -> Result<()> {
                let ledger = db.query_energy_ledger(2, T + 60)?;
                assert_eq!(ledger.all_time_active_secs, 58);
                assert_eq!(ledger.all_time_estimated_secs, 30);
                assert_eq!(ledger.all_time_measured_secs, 28);
                close(ledger.all_time_estimated_wh, 1.5);
                close(ledger.all_time_wh, 1.5 + 40.0 * 28.0 / 3600.0);
                assert_eq!(ledger.peak_power_watts, Some(40.0));
                assert_eq!(ledger.peak_ts, Some(T + 32));
                close(ledger.daily[0].cpu_wh.unwrap(), 20.0 * 28.0 / 3600.0);
                let window = db.query_window_totals(T, T + 60)?;
                close(window.energy_wh, ledger.all_time_wh);
                if db.query_stats().minute_rows > 0 {
                    close(
                        db.query_window_totals(T, T + 58)?.energy_wh,
                        ledger.all_time_wh,
                    );
                }
                assert_eq!((window.disk_read_bytes, window.disk_write_bytes), (2800, 0));
                Ok(())
            };
            check(&TelemetryDb::open_ro(path)?)?;
            for _ in 0..2 {
                db.write_minute(&sys, std::slice::from_ref(&app))?;
                check(&db)?;
            }
            let row: (i64, f64, f64, i64, Option<bool>, i64) = db.conn.query_row(
                "SELECT sample_count,cpu_avg,cpu_peak,swap_used,pagefile_available,through_ts FROM system_minute",
                [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )?;
            assert_eq!(
                (row.0, row.2, row.3, row.4, row.5),
                (29, 99.0, 7, None, T + 58)
            );
            close(row.1, (80.0 * 15.0 + 10.0 * 14.0) / 29.0);
            db.prune(T + 60 + HOT_RETENTION_SECS)?;
            assert_eq!(db.query_stats().hot_rows, 0);
            assert_eq!(db.rollup_pending_hours(T + 60)?, 0);
            db.rollup_hour(HOUR)?;
            db.rollup_daily()?;
            check(&db)?;
            db.prune(T + 60 + MINUTE_RETENTION_SECS)?;
            assert_eq!(db.query_stats().minute_rows, 0);
            db.rollup_hour(HOUR)?;
            check(&db)?;
            let apps = db.query_range_top_apps(HOUR, HOUR + 3600 * 72, 10)?;
            assert_eq!(apps.len(), 2);
            let shared = apps.iter().find(|a| a.app_key == "shared").unwrap();
            close(shared.cpu_avg, row.1);
            assert_eq!(
                (shared.cpu_peak, shared.mem_peak, shared.disk_bytes),
                (220.0, 500, 1420)
            );
            assert_eq!(
                db.conn
                    .query_row("SELECT mem_end FROM app_hour WHERE app_id=1", [], |r| r
                        .get::<_, i64>(0))?,
                30
            );
            let day: (f64, f64, f64) = db.conn.query_row(
                "SELECT estimated_secs, measured_secs, power_peak_w FROM system_daily",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            assert_eq!(day, (30.0, 28.0, 40.0));
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn v17_restart_partial_hot_and_interrupted_app_flush_are_idempotent() -> Result<()> {
    with_database(|path| {
        {
            let mut db = TelemetryDb::open_rw(path)?;
            let (s, a) = segment(&mut db, 2, 3, 120.0, 300)?;
            db.write_minute(&s, &[a])?;
        }
        {
            let mut db = TelemetryDb::open_rw(path)?;
            // Emulate a 1.7 database with an interrupted second batch.
            db.conn.execute_batch(
                "ALTER TABLE system_minute DROP COLUMN through_ts;
                                   ALTER TABLE app_minute DROP COLUMN sample_count;",
            )?;
            segment(&mut db, 20, 2, 50.0, 200)?;
        }
        {
            let mut db = TelemetryDb::open_rw(path)?;
            db.migrate()?;
            db.conn
                .execute("DELETE FROM system_hot WHERE ts<=?1", [T + 20])?;
            let (s, a) = segment(&mut db, 34, 2, 40.0, 100)?;
            let live = db.query_energy_ledger(1, T + 40)?;
            assert_eq!(live.all_time_measured_secs, 14);
            for _ in 0..2 {
                db.write_minute(&s, std::slice::from_ref(&a))?;
            }
            assert_eq!(
                db.query_window_totals(T + 24, T + 31)?,
                WindowTotals::default()
            );
        }
        {
            let mut db = TelemetryDb::open_rw(path)?;
            let (s, a) = segment(&mut db, 50, 2, 30.0, 50)?;
            db.conn.execute_batch(
                "CREATE TEMP TRIGGER fail_app BEFORE INSERT ON app_minute
                BEGIN SELECT RAISE(ABORT,'simulated interrupted write'); END;",
            )?;
            assert!(db.write_minute(&s, &[a]).is_err());
            assert_eq!(
                db.conn
                    .query_row("SELECT sample_count FROM system_minute", [], |r| r
                        .get::<_, i64>(0))?,
                7
            );
        }
        let mut db = TelemetryDb::open_rw(path)?;
        db.migrate()?;
        let actual: (i64, i64, i64, i64, f64) = db.conn.query_row(
            "SELECT s.sample_count,a.disk_bytes,a.mem_end,a.mem_peak,a.cpu_peak
             FROM system_minute s JOIN app_minute a USING(ts)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;
        assert_eq!(actual, (9, 90 + 40 + 60 + 40, 50, 300, 70.0));
        for now in [
            T + 60,
            T + 60 + HOT_RETENTION_SECS,
            T + 60 + MINUTE_RETENTION_SECS,
        ] {
            db.prune(now)?;
            let ledger = db.query_energy_ledger(2, now)?;
            assert_eq!(ledger.all_time_measured_secs, 18);
            assert_eq!(ledger.all_time_estimated_secs, 0);
            assert_eq!(ledger.peak_ts, Some(T + 2));
            close(ledger.all_time_wh, (720.0 + 200.0 + 160.0 + 120.0) / 3600.0);
            assert_eq!(db.query_window_totals(T, T + 60)?.disk_read_bytes, 1800);
        }
        Ok(())
    })
}

#[test]
fn restart_interval_cannot_bill_the_previous_endpoint_twice() -> Result<()> {
    with_database(|path| {
        {
            let mut db = TelemetryDb::open_rw(path)?;
            let (s, a) = segment(&mut db, 2, 3, 100.0, 100)?;
            db.write_minute(&s, &[a])?;
        }
        let mut db = TelemetryDb::open_rw(path)?;
        // The new two-second interval at :07 overlaps the settled :06 by one second.
        let (s, a) = segment(&mut db, 7, 2, 50.0, 200)?;
        for _ in 0..2 {
            let ledger = db.query_energy_ledger(1, T + 9)?;
            assert_eq!(ledger.all_time_measured_secs, 9);
            close(ledger.all_time_wh, (600.0 + 150.0) / 3600.0);
            db.write_minute(&s, std::slice::from_ref(&a))?;
        }
        Ok(())
    })
}

#[test]
fn legacy_sensor_holes_are_not_measured_or_extrapolated() -> Result<()> {
    with_database(|path| {
        legacy_minute(path, true)?;
        let mut db = TelemetryDb::open_rw(path)?;
        db.conn.execute_batch(
            "UPDATE system_minute SET power_watts=NULL,sample_count=2;
                               UPDATE system_hot SET power_watts=NULL;",
        )?;
        db.conn.execute(
            "DELETE FROM system_hot WHERE ts>?1 AND ts<?2",
            params![T + 2, T + 30],
        )?;
        segment(&mut db, 50, 3, 20.0, 50)?;
        let check = |db: &TelemetryDb| -> Result<()> {
            let days = usage_by_day(&db.conn, T, T + 60, true)?;
            let u = days.values().next().unwrap();
            close(u.legacy_active_secs, 7.0);
            close(u.energy.active_secs, 13.0);
            close(u.energy.measured_secs, 6.0);
            close(u.energy.estimated_secs, 0.0);
            close(u.energy.energy_wh, 120.0 / 3600.0);
            Ok(())
        };
        check(&db)?;
        assert_eq!(
            db.query_window_totals(T + 5, T + 24)?,
            WindowTotals::default()
        );
        db.prune(T + 60 + MINUTE_RETENTION_SECS)?;
        let hour = db.query_timeline_tier("system_hour", HOUR, HOUR + 3600, 20, 3600)?;
        assert_eq!(
            (hour[0].physical_disk_available, hour[0].pagefile_available),
            (None, None)
        );
        check(&db)
    })
}
