import SwiftUI

struct SiliconView: View {
    @Bindable var store: WorkbenchStore
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        ScrollView {
            GlassEffectContainer(spacing: 12) {
                VStack(alignment: .leading, spacing: 14) {
                    perCoreClusterCard

                    HStack(alignment: .top, spacing: 12) {
                        gpuCockpitCard
                            .frame(maxWidth: .infinity)
                        thermalAndFansCard
                            .frame(maxWidth: .infinity)
                    }
                }
            }
            .padding(.horizontal, 18)
            .padding(.bottom, 18)
            .padding(.top, 6)
        }
        .softTopScrollEdge()
        .safeAreaInset(edge: .top, spacing: 0) {
            siliconGlassDeck
                .padding(.horizontal, 18)
                .padding(.top, 10)
                .padding(.bottom, 8)
        }
    }

    private var siliconGlassDeck: some View {
        let hw = store.liveSnapshot?.hardware
        let host = store.liveSnapshot?.host
        return GlassEffectContainer(spacing: 8) {
            HStack(spacing: 8) {
                HStack(spacing: 8) {
                    Image(systemName: "cpu.fill")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(LoadTheme.userCPU(scheme))
                    Text(hw?.chipName ?? "Apple Silicon")
                        .font(.system(size: 13, weight: .bold))
                    if let model = hw?.modelId {
                        Text(model)
                            .font(.system(size: 10.5, design: .monospaced))
                            .foregroundStyle(.secondary)
                    }
                    if let hw {
                        Text("·").foregroundStyle(.tertiary)
                        Text("\(hw.cpuCoresEfficiency)E+\(hw.cpuCoresPerformance)P · \(hw.gpuCores) GPU · \(MetricFormat.memory(hw.memPhysicalBytes))")
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(.secondary)
                    }
                }
                .padding(.horizontal, 13)
                .padding(.vertical, 6)
                .glassEffect(.regular, in: Capsule())

                Spacer(minLength: 4)

                if let ct = host?.cpuTempC {
                    GlassMetricLens(
                        label: "CPU",
                        value: String(format: "%.1f°C", ct),
                        dotColor: ct >= 82 ? LoadTheme.critical(scheme) : LoadTheme.userCPU(scheme)
                    )
                }

                GlassSegmentedControl(
                    items: MemoryWindowPreset.allCases,
                    selection: Binding(
                        get: { store.ioWindow },
                        set: { store.selectIoWindow($0) }
                    ),
                    label: \.label
                )
            }
        }
    }

    // MARK: - E-Cluster & P-Cluster Full Per-Core Cockpit

    private var perCoreClusterCard: some View {
        let host = store.liveSnapshot?.host
        let cores = host?.perCore ?? []
        let eCores = cores.filter(\.isEfficiency)
        let pCores = cores.filter { !$0.isEfficiency }

        return LiquidGlassPanel(padding: 16, tint: LoadTheme.userCPU(scheme)) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .firstTextBaseline) {
                    Label(L("Per-Core Load", "核心负载"), systemImage: "square.grid.3x3.topleft.filled")
                        .font(.system(size: 13, weight: .semibold))
                    Spacer()
                    if let h = host {
                        HStack(spacing: 12) {
                            legendChip(L("User \(MetricFormat.percent(h.cpuUser))", "用户态 \(MetricFormat.percent(h.cpuUser))"), LoadTheme.userCPU(scheme))
                            legendChip(L("System \(MetricFormat.percent(h.cpuSystem))", "系统内核 \(MetricFormat.percent(h.cpuSystem))"), LoadTheme.systemCPU(scheme))
                            Text(String(format: "Load %.2f / %.2f / %.2f", h.load1m, h.load5m, h.load15m))
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundStyle(.secondary)
                        }
                    }
                }

                if cores.isEmpty {
                    Text(L("Waiting for per-core samples…", "等待每核采样数据…"))
                        .font(.system(size: 12))
                        .foregroundStyle(.tertiary)
                        .frame(maxWidth: .infinity, minHeight: 110)
                } else {
                    let eRatio: CGFloat = {
                        guard !eCores.isEmpty, !pCores.isEmpty else { return 1.0 }
                        let eff = CGFloat(eCores.count)
                        let perf = CGFloat(min(pCores.count, 12))
                        return max(0.22, min(0.45, eff / (eff + perf)))
                    }()
                    GeometryReader { geo in
                        let availW = max(200, geo.size.width - (eCores.isEmpty || pCores.isEmpty ? 0 : 14))
                        HStack(alignment: .top, spacing: 14) {
                            if !eCores.isEmpty {
                                clusterBox(
                                    title: L("Efficiency", "能效核"),
                                    subtitle: L(
                                        "Avg \(MetricFormat.percent(host?.efficiencyClusterAvg, decimals: 0))",
                                        "均值 \(MetricFormat.percent(host?.efficiencyClusterAvg, decimals: 0))"
                                    ),
                                    cores: eCores,
                                    labelPrefix: "E",
                                    primaryColor: LoadTheme.efficiencyCore(scheme)
                                )
                                .frame(width: pCores.isEmpty ? availW : max(172, availW * eRatio))
                            }

                            if !pCores.isEmpty {
                                clusterBox(
                                    title: L("Performance", "性能核"),
                                    subtitle: L(
                                        "\(pCores.count) cores · Avg \(MetricFormat.percent(host?.performanceClusterAvg, decimals: 0))",
                                        "\(pCores.count) 核 · 均值 \(MetricFormat.percent(host?.performanceClusterAvg, decimals: 0))"
                                    ),
                                    cores: pCores,
                                    labelPrefix: "P",
                                    primaryColor: LoadTheme.userCPU(scheme)
                                )
                                .frame(maxWidth: .infinity)
                            }
                        }
                    }
                    .frame(height: pCores.count > 12 ? 320 : 190)
                }
            }
        }
    }

    private func clusterBox(
        title: String,
        subtitle: String,
        cores: [CoreLoadDTO],
        labelPrefix: String,
        primaryColor: Color
    ) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(title)
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(.primary)
                    .lineLimit(1)
                Spacer(minLength: 4)
                Text(subtitle)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }

            let rows: [[(Int, CoreLoadDTO)]] = {
                let indexed = Array(cores.enumerated())
                if indexed.count <= 12 { return [indexed] }
                let split = (indexed.count + 1) / 2
                return [Array(indexed.prefix(split)), Array(indexed.dropFirst(split))]
            }()
            let barHeight: CGFloat = rows.count > 1 ? 82 : 108

            VStack(spacing: 10) {
                ForEach(0..<rows.count, id: \.self) { rowIdx in
                    HStack(alignment: .bottom, spacing: cores.count > 8 ? 5 : 8) {
                        ForEach(rows[rowIdx], id: \.1.id) { localIdx, core in
                            let userRatio = max(0, min(1, core.user / 100.0))
                            let sysRatio = max(0, min(1 - userRatio, core.system / 100.0))
                            let isHot = core.total >= 85.0

                            VStack(spacing: 5) {
                                Text("\(Int(core.total.rounded()))%")
                                    .font(.system(size: cores.count > 8 ? 9.5 : 10.5, weight: isHot ? .bold : .medium, design: .monospaced))
                                    .foregroundStyle(isHot ? LoadTheme.systemCPU(scheme) : .secondary)
                                    .lineLimit(1)
                                    .minimumScaleFactor(0.8)

                                GeometryReader { geo in
                                    let h = geo.size.height
                                    ZStack(alignment: .bottom) {
                                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                                            .fill(Color.primary.opacity(scheme == .dark ? 0.07 : 0.055))

                                        VStack(spacing: 0) {
                                            Spacer(minLength: 0)
                                            if sysRatio > 0.005 {
                                                Rectangle()
                                                    .fill(LoadTheme.systemCPU(scheme))
                                                    .frame(height: max(2, h * sysRatio))
                                            }
                                            if userRatio > 0.005 {
                                                Rectangle()
                                                    .fill(primaryColor)
                                                    .frame(height: max(2, h * userRatio))
                                            }
                                        }
                                        .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                                    }
                                }
                                .frame(height: barHeight)

                                Text("\(labelPrefix)\(localIdx)")
                                    .font(.system(size: 10, weight: .semibold, design: .monospaced))
                                    .foregroundStyle(.tertiary)
                                    .lineLimit(1)
                            }
                            .frame(maxWidth: .infinity)
                        }
                    }
                }
            }
        }
        .padding(12)
        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.035 : 0.022)))
        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(LoadTheme.hairline(scheme), lineWidth: 0.5))
    }

    // MARK: - 32-Core GPU Cockpit

    private var gpuCockpitCard: some View {
        let hw = store.liveSnapshot?.hardware
        let host = store.liveSnapshot?.host
        let gpuSeries = store.ioTimeline.compactMap(\.gpuPct)
        let gpuTitle = (hw?.gpuCores ?? 0) > 0
            ? L("GPU · \(hw!.gpuCores)-core", "GPU · \(hw!.gpuCores) 核")
            : "GPU"

        return LiquidGlassPanel(padding: 16, tint: LoadTheme.memoryApp(scheme)) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Label(gpuTitle, systemImage: "cube.transparent")
                        .font(.system(size: 12.5, weight: .semibold))
                    Spacer()
                    if let gt = host?.gpuTempC {
                        Text(String(format: "GPU Die %.1f°C", gt))
                            .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                            .foregroundStyle(gt >= 80 ? LoadTheme.critical(scheme) : .secondary)
                    }
                }

                HStack(alignment: .lastTextBaseline, spacing: 10) {
                    Text(host?.gpuPct.map { String(format: "%.0f%%", $0) } ?? "—")
                        .font(.system(size: 30, weight: .bold, design: .rounded))
                        .monospacedDigit()
                        .contentTransition(.numericText())
                    VStack(alignment: .leading, spacing: 1) {
                        Text(L("In-use VRAM \(MetricFormat.memory(host?.gpuMem))", "活跃显存 \(MetricFormat.memory(host?.gpuMem))"))
                            .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                        if let alloc = host?.gpuAllocMem {
                            Text(L("Allocated \(MetricFormat.memory(alloc))", "已分配系统显存 \(MetricFormat.memory(alloc))"))
                                .font(.system(size: 10.5, design: .monospaced))
                                .foregroundStyle(.tertiary)
                        }
                    }
                    Spacer()
                }

                // 3-Pipeline Breakdown
                VStack(spacing: 8) {
                    pipelineBar(L("Device Utilization", "整体占用"), pct: host?.gpuPct ?? 0, color: LoadTheme.memoryApp(scheme))
                    pipelineBar(L("Renderer", "渲染"), pct: host?.gpuRendererPct ?? 0, color: LoadTheme.userCPU(scheme))
                    pipelineBar(L("Tiler", "几何分块"), pct: host?.gpuTilerPct ?? 0, color: LoadTheme.memoryCompressed(scheme))
                }

                VStack(alignment: .leading, spacing: 4) {
                    Text(L("GPU Utilization · Last \(store.ioWindow.label)", "近 \(store.ioWindow.label) GPU 利用率趋势"))
                        .font(.system(size: 10.5))
                        .foregroundStyle(.tertiary)
                    MiniSparkline(values: gpuSeries, minVal: 0, maxVal: 100, color: LoadTheme.memoryApp(scheme))
                        .frame(height: 62)
                        .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.03 : 0.02)))
                        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                }
            }
        }
    }

    private func pipelineBar(_ label: String, pct: Double, color: Color) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(label).font(.system(size: 11.5)).foregroundStyle(.secondary)
                Spacer()
                Text(String(format: "%.0f%%", pct))
                    .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
            }
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    Capsule(style: .continuous).fill(Color.primary.opacity(0.07))
                    Capsule(style: .continuous)
                        .fill(color)
                        .frame(width: max(4, geo.size.width * min(1, max(0, pct / 100.0))))
                }
            }
            .frame(height: 6)
        }
    }

    // MARK: - 4-Zone Thermal & Dual Fans

    private var thermalAndFansCard: some View {
        let host = store.liveSnapshot?.host
        let cpuTemps = store.ioTimeline.compactMap(\.cpuTempC)

        return LiquidGlassPanel(padding: 16, tint: LoadTheme.systemCPU(scheme)) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Label(L("Thermals & Fans", "温度与风扇"), systemImage: "thermometer.medium")
                        .font(.system(size: 12.5, weight: .semibold))
                    Spacer()
                    if let h = host {
                        Text(L("State: \(h.thermalLabel)", "温控：\(h.thermalLabel)"))
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(h.thermalLevel >= 2 ? LoadTheme.critical(scheme) : .secondary)
                    }
                }

                // 4 Thermal Zone Tiles
                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                    thermalTile(
                        "CPU",
                        temp: host?.cpuTempC,
                        sub: host?.cpuTempPeakC.map { L(String(format: "Peak %.1f°C", $0), String(format: "峰值 %.1f°C", $0)) }
                    )
                    thermalTile("GPU", temp: host?.gpuTempC, sub: nil)
                    thermalTile("SSD", temp: host?.ssdTempC, sub: nil)
                    thermalTile(L("Battery", "电池"), temp: host?.batteryTempC, sub: nil)
                }

                // Dual Fan RPM bars
                if let fans = host?.fans, !fans.isEmpty {
                    VStack(spacing: 8) {
                        ForEach(fans) { fan in
                            VStack(alignment: .leading, spacing: 4) {
                                HStack {
                                    Label(fan.localizedName, systemImage: "fanblades.fill")
                                        .font(.system(size: 11.5, weight: .medium))
                                        .foregroundStyle(.secondary)
                                    Spacer()
                                    Text("\(Int(fan.rpm.rounded())) / \(Int(fan.maxRpm.rounded())) RPM")
                                        .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                                    Text("(\(Int((fan.ratio * 100).rounded()))%)")
                                        .font(.system(size: 10.5, design: .monospaced))
                                        .foregroundStyle(.tertiary)
                                }
                                GeometryReader { geo in
                                    ZStack(alignment: .leading) {
                                        Capsule(style: .continuous).fill(Color.primary.opacity(0.07))
                                        Capsule(style: .continuous)
                                            .fill(fan.ratio >= 0.7 ? LoadTheme.systemCPU(scheme) : LoadTheme.efficiencyCore(scheme))
                                            .frame(width: max(4, geo.size.width * fan.ratio))
                                    }
                                }
                                .frame(height: 6)
                            }
                        }
                    }
                }

                // CPU Temp history curve
                VStack(alignment: .leading, spacing: 4) {
                    HStack {
                        Text(L("CPU Die Temp · Last \(store.ioWindow.label)", "近 \(store.ioWindow.label) CPU Die 温度走势"))
                            .font(.system(size: 10.5))
                            .foregroundStyle(.tertiary)
                        Spacer()
                        if let pk = store.ioWindowTotals.peakCpuTempC {
                            Text(L(String(format: "Window Peak %.1f°C", pk), String(format: "区间峰值 %.1f°C", pk)))
                                .font(.system(size: 10.5, design: .monospaced))
                                .foregroundStyle(.secondary)
                        }
                    }
                    MiniSparkline(values: cpuTemps, minVal: 30, maxVal: 105, color: LoadTheme.systemCPU(scheme))
                        .frame(height: 54)
                        .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.03 : 0.02)))
                        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                }
            }
        }
    }

    private func thermalTile(_ title: String, temp: Double?, sub: String?) -> some View {
        let color: Color = {
            guard let t = temp else { return .secondary }
            if t >= 85 { return LoadTheme.critical(scheme) }
            if t >= 70 { return LoadTheme.systemCPU(scheme) }
            return LoadTheme.userCPU(scheme)
        }()
        return VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 4) {
                Circle().fill(color).frame(width: 6, height: 6)
                Text(title).font(.system(size: 10.5)).foregroundStyle(.secondary)
            }
            HStack(alignment: .lastTextBaseline, spacing: 6) {
                Text(temp.map { String(format: "%.1f°C", $0) } ?? "—")
                    .font(.system(size: 17, weight: .bold, design: .monospaced))
                    .foregroundStyle(temp != nil && temp! >= 85 ? LoadTheme.critical(scheme) : .primary)
                if let sub {
                    Text(sub)
                        .font(.system(size: 10))
                        .foregroundStyle(.tertiary)
                        .lineLimit(1)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(10)
        .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.04 : 0.025)))
    }

    private func legendChip(_ label: String, _ color: Color) -> some View {
        HStack(spacing: 4) {
            Circle().fill(color).frame(width: 6, height: 6)
            Text(label).font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary)
        }
    }
}
