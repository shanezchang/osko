import Foundation

// MARK: - Navigation & Ranges

public enum WorkbenchSection: String, CaseIterable, Identifiable, Sendable {
    case overview
    case timeline
    case silicon
    case memory
    case storageNet
    case processes
    case energyDev
    case daemon

    public var id: String { rawValue }

    @MainActor
    public var title: String {
        switch self {
        case .overview: return L("Overview", "概览")
        case .timeline: return L("Timeline", "时间轴")
        case .silicon: return L("Silicon", "芯片")
        case .memory: return L("Memory", "内存")
        case .storageNet: return L("Storage & Net", "磁盘与网络")
        case .processes: return L("Processes", "进程")
        case .energyDev: return L("Power & Ports", "电源与端口")
        case .daemon: return L("Settings", "设置")
        }
    }

    public var icon: String {
        switch self {
        case .overview: return "gauge.with.dots.needle.33percent"
        case .timeline: return "waveform.path.ecg"
        case .silicon: return "cpu"
        case .memory: return "memorychip"
        case .storageNet: return "internaldrive"
        case .processes: return "square.stack.3d.up"
        case .energyDev: return "bolt.fill"
        case .daemon: return "gearshape"
        }
    }
}

public enum TimeRangePreset: String, CaseIterable, Identifiable, Sendable {
    case m15 = "15m"
    case h1 = "1h"
    case h6 = "6h"
    case h24 = "24h"
    case d7 = "7d"

    public var id: String { rawValue }

    @MainActor
    public var label: String {
        switch self {
        case .m15: return L("15m", "15 分钟")
        case .h1: return L("1h", "1 小时")
        case .h6: return L("6h", "6 小时")
        case .h24: return L("24h", "24 小时")
        case .d7: return L("7d", "7 天")
        }
    }

    public var seconds: Int64 {
        switch self {
        case .m15: return 15 * 60
        case .h1: return 3600
        case .h6: return 6 * 3600
        case .h24: return 24 * 3600
        case .d7: return 7 * 86_400
        }
    }
}

public enum MemoryWindowPreset: String, CaseIterable, Identifiable, Sendable {
    case m15 = "15m"
    case h1 = "1h"
    case h6 = "6h"
    case h24 = "24h"

    public var id: String { rawValue }
    @MainActor
    public var label: String {
        switch self {
        case .m15: return L("15m", "15 分钟")
        case .h1: return L("1h", "1 小时")
        case .h6: return L("6h", "6 小时")
        case .h24: return L("24h", "24 小时")
        }
    }

    public var seconds: Int64 {
        switch self {
        case .m15: return 15 * 60
        case .h1: return 3600
        case .h6: return 6 * 3600
        case .h24: return 24 * 3600
        }
    }
}

public enum ProcessSortKey: String, CaseIterable, Identifiable, Sendable {
    case cpu
    case memory
    case wakeups
    case disk

    public var id: String { rawValue }
    @MainActor
    public var label: String {
        switch self {
        case .cpu: return "CPU 30s"
        case .memory: return L("Memory", "内存")
        case .wakeups: return L("Wakeups/s", "唤醒/s")
        case .disk: return L("Disk I/O", "磁盘 I/O")
        }
    }
}

public enum ProcessCategoryFilter: String, CaseIterable, Identifiable, Sendable {
    case all
    case application
    case background
    case system

    public var id: String { rawValue }
    @MainActor
    public var label: String {
        switch self {
        case .all: return L("All", "全部")
        case .application: return L("Apps", "应用")
        case .background: return L("Background", "后台")
        case .system: return L("System", "系统")
        }
    }
}

public enum RangeSortKey: String, CaseIterable, Identifiable, Sendable {
    case cpuAvg
    case memPeak
    case wakeups
    case disk

    public var id: String { rawValue }
    @MainActor
    public var label: String {
        switch self {
        case .cpuAvg: return L("Avg CPU", "CPU 均值")
        case .memPeak: return L("Peak Mem", "内存峰值")
        case .wakeups: return L("Wakeups/s", "唤醒/s")
        case .disk: return L("Disk I/O", "磁盘总量")
        }
    }
}

// MARK: - Daemon & SQLite DTOs (1:1 schema match with Rust osko-core)

