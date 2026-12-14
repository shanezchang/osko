import SwiftUI
import UniformTypeIdentifiers

/// Keep the original brush in the workbench. Editing here invalidates the preview
/// immediately but never launches a query until the user asks for another one.
struct DiagnosticSheet: View {
    @Environment(\.dismiss) private var dismiss
    private let isCheck: Bool
    @State private var interval: Bool
    @State private var start: Date
    @State private var end: Date
    @State private var submitted: DiagnosticRequest?

    init(request: DiagnosticRequest) {
        isCheck = request == .doctor
        _submitted = State(initialValue: request)
        let bounds: (Int64, Int64?) = switch request {
        case .point(let ts): (ts, nil)
        case .interval(let from, let to): (from, to)
        case .doctor: (0, nil)
        }
        _interval = State(initialValue: bounds.1 != nil)
        _start = State(initialValue: Date(timeIntervalSince1970: Double(bounds.0)))
        _end = State(initialValue: Date(timeIntervalSince1970: Double(bounds.1 ?? bounds.0)))
    }

    private var draft: DiagnosticRequest {
        if isCheck { return .doctor }
        let from = Int64(start.timeIntervalSince1970)
        return interval ? .interval(from: from, to: Int64(end.timeIntervalSince1970)) : .point(from)
    }

    // macOS DatePicker only exposes hours and minutes. Keep the selected
    // sample's seconds visible and editable without rounding the brush.
    private func timeField(_ label: String, selection: Binding<Date>) -> some View {
        let seconds = Binding<Int>(
            get: { Calendar.current.component(.second, from: selection.wrappedValue) },
            set: { value in
                let date = selection.wrappedValue
                let delta = value - Calendar.current.component(.second, from: date)
                selection.wrappedValue = date.addingTimeInterval(TimeInterval(delta))
            }
        )
        return HStack(spacing: 5) {
            DatePicker(label, selection: selection, displayedComponents: [.date, .hourAndMinute])
            Stepper(value: seconds, in: 0...59) {
                Text(String(format: "%02d", seconds.wrappedValue) + L("s", "秒")).monospacedDigit()
            }
            .accessibilityLabel(label + L(" seconds", "秒数"))
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(isCheck ? L("Recorder Check", "采集自检") : L("Local Diagnostics", "本地诊断"))
                    .font(.headline)
                Spacer()
                Button(L("Close", "关闭")) { dismiss() }.keyboardShortcut(.cancelAction)
            }
            if !isCheck {
                HStack {
                    Picker(L("Scope", "范围"), selection: $interval) {
                        Text(L("Point", "时刻")).tag(false)
                        Text(L("Range", "时段")).tag(true)
                    }
                    .labelsHidden()
                    .pickerStyle(.segmented)
                    .fixedSize()
                    Spacer()
                    Text(interval ? L("Local time · End excluded · Up to 30 days", "本地时间 · 不含结束时刻 · 最长 30 天")
                                  : L("Local time · One point, not a range", "本地时间 · 仅诊断单个时刻"))
                        .font(.caption).foregroundStyle(.secondary)
                }
                HStack(spacing: 14) {
                    timeField(interval ? L("From", "开始") : L("At", "时刻"), selection: $start)
                    if interval {
                        timeField(L("To", "结束"), selection: $end)
                    }
                }
                .datePickerStyle(.field)
                .controlSize(.small)
                .fixedSize()
            }
            Divider()
            Group {
                if let submitted, submitted == draft {
                    DiagnosticPreview(request: submitted).id(submitted)
                } else if (try? draft.arguments()) != nil {
                    Button(L("Preview Report", "预览报告")) { submitted = draft }
                        .keyboardShortcut(.defaultAction)
                } else {
                    Text(DiagnosticFailure.invalidTime.message).foregroundStyle(.secondary)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            Divider()
            Text(isCheck ? L("Local, read-only check. No repairs or restarts. — means unavailable.", "仅在本地只读检查，不修复或重启。— 表示无可用数据。")
                         : L("Includes up to five app names. No paths, PIDs, commands, notes or logs. — means unknown.",
                             "最多包含 5 个应用名，不含路径、PID、命令行、备注和日志。— 表示未知。"))
                .font(.caption).foregroundStyle(.secondary)
        }
        .padding(20)
        .frame(width: 640, height: isCheck ? 380 : 510)
        .onChange(of: draft) { submitted = nil }
    }
}

private struct DiagnosticPreview: View {
    let request: DiagnosticRequest
    @State private var attempt = 0
    @State private var result: Result<DiagnosticReport, DiagnosticFailure>?

