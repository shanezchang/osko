import Darwin
import Dispatch
import Foundation

public enum DaemonClientError: Error, Sendable {
    case socketUnavailable
    case pathTooLong
    case connectFailed(Int32)
    case ioFailed
    case responseTooLarge
    case serverError(String)
    case decodeFailed
}

private struct IpcResponseEnvelope: Decodable, Sendable {
    let status: String
    let data: LiveSnapshotDTO?
    let map: [String: String]?
    let pid: Int32?
    let version: String?
    let message: String?
}

/// Ultra-lightweight POSIX AF_UNIX client speaking newline-delimited JSON to `oskod.sock`.
/// Blocking POSIX socket I/O runs on a dedicated serial DispatchQueue so Swift's cooperative pool never stalls.
public actor DaemonClient {
    private static let maxResponseBytes = 16 * 1024 * 1024

    private let socketPath: String
    private let ioQueue = DispatchQueue(label: "local.osko.daemon-client", qos: .userInitiated)

    public init(socketPath: String = OskoPaths.socketURL.path) {
        self.socketPath = socketPath
    }

    public func ping() async throws -> (pid: Int32, version: String) {
        let env = try await roundTrip(payload: "{\"cmd\":\"ping\"}\n")
        if env.status == "pong", let pid = env.pid, let version = env.version {
            return (pid, version)
        }
        throw DaemonClientError.serverError(env.message ?? "unexpected ping reply")
    }

    public func fetchLive() async throws -> LiveSnapshotDTO {
        let env = try await roundTrip(payload: "{\"cmd\":\"live\"}\n")
        if env.status == "live", let data = env.data {
            return data
        }
        throw DaemonClientError.serverError(env.message ?? "unavailable")
    }

    public func fetchCmdlines(pids: [Int32]) async throws -> [Int32: String] {
        guard !pids.isEmpty else { return [:] }
        let limited = Array(pids.prefix(64))
        let pidList = limited.map(String.init).joined(separator: ",")
        let env = try await roundTrip(payload: "{\"cmd\":\"cmdlines\",\"pids\":[\(pidList)]}\n")
        if env.status == "cmdlines", let raw = env.map {
            var out: [Int32: String] = [:]
            for (k, v) in raw {
                if let pid = Int32(k) {
                    out[pid] = v
                }
            }
            return out
        }
        return [:]
    }

    private func roundTrip(payload: String) async throws -> IpcResponseEnvelope {
        let path = self.socketPath
        let queue = self.ioQueue
        return try await withCheckedThrowingContinuation { continuation in
            queue.async {
                do {
                    let env = try Self.syncRoundTrip(socketPath: path, payload: payload)
                    continuation.resume(returning: env)
                } catch {
                    continuation.resume(throwing: error)
                }
            }
        }
    }

    private nonisolated static func syncRoundTrip(socketPath: String, payload: String) throws -> IpcResponseEnvelope {
        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw DaemonClientError.socketUnavailable }
        defer { Darwin.close(fd) }

        var nosig: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &nosig, socklen_t(MemoryLayout<Int32>.size))

        var tv = timeval(tv_sec: 2, tv_usec: 0)
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, socklen_t(MemoryLayout<timeval>.size))
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, socklen_t(MemoryLayout<timeval>.size))

        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let pathBytes = Array(socketPath.utf8)
        let maxLen = MemoryLayout.size(ofValue: addr.sun_path)
        guard pathBytes.count < maxLen else {
            throw DaemonClientError.pathTooLong
        }
        withUnsafeMutableBytes(of: &addr.sun_path) { buf in
            buf.initializeMemory(as: UInt8.self, repeating: 0)
            for (i, b) in pathBytes.enumerated() {
                buf[i] = b
            }
        }
        let addrLen = socklen_t(MemoryLayout<sockaddr_un>.size)
        var rc: Int32 = -1
        repeat {
            rc = withUnsafePointer(to: &addr) { ptr in
                ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                    Darwin.connect(fd, sa, addrLen)
                }
            }
        } while rc < 0 && errno == EINTR
        guard rc == 0 else {
            throw DaemonClientError.connectFailed(errno)
        }

        let sendData = Array(payload.utf8)
        var sent = 0
        while sent < sendData.count {
            let n = sendData.withUnsafeBytes { raw in
                Darwin.send(fd, raw.baseAddress!.advanced(by: sent), sendData.count - sent, 0)
            }
            if n < 0 && errno == EINTR { continue }
            if n <= 0 { throw DaemonClientError.ioFailed }
            sent += n
        }

        var responseData = Data()
        responseData.reserveCapacity(65536)
        var chunk = [UInt8](repeating: 0, count: 16384)
        while true {
            let n = Darwin.recv(fd, &chunk, chunk.count, 0)
            if n > 0 {
                if let nlIdx = chunk[0..<n].firstIndex(of: 0x0A) {
                    if responseData.count + nlIdx > maxResponseBytes {
                        throw DaemonClientError.responseTooLarge
                    }
                    responseData.append(contentsOf: chunk[0..<nlIdx])
                    break
                }
                if responseData.count + n > maxResponseBytes {
                    throw DaemonClientError.responseTooLarge
                }
                responseData.append(contentsOf: chunk[0..<n])
            } else if n == 0 {
                break
            } else {
                if errno == EINTR { continue }
                throw DaemonClientError.ioFailed
            }
        }

        guard !responseData.isEmpty else { throw DaemonClientError.ioFailed }
        do {
            return try JSONDecoder().decode(IpcResponseEnvelope.self, from: responseData)
        } catch {
            throw DaemonClientError.decodeFailed
        }
    }
}
