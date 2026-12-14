import SwiftUI

struct DaemonStatusView: View {
    @Bindable var store: WorkbenchStore
    @State private var checkingRecorder = false
    @Environment(\.colorScheme) private var scheme
    @AppStorage("osko.showMenuBarExtra") private var showMenuBarExtra: Bool = true
    @AppStorage("osko.menuBarMode") private var menuBarModeRaw: String = MenuBarDisplayMode.compact.rawValue

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                daemonHealthCard
                preferencesCard
                storageTiersCard
                cliReferenceCard
            }
            .padding(.horizontal, 18)
            .padding(.bottom, 18)
            .padding(.top, 6)
        }
        .softTopScrollEdge()
        .safeAreaInset(edge: .top, spacing: 0) {
            daemonControlDeck
                .padding(.horizontal, 18)
                .padding(.top, 10)
                .padding(.bottom, 8)
        }
    }

    private var daemonControlDeck: some View {
        let d = store.liveSnapshot?.daemon
        return GlassEffectContainer(spacing: 8) {
            HStack(spacing: 8) {
                GlassMetricLens(
                    label: store.daemonConnected ? L("oskod Running", "oskod 运行中") : L("oskod Stopped", "oskod 未启动"),
                    value: d.map { "PID \(MetricFormat.pid($0.pid)) · \(MetricFormat.memory($0.selfMemBytes))" } ?? L("Click to enable", "点击启用"),
                    dotColor: store.daemonConnected ? LoadTheme.userCPU(scheme) : LoadTheme.systemCPU(scheme),
                    tint: store.daemonConnected ? LoadTheme.userCPU(scheme) : LoadTheme.systemCPU(scheme)
                )

                Spacer(minLength: 4)

                if !store.daemonConnected || !DaemonManager.isLaunchAgentInstalled {
                    Button {
                        store.installAndStartDaemon()
                    } label: {
                        Text(store.daemonLaunching ? L("Starting…", "启动中…") : L("Install & Start Daemon", "安装并启动自启服务"))
                    }
                    .buttonStyle(.glassProminent)
                    .controlSize(.small)
                    .disabled(store.daemonLaunching)
                }

                if store.daemonConnected {
                    Button(L("Restart", "重启服务")) {
                        store.restartDaemon()
                    }
                    .buttonStyle(.glass)
                    .controlSize(.small)
                    .disabled(store.daemonLaunching)

                    Button(L("Stop", "停止服务"), role: .destructive) {
                        store.stopDaemon()
                    }
                    .buttonStyle(.glass)
                    .controlSize(.small)
                    .disabled(store.daemonLaunching)
                }

                Button(L("Data Folder", "打开数据目录")) {
                    ProcessActions.revealInFinder(path: OskoPaths.dataDirectory.path)
                }
                .buttonStyle(.glass)
                .controlSize(.small)
            }
        }
    }

    private var daemonHealthCard: some View {
        let d = store.liveSnapshot?.daemon
        let cov = store.liveSnapshot?.coverage
        return LiquidGlassPanel(padding: 16, tint: store.daemonConnected ? LoadTheme.userCPU(scheme) : LoadTheme.systemCPU(scheme)) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 12) {
                    Circle()
                        .fill(store.daemonConnected ? LoadTheme.userCPU(scheme) : LoadTheme.systemCPU(scheme))
                        .frame(width: 10, height: 10)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(store.daemonConnected ? L("Background Collector Running", "后台采集运行中") : L("Background Collector Stopped", "后台采集未启动"))
                            .font(.system(size: 14, weight: .semibold))
                        Text(
                            store.daemonConnected
                                ? L("Silently records telemetry history even when the main window is closed (oskod)", "关闭窗口后仍静默记录历史数据（oskod）")
                                : L("Registers a user-level LaunchAgent for automatic startup at login", "启用后将注册用户级 LaunchAgent，支持开机自启")
                        )
                        .font(.system(size: 12))
                        .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button(L("Check Recorder…", "采集自检…")) { checkingRecorder = true }
                        .buttonStyle(.glass)
                        .controlSize(.small)
                        .help(L("Check the local recorder and history without changing them", "只读检查本机采集服务和历史记录"))
                        .sheet(isPresented: $checkingRecorder) { DiagnosticSheet(request: .doctor) }
                }

                Divider()

                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible())], spacing: 12) {
                    statTile(L("Daemon PID", "进程 PID"), d.map { MetricFormat.pid($0.pid) } ?? "—")
                    statTile(L("Uptime", "连续运行"), d.map { MetricFormat.duration($0.uptimeSecs) } ?? "—")
                    statTile(L("Self Overhead", "自身开销"), d.map { String(format: "%.1f%% CPU · %@", $0.selfCpuPct, MetricFormat.memory($0.selfMemBytes)) } ?? "—")
                    statTile(
                        L("Sampling Cadence", "当前采样节拍"),
                        d.map { L("\($0.sampleIntervalSecs)s (2s active / 5s idle)", "\($0.sampleIntervalSecs)s（活跃 2s / 后台 5s）") } ?? "—"
                    )
                    statTile(
                        L("Total Samples", "累计采样次数"),
                        d.map { L("\($0.totalSamples)", "\($0.totalSamples) 次") } ?? "—"
                    )
                    statTile(
                        L("Process Coverage", "覆盖进程"),
                        cov.map { L("\($0.totalProcesses) (\($0.nativeCount) native + \($0.psFallbackCount) ps)", "\($0.totalProcesses)（原生 \($0.nativeCount) + ps \($0.psFallbackCount)）") } ?? "—"
                    )
                    statTile(L("Sample Latency", "单次采集耗时"), cov.map { String(format: "%.1f ms", $0.sampleMs) } ?? "—")
                    statTile(
                        L("Start at Login", "开机自启"),
                        DaemonManager.isLaunchAgentInstalled ? L("LaunchAgent Installed", "已安装 LaunchAgent") : L("Not Installed", "未安装")
                    )
                }
            }
        }
    }

    private var preferencesCard: some View {
        let activeLang = AppLocale.shared.language
        return WorkbenchCard(padding: 16) {
            VStack(alignment: .leading, spacing: 14) {
                // Language Switcher (English default / Simplified Chinese)
                HStack(spacing: 14) {
                    VStack(alignment: .leading, spacing: 3) {
                        Label(L("Language", "界面语言"), systemImage: "globe")
                            .font(.system(size: 12.5, weight: .semibold))
                        Text(L(
                            "Defaults to English; switches the entire app and menu bar popover immediately",
                            "默认英语，切换后主窗口与菜单栏浮窗即时生效无需重启"
                        ))
                        .font(.system(size: 11.5))
                        .foregroundStyle(.secondary)
                    }
                    Spacer()
                    HStack(spacing: 3) {
                        ForEach(AppLanguage.allCases) { lang in
                            let active = activeLang == lang
                            Button {
                                AppLocale.shared.language = lang
                            } label: {
                                Text(lang.displayName)
                                    .font(.system(size: 11.5, weight: active ? .semibold : .regular))
                                    .foregroundStyle(active ? .primary : .secondary)
                                    .padding(.horizontal, 11)
                                    .padding(.vertical, 4)
                                    .background(Capsule().fill(active ? LoadTheme.selectionFill(scheme) : Color.clear))
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(2.5)
                    .background(Capsule().fill(Color.primary.opacity(scheme == .dark ? 0.08 : 0.045)))
                }

                Divider()

                // Menu Bar Resident Vitals
                HStack(spacing: 14) {
                    VStack(alignment: .leading, spacing: 3) {
                        Label(L("Menu Bar Live Vitals", "菜单栏常驻指标"), systemImage: "menubar.rectangle")
                            .font(.system(size: 12.5, weight: .semibold))
                        Text(L(
                            "Keep real-time CPU, thermal, and wattage readouts in the menu bar with a Liquid Glass popover",
                            "关闭主窗口后保留顶部实时微指标，点击可展开液态玻璃浮窗直达各模块"
                        ))
                        .font(.system(size: 11.5))
                        .foregroundStyle(.secondary)
                    }
                    Spacer()
                    if showMenuBarExtra {
                        HStack(spacing: 3) {
                            ForEach(MenuBarDisplayMode.allCases) { mode in
                                let active = menuBarModeRaw == mode.rawValue
                                Button {
                                    menuBarModeRaw = mode.rawValue
                                } label: {
                                    Text(mode.label)
                                        .font(.system(size: 11, weight: active ? .semibold : .regular))
                                        .foregroundStyle(active ? .primary : .secondary)
                                        .padding(.horizontal, 9)
                                        .padding(.vertical, 3.5)
                                        .background(Capsule().fill(active ? LoadTheme.selectionFill(scheme) : Color.clear))
                                }
                                .buttonStyle(.plain)
                            }
                        }
                        .padding(2)
                        .background(Capsule().fill(Color.primary.opacity(scheme == .dark ? 0.08 : 0.045)))
                    }
                    Toggle(L("Menu Bar Live Vitals", "菜单栏常驻指标"), isOn: $showMenuBarExtra)
                        .toggleStyle(.switch)
                        .labelsHidden()
                        .accessibilityLabel(L("Menu Bar Live Vitals", "菜单栏常驻指标"))
                }
            }
        }
    }

    private var storageTiersCard: some View {
        let stats = store.dbStats
        return WorkbenchCard(padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Label(L("Historical Storage", "历史数据"), systemImage: "cylinder.split.1x2")
                        .font(.system(size: 12.5, weight: .semibold))
                    Spacer()
                    Button {
                        ProcessActions.revealInFinder(path: OskoPaths.dataDirectory.path)
                    } label: {
                        Text(L("Open Data Folder", "打开数据目录"))
                            .font(.system(size: 11.5, weight: .medium))
                            .foregroundStyle(.primary)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 4.5)
                            .background(Capsule().fill(Color.primary.opacity(scheme == .dark ? 0.10 : 0.06)))
                            .overlay(Capsule().strokeBorder(LoadTheme.hairline(scheme), lineWidth: 0.7))
                    }
                    .buttonStyle(.plain)
                }

                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible()), GridItem(.flexible())], spacing: 12) {
                    statTile(L("Hot · 5s / 25m", "高频 · 5s / 25m"), L("\(stats?.hotRows ?? 0) rows", "\(stats?.hotRows ?? 0) 条"))
                    statTile(L("Minute · 1m / 48h", "分钟 · 1m / 48h"), L("\(stats?.minuteRows ?? 0) rows", "\(stats?.minuteRows ?? 0) 条"))
                    statTile(L("Hour · 1h / 30d", "小时 · 1h / 30d"), L("\(stats?.hourRows ?? 0) rows", "\(stats?.hourRows ?? 0) 条"))
                    statTile(L("Incidents · 14d", "异常记录 · 14d"), L("\(stats?.incidentCount ?? 0) events", "\(stats?.incidentCount ?? 0) 条"))
                }

                HStack(spacing: 12) {
                    Text(L("Database: \(stats?.path ?? OskoPaths.dbURL.path)", "数据库文件：\(stats?.path ?? OskoPaths.dbURL.path)"))
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Spacer()
                    Text(L("Disk Size \(MetricFormat.memory(stats?.sizeBytes ?? 0))", "磁盘占用 \(MetricFormat.memory(stats?.sizeBytes ?? 0))"))
                        .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                }
            }
        }
    }

    private var cliReferenceCard: some View {
        let commands: [(cmd: String, desc: String)] = [
            ("osko why", L("Inspect 24h incidents, top consumers, and memory growth", "查看近 24h 异常记录、主要进程与内存增长")),
            ("osko leaks --hours 6", L("Rank sustained net memory growth over the last 6 hours", "查询近 6 小时内存持续增长排行")),
            ("osko dev", L("List active local dev services, listening ports, and cwds", "列出活跃本地服务、监听端口与工作目录")),
            ("osko status", L("Show daemon health, hardware vitals, CPU, memory, and power", "查看后台服务与当前 CPU、内存与功耗概况"))
        ]
        return WorkbenchCard(padding: 16) {
            VStack(alignment: .leading, spacing: 10) {
                Label(L("Command Line", "命令行"), systemImage: "apple.terminal")
                    .font(.system(size: 12.5, weight: .semibold))

                VStack(spacing: 6) {
                    ForEach(commands, id: \.cmd) { item in
                        HStack(spacing: 10) {
                            Text(item.cmd)
                                .font(.system(size: 12, weight: .medium, design: .monospaced))
                                .foregroundStyle(.primary)
                                .frame(width: 230, alignment: .leading)
                            Text(item.desc)
                                .font(.system(size: 11.5))
                                .foregroundStyle(.secondary)
                            Spacer()
                            Button {
                                ProcessActions.copyToPasteboard(item.cmd)
                                store.showToast(L("Copied: \(item.cmd)", "已复制命令：\(item.cmd)"), isError: false)
                            } label: {
                                Image(systemName: "doc.on.doc")
                                    .font(.system(size: 11))
                            }
                            .buttonStyle(.plain)
                            .foregroundStyle(.secondary)
                            .accessibilityLabel(L("Copy \(item.cmd)", "复制命令 \(item.cmd)"))
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .background(RoundedRectangle(cornerRadius: 7, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.04 : 0.025)))
                    }
                }
            }
        }
    }

    private func statTile(_ title: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title).font(.system(size: 10.5)).foregroundStyle(.tertiary)
            Text(value).font(.system(size: 12.5, weight: .semibold, design: .monospaced)).lineLimit(1)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(10)
        .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.04 : 0.025)))
    }
}
