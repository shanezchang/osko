import Foundation
import SQLite3

/// Pure read-only SQLite WAL reader executed off the main actor.
/// Reads directly from `oskod`'s three-tier SQLite database with zero lock contention.
public actor TelemetrySQLiteReader {
    private let dbPath: String

    public init(dbPath: String = OskoPaths.dbURL.path) {
        self.dbPath = dbPath
    }

    private func openReadOnly() -> OpaquePointer? {
        guard FileManager.default.fileExists(atPath: dbPath) else { return nil }
        var db: OpaquePointer?
        let flags = SQLITE_OPEN_READONLY | SQLITE_OPEN_NOMUTEX
        guard sqlite3_open_v2(dbPath, &db, flags, nil) == SQLITE_OK, let db else {
            if let db { sqlite3_close(db) }
            return nil
        }
        sqlite3_busy_timeout(db, 2000)
        return db
    }

    public func queryTimeline(from fromTs: Int64, to toTs: Int64, maxPoints: Int64 = 180) -> [TimelinePointDTO] {
        guard let db = openReadOnly() else { return [] }
        defer { sqlite3_close(db) }

        let span = max(1, toTs - fromTs)
        if span <= 20 * 60 {
            let hot = queryTimelineTier(db: db, table: "system_hot", from: fromTs, to: toTs, maxPoints: maxPoints, minBucket: 5)
            if hot.count >= 2 { return hot }
            let mins = queryTimelineTier(db: db, table: "system_minute", from: fromTs, to: toTs, maxPoints: maxPoints, minBucket: 60)
            if !mins.isEmpty { return mins }
            if !hot.isEmpty { return hot }
            return queryTimelineTier(db: db, table: "system_hour", from: fromTs, to: toTs, maxPoints: maxPoints, minBucket: 3600)
        }
        if span > 48 * 3600 {
            let hr = queryTimelineTier(db: db, table: "system_hour", from: fromTs, to: toTs, maxPoints: maxPoints, minBucket: 3600)
            if hr.count >= 2 { return hr }
        }
        let minPts = queryTimelineTier(db: db, table: "system_minute", from: fromTs, to: toTs, maxPoints: maxPoints, minBucket: 60)
        if minPts.count >= 2 { return minPts }
        let hotPts = queryTimelineTier(db: db, table: "system_hot", from: fromTs, to: toTs, maxPoints: maxPoints, minBucket: 5)
        return hotPts.isEmpty ? minPts : hotPts
    }

    private func queryTimelineTier(
        db: OpaquePointer,
        table: String,
        from fromTs: Int64,
        to toTs: Int64,
        maxPoints: Int64,
        minBucket: Int64
    ) -> [TimelinePointDTO] {
        let span = max(1, toTs - fromTs)
        let bucket = max(minBucket, span / max(20, maxPoints))

        let hasThermalCols = tableHasColumn(db: db, table: table, column: "cpu_temp_c")
        let extraCols = hasThermalCols
            ? ", AVG(cpu_temp_c), AVG(gpu_temp_c), MAX(fan_rpm_max)"
            : ", NULL, NULL, NULL"

        let sql: String
        switch table {
        case "system_hot":
            sql = """
            SELECT (ts / ?1) * ?1 AS b,
                   AVG(cpu_total), AVG(cpu_user), AVG(cpu_system),
                   CAST(AVG(mem_used) AS INTEGER), CAST(AVG(mem_app) AS INTEGER),
                   CAST(AVG(mem_wired) AS INTEGER), CAST(AVG(mem_compressed) AS INTEGER),
                   MAX(mem_physical), MAX(swap_used), MAX(mem_pressure),
                   AVG(gpu_pct), AVG(disk_read_bps), AVG(disk_write_bps),
                   AVG(net_in_bps), AVG(net_out_bps), AVG(power_watts), AVG(battery_pct), MAX(thermal)\(extraCols)
            FROM system_hot WHERE ts BETWEEN ?2 AND ?3 GROUP BY b ORDER BY b
            """
        case "system_hour":
            sql = """
            SELECT (ts / ?1) * ?1 AS b,
                   AVG(cpu_avg), AVG(cpu_user), AVG(cpu_system),
                   CAST(AVG(mem_used) AS INTEGER), CAST(AVG(mem_app) AS INTEGER),
                   CAST(AVG(mem_wired) AS INTEGER), CAST(AVG(mem_compressed) AS INTEGER),
                   MAX(mem_physical), MAX(swap_used), MAX(mem_pressure_max),
                   AVG(gpu_pct), AVG(disk_read_bps), AVG(disk_write_bps),
                   AVG(net_in_bps), AVG(net_out_bps), AVG(power_watts), AVG(battery_pct), MAX(thermal_max)\(extraCols)
            FROM system_hour WHERE ts BETWEEN ?2 AND ?3 GROUP BY b ORDER BY b
            """
        default:
            sql = """
            SELECT (ts / ?1) * ?1 AS b,
                   AVG(cpu_avg), AVG(cpu_user), AVG(cpu_system),
                   CAST(AVG(mem_used) AS INTEGER), CAST(AVG(mem_app) AS INTEGER),
                   CAST(AVG(mem_wired) AS INTEGER), CAST(AVG(mem_compressed) AS INTEGER),
                   MAX(mem_physical), MAX(swap_used), MAX(mem_pressure_max),
                   AVG(gpu_pct), AVG(disk_read_bps), AVG(disk_write_bps),
                   AVG(net_in_bps), AVG(net_out_bps), AVG(power_watts), AVG(battery_pct), MAX(thermal_max)\(extraCols)
            FROM system_minute WHERE ts BETWEEN ?2 AND ?3 GROUP BY b ORDER BY b
            """
        }

        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK, let stmt else { return [] }
        defer { sqlite3_finalize(stmt) }

        sqlite3_bind_int64(stmt, 1, bucket)
        sqlite3_bind_int64(stmt, 2, fromTs)
        sqlite3_bind_int64(stmt, 3, toTs)

        var points: [TimelinePointDTO] = []
        while sqlite3_step(stmt) == SQLITE_ROW {
            points.append(
                TimelinePointDTO(
                    ts: sqlite3_column_int64(stmt, 0),
                    cpuTotal: sqlite3_column_double(stmt, 1),
                    cpuUser: sqlite3_column_double(stmt, 2),
                    cpuSystem: sqlite3_column_double(stmt, 3),
                    memUsed: UInt64(max(0, sqlite3_column_int64(stmt, 4))),
                    memApp: UInt64(max(0, sqlite3_column_int64(stmt, 5))),
                    memWired: UInt64(max(0, sqlite3_column_int64(stmt, 6))),
                    memCompressed: UInt64(max(0, sqlite3_column_int64(stmt, 7))),
                    memPhysical: UInt64(max(0, sqlite3_column_int64(stmt, 8))),
                    swapUsed: UInt64(max(0, sqlite3_column_int64(stmt, 9))),
                    memPressure: sqlite3_column_int(stmt, 10),
                    gpuPct: colOptionalDouble(stmt, 11),
                    diskReadBps: sqlite3_column_double(stmt, 12),
                    diskWriteBps: sqlite3_column_double(stmt, 13),
                    netInBps: sqlite3_column_double(stmt, 14),
                    netOutBps: sqlite3_column_double(stmt, 15),
                    powerWatts: colOptionalDouble(stmt, 16),
                    batteryPct: colOptionalDouble(stmt, 17),
                    cpuTempC: colOptionalDouble(stmt, 19),
                    gpuTempC: colOptionalDouble(stmt, 20),
                    fanRpmMax: colOptionalDouble(stmt, 21),
                    thermalLevel: sqlite3_column_int(stmt, 18)
                )
            )
        }
        return points
    }

    public func queryRangeTopApps(
        from fromTs: Int64,
        to toTs: Int64,
        limit: Int = 25,
        sortBy: RangeSortKey = .cpuAvg
    ) -> [RangeAppSummaryDTO] {
        guard let db = openReadOnly() else { return [] }
        defer { sqlite3_close(db) }

        let span = max(1, toTs - fromTs)
        if span <= 20 * 60 {
            let hot = queryRangeTopAppsTier(db: db, table: "app_hot", from: fromTs, to: toTs, limit: limit, sortBy: sortBy)
            if !hot.isEmpty { return hot }
            let mins = queryRangeTopAppsTier(db: db, table: "app_minute", from: fromTs, to: toTs, limit: limit, sortBy: sortBy)
            if !mins.isEmpty { return mins }
            return queryRangeTopAppsTier(db: db, table: "app_hour", from: fromTs, to: toTs, limit: limit, sortBy: sortBy)
        }
        if span > 48 * 3600 {
            let hr = queryRangeTopAppsTier(db: db, table: "app_hour", from: fromTs, to: toTs, limit: limit, sortBy: sortBy)
            if !hr.isEmpty { return hr }
        }
        let mins = queryRangeTopAppsTier(db: db, table: "app_minute", from: fromTs, to: toTs, limit: limit, sortBy: sortBy)
        if !mins.isEmpty { return mins }
        let hr = queryRangeTopAppsTier(db: db, table: "app_hour", from: fromTs, to: toTs, limit: limit, sortBy: sortBy)
        if !hr.isEmpty { return hr }
        return queryRangeTopAppsTier(db: db, table: "app_hot", from: fromTs, to: toTs, limit: limit, sortBy: sortBy)
    }

    private func queryRangeTopAppsTier(
        db: OpaquePointer,
        table: String,
        from fromTs: Int64,
        to toTs: Int64,
        limit: Int,
        sortBy: RangeSortKey
    ) -> [RangeAppSummaryDTO] {
        let sql: String
        switch table {
        case "app_hot":
            let orderExpr: String = switch sortBy {
            case .cpuAvg: "AVG(h.cpu) DESC"
            case .memPeak: "MAX(h.mem) DESC"
            case .wakeups: "AVG(h.wakeups) DESC"
            case .disk: "SUM(h.disk_bps * 5) DESC"
            }
            sql = """
            SELECT a.app_key, a.name, a.bundle_path, a.category,
                   AVG(h.cpu), MAX(h.cpu), CAST(AVG(h.mem) AS INTEGER), MAX(h.mem),
                   AVG(h.wakeups), CAST(SUM(h.disk_bps * 5) AS INTEGER), COUNT(*)
            FROM app_hot h
            JOIN apps a ON a.app_id = h.app_id
            WHERE h.ts BETWEEN ?1 AND ?2
            GROUP BY h.app_id
            ORDER BY \(orderExpr)
            LIMIT ?3
            """
        case "app_hour":
            let orderExpr: String = switch sortBy {
            case .cpuAvg: "AVG(h.cpu_avg) DESC"
            case .memPeak: "MAX(h.mem_peak) DESC"
            case .wakeups: "AVG(h.wakeups_avg) DESC"
            case .disk: "SUM(h.disk_bytes) DESC"
            }
            sql = """
            SELECT a.app_key, a.name, a.bundle_path, a.category,
                   AVG(h.cpu_avg), MAX(h.cpu_peak), CAST(AVG(h.mem_avg) AS INTEGER), MAX(h.mem_peak),
                   AVG(h.wakeups_avg), SUM(h.disk_bytes), SUM(h.minutes)
            FROM app_hour h
            JOIN apps a ON a.app_id = h.app_id
            WHERE h.ts BETWEEN ?1 AND ?2
            GROUP BY h.app_id
            ORDER BY \(orderExpr)
            LIMIT ?3
            """
        default:
            let orderExpr: String = switch sortBy {
            case .cpuAvg: "AVG(m.cpu_avg) DESC"
            case .memPeak: "MAX(m.mem_peak) DESC"
            case .wakeups: "AVG(m.wakeups_avg) DESC"
            case .disk: "SUM(m.disk_bytes) DESC"
            }
            sql = """
            SELECT a.app_key, a.name, a.bundle_path, a.category,
                   AVG(m.cpu_avg), MAX(m.cpu_peak), CAST(AVG(m.mem_avg) AS INTEGER), MAX(m.mem_peak),
                   AVG(m.wakeups_avg), SUM(m.disk_bytes), COUNT(*)
            FROM app_minute m
            JOIN apps a ON a.app_id = m.app_id
            WHERE m.ts BETWEEN ?1 AND ?2
            GROUP BY m.app_id
            ORDER BY \(orderExpr)
            LIMIT ?3
            """
        }

        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK, let stmt else { return [] }
        defer { sqlite3_finalize(stmt) }

        sqlite3_bind_int64(stmt, 1, fromTs)
        sqlite3_bind_int64(stmt, 2, toTs)
        sqlite3_bind_int64(stmt, 3, Int64(limit))

        var out: [RangeAppSummaryDTO] = []
        while sqlite3_step(stmt) == SQLITE_ROW {
            out.append(
                RangeAppSummaryDTO(
                    appKey: colString(stmt, 0) ?? "",
                    name: colString(stmt, 1) ?? "",
                    bundlePath: colString(stmt, 2),
                    category: colString(stmt, 3) ?? "background",
                    cpuAvg: sqlite3_column_double(stmt, 4),
                    cpuPeak: sqlite3_column_double(stmt, 5),
                    memAvg: UInt64(max(0, sqlite3_column_int64(stmt, 6))),
                    memPeak: UInt64(max(0, sqlite3_column_int64(stmt, 7))),
                    wakeupsAvg: sqlite3_column_double(stmt, 8),
                    diskBytes: UInt64(max(0, sqlite3_column_int64(stmt, 9))),
                    sampleCount: UInt32(max(0, sqlite3_column_int64(stmt, 10)))
                )
            )
        }
        return out
    }

    public func queryMemoryGrowth(from fromTs: Int64, to toTs: Int64, limit: Int = 20) -> [MemoryGrowthDTO] {
        guard let db = openReadOnly() else { return [] }
        defer { sqlite3_close(db) }

        let span = max(1, toTs - fromTs)
        if span <= 20 * 60 {
            let hot = queryMemoryGrowthTier(db: db, table: "app_hot", from: fromTs, to: toTs, limit: limit)
            if !hot.isEmpty { return hot }
            let mins = queryMemoryGrowthTier(db: db, table: "app_minute", from: fromTs, to: toTs, limit: limit)
            if !mins.isEmpty { return mins }
            return queryMemoryGrowthTier(db: db, table: "app_hour", from: fromTs, to: toTs, limit: limit)
        }
        if span > 48 * 3600 {
            let hr = queryMemoryGrowthTier(db: db, table: "app_hour", from: fromTs, to: toTs, limit: limit)
            if !hr.isEmpty { return hr }
        }
        let minRes = queryMemoryGrowthTier(db: db, table: "app_minute", from: fromTs, to: toTs, limit: limit)
        if !minRes.isEmpty { return minRes }
        let hrRes = queryMemoryGrowthTier(db: db, table: "app_hour", from: fromTs, to: toTs, limit: limit)
        if !hrRes.isEmpty { return hrRes }
        return queryMemoryGrowthTier(db: db, table: "app_hot", from: fromTs, to: toTs, limit: limit)
    }

    private func queryMemoryGrowthTier(
        db: OpaquePointer,
        table: String,
        from fromTs: Int64,
        to toTs: Int64,
        limit: Int
    ) -> [MemoryGrowthDTO] {
        let sql: String
        switch table {
        case "app_hot":
            sql = """
              SELECT a.app_key, a.name, a.bundle_path, a.category, h.ts, h.mem
              FROM app_hot h JOIN apps a ON a.app_id = h.app_id
              WHERE h.ts BETWEEN ?1 AND ?2
              ORDER BY a.app_id, h.ts ASC
              """
        case "app_hour":
            sql = """
              SELECT a.app_key, a.name, a.bundle_path, a.category, h.ts, h.mem_end
              FROM app_hour h JOIN apps a ON a.app_id = h.app_id
              WHERE h.ts BETWEEN ?1 AND ?2
              ORDER BY a.app_id, h.ts ASC
              """
        default:
            sql = """
              SELECT a.app_key, a.name, a.bundle_path, a.category, m.ts, m.mem_end
              FROM app_minute m JOIN apps a ON a.app_id = m.app_id
              WHERE m.ts BETWEEN ?1 AND ?2
              ORDER BY a.app_id, m.ts ASC
              """
        }

        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK, let stmt else { return [] }
        defer { sqlite3_finalize(stmt) }

        sqlite3_bind_int64(stmt, 1, fromTs)
        sqlite3_bind_int64(stmt, 2, toTs)

        struct Bucket {
            let name: String
            let bundlePath: String?
            let category: String
            var points: [UInt64]
        }

        var grouped: [String: Bucket] = [:]
        while sqlite3_step(stmt) == SQLITE_ROW {
            guard let key = colString(stmt, 0), let name = colString(stmt, 1) else { continue }
            let path = colString(stmt, 2)
            let cat = colString(stmt, 3) ?? "background"
            let mem = UInt64(max(0, sqlite3_column_int64(stmt, 5)))
            // In-place dictionary mutation avoids O(N^2) CoW array copies
            if grouped[key]?.points.append(mem) == nil {
                grouped[key] = Bucket(name: name, bundlePath: path, category: cat, points: [mem])
            }
        }

        var out: [MemoryGrowthDTO] = []
        for (key, bucket) in grouped {
            let pts = bucket.points
            guard pts.count >= 2, let first = pts.first, let last = pts.last, let peak = pts.max() else { continue }
            let delta = Int64(last) - Int64(first)
            let ratio: Double
            if delta <= 0 {
                ratio = 0.0
            } else {
                var nonDec = 0
                for i in 1..<pts.count where pts[i] >= pts[i - 1] {
                    nonDec += 1
                }
                ratio = Double(nonDec) / Double(pts.count - 1)
            }
            let stride = max(1, pts.count / 24)
            var sampled: [UInt64] = []
            var idx = 0
            while idx < pts.count {
                sampled.append(pts[idx])
                idx += stride
            }
            if let tail = pts.last, sampled.last != tail {
                sampled.append(tail)
            }

            out.append(
                MemoryGrowthDTO(
                    appKey: key,
                    name: bucket.name,
                    bundlePath: bucket.bundlePath,
                    category: bucket.category,
                    startBytes: first,
                    endBytes: last,
                    peakBytes: peak,
                    deltaBytes: delta,
                    growthRatio: ratio,
                    samplePoints: sampled
                )
            )
        }

        out.sort { $0.deltaBytes > $1.deltaBytes }
        if out.count > limit {
            out.removeSubrange(limit...)
        }
        return out
    }

    public func queryIncidents(since sinceTs: Int64, limit: Int = 40) -> [IncidentDTO] {
        guard let db = openReadOnly() else { return [] }
        defer { sqlite3_close(db) }

        let sql = """
        SELECT i.id, i.start_ts, i.end_ts, i.kind, i.severity, i.title, i.summary,
               i.peak_value, a.app_key, a.name, i.details_json
        FROM incidents i
        LEFT JOIN apps a ON a.app_id = i.primary_app_id
        WHERE i.end_ts >= ?1
        ORDER BY i.start_ts DESC
        LIMIT ?2
        """
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK, let stmt else { return [] }
        defer { sqlite3_finalize(stmt) }

        sqlite3_bind_int64(stmt, 1, sinceTs)
        sqlite3_bind_int64(stmt, 2, Int64(limit))

        var out: [IncidentDTO] = []
        while sqlite3_step(stmt) == SQLITE_ROW {
            out.append(
                IncidentDTO(
                    id: sqlite3_column_int64(stmt, 0),
                    startTs: sqlite3_column_int64(stmt, 1),
                    endTs: sqlite3_column_int64(stmt, 2),
                    kind: colString(stmt, 3) ?? "unknown",
                    severity: colString(stmt, 4) ?? "warning",
                    title: colString(stmt, 5) ?? "",
                    summary: colString(stmt, 6) ?? "",
                    peakValue: sqlite3_column_double(stmt, 7),
                    primaryAppKey: colString(stmt, 8),
                    primaryAppName: colString(stmt, 9),
                    detailsJson: colString(stmt, 10) ?? "{}"
                )
            )
        }
        return out
    }

    public func queryStats() -> DatabaseStatsDTO? {
        guard let db = openReadOnly() else { return nil }
        defer { sqlite3_close(db) }

        func scalarCount(_ sql: String) -> UInt64 {
            var stmt: OpaquePointer?
            guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK, let stmt else { return 0 }
            defer { sqlite3_finalize(stmt) }
            guard sqlite3_step(stmt) == SQLITE_ROW else { return 0 }
            return UInt64(max(0, sqlite3_column_int64(stmt, 0)))
        }

        func scalarOptionalInt64(_ sql: String) -> Int64? {
            var stmt: OpaquePointer?
            guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK, let stmt else { return nil }
            defer { sqlite3_finalize(stmt) }
            guard sqlite3_step(stmt) == SQLITE_ROW, sqlite3_column_type(stmt, 0) != SQLITE_NULL else { return nil }
            return sqlite3_column_int64(stmt, 0)
        }

        let fm = FileManager.default
        let mainSz = (try? fm.attributesOfItem(atPath: dbPath)[.size] as? NSNumber)?.uint64Value ?? 0
        let walSz = (try? fm.attributesOfItem(atPath: dbPath + "-wal")[.size] as? NSNumber)?.uint64Value ?? 0

        let oldest = [
            scalarOptionalInt64("SELECT MIN(ts) FROM system_hour"),
            scalarOptionalInt64("SELECT MIN(ts) FROM system_minute"),
            scalarOptionalInt64("SELECT MIN(ts) FROM system_hot")
        ].compactMap { $0 }.min()

        let newest = [
            scalarOptionalInt64("SELECT MAX(ts) FROM system_hot"),
            scalarOptionalInt64("SELECT MAX(ts) FROM system_minute"),
            scalarOptionalInt64("SELECT MAX(ts) FROM system_hour")
        ].compactMap { $0 }.max()

        return DatabaseStatsDTO(
            path: dbPath,
            sizeBytes: mainSz + walSz,
            hotRows: scalarCount("SELECT COUNT(*) FROM system_hot"),
            minuteRows: scalarCount("SELECT COUNT(*) FROM system_minute"),
            hourRows: scalarCount("SELECT COUNT(*) FROM system_hour"),
            incidentCount: scalarCount("SELECT COUNT(*) FROM incidents"),
            oldestTs: oldest,
            newestTs: newest
        )
    }

    public func queryWindowTotals(from fromTs: Int64, to toTs: Int64) -> WindowTotalsDTO {
        guard let db = openReadOnly() else { return .empty }
        defer { sqlite3_close(db) }

        func rowCount(_ table: String) -> Int64 {
            var cStmt: OpaquePointer?
            guard sqlite3_prepare_v2(db, "SELECT COUNT(*) FROM \(table) WHERE ts BETWEEN ?1 AND ?2", -1, &cStmt, nil) == SQLITE_OK,
                  let cStmt
            else { return 0 }
            defer { sqlite3_finalize(cStmt) }
            sqlite3_bind_int64(cStmt, 1, fromTs)
            sqlite3_bind_int64(cStmt, 2, toTs)
            return sqlite3_step(cStmt) == SQLITE_ROW ? sqlite3_column_int64(cStmt, 0) : 0
        }

        let span = max(1, toTs - fromTs)
        let hourCount = rowCount("system_hour")
        let minCount = rowCount("system_minute")

        if (span > 48 * 3600 && hourCount >= 1) || (minCount < 2 && hourCount >= 1) {
            let hasThermal = tableHasColumn(db: db, table: "system_hour", column: "cpu_temp_c")
            let thermalCols = hasThermal
                ? "MAX(cpu_temp_c), MAX(gpu_temp_c), MAX(fan_rpm_max)"
                : "NULL, NULL, NULL"
            let sql = """
            SELECT COALESCE(SUM(disk_read_bps * minutes * 60.0), 0),
                   COALESCE(SUM(disk_write_bps * minutes * 60.0), 0),
                   COALESCE(SUM(net_in_bps * minutes * 60.0), 0),
                   COALESCE(SUM(net_out_bps * minutes * 60.0), 0),
                   COALESCE(SUM(COALESCE(power_watts, 0) * minutes * 60.0 / 3600.0), 0),
                   \(thermalCols),
                   MAX(power_watts)
            FROM system_hour WHERE ts BETWEEN ?1 AND ?2
            """
            var stmt: OpaquePointer?
            guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK, let stmt else { return .empty }
            defer { sqlite3_finalize(stmt) }
            sqlite3_bind_int64(stmt, 1, fromTs)
            sqlite3_bind_int64(stmt, 2, toTs)
            guard sqlite3_step(stmt) == SQLITE_ROW else { return .empty }
            return WindowTotalsDTO(
                diskReadBytes: UInt64(max(0, sqlite3_column_double(stmt, 0))),
                diskWriteBytes: UInt64(max(0, sqlite3_column_double(stmt, 1))),
                netInBytes: UInt64(max(0, sqlite3_column_double(stmt, 2))),
                netOutBytes: UInt64(max(0, sqlite3_column_double(stmt, 3))),
                energyWh: max(0, sqlite3_column_double(stmt, 4)),
                peakCpuTempC: colOptionalDouble(stmt, 5),
                peakGpuTempC: colOptionalDouble(stmt, 6),
                peakFanRpm: colOptionalDouble(stmt, 7),
                peakPowerWatts: colOptionalDouble(stmt, 8)
            )
        }

        let useMin = minCount >= 2
        let table = useMin ? "system_minute" : "system_hot"
        let dt: Double = useMin ? 60.0 : 5.0
        let hasThermal = tableHasColumn(db: db, table: table, column: "cpu_temp_c")
        let thermalCols = hasThermal
            ? "MAX(cpu_temp_c), MAX(gpu_temp_c), MAX(fan_rpm_max)"
            : "NULL, NULL, NULL"

        let sql = """
        SELECT COALESCE(SUM(disk_read_bps) * ?3, 0),
               COALESCE(SUM(disk_write_bps) * ?3, 0),
               COALESCE(SUM(net_in_bps) * ?3, 0),
               COALESCE(SUM(net_out_bps) * ?3, 0),
               COALESCE(SUM(COALESCE(power_watts, 0)) * ?3 / 3600.0, 0),
               \(thermalCols),
               MAX(power_watts)
        FROM \(table) WHERE ts BETWEEN ?1 AND ?2
        """
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, sql, -1, &stmt, nil) == SQLITE_OK, let stmt else { return .empty }
        defer { sqlite3_finalize(stmt) }
        sqlite3_bind_int64(stmt, 1, fromTs)
        sqlite3_bind_int64(stmt, 2, toTs)
        sqlite3_bind_double(stmt, 3, dt)

        guard sqlite3_step(stmt) == SQLITE_ROW else { return .empty }
        return WindowTotalsDTO(
            diskReadBytes: UInt64(max(0, sqlite3_column_double(stmt, 0))),
            diskWriteBytes: UInt64(max(0, sqlite3_column_double(stmt, 1))),
            netInBytes: UInt64(max(0, sqlite3_column_double(stmt, 2))),
            netOutBytes: UInt64(max(0, sqlite3_column_double(stmt, 3))),
            energyWh: max(0, sqlite3_column_double(stmt, 4)),
            peakCpuTempC: colOptionalDouble(stmt, 5),
            peakGpuTempC: colOptionalDouble(stmt, 6),
            peakFanRpm: colOptionalDouble(stmt, 7),
            peakPowerWatts: colOptionalDouble(stmt, 8)
        )
    }

    private func tableHasColumn(db: OpaquePointer, table: String, column: String) -> Bool {
        var stmt: OpaquePointer?
        guard sqlite3_prepare_v2(db, "PRAGMA table_info(\(table))", -1, &stmt, nil) == SQLITE_OK, let stmt else {
            return false
        }
        defer { sqlite3_finalize(stmt) }
        while sqlite3_step(stmt) == SQLITE_ROW {
            if colString(stmt, 1) == column { return true }
        }
        return false
    }

    private func colString(_ stmt: OpaquePointer, _ idx: Int32) -> String? {
        guard sqlite3_column_type(stmt, idx) != SQLITE_NULL, let cstr = sqlite3_column_text(stmt, idx) else {
            return nil
        }
        return String(cString: cstr)
    }

    private func colOptionalDouble(_ stmt: OpaquePointer, _ idx: Int32) -> Double? {
        guard sqlite3_column_type(stmt, idx) != SQLITE_NULL else { return nil }
        return sqlite3_column_double(stmt, idx)
    }
}
