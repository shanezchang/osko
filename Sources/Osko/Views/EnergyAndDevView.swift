import SwiftUI

struct EnergyAndDevView: View {
    @Bindable var store: WorkbenchStore
    @Environment(\.colorScheme) private var scheme

    private let runtimeFilters: [(id: String, label: String)] = [
        ("all", "全部"),
        ("listening", "仅监听端口"),
        ("python", "Python"),
        ("node", "Node"),
        ("rust", "Rust"),
        ("docker", "Docker"),
        ("lsp", "LSP"),
        ("tunnel", "SSH 隧道"),
        ("server", "其他服务")
    ]

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                // Top Row: Batched Liquid Glass Power & Wakeups Hero Cards
                GlassEffectContainer(spacing: 12) {
                    HStack(alignment: .top, spacing: 12) {
                        powerAndBatteryCard
                            .frame(width: 340)
                        wakeupsCard
                            .frame(maxWidth: .infinity)
                    }
                }

                // Bottom: Local Dev Services & Listening Ports
                devServicesCard
            }
            .padding(.horizontal, 18)
            .padding(.bottom, 18)
            .padding(.top, 6)
        }
        .softTopScrollEdge()
        .safeAreaInset(edge: .top, spacing: 0) {
            energyGlassDeck
                .padding(.horizontal, 18)
                .padding(.top, 10)
                .padding(.bottom, 8)
        }
    }

    private var energyGlassDeck: some View {
        let host = store.liveSnapshot?.host
        let hw = store.liveSnapshot?.hardware
        let portCount = store.liveSnapshot?.devServices.filter { !$0.ports.isEmpty }.count ?? 0
        return GlassEffectContainer(spacing: 8) {
            HStack(spacing: 8) {
                if let w = host?.powerWatts {
                    GlassMetricLens(
                        label: "实时功耗",
                        value: String(format: "%.1f W", w),
                        dotColor: LoadTheme.systemCPU(scheme),
                        tint: LoadTheme.systemCPU(scheme)
                    )
                }
                if let aw = hw?.adapterWatts {
                    GlassStatusPill(
                        text: "\(aw)W 适配器",
                        icon: "powerplug.fill",
                        tint: LoadTheme.userCPU(scheme),
                        foreground: LoadTheme.userCPU(scheme)
                    )
                }
                if let batt = host?.batteryPct {
                    GlassMetricLens(
                        label: "电池",
                        value: String(format: "%.0f%%", batt),
                        icon: "battery.100percent"
                    )
                }
                Spacer(minLength: 4)
                GlassMetricLens(
                    label: "监听端口",
                    value: "\(portCount) 个进程",
                    dotColor: LoadTheme.memoryApp(scheme)
                )
            }
        }
    }

    private var powerAndBatteryCard: some View {
        let host = store.liveSnapshot?.host
        let hw = store.liveSnapshot?.hardware
        let powerSeries = store.overviewTimeline15m.compactMap(\.powerWatts)
        let tot24 = store.windowTotals24h
        return LiquidGlassPanel(padding: 16, tint: LoadTheme.systemCPU(scheme)) {
            VStack(alignment: .leading, spacing: 11) {
                HStack {
                    Label("功耗与电池", systemImage: "bolt.batteryblock")
                        .font(.system(size: 12.5, weight: .semibold))
                    Spacer()
                    if let aw = hw?.adapterWatts {
                        SubtleStatusPill(
                            text: "\(aw)W 适配器",
                            tint: LoadTheme.userCPU(scheme)
                        )
                    }
                }

                HStack(alignment: .lastTextBaseline, spacing: 8) {
                    Text(host?.powerWatts.map { String(format: "%.1f W", $0) } ?? "—")
                        .font(.system(size: 30, weight: .bold, design: .rounded))
                        .monospacedDigit()
                        .contentTransition(.numericText())
                    VStack(alignment: .leading, spacing: 1) {
                        Text("实时功耗")
                            .font(.system(size: 11))
                            .foregroundStyle(.secondary)
                        if let dc = host?.dcInWatts {
                            Text(String(format: "DC 输入 %.1f W", dc))
                                .font(.system(size: 10.5, design: .monospaced))
                                .foregroundStyle(.tertiary)
                        }
                    }
                    Spacer()
                }

                MiniSparkline(
                    values: powerSeries,
                    minVal: 0,
                    maxVal: max(45, (powerSeries.max() ?? 45) * 1.15),
                    color: LoadTheme.systemCPU(scheme)
                )
                .frame(height: 50)
                .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.03 : 0.02)))
                .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))

                Divider()

                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 9) {
                    metricPair(
                        "电量与供电",
                        host?.batteryPct.map { pct in
                            let mode = (host?.charging == true) ? "充电中" : ((host?.externalPower == true) ? "电源" : "电池")
                            return String(format: "%.0f%% · %@", pct, mode)
                        } ?? "—"
                    )
                    metricPair("电池健康度", host?.batteryHealthPct.map { String(format: "%.1f%%", $0) } ?? "—")
                    metricPair("电池温度", host?.batteryTempC.map { String(format: "%.1f °C", $0) } ?? (host?.thermalLabel ?? "—"))
                    metricPair(
                        "电池循环",
                        host?.batteryCycles.map { cyc in
                            if let d = host?.batteryDesignCycles { return "\(cyc) / \(d) 次" }
                            return "\(cyc) 次"
                        } ?? "—"
                    )
                    metricPair("近 24h 估算耗电", tot24.energyWh > 0.05 ? String(format: "%.1f Wh", tot24.energyWh) : "累积中")
                    metricPair("近 24h 峰值功耗", tot24.peakPowerWatts.map { String(format: "%.1f W", $0) } ?? "—")
                }
            }
        }
    }

    private func metricPair(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.system(size: 10.5)).foregroundStyle(.tertiary)
            Text(value).font(.system(size: 12.5, weight: .semibold, design: .monospaced))
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var wakeupsCard: some View {
        let topWk = store.topWakeupGroups
        let maxWk = max(100.0, topWk.map(\.wakeupsPerSec).max() ?? 100.0)
        return LiquidGlassPanel(padding: 16) {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Label("高频唤醒", systemImage: "alarm")
                        .font(.system(size: 12.5, weight: .semibold))
                    Spacer()
                    Text("次/秒 · 影响休眠与续航")
                        .font(.system(size: 11))
                        .foregroundStyle(.tertiary)
                }

                if topWk.isEmpty {
                    Text("当前无高唤醒后台进程。")
                        .font(.system(size: 12))
                        .foregroundStyle(.tertiary)
                        .padding(.vertical, 20)
                } else {
                    VStack(spacing: 5) {
                        ForEach(topWk.prefix(8)) { g in
                            Button {
                                store.inspectApp(key: g.key)
                            } label: {
                                HStack(spacing: 10) {
                                    AppIconView(bundlePath: g.bundlePath, category: g.category, size: 19)
                                    Text(g.name)
                                        .font(.system(size: 12.5, weight: .medium))
                                        .foregroundStyle(.primary)
                                        .lineLimit(1)
                                        .frame(maxWidth: .infinity, alignment: .leading)

                                    MicroMetricBar(
                                        ratio: g.wakeupsPerSec / maxWk,
                                        color: g.wakeupsPerSec >= 600 ? LoadTheme.critical(scheme) : LoadTheme.systemCPU(scheme),
                                        width: 84,
                                        height: 5
                                    )
                                    Text(String(format: "%.0f /s", g.wakeupsPerSec))
                                        .font(.system(size: 12, weight: .semibold, design: .monospaced))
                                        .foregroundStyle(g.wakeupsPerSec >= 600 ? LoadTheme.critical(scheme) : .primary)
                                        .frame(width: 72, alignment: .trailing)
                                    Text(MetricFormat.percent(g.cpu30s))
                                        .font(.system(size: 11.5, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                        .frame(width: 52, alignment: .trailing)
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

    private var devServicesCard: some View {
        let services = store.filteredDevServices
        return WorkbenchCard(padding: 16) {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Label("本地服务与端口（\(services.count)）", systemImage: "terminal")
                        .font(.system(size: 12.5, weight: .semibold))
                    Spacer()
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 4) {
                            ForEach(runtimeFilters, id: \.id) { f in
                                let active = store.devRuntimeFilter == f.id
                                Button {
                                    store.devRuntimeFilter = f.id
                                } label: {
                                    Text(f.label)
                                        .font(.system(size: 11, weight: active ? .semibold : .regular))
                                        .foregroundStyle(active ? .primary : .secondary)
                                        .padding(.horizontal, 9)
                                        .padding(.vertical, 3.5)
                                        .background(Capsule().fill(active ? LoadTheme.selectionFill(scheme) : Color.clear))
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                }

                if services.isEmpty {
                    Text("当前筛选条件下未检测到活跃开发进程或监听端口。")
                        .font(.system(size: 12))
                        .foregroundStyle(.tertiary)
                        .padding(.vertical, 16)
                } else {
                    HStack(spacing: 10) {
                        Text("类型").frame(width: 60, alignment: .leading)
                        Text("进程").frame(width: 155, alignment: .leading)
                        Text("监听端口").frame(width: 138, alignment: .leading)
                        Text("工作目录").frame(maxWidth: .infinity, alignment: .leading)
                        Text("内存").frame(width: 78, alignment: .trailing)
                        Text("操作").frame(width: 68, alignment: .trailing)
                    }
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(.tertiary)
                    .padding(.horizontal, 6)

                    Divider()

                    VStack(spacing: 4) {
                        ForEach(services) { svc in
                            HStack(spacing: 10) {
                                Text(svc.runtime.uppercased())
                                    .font(.system(size: 10, weight: .semibold, design: .monospaced))
                                    .foregroundStyle(LoadTheme.runtimeTint(svc.runtime, scheme: scheme))
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 2)
                                    .background(
                                        RoundedRectangle(cornerRadius: 5, style: .continuous)
                                            .fill(LoadTheme.runtimeTint(svc.runtime, scheme: scheme).opacity(0.13))
                                    )
                                    .frame(width: 60, alignment: .leading)

                                VStack(alignment: .leading, spacing: 1) {
                                    Text(svc.name)
                                        .font(.system(size: 12, weight: .medium))
                                        .lineLimit(1)
                                    Text("PID \(MetricFormat.pid(svc.pid))")
                                        .font(.system(size: 10, design: .monospaced))
                                        .foregroundStyle(.tertiary)
                                }
                                .frame(width: 155, alignment: .leading)

                                Group {
                                    if svc.ports.isEmpty {
                                        Text("—")
                                            .font(.system(size: 11, design: .monospaced))
                                            .foregroundStyle(.tertiary)
                                    } else {
                                        let shown = svc.ports.prefix(2).map { ":\(String($0))" }.joined(separator: " ")
                                        let suffix = svc.ports.count > 2 ? " +\(svc.ports.count - 2)" : ""
                                        Text(shown + suffix)
                                            .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                                            .foregroundStyle(LoadTheme.memoryApp(scheme))
                                            .lineLimit(1)
                                    }
                                }
                                .frame(width: 138, alignment: .leading)

                                HStack(spacing: 4) {
                                    Text(svc.shortCwd)
                                        .font(.system(size: 11, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                        .lineLimit(1)
                                        .truncationMode(.middle)
                                    if let cwd = svc.cwd, cwd != "/" {
                                        Button {
                                            ProcessActions.revealInFinder(path: cwd)
                                        } label: {
                                            Image(systemName: "arrow.up.forward.square")
                                                .font(.system(size: 10.5))
                                                .foregroundStyle(.tertiary)
                                        }
                                        .buttonStyle(.plain)
                                        .help("在 Finder 中打开工作目录")
                                    }
                                }
                                .frame(maxWidth: .infinity, alignment: .leading)

                                Text(MetricFormat.memory(svc.memBytes))
                                    .font(.system(size: 11.5, design: .monospaced))
                                    .foregroundStyle(.primary)
                                    .frame(width: 78, alignment: .trailing)

                                Button {
                                    store.terminateProcess(pid: svc.pid, uid: getuid(), name: svc.name, force: false)
                                } label: {
                                    Text("停止")
                                        .font(.system(size: 11, weight: .medium))
                                        .foregroundStyle(.secondary)
                                        .padding(.horizontal, 9)
                                        .padding(.vertical, 3)
                                        .background(Capsule().fill(Color.primary.opacity(scheme == .dark ? 0.08 : 0.05)))
                                        .overlay(Capsule().strokeBorder(LoadTheme.hairline(scheme), lineWidth: 0.6))
                                }
                                .buttonStyle(.plain)
                                .frame(width: 68, alignment: .trailing)
                            }
                            .padding(.horizontal, 6)
                            .padding(.vertical, 5)
                        }
                    }
                }
            }
        }
    }
}
