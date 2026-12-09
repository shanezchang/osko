import SwiftUI

struct WorkbenchShellView: View {
    let store: WorkbenchStore

    var body: some View {
        NavigationSplitView {
            SidebarNavList(store: store)
                .navigationSplitViewColumnWidth(min: 192, ideal: 212, max: 244)
        } detail: {
            DetailSectionHost(store: store)
                .frame(minWidth: 740, maxWidth: .infinity, maxHeight: .infinity)
                .background {
                    AmbientCanvasBackdrop()
                }
                .navigationTitle(store.selectedSection.title)
                .toolbar {
                    ToolbarItem(placement: .automatic) {
                        ToolbarTelemetryButton(store: store)
                    }

                    ToolbarSpacer(.fixed)

                    ToolbarItem(placement: .automatic) {
                        Menu {
                            ForEach(AppLanguage.allCases) { lang in
                                Button {
                                    AppLocale.shared.language = lang
                                } label: {
                                    if AppLocale.shared.language == lang {
                                        Label(lang.displayName, systemImage: "checkmark")
                                    } else {
                                        Text(lang.displayName)
                                    }
                                }
                            }
                        } label: {
                            Image(systemName: "globe")
                        }
                        .help(L("Switch language (English / 简体中文)", "切换界面语言（English / 简体中文）"))
                    }

                    ToolbarItem(placement: .automatic) {
                        Button {
                            Task {
                                await store.refreshLive()
                                store.scheduleHistoricalRefresh(force: true)
                            }
                        } label: {
                            Image(systemName: "arrow.clockwise")
                        }
                        .help(L("Refresh telemetry now", "立即刷新数据"))
                    }
                }
        }
        .overlay(alignment: .bottom) {
            ToastBannerOverlay(store: store)
        }
        .onAppear { store.setMainWindowVisible(true) }
        .onDisappear { store.setMainWindowVisible(false) }
    }
}

private struct DetailSectionHost: View {
    let store: WorkbenchStore

    var body: some View {
        switch store.selectedSection {
        case .overview:
            OverviewView(store: store)
        case .timeline:
            TimelineView(store: store)
        case .silicon:
            SiliconView(store: store)
        case .memory:
            MemoryView(store: store)
        case .storageNet:
            StorageNetView(store: store)
        case .processes:
            ProcessesView(store: store)
        case .energyDev:
            EnergyAndDevView(store: store)
        case .daemon:
            DaemonStatusView(store: store)
        }
    }
}

private struct ToolbarTelemetryButton: View {
    let store: WorkbenchStore
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Button {
            store.selectSection(store.daemonConnected ? .silicon : .daemon)
        } label: {
            if store.daemonConnected, let host = store.liveSnapshot?.host {
                HStack(spacing: 7) {
                    Circle()
                        .fill(LoadTheme.userCPU(scheme))
                        .frame(width: 6, height: 6)
                    Text("CPU \(MetricFormat.percent(host.cpuTotal, decimals: 0))")
                    if let ct = host.cpuTempC {
                        Text(String(format: "%.0f°C", ct))
                            .foregroundStyle(ct >= 80 ? LoadTheme.systemCPU(scheme) : .secondary)
                    }
                    Text("·").foregroundStyle(.tertiary)
                    Text(L("Mem \(MetricFormat.compactMemory(host.memUsed))", "内存 \(MetricFormat.compactMemory(host.memUsed))"))
                    if let w = host.powerWatts {
                        Text("·").foregroundStyle(.tertiary)
                        Text(String(format: "%.1fW", w))
                    }
                }
                .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                .foregroundStyle(.primary.opacity(0.85))
                .padding(.horizontal, 10)
                .padding(.vertical, 4)
                .contentShape(Capsule())
            } else {
                HStack(spacing: 6) {
                    Circle()
                        .fill(LoadTheme.systemCPU(scheme))
                        .frame(width: 6, height: 6)
                    Text(L("Daemon Offline", "后台未运行"))
                }
                .font(.system(size: 11.5, weight: .medium))
                .foregroundStyle(.secondary)
                .padding(.horizontal, 10)
                .padding(.vertical, 4)
                .contentShape(Capsule())
            }
        }
        .buttonStyle(.plain)
        .help(store.daemonConnected
              ? L("Inspect Apple Silicon & thermals", "查看芯片与温度详情")
              : L("Configure background daemon", "前往配置后台采集服务"))
    }
}

