import CryptoKit
import Foundation
import MoonshipLink
import NIOCore
import NIOSSH
import NIOTransportServices
import Network
import Synchronization

public struct Endpoint: Codable, Hashable, Sendable {
    public var host: String
    public var port: Int
    public var user: String
    public var fingerprints: [String]

    public init(host: String, port: Int = 22, user: String, fingerprints: [String] = []) {
        self.host = host
        self.port = port
        self.user = user
        self.fingerprints = fingerprints
    }

    var networkHost: String {
        if host.hasPrefix("["), host.hasSuffix("]") { return String(host.dropFirst().dropLast()) }
        return host
    }

    public var valid: Bool {
        !networkHost.isEmpty
            && (!host.contains(":") && !host.contains("[") && !host.contains("]") || IPv6Address(networkHost) != nil)
            && !host.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
            && !user.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
            && (1...65535).contains(port) && !host.isEmpty && !user.isEmpty && host.utf8.count < 256
            && user.utf8.count < 256 && !host.contains(where: { $0.isWhitespace || $0.isNewline || "/@".contains($0) })
            && !user.contains(where: { $0.isWhitespace || $0.isNewline || "/@".contains($0) })
    }
}

/// Encoded credentials belong only in a device-local Keychain item.
public enum Credential: Codable, Sendable {
    case password(String)
    case ed25519(Data)
    case p256(Data)
    case enclave(Data)

    public static func generate() throws -> Credential {
        if SecureEnclave.isAvailable {
            let key = try SecureEnclave.P256.Signing.PrivateKey()
            return .enclave(key.dataRepresentation)
        }
        return .ed25519(Curve25519.Signing.PrivateKey().rawRepresentation)
    }

    public var publicKey: String? {
        guard let key = try? identity() else { return nil }
        return String(openSSHPublicKey: key.publicKey)
    }

    fileprivate func identity() throws -> NIOSSHPrivateKey? {
        switch self {
        case .password: return nil
        case .ed25519(let bytes): return try .init(ed25519Key: .init(rawRepresentation: bytes))
        case .enclave(let bytes): return try .init(secureEnclaveP256Key: .init(dataRepresentation: bytes))
        case .p256(let bytes): return try .init(p256Key: .init(rawRepresentation: bytes))
        }
    }

    public static func importing(_ pem: String) throws -> Credential {
        if let key = try? P256.Signing.PrivateKey(pemRepresentation: pem) { return .p256(key.rawRepresentation) }
        // Unencrypted OpenSSH Ed25519. Verify the repeated check word, key type,
        // both public copies and the public half derived from the private seed.
        let lines = pem.split(whereSeparator: \.isNewline)
        guard lines.first == "-----BEGIN OPENSSH PRIVATE KEY-----", lines.last == "-----END OPENSSH PRIVATE KEY-----",
            let encoded = Data(base64Encoded: lines.dropFirst().dropLast().joined()),
            encoded.starts(with: "openssh-key-v1\0".utf8)
        else { throw BridgeFailure.authentication }
        var outer = SSHFields(data: encoded, offset: 15)
        guard try outer.field() == Data("none".utf8), try outer.field() == Data("none".utf8),
            try outer.field().isEmpty, try outer.number() == 1
        else { throw BridgeFailure.authentication }
        var pub = SSHFields(data: try outer.field())
        var secret = SSHFields(data: try outer.field())
        let tag = Data("ssh-ed25519".utf8)
        guard try pub.field() == tag, try secret.number() == secret.number(),
            try secret.field() == tag
        else { throw BridgeFailure.authentication }
        let publicBytes = try secret.field()
        let key = try secret.field()
        guard key.count == 64, publicBytes.count == 32, key.suffix(32) == publicBytes,
            try pub.field() == publicBytes,
            try Curve25519.Signing.PrivateKey(rawRepresentation: key.prefix(32)).publicKey.rawRepresentation
                == publicBytes
        else { throw BridgeFailure.authentication }
        return .ed25519(Data(key.prefix(32)))
    }
}

struct SSHFields {
    let data: Data
    var offset = 0

