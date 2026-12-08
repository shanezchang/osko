import AppKit
import SwiftUI

enum MenuBarDisplayMode: String, CaseIterable, Identifiable {
    case compact
    case full
    case thermalPower
    case iconOnly

    var id: String { rawValue }

    var label: String {
        switch self {
        case .compact: return "精简"
        case .full: return "全指标"
        case .thermalPower: return "温功"
        case .iconOnly: return "图标"
        }
    }
}

struct MenuBarLabelView: View {
    let store: WorkbenchStore
    @AppStorage("osko.menuBarMode") private var modeRaw: String = MenuBarDisplayMode.compact.rawValue

    private var mode: MenuBarDisplayMode {
        MenuBarDisplayMode(rawValue: modeRaw) ?? .compact
    }

    var body: some View {
        HStack(spacing: 4) {
            Image(systemName: "waveform.path.ecg")
                .symbolRenderingMode(.hierarchical)

            if mode != .iconOnly, let text = readoutText {
                Text(text)
                    .monospacedDigit()
            }
        }
        .task {
            store.start()
        }
    }

    private var readoutText: String? {
        guard let host = store.liveSnapshot?.host else { return nil }
        let cpu = "\(Int(host.cpuTotal.rounded()))%"
        let temp = host.cpuTempC.map { "\(Int($0.rounded()))°" }
        let watts = host.powerWatts.map { String(format: "%.0fW", $0) }

        switch mode {
        case .compact:
            if let temp { return "\(cpu) · \(temp)" }
            return cpu
        case .full:
            return [cpu, temp, watts].compactMap { $0 }.joined(separator: " · ")
        case .thermalPower:
            let parts = [temp, watts].compactMap { $0 }
            return parts.isEmpty ? cpu : parts.joined(separator: " · ")
        case .iconOnly:
            return nil
        }
    }
}

struct MenuBarPopoverView: View {
    let store: WorkbenchStore
    let openMainWindow: () -> Void

    @Environment(\.colorScheme) private var scheme
    @Environment(\.dismiss) private var dismiss
    @AppStorage("osko.menuBarMode") private var modeRaw: String = MenuBarDisplayMode.compact.rawValue

    private var modeBinding: Binding<MenuBarDisplayMode> {
        Binding(
            get: { MenuBarDisplayMode(rawValue: modeRaw) ?? .compact },
            set: { modeRaw = $0.rawValue }
        )
    }

