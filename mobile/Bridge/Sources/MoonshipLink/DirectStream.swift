import CryptoKit
import Foundation
import Network
import Security
import Synchronization

/// One reader, one ordered writer. Reads pull from what carries it on demand.
/// The synchronous Bridge writer has a bounded outstanding budget.
public final class DirectStream: Sendable {
    /// Given for a host: the computer is found by its key, wherever it is.
    public static let anywhere = ""

    /// What carries it.
    private enum Wire: Sendable {
        /// Moonship Direct's own connection.
        case direct(NWConnection)
        /// A socket of this computer, to what carries the road: it says first
        /// by which key the other side is known.
        case local(NWConnection)
        case road(any RoadStream)
    }
    private let wire: Wire
    private let ended: @Sendable () -> Void
    private let queue = DispatchQueue(label: "Moonship Direct", qos: .userInitiated)
    private struct State {
        var closed = false
        var pending = 0
        var receiving = false
        var terminalBlocks = false
        var workspace = false
        var saysWho = false
        var key: Data?
        var waiter: CheckedContinuation<Void, any Error>?
    }
    private let state = Mutex(State())
    private var socket: NWConnection? {
        switch wire {
        case .direct(let socket), .local(let socket): socket
        case .road: nil
        }
    }
    public var active: Bool { !state.withLock { $0.closed } && (socket.map { $0.state == .ready } ?? true) }

    var usesTerminalBlocks: Bool { state.withLock { $0.terminalBlocks } }
    public var offersFileAccess: Bool { state.withLock { $0.workspace } }
    /// While a phone is being connected: both ends know that it says what it
    /// is.
    var saysWho: Bool { state.withLock { $0.saysWho } }

    /// By which the other side is known: the hash of its certificate, or its
    /// key where it came by the road.
    public var peerPin: Data? {
        guard case .direct(let socket) = wire else { return state.withLock { $0.key } }
        guard let meta = socket.metadata(definition: NWProtocolQUIC.definition) as? NWProtocolQUIC.Metadata else {
            return nil
        }
        let pin = Mutex<Data?>(nil)
        _ = sec_protocol_metadata_access_peer_certificate_chain(meta.securityProtocolMetadata) { item in
            pin.withLock { value in
                guard value == nil else { return }
                let leaf = sec_certificate_copy_ref(item).takeRetainedValue()
                value = Data(SHA256.hash(data: SecCertificateCopyData(leaf) as Data))
            }
        }
        return pin.withLock { $0 }
    }

    public convenience init(accepting connection: NWConnection) { self.init(connection) {} }
    /// One that what carries the road hands on, on this computer.
    public convenience init(handedOn socket: NWConnection) { self.init(.local(socket)) {} }
    convenience init(_ connection: NWConnection, ended: @escaping @Sendable () -> Void) {
        self.init(.direct(connection), ended: ended)
    }
    private init(_ wire: Wire, ended: @escaping @Sendable () -> Void) { (self.wire, self.ended) = (wire, ended) }
    deinit { close() }

    public static func dial(
        _ host: String, ticket: LinkTicket, channel: LinkChannel, port: UInt16? = nil,
        opening: Data = Data(), blocks: Bool = false, timeout: Duration = .seconds(2),
        minimumReplyTime: Duration = .zero
    ) async throws -> DirectStream {
        guard host != anywhere else {
            return try await byRoad(
                ticket, channel: channel, opening: opening, timeout: timeout, minimumReplyTime: minimumReplyTime)
        }
        guard ticket.direct, let identity = ticket.identity else { throw LinkFailure.expired }
        guard host.utf8.count <= 255, !host.utf8.contains(0) else { throw LinkFailure.invalid }
        let from = try await Departure.to(host, port: port ?? ticket.port, datagrams: true)
        guard let port = NWEndpoint.Port(rawValue: from.port), port != .any else { throw LinkFailure.invalid }
        let timeout = from.own ? max(timeout, .seconds(4)) : timeout
        // Negotiate in the existing authenticated handshake. Older peers
        // continue speaking the original byte stream without another dial.
        let terminal = blocks || channel == .terminal || channel == .resume
        let params = try LinkSecurity.parameters(identity: identity, terminalBlocks: terminal) {
            [pin = ticket.server] in $0 == pin
        }
        let stream = DirectStream(NWConnection(host: .init(from.host), port: port, using: params), ended: from.ended)
        do {
            // A silent UDP path still gets only the original deadline.
            // After mutual authentication a client may allow time for
            // the capability reply even on a high-latency first visit.
            guard opening.count <= 4096 else { throw LinkFailure.invalid }
            let deadline = ContinuousClock.now + timeout
            try await stream.limited(to: timeout) { try await stream.start() }
            let remaining = max(minimumReplyTime, ContinuousClock.now.duration(to: deadline))
            guard remaining > .zero else { throw LinkFailure.timeout }
            try await stream.limited(to: remaining) {
                try await stream.send(channel.preface + opening)
                try await stream.answered(on: channel)
            }
            return stream
        } catch {
            stream.close()
            throw error
        }
    }

