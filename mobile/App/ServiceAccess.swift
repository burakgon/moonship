import Foundation
import MoonshipBridge
import MoonshipLink
import Network

extension Computer {
    /// Called by foreground, user-initiated service pickers only. A stopped
    /// workspace never dials SSH or opens a terminal in order to list services.
    var canInspectServices: Bool {
        guard !inBackground,
            profile.activeDirect != nil || !profile.endpoint.fingerprints.isEmpty || crossing != nil
        else { return false }
        if canInteract { return ssh?.active == true || directDestination != nil || crossing != nil }
        return state == .idle && !pairedDestinations.isEmpty
    }

    var pairedDestinations: [DirectDestination] {
        guard !inBackground, let pairing = profile.activeDirect else { return [] }
        let road = pairing.ticket.road == nil ? [] : [DirectDestination.road(pairing.ticket)]
        guard pairing.ticket.direct else { return road }
        return road
            + pairing.routes(profile.routes).filter(\.valid).prefix(2).map {
                DirectDestination(
                    host: $0.host.trimmingCharacters(in: CharacterSet(charactersIn: "[]")), ticket: pairing.ticket)
            }
    }

    var canRequestVideo: Bool { canInspectServices && hasScreens && !pairedDestinations.isEmpty }

    var serviceName: String { canInteract ? transportName : "Direct · QUIC" }

    /// Race only the two saved routes to the same pinned computer. A
    /// Tailscale response or a Bonjour offer must never add an address.
    /// `byDirect`: only Moonship Direct itself answers this.
    func readPairedService<Value: Sendable>(
        byDirect: Bool = false, _ read: @escaping @Sendable (DirectDestination) async throws -> Value
    ) async throws -> (Value, DirectDestination) {
        guard canInspectServices else { throw LinkFailure.untrusted }
        let id = connectionID
        let choices = (directDestination.map { [$0] } ?? pairedDestinations).filter { !byDirect || !$0.byRoad }
        typealias Answer = Result<(Value, DirectDestination), any Error>
        let answer = await withTaskGroup(of: Answer.self) { group -> Answer in
            let head = choices.first?.byRoad == true ? 700 : 65
            for (index, route) in choices.enumerated() {
                group.addTask {
                    do {
                        if index > 0 { try await Task.sleep(for: .milliseconds(head)) }
                        try Task.checkCancellation()
                        let value = try await read(route)
                        return .success((value, route))
                    } catch { return .failure(error) }
                }
            }
            defer { group.cancelAll() }
            // A computer that does not take this device's key says so on
            // either address; that is told from one that does not answer.
            var failure: any Error = LinkFailure.unavailable
            for await value in group {
                switch value {
                case .success: return value
                case .failure(let error): if LinkFailure.refusesKey(error) { failure = error }
                }
            }
            return .failure(failure)
        }
        try Task.checkCancellation()
        let found = try answer.get()
        guard connectionID == id, canInspectServices, pairedDestinations.contains(found.1)
        else { throw LinkFailure.unavailable }
        return found
    }
}

/// A user's choice of a window is bound to the pairing that listed it.
/// A terminal can change routes without invalidating its independent
/// video session. A manual disconnect or an identity prompt ends it.
struct VideoRoutes: Sendable {
    let selected: DirectDestination
    let other: DirectDestination?

    static func allowed(in state: ConnectionState, sameSession: Bool) -> Bool {
        switch state {
        case .idle: sameSession
        case .online, .suspended, .dialing: true
        case .verify, .replaced, .login, .stopped: false
        }
    }

    @MainActor
    init?(host: Computer, selection: DirectDestination, origin: UUID) {
        let saved = host.pairedDestinations
        guard !host.inBackground, selection.ticket.valid,
            Self.allowed(in: host.state, sameSession: host.connectionID == origin),
            saved.contains(selection)
        else { return nil }
        selected = selection
        other = saved.first { $0 != selection && $0.ticket == selection.ticket }
    }

    struct Channel: Sendable {
        let stream: DirectStream
        let route: DirectDestination
    }

    /// Authenticate without asking for pixels. The losing connection never
    /// starts a capture, and no input channel is opened on either path.
    func prepare(timeout: Duration) async throws -> Channel {
        guard let other else {
            return Channel(stream: try await selected.open(.video, timeout: timeout), route: selected)
        }
        return try await withThrowingTaskGroup(of: Channel?.self) { group in
            for (i, route) in [selected, other].enumerated() {
                group.addTask {
                    if i == 1 { try await Task.sleep(for: .milliseconds(selected.byRoad ? 700 : 65)) }
                    do {
                        let stream = try await route.open(.video, timeout: timeout)
                        guard !Task.isCancelled else {
                            stream.close()
                            return nil
                        }
                        return Channel(stream: stream, route: route)
                    } catch let failure as LinkFailure where failure == .disconnected || failure == .timeout {
                        return nil
                    } catch let error as NWError {
                        if case .posix = error { return nil }
                        throw error
                    }
                }
            }
            defer { group.cancelAll() }
            while let result = try await group.next() {
                if let result { return result }
            }
            throw LinkFailure.disconnected
        }
    }

    /// Send just one request, on the authenticated route we selected. On
    /// initial open, include it in the first flight after the handshake.
    func open(_ request: VideoRequest, recovering: Bool, prepared: Channel?) async throws -> Channel {
        let data = try LinkMessage.encode(request)
        let result: Channel
        if let prepared, prepared.stream.active, prepared.route == selected || prepared.route == other {
            result = prepared
        } else if recovering, other != nil {
            result = try await prepare(timeout: .seconds(2))
        } else {
            let stream = try await selected.open(.video, opening: data, timeout: .seconds(recovering ? 2 : 4))
            return Channel(stream: stream, route: selected)
        }
        do {
            try Task.checkCancellation()
            try await result.stream.send(data)
            return result
        } catch {
            result.stream.close()
            throw error
        }
    }
}
