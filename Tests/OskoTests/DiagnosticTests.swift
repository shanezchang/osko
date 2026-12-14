import Foundation
import XCTest
@testable import Osko

final class DiagnosticTests: XCTestCase {
    // Same T = 10 * 86_400 fixture as recorder.rs::brief_uses_covered_tick_and_never_borrows_later_app_samples.
    private let replay = """
    {"schema":"osko.replay.v1","ts":864004,"sample_ts":864000,"resolution_secs":5,"saved":true,
     "host_cpu_pct":0.0,"memory_bytes":0,"gpu_pct":0.0,"power_watts":0.0,
     "before_cpu":10.0,"after_cpu":80.0,"baseline_cpu":null,"apps_from_ts":863974,"apps_to_ts":864004,
     "apps":[{"name":"Editor","cpu_avg":145.0,"mem_peak":400}]}
    """

    private let interval = """
    {"schema":"osko.diagnose.v1","from_ts":3600,"to_ts":3780,"covered_secs":30,"estimated_secs":60,
     "unknown_secs":90,"tiers":["hot","minute"],"gaps":[{"from_ts":3660,"to_ts":3720}],"gap_count":1,
     "host_cpu_avg_pct":0,"host_cpu_peak_pct":0,"host_cpu_peak_tier":"hot",
     "memory_peak_bytes":1048576,"memory_peak_tier":"minute","power_peak_w":null,"power_peak_ts":null,
     "power_peak_tier":null,"energy_wh":0,"estimated_wh":null,"measured_secs":15,
     "before_cpu_pct":11,"after_cpu_pct":null,"baseline_cpu_pct":0,
     "apps":[{"name":"应用 A - Beta","cpu_avg":120,"mem_peak":0}],"incident_count":0}
    """

    private let health = """
    {"schema":"osko.doctor.v1","status":"error","checked_ts":86400,"daemon_online":false,
     "daemon_version":null,"db_readable":false,"last_write_ts":null,"age_secs":null,"minutes_24h":null,
     "last_minute_ts":null,"sample_interval_secs":null,"total_samples":null,"write_failures":null,
     "issues":["daemon_offline","database_missing"]}
    """

    private func object(_ text: String) throws -> NSDictionary {
        try XCTUnwrap(JSONSerialization.jsonObject(with: Data(text.utf8)) as? NSDictionary)
    }

    func testFixedCommandsAndHalfOpenBounds() throws {
        XCTAssertEqual(try DiagnosticRequest.point(864004).arguments(), ["why", "--at", "864004", "--brief", "--json"])
        XCTAssertEqual(try DiagnosticRequest.interval(from: 3600, to: 3780).arguments(),
                       ["diagnose", "--from", "3600", "--to", "3780", "--json"])
        XCTAssertEqual(try DiagnosticRequest.doctor.arguments(), ["doctor", "--json"])
        XCTAssertNoThrow(try DiagnosticRequest.interval(from: 0, to: 30 * 86_400).arguments())
        let invalid: [DiagnosticRequest] = [
            .point(-1), .point(.max), .interval(from: .min, to: .max), .interval(from: 0, to: 0),
            .interval(from: 10, to: 9), .interval(from: 0, to: 30 * 86_400 + 1)
        ]
        for request in invalid {
            XCTAssertThrowsError(try request.arguments()) { XCTAssertEqual($0 as? DiagnosticFailure, .invalidTime) }
        }
    }

    func testReplayPreservesRequestedTimeSampleZeroAndNull() throws {
        let report = try DiagnosticReport(data: Data(replay.utf8), request: .point(864004), language: .english)
        XCTAssertEqual(try object(report.json), try object(replay))
        XCTAssertTrue(report.text.contains("Unix 864004"))
        XCTAssertTrue(report.text.contains("Unix 864000"))
        XCTAssertTrue(report.text.contains("Resolution 5s"))
        XCTAssertTrue(report.text.contains("Unix [863974, 864004]"))
        XCTAssertTrue(report.text.contains("100% = one core"))
        XCTAssertTrue(report.text.contains("0 MiB"))
        XCTAssertTrue(report.text.contains("—"))
    }

