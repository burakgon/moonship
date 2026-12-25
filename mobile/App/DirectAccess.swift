import CryptoKit
import Foundation
import MoonshipBridge
import MoonshipLink
import Network

/// Stored inside the device-only Keychain profile, never in a pairing
/// card, an activity, a Watch message or a diagnostics export.
struct DirectAccess: Codable, Equatable, Sendable {
    enum Mode: String, Codable, Sendable, CaseIterable {
        case automatic, direct, ssh
    }
    let ticket: LinkTicket
    let user: String
    let device: Data
    var preferred: String = ""
    var mode: Mode = .automatic

    var expires: Date { Date(timeIntervalSince1970: TimeInterval(ticket.expires)) }

    // A fixed command in the desktop bundle. A simulator fixture must
    // always fail closed if its private copy is missing.
    static var helper: String {
        #if DEBUG && targetEnvironment(simulator)
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") {
                return #""$HOME/Applications/Moonship.app/Contents/Helpers/moonship-direct""#
            }
        #endif
        return
            #""$(if [ -x /Applications/Moonship.app/Contents/Helpers/moonship-direct ]; then printf '%s' /Applications/Moonship.app/Contents/Helpers/moonship-direct; else printf '%s' "$HOME/Applications/Moonship.app/Contents/Helpers/moonship-direct"; fi)""#
    }

    static func enroll(session: SSHSession, user: String, installation: Data, automatic: Bool = false) async throws
        -> Self
    {
        let key = try await ThisPhone.shared.directKey()
        let publicKey = key.publicKey.x963Representation.base64EncodedString()
        let command = automatic ? "pair-if-running" : "authorize"
        let reply = try await session.run("exec \(helper) \(command) '\(publicKey)'", limit: 16384, seconds: 8)
        let issued = try JSONDecoder().decode(LinkGrant.self, from: reply)
        #if DEBUG && targetEnvironment(simulator)
            let grant: LinkGrant
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost"),
                let port = UInt16(ProcessInfo.processInfo.environment["MS_RELAY_DIRECT"] ?? "")
            {
                grant = LinkGrant(
                    certificate: issued.certificate, server: issued.server, port: port, expires: issued.expires)
            } else {
                grant = issued
            }
        #else
            let grant = issued
        #endif
        let ticket = try LinkTicket(grant: grant, key: key)
        return Self(ticket: ticket, user: user, device: installation)
    }

    func revoke(on session: SSHSession) async throws {
        let id = ticket.identity.pin.base64EncodedString()
        _ = try await session.run("exec \(Self.helper) revoke '\(id)'", limit: 1024, seconds: 8)
    }

    func routes(_ endpoints: [Endpoint]) -> [Endpoint] {
        guard !preferred.isEmpty else { return endpoints }
        var address = Endpoint(host: preferred, user: user)
        guard address.valid else { return [] }
        address.fingerprints = endpoints.first?.fingerprints ?? []
        return [address]
    }
}

extension Profile {
    var supportsDirect: Bool {
        mode == .moonship && route == nil && installation?.count == 16 && !endpoint.fingerprints.isEmpty
    }
    var directAccess: DirectAccess? {
        // Direct QR pairing pins the Mac certificate and installation.
        // Never treat that pin as an SSH host fingerprint.
        guard route == nil, mode == .moonship, let direct, direct.device.count == 16,
            direct.ticket.server.count == 32, endpoint.user == direct.user, installation == direct.device
        else {
            return nil
        }
        return direct
    }
    var activeDirect: DirectAccess? {
        guard let directAccess, directAccess.mode != .ssh, directAccess.ticket.valid else { return nil }
        return directAccess
    }
    /// The computer let this phone in for a time that is over.
    var lapsed: Bool { directAccess.map { $0.mode != .ssh && !$0.ticket.valid } ?? false }
}

struct DirectDestination: Equatable, Sendable {
    let host: String
    let ticket: LinkTicket

    func open(_ channel: LinkChannel, opening: Data = Data(), timeout: Duration = .seconds(3)) async throws
        -> DirectStream
    {
        try await DirectStream.dial(host, ticket: ticket, channel: channel, opening: opening, timeout: timeout)
    }

    /// Check only an already paired service. No port discovery and no
    /// transfer of login credentials to a directory entry.
    func ping() async throws -> Double {
        let data = withUnsafeBytes(of: UInt64.random(in: .min ... .max)) { Data($0) }
        let stream = try await open(.latency, timeout: .seconds(2))
        defer { stream.close() }
        let start = ContinuousClock.now
        try await stream.limited(to: .seconds(2)) {
            try await stream.send(data)
            guard try await stream.read(count: 8) == data else { throw LinkFailure.invalid }
        }
        let parts = start.duration(to: .now).components
        return Double(parts.seconds) * 1000 + Double(parts.attoseconds) / 1e15
    }
}

struct DirectRetry {
    private var failures = 0
    private var last: ContinuousClock.Instant?
    private var earliest: ContinuousClock.Instant?
    private var shortLived = false
    private var alternate: (excluding: String, after: ContinuousClock.Instant)?
    private var identityHold: ContinuousClock.Instant?

    // A live terminal has proved the route, even if the previous dial
    // needed minutes of backoff. Protect a repeatedly failing address
    // without making a second paired address inherit the same penalty.
    mutating func lost(
        on host: String, after liveFor: Duration, at now: ContinuousClock.Instant = .now, conserving: Bool
    ) {
        failures = 0
        alternate = nil
        if liveFor >= .seconds(10) {
            last = nil
            earliest = nil
            shortLived = false
            return
        }
        if shortLived && !conserving {
            alternate = (host, now + .seconds(3))
        }
        earliest = now + .seconds(shortLived || conserving ? 15 : 3)
        shortLived = true
    }

