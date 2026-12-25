import Foundation
import MoonshipLink
import Synchronization

/// The live connection to a computer, for what has a stream of its own there:
/// the question about this phone, and the ways on to other computers.
public enum Passage: Sendable {
    case direct(host: String, ticket: LinkTicket)
    /// The very one that carries its Moonship: by the question asked on it the
    /// computer knows whose connection that is.
    case ssh(SSHSession)

    public var active: Bool {
        switch self {
        case .direct(_, let ticket): ticket.valid
        case .ssh(let session): session.active
        }
    }

    /// The computer in between begins a connection of its own before it
    /// answers: as long as that one may take, and a little more.
    fileprivate static let patience = Duration.seconds(12)

    /// Tells the computer who this phone is, with what is to change, and hears
    /// what the phone reaches through it.
    public func ask(_ question: NetworkQuestion) async throws -> NetworkAnswer {
        let sent = try LinkMessage.encode(question)
        switch self {
        case .direct(let host, let ticket):
            let stream = try await DirectStream.dial(host, ticket: ticket, channel: .network, timeout: .seconds(3))
            defer { stream.close() }
            return try await stream.limited(to: Self.patience) {
                try await stream.send(sent)
                let size = try LinkMessage.size(await stream.read(count: 4), maximum: NetworkAnswer.limit)
                return try NetworkAnswer(reading: await stream.read(count: size))
            }
        case .ssh(let session):
            let said = try await session.run(
                DesktopTool.network.command, limit: NetworkAnswer.limit + (64 << 10), seconds: 20, input: sent)
            return try NetworkAnswer(reading: LinkMessage.written(said))
        }
    }
}

/// A computer that is reached through another one, with all that can be opened
/// on it: the same as on one that is reached by itself.
public struct ThroughComputer: Sendable {
    public let passage: Passage
    /// As the computer in between calls it.
    public let name: String
    /// Which installation it has to be, whichever way leads to it.
    public let installation: Data
    /// The id of this phone, whose way it is.
    private let phone: String

    public init(_ name: String, installation: Data, over passage: Passage, phone: String) throws {
        guard ThroughRequest.isName(name), installation.count == 16, NetworkQuestion.Phone.isID(phone) else {
            throw BridgeFailure.malformed
        }
        self.passage = passage
        self.name = name
        self.installation = installation
        self.phone = phone
    }

    public var active: Bool { passage.active }

    /// Its Moonship, once it is known that the way to it stands. Whoever reads
    /// the pipe compares the installation that it begins with, as on every
    /// other way.
    public func terminal() async throws -> any BridgePipe {
        switch passage {
        case .direct: return DirectPipe(try await dial(.terminal), preview: nil)
        case .ssh(let session):
            return try await ThroughPipe.answering(
                session.open(.execute(command(.terminal))), within: Passage.patience)
        }
    }

    public func files() -> ThroughFiles { ThroughFiles(self) }

    /// Which programs on it serve a page.
    public func servers() async throws -> [DevelopmentServer] {
        let rows: [DevelopmentServer]
        switch passage {
        case .direct:
            let stream = try await dial(.servers)
            defer { stream.close() }
            rows = try await stream.limited(to: .seconds(6)) {
                try await stream.message([DevelopmentServer].self, maximum: 65_536)
            }
        case .ssh(let session):
            let said: Data
            do {
                said = try await session.run(command(.servers), limit: 128 << 10, seconds: 20)
            } catch BridgeFailure.remote(let words) {
                throw WayRefused(words)
            }
            rows = try JSONDecoder().decode([DevelopmentServer].self, from: LinkMessage.written(said))
        }
        guard rows.count <= 128, Set(rows.map(\.id)).count == rows.count, rows.allSatisfy(\.valid) else {
            throw BridgeFailure.malformed
        }
        return rows
    }

    func dial(_ purpose: ThroughRequest.Purpose) async throws -> DirectStream {
        guard case .direct(let host, let ticket) = passage else { throw BridgeFailure.disconnected }
        return try await DirectStream.dial(
            host, ticket: ticket, channel: .through, opening: LinkMessage.encode(ThroughRequest(name, purpose)),
            blocks: purpose == .terminal, timeout: .seconds(3), minimumReplyTime: Passage.patience)
    }