    func testNoSampleIsNotZeroAndUnknownVersionsNeverFallBackToRawOutput() throws {
        let empty = """
        {"schema":"osko.replay.v1","ts":864004,"sample_ts":null,"resolution_secs":0,"saved":false,
         "host_cpu_pct":null,"memory_bytes":null,"gpu_pct":null,"power_watts":null,"before_cpu":null,
         "after_cpu":null,"baseline_cpu":null,"apps_from_ts":null,"apps_to_ts":null,"apps":[]}
        """
        let report = try DiagnosticReport(data: Data(empty.utf8), request: .point(864004), language: .simplifiedChinese)
        XCTAssertTrue(report.text.contains("没有采样覆盖"))
        XCTAssertFalse(report.text.contains("0 MiB"))
        XCTAssertEqual(try object(report.json), try object(empty))
        for bad in ["unknown flag: --brief", "{\"brief\":\(replay)}", replay.replacingOccurrences(of: ".v1", with: ".v2")] {
            XCTAssertThrowsError(try DiagnosticReport(data: Data(bad.utf8), request: .point(864004), language: .english)) {
                XCTAssertEqual($0 as? DiagnosticFailure, .incompatible)
            }
        }
        XCTAssertThrowsError(try DiagnosticReport(data: Data(replay.utf8), request: .point(864005), language: .english))
    }

    func testBothFormatsUseTheSameAllowlist() throws {
        var data = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(replay.utf8)) as? [String: Any])
        data["note"] = "secret note"
        data["logs"] = ["secret log"]
        data["apps"] = ["/secret/app", "C:\\secret", "worker --secret", "secret\ntext", "PID 1234", "1234", "应用 A - Beta", "B", "C", "D", "E", "secret"].map {
            ["name": $0, "cpu_avg": 220, "mem_peak": 1024, "pid": 7, "bundle_path": "/secret", "cmdline": "secret"] as [String: Any]
        }
        let report = try DiagnosticReport(data: JSONSerialization.data(withJSONObject: data), request: .point(864004), language: .english)
        let apps = try XCTUnwrap(try object(report.json)["apps"] as? [[String: Any]])
        XCTAssertEqual(apps.compactMap { $0["name"] as? String }, ["应用 A - Beta", "B", "C", "D", "E"])
        for content in [report.text, report.json] {
            XCTAssertFalse(content.contains("secret"))
            XCTAssertFalse(content.contains("pid"))
        }
    }

    func testIntervalCoverageIsDistinctFromLocatableGapsAndBucketMeans() throws {
        let report = try DiagnosticReport(data: Data(interval.utf8), request: .interval(from: 3600, to: 3780), language: .simplifiedChinese)
        XCTAssertEqual(try object(report.json), try object(interval))
        XCTAssertTrue(report.text.contains("不含结束时刻"))
        XCTAssertTrue(report.text.contains("30s / 60s / 90s"))
        XCTAssertTrue(report.text.contains("[3660, 3720)"))
        XCTAssertTrue(report.text.contains("内存桶均值的最高值"))
        XCTAssertTrue(report.text.contains("不能证明因果"))
        XCTAssertThrowsError(try DiagnosticReport(data: Data(interval.utf8), request: .interval(from: 3600, to: 3779), language: .english))
    }

    func testDoctorOfflineIsValidEvidenceNotAnExecutionFailure() throws {
        let report = try DiagnosticReport(data: Data(health.utf8), request: .doctor, language: .simplifiedChinese)
        XCTAssertEqual(try object(report.json), try object(health))
        XCTAssertTrue(report.text.contains("离线"))
        XCTAssertTrue(report.text.contains("尚无历史数据库"))
        let invalid = health.replacingOccurrences(of: "database_missing", with: "/private/path")
        XCTAssertThrowsError(try DiagnosticReport(data: Data(invalid.utf8), request: .doctor, language: .english))
    }
}