    mutating func number() throws -> UInt32 {
        guard data.count - offset >= 4 else { throw BridgeFailure.malformed }
        defer { offset += 4 }
        return data.withUnsafeBytes { UInt32(bigEndian: $0.loadUnaligned(fromByteOffset: offset, as: UInt32.self)) }
    }

    mutating func field() throws -> Data {
        let count = Int(try number())
        guard data.count - offset >= count else { throw BridgeFailure.malformed }
        defer { offset += count }
        let start = data.startIndex + offset
        return data.subdata(in: start..<(start + count))
    }
}

/// A fallback route can start SSH negotiation while the primary
/// route is unreachable. Only one verified route may try the login.
private final class LoginGate: Sendable {
    private let claimed = Mutex(false)
    var active: Bool { claimed.withLock { $0 } }
    // A relay can accept TCP and close it before SSH starts. No credential
    // has been offered in that case. Keep the stricter retry limit for a
    // server that closes during or after an actual login attempt.
    var closed: BridgeFailure { active ? .ended : .disconnected }
    func take() -> Bool {
        claimed.withLock { taken in
            if taken { return false }
            taken = true
            return true
        }
    }
}

/// NIOTS may still be resolving a name when another route wins.
private final class DialAttempt: Sendable {
    private struct State {
        var cancelled = false
        var channel: Channel?
    }
    private let state = Mutex(State())

    func bind(_ channel: Channel) -> Bool {
        state.withLock { value in
            guard !value.cancelled else { return false }
            value.channel = channel
            return true
        }
    }

    func cancel() {
        let channel = state.withLock { value in
            value.cancelled = true
            return value.channel
        }
        channel?.close(promise: nil)
    }
}

private final class Login: NIOSSHClientUserAuthenticationDelegate, NIOSSHClientServerAuthenticationDelegate {
    let endpoint: Endpoint
    var credential: Credential?
    var failure: BridgeFailure?
    private(set) var verifiedKey: String?

    let gate: LoginGate
    private var chosen = false

    init(_ endpoint: Endpoint, _ credential: Credential, _ gate: LoginGate) {
        self.gate = gate
        self.endpoint = endpoint
        self.credential = credential
    }

    func validateHostKey(hostKey: NIOSSHPublicKey, validationCompletePromise promise: EventLoopPromise<Void>) {
        let fields = String(openSSHPublicKey: hostKey).split(separator: " ")
        guard fields.count >= 2, let raw = Data(base64Encoded: String(fields[1])) else {
            promise.fail(BridgeFailure.malformed)
            return
        }
        let fingerprint =
            "SHA256:" + Data(SHA256.hash(data: raw)).base64EncodedString().replacingOccurrences(of: "=", with: "")
        guard endpoint.fingerprints.contains(fingerprint) else {
            let unknown = BridgeFailure.hostKey(fingerprint, kind: String(fields[0]))
            failure = unknown
            promise.fail(unknown)
            return
        }
        verifiedKey = fingerprint
        promise.succeed(())
    }

    func nextAuthenticationType(
        availableMethods: NIOSSHAvailableUserAuthenticationMethods,
        nextChallengePromise promise: EventLoopPromise<NIOSSHUserAuthenticationOffer?>
    ) {
        if !chosen {
            guard gate.take() else {
                promise.fail(CancellationError())
                return
            }
            chosen = true
        }
        defer { credential = nil }
        if case .password(let password) = credential, availableMethods.contains(.password) {
            promise.succeed(
                .init(username: endpoint.user, serviceName: "", offer: .password(.init(password: password))))
        } else if let key = try? credential?.identity(), availableMethods.contains(.publicKey) {
            promise.succeed(.init(username: endpoint.user, serviceName: "", offer: .privateKey(.init(privateKey: key))))
        } else {
            failure = .authentication
            promise.fail(BridgeFailure.authentication)
        }
    }
}

private final class LoginEvents: ChannelInboundHandler {
    typealias InboundIn = Any
    let login: Login
    var ready: AsyncThrowingStream<String, Error>.Continuation?

    init(login: Login, ready: AsyncThrowingStream<String, Error>.Continuation) {
        self.login = login
        self.ready = ready
    }

