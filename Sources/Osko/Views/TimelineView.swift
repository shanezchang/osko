import SwiftUI

struct TimelineView: View {
    @Bindable var store: WorkbenchStore
    @Environment(\.colorScheme) private var scheme
    @State private var diagnosis: DiagnosticRequest?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                MultiTrackTimelineCard(
                    points: store.timelinePoints,
                    incidents: store.timelineIncidents,
                    rangePreset: store.timelineRange,
                    brushedRange: store.brushedRange,
                    hover: store.chartHover,
                    onInspect: { diagnosis = .point($0) },
                    onBrushCommit: { store.setBrushedRange($0) }
                )
                rangeAttributionCard
            }
            .padding(.horizontal, 18)
            .padding(.bottom, 18)
            .padding(.top, 6)
        }
        .softTopScrollEdge()
        .sheet(item: $diagnosis) { DiagnosticSheet(request: $0) }
        .safeAreaInset(edge: .top, spacing: 0) {
            headerControls
                .padding(.horizontal, 18)
                .padding(.top, 10)
                .padding(.bottom, 8)
        }
    }

    private var selectionLabel: String? {
        guard let brush = store.brushedRange else { return nil }
        let clock = store.timelineRange == .d7 ? MetricFormat.clockMDHM : MetricFormat.clockHMS
        return "[\(clock(brush.lowerBound)), \(clock(brush.upperBound)))"
    }

    private var headerControls: some View {
        GlassEffectContainer(spacing: 10) {
            HStack(spacing: 12) {
                GlassSegmentedControl(
                    items: TimeRangePreset.allCases,
                    selection: Binding(
                        get: { store.timelineRange },
                        set: { store.selectTimelineRange($0) }
                    ),
                    label: \.label
                )

                Spacer()

                if let selectionLabel {
                    HStack(spacing: 6) {
                        Image(systemName: "selection.pin.in.out")
                            .font(.system(size: 11))
                            .foregroundStyle(LoadTheme.memoryApp(scheme))
                        Text(verbatim: selectionLabel)
                            .font(.system(size: 12, weight: .medium, design: .monospaced))
                            .help(L("Includes the start, excludes the end", "包含起点，不含终点"))
                        Button {
                            store.setBrushedRange(nil)
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .font(.system(size: 12))
                                .foregroundStyle(.secondary)
                        }
                        .buttonStyle(.plain)
                        .help(L("Clear selection", "清除区间选区"))
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 6)
                    .nativeGlassCapsule(tint: LoadTheme.memoryApp(scheme), interactive: true)
                } else {
                    Text(L("Click for a point · Drag for a range", "单击查看时刻 · 拖动框选时段"))
                        .font(.system(size: 11.5))
                        .foregroundStyle(.secondary)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .glassEffect(.regular, in: Capsule())
                }

                Button(store.brushedRange == nil ? L("Inspect Time…", "诊断时刻…") : L("Diagnose Range…", "诊断选区…")) {
                    if let brush = store.brushedRange {
                        diagnosis = .interval(from: brush.lowerBound, to: brush.upperBound)
                    } else {
                        diagnosis = .point(store.timelinePoints.last?.ts ?? Int64(Date().timeIntervalSince1970))
                    }
                }
                .buttonStyle(.glass)
                .controlSize(.small)
                .keyboardShortcut("d", modifiers: [.command, .shift])
                .help(L("Preview a redacted local report", "预览已脱敏的本地诊断报告"))
            }
        }
    }

    private var rangeAttributionCard: some View {
        let apps = store.sortedRangeApps
        let maxCpu = max(25.0, apps.map(\.cpuAvg).max() ?? 25.0)
        let maxMem = max(UInt64(512 * 1_048_576), apps.map(\.memPeak).max() ?? 1)
        let titleText: String = {
            if let selectionLabel {
                return L("Window Attribution \(selectionLabel)", "时段占用 \(selectionLabel)")
            }
            return L("Top Consumers · Last \(store.timelineRange.label)", "近 \(store.timelineRange.label) 占用排行")
        }()

        return WorkbenchCard {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Label(titleText, systemImage: "chart.bar.doc.horizontal")
                        .font(.system(size: 12.5, weight: .semibold))
                    Spacer()
                    HStack(spacing: 3) {
                        ForEach(RangeSortKey.allCases) { key in
                            let active = store.rangeSort == key
                            Button {
                                store.selectRangeSort(key)
                            } label: {
                                Text(key.label)
                                    .font(.system(size: 11, weight: active ? .semibold : .regular))
                                    .foregroundStyle(active ? .primary : .secondary)
                                    .padding(.horizontal, 9)
                                    .padding(.vertical, 3.5)
                                    .background(Capsule().fill(active ? LoadTheme.selectionFill(scheme) : Color.clear))
                            }
                            .buttonStyle(.plain)
                            .accessibilityAddTraits(active ? .isSelected : [])
                        }
                    }
                }

                if apps.isEmpty {
                    Text(L(
                        "No historical attribution data for this range yet. Background sampling will populate it automatically.",
                        "该时间段暂无历史应用归因数据，后台持续采集后会自动填充。"
                    ))
                        .font(.system(size: 12))
                        .foregroundStyle(.tertiary)
                        .padding(.vertical, 16)
                } else {
                    // Column headers
                    HStack(spacing: 10) {
                        Text(L("App", "应用")).frame(maxWidth: .infinity, alignment: .leading)
                        Text(L("CPU Avg / Peak", "CPU 均值 / 峰值")).frame(width: 148, alignment: .trailing)
                        Text(L("Mem Avg / Peak", "内存均值 / 峰值")).frame(width: 148, alignment: .trailing)
                        Text(L("Wakeups/s", "唤醒/s")).frame(width: 68, alignment: .trailing)
                        Text(L("Disk Total", "磁盘累计")).frame(width: 78, alignment: .trailing)
                    }
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(.tertiary)
                    .padding(.horizontal, 6)

                    Divider()

                    VStack(spacing: 3) {
                        ForEach(apps.prefix(18)) { row in
                            Button {
                                store.inspectApp(key: row.appKey)
                            } label: {
                                HStack(spacing: 10) {
                                    AppIconView(bundlePath: row.bundlePath, category: row.category, size: 19)
                                    Text(row.name)
                                        .font(.system(size: 12.5, weight: .medium))
                                        .foregroundStyle(.primary)
                                        .lineLimit(1)
                                        .frame(maxWidth: .infinity, alignment: .leading)

                                    HStack(spacing: 6) {
                                        MicroMetricBar(
                                            ratio: row.cpuAvg / maxCpu,
                                            color: LoadTheme.cpuBarColor(percent: row.cpuAvg, scheme: scheme),
                                            width: 44,
                                            height: 5
                                        )
                                        Text("\(MetricFormat.percent(row.cpuAvg)) / \(MetricFormat.percent(row.cpuPeak, decimals: 0))")
                                            .font(.system(size: 11.5, design: .monospaced))
                                            .foregroundStyle(.primary)
                                    }
                                    .frame(width: 148, alignment: .trailing)

                                    HStack(spacing: 6) {
                                        MicroMetricBar(
                                            ratio: Double(row.memPeak) / Double(maxMem),
                                            color: LoadTheme.memoryApp(scheme),
                                            width: 36,
                                            height: 5
                                        )
                                        Text("\(MetricFormat.compactMemory(row.memAvg)) / \(MetricFormat.compactMemory(row.memPeak))")
                                            .font(.system(size: 11.5, design: .monospaced))
                                            .foregroundStyle(.secondary)
                                    }
                                    .frame(width: 148, alignment: .trailing)

                                    Text(String(format: "%.0f", row.wakeupsAvg))
                                        .font(.system(size: 11.5, design: .monospaced))
                                        .foregroundStyle(row.wakeupsAvg >= 500 ? LoadTheme.systemCPU(scheme) : .secondary)
                                        .frame(width: 68, alignment: .trailing)

                                    Text(row.diskBytes > 0 ? MetricFormat.memory(row.diskBytes) : "—")
                                        .font(.system(size: 11.5, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                        .frame(width: 78, alignment: .trailing)
                                }
                                .padding(.horizontal, 6)
                                .padding(.vertical, 5)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
        }
    }
}

/// Synchronized 4-track interactive chart supporting 120Hz hover crosshair & drag-to-brush range selection.
/// The 4 spline `Canvas` tracks are strictly isolated from `hover` observation so pointer motion never repaints charts.
struct MultiTrackTimelineCard: View {
    let points: [TimelinePointDTO]
    let incidents: [IncidentDTO]
    let rangePreset: TimeRangePreset
    let brushedRange: Range<Int64>?
    let hover: ChartHoverState
    let onInspect: (Int64) -> Void
    let onBrushCommit: (Range<Int64>?) -> Void

    var body: some View {
        LiquidGlassPanel(padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                TimelineReadoutBar(points: points, rangePreset: rangePreset, hover: hover)

                if points.count < 2 {
                    VStack(spacing: 6) {
                        Image(systemName: "waveform.path.ecg")
                            .font(.system(size: 24))
                            .foregroundStyle(.tertiary)
                        Text(L("Accumulating samples for this timescale…", "正在累积该时间尺度的历史点位…"))
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(.secondary)
                        Text(L(
                            "oskod writes 5s hot samples and rolls up minute & hour tiers; synchronized tracks appear within a few minutes.",
                            "后台每 5 秒写入高频样本，每分钟归档长期数据；几分钟内即可呈现完整多轨曲线。"
                        ))
                            .font(.system(size: 11))
                            .foregroundStyle(.tertiary)
                    }
                    .frame(maxWidth: .infinity)
                    .frame(height: 220)
                } else {
                    TimelineTracksCanvasLayer(points: points, incidents: incidents)
                        .overlay {
                            TimelineOverlayLayer(
                                points: points,
                                brushedRange: brushedRange,
                                hover: hover,
                                onInspect: onInspect,
                                onBrushCommit: onBrushCommit
                            )
                        }

                    timeAxisLabels
                }
            }
        }
    }

    private var timeAxisLabels: some View {
        let count = 5
        let firstTs = points.first?.ts ?? 0
        let lastTs = points.last?.ts ?? firstTs
        return HStack {
            ForEach(0..<count, id: \.self) { idx in
                let frac = Double(idx) / Double(count - 1)
                let ts = firstTs + Int64(Double(lastTs - firstTs) * frac)
                Text(rangePreset == .d7 ? MetricFormat.clockMDHM(ts) : MetricFormat.clockHM(ts))
                    .font(.system(size: 10.5, design: .monospaced))
                    .foregroundStyle(.tertiary)
                if idx < count - 1 { Spacer() }
            }
        }
        .padding(.top, 2)
    }
}

private struct TimelineReadoutBar: View {
    let points: [TimelinePointDTO]
    let rangePreset: TimeRangePreset
    let hover: ChartHoverState

    @Environment(\.colorScheme) private var scheme

    private var hoveredPoint: TimelinePointDTO? {
        guard let idx = hover.hoveredIndex, points.indices.contains(idx) else { return nil }
        return points[idx]
    }

    var body: some View {
        let p = hoveredPoint ?? points.last
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 14) {
                if let p {
                    Text(rangePreset == .d7 ? MetricFormat.clockMDHM(p.ts) : MetricFormat.clockHMS(p.ts))
                        .font(.system(size: 12, weight: .semibold, design: .monospaced))
                        .foregroundStyle(hoveredPoint != nil ? .primary : .secondary)
                        .lineLimit(1)
                        .frame(width: rangePreset == .d7 ? 96 : 68, alignment: .leading)

                    readoutChip("CPU", MetricFormat.percent(p.cpuTotal), LoadTheme.userCPU(scheme))
                    readoutChip(L("Mem", "内存"), MetricFormat.memory(p.memUsed), LoadTheme.memoryApp(scheme))
                    if p.swapUsed > 0 {
                        readoutChip("Swap", MetricFormat.memory(p.swapUsed), LoadTheme.critical(scheme))
                    }
                    if let w = p.powerWatts {
                        readoutChip(L("Power", "功耗"), String(format: "%.1f W", w), LoadTheme.systemCPU(scheme))
                    }
                    if let ct = p.cpuTempC {
                        readoutChip(L("Temp", "温度"), String(format: "%.0f°C", ct), LoadTheme.critical(scheme))
                    }
                    if let g = p.gpuPct {
                        readoutChip("GPU", String(format: "%.0f%%", g), LoadTheme.gpuSlate(scheme))
                    }
                    readoutChip(L("Disk", "磁盘"), MetricFormat.rate(p.diskReadBps + p.diskWriteBps), LoadTheme.userCPU(scheme))
                    readoutChip(L("Net", "网络"), MetricFormat.rate(p.netInBps + p.netOutBps), LoadTheme.memoryApp(scheme))
                } else {
                    Text(L("Historical Timeline", "历史时间轴")).font(.system(size: 12.5, weight: .semibold))
                }
            }
        }
    }

    private func readoutChip(_ label: String, _ value: String, _ color: Color) -> some View {
        HStack(spacing: 4) {
            Circle().fill(color).frame(width: 6, height: 6)
            Text(label).font(.system(size: 11)).foregroundStyle(.secondary).lineLimit(1)
            Text(value).font(.system(size: 11.5, weight: .semibold, design: .monospaced)).lineLimit(1)
        }
        .fixedSize(horizontal: true, vertical: false)
    }
}

/// Pure data-driven 4-track Canvas layer — never observes hover state and caches its Metal texture via `drawingGroup()`.
private struct TimelineTracksCanvasLayer: View {
    let points: [TimelinePointDTO]
    let incidents: [IncidentDTO]

    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let firstTs = points.first?.ts ?? 0
        let lastTs = max(firstTs + 1, points.last?.ts ?? 1)
        let timestamps = points.map(\.ts)
        let gapThreshold = TimelineMath.gapThreshold(for: timestamps)
        let physGiB = max(1.0, Double(points.map(\.memPhysical).max() ?? 1) / 1_073_741_824.0)
        let maxWatts = max(40.0, (points.compactMap(\.powerWatts).max() ?? 40.0) * 1.15)
        let maxIO = max(1_048_576.0, points.map { max($0.diskReadBps + $0.diskWriteBps, $0.netInBps + $0.netOutBps) }.max() ?? 1_048_576.0)
        let peakCpu = points.map(\.cpuTotal).max() ?? 0
        let peakMem = points.map(\.memUsed).max() ?? 0

        VStack(spacing: 10) {
            // Track 1: CPU User + System + Incident bands
            trackBox(title: L("CPU Load", "CPU 负载"), subtitle: L("User / System (%)", "用户 / 系统 (%)"), height: 96) {
                Canvas { ctx, size in
                    drawGrid(ctx: ctx, size: size, labels: ["100%", "50%", "0%"])
                    drawIncidentBands(ctx: ctx, size: size, firstTs: firstTs, lastTs: lastTs)
                    drawSplineSeries(
                        ctx: ctx, size: size,
                        timestamps: timestamps, firstTs: firstTs, lastTs: lastTs, gapThreshold: gapThreshold,
                        values: points.map(\.cpuTotal),
                        maxVal: 100.0,
                        color: LoadTheme.userCPU(scheme),
                        fill: true
                    )
                    drawSplineSeries(
                        ctx: ctx, size: size,
                        timestamps: timestamps, firstTs: firstTs, lastTs: lastTs, gapThreshold: gapThreshold,
                        values: points.map(\.cpuSystem),
                        maxVal: 100.0,
                        color: LoadTheme.systemCPU(scheme),
                        fill: false,
                        lineWidth: 1.3
                    )
                }
            }

            // Track 2: Memory Used + Compressed + Swap
            trackBox(
                title: L("Memory & Swap", "内存与 Swap"),
                subtitle: L(String(format: "Total %.0f GiB", physGiB), String(format: "总量 %.0f GiB", physGiB)),
                height: 82
            ) {
                Canvas { ctx, size in
                    drawGrid(ctx: ctx, size: size, labels: [String(format: "%.0fG", physGiB), String(format: "%.0fG", physGiB / 2), "0"])
                    drawSplineSeries(
                        ctx: ctx, size: size,
                        timestamps: timestamps, firstTs: firstTs, lastTs: lastTs, gapThreshold: gapThreshold,
                        values: points.map { Double($0.memUsed) / 1_073_741_824.0 },
                        maxVal: physGiB,
                        color: LoadTheme.memoryApp(scheme),
                        fill: true
                    )
                    drawSplineSeries(
                        ctx: ctx, size: size,
                        timestamps: timestamps, firstTs: firstTs, lastTs: lastTs, gapThreshold: gapThreshold,
                        values: points.map { Double($0.memCompressed) / 1_073_741_824.0 },
                        maxVal: physGiB,
                        color: LoadTheme.memoryCompressed(scheme),
                        fill: false,
                        lineWidth: 1.25
                    )
                    let swaps = points.map { Double($0.swapUsed) / 1_073_741_824.0 }
                    if (swaps.max() ?? 0) > 0.05 {
                        drawSplineSeries(
                            ctx: ctx, size: size,
                            timestamps: timestamps, firstTs: firstTs, lastTs: lastTs, gapThreshold: gapThreshold,
                            values: swaps,
                            maxVal: physGiB,
                            color: LoadTheme.critical(scheme),
                            fill: false,
                            lineWidth: 1.3,
                            dashed: true
                        )
                    }
                }
            }

            // Track 3: Power Watts & CPU Die Temp °C
            trackBox(
                title: L("Power & Thermal", "功耗与温度"),
                subtitle: L(String(format: "Scale %.0f W · Die 0–100°C", maxWatts), String(format: "功耗上限 %.0f W · 温度 0–100°C", maxWatts)),
                height: 74
            ) {
                Canvas { ctx, size in
                    drawGrid(ctx: ctx, size: size, labels: [String(format: "%.0fW", maxWatts), String(format: "%.0fW", maxWatts / 2), "0"])
                    drawSplineSeries(
                        ctx: ctx, size: size,
                        timestamps: timestamps, firstTs: firstTs, lastTs: lastTs, gapThreshold: gapThreshold,
                        values: points.map { $0.powerWatts ?? 0 },
                        maxVal: maxWatts,
                        color: LoadTheme.systemCPU(scheme),
                        fill: true
                    )
                    let temps = points.map { ($0.cpuTempC ?? 0) / 100.0 * maxWatts }
                    if (temps.max() ?? 0) > 1.0 {
                        drawSplineSeries(
                            ctx: ctx, size: size,
                            timestamps: timestamps, firstTs: firstTs, lastTs: lastTs, gapThreshold: gapThreshold,
                            values: temps,
                            maxVal: maxWatts,
                            color: LoadTheme.critical(scheme),
                            fill: false,
                            lineWidth: 1.35
                        )
                    }
                }
            }

            // Track 4: Disk & Network Throughput
            trackBox(
                title: L("Disk & Network", "磁盘与网络"),
                subtitle: L("Disk / Net · Peak \(MetricFormat.rate(maxIO))", "磁盘 / 网络 · 峰值 \(MetricFormat.rate(maxIO))"),
                height: 72
            ) {
                Canvas { ctx, size in
                    drawGrid(ctx: ctx, size: size, labels: [MetricFormat.rate(maxIO), MetricFormat.rate(maxIO / 2), "0"])
                    drawSplineSeries(
                        ctx: ctx, size: size,
                        timestamps: timestamps, firstTs: firstTs, lastTs: lastTs, gapThreshold: gapThreshold,
                        values: points.map { $0.diskReadBps + $0.diskWriteBps },
                        maxVal: maxIO,
                        color: LoadTheme.userCPU(scheme),
                        fill: true
                    )
                    drawSplineSeries(
                        ctx: ctx, size: size,
                        timestamps: timestamps, firstTs: firstTs, lastTs: lastTs, gapThreshold: gapThreshold,
                        values: points.map { $0.netInBps + $0.netOutBps },
                        maxVal: maxIO,
                        color: LoadTheme.memoryApp(scheme),
                        fill: false,
                        lineWidth: 1.35
                    )
                }
            }
        }
        .drawingGroup()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(L(
            "Synchronized 4-track telemetry chart: \(points.count) samples, peak CPU \(MetricFormat.percent(peakCpu, decimals: 0)), peak memory \(MetricFormat.memory(peakMem)), \(incidents.count) incidents",
            "同步四轨遥测图表：\(points.count) 个样本，CPU 峰值 \(MetricFormat.percent(peakCpu, decimals: 0))，内存峰值 \(MetricFormat.memory(peakMem))，\(incidents.count) 条异常"
        ))
    }

    private func trackBox<Content: View>(
        title: String,
        subtitle: String,
        height: CGFloat,
        @ViewBuilder content: () -> Content
    ) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(title)
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(.primary)
                Text(subtitle)
                    .font(.system(size: 10.5))
                    .foregroundStyle(.tertiary)
                Spacer()
            }
            content()
                .frame(height: height)
                .background(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(Color.primary.opacity(scheme == .dark ? 0.03 : 0.02))
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .strokeBorder(LoadTheme.hairline(scheme), lineWidth: 0.5)
                )
                .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        }
    }

    private func drawGrid(ctx: GraphicsContext, size: CGSize, labels: [String]) {
        let guideColor = Color.primary.opacity(scheme == .dark ? 0.08 : 0.06)
        let fractions: [CGFloat] = [0.16, 0.52, 0.88]
        for (i, frac) in fractions.enumerated() {
            let y = size.height * frac
            var p = Path()
            p.move(to: CGPoint(x: 0, y: y))
            p.addLine(to: CGPoint(x: size.width, y: y))
            ctx.stroke(p, with: .color(guideColor), style: StrokeStyle(lineWidth: 0.6, dash: [3, 3]))
            if i < labels.count {
                let text = Text(labels[i]).font(.system(size: 9.5, design: .monospaced)).foregroundStyle(.tertiary)
                let labelY = (i == 0) ? (y + 7) : (y - 6)
                ctx.draw(text, at: CGPoint(x: size.width - 6, y: labelY), anchor: .trailing)
            }
        }
    }

    private func drawIncidentBands(ctx: GraphicsContext, size: CGSize, firstTs: Int64, lastTs: Int64) {
        let span = max(1.0, Double(lastTs - firstTs))
        for inc in incidents {
            let lo = max(0.0, min(1.0, Double(inc.startTs - firstTs) / span))
            let hi = max(0.0, min(1.0, Double(inc.endTs - firstTs) / span))
            guard hi >= lo else { continue }
            let x = size.width * CGFloat(lo)
            let w = max(4, size.width * CGFloat(hi - lo))
            let tint = inc.isCritical ? LoadTheme.critical(scheme) : LoadTheme.systemCPU(scheme)
            ctx.fill(Path(CGRect(x: x, y: 0, width: w, height: size.height)), with: .color(tint.opacity(0.11)))
            ctx.fill(Path(CGRect(x: x, y: 0, width: w, height: 3)), with: .color(tint.opacity(0.85)))
        }
    }

    private func drawSplineSeries(
        ctx: GraphicsContext,
        size: CGSize,
        timestamps: [Int64],
        firstTs: Int64,
        lastTs: Int64,
        gapThreshold: Int64,
        values: [Double],
        maxVal: Double,
        color: Color,
        fill: Bool,
        lineWidth: CGFloat = 1.7,
        dashed: Bool = false
    ) {
        guard values.count >= 2, values.count == timestamps.count, maxVal > 0 else { return }
        let topPad: CGFloat = 6
        let botPad: CGFloat = 6
        let usableH = max(1, size.height - topPad - botPad)
        let span = max(1.0, Double(lastTs - firstTs))
        let style = dashed
            ? StrokeStyle(lineWidth: lineWidth, lineCap: .round, dash: [5, 3])
            : StrokeStyle(lineWidth: lineWidth, lineCap: .round, lineJoin: .round)

        // Split into contiguous segments on sleep/downtime gaps and map X strictly by timestamp
        // so splines align 1:1 with time axis labels, incident bands, and drag-to-brush selection.
        let segments = TimelineMath.segments(timestamps: timestamps, gapThreshold: gapThreshold)
        for seg in segments {
            let pts: [CGPoint] = seg.map { idx in
                let x = size.width * CGFloat(max(0.0, min(1.0, Double(timestamps[idx] - firstTs) / span)))
                let v = values[idx].isFinite ? values[idx] : 0
                let norm = max(0, min(1, v / maxVal))
                let y = topPad + usableH * CGFloat(1.0 - norm)
                return CGPoint(x: x, y: y)
            }
            if pts.count == 1, let single = pts.first {
                let dot = Path(ellipseIn: CGRect(x: single.x - 1.5, y: single.y - 1.5, width: 3, height: 3))
                ctx.fill(dot, with: .color(color))
                continue
            }
            let line = MonotoneSpline.path(through: pts)
            if fill, let first = pts.first, let last = pts.last {
                var area = line
                area.addLine(to: CGPoint(x: last.x, y: size.height))
                area.addLine(to: CGPoint(x: first.x, y: size.height))
                area.closeSubpath()
                ctx.fill(
                    area,
                    with: .linearGradient(
                        Gradient(colors: [color.opacity(0.24), color.opacity(0.01)]),
                        startPoint: CGPoint(x: 0, y: topPad),
                        endPoint: CGPoint(x: 0, y: size.height)
                    )
                )
            }
            ctx.stroke(line, with: .color(color), style: style)
        }
    }
}

