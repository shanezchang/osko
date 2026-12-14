import Foundation

/// Copy/export only the versioned projection, never the original process output. In
/// particular, a future CLI adding fields cannot silently widen either preview.
struct DiagnosticReport: Sendable {
    let text: String
    let json: String

    init(data: Data, request: DiagnosticRequest, language: AppLanguage) throws {
        let decoder = JSONDecoder()
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        let format = ReportText(language: language)
        do {
            let safeData: Data
            switch request {
            case .point(let ts):
                let point = try decoder.decode(PointBrief.self, from: data)
                guard point.schema == "osko.replay.v1", point.ts == ts,
                      point.resolution_secs >= 0, (point.resolution_secs == 0) == (point.sample_ts == nil),
                      point.sample_ts.map({ $0 <= ts }) ?? true else { throw DiagnosticFailure.incompatible }
                text = format.point(point)
                safeData = try encoder.encode(point)
            case .interval(let from, let to):
                let range = try decoder.decode(IntervalBrief.self, from: data)
                guard range.schema == "osko.diagnose.v1", range.from_ts == from, range.to_ts == to,
                      range.gaps.count <= 32, range.gaps.count <= range.gap_count,
                      range.gaps.allSatisfy({ from <= $0.from_ts && $0.from_ts < $0.to_ts && $0.to_ts <= to })
                else { throw DiagnosticFailure.incompatible }
                text = format.interval(range)
                safeData = try encoder.encode(range)
            case .doctor:
                let health = try decoder.decode(RecorderHealth.self, from: data)
                guard health.schema == "osko.doctor.v1" else { throw DiagnosticFailure.incompatible }
                if let version = health.daemon_version {
                    guard (1...48).contains(version.utf8.count),
                          version.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || ".+-".contains($0)) })
                    else { throw DiagnosticFailure.incompatible }
                }
                text = format.health(health)
                safeData = try encoder.encode(health)
            }
            json = String(decoding: safeData, as: UTF8.self)
        } catch {
            throw DiagnosticFailure.incompatible
        }
    }
}

// Swift normally omits nil properties on encode. Preserve explicit JSON nulls so a
// missing sensor never looks like a zero reading or an older, absent field.
@propertyWrapper
private struct Nullable<Value: Codable>: Codable {
    let wrappedValue: Value?
    init(from decoder: Decoder) throws { wrappedValue = try Optional<Value>(from: decoder) }
    func encode(to encoder: Encoder) throws { try wrappedValue.encode(to: encoder) }
}

private struct BriefApp: Codable {
    let name: String
    let cpu_avg: Double
    let mem_peak: UInt64

    // Match the Rust brief's display-name policy even for a mismatched installation.
    var isSafe: Bool {
        let scalars = name.unicodeScalars
        return scalars.count <= 96 && scalars.contains(where: { CharacterSet.letters.contains($0) })
            && scalars.allSatisfy { CharacterSet.alphanumerics.contains($0) || " ._+-()".unicodeScalars.contains($0) }
            && !name.split(whereSeparator: { !$0.isLetter }).contains { $0.lowercased() == "pid" }
            && !name.split(separator: " ").contains { $0.hasPrefix("-") && $0 != "-" }
    }
}

private struct BriefApps: Codable {
    let rows: [BriefApp]
    init(from decoder: Decoder) throws {
        let rows = try [BriefApp](from: decoder)
        self.rows = Array(rows.lazy.filter(\.isSafe).prefix(5))
    }
    func encode(to encoder: Encoder) throws { try rows.encode(to: encoder) }
}

private struct PointBrief: Codable {
    let schema: String
    let ts: Int64
    @Nullable var sample_ts: Int64?
    let resolution_secs: Int64
    let saved: Bool
    @Nullable var host_cpu_pct: Double?
    @Nullable var memory_bytes: UInt64?
    @Nullable var gpu_pct: Double?
    @Nullable var power_watts: Double?
    @Nullable var before_cpu: Double?
    @Nullable var after_cpu: Double?
    @Nullable var baseline_cpu: Double?
    @Nullable var apps_from_ts: Int64?
    @Nullable var apps_to_ts: Int64?
    let apps: BriefApps
}

private enum Tier: String, Codable { case hot, minute, hour }

