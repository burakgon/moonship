import CryptoKit
import Foundation
import Network
import Security
import Synchronization

/// One reader, one ordered writer. Reads pull from Network.framework on
/// demand. The synchronous Bridge writer has a bounded outstanding budget.
public final class DirectStream: Sendable {
    private let wire: NWConnection
    private let ended: @Sendable () -> Void
    private let queue = DispatchQueue(label: "Moonship Direct", qos: .userInitiated)
    private struct State {
        var closed = false
        var pending = 0
        var receiving = false
        var terminalBlocks = false
        var workspace = false
        var saysWho = false
        var waiter: CheckedContinuation<Void, any Error>?
    }
    private let state = Mutex(State())
    public var active: Bool { !state.withLock { $0.closed } && wire.state == .ready }

    var usesTerminalBlocks: Bool { state.withLock { $0.terminalBlocks } }
    public var offersFileAccess: Bool { state.withLock { $0.workspace } }
    /// While a phone is being connected: both ends know that it says what it
    /// is.
    var saysWho: Bool { state.withLock { $0.saysWho } }

    public var peerPin: Data? {
        guard let meta = wire.metadata(definition: NWProtocolQUIC.definition) as? NWProtocolQUIC.Metadata else {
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
    init(_ connection: NWConnection, ended: @escaping @Sendable () -> Void) { (wire, self.ended) = (connection, ended) }
    deinit { close() }

    public static func dial(
        _ host: String, ticket: LinkTicket, channel: LinkChannel, port: UInt16? = nil,
        opening: Data = Data(), blocks: Bool = false, timeout: Duration = .seconds(2),
        minimumReplyTime: Duration = .zero
    ) async throws -> DirectStream {
        guard ticket.valid else { throw LinkFailure.expired }
        guard !host.isEmpty, host.utf8.count <= 255, !host.utf8.contains(0) else { throw LinkFailure.invalid }
        let from = try await Departure.to(host, port: port ?? ticket.port, datagrams: true)
        guard let port = NWEndpoint.Port(rawValue: from.port), port != .any else { throw LinkFailure.invalid }
        let timeout = from.own ? max(timeout, .seconds(4)) : timeout
        // Negotiate in the existing authenticated handshake. Older peers
        // continue speaking the original byte stream without another dial.
        let terminal = blocks || channel == .terminal || channel == .resume
        let params = try LinkSecurity.parameters(identity: ticket.identity, terminalBlocks: terminal) {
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
                switch try await stream.read(count: 1).first {
                case 1: break
                case let answer? where channel == .reach:
                    throw ReachFailure(FarPlace.Answer(rawValue: answer) ?? .refused)
                case 0 where channel == .through:
                    throw WayRefused(try await stream.message(Refusal.self, maximum: 4096).why)
                case 2: throw LinkFailure.changedKeeper
                case 3: throw LinkFailure.changedHost
                default: throw LinkFailure.rejected
                }
            }
            return stream
        } catch {
            stream.close()
            throw error
        }
    }

    private struct Refusal: Decodable, Sendable { let why: String }

    public func accept(timeout: Duration = .seconds(5)) async throws -> LinkChannel {
        try await limited(to: timeout) { [self] in
            try await start()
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
                wire.stateUpdateHandler = { [weak self] status in
                    guard let self else { return }
                    switch status {
                    case .ready:
                        let meta = wire.metadata(definition: NWProtocolQUIC.definition) as? NWProtocolQUIC.Metadata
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
                wire.start(queue: queue)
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
        wire.forceCancel()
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
                wire.receive(minimumIncompleteLength: minimum, maximumLength: maximum) { bytes, _, _, error in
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

    public func stayActive() {
        let meta = wire.metadata(definition: NWProtocolQUIC.definition) as? NWProtocolQUIC.Metadata
        meta?.keepAlive = .seconds(12)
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
                wire.send(
                    content: data,
                    completion: .contentProcessed { error in
                        if let error { completion.resume(throwing: error) } else { completion.resume() }
                    })
            }
        } onCancel: {
            self.close()
        }
    }

    // Wait for the peer to finish reading the last reply before cancelling
    // the underlying QUIC connection. A send completion alone only means
    // Network.framework accepted the bytes.
    public func reply(_ data: Data) async throws {
        try await send(data)
        _ = try? await limited(to: .seconds(2)) { try await self.receive(maximum: 1) }
    }

    /// Says that nothing more comes: behind all that was sent, which the
    /// other side reads first. It closes the stream once it has that end; to
    /// close it here before would drop what is still on its way.
    public func finish() async throws {
        guard !state.withLock({ $0.closed }) else { throw LinkFailure.disconnected }
        try await withCheckedThrowingContinuation { (completion: CheckedContinuation<Void, any Error>) in
            wire.send(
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
        wire.send(
            content: data,
            completion: .contentProcessed { [weak self] error in
                guard let self else { return }
                state.withLock { $0.pending -= size }
                if error != nil { close() }
            })
    }
}
