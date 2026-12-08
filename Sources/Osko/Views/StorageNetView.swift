import SwiftUI

struct StorageNetView: View {
    @Bindable var store: WorkbenchStore
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                windowHeader
                storageSectionCard
                networkSectionCard
            }
            .padding(18)
        }
        .softTopScrollEdge()
        .background(LoadTheme.canvasBackground(scheme))
    }

    private var windowHeader: some View {
        HStack(spacing: 12) {
            HStack(spacing: 2) {
                ForEach(MemoryWindowPreset.allCases) { preset in
                    let active = store.ioWindow == preset
                    Button {
                        store.selectIoWindow(preset)
                    } label: {
                        Text(preset.label)
                            .font(.system(size: 12, weight: active ? .semibold : .regular))
                            .foregroundStyle(active ? .primary : .secondary)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(RoundedRectangle(cornerRadius: 7, style: .continuous).fill(active ? LoadTheme.selectionFill(scheme) : Color.clear))
                            .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(active ? LoadTheme.selectionBorder(scheme) : Color.clear, lineWidth: 0.75))
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(3)
            .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(LoadTheme.cardBackground(scheme)))
            .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(LoadTheme.hairline(scheme), lineWidth: 0.75))

            Spacer()

            if let hw = store.liveSnapshot?.hardware {
                Text("本次开机累计自 \(MetricFormat.clockMDHM(hw.bootTs))（已运行 \(MetricFormat.duration(hw.systemUptimeSecs))）")
                    .font(.system(size: 11.5))
                    .foregroundStyle(.secondary)
            }
        }
    }

    // MARK: - Storage & Disk I/O Section

    private var storageSectionCard: some View {
        let hw = store.liveSnapshot?.hardware
        let host = store.liveSnapshot?.host
        let tot = store.ioWindowTotals
        let pts = store.ioTimeline
        let topDisk = store.topDiskGroups

        return WorkbenchCard(padding: 16) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .firstTextBaseline) {
                    Label("磁盘", systemImage: "internaldrive.fill")
                        .font(.system(size: 13.5, weight: .semibold))
                    if let model = hw?.diskModel {
                        Text(model)
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 1.5)
                            .background(Capsule().fill(Color.primary.opacity(0.06)))
                    }
                    Spacer()
                    HStack(spacing: 10) {
                        if let st = host?.ssdTempC {
                            Text(String(format: "SSD %.1f°C", st))
                                .font(.system(size: 11.5, design: .monospaced))
                                .foregroundStyle(.secondary)
                        }
                        if let smart = hw?.diskSmartStatus {
                            Text("SMART \(smart)")
                                .font(.system(size: 11, weight: .medium))
                                .foregroundStyle(LoadTheme.userCPU(scheme))
                        }
                    }
                }

                // Capacity bar
                if let h = host, h.diskTotalBytes > 0 {
                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text("已用 \(MetricFormat.storageDecimal(h.diskUsedBytes)) / \(MetricFormat.storageDecimal(h.diskTotalBytes))")
                                .font(.system(size: 12, weight: .medium, design: .monospaced))
                            Spacer()
                            Text("可用 \(MetricFormat.storageDecimal(h.diskAvailBytes))（\(Int((1 - h.diskUsedRatio) * 100))% 剩余）")
                                .font(.system(size: 11.5, design: .monospaced))
                                .foregroundStyle(.secondary)
                        }
                        GeometryReader { geo in
                            ZStack(alignment: .leading) {
                                Capsule(style: .continuous).fill(Color.primary.opacity(0.07))
                                Capsule(style: .continuous)
                                    .fill(h.diskUsedRatio >= 0.88 ? LoadTheme.systemCPU(scheme) : LoadTheme.memoryApp(scheme))
                                    .frame(width: max(8, geo.size.width * h.diskUsedRatio))
                            }
                        }
                        .frame(height: 10)
                    }
                }

                // 4-metric summary tiles
                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible())], spacing: 10) {
                    ioTile("实时读取", MetricFormat.rate(host?.diskReadBps ?? 0), color: LoadTheme.userCPU(scheme))
                    ioTile("实时写入", MetricFormat.rate(host?.diskWriteBps ?? 0), color: LoadTheme.systemCPU(scheme))
                    ioTile(
                        "近 \(store.ioWindow.label) 累计读写",
                        "读 \(MetricFormat.memory(tot.diskReadBytes)) · 写 \(MetricFormat.memory(tot.diskWriteBytes))",
                        color: .secondary
                    )
                    ioTile(
                        "开机累计读写",
                        "读 \(MetricFormat.memory(host?.diskReadTotalBytes ?? 0)) · 写 \(MetricFormat.memory(host?.diskWriteTotalBytes ?? 0))",
                        color: .secondary
                    )
                }

                // Dual Disk R/W throughput curve
                dualRateChart(
                    title: "磁盘吞吐 · 近 \(store.ioWindow.label)",
                    labelA: "读",
                    labelB: "写",
                    seriesA: pts.map(\.diskReadBps),
                    seriesB: pts.map(\.diskWriteBps),
                    colorA: LoadTheme.userCPU(scheme),
                    colorB: LoadTheme.systemCPU(scheme)
                )

                // Active Disk I/O Top Apps
                if !topDisk.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("磁盘活跃进程")
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundStyle(.secondary)
                        let maxRate = max(1024.0, topDisk.map(\.diskTotalBps).max() ?? 1024.0)
                        ForEach(topDisk.prefix(6)) { g in
                            Button {
                                store.inspectApp(key: g.key)
                            } label: {
                                HStack(spacing: 10) {
                                    AppIconView(bundlePath: g.bundlePath, category: g.category, size: 18)
                                    Text(g.name)
                                        .font(.system(size: 12, weight: .medium))
                                        .foregroundStyle(.primary)
                                        .lineLimit(1)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                    MicroMetricBar(ratio: g.diskTotalBps / maxRate, color: LoadTheme.systemCPU(scheme), width: 64, height: 5)
                                    Text("读 \(MetricFormat.rate(g.diskReadBps))")
                                        .font(.system(size: 11, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                        .frame(width: 92, alignment: .trailing)
                                    Text("写 \(MetricFormat.rate(g.diskWriteBps))")
                                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                                        .foregroundStyle(.primary)
                                        .frame(width: 92, alignment: .trailing)
                                }
                                .padding(.vertical, 3)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
        }
    }

    // MARK: - Network & Traffic Section

    private var networkSectionCard: some View {
        let host = store.liveSnapshot?.host
        let tot = store.ioWindowTotals
        let pts = store.ioTimeline
        let listening = (store.liveSnapshot?.devServices ?? []).filter { !$0.ports.isEmpty }

        return WorkbenchCard(padding: 16) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .firstTextBaseline) {
                    Label("网络", systemImage: "network")
                        .font(.system(size: 13.5, weight: .semibold))
                    if let iface = host?.netInterface {
                        let kind = host?.netType ?? "网络"
                        Text("\(kind) · \(iface)")
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 1.5)
                            .background(Capsule().fill(Color.primary.opacity(0.06)))
                    }
                    if let ip = host?.netIpv4 {
                        Text(ip)
                            .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    if host?.netVpnActive == true {
                        Text("隧道活跃")
                            .font(.system(size: 11, weight: .medium))
                            .foregroundStyle(LoadTheme.memoryApp(scheme))
                            .padding(.horizontal, 8)
                            .padding(.vertical, 2)
                            .background(Capsule().fill(LoadTheme.memoryApp(scheme).opacity(0.12)))
                    }
                }

                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible())], spacing: 10) {
                    ioTile("实时下行 ↓", MetricFormat.rate(host?.netInBps ?? 0), color: LoadTheme.memoryApp(scheme))
                    ioTile("实时上行 ↑", MetricFormat.rate(host?.netOutBps ?? 0), color: LoadTheme.memoryCompressed(scheme))
                    ioTile(
                        "近 \(store.ioWindow.label) 累计流量",
                        "↓ \(MetricFormat.memory(tot.netInBytes)) · ↑ \(MetricFormat.memory(tot.netOutBytes))",
                        color: .secondary
                    )
                    ioTile(
                        "开机累计流量",
                        "↓ \(MetricFormat.memory(host?.netInTotalBytes ?? 0)) · ↑ \(MetricFormat.memory(host?.netOutTotalBytes ?? 0))",
                        color: .secondary
                    )
                }

                dualRateChart(
                    title: "网络吞吐 · 近 \(store.ioWindow.label)",
                    labelA: "下行",
                    labelB: "上行",
                    seriesA: pts.map(\.netInBps),
                    seriesB: pts.map(\.netOutBps),
                    colorA: LoadTheme.memoryApp(scheme),
                    colorB: LoadTheme.memoryCompressed(scheme)
                )

                if !listening.isEmpty {
                    HStack {
                        Text("本地监听 · \(listening.count) 个进程")
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundStyle(.secondary)
                        Spacer()
                        Button("查看端口 ›") {
                            store.selectSection(.energyDev)
                        }
                        .buttonStyle(.link)
                        .font(.system(size: 11.5))
                    }
                }
            }
        }
    }

    private func ioTile(_ title: String, _ value: String, color: Color) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 4) {
                Circle().fill(color).frame(width: 6, height: 6)
                Text(title).font(.system(size: 10.5)).foregroundStyle(.tertiary)
            }
            Text(value)
                .font(.system(size: 12.5, weight: .semibold, design: .monospaced))
                .lineLimit(1)
                .minimumScaleFactor(0.85)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(10)
        .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.04 : 0.025)))
    }

    private func dualRateChart(
        title: String,
        labelA: String,
        labelB: String,
        seriesA: [Double],
        seriesB: [Double],
        colorA: Color,
        colorB: Color
    ) -> some View {
        let peakVal = max(1024.0 * 64.0, (seriesA + seriesB).max() ?? 1024.0)
        return VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 10) {
                Text(title).font(.system(size: 10.5)).foregroundStyle(.tertiary)
                HStack(spacing: 8) {
                    HStack(spacing: 3) {
                        Circle().fill(colorA).frame(width: 5, height: 5)
                        Text(labelA)
                    }
                    HStack(spacing: 3) {
                        Circle().fill(colorB).frame(width: 5, height: 5)
                        Text(labelB)
                    }
                }
                .font(.system(size: 10))
                .foregroundStyle(.secondary)
                Spacer()
                Text("峰值 \(MetricFormat.rate(peakVal))")
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundStyle(.tertiary)
            }
            Canvas { ctx, size in
                guard seriesA.count >= 2 else { return }
                let pad: CGFloat = 6
                let h = max(1, size.height - pad * 2)
                func draw(_ vals: [Double], _ col: Color, fill: Bool) {
                    let pts: [CGPoint] = vals.enumerated().map { i, v in
                        let x = size.width * CGFloat(i) / CGFloat(vals.count - 1)
                        let norm = max(0, min(1, v / peakVal))
                        return CGPoint(x: x, y: pad + h * CGFloat(1 - norm))
                    }
                    let path = MonotoneSpline.path(through: pts)
                    if fill, let f = pts.first, let l = pts.last {
                        var area = path
                        area.addLine(to: CGPoint(x: l.x, y: size.height))
                        area.addLine(to: CGPoint(x: f.x, y: size.height))
                        area.closeSubpath()
                        ctx.fill(
                            area,
                            with: .linearGradient(
                                Gradient(colors: [col.opacity(0.20), col.opacity(0.01)]),
                                startPoint: CGPoint(x: 0, y: pad),
                                endPoint: CGPoint(x: 0, y: size.height)
                            )
                        )
                    }
                    ctx.stroke(path, with: .color(col), style: StrokeStyle(lineWidth: 1.5, lineCap: .round, lineJoin: .round))
                }
                draw(seriesA, colorA, fill: true)
                draw(seriesB, colorB, fill: false)
            }
            .frame(height: 82)
            .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.03 : 0.02)))
            .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        }
    }
}