public struct HardwareProfileDTO: Codable, Sendable, Equatable {
    public let chipName: String
    public let modelId: String
    public let osVersion: String
    public let cpuCoresTotal: UInt32
    public let cpuCoresEfficiency: UInt32
    public let cpuCoresPerformance: UInt32
    public let gpuCores: UInt32
    public let memPhysicalBytes: UInt64
    public let bootTs: Int64
    public let diskModel: String
    public let diskSmartStatus: String
    public let adapterName: String?
    public let adapterWatts: UInt32?

    public var systemUptimeSecs: UInt64 {
        guard bootTs > 0 else { return 0 }
        return UInt64(max(0, Int64(Date().timeIntervalSince1970) - bootTs))
    }

    enum CodingKeys: String, CodingKey {
        case chipName = "chip_name"
        case modelId = "model_id"
        case osVersion = "os_version"
        case cpuCoresTotal = "cpu_cores_total"
        case cpuCoresEfficiency = "cpu_cores_efficiency"
        case cpuCoresPerformance = "cpu_cores_performance"
        case gpuCores = "gpu_cores"
        case memPhysicalBytes = "mem_physical_bytes"
        case bootTs = "boot_ts"
        case diskModel = "disk_model"
        case diskSmartStatus = "disk_smart_status"
        case adapterName = "adapter_name"
        case adapterWatts = "adapter_watts"
    }
}

public struct FanInfoDTO: Codable, Sendable, Identifiable, Equatable {
    public let index: UInt32
    public let name: String
    public let rpm: Double
    public let minRpm: Double
    public let maxRpm: Double

    public var id: UInt32 { index }
    public var ratio: Double {
        guard maxRpm > 0 else { return 0 }
        return max(0, min(1, rpm / maxRpm))
    }

    @MainActor
    public var localizedName: String {
        switch name {
        case "Left Fan", "左风扇": return L("Left Fan", "左风扇")
        case "Right Fan", "右风扇": return L("Right Fan", "右风扇")
        case "System Fan", "系统风扇": return L("System Fan", "系统风扇")
        default:
            if name.hasPrefix("Fan ") || name.hasPrefix("风扇") {
                return L("Fan \(index + 1)", "风扇 \(index + 1)")
            }
            return name
        }
    }

    enum CodingKeys: String, CodingKey {
        case index, name, rpm
        case minRpm = "min_rpm"
        case maxRpm = "max_rpm"
    }
}

public struct CoreLoadDTO: Codable, Sendable, Identifiable, Equatable {
    public let index: UInt32
    public let isEfficiency: Bool
    public let user: Double
    public let system: Double
    public let total: Double

    public var id: UInt32 { index }

    enum CodingKeys: String, CodingKey {
        case index
        case isEfficiency = "is_efficiency"
        case user, system, total
    }
}

public struct HostTelemetryDTO: Codable, Sendable, Equatable {
    public let ts: Int64
    public let cpuTotal: Double
    public let cpuUser: Double
    public let cpuSystem: Double
    public let coresTotal: UInt32
    public let coresEfficiency: UInt32
    public let coresPerformance: UInt32
    public let perCore: [CoreLoadDTO]

    public let memUsed: UInt64
    public let memApp: UInt64
    public let memWired: UInt64
    public let memCompressed: UInt64
    public let memCached: UInt64
    public let memPhysical: UInt64
    public let swapUsed: UInt64
    public let swapTotal: UInt64
    public let memPressure: Int32

    public let gpuPct: Double?
    public let gpuRendererPct: Double?
    public let gpuTilerPct: Double?
    public let gpuMem: UInt64?
    public let gpuAllocMem: UInt64?
    public let diskReadBps: Double
    public let diskWriteBps: Double
    public let diskReadTotalBytes: UInt64
    public let diskWriteTotalBytes: UInt64
    public let diskTotalBytes: UInt64
    public let diskUsedBytes: UInt64
    public let diskAvailBytes: UInt64
    public let netInBps: Double
    public let netOutBps: Double
    public let netInTotalBytes: UInt64
    public let netOutTotalBytes: UInt64
    public let netInterface: String?
    public let netType: String?
    public let netIpv4: String?
    public let netVpnActive: Bool

    public let powerWatts: Double?
    public let dcInWatts: Double?
    public let batteryPct: Double?
    public let charging: Bool?
    public let externalPower: Bool?
    public let batteryTempC: Double?
    public let batteryHealthPct: Double?
    public let batteryCycles: UInt32?
    public let batteryDesignCycles: UInt32?

