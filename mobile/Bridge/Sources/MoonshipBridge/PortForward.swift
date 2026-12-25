import Foundation
import MoonshipLink
import NIOSSH
import Network

/// A listener forwards a single remote loopback port. Neither the address
/// nor the destination can be changed by a connecting client.
@MainActor
public final class PortForward {
    public let remotePort: Int
    private let ipv6: Bool
    public private(set) var localPort = 0
    public var active: Bool { localPort != 0 && connected }
    private var connected: Bool {
        session?.active == true || preview?.ticket.valid == true || through?.active == true
    }
    public var usesDirect: Bool { directKey != nil }
    /// Which computer's port it is, by its Moonship: it goes on over whatever
    /// way leads there next. Nil where only the login or the pairing tells.
    public var installation: Data?
    public enum Lifetime: Sendable { case connection, recoverable }
    public var onExpired: (() -> Void)?
    private let listener: NWListener
    private let lifetime: Lifetime
    private var account: SSHSession.Account?
    private var preview: DirectPreview?
    private let directKey: Data?
    private var through: ThroughComputer?
    public let developmentServer: DevelopmentServer?
    private var session: SSHSession?
    private var expiry: Task<Void, Never>?
    private var deadline: ContinuousClock.Instant?
    private var opening: CheckedContinuation<Void, Error>?
    private var clients: [UUID: (NWConnection, Task<Void, Never>)] = [:]
    private let queue = DispatchQueue(label: "app.moonship.preview", qos: .userInitiated)

    public let id = UUID()
    private init(
        _ session: SSHSession?, port: Int, local: Int, lifetime: Lifetime, ipv6: Bool = false,
        preview: DirectPreview? = nil, through: ThroughComputer? = nil
    )
        throws
    {
        guard local == 0 || (1024...65535).contains(local) else { throw BridgeFailure.malformed }
        guard (1...65535).contains(port) else { throw BridgeFailure.disconnected }
        if let preview {
            guard session == nil, preview.ticket.valid, preview.server.valid, port == Int(preview.server.port)
            else { throw BridgeFailure.disconnected }
        } else if let through {
            guard session == nil, through.active else { throw BridgeFailure.disconnected }
        } else if session?.active != true {
            throw BridgeFailure.disconnected
        }
        self.session = session
        self.preview = preview
        self.developmentServer = preview?.server
        self.directKey = preview.map { $0.ticket.server + $0.ticket.identity.pin }
        self.through = through
        self.installation = through?.installation
        self.account = session?.account
        self.lifetime = lifetime
        remotePort = port
        self.ipv6 = preview?.server.ipv6 ?? ipv6
        let options = NWProtocolTCP.Options()
        options.noDelay = true
        let params = NWParameters(tls: nil, tcp: options)
        params.requiredLocalEndpoint = .hostPort(host: .ipv4(.loopback), port: .init(rawValue: UInt16(local)) ?? .any)
        listener = try NWListener(using: params)
    }

    public static func start(
        on session: SSHSession, port: Int, local: Int = 0, lifetime: Lifetime = .connection, ipv6: Bool = false
    )
        async throws -> PortForward
    {
        try await listening(PortForward(session, port: port, local: local, lifetime: lifetime, ipv6: ipv6))
    }

    public static func start(preview: DirectPreview) async throws -> PortForward {
        try await listening(
            PortForward(nil, port: Int(preview.server.port), local: 0, lifetime: .recoverable, preview: preview))
    }

    public static func start(through: ThroughComputer, port: Int) async throws -> PortForward {
        try await listening(PortForward(nil, port: port, local: 0, lifetime: .recoverable, through: through))
    }

    private static func listening(_ forward: PortForward) async throws -> PortForward {
        try await withTaskCancellationHandler {
            try Task.checkCancellation()
            try await forward.open()
            try Task.checkCancellation()
        } onCancel: {
            Task { @MainActor in forward.close() }
        }
        return forward
    }

