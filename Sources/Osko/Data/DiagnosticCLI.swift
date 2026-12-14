import Darwin
import Foundation

enum DiagnosticFailure: Error, Equatable {
    case invalidTime, unavailable, incompatible, timedOut, failed
}

enum DiagnosticRequest: Hashable, Identifiable, Sendable {
    case point(Int64)
    case interval(from: Int64, to: Int64)
    case doctor

    var id: Self { self }

    func arguments() throws -> [String] {
        let maxUnix: Int64 = 253_402_300_799 // osko_core::parse_local_time
        switch self {
        case .point(let ts):
            guard (0...maxUnix).contains(ts) else { throw DiagnosticFailure.invalidTime }
            return ["why", "--at", String(ts), "--brief", "--json"]
        case .interval(let from, let to):
            guard from >= 0, to <= maxUnix, to > from, to - from <= 30 * 86_400 else { throw DiagnosticFailure.invalidTime }
            return ["diagnose", "--from", String(from), "--to", String(to), "--json"]
        case .doctor:
            return ["doctor", "--json"]
        }
    }
}

/// One actor per explicit preview. The child and its deadline never outlive the request.
actor DiagnosticCLI {
    private let process = Process()
    private var timedOut = false

    private init() {}

    static func run(_ request: DiagnosticRequest, language: AppLanguage) async throws -> DiagnosticReport {
        try await DiagnosticCLI().execute(request, language: language)
    }

    private func execute(_ request: DiagnosticRequest, language: AppLanguage) async throws -> DiagnosticReport {
        let arguments = try request.arguments()
        try Task.checkCancellation()
        guard let binary = DaemonManager.diagnosticCLI() else { throw DiagnosticFailure.unavailable }
        let pipe = Pipe()
        process.executableURL = binary
        process.arguments = arguments
        process.environment = ["HOME": FileManager.default.homeDirectoryForCurrentUser.path,
                               "OSKO_DATA_DIR": OskoPaths.dataDirectory.path]
        process.standardInput = FileHandle.nullDevice
        process.standardOutput = pipe
        // Errors can include paths or database contents. Never echo them into a handoff.
        process.standardError = FileHandle.nullDevice

        let timeout = Task {
            try await Task.sleep(for: .seconds(15))
            stop(timeout: true)
        }
        defer { timeout.cancel() }
        return try await withTaskCancellationHandler {
            try Task.checkCancellation()
            // Drain concurrently, including on cancellation. The termination handler fires
            // after Foundation has reaped the child; don't race EOF against process exit.
            let reader = pipe.fileHandleForReading
            async let bytes = Self.readOutput(reader)
            let status: Int32 = try await withCheckedThrowingContinuation { continuation in
                process.terminationHandler = { child in continuation.resume(returning: child.terminationStatus) }
                do {
                    try process.run()
                } catch {
                    try? pipe.fileHandleForWriting.close()
                    continuation.resume(throwing: DiagnosticFailure.unavailable)
                }
            }
            try Task.checkCancellation()
            if timedOut { throw DiagnosticFailure.timedOut }
            if status == 2 { throw DiagnosticFailure.incompatible } // CLI parser rejected the command/flag.
            guard status == 0 else { throw DiagnosticFailure.failed }
            return try await DiagnosticReport(data: bytes, request: request, language: language)
        } onCancel: {
            Task { await self.stop(timeout: false) }
        }
    }

    private func stop(timeout: Bool) {
        guard process.isRunning else { return }
        timedOut = timeout
        // This is our own read-only, non-interactive child, never a PID from telemetry.
        Darwin.kill(process.processIdentifier, SIGKILL)
    }

    private static func readOutput(_ handle: FileHandle) async throws -> Data {
        try await withCheckedThrowingContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                defer { try? handle.close() }
                do {
                    var data = Data()
                    while let chunk = try handle.read(upToCount: 8192), !chunk.isEmpty {
                        guard data.count + chunk.count <= 128 * 1024 else { throw DiagnosticFailure.incompatible }
                        data.append(chunk)
                    }
                    continuation.resume(returning: data)
                } catch {
                    continuation.resume(throwing: DiagnosticFailure.incompatible)
                }
            }
        }
    }
}
