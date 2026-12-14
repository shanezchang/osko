import Foundation

public struct DaemonActionOutcome: Sendable {
    public let success: Bool
    public let message: String
}

/// Manages the local `local.osko.daemon` LaunchAgent cleanly from the UI.
public enum DaemonManager {
    public static let label = "local.osko.daemon"

    public static var isLaunchAgentInstalled: Bool {
        FileManager.default.fileExists(atPath: OskoPaths.launchAgentPlistURL.path)
    }

    /// Finds the bundled `oskod` binary inside `Osko.app/Contents/Helpers/`,
    /// falling back to the installed bin directory or development build folder.
    public static func locateDaemonBinary() -> URL? {
        let fm = FileManager.default
        let candidates: [URL] = [
            Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/oskod"),
            OskoPaths.binDirectory.appendingPathComponent("oskod"),
            URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
                .appendingPathComponent("daemon/target/release/oskod")
        ]
        return candidates.first { fm.isExecutableFile(atPath: $0.path) }
    }

    private static var bundledCLI: URL {
        Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/osko")
    }

    // A data-directory override is not permission to execute code from that directory.
    // Never use the installer's development fallback, the working directory or PATH.
    static func diagnosticCLI() -> URL? {
        let fm = FileManager.default
        let installed = OskoPaths.installationDirectory.appendingPathComponent("bin/osko")
        let candidates = Bundle.main.bundleURL.pathExtension == "app" ? [bundledCLI, installed] : [installed]
        return candidates.first { url in
            guard url.resolvingSymlinksInPath().path == url.path,
                  let attrs = try? fm.attributesOfItem(atPath: url.path),
                  attrs[.type] as? FileAttributeType == .typeRegular,
                  let owner = attrs[.ownerAccountID] as? NSNumber,
                  owner.uint32Value == geteuid() || owner.uint32Value == 0,
                  let mode = attrs[.posixPermissions] as? NSNumber,
                  mode.intValue & 0o022 == 0 else { return false }
            return fm.isExecutableFile(atPath: url.path)
        }
    }

    public static func locateCliBinary() -> URL? {
        let fm = FileManager.default
        let candidates: [URL] = [
            bundledCLI,
            OskoPaths.binDirectory.appendingPathComponent("osko"),
            URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
                .appendingPathComponent("daemon/target/release/osko")
        ]
        return candidates.first { fm.isExecutableFile(atPath: $0.path) }
    }