    func userInboundEventTriggered(context: ChannelHandlerContext, event: Any) {
        if event is UserAuthSuccessEvent {
            if let key = login.verifiedKey {
                ready?.yield(key)
                ready?.finish()
            } else {
                ready?.finish(throwing: BridgeFailure.authentication)
            }
            ready = nil
        } else {
            context.fireUserInboundEventTriggered(event)
        }
    }

    func channelInactive(context: ChannelHandlerContext) {
        ready?.finish(throwing: login.failure ?? login.gate.closed)
        ready = nil
        context.fireChannelInactive()
    }

    func errorCaught(context: ChannelHandlerContext, error: Error) {
        ready?.finish(throwing: login.failure ?? error)
        ready = nil
        context.close(promise: nil)
    }
}

public enum SSHRequest: Sendable {
    case execute(String)
    case terminal(command: String?, columns: Int, rows: Int)
    case files
    case forward(port: Int, ipv6: Bool = false)
    /// Whatever the computer reaches there. It may take its time to answer.
    case reach(FarPlace)
}

public enum SSHOutput: Sendable {
    case bytes(Data)
    case stderr(Data)
    case status(Int)
}

/// Count progress without retaining any packet data. This sits before
/// the SSH codec so a large upload's window updates also count.
private final class TransportProgress: ChannelInboundHandler, Sendable {
    typealias InboundIn = ByteBuffer
    let reads = Atomic<UInt64>(0)

    func channelRead(context: ChannelHandlerContext, data: NIOAny) {
        reads.wrappingAdd(1, ordering: .relaxed)
        context.fireChannelRead(data)
    }
}

private final class OutputHandler: ChannelInboundHandler {
    typealias InboundIn = SSHChannelData
    let source: AsyncThrowingStream<SSHOutput, Error>.Continuation

    init(_ source: AsyncThrowingStream<SSHOutput, Error>.Continuation) { self.source = source }

    func channelRead(context: ChannelHandlerContext, data: NIOAny) {
        let payload = unwrapInboundIn(data)
        guard case .byteBuffer(let buffer) = payload.data else { return }
        let bytes = buffer.withUnsafeReadableBytes { Data($0) }
        if case .dropped = source.yield(payload.type == .stdErr ? .stderr(bytes) : .bytes(bytes)) {
            errorCaught(context: context, error: BridgeFailure.overflow)
        }
    }

    func userInboundEventTriggered(context: ChannelHandlerContext, event: Any) {
        if let exit = event as? SSHChannelRequestEvent.ExitStatus {
            source.yield(.status(exit.exitStatus))
        } else if let signal = event as? SSHChannelRequestEvent.ExitSignal {
            errorCaught(context: context, error: BridgeFailure.remote(signal.signalName))
        } else if event is ChannelFailureEvent {
            errorCaught(
                context: context, error: BridgeFailure.remote(String(localized: "The computer refused the request.")))
        } else {
            context.fireUserInboundEventTriggered(event)
        }
    }

    func channelInactive(context: ChannelHandlerContext) {
        source.finish()
        context.fireChannelInactive()
    }

    func errorCaught(context: ChannelHandlerContext, error: Error) {
        source.finish(throwing: error)
        context.close(promise: nil)
    }
}

public final class SSHPipe: Sendable {
    let channel: Channel
    public let output: AsyncThrowingStream<SSHOutput, Error>

    private let source: AsyncThrowingStream<SSHOutput, Error>.Continuation
    private let closed = Mutex(false)

    fileprivate init(
        _ channel: Channel, _ output: AsyncThrowingStream<SSHOutput, Error>,
        _ source: AsyncThrowingStream<SSHOutput, Error>.Continuation
    ) {
        self.channel = channel
        self.output = output
        self.source = source
    }

    public var active: Bool { !closed.withLock { $0 } && channel.isActive }

    private let outstanding = Mutex(0)

