import SwiftUI

struct MemoryView: View {
    @Bindable var store: WorkbenchStore
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                headerStrip
                compositionAndHistoryCard
                growthTrackerCard
            }
            .padding(18)
        }
        .softTopScrollEdge()
        .background(LoadTheme.canvasBackground(scheme))
    }

    private var headerStrip: some View {
        HStack(spacing: 12) {
            HStack(spacing: 2) {
                ForEach(MemoryWindowPreset.allCases) { preset in
                    let active = store.memoryWindow == preset
                    Button {
                        store.selectMemoryWindow(preset)
                    } label: {
                        Text(preset.label)
                            .font(.system(size: 12, weight: active ? .semibold : .regular))
                            .foregroundStyle(active ? .primary : .secondary)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(
                                RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .fill(active ? LoadTheme.selectionFill(scheme) : Color.clear)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .strokeBorder(active ? LoadTheme.selectionBorder(scheme) : Color.clear, lineWidth: 0.75)
                            )
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(3)
            .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(LoadTheme.cardBackground(scheme)))
            .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(LoadTheme.hairline(scheme), lineWidth: 0.75))

            Spacer()

            if let h = store.liveSnapshot?.host {
                HStack(spacing: 14) {
                    statPill("物理内存", "\(MetricFormat.memory(h.memUsed)) / \(MetricFormat.memory(h.memPhysical))", LoadTheme.memoryApp(scheme))
                    statPill("已压缩", MetricFormat.memory(h.memCompressed), LoadTheme.memoryCompressed(scheme))
                    statPill("Swap", MetricFormat.memory(h.swapUsed), h.swapUsed > 128 * 1_048_576 ? LoadTheme.systemCPU(scheme) : .secondary)
                }
            }
        }
    }

    private func statPill(_ title: String, _ val: String, _ color: Color) -> some View {
        HStack(spacing: 5) {
            Circle().fill(color).frame(width: 6, height: 6)
            Text(title).font(.system(size: 11)).foregroundStyle(.secondary)
            Text(val).font(.system(size: 11.5, weight: .semibold, design: .monospaced))
        }
    }

    private var compositionAndHistoryCard: some View {
        let host = store.liveSnapshot?.host
        let pts = store.memoryTimeline
        let physGiB = max(1.0, Double(host?.memPhysical ?? pts.map(\.memPhysical).max() ?? 1) / 1_073_741_824.0)

        return WorkbenchCard(padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Label("内存趋势（近 \(store.memoryWindow.label)）", systemImage: "chart.xyaxis.line")
                        .font(.system(size: 12.5, weight: .semibold))
                    Spacer()
                    if let h = host {
                        HStack(spacing: 12) {
                            legendChip("App \(MetricFormat.memory(h.memApp))", LoadTheme.memoryApp(scheme))
                            legendChip("联动 \(MetricFormat.memory(h.memWired))", LoadTheme.systemCPU(scheme))
                            legendChip("压缩 \(MetricFormat.memory(h.memCompressed))", LoadTheme.memoryCompressed(scheme))
                            legendChip("缓存 \(MetricFormat.memory(h.memCached))", Color.secondary.opacity(0.6))
                        }
                    }
                }

                if let h = host {
                    MemoryCompositionBar(host: h, height: 10)
                }

                if pts.count < 2 {
                    Text("后台正在累积该窗口的内存历史曲线…")
                        .font(.system(size: 12))
                        .foregroundStyle(.tertiary)
                        .frame(maxWidth: .infinity, minHeight: 110)
                } else {
                    Canvas { ctx, size in
                        let guide = Color.primary.opacity(scheme == .dark ? 0.08 : 0.06)
                        let yLabels = [String(format: "%.0fG", physGiB), String(format: "%.0fG", physGiB / 2), "0G"]
                        for (i, frac) in [CGFloat(0.14), 0.5, 0.88].enumerated() {
                            let y = size.height * frac
                            var p = Path()
                            p.move(to: CGPoint(x: 0, y: y))
                            p.addLine(to: CGPoint(x: size.width, y: y))
                            ctx.stroke(p, with: .color(guide), style: StrokeStyle(lineWidth: 0.6, dash: [3, 3]))
                            let txt = Text(yLabels[i]).font(.system(size: 9.5, design: .monospaced)).foregroundStyle(.tertiary)
                            ctx.draw(txt, at: CGPoint(x: size.width - 6, y: y - 7), anchor: .trailing)
                        }
                        drawMemCurve(ctx: ctx, size: size, values: pts.map { Double($0.memUsed) / 1_073_741_824.0 }, maxVal: physGiB, color: LoadTheme.memoryApp(scheme), fill: true)
                        drawMemCurve(ctx: ctx, size: size, values: pts.map { Double($0.memApp) / 1_073_741_824.0 }, maxVal: physGiB, color: LoadTheme.memoryApp(scheme).opacity(0.65), fill: false)
                        drawMemCurve(ctx: ctx, size: size, values: pts.map { Double($0.memCompressed) / 1_073_741_824.0 }, maxVal: physGiB, color: LoadTheme.memoryCompressed(scheme), fill: false)
                        let swaps = pts.map { Double($0.swapUsed) / 1_073_741_824.0 }
                        if (swaps.max() ?? 0) > 0.05 {
                            drawMemCurve(ctx: ctx, size: size, values: swaps, maxVal: physGiB, color: LoadTheme.critical(scheme), fill: false)
                        }
                    }
                    .frame(height: 132)
                    .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.03 : 0.02)))
                    .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))

                    if let first = pts.first?.ts, let last = pts.last?.ts {
                        HStack {
                            ForEach(0..<5, id: \.self) { idx in
                                let ts = first + Int64(Double(last - first) * Double(idx) / 4.0)
                                Text(MetricFormat.clockHM(ts))
                                    .font(.system(size: 10.5, design: .monospaced))
                                    .foregroundStyle(.tertiary)
                                if idx < 4 { Spacer() }
                            }
                        }
                    }
                }
            }
        }
    }

    private var growthTrackerCard: some View {
        let rows = store.memoryGrowth
        let maxAbsDelta = max(Double(64 * 1_048_576), rows.map { Double(abs($0.deltaBytes)) }.max() ?? 1)

        return WorkbenchCard(padding: 16) {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Label("内存增长（近 \(store.memoryWindow.label)）", systemImage: "arrow.up.right.square")
                        .font(.system(size: 12.5, weight: .semibold))
                    Spacer()
                    Text("按净增量排序")
                        .font(.system(size: 11))
                        .foregroundStyle(.tertiary)
                }

                if rows.isEmpty {
                    VStack(spacing: 6) {
                        Text("尚无足够样本计算该窗口的内存净变化")
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(.secondary)
                        Text("后台采集持续运行数分钟后，将自动展示各应用起始/当前内存、净增量、单调增长率与迷你趋势线。")
                            .font(.system(size: 11.5))
                            .foregroundStyle(.tertiary)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 24)
                } else {
                    HStack(spacing: 10) {
                        Text("应用").frame(maxWidth: .infinity, alignment: .leading)
                        Text("起始 → 当前").frame(width: 140, alignment: .trailing)
                        Text("净变化").frame(width: 118, alignment: .trailing)
                        Text("趋势").frame(width: 72, alignment: .center)
                        Text("单调率").frame(width: 90, alignment: .trailing)
                    }
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(.tertiary)
                    .padding(.horizontal, 6)

                    Divider()

                    VStack(spacing: 4) {
                        ForEach(rows) { entry in
                            Button {
                                store.inspectApp(key: entry.appKey)
                            } label: {
                                HStack(spacing: 10) {
                                    AppIconView(bundlePath: entry.bundlePath, category: entry.category, size: 20)
                                    Text(entry.name)
                                        .font(.system(size: 12.5, weight: .medium))
                                        .foregroundStyle(.primary)
                                        .lineLimit(1)
                                        .frame(maxWidth: .infinity, alignment: .leading)

                                    Text("\(MetricFormat.compactMemory(entry.startBytes)) → \(MetricFormat.compactMemory(entry.endBytes))")
                                        .font(.system(size: 11.5, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                        .frame(width: 140, alignment: .trailing)

                                    HStack(spacing: 6) {
                                        if entry.deltaBytes > 0 {
                                            MicroMetricBar(
                                                ratio: Double(entry.deltaBytes) / maxAbsDelta,
                                                color: entry.isSuspectLeak ? LoadTheme.systemCPU(scheme) : LoadTheme.memoryApp(scheme),
                                                width: 34,
                                                height: 5
                                            )
                                        }
                                        Text(MetricFormat.signedMemory(entry.deltaBytes))
                                            .font(.system(size: 12, weight: .semibold, design: .monospaced))
                                            .foregroundStyle(
                                                entry.isSuspectLeak
                                                    ? LoadTheme.systemCPU(scheme)
                                                    : (entry.deltaBytes > 0 ? .primary : .secondary)
                                            )
                                    }
                                    .frame(width: 118, alignment: .trailing)

                                    MiniSparkline(
                                        values: entry.samplePoints.map { Double($0) },
                                        color: entry.isSuspectLeak ? LoadTheme.systemCPU(scheme) : LoadTheme.memoryApp(scheme),
                                        filled: false
                                    )
                                    .frame(width: 64, height: 20)
                                    .frame(width: 72)

                                    HStack(spacing: 4) {
                                        if entry.isSuspectLeak {
                                            Text("持续上升")
                                                .font(.system(size: 10, weight: .semibold))
                                                .foregroundStyle(LoadTheme.systemCPU(scheme))
                                                .padding(.horizontal, 5)
                                                .padding(.vertical, 1.5)
                                                .background(Capsule().fill(LoadTheme.systemCPU(scheme).opacity(0.14)))
                                        } else {
                                            Text("\(Int(entry.growthRatio * 100))%")
                                                .font(.system(size: 11.5, design: .monospaced))
                                                .foregroundStyle(.secondary)
                                        }
                                    }
                                    .frame(width: 90, alignment: .trailing)
                                }
                                .padding(.horizontal, 6)
                                .padding(.vertical, 6)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
        }
    }

    private func legendChip(_ label: String, _ color: Color) -> some View {
        HStack(spacing: 4) {
            Circle().fill(color).frame(width: 6, height: 6)
            Text(label).font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary)
        }
    }

    private func drawMemCurve(
        ctx: GraphicsContext,
        size: CGSize,
        values: [Double],
        maxVal: Double,
        color: Color,
        fill: Bool
    ) {
        guard values.count >= 2, maxVal > 0 else { return }
        let pad: CGFloat = 6
        let h = max(1, size.height - pad * 2)
        let pts: [CGPoint] = values.enumerated().map { i, v in
            let x = size.width * CGFloat(i) / CGFloat(values.count - 1)
            let norm = max(0, min(1, v / maxVal))
            return CGPoint(x: x, y: pad + h * CGFloat(1.0 - norm))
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
                    Gradient(colors: [color.opacity(0.22), color.opacity(0.01)]),
                    startPoint: CGPoint(x: 0, y: pad),
                    endPoint: CGPoint(x: 0, y: size.height)
                )
            )
        }
        ctx.stroke(path, with: .color(color), style: StrokeStyle(lineWidth: 1.6, lineCap: .round, lineJoin: .round))
    }
}
