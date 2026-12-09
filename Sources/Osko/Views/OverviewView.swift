import SwiftUI

struct OverviewView: View {
    @Bindable var store: WorkbenchStore
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                verdictBanner

                // 2x2 Batched Native Liquid Glass Hero Pods (single unified GlassEffectContainer GPU pass)
                GlassEffectContainer(spacing: 12) {
                    VStack(spacing: 12) {
                        HStack(alignment: .top, spacing: 12) {
                            cpuCard.frame(maxWidth: .infinity)
                            memoryCard.frame(maxWidth: .infinity)
                        }
                        HStack(alignment: .top, spacing: 12) {
                            powerCard.frame(maxWidth: .infinity)
                            ioAndGpuCard.frame(maxWidth: .infinity)
                        }
                    }
                }

                // Bottom 2-column Diagnostic Split: Incidents + Top Consumers | Memory Growth
                HStack(alignment: .top, spacing: 12) {
                    VStack(alignment: .leading, spacing: 12) {
                        incidentsCard
                        liveTopAppsCard
                    }
                    .frame(maxWidth: .infinity)

                    VStack(alignment: .leading, spacing: 12) {
                        memoryGrowthQuickCard
                        activePortsQuickCard
                    }
                    .frame(width: 344)
                }
            }
            .padding(.horizontal, 18)
            .padding(.bottom, 18)
            .padding(.top, 6)
        }
        .softTopScrollEdge()
        .safeAreaInset(edge: .top, spacing: 0) {
            hardwareGlassDeck
                .padding(.horizontal, 18)
                .padding(.top, 10)
                .padding(.bottom, 8)
        }
    }

    // MARK: - Pinned Floating Liquid Glass Hardware HUD Deck

    private var hardwareGlassDeck: some View {
        let hw = store.liveSnapshot?.hardware
        let host = store.liveSnapshot?.host
        return ScrollView(.horizontal, showsIndicators: false) {
            GlassEffectContainer(spacing: 8) {
                HStack(spacing: 8) {
                    // Primary Chip Identity Capsule
                    Button {
                        store.selectSection(.silicon)
                    } label: {
                        HStack(spacing: 7) {
                            Image(systemName: "cpu")
                                .font(.system(size: 12, weight: .semibold))
                                .foregroundStyle(LoadTheme.userCPU(scheme))
                            Text(hw?.chipName ?? "Apple Silicon")
                                .font(.system(size: 12.5, weight: .bold))
                                .lineLimit(1)
                            if let hw {
                                Text(L(
                                    "\(hw.cpuCoresTotal)-core (\(hw.cpuCoresEfficiency)E+\(hw.cpuCoresPerformance)P)",
                                    "\(hw.cpuCoresTotal)核(\(hw.cpuCoresEfficiency)E+\(hw.cpuCoresPerformance)P)"
                                ))
                                    .font(.system(size: 11, design: .monospaced))
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                                if hw.gpuCores > 0 {
                                    Text("·").foregroundStyle(.tertiary)
                                    Text(L("\(hw.gpuCores)-core GPU", "\(hw.gpuCores)核 GPU"))
                                        .font(.system(size: 11, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                        .lineLimit(1)
                                }
                                Text("·").foregroundStyle(.tertiary)
                                Text(MetricFormat.memory(hw.memPhysicalBytes))
                                    .font(.system(size: 11, design: .monospaced))
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                                if let diskTot = host?.diskTotalBytes, diskTot > 0 {
                                    Text("·").foregroundStyle(.tertiary)
                                    Text("\(MetricFormat.storageDecimal(diskTot)) SSD")
                                        .font(.system(size: 11, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                        .lineLimit(1)
                                }
                            }
                        }
                        .fixedSize(horizontal: true, vertical: false)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .contentShape(Capsule())
                    }
                    .buttonStyle(.plain)
                    .glassEffect(.regular.interactive(), in: Capsule())

                    if let ct = host?.cpuTempC {
                        GlassMetricLens(
                            label: "CPU",
                            value: String(format: "%.0f°C", ct),
                            dotColor: ct >= 82 ? LoadTheme.critical(scheme) : (ct >= 70 ? LoadTheme.systemCPU(scheme) : LoadTheme.userCPU(scheme)),
                            tint: ct >= 82 ? LoadTheme.critical(scheme) : nil
                        ) {
                            store.selectSection(.silicon)
                        }
                    }

                    if let gt = host?.gpuTempC {
                        GlassMetricLens(
                            label: "GPU",
                            value: String(format: "%.0f°C", gt),
                            dotColor: gt >= 80 ? LoadTheme.critical(scheme) : LoadTheme.memoryApp(scheme)
                        ) {
                            store.selectSection(.silicon)
                        }
                    }

                    if let fans = host?.fans, !fans.isEmpty {
                        let fanText = fans.map { "\(Int($0.rpm.rounded()))" }.joined(separator: "/")
                        GlassMetricLens(
                            label: L("Fans", "风扇"),
                            value: "\(fanText) RPM",
                            icon: "fanblades.fill"
                        ) {
                            store.selectSection(.silicon)
                        }
                    }
                }
            }
        }
    }

    // MARK: - Top Verdict Banner

    private var verdictBanner: some View {
        let verdict = store.healthVerdict
        return WorkbenchCard(padding: 13) {
            HStack(spacing: 12) {
                ZStack {
                    Circle()
                        .fill(
                            (verdict.isWarning ? LoadTheme.systemCPU(scheme) : LoadTheme.userCPU(scheme))
                                .opacity(scheme == .dark ? 0.20 : 0.13)
                        )
                        .frame(width: 34, height: 34)
                    Image(systemName: verdict.isWarning ? "exclamationmark.triangle.fill" : "checkmark.seal.fill")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(verdict.isWarning ? LoadTheme.systemCPU(scheme) : LoadTheme.userCPU(scheme))
                }

                VStack(alignment: .leading, spacing: 2) {
                    Text(verdict.headline)
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                    Text(verdict.detail)
                        .font(.system(size: 12))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }

                Spacer(minLength: 8)

                if !store.daemonConnected {
                    Button {
                        store.installAndStartDaemon()
                    } label: {
                        HStack(spacing: 5) {
                            if store.daemonLaunching {
                                ProgressView().controlSize(.small)
                            } else {
                                Image(systemName: "play.fill").font(.system(size: 10))
                            }
                            Text(store.daemonLaunching ? L("Starting…", "启动中…") : L("Start Collector", "启动后台采集"))
                        }
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(.white)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .background(Capsule().fill(LoadTheme.userCPU(scheme)))
                    }
                    .buttonStyle(.plain)
                    .disabled(store.daemonLaunching)
                } else if let inc = verdict.latestIncident {
                    Button {
                        store.jumpToIncident(inc)
                    } label: {
                        Text(L("Inspect", "查看时段"))
                            .font(.system(size: 11.5, weight: .medium))
                            .foregroundStyle(.primary)
                            .padding(.horizontal, 11)
                            .padding(.vertical, 5)
                            .background(Capsule().fill(Color.primary.opacity(scheme == .dark ? 0.10 : 0.06)))
                            .overlay(Capsule().strokeBorder(LoadTheme.hairline(scheme), lineWidth: 0.7))
                    }
                    .buttonStyle(.plain)
                } else {
                    Button {
                        store.selectSection(.timeline)
                    } label: {
                        Text(L("Timeline", "时间轴"))
                            .font(.system(size: 11.5, weight: .medium))
                            .foregroundStyle(.primary)
                            .padding(.horizontal, 11)
                            .padding(.vertical, 5)
                            .background(Capsule().fill(Color.primary.opacity(scheme == .dark ? 0.10 : 0.06)))
                            .overlay(Capsule().strokeBorder(LoadTheme.hairline(scheme), lineWidth: 0.7))
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    // MARK: - 2x2 Subsystem Cards

    private var cpuCard: some View {
        let host = store.liveSnapshot?.host
        let spark = store.overviewTimeline15m.map(\.cpuTotal)
        return LiquidGlassPanel(tint: LoadTheme.userCPU(scheme)) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(alignment: .firstTextBaseline) {
                    Label("CPU", systemImage: "cpu")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(.secondary)
                    Spacer()
                    if let h = host {
                        Text(String(format: "Load %.2f", h.load1m))
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(.secondary)
                    }
                }

                HStack(alignment: .lastTextBaseline, spacing: 8) {
                    Text(MetricFormat.percent(host?.cpuTotal))
                        .font(.system(size: 27, weight: .bold, design: .rounded))
                        .monospacedDigit()
                        .contentTransition(.numericText())
                        .foregroundStyle(.primary)
                    if let h = host {
                        Text(L(
                            "User \(MetricFormat.percent(h.cpuUser, decimals: 0)) · Sys \(MetricFormat.percent(h.cpuSystem, decimals: 0))",
                            "用户 \(MetricFormat.percent(h.cpuUser, decimals: 0)) · 系统 \(MetricFormat.percent(h.cpuSystem, decimals: 0))"
                        ))
                            .font(.system(size: 11.5))
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                }

                // Per-core P/E live pulse matrix + 15m mini sparkline
                HStack(alignment: .bottom, spacing: 10) {
                    if let cores = host?.perCore, !cores.isEmpty {
                        let barWidth: CGFloat = cores.count > 20 ? 4 : (cores.count > 12 ? 6 : 9)
                        let barSpacing: CGFloat = cores.count > 20 ? 1.5 : 3
                        VStack(alignment: .leading, spacing: 3) {
                            HStack(alignment: .bottom, spacing: barSpacing) {
                                ForEach(cores) { core in
                                    let norm = max(0.08, min(1.0, core.total / 100.0))
                                    ZStack(alignment: .bottom) {
                                        RoundedRectangle(cornerRadius: 2, style: .continuous)
                                            .fill(Color.primary.opacity(0.07))
                                        RoundedRectangle(cornerRadius: 2, style: .continuous)
                                            .fill(core.isEfficiency ? LoadTheme.efficiencyCore(scheme) : LoadTheme.userCPU(scheme))
                                            .scaleEffect(x: 1.0, y: norm, anchor: .bottom)
                                    }
                                    .frame(width: barWidth, height: 28)
                                }
                            }
                            if let h = host, h.coresEfficiency > 0, h.coresPerformance > 0 {
                                Text(L(
                                    "E-Cluster \(Int(h.efficiencyClusterAvg.rounded()))% · P-Cluster \(Int(h.performanceClusterAvg.rounded()))% (\(h.coresEfficiency)E+\(h.coresPerformance)P)",
                                    "E簇 \(Int(h.efficiencyClusterAvg.rounded()))% · P簇 \(Int(h.performanceClusterAvg.rounded()))%（\(h.coresEfficiency)E+\(h.coresPerformance)P）"
                                ))
                                    .font(.system(size: 10))
                                    .foregroundStyle(.tertiary)
                            }
                        }
                    }

                    Spacer(minLength: 4)

                    MiniSparkline(
                        values: spark,
                        minVal: 0,
                        maxVal: max(40, (spark.max() ?? 40) * 1.15),
                        color: LoadTheme.userCPU(scheme)
                    )
                    .frame(width: 112, height: 34)
                }
            }
        }
    }

    private var memoryCard: some View {
        let host = store.liveSnapshot?.host
        let spark = store.overviewTimeline15m.map { Double($0.memUsed) / 1_073_741_824.0 }
        let physGiB = Double(host?.memPhysical ?? 1) / 1_073_741_824.0
        return LiquidGlassPanel(tint: LoadTheme.memoryApp(scheme)) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(alignment: .firstTextBaseline) {
                    Label(L("Memory", "内存"), systemImage: "memorychip")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(.secondary)
                    Spacer()
                    if let h = host, h.memPressure >= 2 {
                        Text(L("Pressure \(h.pressureLabel)", "压力\(h.pressureLabel)"))
                            .font(.system(size: 10.5, weight: .semibold))
                            .foregroundStyle(h.memPressure >= 4 ? LoadTheme.critical(scheme) : LoadTheme.systemCPU(scheme))
                    } else if let h = host, h.swapUsed > 128 * 1_048_576 {
                        Text("Swap \(MetricFormat.memory(h.swapUsed))")
                            .font(.system(size: 11, weight: .medium, design: .monospaced))
                            .foregroundStyle(LoadTheme.systemCPU(scheme))
                    } else if let h = host {
                        Text("Swap \(MetricFormat.memory(h.swapUsed))")
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(.secondary)
                    }
                }

                HStack(alignment: .lastTextBaseline, spacing: 6) {
                    Text(MetricFormat.memory(host?.memUsed))
                        .font(.system(size: 27, weight: .bold, design: .rounded))
                        .monospacedDigit()
                        .contentTransition(.numericText())
                    if let h = host {
                        Text("/ \(MetricFormat.memory(h.memPhysical))")
                            .font(.system(size: 13, weight: .medium))
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                }

                // Segmented Memory Bar + 15m trend
                HStack(alignment: .bottom, spacing: 10) {
                    VStack(alignment: .leading, spacing: 5) {
                        if let h = host, h.memPhysical > 0 {
                            MemoryCompositionBar(host: h, height: 8)
                            HStack(spacing: 8) {
                                legendDot("App \(MetricFormat.compactMemory(h.memApp))", LoadTheme.memoryApp(scheme))
                                legendDot(L("Wired \(MetricFormat.compactMemory(h.memWired))", "联动 \(MetricFormat.compactMemory(h.memWired))"), LoadTheme.systemCPU(scheme))
                                legendDot(L("Comp \(MetricFormat.compactMemory(h.memCompressed))", "压缩 \(MetricFormat.compactMemory(h.memCompressed))"), LoadTheme.memoryCompressed(scheme))
                            }
                        } else {
                            RoundedRectangle(cornerRadius: 4).fill(Color.primary.opacity(0.06)).frame(height: 8)
                        }
                    }
                    .frame(maxWidth: .infinity)

                    MiniSparkline(
                        values: spark,
                        minVal: 0,
                        maxVal: max(1, physGiB),
                        color: LoadTheme.memoryApp(scheme)
                    )
                    .frame(width: 96, height: 34)
                }
            }
        }
    }

    private var powerCard: some View {
        let host = store.liveSnapshot?.host
        let spark = store.overviewTimeline15m.compactMap(\.powerWatts)
        let topWk = store.topWakeupGroups.first
        return LiquidGlassPanel(tint: LoadTheme.systemCPU(scheme)) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(alignment: .firstTextBaseline) {
                    Label(L("Power & Battery", "功耗与电池"), systemImage: "bolt.fill")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(.secondary)
                    Spacer()
                    if let batt = host?.batteryPct {
                        let state = (host?.charging == true)
                            ? L("Charging", "充电")
                            : ((host?.externalPower == true) ? L("AC", "电源") : L("Battery", "电池"))
                        Text(L(
                            String(format: "Battery %.0f%% · %@", batt, state),
                            String(format: "电池 %.0f%% · %@", batt, state)
                        ))
                            .font(.system(size: 11))
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                    }
                }

                HStack(alignment: .lastTextBaseline, spacing: 8) {
                    Text(host?.powerWatts.map { String(format: "%.1f W", $0) } ?? "—")
                        .font(.system(size: 27, weight: .bold, design: .rounded))
                        .monospacedDigit()
                        .contentTransition(.numericText())
                    if let health = host?.batteryHealthPct {
                        if let temp = host?.batteryTempC {
                            Text(L(
                                String(format: "Batt %.1f°C · Health %.0f%%", temp, health),
                                String(format: "电池 %.1f°C · 健康 %.0f%%", temp, health)
                            ))
                                .font(.system(size: 11.5))
                                .monospacedDigit()
                                .foregroundStyle(.secondary)
                        } else {
                            Text(L(
                                String(format: "Health %.0f%% · %d cycles", health, host?.batteryCycles ?? 0),
                                String(format: "电池健康 %.0f%% · %d 次循环", health, host?.batteryCycles ?? 0)
                            ))
                                .font(.system(size: 11.5))
                                .monospacedDigit()
                                .foregroundStyle(.secondary)
                        }
                    }
                    if let aw = store.liveSnapshot?.hardware.adapterWatts {
                        Text(L("\(aw)W AC", "\(aw)W 电源"))
                            .font(.system(size: 10.5, weight: .medium, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .padding(.horizontal, 5)
                            .padding(.vertical, 1)
                            .background(Capsule().fill(Color.primary.opacity(0.06)))
                    }
                    Spacer()
                }

                HStack(alignment: .bottom, spacing: 10) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(L("Top Wakeups", "当前最高唤醒"))
                            .font(.system(size: 10))
                            .foregroundStyle(.tertiary)
                        if let wk = topWk {
                            Text("\(wk.name) · \(Int(wk.wakeupsPerSec))/s")
                                .font(.system(size: 11.5, weight: .medium))
                                .monospacedDigit()
                                .foregroundStyle(.primary)
                                .lineLimit(1)
                        } else {
                            Text(L("Idle sleep healthy", "后台休眠良好"))
                                .font(.system(size: 11.5))
                                .foregroundStyle(.secondary)
                        }
                    }
                    Spacer(minLength: 4)
                    MiniSparkline(
                        values: spark,
                        minVal: 0,
                        maxVal: max(30, (spark.max() ?? 30) * 1.15),
                        color: LoadTheme.systemCPU(scheme)
                    )
                    .frame(width: 104, height: 34)
                }
            }
        }
    }

    private var ioAndGpuCard: some View {
        let host = store.liveSnapshot?.host
        let hw = store.liveSnapshot?.hardware
        return LiquidGlassPanel(tint: LoadTheme.gpuSlate(scheme)) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(alignment: .firstTextBaseline) {
                    Label(L("GPU · Storage · Net", "GPU · 磁盘 · 网络"), systemImage: "dial.medium")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(.secondary)
                    Spacer()
                    Button(L("Details ›", "详情 ›")) {
                        store.selectSection(.storageNet)
                    }
                    .buttonStyle(.link)
                    .font(.system(size: 11))
                }

                HStack(alignment: .lastTextBaseline, spacing: 8) {
                    Text(host?.gpuPct.map { String(format: "GPU %.0f%%", $0) } ?? "GPU —")
                        .font(.system(size: 27, weight: .bold, design: .rounded))
                        .monospacedDigit()
                        .contentTransition(.numericText())
                    if let gcores = hw?.gpuCores, gcores > 0 {
                        Text(L("\(gcores)-core", "\(gcores)核"))
                            .font(.system(size: 11.5, design: .monospaced))
                            .foregroundStyle(.secondary)
                    }
                    if let vram = host?.gpuMem {
                        Text(L("· VRAM \(MetricFormat.memory(vram))", "· 显存 \(MetricFormat.memory(vram))"))
                            .font(.system(size: 11.5))
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                }

                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(L(
                            "SSD \(MetricFormat.storageDecimal(host?.diskAvailBytes)) free · \(host?.ssdTempC.map { String(format: "%.0f°C", $0) } ?? "—")",
                            "SSD 剩余 \(MetricFormat.storageDecimal(host?.diskAvailBytes)) · \(host?.ssdTempC.map { String(format: "%.0f°C", $0) } ?? "—")"
                        ))
                            .font(.system(size: 10))
                            .foregroundStyle(.tertiary)
                        Text(L(
                            "R \(MetricFormat.rate(host?.diskReadBps ?? 0)) · W \(MetricFormat.rate(host?.diskWriteBps ?? 0))",
                            "读 \(MetricFormat.rate(host?.diskReadBps ?? 0)) · 写 \(MetricFormat.rate(host?.diskWriteBps ?? 0))"
                        ))
                            .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                            .lineLimit(1)
                    }
                    Divider().frame(height: 24)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(L(
                            "\(host?.localizedNetType ?? L("Network", "网络")) \(host?.netInterface ?? "") · Total ↓\(MetricFormat.compactMemory(host?.netInTotalBytes))",
                            "\(host?.localizedNetType ?? "网络") \(host?.netInterface ?? "") · 累计 ↓\(MetricFormat.compactMemory(host?.netInTotalBytes))"
                        ))
                            .font(.system(size: 10))
                            .foregroundStyle(.tertiary)
                        Text("↓ \(MetricFormat.rate(host?.netInBps ?? 0)) · ↑ \(MetricFormat.rate(host?.netOutBps ?? 0))")
                            .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                            .lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }
            }
        }
    }

    // MARK: - Bottom Feeds

    private var incidentsCard: some View {
        WorkbenchCard {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Label(L("Recent Incidents", "近期异常"), systemImage: "exclamationmark.bubble")
                        .font(.system(size: 12.5, weight: .semibold))
                    Spacer()
                    Text(store.recentIncidents24h.isEmpty ? L("Last 24h", "近 24 小时") : L("Click to inspect window", "点击可查看对应时段"))
                        .font(.system(size: 11))
                        .foregroundStyle(.tertiary)
                }

                if store.recentIncidents24h.isEmpty {
                    HStack(spacing: 10) {
                        Image(systemName: "waveform.path.ecg")
                            .font(.system(size: 16))
                            .foregroundStyle(.tertiary)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(L("No sustained anomalies in the last 24h", "近 24 小时未检测到持续异常"))
                                .font(.system(size: 12.5, weight: .medium))
                                .foregroundStyle(.secondary)
                            Text(L(
                                "Continuously monitors CPU spikes, memory pressure, swap surges, heavy disk I/O, and high wakeups",
                                "后台持续记录 CPU 高负载、内存压力、Swap 增长、磁盘高负载与高频唤醒"
                            ))
                                .font(.system(size: 11))
                                .foregroundStyle(.tertiary)
                        }
                    }
                    .padding(.vertical, 6)
                } else {
                    VStack(spacing: 6) {
                        ForEach(store.recentIncidents24h.prefix(5)) { inc in
                            Button {
                                store.jumpToIncident(inc)
                            } label: {
                                HStack(spacing: 10) {
                                    Image(systemName: inc.kindIcon)
                                        .font(.system(size: 13))
                                        .foregroundStyle(inc.isCritical ? LoadTheme.critical(scheme) : LoadTheme.systemCPU(scheme))
                                        .frame(width: 24, height: 24)
                                        .background(
                                            RoundedRectangle(cornerRadius: 6, style: .continuous)
                                                .fill((inc.isCritical ? LoadTheme.critical(scheme) : LoadTheme.systemCPU(scheme)).opacity(0.14))
                                        )
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(inc.localizedTitle)
                                            .font(.system(size: 12.5, weight: .semibold))
                                            .foregroundStyle(.primary)
                                        Text(inc.localizedSummary)
                                            .font(.system(size: 11))
                                            .foregroundStyle(.secondary)
                                            .lineLimit(1)
                                    }
                                    Spacer()
                                    VStack(alignment: .trailing, spacing: 1) {
                                        Text(MetricFormat.clockHM(inc.startTs))
                                            .font(.system(size: 11, design: .monospaced))
                                            .foregroundStyle(.secondary)
                                        Text(MetricFormat.relativeAgo(fromUnix: inc.endTs))
                                            .font(.system(size: 10))
                                            .foregroundStyle(.tertiary)
                                    }
                                    Image(systemName: "chevron.right")
                                        .font(.system(size: 10, weight: .semibold))
                                        .foregroundStyle(.tertiary)
                                }
                                .padding(.horizontal, 8)
                                .padding(.vertical, 6)
                                .background(
                                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                                        .fill(Color.primary.opacity(scheme == .dark ? 0.04 : 0.025))
                                )
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
        }
    }

    private var liveTopAppsCard: some View {
        let top6 = Array((store.liveSnapshot?.groups ?? []).prefix(6))
        let maxCpu = max(25.0, top6.map(\.cpu30s).max() ?? 25.0)
        return WorkbenchCard {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Label(L("Top Processes", "主要进程"), systemImage: "list.bullet.rectangle")
                        .font(.system(size: 12.5, weight: .semibold))
                    Text(L("30s avg", "30s 均值"))
                        .font(.system(size: 11))
                        .foregroundStyle(.tertiary)
                    Spacer()
                    Button(L("All ›", "全部 ›")) {
                        store.selectSection(.processes)
                    }
                    .buttonStyle(.link)
                    .font(.system(size: 11.5))
                }

                if top6.isEmpty {
                    Text(L("Waiting for telemetry samples…", "等待后台采集数据…"))
                        .font(.system(size: 12))
                        .foregroundStyle(.tertiary)
                        .padding(.vertical, 12)
                } else {
                    VStack(spacing: 4) {
                        ForEach(top6) { group in
                            Button {
                                store.inspectApp(key: group.key)
                            } label: {
                                HStack(spacing: 10) {
                                    AppIconView(bundlePath: group.bundlePath, category: group.category, size: 20)
                                    Text(group.name)
                                        .font(.system(size: 12.5, weight: .medium))
                                        .foregroundStyle(.primary)
                                        .lineLimit(1)
                                    if group.processCount > 1 {
                                        Text("\(group.processCount)")
                                            .font(.system(size: 10, design: .monospaced))
                                            .foregroundStyle(.tertiary)
                                            .padding(.horizontal, 4)
                                            .padding(.vertical, 1)
                                            .background(Capsule().fill(Color.primary.opacity(0.06)))
                                    }
                                    Spacer()
                                    MicroMetricBar(
                                        ratio: group.cpu30s / maxCpu,
                                        color: LoadTheme.cpuBarColor(percent: group.cpu30s, scheme: scheme),
                                        width: 56,
                                        height: 5
                                    )
                                    Text(MetricFormat.percent(group.cpu30s))
                                        .font(.system(size: 12, weight: .semibold, design: .monospaced))
                                        .foregroundStyle(.primary)
                                        .frame(width: 54, alignment: .trailing)
                                    Text(MetricFormat.memory(group.memBytes, approximate: group.hasRss && group.footprintBytes == nil))
                                        .font(.system(size: 11.5, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                        .frame(width: 74, alignment: .trailing)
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

    private var memoryGrowthQuickCard: some View {
        let growers = store.overviewGrowth1h.filter { $0.deltaBytes > 5 * 1_048_576 }.prefix(6)
        return WorkbenchCard {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Label(L("Memory Growth", "内存增长"), systemImage: "arrow.up.right.circle")
                        .font(.system(size: 12.5, weight: .semibold))
                    Text(L("Last 1h", "近 1 小时"))
                        .font(.system(size: 11))
                        .foregroundStyle(.tertiary)
                    Spacer()
                    Button(L("Details ›", "详情 ›")) {
                        store.selectSection(.memory)
                    }
                    .buttonStyle(.link)
                    .font(.system(size: 11.5))
                }

                if growers.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(L("No sustained memory growth detected", "暂无明显内存持续增长"))
                            .font(.system(size: 12.5, weight: .medium))
                            .foregroundStyle(.secondary)
                        Text(L(
                            "After a few minutes of background sampling, Osko tracks 1h / 6h / 24h net memory delta and monotonic growth to surface Electron & browser leaks early.",
                            "后台采集满数分钟后，会自动追踪各应用 1h / 6h / 24h 的内存净增量与单调趋势，便于提前发现 Electron 与浏览器泄漏。"
                        ))
                            .font(.system(size: 11))
                            .foregroundStyle(.tertiary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(.vertical, 8)
                } else {
                    VStack(spacing: 8) {
                        ForEach(Array(growers)) { item in
                            Button {
                                store.inspectApp(key: item.appKey)
                            } label: {
                                HStack(spacing: 8) {
                                    AppIconView(bundlePath: item.bundlePath, category: item.category, size: 20)
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(item.name)
                                            .font(.system(size: 12, weight: .medium))
                                            .foregroundStyle(.primary)
                                            .lineLimit(1)
                                        Text("\(MetricFormat.compactMemory(item.startBytes)) → \(MetricFormat.compactMemory(item.endBytes))")
                                            .font(.system(size: 10.5, design: .monospaced))
                                            .foregroundStyle(.tertiary)
                                    }
                                    Spacer(minLength: 4)
                                    MiniSparkline(
                                        values: item.samplePoints.map { Double($0) },
                                        color: item.isSuspectLeak ? LoadTheme.systemCPU(scheme) : LoadTheme.memoryApp(scheme),
                                        filled: false
                                    )
                                    .frame(width: 44, height: 18)
                                    Text(MetricFormat.signedMemory(item.deltaBytes))
                                        .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                                        .foregroundStyle(item.isSuspectLeak ? LoadTheme.systemCPU(scheme) : .primary)
                                        .frame(width: 72, alignment: .trailing)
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

    private var activePortsQuickCard: some View {
        let listening = (store.liveSnapshot?.devServices ?? []).filter { !$0.ports.isEmpty }.prefix(5)
        return WorkbenchCard {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Label(L("Listening Ports", "监听端口"), systemImage: "network")
                        .font(.system(size: 12.5, weight: .semibold))
                    Spacer()
                    Button(L("All ›", "全部 ›")) {
                        store.selectSection(.energyDev)
                    }
                    .buttonStyle(.link)
                    .font(.system(size: 11.5))
                }

                if listening.isEmpty {
                    Text(L("No local listening dev ports active.", "当前无本地监听的开发服务端口。"))
                        .font(.system(size: 11.5))
                        .foregroundStyle(.tertiary)
                        .padding(.vertical, 4)
                } else {
                    VStack(spacing: 5) {
                        ForEach(Array(listening)) { svc in
                            HStack(spacing: 8) {
                                Text(svc.ports.first.map { ":\(String($0))" } ?? "")
                                    .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                    .foregroundStyle(LoadTheme.memoryApp(scheme))
                                    .frame(width: 54, alignment: .leading)
                                Text(svc.name)
                                    .font(.system(size: 12, weight: .medium))
                                    .lineLimit(1)
                                Spacer()
                                Text(MetricFormat.memory(svc.memBytes))
                                    .font(.system(size: 11, design: .monospaced))
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
        }
    }

    private func legendDot(_ text: String, _ color: Color) -> some View {
        HStack(spacing: 4) {
            Circle().fill(color).frame(width: 6, height: 6)
            Text(text)
                .font(.system(size: 10.5, design: .monospaced))
                .foregroundStyle(.secondary)
                .lineLimit(1)
        }
    }
}

struct MemoryCompositionBar: View {
    let host: HostTelemetryDTO
    let height: CGFloat
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let total = max(1.0, Double(host.memPhysical))
        let appFrac = min(1.0, Double(host.memApp) / total)
        let wiredFrac = min(1.0 - appFrac, Double(host.memWired) / total)
        let compFrac = min(1.0 - appFrac - wiredFrac, Double(host.memCompressed) / total)
        let cachedFrac = min(1.0 - appFrac - wiredFrac - compFrac, Double(host.memCached) / total)

        GeometryReader { geo in
            let w = geo.size.width
            HStack(spacing: 1) {
                Rectangle().fill(LoadTheme.memoryApp(scheme)).frame(width: max(0, w * appFrac))
                Rectangle().fill(LoadTheme.systemCPU(scheme)).frame(width: max(0, w * wiredFrac))
                Rectangle().fill(LoadTheme.memoryCompressed(scheme)).frame(width: max(0, w * compFrac))
                Rectangle().fill(Color.primary.opacity(scheme == .dark ? 0.18 : 0.14)).frame(width: max(0, w * cachedFrac))
                Spacer(minLength: 0)
            }
            .background(Color.primary.opacity(0.06))
            .clipShape(Capsule(style: .continuous))
        }
        .frame(height: height)
    }
}
