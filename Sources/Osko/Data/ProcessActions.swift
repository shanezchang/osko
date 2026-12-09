import AppKit
import Darwin
import Foundation

public enum ProcessActionOutcome: Sendable, Equatable {
    case succeeded(String)
    case failed(String)
}

public enum ProcessRoleHint {
    /// Derives a concise, human-scannable hint from a process's command line.
    public static func extract(name: String, commandLine: String?, language: AppLanguage? = nil) -> String? {
        guard let commandLine, !commandLine.isEmpty else { return nil }
        let lowerName = name.lowercased()

        if lowerName.contains("plugin-container") {
            if commandLine.contains(" tab") || commandLine.hasSuffix("tab") {
                return LStatic("Web Content Tab", "网页标签页进程 (Content)", language: language)
            }
            if commandLine.contains("rdd") {
                return LStatic("Media Decoder (RDD)", "媒体解码进程 (RDD)", language: language)
            }
            if commandLine.contains("utility") {
                return LStatic("Audio / Utility Sandbox", "音频/工具沙箱进程", language: language)
            }
            if commandLine.contains("socket") {
                return LStatic("Network Socket Process", "网络 Socket 进程", language: language)
            }
            if commandLine.contains("gpu") {
                return LStatic("GPU Compositor", "GPU 合成进程", language: language)
            }
        }

        if let typeFlag = flagValue("--type=", in: commandLine) {
            switch typeFlag {
            case "renderer":
                return commandLine.contains("--extension-process")
                    ? LStatic("Extension Renderer", "扩展渲染进程", language: language)
                    : LStatic("Web Renderer", "页面渲染进程 (Renderer)", language: language)
            case "gpu-process":
                return LStatic("GPU Process", "GPU 渲染进程", language: language)
            case "utility":
                if let sub = flagValue("--utility-sub-type=", in: commandLine) {
                    let short = sub.split(separator: ".").last.map(String.init) ?? sub
                    return LStatic("Service (\(short))", "服务进程 (\(short))", language: language)
                }
                return LStatic("Utility Service", "后台服务进程 (Utility)", language: language)
            default:
                return "Helper (\(typeFlag))"
            }
        }

        let runtimes = ["node", "bun", "deno", "python", "python3", "ruby", "java", "cargo", "rustc", "swift", "swiftc", "clang"]
        if runtimes.contains(where: { lowerName == $0 || lowerName.hasPrefix($0 + ".") }) {
            let tokens = commandLine.split(whereSeparator: \.isWhitespace).map(String.init)
            if lowerName == "rustc", let crate = valueAfter("--crate-name", in: tokens) {
                return LStatic("Compiling crate: \(crate)", "编译 crate: \(crate)", language: language)
            }
            if lowerName == "swiftc", let mod = valueAfter("-module-name", in: tokens) {
                return LStatic("Compiling module: \(mod)", "编译模块: \(mod)", language: language)
            }
            for token in tokens.dropFirst() {
                if token.hasPrefix("-") { continue }
                let clean = token.split(separator: "/").last.map(String.init) ?? token
                if !clean.isEmpty { return clean }
            }
        }
        return nil
    }

    private static func flagValue(_ prefix: String, in text: String) -> String? {
        guard let range = text.range(of: prefix) else { return nil }
        let tail = text[range.upperBound...]
        let end = tail.firstIndex(where: \.isWhitespace) ?? tail.endIndex
        let val = String(tail[..<end])
        return val.isEmpty ? nil : val
    }

    private static func valueAfter(_ flag: String, in tokens: [String]) -> String? {
        guard let idx = tokens.firstIndex(of: flag), idx + 1 < tokens.count else { return nil }
        return tokens[idx + 1]
    }
}

@MainActor
public enum ProcessActions {
    private nonisolated static let currentUID: UInt32 = getuid()
    private nonisolated static let selfPID: Int32 = ProcessInfo.processInfo.processIdentifier

    public nonisolated static func canTerminate(pid: Int32, uid: UInt32) -> Bool {
        uid == currentUID && pid > 1 && pid != selfPID
    }

    public static func terminateProcess(pid: Int32, uid: UInt32, name: String, force: Bool) -> ProcessActionOutcome {
        guard canTerminate(pid: pid, uid: uid) else {
            return .failed(L(
                "No permission to stop system or other users' process (PID \(pid))",
                "无权限结束系统或其他用户进程 (PID \(pid))"
            ))
        }
        if !force, let app = NSRunningApplication(processIdentifier: pid), app.terminate() {
            return .succeeded(L(
                "Requested graceful quit for \(name) (PID \(pid))",
                "已请求安全退出 \(name)（PID \(pid)）"
            ))
        }
        let sig = force ? SIGKILL : SIGTERM
        if kill(pid, sig) == 0 || errno == ESRCH {
            return .succeeded(
                force
                    ? L("Force quit \(name) (PID \(pid))", "已强制结束 \(name)（PID \(pid)）")
                    : L("Sent stop signal to \(name) (PID \(pid))", "已发送停止信号给 \(name)（PID \(pid)）")
            )
        }
        let errStr = String(cString: strerror(errno))
        return .failed(L("Action failed: \(errStr)", "操作失败：\(errStr)"))
    }