    /// By the road: whoever carries it knows how long the computer may take
    /// to be reached and to say something.
    private static func byRoad(
        _ ticket: LinkTicket, channel: LinkChannel, opening: Data, timeout: Duration, minimumReplyTime: Duration
    ) async throws -> DirectStream {
        guard let way = ticket.road else { throw LinkFailure.expired }
        guard opening.count <= 4096 else { throw LinkFailure.invalid }
        let answers = max(timeout, minimumReplyTime)
        let carried = try await Roads.open(way, channel: channel, opening: opening, within: timeout, answers: answers)
        let stream = DirectStream(.road(carried)) {}
        stream.state.withLock { $0.workspace = true }
        do {
            try Task.checkCancellation()
            try await stream.limited(to: answers) { try await stream.answered(on: channel) }
            return stream
        } catch {
            stream.close()
            throw error
        }
    }

    /// The first byte of the other side: that the stream stands, or why not.
    private func answered(on channel: LinkChannel) async throws {
        switch try await read(count: 1).first {
        case 1: break
        case let answer? where channel == .reach:
            throw ReachFailure(FarPlace.Answer(rawValue: answer) ?? .refused)
        case 0 where channel == .through:
            throw WayRefused(try await message(Refusal.self, maximum: 4096).why)
        case 2: throw LinkFailure.changedKeeper
        case 3: throw LinkFailure.changedHost
        default: throw LinkFailure.rejected
        }
    }

    private struct Refusal: Decodable, Sendable { let why: String }

    public func accept(timeout: Duration = .seconds(5)) async throws -> LinkChannel {
        try await limited(to: timeout) { [self] in
            try await start()
            if case .local = wire {
                let key = try await read(count: 32)
                state.withLock { $0.key = key }
            }
            let data = try await read(count: LinkChannel.length)
            let channel = try LinkChannel.parse(data)
            guard !usesTerminalBlocks || [.terminal, .resume, .through].contains(channel) else {
                throw LinkFailure.invalid
            }
            return channel
        }
    }

    public func confirm() async throws { try await send(Data([1])) }

    public func limited<T: Sendable>(to interval: Duration, _ body: @escaping @Sendable () async throws -> T)
        async throws -> T
    {
        try await withThrowingTaskGroup(of: T.self) { group in
            group.addTask { try await body() }
            group.addTask {
                try await Task.sleep(for: interval)
                throw LinkFailure.timeout
            }
            defer { group.cancelAll() }
            guard let value = try await group.next() else { throw LinkFailure.disconnected }
            return value
        }
    }