    public let cpuTempC: Double?
    public let cpuTempPeakC: Double?
    public let gpuTempC: Double?
    public let ssdTempC: Double?
    public let fans: [FanInfoDTO]

    public let thermalLevel: Int32
    public let load1m: Double
    public let load5m: Double
    public let load15m: Double

    public var memUsedRatio: Double {
        guard memPhysical > 0 else { return 0 }
        return min(1.0, Double(memUsed) / Double(memPhysical))
    }

    public var diskUsedRatio: Double {
        guard diskTotalBytes > 0 else { return 0 }
        return min(1.0, Double(diskUsedBytes) / Double(diskTotalBytes))
    }

    public var efficiencyClusterAvg: Double {
        let es = perCore.filter(\.isEfficiency)
        guard !es.isEmpty else { return 0 }
        return es.map(\.total).reduce(0, +) / Double(es.count)
    }

    public var performanceClusterAvg: Double {
        let ps = perCore.filter { !$0.isEfficiency }
        guard !ps.isEmpty else { return 0 }
        return ps.map(\.total).reduce(0, +) / Double(ps.count)
    }

    @MainActor
    public var thermalLabel: String {
        switch thermalLevel {
        case 0: return L("Nominal", "正常")
        case 1: return L("Fair", "偏温")
        case 2: return L("Serious", "较热")
        default: return L("Throttling", "过热降频")
        }
    }

    @MainActor
    public var pressureLabel: String {
        switch memPressure {
        case 4...: return L("Critical", "严重")
        case 2...: return L("Elevated", "偏高")
        default: return L("Normal", "平稳")
        }
    }

    @MainActor
    public var localizedNetType: String {
        switch netType {
        case "Ethernet", "以太网": return L("Ethernet", "以太网")
        case let t? where !t.isEmpty: return t
        default: return L("Network", "网络")
        }
    }

    enum CodingKeys: String, CodingKey {
        case ts
        case cpuTotal = "cpu_total"
        case cpuUser = "cpu_user"
        case cpuSystem = "cpu_system"
        case coresTotal = "cores_total"
        case coresEfficiency = "cores_efficiency"
        case coresPerformance = "cores_performance"
        case perCore = "per_core"
        case memUsed = "mem_used"
        case memApp = "mem_app"
        case memWired = "mem_wired"
        case memCompressed = "mem_compressed"
        case memCached = "mem_cached"
        case memPhysical = "mem_physical"
        case swapUsed = "swap_used"
        case swapTotal = "swap_total"
        case memPressure = "mem_pressure"
        case gpuPct = "gpu_pct"
        case gpuRendererPct = "gpu_renderer_pct"
        case gpuTilerPct = "gpu_tiler_pct"
        case gpuMem = "gpu_mem"
        case gpuAllocMem = "gpu_alloc_mem"
        case diskReadBps = "disk_read_bps"
        case diskWriteBps = "disk_write_bps"
        case diskReadTotalBytes = "disk_read_total_bytes"
        case diskWriteTotalBytes = "disk_write_total_bytes"
        case diskTotalBytes = "disk_total_bytes"
        case diskUsedBytes = "disk_used_bytes"
        case diskAvailBytes = "disk_avail_bytes"
        case netInBps = "net_in_bps"
        case netOutBps = "net_out_bps"
        case netInTotalBytes = "net_in_total_bytes"
        case netOutTotalBytes = "net_out_total_bytes"
        case netInterface = "net_interface"
        case netType = "net_type"
        case netIpv4 = "net_ipv4"
        case netVpnActive = "net_vpn_active"
        case powerWatts = "power_watts"
        case dcInWatts = "dc_in_watts"
        case batteryPct = "battery_pct"
        case charging
        case externalPower = "external_power"
        case batteryTempC = "battery_temp_c"
        case batteryHealthPct = "battery_health_pct"
        case batteryCycles = "battery_cycles"
        case batteryDesignCycles = "battery_design_cycles"
        case cpuTempC = "cpu_temp_c"
        case cpuTempPeakC = "cpu_temp_peak_c"
        case gpuTempC = "gpu_temp_c"
        case ssdTempC = "ssd_temp_c"
        case fans
        case thermalLevel = "thermal_level"
        case load1m = "load_1m"
        case load5m = "load_5m"
        case load15m = "load_15m"
    }
}

