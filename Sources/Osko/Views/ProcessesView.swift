import SwiftUI

struct ProcessesView: View {
    @Bindable var store: WorkbenchStore
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        processListPane
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .inspector(
                isPresented: Binding(
                    get: { store.selectedGroup != nil },
                    set: { if !$0 { store.selectGroup(nil) } }
                )
            ) {
                if let group = store.selectedGroup {
                    ProcessInspectorPanel(store: store, group: group)
                        .id(group.key)
                        .inspectorColumnWidth(min: 316, ideal: 348, max: 400)
                }
            }
    }

    private var processListPane: some View {
        let projection = store.processGroupsProjection
        let groups = projection.visible
        let totalCount = projection.totalCount
        let compactColumns = store.selectedGroup != nil
        let isQueryEmpty = store.searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let maxCpu = max(25.0, groups.map(\.cpu30s).max() ?? 25.0)
        let maxMem = max(UInt64(512 * 1_048_576), groups.map(\.memBytes).max() ?? 1)

        return VStack(spacing: 0) {
            // Pinned Floating Liquid Glass Controls Deck
            ScrollView(.horizontal, showsIndicators: false) {
                GlassEffectContainer(spacing: 10) {
                    HStack(spacing: 10) {
                        HStack(spacing: 6) {
                            Image(systemName: "magnifyingglass")
                                .font(.system(size: 11.5))
                                .foregroundStyle(.secondary)
                            TextField(L("Search app, process, PID, or port…", "搜索应用、进程名、PID 或端口…"), text: $store.searchText)
                                .textFieldStyle(.plain)
                                .font(.system(size: 12.5))
                            if !store.searchText.isEmpty {
                                Button {
                                    store.searchText = ""
                                } label: {
                                    Image(systemName: "xmark.circle.fill")
                                        .font(.system(size: 11.5))
                                        .foregroundStyle(.tertiary)
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel(L("Clear search", "清除搜索"))
                            }
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6.5)
                        .glassEffect(.regular.interactive(), in: Capsule())
                        .frame(minWidth: 180, idealWidth: 240, maxWidth: 276)

                        GlassSegmentedControl(
                            items: ProcessCategoryFilter.allCases,
                            selection: $store.categoryFilter,
                            label: \.label
                        )

                        Spacer(minLength: 4)

                        Menu {
                            ForEach(ProcessSortKey.allCases) { key in
                                Button {
                                    store.processSort = key
                                } label: {
                                    if store.processSort == key {
                                        Label(L("Sort: \(key.label)", "按 \(key.label)"), systemImage: "checkmark")
                                    } else {
                                        Text(L("Sort: \(key.label)", "按 \(key.label)"))
                                    }
                                }
                            }
                        } label: {
                            HStack(spacing: 5) {
                                Image(systemName: "arrow.up.arrow.down")
                                    .font(.system(size: 10.5, weight: .semibold))
                                Text(L("By \(store.processSort.label)", "按 \(store.processSort.label)"))
                                    .font(.system(size: 11.5, weight: .medium))
                                    .lineLimit(1)
                            }
                            .padding(.horizontal, 11)
                            .padding(.vertical, 6)
                            .contentShape(Capsule())
                        }
                        .buttonStyle(.plain)
                        .glassEffect(.regular.interactive(), in: Capsule())
                    }
                }
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 12)

            // Column Header
            HStack(spacing: 10) {
                Text(L("App", "应用")).frame(maxWidth: .infinity, alignment: .leading)
                Text("CPU 30s").frame(width: compactColumns ? 96 : 118, alignment: .trailing)
                Text(L("Memory", "内存")).frame(width: compactColumns ? 92 : 122, alignment: .trailing)
                if !compactColumns {
                    Text(L("Wakeups/s", "唤醒/s")).frame(width: 64, alignment: .trailing)
                    Text(L("Disk", "磁盘")).frame(width: 72, alignment: .trailing)
                }
            }
            .font(.system(size: 11, weight: .medium))
            .foregroundStyle(.tertiary)
            .padding(.horizontal, 22)
            .padding(.bottom, 6)

            Divider()

            ScrollView {
                LazyVStack(spacing: 2) {
                    ForEach(groups) { group in
                        ProcessGroupRow(
                            group: group,
                            maxCpu: maxCpu,
                            maxMem: maxMem,
                            compactColumns: compactColumns,
                            isSelected: store.selectedGroupKey == group.key,
                            onSelect: {
                                if store.selectedGroupKey == group.key {
                                    store.selectGroup(nil)
                                } else {
                                    store.selectGroup(group.key)
                                }
                            }
                        )
                    }

                    if isQueryEmpty && totalCount > 20 {
                        HStack {
                            Spacer()
                            Button {
                                store.showAllProcesses.toggle()
                            } label: {
                                Text(store.showAllProcesses
                                    ? L("Show Top 20 Only", "仅显示前 20 项")
                                    : L("Show All \(totalCount) Items", "显示全部 \(totalCount) 项"))
                                    .font(.system(size: 12, weight: .medium))
                                    .foregroundStyle(.secondary)
                                    .padding(.horizontal, 14)
                                    .padding(.vertical, 6)
                                    .background(Capsule().fill(Color.primary.opacity(scheme == .dark ? 0.08 : 0.05)))
                                    .overlay(Capsule().strokeBorder(LoadTheme.hairline(scheme), lineWidth: 0.7))
                            }
                            .buttonStyle(.plain)
                            Spacer()
                        }
                        .padding(.vertical, 12)
                    }
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
            }
            .softTopScrollEdge()
        }
    }
}

private struct ProcessGroupRow: View {
    let group: AppGroupDTO
    let maxCpu: Double
    let maxMem: UInt64
    let compactColumns: Bool
    let isSelected: Bool
    let onSelect: () -> Void

    @Environment(\.colorScheme) private var scheme
    @State private var isHovered = false

    var body: some View {
        Button(action: onSelect) {
            HStack(spacing: 10) {
                AppIconView(bundlePath: group.bundlePath, category: group.category, size: 22)

                HStack(spacing: 6) {
                    Text(group.name)
                        .font(.system(size: 12.5, weight: .medium))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                    if group.processCount > 1 {
                        Text(String(group.processCount))
                            .font(.system(size: 10, design: .monospaced))
                            .foregroundStyle(.tertiary)
                            .padding(.horizontal, 4)
                            .padding(.vertical, 0.5)
                            .background(Capsule().fill(Color.primary.opacity(0.06)))
                    }
                    if let firstPort = group.listeningPorts.first {
                        let portLabel = group.listeningPorts.count > 1
                            ? ":\(String(firstPort)) +\(group.listeningPorts.count - 1)"
                            : ":\(String(firstPort))"
                        Text(portLabel)
                            .font(.system(size: 10, weight: .medium, design: .monospaced))
                            .foregroundStyle(LoadTheme.memoryApp(scheme))
                            .padding(.horizontal, 5)
                            .padding(.vertical, 0.5)
                            .background(Capsule().fill(LoadTheme.memoryApp(scheme).opacity(0.11)))
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)

                // CPU 30s
                HStack(spacing: 6) {
                    if !compactColumns {
                        MicroMetricBar(
                            ratio: group.cpu30s / maxCpu,
                            color: LoadTheme.cpuBarColor(percent: group.cpu30s, scheme: scheme),
                            width: 48,
                            height: 5
                        )
                    }
                    Text(MetricFormat.percent(group.cpu30s))
                        .font(.system(size: 12, weight: group.cpu30s >= 20 ? .semibold : .regular, design: .monospaced))
                        .foregroundStyle(.primary)
                        .frame(width: 54, alignment: .trailing)
                }
                .frame(width: compactColumns ? 96 : 118, alignment: .trailing)

                // Memory
                HStack(spacing: 6) {
                    if !compactColumns {
                        MicroMetricBar(
                            ratio: Double(group.memBytes) / Double(maxMem),
                            color: LoadTheme.memoryApp(scheme),
                            width: 36,
                            height: 5
                        )
                    }
                    Text(MetricFormat.memory(group.memBytes, approximate: group.hasRss && group.footprintBytes == nil))
                        .font(.system(size: 11.5, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .frame(width: 74, alignment: .trailing)
                }
                .frame(width: compactColumns ? 92 : 122, alignment: .trailing)

                if !compactColumns {
                    // Wakeups/s
                    Text(group.wakeupsPerSec >= 1 ? String(format: "%.0f", group.wakeupsPerSec) : "—")
                        .font(.system(size: 11.5, design: .monospaced))
                        .foregroundStyle(group.wakeupsPerSec >= 300 ? LoadTheme.systemCPU(scheme) : .secondary)
                        .frame(width: 64, alignment: .trailing)

                    // Disk rate
                    Text(group.diskTotalBps >= 1024 ? MetricFormat.rate(group.diskTotalBps) : "—")
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(.secondary)
                        .frame(width: 72, alignment: .trailing)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
            .background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(
                        isSelected
                            ? LoadTheme.selectionFill(scheme)
                            : (isHovered ? Color.primary.opacity(scheme == .dark ? 0.045 : 0.03) : Color.clear)
                    )
            )
            .overlay(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .strokeBorder(isSelected ? LoadTheme.selectionBorder(scheme) : Color.clear, lineWidth: 0.75)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isSelected ? .isSelected : [])
        .onHover { isOver in
            if isHovered != isOver {
                isHovered = isOver
            }
        }
    }
}

struct ProcessInspectorPanel: View {
    @Bindable var store: WorkbenchStore
    let group: AppGroupDTO
    @Environment(\.colorScheme) private var scheme

    @State private var confirmForceKillGroup = false
    @State private var pendingKillProcess: ProcessItemDTO?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Pinned Header & Liquid Glass Action Bar (outside ScrollView for 120Hz scrolling)
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 10) {
                    AppIconView(bundlePath: group.bundlePath, category: group.category, size: 34)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(group.name)
                            .font(.system(size: 14, weight: .semibold))
                            .lineLimit(1)
                        Text(L(
                            "\(group.categoryLabel) · \(group.processCount) proc · \(group.attributionLabel)",
                            "\(group.categoryLabel) · \(group.processCount) 个进程 · \(group.attributionLabel)"
                        ))
                            .font(.system(size: 11))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    Spacer()
                    Button {
                        store.selectGroup(nil)
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(.secondary)
                            .frame(width: 22, height: 22)
                            .background(Circle().fill(Color.primary.opacity(0.06)))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(L("Close inspector", "关闭检查器"))
                }

                GlassEffectContainer(spacing: 8) {
                    HStack(spacing: 8) {
                        if ProcessActions.canTerminateGroup(group) {
                            Button(L("Quit", "安全退出")) {
                                store.terminateGroup(group, force: false)
                            }
                            .buttonStyle(.glass)
                            .controlSize(.small)

                            Button(L("Force Quit", "强制结束"), role: .destructive) {
                                confirmForceKillGroup = true
                            }
                            .buttonStyle(.glass)
                            .controlSize(.small)
                        }

                        if let path = group.bundlePath ?? group.processes.first?.path {
                            Button {
                                ProcessActions.revealInFinder(path: path)
                            } label: {
                                Image(systemName: "folder")
                            }
                            .buttonStyle(.glass)
                            .controlSize(.small)
                            .help(L("Reveal in Finder", "在 Finder 中显示"))
                        }

                        Button {
                            let text = ProcessActions.diagnosticReport(for: group, cmdlines: store.inspectedCmdlines)
                            ProcessActions.copyToPasteboard(text)
                            store.showToast(L("Copied summary for \"\(group.name)\"", "已复制「\(group.name)」摘要"), isError: false)
                        } label: {
                            Image(systemName: "doc.on.doc")
                        }
                        .buttonStyle(.glass)
                        .controlSize(.small)
                        .help(L("Copy process summary", "复制进程摘要"))

                        Spacer(minLength: 0)
                    }
                }
            }
            .padding(14)

            Divider()

            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    // Key metrics grid (static 2x2)
                    VStack(spacing: 8) {
                        HStack(spacing: 8) {
                            inspectorStat("CPU 30s", MetricFormat.percent(group.cpu30s), LoadTheme.userCPU(scheme))
                            inspectorStat(L("Memory", "内存"), MetricFormat.memory(group.memBytes, approximate: group.hasRss && group.footprintBytes == nil), LoadTheme.memoryApp(scheme))
                        }
                        HStack(spacing: 8) {
                            inspectorStat(L("Wakeups", "后台唤醒"), String(format: "%.0f /s", group.wakeupsPerSec), LoadTheme.systemCPU(scheme))
                            inspectorStat(L("Disk I/O", "磁盘 I/O"), MetricFormat.rate(group.diskTotalBps), .secondary)
                        }
                    }

                    if !group.listeningPorts.isEmpty {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(L("Listening Ports", "监听端口"))
                                .font(.system(size: 11, weight: .semibold))
                                .foregroundStyle(.secondary)
                            Text(group.listeningPorts.map { ":\($0)" }.joined(separator: "  "))
                                .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                                .foregroundStyle(LoadTheme.memoryApp(scheme))
                        }
                    }

                    if let bp = group.bundlePath {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(L("Bundle Path", "应用路径"))
                                .font(.system(size: 11, weight: .semibold))
                                .foregroundStyle(.secondary)
                            Text(bp)
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundStyle(.secondary)
                                .textSelection(.enabled)
                        }
                    }

                    Divider()

                    // Sub-processes
                    VStack(alignment: .leading, spacing: 8) {
                        Text(L("Sub-processes · \(group.processes.count)", "子进程 · \(group.processes.count)"))
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundStyle(.secondary)

                        ForEach(group.processes.prefix(32)) { proc in
                            let cmd = store.inspectedCmdlines[proc.pid]
                            let hint = ProcessRoleHint.extract(name: proc.name, commandLine: cmd, language: AppLocale.shared.language)
                            VStack(alignment: .leading, spacing: 3) {
                                HStack(spacing: 6) {
                                    Text(proc.name)
                                        .font(.system(size: 12, weight: .medium))
                                        .lineLimit(1)
                                    Text("PID \(MetricFormat.pid(proc.pid))")
                                        .font(.system(size: 10.5, design: .monospaced))
                                        .foregroundStyle(.tertiary)
                                    Spacer()
                                    Text(MetricFormat.percent(proc.cpuPct))
                                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                    Text(MetricFormat.memory(proc.memBytes, approximate: proc.memIsRss))
                                        .font(.system(size: 11, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                }

                                HStack(spacing: 6) {
                                    if let hint {
                                        Text(hint)
                                            .font(.system(size: 10.5))
                                            .foregroundStyle(LoadTheme.memoryApp(scheme))
                                            .lineLimit(1)
                                    } else {
                                        Text(proc.sourceLabel)
                                            .font(.system(size: 10))
                                            .foregroundStyle(.tertiary)
                                    }
                                    Spacer()
                                    if ProcessActions.canTerminate(pid: proc.pid, uid: proc.uid, name: proc.name, path: proc.path) {
                                        Button(L("Stop", "停止")) {
                                            pendingKillProcess = proc
                                        }
                                        .buttonStyle(.link)
                                        .font(.system(size: 10.5))
                                    }
                                }
                            }
                            .padding(8)
                            .background(
                                RoundedRectangle(cornerRadius: 7, style: .continuous)
                                    .fill(Color.primary.opacity(scheme == .dark ? 0.04 : 0.025))
                            )
                        }
                    }
                }
                .padding(14)
            }
        }
        .confirmationDialog(
            L(
                "Force quit all user processes for \"\(group.name)\"?",
                "确定要强制结束「\(group.name)」的全部用户进程吗？"
            ),
            isPresented: $confirmForceKillGroup,
            titleVisibility: .visible
        ) {
            Button(L("Force Quit (SIGKILL)", "强制结束 (SIGKILL)"), role: .destructive) {
                store.terminateGroup(group, force: true)
            }
            Button(L("Cancel", "取消"), role: .cancel) {}
        } message: {
            Text(L("Unsaved documents and state will be lost.", "未保存的文档与工作状态将会丢失。"))
        }
        .confirmationDialog(
            L(
                "Stop sub-process \(pendingKillProcess?.name ?? "") (PID \(pendingKillProcess.map { MetricFormat.pid($0.pid) } ?? ""))?",
                "停止子进程 \(pendingKillProcess?.name ?? "") (PID \(pendingKillProcess.map { MetricFormat.pid($0.pid) } ?? ""))？"
            ),
            isPresented: Binding(
                get: { pendingKillProcess != nil },
                set: { if !$0 { pendingKillProcess = nil } }
            ),
            titleVisibility: .visible
        ) {
            if let proc = pendingKillProcess {
                Button(L("Graceful Stop (SIGTERM)", "安全停止 (SIGTERM)")) {
                    store.terminateProcess(pid: proc.pid, uid: proc.uid, startedUs: proc.startedUs, name: proc.name, path: proc.path, force: false)
                    pendingKillProcess = nil
                }
                Button(L("Force Quit (SIGKILL)", "强制结束 (SIGKILL)"), role: .destructive) {
                    store.terminateProcess(pid: proc.pid, uid: proc.uid, startedUs: proc.startedUs, name: proc.name, path: proc.path, force: true)
                    pendingKillProcess = nil
                }
            }
            Button(L("Cancel", "取消"), role: .cancel) { pendingKillProcess = nil }
        }
    }

    private func inspectorStat(_ label: String, _ value: String, _ color: Color) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 4) {
                Circle().fill(color).frame(width: 5, height: 5)
                Text(label).font(.system(size: 10.5)).foregroundStyle(.secondary)
            }
            Text(value)
                .font(.system(size: 14, weight: .semibold, design: .monospaced))
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(9)
        .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.primary.opacity(scheme == .dark ? 0.04 : 0.03)))
    }
}
