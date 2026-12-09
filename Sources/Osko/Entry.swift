import AppKit
import Foundation
import SwiftUI

@main
struct OskoEntry {
    @MainActor
    static func main() {
        let arguments = Array(CommandLine.arguments.dropFirst())
        #if DEBUG
        if arguments.first == "--render-preview", let outDir = arguments.dropFirst().first {
            var finished = false
            Task { @MainActor in
                await renderPreviews(outputDir: outDir)
                finished = true
            }
            while !finished {
                RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
            }
            return
        }
        #endif
        OskoApp.main()
    }

    #if DEBUG
    @MainActor
    private static func renderPreviews(outputDir: String) async {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)

        let dirURL = URL(fileURLWithPath: outputDir)
        try? FileManager.default.createDirectory(at: dirURL, withIntermediateDirectories: true)

        let store = WorkbenchStore(previewMode: true)
        await store.refreshLive()
        populateRichPreviewHistoryIfNeeded(store: store)

        func capture(section: WorkbenchSection, name: String, appearance: NSAppearance.Name, size: CGSize) {
            store.selectedSection = section
            if section == .processes, store.selectedGroupKey == nil {
                store.selectedGroupKey = store.liveSnapshot?.groups.first?.key
            }

            let root = WorkbenchShellView(store: store)
                .frame(width: size.width, height: size.height)
            let hosting = NSHostingView(rootView: root)
            hosting.frame = CGRect(origin: .zero, size: size)
            hosting.appearance = NSAppearance(named: appearance)

            let window = NSWindow(
                contentRect: CGRect(origin: .zero, size: size),
                styleMask: [.titled, .closable, .resizable],
                backing: .buffered,
                defer: false
            )
            window.title = "Osko"
            window.appearance = NSAppearance(named: appearance)
            window.contentView = hosting
            window.layoutIfNeeded()
            hosting.layoutSubtreeIfNeeded()

            RunLoop.main.run(until: Date().addingTimeInterval(0.32))
            hosting.layoutSubtreeIfNeeded()

            guard let rep = hosting.bitmapImageRepForCachingDisplay(in: hosting.bounds) else { return }
            hosting.cacheDisplay(in: hosting.bounds, to: rep)
            if let png = rep.representation(using: .png, properties: [:]) {
                try? png.write(to: dirURL.appendingPathComponent(name))
            }
            window.orderOut(nil)
        }

        let sz = CGSize(width: 1220, height: 820)
        capture(section: .overview, name: "v11-overview-light.png", appearance: .aqua, size: sz)
        capture(section: .silicon, name: "v11-silicon-light.png", appearance: .aqua, size: sz)
        capture(section: .silicon, name: "v11-silicon-dark.png", appearance: .darkAqua, size: sz)
        capture(section: .storageNet, name: "v11-storagenet-light.png", appearance: .aqua, size: sz)
        capture(section: .timeline, name: "v11-timeline-light.png", appearance: .aqua, size: sz)
        capture(section: .energyDev, name: "v11-energydev-light.png", appearance: .aqua, size: sz)