/// Shared timestamp-spacing and gap-segmentation helpers for synchronized timeline and memory charts.
enum TimelineMath {
    static func gapThreshold(for timestamps: [Int64]) -> Int64 {
        guard timestamps.count >= 3 else { return 300 }
        var deltas: [Int64] = []
        deltas.reserveCapacity(timestamps.count - 1)
        for i in 1..<timestamps.count {
            let d = timestamps[i] - timestamps[i - 1]
            if d > 0 { deltas.append(d) }
        }
        guard !deltas.isEmpty else { return 300 }
        deltas.sort()
        let median = deltas[deltas.count / 2]
        return max(180, median * 4)
    }

    static func segments(timestamps: [Int64], gapThreshold: Int64) -> [[Int]] {
        guard !timestamps.isEmpty else { return [] }
        var result: [[Int]] = []
        var current: [Int] = [0]
        for i in 1..<timestamps.count {
            if timestamps[i] - timestamps[i - 1] > gapThreshold {
                result.append(current)
                current = [i]
            } else {
                current.append(i)
            }
        }
        if !current.isEmpty { result.append(current) }
        return result
    }

    static func nearestIndex(in points: [TimelinePointDTO], to targetTs: Int64) -> Int {
        guard points.count > 1 else { return 0 }
        var lo = 0
        var hi = points.count - 1
        while lo < hi {
            let mid = (lo + hi) / 2
            if points[mid].ts < targetTs {
                lo = mid + 1
            } else {
                hi = mid
            }
        }
        if lo == 0 { return 0 }
        let prevDiff = abs(points[lo - 1].ts - targetTs)
        let currDiff = abs(points[lo].ts - targetTs)
        return prevDiff <= currDiff ? (lo - 1) : lo
    }
}

