import AppKit
import Foundation
import Observation

@MainActor
@Observable
public final class RowHoverState {
    public var hoveredKey: String?
    public init() {}
}

@MainActor
@Observable
public final class ChartHoverState {
    public var hoveredIndex: Int?
    public var dragStartFraction: Double?
    public var dragCurrentFraction: Double?
    public init() {}
}

@MainActor
@Observable
public final class WorkbenchStore {
    // Navigation
    public var selectedSection: WorkbenchSection = .overview

    // Connection & Live Daemon Data
    public var daemonConnected: Bool = false
    public var daemonLaunching: Bool = false
    public var liveSnapshot: LiveSnapshotDTO?
    public var lastError: String?

    // Historical SQLite Data
    public var overviewTimeline15m: [TimelinePointDTO] = []
    public var overviewGrowth1h: [MemoryGrowthDTO] = []
    public var recentIncidents24h: [IncidentDTO] = []
    public var windowTotals24h: WindowTotalsDTO = .empty
    public var dbStats: DatabaseStatsDTO?

    // Storage & Network / Silicon History
    public var ioWindow: MemoryWindowPreset = .h1
    public var ioTimeline: [TimelinePointDTO] = []
    public var ioWindowTotals: WindowTotalsDTO = .empty

    // Timeline Section State
    public var timelineRange: TimeRangePreset = .h1
    public var timelinePoints: [TimelinePointDTO] = []
    public var timelineIncidents: [IncidentDTO] = []
    public var brushedRange: ClosedRange<Int64>?
    public var rangeTopApps: [RangeAppSummaryDTO] = []
    public var rangeSort: RangeSortKey = .cpuAvg

    // Memory Section State
    public var memoryWindow: MemoryWindowPreset = .h1
    public var memoryTimeline: [TimelinePointDTO] = []
    public var memoryGrowth: [MemoryGrowthDTO] = []

    // Processes Section State
    public var searchText: String = ""
    public var categoryFilter: ProcessCategoryFilter = .all
    public var processSort: ProcessSortKey = .cpu
    public var showAllProcesses: Bool = false
    public var selectedGroupKey: String?
    public var inspectedCmdlines: [Int32: String] = [:]

    // Energy & Dev Section State
    public var devRuntimeFilter: String = "all"

    // Action Toast Feedback
    public var actionBanner: (message: String, isError: Bool)?

    // Isolated Hover States (never cause table re-sorting)
    public let rowHover = RowHoverState()
    public let chartHover = ChartHoverState()

    private let client: DaemonClient
    private let sqlite: TelemetrySQLiteReader
    private var loopTask: Task<Void, Never>?
    private var historyTickCounter: Int = 0
    private var bannerClearTask: Task<Void, Never>?
    private var cmdlineTask: Task<Void, Never>?
    private var cmdlineCache: [Int32: String] = [:]
    private let previewMode: Bool
    @ObservationIgnored private var isMainWindowVisible: Bool = false
    @ObservationIgnored public var onLiveUpdate: (@MainActor () -> Void)?

    public init(
        client: DaemonClient = DaemonClient(),
        sqlite: TelemetrySQLiteReader = TelemetrySQLiteReader(),
        previewMode: Bool = false
    ) {
        self.client = client
        self.sqlite = sqlite
        self.previewMode = previewMode
    }

    public func setMainWindowVisible(_ visible: Bool) {
        isMainWindowVisible = visible
        guard !previewMode else { return }
        start()
        if visible {
            Task {
                await self.refreshLive()
                await self.refreshHistorical(force: true)
            }
        }
    }

    public func start() {
        guard !previewMode, loopTask == nil else { return }
        loopTask = Task { [weak self] in
            guard let self else { return }
            await self.refreshLive()
            if self.isMainWindowVisible {
                await self.refreshHistorical(force: true)
            }
            while !Task.isCancelled {
                let isActive = self.isMainWindowVisible && (NSApp?.isActive ?? true)
                let delaySecs: Double = isActive ? 2.0 : 3.5
                try? await Task.sleep(for: .seconds(delaySecs))
                if Task.isCancelled { break }
                await self.refreshLive()
                if self.isMainWindowVisible {
                    self.historyTickCounter += 1
                    if self.historyTickCounter % 3 == 0 {
                        await self.refreshHistorical(force: false)
                    }
                }
            }
        }
    }