    /// Raw PTYs have no Moonship write acknowledgements. Bound the bytes
    /// still owned by the transport and refuse new input under pressure.
    public func writeInput(_ data: Data) throws {
        guard !data.isEmpty else { return }
        guard active else { throw BridgeFailure.disconnected }
        try outstanding.withLock { count in
            guard data.count <= (2 << 20) - count else { throw BridgeFailure.overflow }
            count += data.count
        }
        let message = SSHChannelData(type: .channel, data: .byteBuffer(ByteBuffer(bytes: data)))
        channel.writeAndFlush(message).whenComplete { [weak self, length = data.count] result in
            self?.outstanding.withLock { $0 -= length }
            if case .failure(let error) = result { self?.finish(error) }
        }
    }

    public func write(_ data: Data) {
        guard active, !data.isEmpty else { return }
        let message = SSHChannelData(type: .channel, data: .byteBuffer(ByteBuffer(bytes: data)))
        channel.writeAndFlush(message).whenFailure { [weak self] error in self?.finish(error) }
    }

    func expire(milliseconds: Int64) -> Scheduled<Void> {
        channel.eventLoop.scheduleTask(in: .milliseconds(milliseconds)) { [weak self] in
            self?.finish(BridgeFailure.timeout)
        }
    }

    func expire(after seconds: Int64) -> Scheduled<Void> {
        channel.eventLoop.scheduleTask(in: .seconds(seconds)) { [weak self] in self?.finish(BridgeFailure.timeout) }
    }

    public func send(_ data: Data) async throws {
        try Task.checkCancellation()
        guard active else { throw BridgeFailure.disconnected }
        let message = SSHChannelData(type: .channel, data: .byteBuffer(ByteBuffer(bytes: data)))
        let pending: EventLoopFuture<Void> = channel.writeAndFlush(message)
        try await withTaskCancellationHandler {
            try await pending.get()
        } onCancel: {
            self.close()
        }
    }

    public func resize(columns: Int, rows: Int, width: Int, height: Int) {
        let event = SSHChannelRequestEvent.WindowChangeRequest(
            terminalCharacterWidth: max(1, columns), terminalRowHeight: max(1, rows),
            terminalPixelWidth: max(0, width), terminalPixelHeight: max(0, height))
        channel.triggerUserOutboundEvent(event, promise: nil)
    }

    /// Closing an SSH child normally waits for the peer to acknowledge the
    /// close. A disappeared route can never answer. Release local readers now
    /// so a heartbeat timeout can immediately start a fresh transport.
    private func finish(_ error: Error?) {
        guard
            closed.withLock({ closed in
                if closed { return false }
                closed = true
                return true
            })
        else { return }
        source.finish(throwing: error)
        channel.close(promise: nil)
    }

    public func close() { finish(nil) }
    deinit { close() }
}

/// A jump session is itself an SSH child. Its acknowledgment can be
/// missing indefinitely even when the parent TCP connection stays open.
/// Local shutdown and the transport's close future race to publish one end.
private final class SessionEnd: Sendable {
    typealias Observer = @Sendable () -> Void
    private let observers = Mutex<[Observer]?>([])

    var finished: Bool { observers.withLock { $0 == nil } }

    func observe(_ observer: @escaping Observer) {
        let done = observers.withLock { actions in
            guard actions != nil else { return true }
            actions?.append(observer)
            return false
        }
        if done { observer() }
    }

    @discardableResult
    func finish() -> Bool {
        let actions = observers.withLock { actions in
            defer { actions = nil }
            return actions
        }
        guard let actions else { return false }
        for action in actions { action() }
        return true
    }
}

public final class SSHSession: Sendable {
    private let end = SessionEnd()
    private let channel: Channel
    private let jump: SSHSession?
    public struct Account: Equatable, Sendable {
        let user, fingerprint: String

        public func matches(_ endpoint: Endpoint) -> Bool {
            user == endpoint.user && endpoint.fingerprints.contains(fingerprint)
        }
    }
    // A speculative switch must not interrupt a concurrent SFTP transfer,
    // forwarded request, remote command or a connection using us as a jump.
    private let channels = Mutex(0)
    public var hasChannels: Bool { channels.withLock { $0 > 0 } }
    public var hasSingleChannel: Bool { channels.withLock { $0 == 1 } }
    private struct ForwardOpens {
        var count = 0
        var since = ContinuousClock.now
        var reads: UInt64 = 0
    }
    private let openingForwards = Mutex(ForwardOpens())