/// Ultra-lightweight pointer overlay (only draws crosshair + brush rectangle at 120Hz).
private struct TimelineOverlayLayer: View {
    let points: [TimelinePointDTO]
    let brushedRange: Range<Int64>?
    let hover: ChartHoverState
    let onInspect: (Int64) -> Void
    let onBrushCommit: (Range<Int64>?) -> Void

    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let firstTs = points.first?.ts ?? 0
        let lastTs = max(firstTs + 1, points.last?.ts ?? 1)

        GeometryReader { geo in
            let width = max(1, geo.size.width)
            ZStack(alignment: .topLeading) {
                Color.clear

                if let band = activeSelectionFractions(firstTs: firstTs, lastTs: lastTs) {
                    let x0 = width * CGFloat(band.lowerBound)
                    let w = max(2, width * CGFloat(band.upperBound - band.lowerBound))
                    Rectangle()
                        .fill(LoadTheme.memoryApp(scheme).opacity(scheme == .dark ? 0.16 : 0.12))
                        .overlay(
                            HStack {
                                Rectangle().fill(LoadTheme.memoryApp(scheme).opacity(0.65)).frame(width: 1.25)
                                Spacer()
                                Rectangle().fill(LoadTheme.memoryApp(scheme).opacity(0.65)).frame(width: 1.25)
                            }
                        )
                        .frame(width: w, height: geo.size.height)
                        .offset(x: x0)
                        .allowsHitTesting(false)
                }

                if let idx = hover.hoveredIndex, points.indices.contains(idx), points.count > 1 {
                    let span = max(1.0, Double(lastTs - firstTs))
                    let frac = max(0.0, min(1.0, Double(points[idx].ts - firstTs) / span))
                    let x = width * CGFloat(frac)
                    Rectangle()
                        .fill(Color.primary.opacity(0.35))
                        .frame(width: 1, height: geo.size.height)
                        .offset(x: x)
                        .allowsHitTesting(false)
                }
            }
            .contentShape(Rectangle())
            .onContinuousHover { phase in
                switch phase {
                case .active(let loc):
                    let frac = max(0, min(1, Double(loc.x / width)))
                    let targetTs = firstTs + Int64((frac * Double(lastTs - firstTs)).rounded())
                    let nextIdx = TimelineMath.nearestIndex(in: points, to: targetTs)
                    if hover.hoveredIndex != nextIdx {
                        hover.hoveredIndex = nextIdx
                    }
                case .ended:
                    if hover.hoveredIndex != nil {
                        hover.hoveredIndex = nil
                    }
                }
            }
            .gesture(
                DragGesture(minimumDistance: 6)
                    .onChanged { val in
                        let startF = max(0, min(1, Double(val.startLocation.x / width)))
                        let curF = max(0, min(1, Double(val.location.x / width)))
                        hover.dragStartFraction = startF
                        hover.dragCurrentFraction = curF
                        let targetTs = firstTs + Int64((curF * Double(lastTs - firstTs)).rounded())
                        hover.hoveredIndex = TimelineMath.nearestIndex(in: points, to: targetTs)
                    }
                    .onEnded { val in
                        let startF = max(0, min(1, Double(val.startLocation.x / width)))
                        let endF = max(0, min(1, Double(val.location.x / width)))
                        hover.dragStartFraction = nil
                        hover.dragCurrentFraction = nil
                        let lo = min(startF, endF)
                        let hi = max(startF, endF)
                        if hi - lo < 0.015 {
                            onBrushCommit(nil)
                        } else {
                            let span = Double(lastTs - firstTs)
                            let t0 = firstTs + Int64((lo * span).rounded())
                            let t1 = firstTs + Int64((hi * span).rounded())
                            onBrushCommit(t0..<max(t0 + 1, t1))
                        }
                    }
                    .exclusively(before: SpatialTapGesture().onEnded { tap in
                        // Preserve the actual requested second, even inside a recording gap.
                        let fraction = max(0, min(1, Double(tap.location.x / width)))
                        onInspect(firstTs + Int64((fraction * Double(lastTs - firstTs)).rounded()))
                    })
            )
        }
    }

    private func activeSelectionFractions(firstTs: Int64, lastTs: Int64) -> ClosedRange<Double>? {
        if let s = hover.dragStartFraction, let c = hover.dragCurrentFraction {
            return min(s, c)...max(s, c)
        }
        guard let b = brushedRange else { return nil }
        let span = max(1.0, Double(lastTs - firstTs))
        let lo = max(0.0, min(1.0, Double(b.lowerBound - firstTs) / span))
        let hi = max(0.0, min(1.0, Double(b.upperBound - firstTs) / span))
        guard hi > lo else { return nil }
        return lo...hi
    }
}
