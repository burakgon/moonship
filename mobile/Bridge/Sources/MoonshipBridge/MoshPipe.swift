import Foundation
import MoonshipLink
import MoshBootstrap
import MoshCore
import Observation

@MainActor
public protocol TerminalPipe: AnyObject, Sendable {
    var output: AsyncThrowingStream<SSHOutput, Error> { get }
    var active: Bool { get }
    func writeInput(_ data: Data) throws
    func resize(columns: Int, rows: Int, width: Int, height: Int)
    func close()
}

extension SSHPipe: TerminalPipe {}

/// SSH verifies the server and returns the ephemeral UDP key. The key
/// never goes in the profile, diagnostics, a URL or a command line.
@MainActor @Observable
public final class MoshPipe: TerminalPipe {
    private enum Event: Sendable {
        case send(MoshClientOp)
        case suspend, resume
    }
    private let client: MoshClientSession
    private let identity: SSHSession.Account
    private let incoming: AsyncThrowingStream<SSHOutput, Error>.Continuation
    private let events: AsyncStream<Event>.Continuation
    public let output: AsyncThrowingStream<SSHOutput, Error>
    public private(set) var active = true
    @ObservationIgnored private var writer: Task<Void, Never>?
    @ObservationIgnored private var reader: Task<Void, Never>?
    @ObservationIgnored private var timeout: Task<Void, Never>?
    @ObservationIgnored private var queuedBytes = 0
    private var ended = false
    private var asleep = false

    public static func open(on session: SSHSession, command: String?, columns: Int, rows: Int) async throws -> MoshPipe
    {
        guard let host = session.datagramHost, session.active else {
            throw BridgeFailure.remote(String(localized: "Mosh requires a direct SSH connection."))
        }
        // Bound detached server lifetime while leaving the multiplexer intact.
        // Bind the UDP listener to the address used by SSH on multihomed hosts.
        let script = """
            export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/.local/bin"
            export MOSH_SERVER_NETWORK_TMOUT=120
            exec mosh-server new -s -c 256 -l LANG=en_US.UTF-8\(command.map { " -- /bin/sh -c " + Shell.quote($0) } ?? "")
            """
        let info: MoshServerConnectInfo
        do {
            let data = try await session.run("exec /bin/sh -c " + Shell.quote(script), limit: 8192, seconds: 8)
            info = try MoshServerOutputParser.parse(String(decoding: data, as: UTF8.self))
        } catch {
            try Task.checkCancellation()
            guard session.active else { throw BridgeFailure.disconnected }
            throw BridgeFailure.remote(
                String(localized: "Check that mosh-server and a UTF-8 locale are available on the computer."))
        }
        try Task.checkCancellation()
        guard info.port >= 60000, info.port <= 61000, info.key.count == 22,
            Data(base64Encoded: info.key + "==")?.count == 16
        else { throw BridgeFailure.malformed }
        let from = try await Departure.to(host, port: info.port, datagrams: true)
        let client = MoshClientSession(
            endpoint: .init(host: from.host, port: from.port, keyBase64_22: info.key),
            config: .init(maxReceiveStates: 256, networkTimeoutMs: 45_000))
        do {
            try await client.start()
            try await client.enqueue(.resize(cols: Int32(clamping: columns), rows: Int32(clamping: rows)))
            let stream = await client.hostOpStream()
            try Task.checkCancellation()
            return MoshPipe(client, identity: session.account, stream: stream)
        } catch {
            await client.stop()
            try Task.checkCancellation()
            throw BridgeFailure.disconnected
        }
    }

    private init(_ client: MoshClientSession, identity: SSHSession.Account, stream: AsyncStream<MoshHostOp>) {
        self.identity = identity
        self.client = client
        let pair = AsyncThrowingStream<SSHOutput, Error>.makeStream(bufferingPolicy: .bufferingOldest(256))
        output = pair.stream
        incoming = pair.continuation
        let queue = AsyncStream<Event>.makeStream(bufferingPolicy: .bufferingOldest(128))
        events = queue.continuation
        reader = Task { [weak self] in
            for await value in stream {
                guard let self, !Task.isCancelled, !ended else { return }
                if case .hostBytes(let data) = value, !data.isEmpty {
                    timeout?.cancel()
                    timeout = nil
                    if case .dropped = incoming.yield(.bytes(data)) {
                        finish(BridgeFailure.overflow)
                        return
                    }
                }
            }
            let failure = await client.failure
            self?.finish(failure == nil ? nil : BridgeFailure.disconnected)
        }
        // A single writer preserves event order during resize and protects
        // against overlapping sends when Swift actors yield during network IO.
        writer = Task { [weak self] in
            do {
                for await event in queue.stream {
                    try Task.checkCancellation()
                    switch event {
                    case .suspend:
                        _ = try await client.prepareForApplicationBackground()
                    case .resume:
                        try await client.resumeFromApplicationBackground()
                        if self?.asleep == false && self?.ended == false { self?.active = true }
                    case .send(.keystrokes(let data)):
                        var left = data[...]
                        while !left.isEmpty {
                            try Task.checkCancellation()
                            let chunk = left.prefix(768)
                            try await client.enqueue(.keystrokes(Data(chunk)))
                            left = left.dropFirst(chunk.count)
                        }
                        self?.queuedBytes -= data.count
                    case .send(let op): try await client.enqueue(op)
                    }
                }
            } catch {
                if !Task.isCancelled { self?.finish(BridgeFailure.disconnected) }
            }
            await client.stop()
        }
        timeout = Task { [weak self] in
            try? await Task.sleep(for: .seconds(5))
            if !Task.isCancelled {
                self?.finish(
                    BridgeFailure.remote(String(localized: "No Mosh response. Check UDP access or choose SSH.")))
            }
        }
    }

    public func matches(_ session: SSHSession) -> Bool {
        !ended && session.datagramHost != nil && identity == session.account
    }

    public func writeInput(_ data: Data) throws {
        guard active, !ended else { throw BridgeFailure.disconnected }
        guard !data.isEmpty else { return }
        guard queuedBytes <= (1 << 20) - data.count, case .enqueued = events.yield(.send(.keystrokes(data))) else {
            throw BridgeFailure.overflow
        }
        queuedBytes += data.count
    }

    public func resize(columns: Int, rows: Int, width: Int, height: Int) {
        guard !ended, !asleep else { return }
        submit(.send(.resize(cols: Int32(clamping: columns), rows: Int32(clamping: rows))))
    }

    private func submit(_ event: Event) {
        guard case .enqueued = events.yield(event) else {
            finish(BridgeFailure.overflow)
            return
        }
    }

    public func setBackground(_ value: Bool) {
        guard !ended, asleep != value else { return }
        asleep = value
        if value {
            active = false
            submit(.suspend)
        } else {
            submit(.resume)
        }
    }

    public func close() { finish(nil) }
    isolated deinit { finish(nil) }

    private func finish(_ failure: Error?) {
        guard !ended else { return }
        ended = true
        active = false
        timeout?.cancel()
        reader?.cancel()
        events.finish()
        writer?.cancel()
        incoming.finish(throwing: failure)
    }
}