    /// Give a transfer or a relaying socket more time than a new open.
    public var hasEstablishedChannels: Bool {
        let opening = openingForwards.withLock { $0.count }
        return channels.withLock { $0 > opening }
    }

    /// Only a pending channel open can request recovery. Silence while
    /// a server is computing a response is normal and must not retry it.
    public var hasStalledForward: Bool {
        let now = ContinuousClock.now
        return openingForwards.withLock { pending in
            guard pending.count > 0 else { return false }
            let observed = inboundGeneration
            if pending.reads != observed {
                pending.reads = observed
                pending.since = now
            }
            return now - pending.since >= .milliseconds(400)
        }
    }

    public var inboundGeneration: UInt64 { progress.reads.load(ordering: .relaxed) }
    public let account: Account
    let datagramHost: String?
    private let progress: TransportProgress
    private init(
        channel: Channel, via jump: SSHSession?, account: Account, datagramHost: String?, progress: TransportProgress
    ) {
        self.progress = progress
        self.datagramHost = datagramHost
        self.channel = channel
        self.jump = jump
        self.account = account
        channel.closeFuture.whenComplete { [end] _ in end.finish() }
    }
    public var active: Bool { !end.finished && channel.isActive }
    public func close() { if end.finish() { channel.close(promise: nil) } }
    deinit { close() }

    public func onClose(_ handler: @escaping @Sendable () -> Void) {
        end.observe(handler)
    }

    public static func connect(to endpoint: Endpoint, using credential: Credential, via path: SSHRoute = .direct)
        async throws -> SSHSession
    {
        try await connect(to: endpoint, using: credential, gate: LoginGate(), via: path)
    }

    public static func connect(routes: [Endpoint], using credential: Credential, via path: SSHRoute = .direct)
        async throws -> (SSHSession, Endpoint)
    {
        guard let primary = routes.first, primary.valid else {
            throw BridgeFailure.remote(String(localized: "This address cannot be used."))
        }
        guard routes.count == 2, !primary.fingerprints.isEmpty, primary != routes[1] else {
            return (try await connect(to: primary, using: credential, via: path), primary)
        }
        let other = routes[1]
        guard other.valid, other.user == primary.user, other.fingerprints == primary.fingerprints else {
            throw BridgeFailure.remote(String(localized: "The routes must identify the same account and computer."))
        }
        let gate = LoginGate()
        // Race connection setup only. An explicit refusal is conclusive,
        // so release the other verified address immediately. For a silent
        // route give the preferred address a brief head start. Never retry
        // a rejected credential or a host key mismatch on another route.
        return try await withThrowingTaskGroup(of: (SSHSession, Endpoint)?.self) { group in
            group.addTask {
                (try await connect(to: primary, using: credential, gate: gate, via: path), primary)
            }
            group.addTask {
                try await Task.sleep(for: .milliseconds(150))
                return nil
            }
            defer { group.cancelAll() }
            var outstanding = 1
            var alternateStarted = false
            var last: Error = BridgeFailure.disconnected
            while let result = await group.nextResult() {
                try Task.checkCancellation()
                switch result {
                case .success(let value?): return value
                case .success(nil): break
                case .failure(let error):
                    outstanding -= 1
                    if case .hostKey = error as? BridgeFailure { throw error }
                    if case .authentication = error as? BridgeFailure { throw error }
                    if !(error is CancellationError) { last = error }
                }
                if !alternateStarted && !gate.active {
                    alternateStarted = true
                    outstanding += 1
                    group.addTask {
                        try Task.checkCancellation()
                        guard !gate.active else { throw CancellationError() }
                        return (try await connect(to: other, using: credential, gate: gate, via: path), other)
                    }
                }
                if outstanding == 0 { break }
            }
            throw last
        }
    }

