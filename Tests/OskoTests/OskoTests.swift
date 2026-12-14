import Foundation
import SQLite3
import XCTest
@testable import Osko

final class OskoTests: XCTestCase {
    func testRoleHintExtractsRuntimeAndElectronHelpersInBothLanguages() {
        XCTAssertEqual(
            ProcessRoleHint.extract(
                name: "Cursor Helper (Renderer)",
                commandLine: "/Applications/Cursor.app/Contents/Frameworks/Cursor Helper.app --type=renderer",
                language: .english
            ),
            "Web Renderer"
        )
        XCTAssertEqual(
            ProcessRoleHint.extract(
                name: "Cursor Helper (Renderer)",
                commandLine: "/Applications/Cursor.app/Contents/Frameworks/Cursor Helper.app --type=renderer",
                language: .simplifiedChinese
            ),
            "页面渲染进程 (Renderer)"
        )
        XCTAssertEqual(
            ProcessRoleHint.extract(
                name: "rustc",
                commandLine: "rustc --crate-name oskod src/main.rs",
                language: .english
            ),
            "Compiling crate: oskod"
        )
        XCTAssertEqual(
            ProcessRoleHint.extract(
                name: "rustc",
                commandLine: "rustc --crate-name oskod src/main.rs",
                language: .simplifiedChinese
            ),
            "编译 crate: oskod"
        )
        XCTAssertEqual(
            ProcessRoleHint.extract(name: "python3.13", commandLine: "python3.13 -u /app/server.py", language: .english),
            "server.py"
        )
    }

    @MainActor
    func testLocaleDefaultsToEnglishAndSwitchesLiveToSimplifiedChinese() {
        let prev = UserDefaults.standard.string(forKey: AppLanguage.storageKey)
        defer {
            if let prev {
                UserDefaults.standard.set(prev, forKey: AppLanguage.storageKey)
                AppLocale.shared.language = AppLanguage(rawValue: prev) ?? .english
            } else {
                AppLocale.shared.language = .english
                UserDefaults.standard.removeObject(forKey: AppLanguage.storageKey)
            }
        }

        UserDefaults.standard.removeObject(forKey: AppLanguage.storageKey)
        XCTAssertEqual(AppLanguage.current, .english)

        AppLocale.shared.language = .english
        XCTAssertEqual(WorkbenchSection.overview.title, "Overview")
        XCTAssertEqual(WorkbenchSection.daemon.title, "Settings")

        let legacyIncident = IncidentDTO(
            id: 1,
            startTs: 1000,
            endTs: 1020,
            kind: "cpu_spike",
            severity: "warning",
            title: "CPU 高负载 88%",
            summary: "持续 20s · cargo 220%",
            peakValue: 88.0,
            primaryAppKey: "proc:cargo",
            primaryAppName: "cargo",
            detailsJson: #"{"top":[["cargo",220.0]]}"#
        )
        XCTAssertEqual(legacyIncident.localizedTitle, "CPU Spike 88%")
        XCTAssertEqual(legacyIncident.localizedSummary, "Sustained 20s · cargo 220%")

        let legacyFan = FanInfoDTO(index: 0, name: "左风扇", rpm: 1500, minRpm: 1200, maxRpm: 5000)
        XCTAssertEqual(legacyFan.localizedName, "Left Fan")

        AppLocale.shared.language = .simplifiedChinese
        XCTAssertEqual(WorkbenchSection.overview.title, "概览")
        XCTAssertEqual(WorkbenchSection.daemon.title, "设置")
        XCTAssertEqual(legacyIncident.localizedTitle, "CPU 高负载 88%")
        XCTAssertEqual(legacyIncident.localizedSummary, "持续 20s · cargo 220%")
        XCTAssertEqual(legacyFan.localizedName, "左风扇")
    }

    func testMetricFormattingNeverAddsCommasToPIDs() {
        XCTAssertEqual(MetricFormat.pid(92042), "92042")
        XCTAssertEqual(MetricFormat.memory(0), "0 MiB")
        XCTAssertEqual(MetricFormat.memory(1_073_741_824), "1.0 GiB")
        XCTAssertEqual(MetricFormat.signedMemory(512 * 1_048_576), "+512.0 MiB")
        XCTAssertEqual(MetricFormat.signedMemory(-64 * 1_048_576), "-64.0 MiB")
        XCTAssertEqual(MetricFormat.duration(3665), "1h 1m")
    }

