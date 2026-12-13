import Foundation
import MoonshipBridge
import Observation

/// Retry a broken idle route only while the primary still answers. Never
/// treat a credential rejection or an identity change as a path failure.
struct StandbyRetry {
    private(set) var earliest: ContinuousClock.Instant?
    private var consecutive = 0

    mutating func failed(_ error: Error, at now: ContinuousClock.Instant = .now) {
        switch error as? BridgeFailure {
        case .disconnected, .timeout:
            let wait = min(120, 4 << consecutive)
            earliest = now + .seconds(wait)
            consecutive = min(5, consecutive + 1)
        default:
            earliest = nil
        }
    }

    func due(at now: ContinuousClock.Instant = .now) -> Bool {
        earliest.map { now >= $0 } ?? false
    }
}

/// At most one idle viewer per visible workspace. It has no subscriptions
/// on the computer. The saved login remains in the ordinary connection
/// task and this short-lived factory, never in an extra credential store.
@MainActor @Observable
final class Standby {
    enum Status: Equatable {
        case idle, preparing, ready, unavailable
        var label: String {
            switch self {
            case .idle: String(localized: "Paused")
            case .preparing: String(localized: "Preparing")
            case .ready: String(localized: "Ready")
            case .unavailable: String(localized: "Unavailable")
            }
        }
    }
    private(set) var status: Status = .idle
    private(set) var switches = 0
    @ObservationIgnored private var retry = StandbyRetry()
    @ObservationIgnored private var operation: Task<Void, Never>?
    @ObservationIgnored private var maintenance: Task<Void, Never>?
    @ObservationIgnored private var idle: PreparedBridge?
    @ObservationIgnored private var make: (@MainActor () async throws -> PreparedBridge)?

    /// An alternate address is useful when one path goes away. Without
    /// one, the same host may still survive a single dropped TCP socket.
    static func routes(profile: Profile, active: Endpoint) -> [Endpoint] {
        guard profile.supportsStandby, !active.fingerprints.isEmpty,
            profile.routes.contains(active), profile.keeper != nil, profile.installation != nil
        else { return [] }
        // Away from the LAN, the alternate may never answer. Include the
        // active address second so both routes share one SSH login gate.
        return profile.routes.filter { $0 != active } + [active]
    }

    func configure(
        credential: Credential, account: SSHSession.Account, greeting: Greeting,
        routes: @escaping @MainActor () -> [Endpoint]
    ) {
        reset()
        make = {
            let addresses = routes()
            guard !addresses.isEmpty else { throw CancellationError() }
            return try await PreparedBridge.open(
                routes: addresses, credential: credential, matching: account, greeting: greeting)
        }
    }

    func setVisible(_ visible: Bool) {
        guard visible else {
            if status != .idle { pause() }
            return
        }
        guard let make, status == .idle else { return }
        status = .preparing
        operation = Task { [weak self] in
            do {
                // Don't compete with the first interactive frame or open a
                // new login on every quick jump between computers.
                try await Task.sleep(for: .milliseconds(350))
                let value = try await make()
                guard let self, !Task.isCancelled else {
                    value.session.close()
                    return
                }
                idle = value
                status = .ready
                operation = nil
                keepFresh(value.session)
            } catch {
                guard !Task.isCancelled else { return }
                self?.operation = nil
                self?.unavailable(error)
            }
        }
    }

    func retryIfUnavailable() {
        retry = StandbyRetry()
        if status == .unavailable { status = .idle }
    }

    // Called on a matching pong from a visible, interactive primary only.
    // A lost idle TCP socket must not wait 25 seconds for its own probe.
    func primaryAnswered() {
        if let idle, !idle.session.active || !idle.pipe.active {
            unavailable(idle.session.active ? BridgeFailure.ended : BridgeFailure.disconnected)
        }
        if status == .unavailable, retry.due() { status = .idle }
        if status == .idle { setVisible(true) }
    }

    private func unavailable(_ error: Error) {
        pause()
        retry.failed(error)
        status = .unavailable
    }

    // One channel-open probe keeps the dormant SSH path from going idle.
    // It never reads the Bridge stream used by a simultaneous handover.
    private func keepFresh(_ session: SSHSession) {
        maintenance = Task { [weak self, weak session] in
            while !Task.isCancelled {
                do { try await Task.sleep(for: .seconds(25)) } catch { return }
                guard let session, self?.idle?.session === session else { return }
                do {
                    guard self?.idle?.pipe.active == true else { throw BridgeFailure.disconnected }
                    try await session.probe()
                    guard !Task.isCancelled, self?.idle?.session === session else { return }
                    self?.retry = StandbyRetry()
                } catch {
                    guard !Task.isCancelled, self?.idle?.session === session else { return }
                    self?.unavailable(error)
                    return
                }
            }
        }
    }

    /// Ownership transfers to the caller before any suspension point.
    /// Only a fresh response can turn this candidate into a live viewer.
    func take() -> PreparedBridge? {
        guard let value = idle else {
            if operation != nil { pause() }
            return nil
        }
        maintenance?.cancel()
        maintenance = nil
        idle = nil
        status = .idle
        return value
    }
    func switched() { switches += 1 }

    private func pause() {
        maintenance?.cancel()
        maintenance = nil
        operation?.cancel()
        operation = nil
        idle?.session.close()
        idle = nil
        if status != .unavailable { status = .idle }
    }
    func reset(clearCount: Bool = false) {
        pause()
        make = nil
        retry = StandbyRetry()
        status = .idle
        if clearCount { switches = 0 }
    }
}