    private func open() async throws {
        listener.newConnectionHandler = { [weak self] client in
            Task { @MainActor in
                guard let self, self.active, self.clients.count < 32 else {
                    client.cancel()
                    return
                }
                self.accept(client)
            }
        }
        listener.stateUpdateHandler = { [weak self] state in
            Task { @MainActor in
                guard let self else { return }
                switch state {
                case .ready:
                    guard self.opening != nil else { return }
                    guard let port = self.listener.port, self.connected else {
                        self.close()
                        return
                    }
                    self.localPort = Int(port.rawValue)
                    self.opening?.resume()
                    self.opening = nil
                case .failed(let error), .waiting(let error):
                    self.opening?.resume(throwing: error)
                    self.opening = nil
                    self.close()
                case .cancelled: self.close()
                default: break
                }
            }
        }
        guard connected else { throw BridgeFailure.disconnected }
        if let session { observe(session) }
        try await withCheckedThrowingContinuation { continuation in
            opening = continuation
            listener.start(queue: queue)
        }
    }

    private func observe(_ source: SSHSession) {
        source.onClose { [weak self, weak source] in
            Task { @MainActor in
                guard let self, let source, self.session === source else { return }
                self.suspend()
            }
        }
    }

    /// Keep just the loopback socket for a brief interruption. Never queue
    /// a request or replay bytes on a different direct-tcpip channel.
    public func suspend() {
        guard lifetime == .recoverable, localPort != 0 else {
            close()
            return
        }
        guard session != nil || preview != nil || through != nil else { return }
        releaseClients()
        let limit = ContinuousClock.now + .seconds(120)
        deadline = limit
        expiry = Task { [weak self] in
            try? await Task.sleep(until: limit, clock: .continuous)
            guard !Task.isCancelled, self?.deadline == limit else { return }
            self?.close()
        }
    }

    /// A new transport may have another IP, but it must have presented
    /// exactly the same verified key and used the same login, or lead to the
    /// `installation` whose port this is.
    public func resume(on source: SSHSession, to installation: Data? = nil) throws {
        if session === source && active { return }
        guard lifetime == .recoverable, localPort != 0, let deadline, deadline > .now,
            source.active, session == nil, through == nil,
            source.account == account || installation != nil && installation == self.installation
        else {
            close()
            throw BridgeFailure.disconnected
        }
        expiry?.cancel()
        expiry = nil
        self.deadline = nil
        session = source
        account = source.account
        observe(source)
    }

    /// Hand over a live listener before the silent SSH socket is closed.
    /// Already relaying clients stay bound to their original channel. A
    /// connection that has not yet sent a byte may finish opening below.
    public func replace(_ old: SSHSession, with new: SSHSession) {
        guard lifetime == .recoverable, session === old, old !== new, new.active,
            new.account == account, localPort != 0
        else { return }
        session = new
        observe(new)
    }

    public func resume(preview incoming: DirectPreview) throws {
        if preview == incoming, active { return }
        guard lifetime == .recoverable, localPort != 0, let deadline, deadline > .now, incoming.ticket.valid,
            preview == nil, session == nil, developmentServer == incoming.server,
            directKey == incoming.ticket.server + incoming.ticket.identity.pin
        else {
            close()
            throw BridgeFailure.disconnected
        }
        expiry?.cancel()
        expiry = nil
        self.deadline = nil
        preview = incoming
    }

    /// The same computer, by whichever connection leads to it now.
    public func resume(through incoming: ThroughComputer) throws {
        guard lifetime == .recoverable, localPort != 0, let deadline, deadline > .now, incoming.active,
            through == nil, preview == nil, session == nil, installation == incoming.installation
        else {
            close()
            throw BridgeFailure.disconnected
        }
        expiry?.cancel()
        expiry = nil
        self.deadline = nil
        through = incoming
    }

    private func releaseClients() {
        through = nil
        preview = nil
        session = nil
        for (client, task) in clients.values {
            client.cancel()
            task.cancel()
        }
        clients.removeAll()
    }