    func testSQLiteReaderReadsThreeTierSchemaAndMemoryGrowth() async throws {
        let tmp = FileManager.default.temporaryDirectory
            .appendingPathComponent("osko-test-\(UUID().uuidString).sqlite")
        defer { try? FileManager.default.removeItem(at: tmp) }

        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(tmp.path, &db), SQLITE_OK)
        defer { sqlite3_close(db) }

        let schema = """
        CREATE TABLE apps (app_id INTEGER PRIMARY KEY AUTOINCREMENT, app_key TEXT NOT NULL UNIQUE, name TEXT NOT NULL, bundle_id TEXT, bundle_path TEXT, category TEXT NOT NULL);
        CREATE TABLE system_hot (ts INTEGER PRIMARY KEY, cpu_total REAL NOT NULL, cpu_user REAL NOT NULL, cpu_system REAL NOT NULL, mem_used INTEGER NOT NULL, mem_app INTEGER NOT NULL, mem_wired INTEGER NOT NULL, mem_compressed INTEGER NOT NULL, mem_cached INTEGER NOT NULL, mem_physical INTEGER NOT NULL, swap_used INTEGER NOT NULL, mem_pressure INTEGER NOT NULL, gpu_pct REAL, gpu_mem INTEGER, disk_read_bps REAL NOT NULL, disk_write_bps REAL NOT NULL, net_in_bps REAL NOT NULL, net_out_bps REAL NOT NULL, power_watts REAL, battery_pct REAL, charging INTEGER, thermal INTEGER NOT NULL, load_1m REAL NOT NULL, cores_json TEXT);
        CREATE TABLE app_hot (ts INTEGER NOT NULL, app_id INTEGER NOT NULL, cpu REAL NOT NULL, mem INTEGER NOT NULL, has_rss INTEGER NOT NULL, wakeups REAL NOT NULL, disk_bps REAL NOT NULL, proc_count INTEGER NOT NULL, PRIMARY KEY (ts, app_id)) WITHOUT ROWID;
        CREATE TABLE system_minute (ts INTEGER PRIMARY KEY, cpu_avg REAL NOT NULL, cpu_user REAL NOT NULL, cpu_system REAL NOT NULL, cpu_peak REAL NOT NULL, mem_used INTEGER NOT NULL, mem_app INTEGER NOT NULL, mem_wired INTEGER NOT NULL, mem_compressed INTEGER NOT NULL, mem_cached INTEGER NOT NULL, mem_physical INTEGER NOT NULL, swap_used INTEGER NOT NULL, mem_pressure_max INTEGER NOT NULL, gpu_pct REAL, disk_read_bps REAL NOT NULL, disk_write_bps REAL NOT NULL, net_in_bps REAL NOT NULL, net_out_bps REAL NOT NULL, power_watts REAL, battery_pct REAL, thermal_max INTEGER NOT NULL, load_1m REAL NOT NULL, sample_count INTEGER NOT NULL);
        CREATE TABLE app_minute (ts INTEGER NOT NULL, app_id INTEGER NOT NULL, cpu_avg REAL NOT NULL, cpu_peak REAL NOT NULL, mem_avg INTEGER NOT NULL, mem_peak INTEGER NOT NULL, mem_end INTEGER NOT NULL, wakeups_avg REAL NOT NULL, disk_bytes INTEGER NOT NULL, proc_count INTEGER NOT NULL, PRIMARY KEY (ts, app_id)) WITHOUT ROWID;
        CREATE TABLE system_hour (ts INTEGER PRIMARY KEY, cpu_avg REAL NOT NULL, cpu_user REAL NOT NULL, cpu_system REAL NOT NULL, cpu_peak REAL NOT NULL, mem_used INTEGER NOT NULL, mem_app INTEGER NOT NULL, mem_wired INTEGER NOT NULL, mem_compressed INTEGER NOT NULL, mem_physical INTEGER NOT NULL, swap_used INTEGER NOT NULL, mem_pressure_max INTEGER NOT NULL, gpu_pct REAL, disk_read_bps REAL NOT NULL, disk_write_bps REAL NOT NULL, net_in_bps REAL NOT NULL, net_out_bps REAL NOT NULL, power_watts REAL, battery_pct REAL, thermal_max INTEGER NOT NULL, minutes INTEGER NOT NULL);
        CREATE TABLE app_hour (ts INTEGER NOT NULL, app_id INTEGER NOT NULL, cpu_avg REAL NOT NULL, cpu_peak REAL NOT NULL, mem_avg INTEGER NOT NULL, mem_peak INTEGER NOT NULL, mem_end INTEGER NOT NULL, wakeups_avg REAL NOT NULL, disk_bytes INTEGER NOT NULL, minutes INTEGER NOT NULL, PRIMARY KEY (ts, app_id)) WITHOUT ROWID;
        CREATE TABLE incidents (id INTEGER PRIMARY KEY AUTOINCREMENT, start_ts INTEGER NOT NULL, end_ts INTEGER NOT NULL, kind TEXT NOT NULL, severity TEXT NOT NULL, title TEXT NOT NULL, summary TEXT NOT NULL, peak_value REAL NOT NULL, primary_app_id INTEGER, details_json TEXT NOT NULL);

        INSERT INTO apps (app_id, app_key, name, bundle_id, bundle_path, category) VALUES (1, 'bundle:com.demo.app', 'DemoApp', 'com.demo.app', '/Applications/DemoApp.app', 'application');
        INSERT INTO system_minute VALUES (1000, 22.0, 15.0, 7.0, 35.0, 16000000000, 10000000000, 4000000000, 2000000000, 1000000000, 64000000000, 0, 1, 12.0, 1024.0, 2048.0, 500.0, 300.0, 19.5, 98.0, 0, 2.4, 12);
        INSERT INTO system_minute VALUES (1060, 45.0, 32.0, 13.0, 60.0, 17000000000, 11000000000, 4000000000, 2000000000, 1000000000, 64000000000, 0, 1, 28.0, 2048.0, 4096.0, 800.0, 400.0, 28.2, 98.0, 0, 3.8, 12);
        INSERT INTO app_minute VALUES (1000, 1, 18.0, 30.0, 500000000, 520000000, 520000000, 80.0, 1000000, 4);
        INSERT INTO app_minute VALUES (1060, 1, 35.0, 55.0, 750000000, 800000000, 800000000, 140.0, 2500000, 5);
        INSERT INTO incidents (start_ts, end_ts, kind, severity, title, summary, peak_value, primary_app_id, details_json) VALUES (1010, 1055, 'cpu_spike', 'warning', 'CPU Spike 55%', 'DemoApp 55%', 55.0, 1, '{}');
        """
        XCTAssertEqual(sqlite3_exec(db, schema, nil, nil, nil), SQLITE_OK)