    func command(_ purpose: ThroughRequest.Purpose) throws -> String {
        DesktopTool.through(try ThroughRequest(name, purpose), phone: phone).command
    }
}

/// A command that hands a way on, on the SSH connection in between: that it
/// runs says nothing yet, its first bytes do.
struct ThroughPipe: BridgePipe {
    let pipe: any BridgePipe
    let begun: Data
    var output: AsyncThrowingStream<SSHOutput, Error> { pipe.output }
    /// The account's shell may have said something first.
    func refusal(_ words: String, status: Int) -> any Error { WayRefused(words) }
    func write(_ data: Data) { pipe.write(data) }
    func close() { pipe.close() }

    /// Waits for those. What is said in their place is why there is no way.
    static func answering(_ pipe: any BridgePipe, within limit: Duration) async throws -> Self {
        do {
            let begun = try await withThrowingTaskGroup(of: Data.self) { group in
                defer { group.cancelAll() }
                group.addTask {
                    var said = Data()
                    for try await event in pipe.output {
                        switch event {
                        case .bytes(let bytes): return bytes
                        case .stderr(let words): if said.count < 4096 { said.append(words.prefix(4096)) }
                        case .status: break
                        }
                    }
                    try Task.checkCancellation()
                    throw WayRefused(String(decoding: said, as: UTF8.self))
                }
                group.addTask {
                    try await Task.sleep(for: limit)
                    throw BridgeFailure.timeout
                }
                guard let begun = try await group.next() else { throw BridgeFailure.ended }
                return begun
            }
            return Self(pipe: pipe, begun: begun)
        } catch {
            pipe.close()
            throw error
        }
    }
}

/// The files of a computer that is reached through another one. Closing this
/// ends its own transfers and leaves the connection in between as it is.
public final class ThroughFiles: FileSession {
    public let account: SSHSession.Account
    private let way: ThroughComputer
    /// Each is its transfer's own, and is gone from here once that ends it.
    private struct Held: Sendable { weak var pipe: (any FilePipe)? }
    private let pipes = Mutex<[UUID: Held]?>([:])

    fileprivate init(_ way: ThroughComputer) {
        self.way = way
        account = SSHSession.Account(user: "", fingerprint: "Through:" + way.installation.base64EncodedString())
    }

    public var active: Bool { way.active && pipes.withLock { $0 != nil } }

    public func openFilePipe() async throws -> any FilePipe {
        try Task.checkCancellation()
        guard active else { throw BridgeFailure.disconnected }
        let id = UUID()
        let ended: @Sendable () -> Void = { [weak self] in self?.pipes.withLock { $0?[id] = nil } }
        let pipe: any FilePipe
        switch way.passage {
        case .direct: pipe = DirectFilePipe(try await way.dial(.files), ended: ended)
        case .ssh(let session):
            pipe = ThroughFilePipe(try await session.open(.execute(way.command(.files))), ended: ended)
        }
        let held = pipes.withLock { held -> Bool in
            guard held != nil, !Task.isCancelled else { return false }
            held?[id] = Held(pipe: pipe)
            return true
        }
        guard held else {
            pipe.close()
            throw BridgeFailure.disconnected
        }
        return pipe
    }

    public func close() {
        let open = pipes.withLock { held in
            defer { held = nil }
            return held
        }
        if let open { for held in open.values { held.pipe?.close() } }
    }
    deinit { close() }
}

/// SFTP that the computer in between hands on, on its SSH connection.
final class ThroughFilePipe: FilePipe {
    let pipe: SSHPipe
    private let ended: @Sendable () -> Void

    fileprivate init(_ pipe: SSHPipe, ended: @escaping @Sendable () -> Void) {
        self.pipe = pipe
        self.ended = ended
    }

    var output: AsyncThrowingStream<SSHOutput, Error> { pipe.output }
    func send(_ packet: Data) async throws { try await pipe.send(packet) }
    func close() {
        pipe.close()
        ended()
    }
    deinit { close() }
}