    mutating func pathChanged(at now: ContinuousClock.Instant = .now) {
        // Multiple VPN updates for one route must not start a dial loop.
        if let last, now - last < .seconds(3) { return }
        failures = 0
        shortLived = false
        alternate = nil
        earliest = now
    }

    /// The caller resolves an explicit Direct address before asking.
    /// A failed alternate check leaves the normal retry deadline intact.
    mutating func begin(
        _ routes: [Endpoint], at now: ContinuousClock.Instant = .now, conserving: Bool
    ) -> [Endpoint] {
        guard !routes.isEmpty, identityHold.map({ now >= $0 }) ?? true else { return [] }
        if let earliest, now < earliest {
            guard !conserving, let alternate, now >= alternate.after,
                earliest - now >= .seconds(3),
                let other = routes.first(where: { !Self.sameHost($0.host, alternate.excluding) })
            else { return [] }
            self.alternate = nil
            last = now
            return [other]
        }
        alternate = nil
        last = now
        let seconds = min(120, (conserving ? 12 : 4) << failures)
        earliest = now + .seconds(seconds)
        failures = min(5, failures + 1)
        return routes
    }

    private static func sameHost(_ first: String, _ second: String) -> Bool {
        let brackets = CharacterSet(charactersIn: "[]")
        let a = first.trimmingCharacters(in: brackets)
        let b = second.trimmingCharacters(in: brackets)
        if let address = IPv6Address(a) { return address == IPv6Address(b) }
        return a.caseInsensitiveCompare(b) == .orderedSame
    }

    mutating func deferRetry(until date: ContinuousClock.Instant) {
        identityHold = date
        alternate = nil
    }
}

struct DirectConnection: Sendable {
    let pipe: DirectPipe
    let route: Endpoint
    let destination: DirectDestination
    let started: ContinuousClock.Instant

    /// The SSH session for files and previews has independent liveness.
    /// Only a transport loss can keep it open through the next dial.
    static func interrupted(_ error: any Error) -> Bool {
        if let fault = error as? BridgeFailure {
            return fault == .timeout || fault == .disconnected || fault == .ended
        }
        if let fault = error as? LinkFailure {
            return fault == .timeout || fault == .disconnected
        }
        if let fault = error as? NWError, case .posix = fault { return true }
        return false
    }

    /// Keep the complete handshake budget without a backup. With an
    /// authenticated SSH channel a short delay suffices on a fast LAN.
    static func handshakeBudget(
        for mode: DirectAccess.Mode, rtt: Double?, hasLogin: Bool, ready: Bool, switchingAddress: Bool = false
    ) -> Duration {
        guard mode == .automatic, hasLogin else { return .seconds(3) }
        let delay = rtt.flatMap { $0.isFinite && $0 >= 0 ? min(750, $0) : nil } ?? 85
        // A fast LAN sample says nothing about a different address.
        // Let an alternate complete the initial handshake before using SSH.
        return .milliseconds(max(ready && !switchingAddress ? 190 : 510, Int(delay * 3) + 90))
    }

    static func open(
        using access: DirectAccess, destinations endpoints: [Endpoint], keeper: Data?, selected: TerminalID?,
        budget: Duration, replacingSilentPath: Bool = false
    ) async throws -> Self? {
        try await reach(
            using: access, destinations: endpoints, keeper: keeper, selected: selected, budget: budget,
            replacingSilentPath: replacingSilentPath
        ).0
    }

    /// The same, and where it came to nothing whether the computer turned this
    /// phone's key away: see `LinkFailure.refusesKey`.
    static func reach(
        using access: DirectAccess, destinations endpoints: [Endpoint], keeper: Data?, selected: TerminalID?,
        budget: Duration, replacingSilentPath: Bool = false
    ) async throws -> (Self?, refused: Bool) {
        let start = ContinuousClock.now
        let timeout = budget
        return try await withThrowingTaskGroup(of: (Self?, refused: Bool).self) { group in
            for (index, route) in endpoints.prefix(2).enumerated() {
                group.addTask {
                    // On a confirmed gap there is no reason to give the
                    // unresponsive address a head start. Ordinary opens
                    // still prefer the user's first route.
                    if index > 0 && !replacingSilentPath { try await Task.sleep(for: .milliseconds(65)) }
                    let host = route.host.trimmingCharacters(in: CharacterSet(charactersIn: "[]"))
                    let destination = DirectDestination(host: host, ticket: access.ticket)
                    do {
                        let pipe = try await DirectPipe.connect(
                            to: host, ticket: access.ticket, device: access.device,
                            keeper: keeper, selected: selected, timeout: timeout,
                            minimumReplyTime: access.mode == .automatic ? min(timeout, .milliseconds(400)) : .zero)
                        guard !Task.isCancelled else {
                            pipe.close()
                            return (nil, false)
                        }
                        return (Self(pipe: pipe, route: route, destination: destination, started: start), false)
                    } catch let error as BridgeFailure {
                        // A verified helper reporting a new installation
                        // or Keeper always requires an explicit decision.
                        throw error
                    } catch {
                        try Task.checkCancellation()
                        return (nil, LinkFailure.refusesKey(error))
                    }
                }
            }
            defer { group.cancelAll() }
            var refused = false
            for try await result in group {
                if result.0 != nil { return result }
                refused = refused || result.refused
            }
            return (nil, refused)
        }
    }
}