    func start(pairing: Bool = false) async throws {
        guard let socket else { return }
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (waiter: CheckedContinuation<Void, any Error>) in
                let ok = state.withLock { state in
                    guard !state.closed, state.waiter == nil else { return false }
                    state.waiter = waiter
                    return true
                }
                guard ok else {
                    waiter.resume(throwing: LinkFailure.disconnected)
                    return
                }
                socket.stateUpdateHandler = { [weak self, weak socket] status in
                    guard let self, let socket else { return }
                    switch status {
                    case .ready:
                        if case .local = wire {
                            state.withLock { state in
                                defer { state.waiter = nil }
                                return state.waiter
                            }?.resume()
                            return
                        }
                        let meta = socket.metadata(definition: NWProtocolQUIC.definition) as? NWProtocolQUIC.Metadata
                        let negotiated = meta?.negotiatedALPN
                        let workspace = negotiated == LinkSecurity.workspaceALPN
                        let blocks = workspace || negotiated == LinkSecurity.terminalALPN
                        let named = negotiated == LinkSecurity.namedPairingALPN
                        guard
                            pairing
                                ? named || negotiated == LinkSecurity.pairingALPN
                                : (blocks || negotiated == LinkSecurity.alpn)
                        else {
                            close(.untrusted)
                            return
                        }
                        let waiting = state.withLock {
                            $0.terminalBlocks = blocks
                            $0.workspace = workspace
                            $0.saysWho = named
                            let current = $0.waiter
                            $0.waiter = nil
                            return current
                        }
                        waiting?.resume()
                    case .failed(.tls): close(.untrusted)
                    case .failed, .cancelled: close()
                    default: break
                    }
                }
                socket.start(queue: queue)
            }
        } onCancel: {
            self.close()
        }
        try Task.checkCancellation()
    }

    public func close() { close(.disconnected) }

    private func close(_ reason: LinkFailure) {
        let result: (Bool, CheckedContinuation<Void, any Error>?) = state.withLock {
            guard !$0.closed else { return (false, nil) }
            $0.closed = true
            let waiting = $0.waiter
            $0.waiter = nil
            return (true, waiting)
        }
        guard result.0 else { return }
        switch wire {
        case .direct(let socket), .local(let socket): socket.forceCancel()
        case .road(let stream): stream.end()
        }
        ended()
        result.1?.resume(throwing: reason)
    }

    public func receive(maximum: Int = 128 << 10) async throws -> Data {
        try await receive(minimum: 1, maximum: maximum)
    }

    private func receive(minimum: Int, maximum: Int) async throws -> Data {
        guard minimum > 0 && maximum >= minimum && maximum <= 16 << 20 else { throw LinkFailure.invalid }
        guard
            state.withLock({ value in
                guard !value.closed && !value.receiving else { return false }
                value.receiving = true
                return true
            })
        else { throw LinkFailure.disconnected }
        defer { state.withLock { $0.receiving = false } }
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { completion in
                if case .road(let stream) = wire {
                    stream.receive(most: maximum) { taken in
                        switch taken {
                        case .success(let bytes) where !bytes.isEmpty: completion.resume(returning: bytes)
                        case .success: completion.resume(throwing: LinkFailure.disconnected)
                        case .failure(let why): completion.resume(throwing: why)
                        }
                    }
                }
                socket?.receive(minimumIncompleteLength: minimum, maximumLength: maximum) { bytes, _, _, error in
                    if let bytes, !bytes.isEmpty {
                        completion.resume(returning: bytes)
                    } else {
                        completion.resume(throwing: error.map { $0 as any Error } ?? LinkFailure.disconnected)
                    }
                }
            }
        } onCancel: {
            self.close()
        }
    }

    public func read(count: Int) async throws -> Data {
        guard (1...(16 << 20)).contains(count) else { throw LinkFailure.invalid }
        var bytes = try await receive(minimum: count, maximum: count)
        while bytes.count < count {
            let left = count - bytes.count
            bytes.append(try await receive(minimum: left, maximum: left))
        }
        return bytes
    }

    /// The road says by itself that both sides are there.
    public func stayActive() {
        guard case .direct(let socket) = wire else { return }
        let meta = socket.metadata(definition: NWProtocolQUIC.definition) as? NWProtocolQUIC.Metadata
        meta?.keepAlive = .seconds(12)
    }

    /// Hands bytes to what carries them, in the order of the calls.
    private func hand(_ data: Data, _ done: @escaping @Sendable ((any Error)?) -> Void) {
        switch wire {
        case .direct(let socket), .local(let socket):
            socket.send(content: data, completion: .contentProcessed { done($0) })
        case .road(let stream): stream.send(data) { done($0) }
        }
    }

    public func videoFrame() async throws -> VideoFrame {
        let size = try LinkMessage.size(await read(count: 4), maximum: VideoFrame.maximum)
        return try VideoFrame.decode(await read(count: size))
    }

    public func message<T: Decodable & Sendable>(_ type: T.Type, maximum: Int = LinkMessage.limit) async throws -> T {
        let length = try LinkMessage.size(await read(count: 4), maximum: min(maximum, LinkMessage.limit))
        return try JSONDecoder().decode(type, from: await read(count: length))
    }

    public func send(_ data: Data) async throws {
        guard !data.isEmpty else { return }
        guard data.count <= 16 << 20 else { throw LinkFailure.overflow }
        guard !state.withLock({ $0.closed }) else { throw LinkFailure.disconnected }
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (completion: CheckedContinuation<Void, any Error>) in
                hand(data) { error in
                    if let error { completion.resume(throwing: error) } else { completion.resume() }
                }
            }
        } onCancel: {
            self.close()
        }
    }

    // Wait for the peer to finish reading the last reply before cancelling
    // what carries it. A send completion alone only means that the bytes
    // were accepted here.
    public func reply(_ data: Data) async throws {
        try await send(data)
        _ = try? await limited(to: .seconds(2)) { try await self.receive(maximum: 1) }
    }

    /// Says that nothing more comes: behind all that was sent, which the
    /// other side reads first. It closes the stream once it has that end; to
    /// close it here before would drop what is still on its way.
    public func finish() async throws {
        guard !state.withLock({ $0.closed }) else { throw LinkFailure.disconnected }
        if case .road(let stream) = wire { return stream.finish() }
        guard let socket else { return }
        try await withCheckedThrowingContinuation { (completion: CheckedContinuation<Void, any Error>) in
            socket.send(
                content: nil, contentContext: .finalMessage, isComplete: true,
                completion: .contentProcessed { error in
                    if let error { completion.resume(throwing: error) } else { completion.resume() }
                })
        }
    }

    public func write(_ data: Data) {
        let size = data.count
        guard size > 0 else { return }
        guard
            state.withLock({ value in
                guard !value.closed && size <= (8 << 20) - value.pending else { return false }
                value.pending += size
                return true
            })
        else {
            close(.overflow)
            return
        }
        hand(data) { [weak self] error in
            guard let self else { return }
            state.withLock { $0.pending -= size }
            if error != nil { close() }
        }
    }
}
