import SwiftUI

struct WorkbenchShellView: View {
    @Bindable var store: WorkbenchStore
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        NavigationSplitView {
            sidebar
                .navigationSplitViewColumnWidth(min: 186, ideal: 204, max: 232)
        } detail: {
            detailContent
                .frame(minWidth: 740, maxWidth: .infinity, maxHeight: .infinity)
                .navigationTitle(store.selectedSection.title)
                .toolbar {
                    telemetryToolbarItem
                    ToolbarItem(placement: .automatic) {
                        Button {
                            Task {
                                await store.refreshLive()
                                await store.refreshHistorical(force: true)
                            }
                        } label: {
                            Image(systemName: "arrow.clockwise")
                        }
                        .help("立即刷新数据")
                    }
                }
        }
        .navigationSplitViewStyle(.balanced)
        .overlay(alignment: .bottom) {
            if let toast = store.actionBanner {
                HStack(spacing: 8) {
                    Image(systemName: toast.isError ? "exclamationmark.circle.fill" : "checkmark.circle.fill")
                        .foregroundStyle(toast.isError ? LoadTheme.critical(scheme) : LoadTheme.userCPU(scheme))
                    Text(toast.message)
                        .font(.system(size: 12.5, weight: .medium))
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 8)
                .nativeGlassCapsule(tint: toast.isError ? LoadTheme.critical(scheme) : LoadTheme.userCPU(scheme))
                .shadow(color: Color.black.opacity(0.16), radius: 10, y: 4)
                .padding(.bottom, 16)
                .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.easeOut(duration: 0.2), value: store.actionBanner?.message)
        .onAppear { store.start() }
        .onDisappear { store.stop() }
    }

    @ToolbarContentBuilder
    private var telemetryToolbarItem: some ToolbarContent {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            ToolbarItem(placement: .automatic) {
                telemetryStrip
            }
            .sharedBackgroundVisibility(.hidden)
        } else {
            ToolbarItem(placement: .automatic) {
                telemetryStrip
            }
        }
        #else
        ToolbarItem(placement: .automatic) {
            telemetryStrip
        }
        #endif
    }

    @ViewBuilder
    private var telemetryStrip: some View {
        if let host = store.liveSnapshot?.host {
            HStack(spacing: 8) {
                Text("CPU \(MetricFormat.percent(host.cpuTotal, decimals: 0))")
                if let ct = host.cpuTempC {
                    Text(String(format: "%.0f°C", ct))
                }
                Text("·").foregroundStyle(.tertiary)
                Text("内存 \(MetricFormat.compactMemory(host.memUsed))")
                if let w = host.powerWatts {
                    Text("·").foregroundStyle(.tertiary)
                    Text(String(format: "%.1fW", w))
                }
            }
            .font(.system(size: 11.5, weight: .medium, design: .monospaced))
            .foregroundStyle(.secondary)
            .padding(.horizontal, 6)
        }
    }

    private var sidebar: some View {
        List(selection: Binding(
            get: { store.selectedSection },
            set: { if let sec = $0 { store.selectSection(sec) } }
        )) {
            Section("监控") {
                sidebarRow(.overview, badge: store.recentIncidents24h.isEmpty ? nil : "\(store.recentIncidents24h.count)")
                sidebarRow(.timeline, badge: nil)
            }

            Section("硬件") {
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

            Section("系统") {
                sidebarRow(.processes, badge: nil)
                sidebarRow(.daemon, badge: nil)
            }
        }
        .listStyle(.sidebar)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            VStack(spacing: 0) {
                Divider()
                // Quiet footer showing persistent daemon pulse
                Button {
                    store.selectSection(.daemon)
                } label: {
                    HStack(spacing: 8) {
                        Circle()
                            .fill(store.daemonConnected ? LoadTheme.userCPU(scheme) : LoadTheme.systemCPU(scheme))
                            .frame(width: 7, height: 7)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(store.daemonConnected ? "后台运行中" : "后台未启动")
                                .font(.system(size: 11.5, weight: .medium))
                                .foregroundStyle(.primary)
                            if let d = store.liveSnapshot?.daemon {
                                Text("\(MetricFormat.memory(d.selfMemBytes)) · \(d.sampleIntervalSecs)s")
                                    .font(.system(size: 10, design: .monospaced))
                                    .foregroundStyle(.secondary)
                            } else {
                                Text("点击配置后台服务")
                                    .font(.system(size: 10))
                                    .foregroundStyle(.secondary)
                            }
                        }
                        Spacer()
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
    }

    private func sidebarRow(_ section: WorkbenchSection, badge: String?) -> some View {
        let active = store.selectedSection == section
        return HStack(spacing: 8) {
            Image(systemName: section.icon)
                .font(.system(size: 13, weight: active ? .semibold : .regular))
                .foregroundStyle(active ? .primary : .secondary)
                .frame(width: 18)
            Text(section.title)
                .font(.system(size: 13, weight: active ? .medium : .regular))
                .foregroundStyle(active ? .primary : .secondary)
            Spacer()
            if let badge {
                Text(badge)
                    .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 1)
                    .background(Capsule().fill(Color.primary.opacity(0.08)))
            }
        }
        .tag(section)
    }

    @ViewBuilder
    private var detailContent: some View {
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