    public func stop() {
        loopTask?.cancel()
        loopTask = nil
    }

    // MARK: - Data Fetching

    public func refreshLive() async {
        do {
            let snap = try await client.fetchLive()
            self.liveSnapshot = snap
            if !snap.recentIncidents.isEmpty || !isMainWindowVisible {
                self.recentIncidents24h = snap.recentIncidents
            }
            self.daemonConnected = true
            self.lastError = nil
            self.onLiveUpdate?()
            if isMainWindowVisible,
               let sel = selectedGroupKey,
               let group = snap.groups.first(where: { $0.key == sel })
            {
                scheduleCmdlineFetch(for: group)
            }
        } catch {
            self.daemonConnected = false
            self.lastError = L("Background collector daemon is not running", "未检测到运行中的后台采集服务")
            self.onLiveUpdate?()
        }
    }

    public func refreshHistorical(force: Bool) async {
        let nowTs = Int64(Date().timeIntervalSince1970)
        let reader = self.sqlite
        let section = self.selectedSection
        let tRange = self.timelineRange
        let brush = self.brushedRange
        let mWindow = self.memoryWindow
        let ioWin = self.ioWindow

        // Always keep Overview + Incidents + 24h Totals + DB stats fresh
        async let statsTask = reader.queryStats()
        async let incidents24Task = reader.queryIncidents(since: nowTs - 86_400, limit: 30)
        async let overview15Task = reader.queryTimeline(from: nowTs - 15 * 60, to: nowTs, maxPoints: 120)
        async let overviewGrowthTask = reader.queryMemoryGrowth(from: nowTs - 3600, to: nowTs, limit: 8)
        async let totals24Task = reader.queryWindowTotals(from: nowTs - 86_400, to: nowTs)

        let (stats, inc24, ov15, ovGrowth, tot24) = await (statsTask, incidents24Task, overview15Task, overviewGrowthTask, totals24Task)
        self.dbStats = stats
        self.recentIncidents24h = inc24
        self.overviewTimeline15m = ov15
        self.overviewGrowth1h = ovGrowth
        self.windowTotals24h = tot24

        if force || section == .silicon || section == .storageNet || section == .energyDev {
            let fromTs = nowTs - ioWin.seconds
            async let ioPtsTask = reader.queryTimeline(from: fromTs, to: nowTs, maxPoints: 140)
            async let ioTotTask = reader.queryWindowTotals(from: fromTs, to: nowTs)
            let (pts, tot) = await (ioPtsTask, ioTotTask)
            self.ioTimeline = pts
            self.ioWindowTotals = tot
        }

        if force || section == .timeline {
            let fromTs = nowTs - tRange.seconds
            let attrFrom = brush?.lowerBound ?? fromTs
            let attrTo = brush?.upperBound ?? nowTs
            async let ptsTask = reader.queryTimeline(from: fromTs, to: nowTs, maxPoints: 180)
            async let incTask = reader.queryIncidents(since: fromTs, limit: 40)
            async let appsTask = reader.queryRangeTopApps(from: attrFrom, to: attrTo, limit: 25)
            let (pts, incs, apps) = await (ptsTask, incTask, appsTask)
            self.timelinePoints = pts
            self.timelineIncidents = incs
            self.rangeTopApps = apps
        }

        if force || section == .memory {
            let fromTs = nowTs - mWindow.seconds
            async let mPtsTask = reader.queryTimeline(from: fromTs, to: nowTs, maxPoints: 160)
            async let mGrowthTask = reader.queryMemoryGrowth(from: fromTs, to: nowTs, limit: 25)
            let (mPts, mGrowth) = await (mPtsTask, mGrowthTask)
            self.memoryTimeline = mPts
            self.memoryGrowth = mGrowth
        }
    }

    // MARK: - User Interactions

    public func selectSection(_ section: WorkbenchSection) {
        selectedSection = section
        if !previewMode {
            Task { await refreshHistorical(force: true) }
        }
    }