    var body: some View {
        let host = store.liveSnapshot?.host
        let hw = store.liveSnapshot?.hardware
        let topApps = Array((store.liveSnapshot?.groups ?? []).prefix(3))
        let latestInc = store.recentIncidents24h.first

        VStack(alignment: .leading, spacing: 12) {
            // Header
            HStack(spacing: 8) {
                Circle()
                    .fill(store.daemonConnected ? LoadTheme.userCPU(scheme) : LoadTheme.systemCPU(scheme))
                    .frame(width: 7, height: 7)
                Text("Osko")
                    .font(.system(size: 13.5, weight: .bold))
                if let chip = hw?.chipName {
                    Text(chip)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                Spacer()
                Button {
                    openSection(.overview)
                } label: {
                    Image(systemName: "arrow.up.forward.app")
                        .font(.system(size: 12, weight: .semibold))
                }
                .buttonStyle(.glass)
                .controlSize(.small)
                .help("打开 Osko 主窗口")
            }

            // 2x2 Batched Liquid Glass Quick Vitals
            GlassEffectContainer(spacing: 8) {
                VStack(spacing: 8) {
                    HStack(spacing: 8) {
                        metricTile(
                            title: "CPU",
                            icon: "cpu",
                            value: MetricFormat.percent(host?.cpuTotal, decimals: 0),
                            sub: host.map { "E \(Int($0.efficiencyClusterAvg.rounded()))% · P \(Int($0.performanceClusterAvg.rounded()))%" } ?? "等待采样",
                            tint: LoadTheme.userCPU(scheme)
                        ) {
                            openSection(.silicon)
                        }

                        metricTile(
                            title: "内存",
                            icon: "memorychip",
                            value: MetricFormat.compactMemory(host?.memUsed),
                            sub: host.map { "共 \(MetricFormat.compactMemory($0.memPhysical)) · 压缩 \(MetricFormat.compactMemory($0.memCompressed))" } ?? "—",
                            tint: LoadTheme.memoryApp(scheme)
                        ) {
                            openSection(.memory)
                        }
                    }

                    HStack(spacing: 8) {
                        let fanText: String = {
                            guard let fans = host?.fans, !fans.isEmpty else { return "静音" }
                            let maxRpm = Int((fans.map(\.rpm).max() ?? 0).rounded())
                            return maxRpm > 0 ? "\(maxRpm) RPM" : "0 RPM"
                        }()
                        metricTile(
                            title: "温度与 GPU",
                            icon: "thermometer.medium",
                            value: host?.cpuTempC.map { String(format: "%.0f°C", $0) } ?? "—",
                            sub: "GPU \(host?.gpuPct.map { "\(Int($0.rounded()))%" } ?? "—") · \(fanText)",
                            tint: (host?.cpuTempC ?? 0) >= 80 ? LoadTheme.critical(scheme) : LoadTheme.gpuSlate(scheme)
                        ) {
                            openSection(.silicon)
                        }

                        metricTile(
                            title: "功耗与网络",
                            icon: "bolt.fill",
                            value: host?.powerWatts.map { String(format: "%.1f W", $0) } ?? "—",
                            sub: host.map { "↓\(MetricFormat.rate($0.netInBps))" } ?? "—",
                            tint: LoadTheme.systemCPU(scheme)
                        ) {
                            openSection(.energyDev)
                        }
                    }
                }
            }

            // Recent Incident Deep-Link (only when present)
            if let inc = latestInc {
                Button {
                    store.jumpToIncident(inc)
                    dismiss()
                    openMainWindow()
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: inc.kindIcon)
                            .font(.system(size: 11.5))
                            .foregroundStyle(inc.isCritical ? LoadTheme.critical(scheme) : LoadTheme.systemCPU(scheme))
                        VStack(alignment: .leading, spacing: 1) {
                            Text(inc.title)
                                .font(.system(size: 11.5, weight: .semibold))
                                .lineLimit(1)
                            Text("\(MetricFormat.relativeAgo(fromUnix: inc.endTs))前 · 点击查看时段")
                                .font(.system(size: 10))
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        Image(systemName: "chevron.right")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(.tertiary)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 7)
                    .contentShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                }
                .buttonStyle(.plain)
                .glassEffect(
                    .regular.tint((inc.isCritical ? LoadTheme.critical(scheme) : LoadTheme.systemCPU(scheme)).opacity(0.14)).interactive(),
                    in: RoundedRectangle(cornerRadius: 12, style: .continuous)
                )
            }

            // Top 3 Live Processes
            if !topApps.isEmpty {
                VStack(alignment: .leading, spacing: 5) {
                    HStack {
                        Text("主要进程")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(.secondary)
                        Spacer()
                        Button("全部 ›") {
                            openSection(.processes)
                        }
                        .buttonStyle(.link)
                        .font(.system(size: 10.5))
                    }

                    ForEach(topApps) { g in
                        Button {
                            store.inspectApp(key: g.key)
                            dismiss()
                            openMainWindow()
                        } label: {
                            HStack(spacing: 8) {
                                AppIconView(bundlePath: g.bundlePath, category: g.category, size: 16)
                                Text(g.name)
                                    .font(.system(size: 11.5, weight: .medium))
                                    .lineLimit(1)
                                Spacer()
                                Text(MetricFormat.percent(g.cpu30s))
                                    .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                    .foregroundStyle(.primary)
                                Text(MetricFormat.compactMemory(g.memBytes))
                                    .font(.system(size: 10.5, design: .monospaced))
                                    .foregroundStyle(.secondary)
                                    .frame(width: 44, alignment: .trailing)
                            }
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4.5)
                            .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.06 : 0.04)))
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            Divider()

            // Footer: Menu Bar Mode + Actions
            VStack(spacing: 8) {
                HStack(spacing: 6) {
                    Text("菜单栏")
                        .font(.system(size: 10.5))
                        .foregroundStyle(.secondary)
                    Spacer()
                    GlassSegmentedControl(
                        items: MenuBarDisplayMode.allCases,
                        selection: modeBinding,
                        label: \.label
                    )
                }

                GlassEffectContainer(spacing: 8) {
                    HStack(spacing: 8) {
                        Button("打开主窗口") {
                            openSection(store.selectedSection)
                        }
                        .buttonStyle(.glassProminent)
                        .controlSize(.small)
                        .frame(maxWidth: .infinity)

                        Button("退出") {
                            NSApp.terminate(nil)
                        }
                        .buttonStyle(.glass)
                        .controlSize(.small)
                    }
                }
            }
        }
        .padding(14)
        .frame(width: 342)
    }

    private func openSection(_ section: WorkbenchSection) {
        store.selectSection(section)
        dismiss()
        openMainWindow()
    }

    private func metricTile(
        title: String,
        icon: String,
        value: String,
        sub: String,
        tint: Color,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 5) {
                    Image(systemName: icon)
                        .font(.system(size: 10.5, weight: .semibold))
                        .foregroundStyle(tint)
                    Text(title)
                        .font(.system(size: 10.5, weight: .medium))
                        .foregroundStyle(.secondary)
                    Spacer(minLength: 0)
                }
                Text(value)
                    .font(.system(size: 19, weight: .bold, design: .rounded))
                    .monospacedDigit()
                    .contentTransition(.numericText())
                    .foregroundStyle(.primary)
                Text(sub)
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
            .padding(10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
        }
        .buttonStyle(.plain)
        .glassEffect(
            .regular.tint(tint.opacity(0.12)).interactive(),
            in: RoundedRectangle(cornerRadius: 14, style: .continuous)
        )
    }
}
