import Foundation
import Synchronization

/// A network that the app is in by itself, whatever the phone is in: the
/// person's Tailscale network (ADR-0077).
public protocol OwnNetwork: Sendable {
    /// A port of 127.0.0.1 that leads to `port` of `host`, for one
    /// connection. None where the host is not of that network, or where the
    /// app is not in it: the phone may reach it all the same.
    func door(to host: String, port: UInt16, datagrams: Bool) async throws -> UInt16?
    /// What went through is over.
    func close(door: UInt16)
}

/// Where a connection to a computer begins: at its own address, or at a door
/// into the network that the app is in.
public struct Departure: Sendable {
    public let host: String
    public let port: UInt16
    /// It leads through that network: by a relay at first, so an answer may
    /// take longer, and what the connection tells of the other end is wrong.
    public let own: Bool
    /// Said once the connection has ended.
    let ended: @Sendable () -> Void

    private static let network = Mutex<(any OwnNetwork)?>(nil)

    /// For the whole app, as it starts.
    public static func go(through network: any OwnNetwork) { Self.network.withLock { $0 = network } }

    public static func to(_ host: String, port: UInt16, datagrams: Bool = false) async throws -> Departure {
        if let network = network.withLock({ $0 }),
            let door = try await network.door(to: host, port: port, datagrams: datagrams)
        {
            return Departure(host: "127.0.0.1", port: door, own: true) { network.close(door: door) }
        }
        return Departure(host: host, port: port, own: false) {}
    }
}