    public static func installAndStart() async -> DaemonActionOutcome {
        await Task.detached(priority: .userInitiated) {
            let fm = FileManager.default
            guard let sourceBin = locateDaemonBinary() else {
                return DaemonActionOutcome(
                    success: false,
                    message: LStatic(
                        "Bundled oskod binary not found. Run ./scripts/build-app.sh first.",
                        "未找到内置 oskod 采集程序，请先执行 ./scripts/build-app.sh 编译"
                    )
                )
            }
            let appSupport = OskoPaths.dataDirectory
            let binDir = OskoPaths.binDirectory
            let dstDaemon = binDir.appendingPathComponent("oskod")
            let dstCli = binDir.appendingPathComponent("osko")
            let plistURL = OskoPaths.launchAgentPlistURL
            let uid = getuid()

            do {
                try fm.createDirectory(at: binDir, withIntermediateDirectories: true)
                try fm.createDirectory(at: plistURL.deletingLastPathComponent(), withIntermediateDirectories: true)

                if runTool("/bin/launchctl", ["bootout", "gui/\(uid)/\(label)"]) {
                    try? await Task.sleep(for: .seconds(1))
                }

                if sourceBin.standardizedFileURL != dstDaemon.standardizedFileURL {
                    if fm.fileExists(atPath: dstDaemon.path) {
                        try fm.removeItem(at: dstDaemon)
                    }
                    try fm.copyItem(at: sourceBin, to: dstDaemon)
                    try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: dstDaemon.path)
                    guard runTool("/usr/bin/codesign", ["--force", "--sign", "-", dstDaemon.path]) else {
                        return DaemonActionOutcome(
                            success: false,
                            message: LStatic(
                                "Failed to ad-hoc sign oskod binary",
                                "oskod 二进制签名失败，无法在 Apple Silicon 上启动"
                            )
                        )
                    }
                }

                if let srcCli = locateCliBinary(), srcCli.standardizedFileURL != dstCli.standardizedFileURL {
                    if fm.fileExists(atPath: dstCli.path) {
                        try fm.removeItem(at: dstCli)
                    }
                    try fm.copyItem(at: srcCli, to: dstCli)
                    try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: dstCli.path)
                    _ = runTool("/usr/bin/codesign", ["--force", "--sign", "-", dstCli.path])
                }

                let logPath = appSupport.appendingPathComponent("oskod.log").path
                let plistDict: [String: Any] = [
                    "Label": label,
                    "ProgramArguments": [dstDaemon.path],
                    "RunAtLoad": true,
                    "KeepAlive": true,
                    "ProcessType": "Background",
                    "ThrottleInterval": 5,
                    "StandardOutPath": logPath,
                    "StandardErrorPath": logPath
                ]
                let plistData = try PropertyListSerialization.data(
                    fromPropertyList: plistDict,
                    format: .xml,
                    options: 0
                )
                try plistData.write(to: plistURL, options: .atomic)

                _ = runTool("/bin/launchctl", ["enable", "gui/\(uid)/\(label)"])
                let boot = runTool("/bin/launchctl", ["bootstrap", "gui/\(uid)", plistURL.path])
                let started = boot || runTool("/bin/launchctl", ["kickstart", "-k", "gui/\(uid)/\(label)"])
                if started {
                    return DaemonActionOutcome(
                        success: true,
                        message: LStatic(
                            "Background daemon installed and started (auto-starts at login)",
                            "后台采集服务已安装并启动（支持登录自启）"
                        )
                    )
                }
                return DaemonActionOutcome(
                    success: false,
                    message: LStatic(
                        "launchctl failed to start daemon; check system logs",
                        "launchctl 启动失败，请检查系统日志"
                    )
                )
            } catch {
                return DaemonActionOutcome(
                    success: false,
                    message: LStatic(
                        "Install failed: \(error.localizedDescription)",
                        "安装失败：\(error.localizedDescription)"
                    )
                )
            }
        }.value
    }

    public static func restart() async -> DaemonActionOutcome {
        await Task.detached(priority: .userInitiated) {
            let uid = getuid()
            if runTool("/bin/launchctl", ["kickstart", "-k", "gui/\(uid)/\(label)"]) {
                return DaemonActionOutcome(
                    success: true,
                    message: LStatic("Background daemon restarted", "已重启后台采集服务")
                )
            }
            return DaemonActionOutcome(
                success: false,
                message: LStatic(
                    "Restart failed; try reinstalling the background service",
                    "重启失败，请尝试重新安装后台服务"
                )
            )
        }.value
    }

    public static func stop() async -> DaemonActionOutcome {
        await Task.detached(priority: .userInitiated) {
            let uid = getuid()
            let bootedOut = runTool("/bin/launchctl", ["bootout", "gui/\(uid)/\(label)"])
            let stillLoaded = runTool("/bin/launchctl", ["print", "gui/\(uid)/\(label)"])
            if bootedOut || !stillLoaded {
                if !stillLoaded {
                    try? FileManager.default.removeItem(at: OskoPaths.socketURL)
                }
                return DaemonActionOutcome(
                    success: true,
                    message: LStatic(
                        "Background daemon stopped (SQLite history preserved)",
                        "已停止后台采集服务（历史 SQLite 数据已保留）"
                    )
                )
            }
            return DaemonActionOutcome(
                success: false,
                message: LStatic(
                    "Failed to stop LaunchAgent; check launchctl status",
                    "停止后台服务失败，请检查 launchctl 状态"
                )
            )
        }.value
    }

    private static func runTool(_ path: String, _ args: [String]) -> Bool {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: path)
        p.arguments = args
        p.standardOutput = FileHandle.nullDevice
        p.standardError = FileHandle.nullDevice
        do {
            try p.run()
            p.waitUntilExit()
            return p.terminationStatus == 0
        } catch {
            return false
        }
    }
}
