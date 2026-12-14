pub mod db;
pub mod incidents;
pub mod ipc;
pub mod models;
pub mod paths;

/// Use the ledger's SQLite timezone rules, including historical DST offsets.
pub fn format_local_time(ts: i64) -> anyhow::Result<String> {
    Ok(rusqlite::Connection::open_in_memory()?.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%S', ?1, 'unixepoch', 'localtime')",
        [ts],
        |r| r.get(0),
    )?)
}

pub fn parse_local_time(value: &str) -> anyhow::Result<i64> {
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
        let ts: i64 = value.parse()?;
        anyhow::ensure!(ts <= 253_402_300_799, "timestamp out of range");
        return Ok(ts);
    }
    let mut local = value.replace('T', " ");
    if local.len() == 16 {
        local.push_str(":00");
    }
    anyhow::ensure!(local.len() == 19, "expected YYYY-MM-DDTHH:MM[:SS] or Unix seconds");
    // Reject invalid dates and nonexistent wall-clock times on spring-forward days.
    let ts: Option<i64> = rusqlite::Connection::open_in_memory()?.query_row(
        "SELECT CASE WHEN datetime(ts, 'unixepoch', 'localtime') = ?1 AND ts >= 0 THEN ts END
         FROM (SELECT unixepoch(?1, 'utc') ts)",
        [&local],
        |r| r.get(0),
    )?;
    ts.ok_or_else(|| anyhow::anyhow!("invalid local time: {value}"))
}

#[test]
fn local_time_roundtrip_and_calendar_validation() {
    let ts = parse_local_time("2024-02-29T15:37").unwrap();
    assert_eq!(format_local_time(ts).unwrap(), "2024-02-29T15:37:00");
    assert_eq!(parse_local_time(&ts.to_string()).unwrap(), ts);
    assert!(parse_local_time("2025-02-29T15:37").is_err());
    assert!(parse_local_time("2026-11-20T25:00").is_err());
}

#[cfg(test)]
mod tests {
    use super::db::{MinuteAppRow, MinuteSystemRow, TelemetryDb};
    use super::incidents::IncidentDetector;
    use super::models::{AppGroup, HostTelemetry};

    pub(crate) fn sample_host(ts: i64, cpu: f64, swap: u64, pressure: i32) -> HostTelemetry {
        HostTelemetry {
            ts,
            cpu_total: cpu,
            cpu_user: cpu * 0.75,
            cpu_system: cpu * 0.25,
            cores_total: 10,
            cores_efficiency: 2,
            cores_performance: 8,
            per_core: vec![],
            mem_used: 32 * 1_073_741_824,
            mem_app: 20 * 1_073_741_824,
            mem_wired: 6 * 1_073_741_824,
            mem_compressed: 6 * 1_073_741_824,
            mem_cached: 12 * 1_073_741_824,
            mem_physical: 64 * 1_073_741_824,
            swap_used: swap,
            swap_total: 8 * 1_073_741_824,
            pagefile_available: Some(true),
            commit_bytes: None,
            commit_limit_bytes: None,
            pages_in_per_sec: None,
            mem_pressure: pressure,
            physical_disk_available: Some(true),
            logical_read_bps: None,
            logical_write_bps: None,
            idle_secs: None,
            gpu_pct: Some(25.0),
            gpu_renderer_pct: Some(20.0),
            gpu_tiler_pct: Some(10.0),
            gpu_mem: Some(1_073_741_824),
            gpu_alloc_mem: Some(2 * 1_073_741_824),
            disk_read_bps: 10_000.0,
            disk_write_bps: 20_000.0,
            disk_read_total_bytes: 500_000_000,
            disk_write_total_bytes: 250_000_000,
            disk_total_bytes: 4_000_000_000_000,
            disk_used_bytes: 2_100_000_000_000,
            disk_avail_bytes: 1_900_000_000_000,
            net_in_bps: 5_000.0,
            net_out_bps: 2_000.0,
            net_in_total_bytes: 1_000_000_000,
            net_out_total_bytes: 200_000_000,
            net_interface: Some("en0".into()),
            net_type: Some("Wi-Fi".into()),
            net_ipv4: Some("192.0.2.10".into()),
            net_vpn_active: false,
            power_watts: Some(14.5),
            cpu_power_watts: None,
            gpu_power_watts: None,
            cpu_energy_wh: None,
            dc_in_watts: Some(15.0),
            battery_pct: Some(92.0),
            charging: Some(false),
            external_power: Some(false),
            battery_temp_c: Some(31.2),
            battery_health_pct: Some(86.0),
            battery_cycles: Some(166),
            battery_design_cycles: Some(1000),
            cpu_temp_c: Some(56.0),
            cpu_temp_peak_c: Some(61.0),
            gpu_temp_c: Some(52.0),
            ssd_temp_c: Some(33.0),
            fans: vec![],
            thermal_level: 0,
            load_1m: 4.2,
            load_5m: 3.8,
            load_15m: 3.5,
        }
    }