    private static func connect(
        to endpoint: Endpoint, using credential: Credential, gate: LoginGate, via path: SSHRoute
    ) async throws -> SSHSession {
        try Task.checkCancellation()
        guard endpoint.valid else { throw BridgeFailure.remote(String(localized: "This address cannot be used.")) }
        let attempt = DialAttempt()
        let progress = TransportProgress()
        let (events, ready) = AsyncThrowingStream<String, Error>.makeStream(bufferingPolicy: .bufferingOldest(1))
        let attach: @Sendable (Channel) -> EventLoopFuture<Void> = { channel in
            channel.eventLoop.makeCompletedFuture {
                guard attempt.bind(channel) else { throw CancellationError() }
                let login = Login(endpoint, credential, gate)
                let config = SSHClientConfiguration(userAuthDelegate: login, serverAuthDelegate: login)
                let ssh = NIOSSHHandler(
                    role: .client(config), allocator: channel.allocator, inboundChildChannelInitializer: nil)
                let pipeline = channel.pipeline.syncOperations
                if case .jump = path { try pipeline.addHandler(JumpStream()) }
                if case .proxy(let proxy) = path {
                    try pipeline.addHandler(ProxyTunnel(proxy: proxy, destination: endpoint))
                }
                try pipeline.addHandler(progress)
                try pipeline.addHandler(ssh)
                try pipeline.addHandler(LoginEvents(login: login, ready: ready))
            }
        }
        let connection: Channel
        let parent: SSHSession?
        var own = false
        if case .jump(let hop) = path {
            parent = hop
            connection = try await hop.openJump(to: endpoint, attach: attach)
        } else {
            parent = nil
            let tcp = NWProtocolTCP.Options()
            tcp.noDelay = true
            tcp.enableKeepalive = true
            tcp.keepaliveIdle = 12
            tcp.keepaliveInterval = 3
            tcp.keepaliveCount = 3
            let dial = NIOTSConnectionBootstrap(group: NIOTSEventLoopGroup.singleton)
                .connectTimeout(.seconds(7)).tcpOptions(tcp).withQoS(.userInitiated)
                .channelOption(NIOTSChannelOptions.waitForActivity, value: false)
                .channelInitializer(attach)
            let destination: Endpoint
            if case .proxy(let settings) = path {
                guard settings.valid else { throw BridgeFailure.remote(String(localized: "Invalid proxy settings.")) }
                if settings.kind == .https { _ = dial.tlsOptions(NWProtocolTLS.Options()) }
                destination = Endpoint(host: settings.host, port: settings.port, user: "proxy")
            } else {
                destination = endpoint
            }
            guard let port = UInt16(exactly: destination.port) else { throw BridgeFailure.malformed }
            let from = try await Departure.to(destination.networkHost, port: port)
            own = from.own
            let pending = dial.connect(host: from.host, port: Int(from.port))
            connection = try await withTaskCancellationHandler {
                try await pending.get()
            } onCancel: {
                attempt.cancel()
            }
        }
        // NIOSSHHandler consumes channelInactive. A peer that closes before
        // sending a banner has no authentication event, so observe the
        // transport directly as well. Both completions are idempotent.
        connection.closeFuture.whenComplete { _ in ready.finish(throwing: gate.closed) }
        let deadline = connection.eventLoop.scheduleTask(in: .seconds(12)) {
            ready.finish(throwing: BridgeFailure.timeout)
            connection.close(promise: nil)
        }
        defer { deadline.cancel() }
        do {
            let key = try await withTaskCancellationHandler {
                var iterator = events.makeAsyncIterator()
                guard let verified = try await iterator.next() else {
                    try Task.checkCancellation()
                    throw gate.closed
                }
                try Task.checkCancellation()
                guard connection.isActive else { throw BridgeFailure.disconnected }
                return verified
            } onCancel: {
                connection.close(promise: nil)
            }
            // UDP must never silently bypass the configured SSH proxy or jump.
            let udp: String?
            if case .direct = path {
                udp = own ? endpoint.networkHost : connection.remoteAddress?.ipAddress ?? endpoint.networkHost
            } else {
                udp = nil
            }
            return SSHSession(
                channel: connection, via: parent, account: .init(user: endpoint.user, fingerprint: key),
                datagramHost: udp, progress: progress)
        } catch {
            connection.close(promise: nil)
            throw error
        }
    }