    var body: some View {
        VStack {
            switch result {
            case .success(let report):
                ReportContents(report: report)
            case .failure(let error):
                VStack(spacing: 12) {
                    Text(error.message).multilineTextAlignment(.center)
                    Button(L("Try Again", "重试")) { result = nil; attempt += 1 }
                }
            case nil:
                ProgressView(L("Reading local diagnostics…", "正在读取本地诊断…"))
                    .controlSize(.small)
            }
        }
        .task(id: attempt) {
            do {
                let report = try await DiagnosticCLI.run(request, language: AppLocale.shared.language)
                if !Task.isCancelled { result = .success(report) }
            } catch {
                if !Task.isCancelled { result = .failure(error as? DiagnosticFailure ?? .failed) }
            }
        }
    }
}

private struct ReportContents: View {
    let report: DiagnosticReport
    @State private var json = false
    @State private var exporting = false
    @State private var feedback = ""

    var body: some View {
        let content = json ? report.json : report.text
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Picker(L("Format", "格式"), selection: $json) {
                    Text(L("Summary", "摘要")).tag(false)
                    Text("JSON").tag(true)
                }
                .labelsHidden()
                .pickerStyle(.segmented)
                .fixedSize()
                Spacer()
                Text(feedback).font(.caption).foregroundStyle(.secondary)
                Button(L("Save As…", "另存为…")) { exporting = true }
                Button(json ? L("Copy JSON", "复制 JSON") : L("Copy Summary", "复制摘要")) {
                    feedback = ProcessActions.copyToPasteboard(content, localOnly: true)
                        ? L("Copied", "已复制") : L("Copy failed", "复制失败")
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
            }
            ScrollView {
                Text(verbatim: content)
                    .font(json ? .system(.callout, design: .monospaced) : .body)
                    .monospacedDigit()
                    .lineSpacing(3)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(12)
            }
            .id(json)
            .background(Color(nsColor: .textBackgroundColor), in: RoundedRectangle(cornerRadius: 8))
        }
        .onChange(of: json) { feedback = "" }
        .fileExporter(isPresented: $exporting, document: ReportFile(content),
                      contentType: json ? .json : .plainText, defaultFilename: "osko-diagnostics") { result in
            switch result {
            case .success: feedback = L("Saved", "已保存")
            case .failure: feedback = L("Save failed", "保存失败")
            }
        }
    }
}

private struct ReportFile: FileDocument {
    static let readableContentTypes: [UTType] = [.plainText, .json]
    let data: Data
    init(_ content: String) { data = Data(content.utf8) }
    init(configuration: ReadConfiguration) throws { throw CocoaError(.fileReadUnsupportedScheme) }
    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper { FileWrapper(regularFileWithContents: data) }
}

private extension DiagnosticFailure {
    @MainActor var message: String {
        switch self {
        case .invalidTime: L("Choose a time since 1970 or a positive interval of at most 30 days.", "请选择 1970 年以来的时刻，或结束晚于开始且不超过 30 天的时段。")
        case .unavailable: L("No trusted osko CLI could be started. Reinstall the complete Osko app.", "无法启动可信的 osko CLI，请重新安装完整的 Osko 应用。")
        case .incompatible: L("The CLI command or report format is incompatible. Update Osko and its CLI together.", "CLI 命令或报告格式不兼容，请同步更新 Osko 和 CLI。")
        case .timedOut: L("Local diagnostics timed out. Retry or shorten the range.", "本地诊断超时，请重试或缩短时段。")
        case .failed: L("Could not read the local recording. Check history and permissions in Settings.", "无法读取本地记录，请在设置中检查历史数据和读取权限。")
        }
    }
}