    public func selectTimelineRange(_ range: TimeRangePreset) {
        timelineRange = range
        brushedRange = nil
        if !previewMode {
            Task { await refreshHistorical(force: true) }
        }
    }

    public func setBrushedRange(_ range: ClosedRange<Int64>?) {
        brushedRange = range
        guard !previewMode else { return }
        let nowTs = Int64(Date().timeIntervalSince1970)
        let fromTs = range?.lowerBound ?? (nowTs - timelineRange.seconds)
        let toTs = range?.upperBound ?? nowTs
        let reader = self.sqlite
        Task {
            let apps = await reader.queryRangeTopApps(from: fromTs, to: toTs, limit: 25)
            self.rangeTopApps = apps
        }
    }

    public func selectMemoryWindow(_ window: MemoryWindowPreset) {
        memoryWindow = window
        if !previewMode {
            Task { await refreshHistorical(force: true) }
        }
    }

    public func selectIoWindow(_ window: MemoryWindowPreset) {
        ioWindow = window
        if !previewMode {
            Task { await refreshHistorical(force: true) }
        }
    }

    public var topDiskGroups: [AppGroupDTO] {
        guard let groups = liveSnapshot?.groups else { return [] }
        return groups
            .filter { $0.diskTotalBps >= 512 }
            .sorted { $0.diskTotalBps > $1.diskTotalBps }
            .prefix(10)
            .map { $0 }
    }

    public func jumpToIncident(_ incident: IncidentDTO) {
        let nowTs = Int64(Date().timeIntervalSince1970)
        let age = max(0, nowTs - incident.startTs)
        if age < 12 * 60 {
            timelineRange = .m15
        } else if age < 55 * 60 {
            timelineRange = .h1
        } else if age < 5 * 3600 {
            timelineRange = .h6
        } else if age < 23 * 3600 {
            timelineRange = .h24
        } else {
            timelineRange = .d7
        }
        let pad: Int64 = max(20, (incident.endTs - incident.startTs) / 4)
        brushedRange = (incident.startTs - pad)...min(nowTs, incident.endTs + pad)
        selectedSection = .timeline
        if !previewMode {
            Task { await refreshHistorical(force: true) }
        }
    }

    public func inspectApp(key: String) {
        selectedSection = .processes
        categoryFilter = .all
        searchText = ""
        selectedGroupKey = key
        if let group = liveSnapshot?.groups.first(where: { $0.key == key }) {
            scheduleCmdlineFetch(for: group)
        }
    }

    public func selectGroup(_ key: String?) {
        selectedGroupKey = key
        if let key, let group = liveSnapshot?.groups.first(where: { $0.key == key }) {
            scheduleCmdlineFetch(for: group)
        }
    }

    private func scheduleCmdlineFetch(for group: AppGroupDTO) {
        guard !previewMode else { return }
        let pidsToFetch = group.processes.prefix(32).map(\.pid).filter { cmdlineCache[$0] == nil }
        guard !pidsToFetch.isEmpty else {
            inspectedCmdlines = cmdlineCache
            return
        }
        cmdlineTask?.cancel()
        let cli = self.client
        cmdlineTask = Task { [weak self] in
            guard let self else { return }
            if let map = try? await cli.fetchCmdlines(pids: pidsToFetch) {
                for (pid, cmd) in map {
                    self.cmdlineCache[pid] = cmd
                }
                self.inspectedCmdlines = self.cmdlineCache
            }
        }
    }

    // MARK: - Daemon & Process Actions

    public func installAndStartDaemon() {
        guard !daemonLaunching else { return }
        daemonLaunching = true
        Task {
            let outcome = await DaemonManager.installAndStart()
            showToast(outcome.message, isError: !outcome.success)
            if outcome.success {
                try? await Task.sleep(for: .milliseconds(1200))
                await refreshLive()
                await refreshHistorical(force: true)
            }
            daemonLaunching = false
        }
    }

    public func restartDaemon() {
        guard !daemonLaunching else { return }
        daemonLaunching = true
        Task {
            let outcome = await DaemonManager.restart()
            showToast(outcome.message, isError: !outcome.success)
            if outcome.success {
                try? await Task.sleep(for: .milliseconds(1200))
                await refreshLive()
                await refreshHistorical(force: true)
            }
            daemonLaunching = false
        }
    }

