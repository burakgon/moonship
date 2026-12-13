import AppKit
import Darwin
import Foundation
import MoonshipLink
import Network

enum WebApps {
    /// One confirmed stream carries one request. Do not pass the URL to
    /// a shell, store it as a preference, or retry if the reply is lost.
    static func launch(_ stream: DirectStream, using open: @escaping @MainActor @Sendable (URL) -> Bool) async throws {
        try await stream.confirm()
        let raw = try await stream.limited(to: .seconds(5)) {
            try await stream.message(String.self, maximum: 16_384)
        }
        guard let address = WebAddress(raw) else { throw LinkFailure.invalid }
        try Task.checkCancellation()
        let accepted = await open(address.url)
        try await stream.reply(Data([accepted ? 1 : 0]))
    }

    @MainActor static func openPage(_ url: URL) -> Bool {
        #if DEBUG
            if let root = HostStore.fixtureDirectory {
                guard url.host == "example.invalid" || url.host == "localhost" else { return false }
                return
                    (try? Data(url.absoluteString.utf8).write(to: root.appending(path: "opened-link"), options: .atomic))
                    != nil
            }
        #endif
        return NSWorkspace.shared.open(url)
    }

    static func list() async throws -> [DevelopmentServer] {
        try await TerminalRelay.io {
            #if DEBUG
                if let root = HostStore.fixtureDirectory {
                    let path = root.appending(path: "preview-port")
                    let text = try String(contentsOf: path, encoding: .utf8).trimmingCharacters(
                        in: .whitespacesAndNewlines)
                    guard let port = UInt16(text), port >= 1024 else { throw LinkFailure.invalid }
                    return try DevelopmentServer.localListeners(
                        in: Data("p1\ncPython\ntIPv4\nn127.0.0.1:\(port)\n".utf8))
                }
            #endif
            let report = try MachineReport.read(
                URL(filePath: "/usr/sbin/lsof"),
                args: ["-nP", "-a", "-u", String(getuid()), "-iTCP", "-sTCP:LISTEN", "-Fpcnt"],
                maximum: 256 << 10, emptyAllowed: true)
            return try DevelopmentServer.localListeners(in: report)
        }
    }

    static func open(_ stream: DirectStream) async throws {
        let item = try await stream.limited(to: .seconds(3)) {
            try await stream.message(DevelopmentServer.self, maximum: 512)
        }
        guard item.valid, try await list().contains(item), let port = NWEndpoint.Port(rawValue: item.port) else {
            try await stream.reply(Data([0]))
            return
        }
        // Never accept an address or a command from the viewer.
        let local = NWConnection(host: item.ipv6 ? .ipv6(.loopback) : .ipv4(.loopback), port: port, using: .tcp)
        defer { local.cancel() }
        local.stateUpdateHandler = { [weak local] state in
            if case .waiting = state { local?.forceCancel() }
        }
        local.start(queue: DispatchQueue.global(qos: .userInitiated))
        try await stream.confirm()
        try await stream.forwardPreview(local)
    }
}