        let reader = TelemetrySQLiteReader(dbPath: tmp.path)
        let timeline = await reader.queryTimeline(from: 900, to: 1200, maxPoints: 100)
        XCTAssertEqual(timeline.count, 2)
        XCTAssertEqual(timeline[1].powerWatts ?? 0, 28.2, accuracy: 0.01)

        let topApps = await reader.queryRangeTopApps(from: 900, to: 1200, limit: 10)
        XCTAssertEqual(topApps.first?.name, "DemoApp")
        XCTAssertEqual(topApps.first?.diskBytes, 3_500_000)

        // A brushed [from, to) and the CLI preview must exclude the next tick.
        let firstMinute = await reader.queryRangeTopApps(from: 1000, to: 1060, limit: 10)
        XCTAssertEqual(firstMinute.first?.diskBytes, 1_000_000)
        XCTAssertEqual(firstMinute.first?.cpuAvg, 18.0)
        let empty = await reader.queryRangeTopApps(from: 1060, to: 1060, limit: 10)
        XCTAssertTrue(empty.isEmpty)

        let growth = await reader.queryMemoryGrowth(from: 900, to: 1200, limit: 10)
        XCTAssertEqual(growth.first?.deltaBytes, 280_000_000)
        XCTAssertTrue(growth.first?.isSuspectLeak == true)

        let incidents = await reader.queryIncidents(since: 900, limit: 10)
        XCTAssertEqual(incidents.count, 1)
        XCTAssertEqual(incidents.first?.primaryAppName, "DemoApp")

        let totals = await reader.queryWindowTotals(from: 900, to: 1200)
        XCTAssertEqual(totals.diskReadBytes, 184_320)
        XCTAssertEqual(totals.energyWh, 0.795, accuracy: 1e-9)
        XCTAssertNil(totals.peakPowerWatts) // Legacy minute averages are not samples.