    public static func terminateGroup(_ group: AppGroupDTO, force: Bool) -> ProcessActionOutcome {
        let targets = group.processes.filter { canTerminate(pid: $0.pid, uid: $0.uid) }
        guard !targets.isEmpty else {
            return .failed(L(
                "\"\(group.name)\" is a system process or the current app and cannot be stopped here",
                "「\(group.name)」为系统进程或当前应用，无法在此结束"
            ))
        }
        if !force {
            for p in targets {
                if let app = NSRunningApplication(processIdentifier: p.pid),
                   app.activationPolicy == .regular,
                   app.terminate()
                {
                    return .succeeded(L(
                        "Requested graceful quit for \"\(group.name)\"",
                        "已请求安全退出应用「\(group.name)」"
                    ))
                }
            }
        }
        let sig = force ? SIGKILL : SIGTERM
        var signaled = 0
        var lastErr: Int32 = 0
        for p in targets {
            if kill(p.pid, sig) == 0 || errno == ESRCH {
                signaled += 1
            } else {
                lastErr = errno
            }
        }
        if signaled > 0 {
            return .succeeded(
                force
                    ? L("Force quit \"\(group.name)\" (\(signaled) processes)", "已强制结束「\(group.name)」（\(signaled) 个进程）")
                    : L("Requested quit for \"\(group.name)\" (\(signaled) processes)", "已请求退出「\(group.name)」（\(signaled) 个进程）")
            )
        }
        let errStr = String(cString: strerror(lastErr))
        return .failed(L("Failed to stop: \(errStr)", "结束失败：\(errStr)"))
    }

    public static func revealInFinder(path: String) {
        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
    }

    public static func copyToPasteboard(_ text: String) {
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setString(text, forType: .string)
    }

    public static func diagnosticReport(for group: AppGroupDTO, cmdlines: [Int32: String]) -> String {
        var lines: [String] = []
        lines.append(L("Osko Process Summary — \(group.name)", "Osko 进程摘要 — \(group.name)"))
        if let bid = group.bundleId { lines.append("Bundle ID: \(bid)") }
        if let bp = group.bundlePath { lines.append(L("Path: \(bp)", "路径: \(bp)")) }
        lines.append(L(
            "Category: \(group.categoryLabel) | Attribution: \(group.attributionLabel)",
            "类别: \(group.categoryLabel) | 归属: \(group.attributionLabel)"
        ))
        let ports = group.listeningPorts.map { ":\($0)" }.joined(separator: ", ")
        if !ports.isEmpty { lines.append(L("Listening Ports: \(ports)", "监听端口: \(ports)")) }
        let memStr = MetricFormat.memory(group.memBytes, approximate: group.hasRss && group.footprintBytes == nil)
        lines.append(
            L(
                String(format: "CPU 30s: %.1f%% | CPU Live: %.1f%% | Memory: %@ | Wakeups: %.0f/s | Processes: %d", group.cpu30s, group.cpuInstant, memStr, group.wakeupsPerSec, group.processCount),
                String(format: "CPU 30s: %.1f%% | CPU 即时: %.1f%% | 内存: %@ | 唤醒: %.0f/s | 进程数: %d", group.cpu30s, group.cpuInstant, memStr, group.wakeupsPerSec, group.processCount)
            )
        )
        lines.append("")
        lines.append(L("Sub-processes (top 15):", "子进程（前 15 项）："))
        for p in group.processes.prefix(15) {
            let cpuStr = p.cpuPct.map { String(format: "%.1f%%", $0) } ?? "—"
            let pMemStr = MetricFormat.memory(p.memBytes, approximate: p.memIsRss)
            lines.append("- \(p.name) [PID \(p.pid), PPID \(p.ppid), \(p.sourceLabel)] CPU \(cpuStr) | MEM \(pMemStr)")
            if let path = p.path { lines.append(L("  Path: \(path)", "  路径: \(path)")) }
            if let cmd = cmdlines[p.pid], !cmd.isEmpty { lines.append(L("  Cmd: \(cmd)", "  命令: \(cmd)")) }
        }
        return lines.joined(separator: "\n")
    }
}