private struct IntervalBrief: Codable {
    struct Gap: Codable { let from_ts, to_ts: Int64 }
    let schema: String
    let from_ts, to_ts: Int64
    let covered_secs, estimated_secs, unknown_secs, measured_secs: UInt64
    let tiers: [Tier]
    let gaps: [Gap]
    let gap_count, incident_count: Int
    @Nullable var host_cpu_avg_pct: Double?
    @Nullable var host_cpu_peak_pct: Double?
    @Nullable var host_cpu_peak_tier: Tier?
    @Nullable var memory_peak_bytes: UInt64?
    @Nullable var memory_peak_tier: Tier?
    @Nullable var power_peak_w: Double?
    @Nullable var power_peak_ts: Int64?
    @Nullable var power_peak_tier: Tier?
    @Nullable var energy_wh: Double?
    @Nullable var estimated_wh: Double?
    @Nullable var baseline_cpu_pct: Double?
    @Nullable var before_cpu_pct: Double?
    @Nullable var after_cpu_pct: Double?
    let apps: BriefApps
}

private struct RecorderHealth: Codable {
    enum Status: String, Codable { case ok, warning, error }
    enum Issue: String, Codable {
        case daemon_offline, probe_unavailable, version_mismatch, database_missing, database_unreadable
        case empty_history, clock_skew, stale_writes, write_failures, minute_rollup_stale
    }
    let schema: String
    let status: Status
    let checked_ts: Int64
    let daemon_online, db_readable: Bool
    @Nullable var daemon_version: String?
    @Nullable var last_write_ts: Int64?
    @Nullable var age_secs: Int64?
    @Nullable var minutes_24h: UInt32?
    @Nullable var last_minute_ts: Int64?
    @Nullable var sample_interval_secs: UInt64?
    @Nullable var total_samples: UInt64?
    @Nullable var write_failures: UInt64?
    let issues: [Issue]
}

