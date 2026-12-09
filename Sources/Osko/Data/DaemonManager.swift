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

    public static func locateCliBinary() -> URL? {
        let fm = FileManager.default
        let candidates: [URL] = [
            Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/osko"),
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
                    _ = runTool("/usr/bin/codesign", ["--force", "--sign", "-", dstDaemon.path])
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
                let plistContent = """
                <?xml version="1.0" encoding="UTF-8"?>
                <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
                <plist version="1.0">
                <dict>
                  <key>Label</key>
                  <string>\(label)</string>
                  <key>ProgramArguments</key>
                  <array>
                    <string>\(dstDaemon.path)</string>
                  </array>
                  <key>RunAtLoad</key>
                  <true/>
                  <key>KeepAlive</key>
                  <true/>
                  <key>ProcessType</key>
                  <string>Background</string>
                  <key>ThrottleInterval</key>
                  <integer>5</integer>
                  <key>StandardOutPath</key>
                  <string>\(logPath)</string>
                  <key>StandardErrorPath</key>
                  <string>\(logPath)</string>
                </dict>
                </plist>
                """
                try plistContent.write(to: plistURL, atomically: true, encoding: .utf8)

                let boot = runTool("/bin/launchctl", ["bootstrap", "gui/\(uid)", plistURL.path])
                let kick = runTool("/bin/launchctl", ["kickstart", "-k", "gui/\(uid)/\(label)"])
                if boot || kick {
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
            _ = runTool("/bin/launchctl", ["bootout", "gui/\(uid)/\(label)"])
            try? FileManager.default.removeItem(at: OskoPaths.socketURL)
            return DaemonActionOutcome(
                success: true,
                message: LStatic(
                    "Background daemon stopped (SQLite history preserved)",
                    "已停止后台采集服务（历史 SQLite 数据已保留）"
                )
            )
        }.value
    }

    private static func runTool(_ path: String, _ args: [String]) -> Bool {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: path)
        p.arguments = args
        p.standardOutput = Pipe()
        p.standardError = Pipe()
        do {
            try p.run()
            p.waitUntilExit()
            return p.terminationStatus == 0
        } catch {
            return false
        }
    }
}