    pub(crate) fn sample_group(key: &str, name: &str, cpu: f64, mem: u64) -> AppGroup {
        AppGroup {
            key: key.into(),
            name: name.into(),
            bundle_id: None,
            bundle_path: None,
            category: "application".into(),
            cpu_instant: cpu,
            cpu_30s: cpu,
            mem_bytes: mem,
            footprint_bytes: Some(mem),
            resident_bytes: None,
            has_rss: false,
            has_ps_fallback: false,
            wakeups_per_sec: 50.0,
            disk_read_bps: 0.0,
            disk_write_bps: 0.0,
            process_count: 4,
            primary_attribution: "bundle".into(),
            can_terminate: true,
            listening_ports: vec![],
            processes: vec![],
        }
    }

    #[test]
    fn sqlite_three_tier_roundtrip_and_memory_growth() {
        let dir = std::env::temp_dir().join(format!("osko-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db_file = dir.join("telemetry.sqlite");

        let mut db = TelemetryDb::open_rw(&db_file).expect("open db");
        let base_ts: i64 = 1_760_000_000;
        let hour_ts = (base_ts / 3600) * 3600;

        // Write 5 minutes showing LeakApp steadily climbing from 1 GiB -> 3 GiB
        for m in 0..5 {
            let ts = hour_ts + m * 60;
            let sys = MinuteSystemRow {
                ts,
                cpu_avg: 30.0 + m as f64 * 5.0,
                cpu_user: 22.0,
                cpu_system: 8.0,
                cpu_peak: 55.0,
                mem_used: (30 + m as u64) * 1_073_741_824,
                mem_app: 20 * 1_073_741_824,
                mem_wired: 5 * 1_073_741_824,
                mem_compressed: 5 * 1_073_741_824,
                mem_cached: 10 * 1_073_741_824,
                mem_physical: 64 * 1_073_741_824,
                swap_used: 0,
                mem_pressure_max: 1,
                gpu_pct: Some(20.0),
                disk_secs: 60.0,
                disk_read_bps: 100_000.0,
                disk_write_bps: 50_000.0,
                net_in_bps: 10_000.0,
                net_out_bps: 5_000.0,
                power_watts: Some(15.0),
                energy: crate::db::EnergyTotals {
                    active_secs: 60.0,
                    measured_secs: 60.0,
                    energy_wh: 15.0 / 60.0,
                    ..Default::default()
                },
                battery_pct: Some(90.0),
                cpu_temp_c: Some(58.0),
                gpu_temp_c: Some(54.0),
                fan_rpm_max: Some(1650.0),
                thermal_max: 0,
                load_1m: 4.0,
                sample_count: 12,
            };
            let apps = vec![MinuteAppRow {
                app_key: "app:/Applications/LeakApp.app".into(),
                name: "LeakApp".into(),
                bundle_id: Some("com.test.leak".into()),
                bundle_path: Some("/Applications/LeakApp.app".into()),
                category: "application".into(),
                cpu_avg: 45.0,
                cpu_peak: 80.0,
                mem_avg: (1_073_741_824 + m as u64 * 512 * 1_048_576),
                mem_peak: (1_073_741_824 + m as u64 * 512 * 1_048_576),
                mem_end: (1_073_741_824 + m as u64 * 512 * 1_048_576),
                wakeups_avg: 120.0,
                disk_bytes: 1_048_576,
                proc_count: 3,
            }];
            db.write_minute(&sys, &apps).expect("write minute");
        }

        db.rollup_hour(hour_ts).expect("rollup hour");
        let stats = db.query_stats();
        assert_eq!(stats.minute_rows, 5);
        assert_eq!(stats.hour_rows, 1);

        let growth = db.query_memory_growth(hour_ts, hour_ts + 3600, 10).expect("growth");
        assert_eq!(growth.len(), 1);
        assert_eq!(growth[0].name, "LeakApp");
        assert_eq!(growth[0].delta_bytes, 2 * 1_073_741_824);
        assert!((growth[0].growth_ratio - 1.0).abs() < 0.001);

        let totals = db.query_window_totals(hour_ts, hour_ts + 3600).expect("totals");
        assert!(totals.disk_read_bytes >= 30_000_000);
        assert!((totals.energy_wh - 1.25).abs() < 0.05);
        assert_eq!(totals.peak_cpu_temp_c, Some(58.0));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn incident_detector_requires_sustained_cpu_spike_and_captures_swap_surge() {
        let mut detector = IncidentDetector::new();
        let hog = vec![sample_group("app:/Applications/Hog.app", "Hog", 240.0, 4 * 1_073_741_824)];

        // 1-tick blip should NOT emit an incident
        assert!(detector.observe(&sample_host(100, 82.0, 0, 1), &hog).is_empty());
        assert!(detector.observe(&sample_host(105, 25.0, 0, 1), &[]).is_empty());

        // 3 consecutive ticks >= 70% followed by recovery emits 1 CPU spike incident
        assert!(detector.observe(&sample_host(200, 76.0, 0, 1), &hog).is_empty());
        assert!(detector.observe(&sample_host(205, 84.0, 0, 1), &hog).is_empty());
        assert!(detector.observe(&sample_host(210, 79.0, 0, 1), &hog).is_empty());
        let emitted = detector.observe(&sample_host(215, 22.0, 0, 1), &[]);
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].kind, "cpu_spike");
        assert_eq!(emitted[0].primary_app_name.as_deref(), Some("Hog"));

        // Swap surge (+800 MiB within 60s) emits swap_surge
        let swap_emitted = detector.observe(&sample_host(240, 20.0, 800 * 1_048_576, 1), &hog);
        assert_eq!(swap_emitted.len(), 1);
        assert_eq!(swap_emitted[0].kind, "swap_surge");

        // Single-app CPU spike (>= 200% with low host CPU) records app peak and flushes cleanly on shutdown
        let low_host = sample_host(300, 24.0, 800 * 1_048_576, 1);
        let nan_app = sample_group("app:/Applications/Broken.app", "Broken", f64::NAN, 100);
        let pair = vec![nan_app, hog[0].clone()];
        assert!(detector.observe(&low_host, &pair).is_empty());
        assert!(detector.observe(&sample_host(305, 25.0, 800 * 1_048_576, 1), &pair).is_empty());
        assert!(detector.observe(&sample_host(310, 26.0, 800 * 1_048_576, 1), &pair).is_empty());
        let flushed = detector.flush_active();
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].kind, "cpu_spike");
        assert!(flushed[0].peak_value >= 200.0);
        assert_eq!(flushed[0].primary_app_name.as_deref(), Some("Hog"));
    }

    #[test]
    fn sqlite_rollup_backfill_hour_tier_queries_and_app_prune() {
        let dir = std::env::temp_dir().join(format!("osko-test-hour-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db_file = dir.join("telemetry.sqlite");
        let mut db = TelemetryDb::open_rw(&db_file).expect("open db");

        let base_hour: i64 = 1_760_000_400; // aligned to 3600
        assert_eq!(base_hour % 3600, 0);

        // Write two hours of minute data where app mem_end rises then drops in hour 0,
        // and rises further in hour 1, verifying app_hour.mem_end uses latest ts (not MAX)
        for h in 0..2 {
            let h_ts = base_hour + h * 3600;
            for m in 0..3 {
                let ts = h_ts + m * 60;
                let sys = MinuteSystemRow {
                    ts,
                    cpu_avg: 20.0,
                    cpu_user: 15.0,
                    cpu_system: 5.0,
                    cpu_peak: 30.0,
                    mem_used: 20 * 1_073_741_824,
                    mem_app: 12 * 1_073_741_824,
                    mem_wired: 4 * 1_073_741_824,
                    mem_compressed: 4 * 1_073_741_824,
                    mem_cached: 8 * 1_073_741_824,
                    mem_physical: 64 * 1_073_741_824,
                    swap_used: 0,
                    mem_pressure_max: 1,
                    gpu_pct: Some(10.0),
                    disk_secs: 60.0,
                    disk_read_bps: 1_000_000.0,
                    disk_write_bps: 500_000.0,
                    net_in_bps: 100_000.0,
                    net_out_bps: 50_000.0,
                    power_watts: Some(12.0),
                    energy: crate::db::EnergyTotals {
                        active_secs: 60.0,
                        measured_secs: 60.0,
                        energy_wh: 12.0 / 60.0,
                        ..Default::default()
                    },
                    battery_pct: Some(80.0),
                    cpu_temp_c: Some(50.0),
                    gpu_temp_c: Some(45.0),
                    fan_rpm_max: Some(1200.0),
                    thermal_max: 0,
                    load_1m: 2.0,
                    sample_count: 12,
                };
                // Hour 0: 1G -> 4G peak -> 2G end. Hour 1: 2G -> 3G -> 5G end.
                let mem_end = match (h, m) {
                    (0, 0) => 1_073_741_824,
                    (0, 1) => 4 * 1_073_741_824,
                    (0, 2) => 2 * 1_073_741_824,
                    (1, 0) => 2 * 1_073_741_824,
                    (1, 1) => 3 * 1_073_741_824,
                    _ => 5 * 1_073_741_824,
                };
                let apps = vec![MinuteAppRow {
                    app_key: "app:/Applications/Steady.app".into(),
                    name: "Steady".into(),
                    bundle_id: None,
                    bundle_path: Some("/Applications/Steady.app".into()),
                    category: "application".into(),
                    cpu_avg: 10.0,
                    cpu_peak: 20.0,
                    mem_avg: mem_end,
                    mem_peak: mem_end,
                    mem_end,
                    wakeups_avg: 10.0,
                    disk_bytes: 1_000_000,
                    proc_count: 1,
                }];
                db.write_minute(&sys, &apps).expect("write minute");
            }
        }

        // Backfill both hours at once
        let rolled = db.rollup_pending_hours(base_hour + 2 * 3600).expect("backfill");
        assert_eq!(rolled, 2);

        // Query across a >48h span so hour tier is selected; delta should be 5G - 2G = +3G (NOT 5G - 4G!)
        let growth = db
            .query_memory_growth(base_hour, base_hour + 72 * 3600, 10)
            .expect("hour growth");
        assert_eq!(growth.len(), 1);
        assert_eq!(growth[0].start_bytes, 2 * 1_073_741_824);
        assert_eq!(growth[0].end_bytes, 5 * 1_073_741_824);
        assert_eq!(growth[0].delta_bytes, 3 * 1_073_741_824);

        // Window totals across >48h span should use system_hour weighted by minutes * 60
        let totals = db
            .query_window_totals(base_hour, base_hour + 72 * 3600)
            .expect("hour totals");
        // 2 hours * 3 minutes * 60s * 1_000_000 B/s = 360_000_000 B
        assert_eq!(totals.disk_read_bytes, 360_000_000);

        // Pruning far in the future clears hot/minute buffers but permanently preserves hour history.
        db.prune(base_hour + 60 * 86_400).expect("prune");
        let stats = db.query_stats();
        assert_eq!(stats.hour_rows, 2);
        assert_eq!(stats.minute_rows, 0);

        // Energy ledger must still see the full 2 hours * 3 minutes * 12W = 1.2 Wh permanently
        let ledger = db
            .query_energy_ledger(30, base_hour + 60 * 86_400)
            .expect("energy ledger");
        assert!((ledger.all_time_wh - 1.2).abs() < 0.02);
        assert_eq!(ledger.all_time_active_secs, 360);
        assert!(!ledger.daily.is_empty());
        assert!(!ledger.monthly.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