        let diskSorted = await reader.queryRangeTopApps(from: 900, to: 1200, limit: 10, sortBy: .disk)
        XCTAssertEqual(diskSorted.first?.name, "DemoApp")
    }

    func testWindowTotalsRespectSystemIntervalsAndObservedPeaks() async throws {
        let tmp = FileManager.default.temporaryDirectory
            .appendingPathComponent("osko-intervals-\(UUID().uuidString).sqlite")
        defer { try? FileManager.default.removeItem(at: tmp) }
        var db: OpaquePointer?
        XCTAssertEqual(sqlite3_open(tmp.path, &db), SQLITE_OK)
        defer { sqlite3_close(db) }

        let schema = """
        CREATE TABLE system_minute (
            ts INTEGER PRIMARY KEY, sample_count INTEGER, power_watts REAL, active_secs REAL,
            measured_secs REAL, disk_secs REAL, energy_wh REAL, power_peak_w REAL, peak_ts INTEGER,
            disk_read_bps REAL DEFAULT 10, disk_write_bps REAL DEFAULT 20,
            net_in_bps REAL DEFAULT 30, net_out_bps REAL DEFAULT 40
        );
        INSERT INTO system_minute (ts, sample_count, power_watts, active_secs, measured_secs,
                                   disk_secs, energy_wh, power_peak_w, peak_ts) VALUES
            (3540, 4, 90, 8, 4, 4, 0.10, 120, 3597), (3600, 3, 72, 10, 5, 5, 0.10, 80, 3640),
            (3720, 6, 60, NULL, NULL, NULL, NULL, NULL, NULL), (3780, 8, NULL, 40, 0, 30, 0, NULL, NULL);
        CREATE TABLE system_hour AS SELECT *, 1 AS minutes, (1 << 59) AS minute_mask FROM system_minute WHERE ts = 3540;
        UPDATE system_hour SET ts = 0;
        CREATE TABLE system_hot (
            ts INTEGER PRIMARY KEY, power_watts REAL, dt_secs REAL, carry_secs REAL,
            physical_disk_available INTEGER, cpu_power_watts REAL DEFAULT 10, gpu_power_watts REAL DEFAULT 20,
            disk_read_bps REAL DEFAULT 10, disk_write_bps REAL DEFAULT 20,
            net_in_bps REAL DEFAULT 30, net_out_bps REAL DEFAULT 40
        );
        INSERT INTO system_hot (ts, power_watts, dt_secs, carry_secs, physical_disk_available) VALUES
            (3625, NULL, 5, 0, 0), (3640, 80, 1.5, 0, 1), (3658, 12, 2, 0, 1),
            (3661, 144, 2.5, 1.5, 1), (3663, 36, 2, 0, 1), (3668, NULL, 5, 0, 0),
            (3670, 0, 2, 0, 1), (3682, 150, 0, 0, 1), (3905, 72, NULL, NULL, NULL);
        """
        XCTAssertEqual(sqlite3_exec(db, schema, nil, nil, nil), SQLITE_OK)
        let reader = TelemetrySQLiteReader(dbPath: tmp.path)

        // One hour + one minute + live tail. The minute already includes 1.5 s of the 144 W sample.
        let total = await reader.queryWindowTotals(from: 0, to: 3668)
        XCTAssertEqual(total.energyWh, 0.26, accuracy: 1e-9)
        XCTAssertEqual(total.peakPowerWatts, 144)
        XCTAssertEqual(total.diskReadBytes, 120)
        XCTAssertEqual(total.diskWriteBytes, 240)
        XCTAssertEqual(total.netInBytes, 780)
        XCTAssertEqual(total.netOutBytes, 1040)

        let pruned = await reader.queryWindowTotals(from: 3590, to: 3598)
        XCTAssertEqual(pruned.energyWh, 0)
        XCTAssertEqual(pruned.peakPowerWatts, 120)
        let beforePeak = await reader.queryWindowTotals(from: 3590, to: 3597)
        XCTAssertNil(beforePeak.peakPowerWatts)
        let atPeak = await reader.queryWindowTotals(from: 3597, to: 3598)
        XCTAssertEqual(atPeak.peakPowerWatts, 120)
        let minuteEdge = await reader.queryWindowTotals(from: 3639, to: 3640)
        XCTAssertNil(minuteEdge.peakPowerWatts)
        XCTAssertEqual(minuteEdge.energyWh, 80.0 / 3600, accuracy: 1e-9)
        let minute = await reader.queryWindowTotals(from: 3600, to: 3660)
        XCTAssertEqual(minute.energyWh, 0.10, accuracy: 1e-9)
        XCTAssertEqual(minute.peakPowerWatts, 80)
        let clipped = await reader.queryWindowTotals(from: 3659, to: 3662)
        XCTAssertEqual(clipped.energyWh, 0.09, accuracy: 1e-9)
        XCTAssertEqual(clipped.peakPowerWatts, 144)

        let missing = await reader.queryWindowTotals(from: 3664, to: 3668)
        XCTAssertEqual(missing.energyWh, 0)
        XCTAssertNil(missing.peakPowerWatts)
        XCTAssertEqual(missing.diskReadBytes, 0)
        XCTAssertEqual(missing.netInBytes, 120)
        let beforeZero = await reader.queryWindowTotals(from: 3669, to: 3670)
        XCTAssertNil(beforeZero.peakPowerWatts)
        let zero = await reader.queryWindowTotals(from: 3670, to: 3682)
        XCTAssertEqual(zero.peakPowerWatts, 0)
        let resumed = await reader.queryWindowTotals(from: 3682, to: 3683)
        XCTAssertEqual(resumed.energyWh, 0)
        XCTAssertEqual(resumed.peakPowerWatts, 150)
        let empty = await reader.queryWindowTotals(from: 3682, to: 3682)
        XCTAssertNil(empty.peakPowerWatts)

        let migrated = await reader.queryWindowTotals(from: 3720, to: 3905)
        XCTAssertEqual(migrated.energyWh, 0.6, accuracy: 1e-9)
        XCTAssertNil(migrated.peakPowerWatts)

        XCTAssertEqual(sqlite3_exec(db, "DELETE FROM system_minute WHERE ts = 3540", nil, nil, nil), SQLITE_OK)
        let sparse = await reader.queryWindowTotals(from: 3540, to: 3600)
        XCTAssertEqual(sparse.energyWh, 0.10, accuracy: 1e-9)
        let partial = await reader.queryWindowTotals(from: 3541, to: 3600)
        XCTAssertEqual(partial.energyWh, 0)
    }

    @MainActor
    func testProcessActionsProtectsSystemProcessesAndVerifiesStartTime() {
        let uid = getuid()
        XCTAssertFalse(ProcessActions.canTerminate(pid: 1, uid: uid, name: "launchd"))
        XCTAssertFalse(ProcessActions.canTerminate(pid: 9999, uid: uid, name: "Finder"))
        XCTAssertFalse(ProcessActions.canTerminate(pid: 9999, uid: uid, name: "oskod"))
        XCTAssertFalse(ProcessActions.canTerminate(
            pid: 9999,
            uid: uid,
            name: "ControlCenter",
            path: "/System/Library/CoreServices/ControlCenter.app/Contents/MacOS/ControlCenter"
        ))
        XCTAssertTrue(ProcessActions.canTerminate(pid: 9999, uid: uid, name: "node", path: "/opt/homebrew/bin/node"))
        // Mismatched start timestamp must fail live PID verification
        XCTAssertFalse(ProcessActions.verifyLiveProcess(pid: getppid(), expectedStartedUs: 12345))
    }

    @MainActor
    func testIncidentLocalizationHandlesNonFinitePeakAndJumpToIncidentClampsRange() {
        let nanIncident = IncidentDTO(
            id: 42,
            startTs: 5000,
            endTs: 4000, // corrupted endTs < startTs
            kind: "cpu_spike",
            severity: "warning",
            title: "CPU Spike",
            summary: "",
            peakValue: .nan,
            primaryAppKey: nil,
            primaryAppName: nil,
            detailsJson: "{}"
        )
        XCTAssertEqual(nanIncident.localizedTitle, "CPU Spike 0%")

        let swapNoDelta = IncidentDTO(
            id: 43,
            startTs: 1000,
            endTs: 1060,
            kind: "swap_surge",
            severity: "warning",
            title: "Swap Grew",
            summary: "",
            peakValue: 2.5,
            primaryAppKey: nil,
            primaryAppName: "Xcode",
            detailsJson: "{}"
        )
        XCTAssertFalse(swapNoDelta.localizedSummary.contains("+0 MiB"))

        let store = WorkbenchStore(previewMode: true)
        store.jumpToIncident(nanIncident)
        XCTAssertNotNil(store.brushedRange)
        if let r = store.brushedRange {
            XCTAssertLessThan(r.lowerBound, r.upperBound)
        }
    }
}
