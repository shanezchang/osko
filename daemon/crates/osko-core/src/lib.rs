pub mod db;
pub mod incidents;
pub mod models;
pub mod paths;

#[cfg(test)]
mod tests {
    use super::db::{MinuteAppRow, MinuteSystemRow, TelemetryDb};
    use super::incidents::IncidentDetector;
    use super::models::{AppGroup, HostTelemetry};

    fn sample_host(ts: i64, cpu: f64, swap: u64, pressure: i32) -> HostTelemetry {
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
            swap_total: 0,
            mem_pressure: pressure,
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

    fn sample_group(key: &str, name: &str, cpu: f64, mem: u64) -> AppGroup {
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
                disk_read_bps: 100_000.0,
                disk_write_bps: 50_000.0,
                net_in_bps: 10_000.0,
                net_out_bps: 5_000.0,
                power_watts: Some(15.0),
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
    }
}