    public func stopDaemon() {
        Task {
            let outcome = await DaemonManager.stop()
            daemonConnected = false
            showToast(outcome.message, isError: !outcome.success)
        }
    }

    public func terminateGroup(_ group: AppGroupDTO, force: Bool) {
        let res = ProcessActions.terminateGroup(group, force: force)
        switch res {
        case .succeeded(let msg):
            showToast(msg, isError: false)
            Task {
                try? await Task.sleep(for: .milliseconds(800))
                await refreshLive()
            }
        case .failed(let msg):
            showToast(msg, isError: true)
        }
    }

    public func terminateProcess(pid: Int32, uid: UInt32, name: String, force: Bool) {
        let res = ProcessActions.terminateProcess(pid: pid, uid: uid, name: name, force: force)
        switch res {
        case .succeeded(let msg):
            showToast(msg, isError: false)
            Task {
                try? await Task.sleep(for: .milliseconds(800))
                await refreshLive()
            }
        case .failed(let msg):
            showToast(msg, isError: true)
        }
    }

    public func showToast(_ message: String, isError: Bool) {
        actionBanner = (message, isError)
        bannerClearTask?.cancel()
        bannerClearTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(3.5))
            if !Task.isCancelled {
                self?.actionBanner = nil
            }
        }
    }

    // MARK: - Computed View Projections

    public var processGroupsProjection: (visible: [AppGroupDTO], totalCount: Int) {
        guard let groups = liveSnapshot?.groups else { return ([], 0) }
        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let filtered = groups.filter { g in
            if categoryFilter != .all && g.category != categoryFilter.rawValue {
                return false
            }
            if !query.isEmpty {
                let inName = g.name.lowercased().contains(query)
                let inPorts = g.listeningPorts.contains { String($0).contains(query) }
                let inProcs = g.processes.contains {
                    $0.name.lowercased().contains(query) || String($0.pid) == query
                }
                return inName || inPorts || inProcs
            }
            return true
        }
        let sorted = filtered.sorted { a, b in
            switch processSort {
            case .cpu:
                if a.cpu30s != b.cpu30s { return a.cpu30s > b.cpu30s }
                return a.memBytes > b.memBytes
            case .memory:
                if a.memBytes != b.memBytes { return a.memBytes > b.memBytes }
                return a.cpu30s > b.cpu30s
            case .wakeups:
                if a.wakeupsPerSec != b.wakeupsPerSec { return a.wakeupsPerSec > b.wakeupsPerSec }
                return a.cpu30s > b.cpu30s
            case .disk:
                if a.diskTotalBps != b.diskTotalBps { return a.diskTotalBps > b.diskTotalBps }
                return a.memBytes > b.memBytes
            }
        }
        let visible = (showAllProcesses || !query.isEmpty) ? sorted : Array(sorted.prefix(20))
        return (visible, sorted.count)
    }

    public var filteredGroups: [AppGroupDTO] {
        processGroupsProjection.visible
    }

    public var totalFilteredGroupCount: Int {
        processGroupsProjection.totalCount
    }

    public var selectedGroup: AppGroupDTO? {
        guard let key = selectedGroupKey else { return nil }
        return liveSnapshot?.groups.first(where: { $0.key == key })
    }

    public var sortedRangeApps: [RangeAppSummaryDTO] {
        rangeTopApps.sorted { a, b in
            switch rangeSort {
            case .cpuAvg: return a.cpuAvg > b.cpuAvg
            case .memPeak: return a.memPeak > b.memPeak
            case .wakeups: return a.wakeupsAvg > b.wakeupsAvg
            case .disk: return a.diskBytes > b.diskBytes
            }
        }
    }

    public var filteredDevServices: [DevServiceDTO] {
        guard let devs = liveSnapshot?.devServices else { return [] }
        switch devRuntimeFilter {
        case "all": return devs
        case "listening": return devs.filter { !$0.ports.isEmpty }
        default: return devs.filter { $0.runtime == devRuntimeFilter }
        }
    }

    public var topWakeupGroups: [AppGroupDTO] {
        guard let groups = liveSnapshot?.groups else { return [] }
        return groups
            .filter { $0.wakeupsPerSec >= 1.0 }
            .sorted { $0.wakeupsPerSec > $1.wakeupsPerSec }
            .prefix(10)
            .map { $0 }
    }

    public var healthVerdict: (headline: String, detail: String, isWarning: Bool, latestIncident: IncidentDTO?) {
        guard let snap = liveSnapshot else {
            if let stats = dbStats, stats.hotRows + stats.minuteRows > 0 {
                return (
                    L("Background Daemon Stopped", "后台服务未运行"),
                    L(
                        "Showing \(stats.minuteRows) minutes of recorded history",
                        "当前展示已记录的 \(stats.minuteRows) 分钟历史数据"
                    ),
                    true,
                    recentIncidents24h.first
                )
            }
            return (
                L("Background Collector Not Running", "后台采集尚未启动"),
                L(
                    "Enable to silently record telemetry (~8 MB RAM) even when the window is closed",
                    "启动后即使关闭窗口也会以约 8 MB 内存静默记录"
                ),
                true,
                nil
            )
        }

        let host = snap.host
        if host.thermalLevel >= 2 {
            let top = snap.groups.first?.name ?? L("Heavy load", "高负载任务")
            let watts = host.powerWatts.map { String(format: "%.1f W", $0) } ?? "—"
            return (
                L("Elevated System Temperature", "系统温度偏高"),
                L("Primary load: \(top) · Power \(watts)", "主要负载：\(top) · 整机功耗 \(watts)"),
                true,
                recentIncidents24h.first
            )
        }
        if host.memPressure >= 2 {
            let topMem = snap.groups.max(by: { $0.memBytes < $1.memBytes })
            let pct = Int(host.memUsedRatio * 100)
            let name = topMem?.name ?? "—"
            let swap = MetricFormat.memory(host.swapUsed)
            return (
                L("Elevated Memory Pressure (\(pct)% used)", "内存压力偏高（已用 \(pct)%）"),
                L("Top app: \(name) · Swap \(swap)", "最高占用：\(name) · Swap \(swap)"),
                true,
                recentIncidents24h.first
            )
        }
        if host.cpuTotal >= 75 {
            let top = snap.groups.first
            let totalStr = String(format: "%.0f%%", host.cpuTotal)
            let topName = top?.name ?? L("Background process", "后台进程")
            let topCpu = String(format: "%.0f%%", top?.cpu30s ?? 0)
            return (
                L("High CPU Load (\(totalStr))", "CPU 负载偏高（\(totalStr)）"),
                L("Driven by \(topName) (30s avg \(topCpu))", "主要来自 \(topName)（30s 均值 \(topCpu)）"),
                true,
                recentIncidents24h.first
            )
        }
        if let latest = recentIncidents24h.first {
            let ago = MetricFormat.relativeAgo(fromUnix: latest.endTs)
            return (
                L("Nominal · \(latest.localizedTitle) (\(ago))", "运行平稳 · \(ago)曾有「\(latest.localizedTitle)」"),
                latest.localizedSummary,
                false,
                latest
            )
        }
        if let leak = overviewGrowth1h.first(where: { $0.isSuspectLeak }) {
            let delta = MetricFormat.signedMemory(leak.deltaBytes)
            let ratio = Int(leak.growthRatio * 100)
            return (
                L("Nominal · Sustained Memory Growth", "运行平稳 · 检测到内存持续增长"),
                L(
                    "\(leak.name) grew \(delta) over 1h (\(ratio)% monotonic)",
                    "\(leak.name) 近 1 小时净增 \(delta)（持续度 \(ratio)%）"
                ),
                false,
                nil
            )
        }
        let powerText = host.powerWatts.map {
            L(String(format: "%.1f W", $0), String(format: "功耗 %.1f W", $0))
        } ?? L("Measuring power", "功耗监测中")
        return (
            L("Running Smoothly", "运行平稳"),
            L(
                "No anomalies in 24h · \(powerText) · Tracking \(snap.coverage.totalProcesses) processes",
                "近 24 小时无异常 · \(powerText) · 监测 \(snap.coverage.totalProcesses) 个进程"
            ),
            false,
            nil
        )
    }
}
