import Darwin
import Foundation
import MoonshipLink
import Network

enum WebApps {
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
        let local = NWConnection(host: item.ipv6 ? .ipv6(.loopback) : .ipv4(.loopback), port: port, using: .tcp)
        defer { local.cancel() }
        local.stateUpdateHandler = { [weak local] state in
            if case .waiting = state { local?.forceCancel() }
        }
        local.start(queue: DispatchQueue.global(qos: .userInitiated))
        try await stream.confirm()
        try await stream.forwardPreview(local)
    }

    /// Connects to where a page of the phone wants to go, as a browser of this
    /// Mac would, and hands every byte on both ways. A phone that may open web
    /// pages has a Terminal here, which reaches no less.
    static func reach(_ stream: DirectStream) async throws {
        let place = try await stream.limited(to: .seconds(3)) {
            try await stream.message(FarPlace.self, maximum: 1024)
        }
        guard place.valid, let port = NWEndpoint.Port(rawValue: place.port) else {
            return try await stream.reply(Data([FarPlace.Answer.refused.rawValue]))
        }
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        let there = NWConnection(
            host: NWEndpoint.Host(place.isOwn ? "localhost" : place.host), port: port,
            using: NWParameters(tls: nil, tcp: tcp))
        defer { there.cancel() }
        let answer = await withTaskCancellationHandler {
            await stands(there)
        } onCancel: {
            there.cancel()
        }
        guard answer == .stands else { return try await stream.reply(Data([answer.rawValue])) }
        try await stream.confirm()
        try await stream.forward(there)
    }

    /// Whether anything answers there. The system tries each address of the
    /// name, and would then wait for the network to change: that is a no.
    private static func stands(_ there: NWConnection) async -> FarPlace.Answer {
        let told = AsyncStream<FarPlace.Answer> { tell in
            there.stateUpdateHandler = { state in
                switch state {
                case .ready: tell.yield(.stands)
                case .waiting(.dns), .failed(.dns): tell.yield(.unknown)
                case .waiting, .failed, .cancelled: tell.yield(.silent)
                default: return
                }
                tell.finish()
            }
            there.start(queue: DispatchQueue.global(qos: .userInitiated))
        }
        return await withTaskGroup(of: FarPlace.Answer.self) { group in
            group.addTask { for await answer in told { return answer }; return .silent }
            group.addTask {
                try? await Task.sleep(for: .seconds(12))
                return .silent
            }
            defer { group.cancelAll() }
            return await group.next() ?? .silent
        }
    }
}
