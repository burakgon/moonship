import Foundation
import Network

/// Advertise only a development runtime and port, without PIDs, paths,
/// arguments, network peers, secrets or an arbitrary destination.
public struct DevelopmentServer: Codable, Hashable, Sendable, Identifiable {
    public let port: UInt16
    public let runtime: String
    public let ipv6: Bool
    public var id: UInt16 { port }
    public var endpoint: String { (ipv6 ? "[::1]:" : "localhost:") + String(port) }
    public var valid: Bool { port >= 1024 && Self.names.values.contains(runtime) }
    private static let names = [
        "node": "Node.js", "nodejs": "Node.js", "npm": "Node.js", "vite": "Vite", "next-serv": "Next.js",
        "bun": "Bun", "deno": "Deno", "python": "Python", "ruby": "Ruby", "puma": "Ruby", "php": "PHP",
        "java": "Java", "dotnet": ".NET", "nginx": "nginx", "uvicorn": "Uvicorn", "gunicorn": "Gunicorn",
        "caddy": "Caddy", "flask": "Flask", "hugo": "Hugo", "jekyll": "Jekyll", "parcel": "Parcel",
        "swift": "Swift", "vapor": "Vapor", "rails": "Rails", "webpack": "webpack", "http-serv": "http-server",
        "httpd": "Apache", "rackup": "Rack", "mix": "Elixir", "elixir": "Elixir", "beam.smp": "Elixir",
    ]
    public static func localListeners(in report: Data) throws -> [Self] {
        guard report.count <= 256 << 10 else { throw LinkFailure.overflow }
        var runtime: String?
        var family: String?
        var rows = [UInt16: Self]()
        for line in String(decoding: report, as: UTF8.self).split(separator: "\n") {
            let value = line.dropFirst()
            switch line.first {
            case "p":
                runtime = nil
                family = nil
            case "c":
                let name = String(value.lowercased().prefix(32))
                runtime = names[name]
                for prefix in ["python", "php", "ruby"]
                where name.hasPrefix(prefix) && name.dropFirst(prefix.count).allSatisfy({ $0.isNumber || $0 == "." }) {
                    runtime = names[prefix]
                }
            case "t": family = String(value)
            case "n":
                guard let runtime, let split = value.lastIndex(of: ":"),
                    let port = UInt16(value[value.index(after: split)...]), port >= 1024
                else { continue }
                let local = value[..<split]
                guard ["*", "0.0.0.0", "127.0.0.1", "[::1]", "[::]"].contains(local) else { continue }
                let ipv6 = local.hasPrefix("[") || (local == "*" && family == "IPv6")
                if rows[port] == nil || !ipv6 {
                    rows[port] = Self(port: port, runtime: runtime, ipv6: ipv6)
                }
            default: break
            }
        }
        return Array(rows.values.sorted { $0.port < $1.port }.prefix(128))
    }
}

public struct DirectPreview: Equatable, Sendable {
    public let address: String
    public let ticket: LinkTicket
    public let server: DevelopmentServer
    public init(address: String, ticket: LinkTicket, server: DevelopmentServer) {
        self.address = address
        self.ticket = ticket
        self.server = server
    }

    public func stream() async throws -> DirectStream {
        guard server.valid else { throw LinkFailure.invalid }
        return try await DirectStream.dial(
            address, ticket: ticket, channel: .browser, opening: LinkMessage.encode(server))
    }
}

extension DirectStream {
    /// Reliable, bounded WebKit transport. The only destination is the
    /// local development listener selected in the authenticated list.
    public func forwardPreview(_ client: NWConnection) async throws {
        stayActive()
        try await withTaskCancellationHandler {
            try await withThrowingTaskGroup(of: Void.self) { group in
                group.addTask { [self] in
                    while !Task.isCancelled {
                        let (data, end) = try await Self.readLocal(client)
                        if let data, !data.isEmpty {
                            var length = UInt32(data.count).bigEndian
                            var packet = withUnsafeBytes(of: &length) { Data($0) }
                            packet.append(data)
                            try await send(packet)
                        }
                        if end {
                            try await send(Data(repeating: 0, count: 4))
                            return
                        }
                    }
                }
                group.addTask { [self] in
                    while !Task.isCancelled {
                        let header = try await read(count: 4)
                        if header.allSatisfy({ $0 == 0 }) {
                            try await Self.writeLocal(nil, to: client)
                            return
                        }
                        let length = try LinkMessage.size(header, maximum: 65536)
                        try await Self.writeLocal(try await read(count: length), to: client)
                    }
                }
                defer {
                    group.cancelAll()
                    client.cancel()
                    close()
                }
                _ = try await group.next()
                group.addTask {
                    try await Task.sleep(for: .seconds(8))
                    throw LinkFailure.timeout
                }
                _ = try await group.next()
            }
        } onCancel: {
            client.cancel()
            self.close()
        }
    }

    /// Hands bytes on both ways as they are, for a page that another computer
    /// carries. Each side hears at once that the other has said its last: not
    /// every answer tells how long it is.
    public func forward(_ client: NWConnection) async throws {
        stayActive()
        try await withTaskCancellationHandler {
            try await withThrowingTaskGroup(of: Bool.self) { group in
                group.addTask { [self] in
                    var more = true
                    while more {
                        let (data, end) = try await Self.readLocal(client)
                        if let data, !data.isEmpty { try await send(data) }
                        more = !end
                    }
                    try await finish()
                    return false
                }
                group.addTask { [self] in
                    // What still comes once the place takes no more is for
                    // nobody, but its end says that the phone has the answer.
                    var takes = true
                    while let bytes = try? await receive(maximum: 65536) {
                        if takes { takes = (try? await Self.writeLocal(bytes, to: client)) != nil }
                    }
                    if takes { try? await Self.writeLocal(nil, to: client) }
                    return true
                }
                defer {
                    group.cancelAll()
                    client.cancel()
                    close()
                }
                // Who has asked for all it wants still waits for the answer,
                // and the end of a long one is still on its way to a phone.
                let asked = try await group.next() == true
                group.addTask { [self] in
                    var left = 60
                    while active, asked || left > 0 {
                        try await Task.sleep(for: .seconds(1))
                        left -= 1
                    }
                    return true
                }
                _ = try await group.next()
            }
        } onCancel: {
            client.cancel()
            self.close()
        }
    }

    private static func readLocal(_ client: NWConnection) async throws -> (Data?, Bool) {
        try await withCheckedThrowingContinuation { result in
            client.receive(minimumIncompleteLength: 1, maximumLength: 65536) { data, _, end, error in
                if let error { result.resume(throwing: error) } else { result.resume(returning: (data, end)) }
            }
        }
    }
    private static func writeLocal(_ data: Data?, to client: NWConnection) async throws {
        try await withCheckedThrowingContinuation { (result: CheckedContinuation<Void, any Error>) in
            client.send(
                content: data, contentContext: data == nil ? .finalMessage : .defaultMessage, isComplete: true,
                completion: .contentProcessed { error in
                    if let error { result.resume(throwing: error) } else { result.resume() }
                })
        }
    }
}
