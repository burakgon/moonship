import Foundation
import MoonshipLink
import Synchronization

/// SFTP runs on an isolated byte stream in either transport. Callers keep
/// the same account and connection for a whole transfer, including cleanup.
public protocol FileSession: AnyObject, Sendable {
    var account: SSHSession.Account { get }
    var active: Bool { get }
    func openFilePipe() async throws -> any FilePipe
}

public protocol FilePipe: AnyObject, Sendable {
    var output: AsyncThrowingStream<SSHOutput, Error> { get }
    func send(_ packet: Data) async throws
    func close()
}
extension SSHSession: FileSession {
    public func openFilePipe() async throws -> any FilePipe { try await open(.files) }
}
extension SSHPipe: FilePipe {}

extension FilePipe {
    /// Preserve the SSH event-loop timer for bulk transfers.
    func armTimeout() -> () -> Void {
        if let ssh = self as? SSHPipe ?? (self as? ThroughFilePipe)?.pipe {
            let timer = ssh.expire(after: 20)
            return { timer.cancel() }
        }
        let timer = Task.detached { [weak self] in
            do { try await Task.sleep(for: .seconds(20)) } catch { return }
            self?.close()
        }
        return { timer.cancel() }
    }
}

public final class DirectFileSession: FileSession {
    public let account: SSHSession.Account
    private let ticket: LinkTicket
    private let host: String
    private let port: UInt16?
    private let streams = Mutex<[ObjectIdentifier: DirectStream]?>([:])

    public init(host: String, user: String, ticket: LinkTicket, installation: Data, port: UInt16? = nil) throws {
        guard !user.isEmpty, ticket.valid, installation.count == 16 else { throw BridgeFailure.changedDevice }
        self.host = host
        self.port = port
        self.ticket = ticket
        let identity = (ticket.server + installation).base64EncodedString()
        account = SSHSession.Account(user: user, fingerprint: "Direct:" + identity)
    }

    public var active: Bool { ticket.valid && streams.withLock { $0 != nil } }

    public func openFilePipe() async throws -> any FilePipe {
        try Task.checkCancellation()
        guard active else { throw BridgeFailure.disconnected }
        let stream: DirectStream
        do {
            stream = try await DirectStream.dial(
                host, ticket: ticket, channel: .files, port: port, timeout: .seconds(5))
        } catch {
            try Task.checkCancellation()
            guard active else { throw BridgeFailure.disconnected }
            throw BridgeFailure.remote(
                String(
                    localized: "Can’t open files on this computer. Check the connection and update Moonship there."))
        }
        let id = ObjectIdentifier(stream)
        let attached = streams.withLock { entries -> Bool in
            guard entries != nil, !Task.isCancelled else { return false }
            entries?[id] = stream
            return true
        }
        guard attached else {
            stream.close()
            throw BridgeFailure.disconnected
        }
        return DirectFilePipe(stream) { [weak self] in
            self?.streams.withLock { $0?[id] = nil }
        }
    }

    public func close() {
        let active = streams.withLock { value in
            let old = value
            value = nil
            return old
        }
        if let active {
            for stream in active.values { stream.close() }
        }
    }
    deinit { close() }
}

final class DirectFilePipe: FilePipe {
    private let stream: DirectStream
    private let ended: @Sendable () -> Void
    let output: AsyncThrowingStream<SSHOutput, Error>

    init(_ stream: DirectStream, ended: @escaping @Sendable () -> Void) {
        self.stream = stream
        self.ended = ended
        output = AsyncThrowingStream(unfolding: { .bytes(try await stream.receive()) })
    }
    func send(_ packet: Data) async throws { try await stream.send(packet) }
    func close() {
        stream.close()
        ended()
    }
    deinit { close() }
}