    private func openJump(to endpoint: Endpoint, attach: @escaping @Sendable (Channel) -> EventLoopFuture<Void>)
        async throws -> Channel
    {
        guard active else { throw BridgeFailure.disconnected }
        let pending = channel.eventLoop.flatSubmit { [channel] in
            do {
                let ssh = try channel.pipeline.syncOperations.handler(type: NIOSSHHandler.self)
                let child = channel.eventLoop.makePromise(of: Channel.self)
                let destination = SSHChannelType.DirectTCPIP(
                    targetHost: endpoint.networkHost, targetPort: endpoint.port,
                    originatorAddress: try .init(ipAddress: "127.0.0.1", port: 0))
                ssh.createChannel(child, channelType: .directTCPIP(destination)) { inner, _ in attach(inner) }
                return child.futureResult
            } catch { return channel.eventLoop.makeFailedFuture(error) }
        }
        return try await awaitChannel(pending)
    }

    /// Send a fresh channel-open request without invoking a program. A
    /// refusal by a server with MaxSessions=1 also proves the path is live.
    public func probe() async throws {
        try await probe(timeout: .seconds(10))
    }

    /// Validate an established file/preview connection during a Direct
    /// handover. A refused channel or traffic on any existing channel is
    /// enough to keep the login. This check never closes the parent.
    public func responds(withinMilliseconds limit: Int) async -> Bool {
        guard !Task.isCancelled, active else { return false }
        let before = inboundGeneration
        do {
            try await probe(timeout: .milliseconds(Int64(min(10_000, max(1, limit)))))
            return active && !Task.isCancelled
        } catch {
            return active && !Task.isCancelled && inboundGeneration != before
        }
    }

    private func probe(timeout: TimeAmount) async throws {
        try Task.checkCancellation()
        guard active else { throw BridgeFailure.disconnected }
        let pending = channel.eventLoop.flatSubmit { [channel] in
            guard let mux = try? channel.pipeline.syncOperations.handler(type: NIOSSHHandler.self) else {
                return channel.eventLoop.makeFailedFuture(BridgeFailure.disconnected) as EventLoopFuture<Channel>
            }
            let handle = channel.eventLoop.makePromise(of: Channel.self)
            mux.createChannel(handle, channelType: .session) { child, _ in child.eventLoop.makeSucceededVoidFuture() }
            return handle.futureResult
        }
        do {
            let child = try await awaitChannel(pending, timeout: timeout)
            child.close(promise: nil)
        } catch let error as NIOSSHError where error.type == .channelSetupRejected && active {
            return
        }
    }