public struct ProcessItemDTO: Codable, Sendable, Identifiable, Equatable {
    public let pid: Int32
    public let ppid: Int32
    public let uid: UInt32
    public let startedUs: UInt64
    public let name: String
    public let path: String?
    public let cwd: String?
    public let cpuPct: Double?
    public let memBytes: UInt64?
    public let memIsRss: Bool
    public let wakeupsPerSec: Double?
    public let diskReadBps: Double?
    public let diskWriteBps: Double?
    public let source: String
    public let attribution: String
    public let listeningPorts: [UInt16]

    public var id: String { "\(pid)-\(startedUs)" }

    public var startDate: Date? {
        guard startedUs > 0 else { return nil }
        return Date(timeIntervalSince1970: Double(startedUs) / 1_000_000.0)
    }

    @MainActor
    public var sourceLabel: String {
        switch source {
        case "native": return L("Native", "原生")
        case "system_ps": return L("ps fallback", "ps 补充")
        default: return L("Restricted", "受限")
        }
    }

    enum CodingKeys: String, CodingKey {
        case pid, ppid, uid
        case startedUs = "started_us"
        case name, path, cwd
        case cpuPct = "cpu_pct"
        case memBytes = "mem_bytes"
        case memIsRss = "mem_is_rss"
        case wakeupsPerSec = "wakeups_per_sec"
        case diskReadBps = "disk_read_bps"
        case diskWriteBps = "disk_write_bps"
        case source, attribution
        case listeningPorts = "listening_ports"
    }
}

public struct AppGroupDTO: Codable, Sendable, Identifiable, Equatable {
    public let key: String
    public let name: String
    public let bundleId: String?
    public let bundlePath: String?
    public let category: String
    public let cpuInstant: Double
    public let cpu30s: Double
    public let memBytes: UInt64
    public let footprintBytes: UInt64?
    public let residentBytes: UInt64?
    public let hasRss: Bool
    public let hasPsFallback: Bool
    public let wakeupsPerSec: Double
    public let diskReadBps: Double
    public let diskWriteBps: Double
    public let processCount: UInt32
    public let primaryAttribution: String
    public let canTerminate: Bool
    public let listeningPorts: [UInt16]
    public let processes: [ProcessItemDTO]

    public var id: String { key }
    public var diskTotalBps: Double { diskReadBps + diskWriteBps }

    @MainActor
    public var categoryLabel: String {
        switch category {
        case "application": return L("App", "应用")
        case "system": return L("System", "系统")
        default: return L("Background", "后台")
        }
    }

    @MainActor
    public var attributionLabel: String {
        switch primaryAttribution {
        case "bundle": return L("App Bundle", "应用 Bundle 路径")
        case "parent_chain": return L("Parent Chain", "父进程链归属")
        default: return L("Standalone", "独立进程")
        }
    }

    enum CodingKeys: String, CodingKey {
        case key, name
        case bundleId = "bundle_id"
        case bundlePath = "bundle_path"
        case category
        case cpuInstant = "cpu_instant"
        case cpu30s = "cpu_30s"
        case memBytes = "mem_bytes"
        case footprintBytes = "footprint_bytes"
        case residentBytes = "resident_bytes"
        case hasRss = "has_rss"
        case hasPsFallback = "has_ps_fallback"
        case wakeupsPerSec = "wakeups_per_sec"
        case diskReadBps = "disk_read_bps"
        case diskWriteBps = "disk_write_bps"
        case processCount = "process_count"
        case primaryAttribution = "primary_attribution"
        case canTerminate = "can_terminate"
        case listeningPorts = "listening_ports"
        case processes
    }
}

public struct DevServiceDTO: Codable, Sendable, Identifiable, Equatable {
    public let pid: Int32
    public let name: String
    public let runtime: String
    public let parentApp: String?
    public let groupKey: String
    public let cwd: String?
    public let ports: [UInt16]
    public let cpuPct: Double
    public let memBytes: UInt64
    public let wakeupsPerSec: Double
    public let startedUs: UInt64
    public let path: String?

    public var id: String { "\(pid)-\(startedUs)" }

    public var startDate: Date? {
        guard startedUs > 0 else { return nil }
        return Date(timeIntervalSince1970: Double(startedUs) / 1_000_000.0)
    }