private struct SidebarNavList: View {
    let store: WorkbenchStore

    var body: some View {
        List(selection: Binding(
            get: { store.selectedSection },
            set: { if let sec = $0 { store.selectSection(sec) } }
        )) {
            Section(L("Monitor", "监控")) {
                sidebarRow(.overview, badge: store.recentIncidents24h.isEmpty ? nil : "\(store.recentIncidents24h.count)")
                sidebarRow(.timeline, badge: nil)
            }

            Section(L("Hardware", "硬件")) {
                sidebarRow(.silicon, badge: store.liveSnapshot?.host.cpuTempC.map { String(format: "%.0f°", $0) })
                sidebarRow(.memory, badge: nil)
                sidebarRow(.storageNet, badge: nil)
                sidebarRow(
                    .energyDev,
                    badge: {
                        let portCount = store.liveSnapshot?.devServices.filter { !$0.ports.isEmpty }.count ?? 0
                        return portCount > 0 ? "\(portCount)" : nil
                    }()
                )
            }

            Section(L("System", "系统")) {
                sidebarRow(.processes, badge: nil)
                sidebarRow(.daemon, badge: nil)
            }
        }
        .listStyle(.sidebar)
        .scrollEdgeEffectStyle(.soft, for: .bottom)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            SidebarDaemonPill(store: store)
        }
    }

    @ViewBuilder
    private func sidebarRow(_ section: WorkbenchSection, badge: String?) -> some View {
        if let badge {
            Label(section.title, systemImage: section.icon)
                .badge(badge)
                .tag(section)
        } else {
            Label(section.title, systemImage: section.icon)
                .tag(section)
        }
    }
}

private struct SidebarDaemonPill: View {
    let store: WorkbenchStore
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Button {
            store.selectSection(.daemon)
        } label: {
            HStack(spacing: 8) {
                Circle()
                    .fill(store.daemonConnected ? LoadTheme.userCPU(scheme) : LoadTheme.systemCPU(scheme))
                    .frame(width: 7, height: 7)
                VStack(alignment: .leading, spacing: 1) {
                    Text(store.daemonConnected ? L("Daemon Running", "后台运行中") : L("Daemon Stopped", "后台未启动"))
                        .font(.system(size: 11.5, weight: .medium))
                        .foregroundStyle(.primary)
                    if let d = store.liveSnapshot?.daemon {
                        Text("\(MetricFormat.memory(d.selfMemBytes)) · \(d.sampleIntervalSecs)s")
                            .font(.system(size: 10, design: .monospaced))
                            .foregroundStyle(.secondary)
                    } else {
                        Text(L("Configure background daemon", "点击配置后台服务"))
                            .font(.system(size: 10))
                            .foregroundStyle(.secondary)
                    }
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.right")
                    .font(.system(size: 9.5, weight: .semibold))
                    .foregroundStyle(.tertiary)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .glassEffect(
            .regular
                .tint((store.daemonConnected ? LoadTheme.userCPU(scheme) : LoadTheme.systemCPU(scheme)).opacity(0.14))
                .interactive(),
            in: Capsule()
        )
        .padding(.horizontal, 10)
        .padding(.top, 6)
        .padding(.bottom, 10)
    }
}

private struct ToastBannerOverlay: View {
    let store: WorkbenchStore
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Group {
            if let toast = store.actionBanner {
                HStack(spacing: 8) {
                    Image(systemName: toast.isError ? "exclamationmark.circle.fill" : "checkmark.circle.fill")
                        .foregroundStyle(toast.isError ? LoadTheme.critical(scheme) : LoadTheme.userCPU(scheme))
                    Text(toast.message)
                        .font(.system(size: 12.5, weight: .medium))
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 9)
                .nativeGlassCapsule(tint: toast.isError ? LoadTheme.critical(scheme) : LoadTheme.userCPU(scheme))
                .padding(.bottom, 18)
                .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.snappy(duration: 0.25), value: store.actionBanner?.message)
    }
}