    public func open(_ request: SSHRequest) async throws -> SSHPipe {
        guard active else { throw BridgeFailure.disconnected }
        if case .forward = request {
            openingForwards.withLock { pending in
                if pending.count == 0 {
                    pending.since = .now
                    pending.reads = inboundGeneration
                }
                pending.count += 1
            }
        }
        defer {
            if case .forward = request { openingForwards.withLock { $0.count -= 1 } }
        }
        let (stream, source) = AsyncThrowingStream<SSHOutput, Error>.makeStream(bufferingPolicy: .bufferingOldest(512))
        try Task.checkCancellation()
        let pending = channel.eventLoop.flatSubmit { [channel] in
            do {
                let ssh = try channel.pipeline.syncOperations.handler(type: NIOSSHHandler.self)
                let type: SSHChannelType
                if case .forward(let port, let ipv6) = request {
                    guard (1...65535).contains(port) else { throw BridgeFailure.malformed }
                    type = .directTCPIP(
                        .init(
                            targetHost: ipv6 ? "::1" : "127.0.0.1", targetPort: port,
                            originatorAddress: try .init(ipAddress: "127.0.0.1", port: 0)))
                } else if case .reach(let place) = request {
                    guard place.valid else { throw BridgeFailure.malformed }
                    type = .directTCPIP(
                        .init(
                            targetHost: place.host, targetPort: Int(place.port),
                            originatorAddress: try .init(ipAddress: "127.0.0.1", port: 0)))
                } else {
                    type = .session
                }
                let promise = channel.eventLoop.makePromise(of: Channel.self)
                ssh.createChannel(promise, channelType: type) { child, _ in
                    child.eventLoop.makeCompletedFuture {
                        try child.pipeline.syncOperations.addHandler(OutputHandler(source))
                    }
                }
                return promise.futureResult
            } catch { return channel.eventLoop.makeFailedFuture(error) }
        }
        let pipe = try await awaitChannel(pending)
        let result = SSHPipe(pipe, stream, source)
        let timeout = result.expire(after: 10)
        defer { timeout.cancel() }
        do {
            try Task.checkCancellation()
            switch request {
            case .execute(let command):
                try await pipe.triggerUserOutboundEvent(
                    SSHChannelRequestEvent.ExecRequest(command: command, wantReply: true)
                ).get()
            case .terminal(let command, let cols, let rows):
                let pty = SSHChannelRequestEvent.PseudoTerminalRequest(
                    wantReply: true, term: "xterm-256color", terminalCharacterWidth: max(cols, 1),
                    terminalRowHeight: max(rows, 1),
                    terminalPixelWidth: 0, terminalPixelHeight: 0, terminalModes: .init([:]))
                try await pipe.triggerUserOutboundEvent(pty).get()
                if let command {
                    try await pipe.triggerUserOutboundEvent(
                        SSHChannelRequestEvent.ExecRequest(command: command, wantReply: true)
                    ).get()
                } else {
                    try await pipe.triggerUserOutboundEvent(SSHChannelRequestEvent.ShellRequest(wantReply: true)).get()
                }
            case .files:
                try await pipe.triggerUserOutboundEvent(
                    SSHChannelRequestEvent.SubsystemRequest(subsystem: "sftp", wantReply: true)
                ).get()
            case .forward, .reach: break
            }
            return result
        } catch {
            result.close()
            throw error
        }
    }

    /// A silent or cancelled channel open must not stall the rest of the
    /// session. If a peer accepts a late open, close that child immediately.
    private func awaitChannel(_ future: EventLoopFuture<Channel>, timeout: TimeAmount = .seconds(10)) async throws
        -> Channel
    {
        channels.withLock { $0 += 1 }
        var opened = false
        defer { if !opened { channels.withLock { $0 -= 1 } } }
        let (result, continuation) = AsyncThrowingStream<Channel, Error>.makeStream(
            bufferingPolicy: .bufferingOldest(1))
        let deadline = channel.eventLoop.scheduleTask(in: timeout) {
            continuation.finish(throwing: BridgeFailure.timeout)
        }
        defer { deadline.cancel() }
        future.whenComplete { opened in
            switch opened {
            case .failure(let error): continuation.finish(throwing: error)
            case .success(let child):
                if case .terminated = continuation.yield(child) { child.close(promise: nil) }
                continuation.finish()
            }
        }
        var reader = result.makeAsyncIterator()
        guard let child = try await reader.next() else {
            try Task.checkCancellation()
            throw BridgeFailure.ended
        }
        opened = true
        child.closeFuture.whenComplete { [weak self] _ in self?.channels.withLock { $0 -= 1 } }
        return child
    }

    public func run(
        _ command: String, limit: Int = 4 << 20, seconds: Int64 = 15,
        input: Data = Data()
    ) async throws -> Data {
        let pipe = try await open(.execute(command))
        let stop = pipe.expire(after: seconds)
        defer {
            stop.cancel()
            pipe.close()
        }
        return try await withTaskCancellationHandler {
            var out = Data()
            var err = Data()
            var status: Int?
            if !input.isEmpty { try await pipe.send(input) }
            for try await event in pipe.output {
                switch event {
                case .bytes(let bytes):
                    guard bytes.count <= limit - out.count else { throw BridgeFailure.overflow }
                    out.append(bytes)
                case .stderr(let bytes): if err.count < 8192 { err.append(bytes.prefix(8192)) }
                case .status(let code): status = code
                }
            }
            try Task.checkCancellation()
            guard let status else { throw BridgeFailure.ended }
            guard status == 0 else {
                let line = String(decoding: err, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
                throw BridgeFailure.remote(
                    line.isEmpty ? String(localized: "Command exited with code \(status).") : line)
            }
            return out
        } onCancel: {
            pipe.close()
        }
    }
}