    public var shortCwd: String {
        guard let cwd, !cwd.isEmpty else { return "—" }
        let home = NSHomeDirectory()
        if cwd.hasPrefix(home) {
            return "~" + cwd.dropFirst(home.count)
        }
        return cwd
    }

    enum CodingKeys: String, CodingKey {
        case pid, name, runtime
        case parentApp = "parent_app"
        case groupKey = "group_key"
        case cwd, ports
        case cpuPct = "cpu_pct"
        case memBytes = "mem_bytes"
        case wakeupsPerSec = "wakeups_per_sec"
        case startedUs = "started_us"
        case path
    }
}

public struct CoverageInfoDTO: Codable, Sendable, Equatable {
    public let totalProcesses: UInt32
    public let nativeCount: UInt32
    public let psFallbackCount: UInt32
    public let unavailableCount: UInt32
    public let sampleMs: Double

    enum CodingKeys: String, CodingKey {
        case totalProcesses = "total_processes"
        case nativeCount = "native_count"
        case psFallbackCount = "ps_fallback_count"
        case unavailableCount = "unavailable_count"
        case sampleMs = "sample_ms"
    }
}

public struct DaemonHealthDTO: Codable, Sendable, Equatable {
    public let pid: Int32
    public let version: String
    public let startedTs: Int64
    public let uptimeSecs: UInt64
    public let selfCpuPct: Double
    public let selfMemBytes: UInt64
    public let sampleIntervalSecs: UInt64
    public let totalSamples: UInt64
    public let dbPath: String
    public let dbSizeBytes: UInt64
    public let hotRows: UInt64
    public let minuteRows: UInt64
    public let hourRows: UInt64
    public let incidentCount: UInt64

    enum CodingKeys: String, CodingKey {
        case pid, version
        case startedTs = "started_ts"
        case uptimeSecs = "uptime_secs"
        case selfCpuPct = "self_cpu_pct"
        case selfMemBytes = "self_mem_bytes"
        case sampleIntervalSecs = "sample_interval_secs"
        case totalSamples = "total_samples"
        case dbPath = "db_path"
        case dbSizeBytes = "db_size_bytes"
        case hotRows = "hot_rows"
        case minuteRows = "minute_rows"
        case hourRows = "hour_rows"
        case incidentCount = "incident_count"
    }
}

public struct IncidentDTO: Codable, Sendable, Identifiable, Equatable {
    public let id: Int64
    public let startTs: Int64
    public let endTs: Int64
    public let kind: String
    public let severity: String
    public let title: String
    public let summary: String
    public let peakValue: Double
    public let primaryAppKey: String?
    public let primaryAppName: String?
    public let detailsJson: String

    public var isCritical: Bool { severity == "critical" }

    @MainActor
    public var kindLabel: String {
        switch kind {
        case "cpu_spike": return L("CPU Spike", "CPU 高负载")
        case "memory_pressure": return L("Memory Pressure", "内存压力")
        case "swap_surge": return L("Swap Surge", "Swap 增长")
        case "disk_storm": return L("Heavy Disk I/O", "磁盘高负载")
        case "thermal_throttle": return L("Thermal Throttling", "温控降频")
        case "wakeup_storm": return L("High Wakeups", "高频唤醒")
        default: return L("System Anomaly", "系统异常")
        }
    }

    private static func safeRoundedInt(_ value: Double) -> Int {
        guard value.isFinite else { return 0 }
        let clamped = max(Double(Int.min / 2), min(Double(Int.max / 2), value.rounded()))
        return Int(clamped)
    }

    @MainActor
    public var localizedTitle: String {
        switch kind {
        case "cpu_spike":
            let v = Self.safeRoundedInt(peakValue)
            return L("CPU Spike \(v)%", "CPU 高负载 \(v)%")
        case "memory_pressure":
            let v = Self.safeRoundedInt(peakValue)
            return L("Memory Pressure (\(v)% used)", "内存压力偏高（已用 \(v)%）")
        case "swap_surge":
            let v = String(format: "%.1f", peakValue.isFinite ? peakValue : 0)
            return L("Swap Grew to \(v) GiB", "Swap 增长至 \(v) GiB")
        case "disk_storm":
            let v = Self.safeRoundedInt(peakValue)
            return L("Heavy Disk I/O \(v) MB/s", "磁盘高负载 \(v) MB/s")
        case "thermal_throttle":
            return L("Thermal Throttling", "系统触发温控降频")
        case "wakeup_storm":
            let v = Self.safeRoundedInt(peakValue)
            return L("High Wakeups \(v)/s", "高频唤醒 \(v)/s")
        default:
            return title
        }
    }