    public func close() {
        let notify = localPort != 0 ? onExpired : nil
        onExpired = nil
        expiry?.cancel()
        expiry = nil
        deadline = nil
        localPort = 0
        opening?.resume(throwing: BridgeFailure.disconnected)
        opening = nil
        listener.cancel()
        releaseClients()
        notify?()
    }

    isolated deinit { close() }

    private func accept(_ client: NWConnection) {
        guard connected else {
            client.cancel()
            return
        }
        let id = UUID()
        client.start(queue: queue)
        let job = Task { [weak self, session, preview, through, remotePort, ipv6] in
            defer {
                client.cancel()
                self?.clients[id] = nil
            }
            do {
                if let preview {
                    let stream = try await preview.stream()
                    defer { stream.close() }
                    try await stream.forwardPreview(client)
                    return
                }
                if let through { return try await Self.relay(client, port: UInt16(remotePort), through) }
                guard let session else { return }
                let request = SSHRequest.forward(port: remotePort, ipv6: ipv6)
                let pipe: SSHPipe
                do {
                    pipe = try await session.open(request)
                } catch {
                    // No local bytes have been read. Never replay a write,
                    // reconnect a closed listener or retry a server refusal.
                    guard !Task.isCancelled, !(error is CancellationError), !session.active,
                        (error as? NIOSSHError)?.type != .channelSetupRejected,
                        let self, self.lifetime == .recoverable, self.localPort != 0,
                        let replacement = self.session, replacement.active,
                        replacement !== session, replacement.account == session.account
                    else { throw error }
                    pipe = try await replacement.open(request)
                }
                defer { pipe.close() }
                try Task.checkCancellation()
                try await Self.relay(client, pipe)
            } catch {
                // Connection errors are surfaced to the WebView by closing
                // this one local connection, independent of other tabs.
            }
        }
        clients[id] = (client, job)
    }

    private nonisolated static func relay(
        _ client: NWConnection, port: UInt16, _ through: ThroughComputer
    ) async throws {
        switch through.passage {
        case .direct:
            let stream = try await through.dial(.web(port))
            defer { stream.close() }
            try await stream.forward(client)
        case .ssh(let session):
            let pipe = try await session.open(.execute(through.command(.web(port))))
            defer { pipe.close() }
            try Task.checkCancellation()
            try await relay(client, pipe)
        }
    }

    private nonisolated static func relay(_ client: NWConnection, _ pipe: SSHPipe) async throws {
        try await withTaskCancellationHandler {
            try await withThrowingTaskGroup(of: Void.self) { group in
                defer {
                    group.cancelAll()
                    pipe.close()
                    client.cancel()
                }
                group.addTask {
                    while !Task.isCancelled {
                        let (bytes, done) = try await receive(client)
                        if let bytes, !bytes.isEmpty { try await pipe.send(bytes) }
                        if done { return }
                    }
                }
                group.addTask {
                    for try await event in pipe.output {
                        guard case .bytes(let bytes) = event else { continue }
                        try await send(bytes, to: client)
                    }
                }
                _ = try await group.next()
            }
        } onCancel: {
            client.cancel()
            pipe.close()
        }
    }

    private nonisolated static func receive(_ client: NWConnection) async throws -> (Data?, Bool) {
        try await withCheckedThrowingContinuation { result in
            client.receive(minimumIncompleteLength: 1, maximumLength: 32768) { data, _, end, error in
                if let error { result.resume(throwing: error) } else { result.resume(returning: (data, end)) }
            }
        }
    }

    private nonisolated static func send(_ data: Data, to client: NWConnection) async throws {
        try await withCheckedThrowingContinuation { (result: CheckedContinuation<Void, Error>) in
            client.send(
                content: data,
                completion: .contentProcessed { error in
                    if let error { result.resume(throwing: error) } else { result.resume() }
                })
        }
    }
}
