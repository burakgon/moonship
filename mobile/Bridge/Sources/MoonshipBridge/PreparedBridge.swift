import Foundation

/// An idle transport has no subscriptions, no focus or size claims, and
/// no terminal input. It must prove the same SSH account and the exact
/// installation and Keeper before the owner may replace a quiet connection.
@MainActor
public struct PreparedBridge {
    public let session: SSHSession
    public let endpoint: Endpoint
    public let pipe: SSHPipe
    public let bridge: Bridge
    public let started: ContinuousClock.Instant
    public let authenticatedMs: Int
    public let reusedLogin: Bool

    public static func open(
        routes: [Endpoint], credential: Credential, matching account: SSHSession.Account, greeting: Greeting
    ) async throws -> Self {
        guard !routes.isEmpty,
            routes.allSatisfy({ $0.user == account.user && $0.fingerprints.contains(account.fingerprint) })
        else {
            throw BridgeFailure.changedDevice
        }
        // Even if several keys were verified during pairing, a standby
        // login is only for the key actually used by this live session.
        let pinned = routes.map { endpoint in
            var copy = endpoint
            copy.fingerprints = [account.fingerprint]
            return copy
        }
        try Task.checkCancellation()
        let start = ContinuousClock.now
        let (ssh, matched) = try await SSHSession.connect(routes: pinned, using: credential)
        do {
            try Task.checkCancellation()
            guard ssh.account == account, let index = pinned.firstIndex(of: matched) else {
                throw BridgeFailure.changedDevice
            }
            let endpoint = routes[index]
            let elapsed = start.duration(to: .now).components
            let ms = Int(elapsed.seconds * 1000 + elapsed.attoseconds / 1_000_000_000_000_000)
            let pipe = try await ssh.open(.execute(Bridge.command))
            let candidate = Self(
                session: ssh, endpoint: endpoint, pipe: pipe, bridge: Bridge(pipe),
                started: start, authenticatedMs: ms, reusedLogin: false)
            try await candidate.prove(greeting, timeoutMs: 2_000)
            return candidate
        } catch {
            ssh.close()
            throw error
        }
    }

    /// A Direct workspace may already have an authenticated SSH session
    /// for files and WebKit. Only borrow a fresh channel. An interrupted
    /// candidate must leave unrelated SSH channels and transfers intact.
    public static func borrowing(
        _ ssh: SSHSession, on route: Endpoint, greeting: Greeting
    ) async throws -> Self {
        guard ssh.active, ssh.account.user == route.user,
            route.fingerprints.contains(ssh.account.fingerprint)
        else { throw BridgeFailure.changedDevice }
        try Task.checkCancellation()
        let start = ContinuousClock.now
        let pipe = try await ssh.open(.execute(Bridge.command))
        do {
            try Task.checkCancellation()
            let value = Self(
                session: ssh, endpoint: route, pipe: pipe, bridge: Bridge(pipe),
                started: start, authenticatedMs: 0, reusedLogin: false)
            try await value.prove(greeting, timeoutMs: 1000)
            try Task.checkCancellation()
            return value
        } catch {
            pipe.close()
            throw error
        }
    }

    /// Consume an idle candidate. The old ping cannot authorize a switch.
    /// A dead standby must not delay an ordinary redial by a full SSH timeout.
    public func refreshed(
        matching account: SSHSession.Account, greeting: Greeting, afterLossOf terminal: TerminalID? = nil
    ) async throws -> Self {
        let start = ContinuousClock.now
        do {
            try Task.checkCancellation()
            guard session.account == account else { throw BridgeFailure.changedDevice }
            guard session.active, pipe.active, bridge.ready, let old = bridge.greeting else {
                throw BridgeFailure.disconnected
            }
            try old.validate(device: greeting.device, keeper: greeting.keeper)
            bridge.probe(fresh: true)
            if let terminal { try bridge.prepareInitialReads(terminal) }
            try await prove(greeting, timeoutMs: Int64(min(850, max(240, authenticatedMs))))
            return Self(
                session: session, endpoint: endpoint, pipe: pipe, bridge: bridge,
                started: start, authenticatedMs: 0, reusedLogin: true)
        } catch {
            session.close()
            throw error
        }
    }

    private func prove(_ greeting: Greeting, timeoutMs: Int64) async throws {
        let timer = pipe.expire(milliseconds: timeoutMs)
        var answered = false
        bridge.onLatency = { _ in answered = true }
        defer {
            timer.cancel()
            bridge.onLatency = nil
        }
        // receive() checks the serial of the reply. Bridge.run will
        // continue reading this exact stream after the handoff.
        for try await event in pipe.output {
            try Task.checkCancellation()
            switch event {
            case .bytes(let data):
                try bridge.receive(data, device: greeting.device, keeper: greeting.keeper)
                if answered { return }
            case .stderr: break
            case .status: throw BridgeFailure.ended
            }
        }
        throw BridgeFailure.disconnected
    }
}