    @MainActor
    public var localizedSummary: String {
        let dur = max(5, endTs - startTs)
        let details = parsedDetails
        switch kind {
        case "cpu_spike":
            let sep = L(", ", "、")
            let topList = parsePairs(details?["top"]).prefix(2).map { "\($0.0) \(Self.safeRoundedInt($0.1))%" }.joined(separator: sep)
            let desc = topList.isEmpty ? (primaryAppName ?? L("System", "系统负载")) : topList
            return L("Sustained \(dur)s · \(desc)", "持续 \(dur)s · \(desc)")
        case "memory_pressure":
            let sep = L(", ", "、")
            let topList = parsePairs(details?["top_gb"]).prefix(2).map { String(format: "%@ %.1fG", $0.0, $0.1.isFinite ? $0.1 : 0) }.joined(separator: sep)
            let desc = topList.isEmpty ? (primaryAppName ?? "—") : topList
            return L("Top consumers: \(desc)", "主要占用：\(desc)")
        case "swap_surge":
            let deltaMb = (details?["delta_mb"] as? NSNumber)?.doubleValue
            let app = primaryAppName ?? L("Unknown", "未知")
            if let deltaMb, deltaMb.isFinite, deltaMb > 0 {
                let elapsedSecs = (details?["elapsed_secs"] as? NSNumber)?.int64Value
                let winEn: String
                let winZh: String
                if let s = elapsedSecs, s > 0 {
                    if s >= 60 {
                        let mins = (s + 30) / 60
                        winEn = "\(mins)m"
                        winZh = "\(mins) 分钟"
                    } else {
                        winEn = "\(s)s"
                        winZh = "\(s) 秒"
                    }
                } else {
                    winEn = "5m"
                    winZh = "5 分钟"
                }
                return L(
                    String(format: "+%.0f MiB in %@ · Top app: %@", deltaMb, winEn, app),
                    String(format: "%@内新增 %.0f MiB · 最大内存应用：%@", winZh, deltaMb, app)
                )
            }
            return L("Top app: \(app)", "最大内存应用：\(app)")
        case "disk_storm":
            let app = primaryAppName ?? L("System I/O", "系统 I/O")
            return L("Sustained \(dur)s · Primary: \(app)", "持续 \(dur)s · 主要进程：\(app)")
        case "thermal_throttle":
            let app = primaryAppName ?? L("Heavy load", "高负载任务")
            return L("Sustained \(dur)s · Primary: \(app)", "持续 \(dur)s · 期间主要负载：\(app)")
        case "wakeup_storm":
            let app = primaryAppName ?? L("Unknown app", "未知应用")
            return L("\(app) frequently waking CPU", "\(app) 频繁唤醒 CPU 影响休眠与续航")
        default:
            return summary
        }
    }

    private var parsedDetails: [String: Any]? {
        guard let data = detailsJson.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return nil }
        return obj
    }

    private func parsePairs(_ raw: Any?) -> [(String, Double)] {
        guard let arr = raw as? [[Any]] else { return [] }
        return arr.compactMap { pair in
            guard pair.count >= 2, let name = pair[0] as? String else { return nil }
            let val = (pair[1] as? Double) ?? (pair[1] as? NSNumber)?.doubleValue ?? 0
            return (name, val)
        }
    }

    public var kindIcon: String {
        switch kind {
        case "cpu_spike": return "flame.fill"
        case "memory_pressure", "swap_surge": return "memorychip.fill"
        case "disk_storm": return "internaldrive.fill"
        case "thermal_throttle": return "thermometer.high"
        case "wakeup_storm": return "bolt.badge.clock.fill"
        default: return "exclamationmark.triangle.fill"
        }
    }

    enum CodingKeys: String, CodingKey {
        case id
        case startTs = "start_ts"
        case endTs = "end_ts"
        case kind, severity, title, summary
        case peakValue = "peak_value"
        case primaryAppKey = "primary_app_key"
        case primaryAppName = "primary_app_name"
        case detailsJson = "details_json"
    }
}

