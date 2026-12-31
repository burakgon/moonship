import Foundation
import Synchronization

/// Where a computer is found by the road (ADR-0087): by its key, wherever it
/// is, with every address, name and relay that may lead there. It says so
/// itself, over a connection that was known before. Nothing of the addresses
/// needs to be right: whoever answers has to have the key.
public struct RoadWay: Codable, Sendable, Equatable {
    /// 64 hexadecimal digits.
    public let id: String
    /// Addresses with their ports, and names with theirs.
    public var at, names: [String]
    /// Hands packets on where two sides find no way to each other; empty
    /// where there is none.
    public var relay: String

    /// The port that every computer asks for first.
    public static let port: UInt16 = 47762

    public init?(id: String, at: [String] = [], names: [String] = [], relay: String = "") {
        guard Self.isKey(id) else { return nil }
        (self.id, self.at, self.names, self.relay) = (id, at, names, relay)
    }

    private enum Key: String, CodingKey { case id, at, names, relay }

    public init(from decoder: any Decoder) throws {
        let all = try decoder.container(keyedBy: Key.self)
        id = try all.decode(String.self, forKey: .id)
        guard Self.isKey(id) else { throw LinkFailure.invalid }
        // A later computer may say more, and of these something else.
        func texts(_ key: Key) -> [String] {
            let said = (try? all.decode([String].self, forKey: key)) ?? []
            return said.prefix(32).filter { (1...300).contains($0.utf8.count) }
        }
        (at, names) = (texts(.at), texts(.names))
        relay = (try? all.decode(String.self, forKey: .relay)) ?? ""
        if relay.utf8.count > 300 { relay = "" }
    }

    /// What a computer or a phone is known by.
    public static func isKey(_ text: String) -> Bool {
        text.utf8.count == 64 && text.utf8.allSatisfy { (48...57).contains($0) || (97...102).contains($0) }
    }

    /// The port that it has: the same at each of its own addresses, but not
    /// at the one that a router opened for it.
    var port: UInt16 {
        let own = at.first { !$0.isEmpty }?.split(separator: ":").last.flatMap { UInt16($0) }
        return at.contains { $0.hasSuffix(":\(Self.port)") } ? Self.port : own ?? Self.port
    }

    /// This device knows it under another address or name, too.
    public func known(also host: String) -> Self {
        let host = host.trimmingCharacters(in: CharacterSet(charactersIn: "[]"))
        guard !host.isEmpty, host.utf8.count <= 255 else { return self }
        var way = self
        if host.contains(":") || host.utf8.allSatisfy({ (48...57).contains($0) || $0 == 46 }) {
            let place = host.contains(":") ? "[\(host)]:\(port)" : "\(host):\(port)"
            if !way.at.contains(place) { way.at.append(place) }
        } else if !way.names.contains("\(host):\(port)") {
            way.names.append("\(host):\(port)")
        }
        return way
    }
}

/// What carries streams by the road: the app has its library, and this package
/// only asks it for them.
public protocol Road: Sendable {
    /// Opens a stream, which stands as soon as the computer said something on
    /// it. It has `within` to be reached and from then on `answers` to say
    /// something. `packed` is whether what it sends comes packed: nil leaves
    /// that to how far it is.
    func open(
        _ way: RoadWay, channel: LinkChannel, opening: Data, packed: Bool?, within: Duration, answers: Duration
    ) async throws -> any RoadStream
}

/// One stream. Every call calls back once, also where the stream is ended.
public protocol RoadStream: Sendable {
    /// Some of what comes: at least one byte, and none where the other side
    /// has ended. One at a time.
    func receive(most: Int, _ done: @escaping @Sendable (Result<Data, LinkFailure>) -> Void)
    /// Sends all of it, in the order of the calls.
    func send(_ data: Data, _ done: @escaping @Sendable (LinkFailure?) -> Void)
    /// Nothing more comes from here; what was sent arrives.
    func finish()
    /// Over both ways.
    func end()
}

public enum Roads {
    private static let road = Mutex<(any Road)?>(nil)

    /// For the whole app, as it starts.
    public static func go(by road: any Road) { Self.road.withLock { $0 = road } }

    static func open(
        _ way: RoadWay, channel: LinkChannel, opening: Data, within: Duration, answers: Duration
    ) async throws -> any RoadStream {
        guard let road = road.withLock({ $0 }) else { throw LinkFailure.unavailable }
        let packed: Bool? =
            switch channel {
            // Eight bytes, and what is packed already.
            case .latency, .video, .input, .devices: false
            // Of these a fast line brings more than a computer packs.
            case .files, .browser, .reach: nil
            default: true
            }
        return try await road.open(
            way, channel: channel, opening: opening, packed: packed, within: within, answers: answers)
    }
}
