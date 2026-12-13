import Darwin
import Foundation
import MoonshipLink
import Network

struct HostInterface: Identifiable, Equatable, Sendable {
    var id: String { name + "/" + address }
    let name: String
    let address: String
    let loopback: Bool

    static var available: [Self] {
        var start: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&start) == 0, let start else { return [] }
        defer { freeifaddrs(start) }
        var values = [Self]()
        for pointer in sequence(first: start, next: { $0.pointee.ifa_next }) {
            let item = pointer.pointee
            guard (item.ifa_flags & UInt32(IFF_UP)) != 0, let ip = item.ifa_addr,
                ip.pointee.sa_family == AF_INET || ip.pointee.sa_family == AF_INET6
            else { continue }
            var bytes = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            guard
                getnameinfo(ip, socklen_t(ip.pointee.sa_len), &bytes, socklen_t(bytes.count), nil, 0, NI_NUMERICHOST)
                    == 0
            else { continue }
            let host = String(decoding: bytes.prefix(while: { $0 != 0 }).map { UInt8(bitPattern: $0) }, as: UTF8.self)
            guard !host.contains("%"), HostStore.Settings.isUnicast(host) else { continue }
            values.append(
                .init(
                    name: String(cString: item.ifa_name), address: host,
                    loopback: (item.ifa_flags & UInt32(IFF_LOOPBACK)) != 0))
        }
        return values
    }

    var privateLAN: Bool {
        guard name.hasPrefix("en"), let bytes = IPv4Address(address)?.rawValue else { return false }
        return bytes[0] == 10 || (bytes[0] == 192 && bytes[1] == 168)
            || (bytes[0] == 172 && (16...31).contains(bytes[1]))
    }
}

enum Tailscale {
    static var executable: URL? {
        #if DEBUG
            if let root = HostStore.fixtureDirectory { return root.appending(path: ".local/bin/tailscale") }
        #endif
        let home = FileManager.default.homeDirectoryForCurrentUser
        let names = [
            "/usr/local/bin/tailscale", "/opt/homebrew/bin/tailscale",
            home.appending(path: ".local/bin/tailscale").path,
            "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
        ]
        return names.first(where: FileManager.default.isExecutableFile(atPath:)).map { URL(filePath: $0) }
    }

    private static func read(_ args: [String], maximum: Int = 4 << 20) throws -> Data {
        guard let url = executable else { throw LinkFailure.unavailable }
        return try MachineReport.read(url, args: args, maximum: maximum)
    }

    static func address() async -> String? {
        guard let data = try? await TerminalRelay.io({ try read(["ip", "-4"], maximum: 512) }) else { return nil }
        let value = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
        guard TailComputer.isTailAddress(value) else { return nil }
        return value
    }
    static func online() async throws -> [TailComputer] {
        try await TerminalRelay.io { try TailComputer.online(in: read(["status", "--json"])) }
    }
}

enum MachineReport {
    static func read(_ url: URL, args: [String], maximum: Int, emptyAllowed: Bool = false) throws -> Data {
        let process = Process()
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardInput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        process.executableURL = url
        process.arguments = args
        try process.run()
        let file = pipe.fileHandleForReading
        defer {
            try? file.close()
            if process.isRunning { process.terminate() }
        }
        let deadline = ContinuousClock.now + .seconds(4)
        var data = Data()
        while .now < deadline {
            var p = pollfd(fd: file.fileDescriptor, events: Int16(POLLIN), revents: 0)
            let result = Darwin.poll(&p, 1, 200)
            if result == 0 || (result < 0 && errno == EINTR) { continue }
            guard result > 0 else { throw LinkFailure.unavailable }
            let packet = try TerminalRelay.readPacket(file)
            if packet.isEmpty {
                while process.isRunning && ContinuousClock.now < deadline { usleep(2_000) }
                if emptyAllowed, !process.isRunning, process.terminationStatus == 1, data.isEmpty { return data }
                guard !process.isRunning, process.terminationStatus == 0, !data.isEmpty
                else { throw LinkFailure.unavailable }
                return data
            }
            guard packet.count <= maximum - data.count else { throw LinkFailure.overflow }
            data.append(packet)
        }
        throw LinkFailure.timeout
    }
}