public struct LiveSnapshotDTO: Codable, Sendable, Equatable {
    public let hardware: HardwareProfileDTO
    public let host: HostTelemetryDTO
    public let coverage: CoverageInfoDTO
    public let daemon: DaemonHealthDTO
    public let groups: [AppGroupDTO]
    public let devServices: [DevServiceDTO]
    public let recentIncidents: [IncidentDTO]

    enum CodingKeys: String, CodingKey {
        case hardware, host, coverage, daemon, groups
        case devServices = "dev_services"
        case recentIncidents = "recent_incidents"
    }
}

public struct TimelinePointDTO: Sendable, Identifiable, Equatable {
    public let ts: Int64
    public let cpuTotal: Double
    public let cpuUser: Double
    public let cpuSystem: Double
    public let memUsed: UInt64
    public let memApp: UInt64
    public let memWired: UInt64
    public let memCompressed: UInt64
    public let memPhysical: UInt64
    public let swapUsed: UInt64
    public let memPressure: Int32
    public let gpuPct: Double?
    public let diskReadBps: Double
    public let diskWriteBps: Double
    public let netInBps: Double
    public let netOutBps: Double
    public let powerWatts: Double?
    public let batteryPct: Double?
    public let cpuTempC: Double?
    public let gpuTempC: Double?
    public let fanRpmMax: Double?
    public let thermalLevel: Int32

    public var id: Int64 { ts }
}

public struct WindowTotalsDTO: Sendable, Equatable {
    public let diskReadBytes: UInt64
    public let diskWriteBytes: UInt64
    public let netInBytes: UInt64
    public let netOutBytes: UInt64
    public let energyWh: Double
    public let peakCpuTempC: Double?
    public let peakGpuTempC: Double?
    public let peakFanRpm: Double?
    public let peakPowerWatts: Double?

    public static let empty = WindowTotalsDTO(
        diskReadBytes: 0, diskWriteBytes: 0, netInBytes: 0, netOutBytes: 0,
        energyWh: 0, peakCpuTempC: nil, peakGpuTempC: nil, peakFanRpm: nil, peakPowerWatts: nil
    )
}

public struct RangeAppSummaryDTO: Sendable, Identifiable, Equatable {
    public let appKey: String
    public let name: String
    public let bundlePath: String?
    public let category: String
    public let cpuAvg: Double
    public let cpuPeak: Double
    public let memAvg: UInt64
    public let memPeak: UInt64
    public let wakeupsAvg: Double
    public let diskBytes: UInt64
    public let sampleCount: UInt32

    public var id: String { appKey }
}

public struct MemoryGrowthDTO: Sendable, Identifiable, Equatable {
    public let appKey: String
    public let name: String
    public let bundlePath: String?
    public let category: String
    public let startBytes: UInt64
    public let endBytes: UInt64
    public let peakBytes: UInt64
    public let deltaBytes: Int64
    public let growthRatio: Double
    public let samplePoints: [UInt64]

    public var id: String { appKey }

    public var isSuspectLeak: Bool {
        deltaBytes >= 100 * 1_048_576 && growthRatio >= 0.65
    }
}

public struct DatabaseStatsDTO: Sendable, Equatable {
    public let path: String
    public let sizeBytes: UInt64
    public let hotRows: UInt64
    public let minuteRows: UInt64
    public let hourRows: UInt64
    public let incidentCount: UInt64
    public let oldestTs: Int64?
    public let newestTs: Int64?
}

public enum OskoPaths {
    static var installationDirectory: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/Osko", isDirectory: true)
    }

    public static var dataDirectory: URL {
        if let custom = ProcessInfo.processInfo.environment["OSKO_DATA_DIR"], !custom.isEmpty {
            return URL(fileURLWithPath: custom, isDirectory: true)
        }
        return installationDirectory
    }

    public static var dbURL: URL {
        dataDirectory.appendingPathComponent("telemetry.sqlite")
    }

    public static var socketURL: URL {
        dataDirectory.appendingPathComponent("oskod.sock")
    }

    public static var binDirectory: URL {
        dataDirectory.appendingPathComponent("bin", isDirectory: true)
    }

    public static var launchAgentPlistURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/LaunchAgents/local.osko.daemon.plist")
    }
}
