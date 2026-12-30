import Foundation
import MoonshipLink
import Network
import Synchronization

/// A listener is bound to a single, explicitly selected unicast address, or
/// to a socket that only this account can open: by that what carries the road
/// (ADR-0087) hands on what a phone wants of this Mac's screens, which are for
/// Moonship's window alone to see. It has asked who comes, and says it.
final class LinkListener: Sendable {
    typealias Handler = @Sendable (LinkChannel, DirectStream, Data) async throws -> Void
    private let socket: NWListener
    private let store: HostStore
    /// The file of such a socket.
    private let path: String?
    private let handler: Handler
    private let queue = DispatchQueue(label: "Moonship listener", qos: .userInitiated)
    private struct State {
        var streams = [ObjectIdentifier: DirectStream]()
        var channels = [ObjectIdentifier: LinkChannel]()
        var start: CheckedContinuation<UInt16, any Error>?
        var closed = false
        var boundPort: UInt16?
    }
    private let state = Mutex(State())
    var port: UInt16? { state.withLock { $0.boundPort } }
    var stopped: Bool { state.withLock { $0.closed } }

    init(
        store: HostStore, address: String, port: UInt16, advertise: Bool = false, terminalBlocks: Bool = true,
        workspace: Bool = true,
        handler: @escaping Handler
    ) throws {
        guard HostStore.Settings.isUnicast(address),
            let endpointPort = NWEndpoint.Port(rawValue: port)
        else { throw LinkFailure.invalid }
        self.store = store
        self.handler = handler
        path = nil
        let params = try LinkSecurity.parameters(
            identity: store.identity(), terminalBlocks: terminalBlocks, workspace: workspace
        ) {
            store.allowed($0)
        }
        // NECP reserves a listener port even for another local IP in
        // this process. Keep the explicit unicast binding on every socket.
        params.allowLocalEndpointReuse = true
        params.requiredLocalEndpoint = .hostPort(host: NWEndpoint.Host(address), port: endpointPort)
        socket = try NWListener(using: params)
        // As large as the system takes: `.max` is more than that, and ended the app on macOS 26.3.
        socket.newConnectionLimit = NWListener.InfiniteConnectionLimit
        if advertise {
            socket.service = .init(name: nil, type: "_moonship._udp")
        }
    }

    init(store: HostStore, path: String, handler: @escaping Handler) throws {
        self.store = store
        self.handler = handler
        self.path = path
        // One that a Moonship left behind that was ended by force.
        unlink(path)
        let params = NWParameters.tcp
        params.requiredLocalEndpoint = .unix(path: path)
        socket = try NWListener(using: params)
        socket.newConnectionLimit = NWListener.InfiniteConnectionLimit
    }

    func start() async throws -> UInt16 {
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                let saved = state.withLock { state in
                    guard !state.closed, state.start == nil, state.boundPort == nil else { return false }
                    state.start = continuation
                    return true
                }
                guard saved else {
                    continuation.resume(throwing: LinkFailure.invalid)
                    return
                }
                socket.stateUpdateHandler = { [weak self] status in
                    guard let self else { return }
                    switch status {
                    case .ready:
                        guard let port = path == nil ? socket.port?.rawValue : 0 else {
                            stop()
                            return
                        }
                        if let path { chmod(path, 0o600) }
                        let pending = state.withLock {
                            let pending = $0.start
                            $0.boundPort = port
                            $0.start = nil
                            return pending
                        }
                        pending?.resume(returning: port)
                    case .failed, .cancelled: stop()
                    default: break
                    }
                }
                socket.newConnectionHandler = { [weak self] connection in
                    guard let self else {
                        connection.forceCancel()
                        return
                    }
                    let stream =
                        path == nil ? DirectStream(accepting: connection) : DirectStream(handedOn: connection)
                    let id = ObjectIdentifier(stream)
                    guard
                        state.withLock({ state in
                            guard !state.closed, state.streams.count < 160 else { return false }
                            state.streams[id] = stream
                            return true
                        })
                    else {
                        stream.close()
                        return
                    }
                    Task {
                        defer {
                            self.state.withLock {
                                $0.streams[id] = nil
                                $0.channels[id] = nil
                            }
                            stream.close()
                        }
                        do {
                            let channel = try await stream.accept()
                            guard let pin = stream.peerPin, self.path != nil || self.store.allowed(pin) else { return }
                            self.state.withLock { $0.channels[id] = channel }
                            try await self.handler(channel, stream, pin)
                        } catch {
                            // An invalid header, revoked peer or closed stream
                            // ends only this channel. Do not log client data.
                        }
                    }
                }
                socket.start(queue: queue)
                queue.asyncAfter(deadline: .now() + 6) { [weak self] in
                    guard let self, port == nil else { return }
                    stop()
                }
            }
        } onCancel: {
            self.stop()
        }
    }

    func revalidate(settings: HostStore.Settings? = nil) {
        let members = path == nil ? Set((try? store.members().map(\.pin)) ?? []) : nil
        let active = state.withLock { state in
            state.streams.map { ($0.value, state.channels[$0.key]) }
        }
        for (stream, channel) in active {
            if let members, let pin = stream.peerPin, !members.contains(pin) { stream.close() }
            if let settings, let channel, !settings.allows(channel) { stream.close() }
        }
    }

    func stop() {
        let previous = state.withLock { state -> State in
            let snapshot = state
            state = State(closed: true)
            return snapshot
        }
        guard !previous.closed else { return }
        socket.cancel()
        if let path { unlink(path) }
        previous.start?.resume(throwing: LinkFailure.unavailable)
        for stream in previous.streams.values { stream.close() }
    }
    deinit { socket.cancel() }
}