        print("Rendered v1.1 previews to \(dirURL.path)")
    }

    @MainActor
    private static func populateRichPreviewHistoryIfNeeded(store: WorkbenchStore) {
        let now = Int64(Date().timeIntervalSince1970)
        let phys: UInt64 = store.liveSnapshot?.host.memPhysical ?? 64 * 1_073_741_824

        // Generate 60 smooth realistic 1-minute history points for visual layout verification
        var pts: [TimelinePointDTO] = []
        for i in 0..<60 {
            let ts = now - Int64((59 - i) * 60)
            let wave = sin(Double(i) * 0.22) * 14.0
            let spike = (i >= 36 && i <= 42) ? 46.0 : 0.0
            let cpuTotal = max(8.0, min(94.0, 26.0 + wave + spike))
            let cpuSys = min(cpuTotal * 0.42, 8.0 + (spike > 0 ? 11.0 : 2.0))
            let cpuUser = max(0, cpuTotal - cpuSys)
            let usedGiB = 31.5 + Double(i) * 0.075 + (spike > 0 ? 1.8 : 0.0)
            let used = UInt64(usedGiB * 1_073_741_824.0)
            let comp = UInt64((6.1 + Double(i) * 0.022) * 1_073_741_824.0)
            let wired = UInt64(4.9 * 1_073_741_824.0)
            let app = used > (comp + wired) ? (used - comp - wired) : used / 2
            let swap: UInt64 = i > 35 ? UInt64(Double(i - 35) * 18.0 * 1_048_576.0) : 0
            let watts = 18.0 + cpuTotal * 0.34
            let gpu = max(4.0, min(85.0, 14.0 + cos(Double(i) * 0.18) * 9.0 + (spike > 0 ? 18.0 : 0.0)))

            pts.append(
                TimelinePointDTO(
                    ts: ts,
                    cpuTotal: cpuTotal,
                    cpuUser: cpuUser,
                    cpuSystem: cpuSys,
                    memUsed: used,
                    memApp: app,
                    memWired: wired,
                    memCompressed: comp,
                    memPhysical: phys,
                    swapUsed: swap,
                    memPressure: 1,
                    gpuPct: gpu,
                    diskReadBps: spike > 0 ? 48_000_000 : 820_000,
                    diskWriteBps: spike > 0 ? 22_000_000 : 540_000,
                    netInBps: 420_000,
                    netOutBps: 95_000,
                    powerWatts: watts,
                    batteryPct: 100.0,
                    cpuTempC: 52.0 + cpuTotal * 0.34,
                    gpuTempC: 48.0 + gpu * 0.25,
                    fanRpmMax: spike > 0 ? 3120.0 : 1620.0,
                    thermalLevel: spike > 0 ? 1 : 0
                )
            )
        }

        store.overviewTimeline15m = Array(pts.suffix(20))
        store.timelinePoints = pts
        store.memoryTimeline = pts
        store.ioTimeline = pts
        store.ioWindowTotals = WindowTotalsDTO(
            diskReadBytes: 4_820_000_000,
            diskWriteBytes: 2_340_000_000,
            netInBytes: 1_960_000_000,
            netOutBytes: 420_000_000,
            energyWh: 31.4,
            peakCpuTempC: 83.2,
            peakGpuTempC: 69.5,
            peakFanRpm: 3120.0,
            peakPowerWatts: 52.4
        )
        store.windowTotals24h = WindowTotalsDTO(
            diskReadBytes: 46_200_000_000,
            diskWriteBytes: 19_800_000_000,
            netInBytes: 12_400_000_000,
            netOutBytes: 3_150_000_000,
            energyWh: 382.5,
            peakCpuTempC: 84.5,
            peakGpuTempC: 71.2,
            peakFanRpm: 3250.0,
            peakPowerWatts: 61.8
        )

        let inc = IncidentDTO(
            id: 1,
            startTs: now - 23 * 60,
            endTs: now - 17 * 60,
            kind: "cpu_spike",
            severity: "warning",
            title: "CPU Spike 84%",
            summary: "Sustained 360s · cargo 412%, swift-frontend 48%",
            peakValue: 84.0,
            primaryAppKey: "proc:cargo",
            primaryAppName: "cargo",
            detailsJson: #"{"top":[["cargo",412.0],["swift-frontend",48.0]]}"#
        )
        store.recentIncidents24h = [inc]
        store.timelineIncidents = [inc]
        store.brushedRange = (now - 24 * 60)...(now - 16 * 60)

        if let snap = store.liveSnapshot {
            store.rangeTopApps = snap.groups.prefix(10).enumerated().map { idx, g in
                RangeAppSummaryDTO(
                    appKey: g.key,
                    name: g.name,
                    bundlePath: g.bundlePath,
                    category: g.category,
                    cpuAvg: max(2.5, g.cpu30s + Double(max(0, 5 - idx)) * 3.2),
                    cpuPeak: max(6.0, g.cpu30s * 1.9 + Double(max(0, 5 - idx)) * 9.0),
                    memAvg: g.memBytes,
                    memPeak: UInt64(Double(g.memBytes) * 1.12),
                    wakeupsAvg: g.wakeupsPerSec,
                    diskBytes: UInt64((g.diskTotalBps + Double(max(1, 10 - idx)) * 400_000) * 60.0),
                    sampleCount: 16
                )
            }

            let growth: [MemoryGrowthDTO] = snap.groups.sorted { $0.memBytes > $1.memBytes }.prefix(10).enumerated().map { idx, g in
                let delta: Int64 = idx == 0 ? 412 * 1_048_576 : (idx == 1 ? 186 * 1_048_576 : (idx < 5 ? Int64((6 - idx) * 28) * 1_048_576 : -24 * 1_048_576))
                let end = g.memBytes
                let start = delta >= 0 ? (end > UInt64(delta) ? end - UInt64(delta) : end / 2) : end + UInt64(-delta)
                let curve: [UInt64] = (0..<16).map { step in
                    let frac = Double(step) / 15.0
                    let v = Double(start) + Double(delta) * frac + sin(Double(step)) * Double(abs(delta)) * 0.04
                    return UInt64(max(0, v))
                }
                return MemoryGrowthDTO(
                    appKey: g.key,
                    name: g.name,
                    bundlePath: g.bundlePath,
                    category: g.category,
                    startBytes: start,
                    endBytes: end,
                    peakBytes: max(end, start),
                    deltaBytes: delta,
                    growthRatio: idx == 0 ? 0.88 : (idx == 1 ? 0.76 : (delta > 0 ? 0.55 : 0.0)),
                    samplePoints: curve
                )
            }
            store.overviewGrowth1h = growth
            store.memoryGrowth = growth
        }

        if store.dbStats == nil {
            store.dbStats = DatabaseStatsDTO(
                path: OskoPaths.dbURL.path,
                sizeBytes: 3_420_000,
                hotRows: 300,
                minuteRows: 1440,
                hourRows: 48,
                incidentCount: 3,
                oldestTs: now - 48 * 3600,
                newestTs: now
            )
        }
    }
    #endif
}