private struct ReportText {
    let language: AppLanguage
    private func t(_ en: String, _ zh: String) -> String { LStatic(en, zh, language: language) }
    private func time(_ ts: Int64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(ts))
        return date.formatted(Date.ISO8601FormatStyle(timeZone: .autoupdatingCurrent)) + " (Unix \(ts))"
    }
    private func number(_ value: Double?, _ unit: String) -> String {
        guard let value else { return "—" }
        if value > 0 && value < 0.001 { return "<0.001 " + unit }
        return value.formatted(.number.precision(.fractionLength(0...3))) + " " + unit
    }
    private func tier(_ value: Tier?) -> String {
        switch value {
        case .hot: t("samples", "高频样本")
        case .minute: t("minute", "分钟桶")
        case .hour: t("hour", "小时桶")
        case nil: "—"
        }
    }
    private func comparison(_ before: Double?, _ after: Double?, _ baseline: Double?) -> String {
        t("Host CPU before / after / prior 7d baseline", "整机 CPU 前 / 后 / 此前 7 天基线")
            + ": \(MetricFormat.percent(before)) / \(MetricFormat.percent(after)) / \(MetricFormat.percent(baseline))"
    }
    private func apps(_ apps: BriefApps) -> [String] {
        var lines = [t("App CPU: 100% = one core. Concurrent activity is not proof of cause.",
                       "应用 CPU：单核 100%。同期活动不能证明因果关系。")]
        if apps.rows.isEmpty { lines.append(t("No apps to show.", "没有可列出的应用。")) }
        for app in apps.rows {
            lines.append("\(app.name) · \(t("Avg CPU", "平均 CPU")) \(MetricFormat.percent(app.cpu_avg)) · \(t("Peak memory", "内存峰值")) \(MetricFormat.memory(app.mem_peak))")
        }
        return lines
    }
    func point(_ p: PointBrief) -> String {
        let target = t("Osko · Target", "Osko · 目标时刻") + ": " + time(p.ts)
        guard let sample = p.sample_ts else {
            return target + "\n" + t("No recording covers this time.", "该时刻没有采样覆盖。")
        }
        let source = p.saved ? t("Saved capture", "已保存现场") : t("History", "历史记录")
        let label = p.resolution_secs >= 60 ? t("Bucket start", "聚合桶起点") : t("Sample", "样本")
        var lines = [target, "\(source) · \(t("Resolution", "粒度")) \(p.resolution_secs)s · \(label): \(time(sample))", "",
                     "\(t("Host CPU", "整机 CPU")) \(MetricFormat.percent(p.host_cpu_pct)) · GPU \(MetricFormat.percent(p.gpu_pct))",
                     "\(t("Memory", "内存")) \(MetricFormat.memory(p.memory_bytes)) · \(t("System power", "整机功耗")) \(number(p.power_watts, "W"))",
                     comparison(p.before_cpu, p.after_cpu, p.baseline_cpu), ""]
        if let from = p.apps_from_ts, let to = p.apps_to_ts {
            lines.append(t("App search (inclusive)", "应用查找范围（含两端）") + ": Unix [\(from), \(to)]")
        }
        return (lines + apps(p.apps)).joined(separator: "\n")
    }
    func interval(_ r: IntervalBrief) -> String {
        let tiers = r.tiers.isEmpty ? "—" : r.tiers.map { tier($0) }.joined(separator: ", ")
        var lines = [t("Osko · Interval (end excluded)", "Osko · 时段（不含结束时刻）"),
                     "\(time(r.from_ts)) – \(time(r.to_ts))", "",
                     "\(t("Resolution", "粒度")): \(tiers) · \(t("Incidents", "事件")): \(r.incident_count)",
                     t("Covered / estimated / unknown", "覆盖 / 估算 / 未知") + ": \(r.covered_secs)s / \(r.estimated_secs)s / \(r.unknown_secs)s",
                     "\(t("Confirmed gaps", "确认缺口")): \(r.gap_count)"]
        for gap in r.gaps.prefix(3) { lines.append("  Unix [\(gap.from_ts), \(gap.to_ts))") }
        if r.gap_count > 3 { lines.append(t("Only the first three gaps are shown.", "仅列出前三段缺口。")) }
        let memory = switch r.memory_peak_tier {
        case .hot: t("Peak memory", "内存峰值")
        case .minute, .hour: t("Highest mean memory per bucket", "内存桶均值的最高值")
        case nil: t("Memory", "内存")
        }
        let peakTime = r.power_peak_ts.map { " · " + time($0) } ?? ""
        lines += [
            "",
            t("Host CPU avg / peak", "整机 CPU 均值 / 峰值")
                + ": \(MetricFormat.percent(r.host_cpu_avg_pct)) / \(MetricFormat.percent(r.host_cpu_peak_pct)) (\(tier(r.host_cpu_peak_tier)))",
            comparison(r.before_cpu_pct, r.after_cpu_pct, r.baseline_cpu_pct),
            "\(memory): \(MetricFormat.memory(r.memory_peak_bytes)) (\(tier(r.memory_peak_tier)))",
            t("Peak system power", "整机功耗峰值") + ": \(number(r.power_peak_w, "W")) (\(tier(r.power_peak_tier)))" + peakTime,
            t("Energy / of which estimated / measured time", "能耗 / 其中估算 / 实测时长")
                + ": \(number(r.energy_wh, "Wh")) / \(number(r.estimated_wh, "Wh")) / \(r.measured_secs)s", ""
        ]
        return (lines + apps(r.apps)).joined(separator: "\n")
    }
    func health(_ h: RecorderHealth) -> String {
        let verdict = switch h.status {
        case .ok: t("OK", "正常")
        case .warning: t("Warning", "警告")
        case .error: t("Error", "错误")
        }
        let daemon = h.daemon_online ? t("Online", "在线") : t("Offline", "离线")
        let db = h.db_readable ? t("Readable", "可读") : t("Unreadable", "不可读")
        let lines = [t("Osko · Recorder check", "Osko · 采集自检") + ": " + verdict + " · " + time(h.checked_ts),
                     "oskod: \(daemon) · \(h.daemon_version ?? "—") · \(t("Database", "数据库")): \(db)",
                     t("Last write", "最近写入") + ": " + (h.last_write_ts.map(time) ?? "—"),
                     t("Age / write failures", "距今 / 写入失败次数") + ": \(h.age_secs.map { "\($0)s" } ?? "—") / \(h.write_failures.map(String.init) ?? "—")",
                     t("Minute buckets in 24h", "近 24 小时分钟桶数") + ": " + (h.minutes_24h.map(String.init) ?? "—"), ""]
        return (lines + h.issues.map(issue)).joined(separator: "\n")
    }
    private func issue(_ value: RecorderHealth.Issue) -> String {
        switch value {
        case .daemon_offline: t("Collector offline. Check the daemon in Settings.", "采集服务离线，请在设置中检查。")
        case .probe_unavailable: t("Could not verify the collector.", "无法确认采集服务状态。")
        case .version_mismatch: t("Collector and CLI versions differ.", "采集服务和 CLI 版本不匹配。")
        case .database_missing: t("No history database yet.", "尚无历史数据库。")
        case .database_unreadable: t("Check database read access.", "请检查数据库读取权限。")
        case .empty_history: t("No recorded samples yet.", "尚无采样记录。")
        case .clock_skew: t("Check the system clock.", "请检查系统时钟。")
        case .stale_writes: t("Recent samples are missing.", "最近没有样本写入。")
        case .write_failures: t("Writes failed. Check free space and permissions.", "写入失败，请检查磁盘空间及权限。")
        case .minute_rollup_stale: t("Minute summaries are behind.", "分钟归档存在延迟。")
        }
    }
}
