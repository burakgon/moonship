import Foundation
import MoonshipLink
import NIOSSH
import Network
import Synchronization

/// How a computer is reached at this moment, for what its pages load.
public enum PageWay: Sendable {
    case itself(Passage)
    case through(ThroughComputer)
    /// From this phone itself, and to these places alone.
    case here(Set<FarPlace>)

    fileprivate var active: Bool {
        switch self {
        case .itself(let passage): passage.active
        case .through(let computer): computer.active
        case .here: true
        }
    }

    /// Through another computer each connection is a sign-in of its own there.
    fileprivate var opens: Int { if case .through = self { 4 } else { 8 } }
    fileprivate var holds: Int { if case .through = self { 24 } else { 48 } }
}

/// Why a page got nothing from a place.
public enum PageTrouble: Error, Equatable, Sendable {
    /// The computer is not connected now.
    case away
    /// Its Moonship, or that of the computer in between, is from before this.
    case older
    /// This phone may open no web pages there.
    case refused
    /// Its SSH server lets nobody go on to a place from there.
    case closed
    /// The name leads nowhere there.
    case unknown
    /// Nothing answers there.
    case silent
    /// What the computer in between said.
    case said(String)
}

/// A port of the computer itself: on the newer of its two own addresses alone
/// where a page was written so.
public struct OwnPort: Hashable, Sendable {
    public let port: UInt16
    public let ipv6: Bool
    public init(_ port: UInt16, ipv6: Bool = false) {
        self.port = port
        self.ipv6 = ipv6
    }
}

/// The way by which the pages of a computer's browser load: whatever they ask
/// for goes out from that computer, and nothing from this phone.
///
/// They come to it by a door on the phone's own loopback, which opens to who
/// knows its words and is told where to. A web view never asks a door for the
/// addresses of the phone itself: a port of the computer's own is one here
/// too, under the same number where that is free, so that a page's own
/// addresses are right as they stand.
///
/// Which way leads to the computer is asked for each connection. None is
/// begun again once a byte of the page has gone.
@MainActor
public final class PageRoad {
    /// Waits for the computer to be there, or throws `PageTrouble.away`.
    private let way: @MainActor () async throws -> PageWay
    /// Whether the Moonship of a computer that is there by itself connects
    /// pages to other places than its own ports.
    private let reaches: @MainActor () async -> Bool
    private let seed: UInt64
    private let user = Data(UUID().uuidString.utf8)
    private let word = Data((UUID().uuidString + UUID().uuidString).utf8)
    private var entry: Task<Gate, any Error>?
    private var gates = [OwnPort: Task<Gate, any Error>]()
    /// Those that stand.
    private var standing = [OwnPort: UInt16]()
    /// Where each was last, and the door under nil.
    private var last = [OwnPort?: UInt16]()
    /// The door stands at another port than before.
    public var moved: (() -> Void)?
    private var clients = [UUID: Client]()
    private var troubles = [String: PageTrouble]()
    private var opening = 0
    private let queue = DispatchQueue(label: "app.moonship.pages", qos: .userInitiated)

    /// `seed` tells one computer from another: a port that is not free here
    /// has another number, and the same one each time.
    public init(
        seed: UUID, way: @escaping @MainActor () async throws -> PageWay,
        reaches: @escaping @MainActor () async -> Bool = { true }
    ) {
        self.way = way
        self.reaches = reaches
        self.seed = withUnsafeBytes(of: seed.uuid) { $0.loadUnaligned(as: UInt64.self) }
    }

    isolated deinit { close() }

    /// What a web view's connections go by, and the port that it is at. It
    /// stands from here on, or stands again.
    public func door() async throws -> (port: UInt16, proxy: ProxyConfiguration) {
        let last = last[nil] ?? 0
        let made =
            entry
            ?? Task { [weak self] in
                try await Gate.stand(at: [last, 0], ipv6: false) { self?.take($0, own: nil) } ended: { self?.lost(nil) }
            }
        entry = made
        do {
            let port = try await made.value.port
            self.last[nil] = port
            var proxy = ProxyConfiguration(
                socksv5Proxy: .hostPort(host: .ipv4(.loopback), port: .init(rawValue: port) ?? .any))
            proxy.applyCredential(
                username: String(decoding: user, as: UTF8.self), password: String(decoding: word, as: UTF8.self))
            proxy.allowFailover = false
            return (port, proxy)
        } catch {
            if entry == made { entry = nil }
            throw error
        }
    }

    /// The port of this phone that leads to one of the computer itself. With
    /// `exactly` it is the same one, or none.
    public func port(_ own: OwnPort, exactly: Bool = false) async throws -> UInt16 {
        if let made = gates[own] {
            let port = try await made.value.port
            if exactly && port != own.port { throw NWError.posix(.EADDRINUSE) }
            return port
        }
        let spare = 49152 + UInt16((seed &+ UInt64(own.port) &* 0x9E37_79B9_7F4A_7C15) % 16000)
        let ports = exactly ? [own.port] : [last[own] ?? own.port, own.port, spare, 0]
        let made = Task { [weak self] in
            try await Gate.stand(at: ports, ipv6: own.ipv6) { self?.take($0, own: own) } ended: { self?.lost(own) }
        }
        gates[own] = made
        do {
            let port = try await made.value.port
            if gates[own] == made { (standing[own], last[own]) = (port, port) }
            return port
        } catch {
            if gates[own] == made { gates[own] = nil }
            throw error
        }
    }

    /// The system took a port away, as it does while the app sleeps: a page
    /// that is open goes on asking there.
    private func lost(_ own: OwnPort?) {
        if let own { (gates[own], standing[own]) = (nil, nil) } else { entry = nil }
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(200))
            if let own {
                _ = try? await self?.port(own)
            } else if let was = self?.last[nil], let now = try? await self?.door().port, now != was {
                self?.moved?()
            }
        }
    }

    /// Whether a port of the computer has one here.
    public var stands: Bool { !standing.isEmpty }

    /// Which port of the computer a port of this phone leads to.
    public func own(_ port: UInt16) -> OwnPort? { standing.first { $0.value == port }?.key }

    /// Why the last connection to a place did not come to be.
    public func trouble(_ host: String, _ port: UInt16) -> PageTrouble? { troubles[Self.key(host, port)] }

    /// Ends all of it. What is asked for next opens it anew.
    public func close() {
        for made in [entry].compactMap(\.self) + gates.values {
            made.cancel()
            Task { if let gate = try? await made.value { gate.close() } }
        }
        entry = nil
        gates.removeAll()
        standing.removeAll()
        last.removeAll()
        for client in clients.values { client.close() }
        clients.removeAll()
        troubles.removeAll()
    }

    // MARK: One connection of a page

    /// Whether a name is the phone's own, for a web view.
    private static func isHere(_ host: String) -> Bool {
        ["localhost", "127.0.0.1", "::1"].contains(host.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ".")))
    }

    private static func key(_ host: String, _ port: UInt16) -> String {
        host.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "[].")) + " \(port)"
    }

    private func take(_ wire: NWConnection, own: OwnPort?) {
        let client = Client(wire)
        clients[client.id] = client
        wire.start(queue: queue)
        client.job.withLock {
            $0 = Task { [weak self] in
                await self?.serve(client, own)
                client.close()
                self?.clients[client.id] = nil
            }
        }
    }

    /// `gate` is the computer's port that it came to a port of the phone for;
    /// by the door it says where to.
    private func serve(_ client: Client, _ gate: OwnPort?) async {
        let asked = gate == nil ? try? await Self.asked(of: client.wire, user: user, word: word) : nil
        // An iPhone asks the door for localhost too, and not for 127.0.0.1:
        // either way it says the port that it has here.
        let own = gate ?? asked.flatMap { Self.isHere($0.host) ? self.own($0.port) : nil }
        guard let place = own.flatMap({ try? FarPlace($0.ipv6 ? "::1" : "localhost", $0.port) }) ?? asked else { return }
        let key = Self.key(own == nil ? place.host : "localhost", place.port)
        let link: PageLink
        do {
            link = try await open(place)
        } catch {
            if !Task.isCancelled { troubles[key] = Self.trouble(error) }
            if gate == nil { try? await Self.answer(client.wire, stands: false) }
            return
        }
        defer { link.close() }
        troubles[key] = nil
        do {
            if gate == nil { try await Self.answer(client.wire, stands: true) }
            try await link.carry(client)
        } catch let refused as WayRefused {
            troubles[key] = Self.said(refused)
        } catch {
            // Its end is the end of this one connection of the page.
        }
    }

    /// Opens the way to a place, by whatever leads to the computer now.
    private func open(_ place: FarPlace) async throws -> PageLink {
        var again = true
        while true {
            let way = try await way()
            try await room(way)
            opening += 1
            do {
                defer { opening -= 1 }
                if case .itself(.direct(let host, let ticket)) = way, !(await reaches()) {
                    return try await Self.listed(place, on: host, ticket)
                }
                return try await Self.open(way, place)
            } catch {
                // Nothing of the page has gone yet: where it was the way that
                // broke, another may be there now.
                guard again, !Task.isCancelled, !way.active else { throw error }
                again = false
            }
        }
    }

    /// Waits for its turn. A web view keeps connections it does not use: the
    /// one that has been quiet longest makes room.
    private func room(_ way: PageWay) async throws {
        while true {
            try Task.checkCancellation()
            if clients.count > way.holds, let idle = clients.values.max(by: { $0.quiet < $1.quiet }),
                idle.quiet >= .seconds(2)
            {
                idle.close()
                clients[idle.id] = nil
            }
            if opening < way.opens && clients.values.count(where: \.carries) < way.holds { return }
            try await Task.sleep(for: .milliseconds(50))
        }
    }

    private nonisolated static func trouble(_ error: any Error) -> PageTrouble {
        switch error {
        case let trouble as PageTrouble: trouble
        case let failure as ReachFailure:
            switch failure.answer {
            case .unknown: .unknown
            case .silent, .stands: .silent
            case .refused: .refused
            }
        case let refused as WayRefused: said(refused)
        case let error as NIOSSHError where error.type == .channelSetupRejected:
            // How a server says it is its own: 1 is that it hands nothing on,
            // and the words of the system tell a name that nobody knows.
            if error.description.contains("Reason: 1 ") {
                .closed
            } else if ["known", "No address", "resol"].contains(where: error.description.contains) {
                .unknown
            } else {
                .silent
            }
        case BridgeFailure.timeout: .silent
        default: .away
        }
    }

    /// The computer in between says what it could not do in a sentence. One
    /// that is older than the question tells how the command goes instead.
    private nonisolated static func said(_ refused: WayRefused) -> PageTrouble {
        refused.why.hasPrefix("Update Moonship on ") || refused.why.contains("is how a phone reaches")
            ? .older : .said(refused.why)
    }

    private nonisolated static func open(_ way: PageWay, _ place: FarPlace) async throws -> PageLink {
        switch way {
        case .here(let places):
            guard places.contains(place) else { throw PageTrouble.refused }
            return .here(try await NWConnection.open(place, within: .seconds(15)))
        case .itself(.ssh(let session)):
            guard place.isOwn || place.host == "::1" else { return .pipe(try await session.open(.reach(place))) }
            let port = Int(place.port)
            guard place.isOwn else { return .pipe(try await session.open(.forward(port: port, ipv6: true))) }
            do {
                return .pipe(try await session.open(.forward(port: port)))
            } catch let error as NIOSSHError where error.type == .channelSetupRejected && trouble(error) == .silent {
                // A server may listen on the newer address alone.
                do { return .pipe(try await session.open(.forward(port: port, ipv6: true))) } catch { throw error }
            }
        case .itself(.direct(let host, let ticket)):
            return .stream(
                try await DirectStream.dial(
                    host, ticket: ticket, channel: .reach, opening: LinkMessage.encode(place),
                    timeout: .seconds(3), minimumReplyTime: .seconds(15)))
        case .through(let computer):
            // Its own ports went this way before other places did.
            let purpose: ThroughRequest.Purpose = place.isOwn ? .web(place.port) : .reach(place)
            switch computer.passage {
            case .direct: return .stream(try await computer.dial(purpose))
            case .ssh(let session): return .pipe(try await session.open(.execute(computer.command(purpose))))
            }
        }
    }

    /// On a Mac whose Moonship is older, one of the servers that it lists.
    private nonisolated static func listed(
        _ place: FarPlace, on host: String, _ ticket: LinkTicket
    ) async throws -> PageLink {
        guard place.isOwn || place.host == "::1" else { throw PageTrouble.older }
        let asked = try await DirectStream.dial(host, ticket: ticket, channel: .servers, timeout: .seconds(3))
        defer { asked.close() }
        let servers = try await asked.limited(to: .seconds(6)) {
            try await asked.message([DevelopmentServer].self, maximum: 65536)
        }
        guard let server = servers.first(where: { $0.port == place.port }) else { throw PageTrouble.silent }
        return .preview(try await DirectPreview(address: host, ticket: ticket, server: server).stream())
    }

    // MARK: The door

    /// Hears who comes and where to (RFC 1928 and 1929): a name is handed on
    /// as a name.
    private nonisolated static func asked(of wire: NWConnection, user: Data, word: Data) async throws -> FarPlace {
        let hello = [UInt8](try await wire.read(2))
        guard hello[0] == 5, hello[1] > 0, [UInt8](try await wire.read(Int(hello[1]))).contains(2) else {
            try await wire.write(Data([5, 0xFF]))
            throw BridgeFailure.malformed
        }
        try await wire.write(Data([5, 2]))
        guard try await wire.read(1) == Data([1]) else { throw BridgeFailure.malformed }
        let said = try await wire.read(Int([UInt8](try await wire.read(1))[0]))
        let told = try await wire.read(Int([UInt8](try await wire.read(1))[0]))
        guard same(said, user) && same(told, word) else {
            try await wire.write(Data([1, 1]))
            throw BridgeFailure.authentication
        }
        try await wire.write(Data([1, 0]))
        let asks = [UInt8](try await wire.read(4))
        guard asks[0] == 5, asks[1] == 1 else { throw BridgeFailure.malformed }
        let host: String
        switch asks[3] {
        case 1: host = [UInt8](try await wire.read(4)).map(String.init).joined(separator: ".")
        case 3: host = String(decoding: try await wire.read(Int([UInt8](try await wire.read(1))[0])), as: UTF8.self)
        case 4: host = IPv6Address(try await wire.read(16)).map { "\($0)" } ?? ""
        default: throw BridgeFailure.malformed
        }
        let port = [UInt8](try await wire.read(2))
        return try FarPlace(host, UInt16(port[0]) << 8 | UInt16(port[1]))
    }

    /// Compared whole, so that no answer comes sooner for a better guess.
    private nonisolated static func same(_ one: Data, _ other: Data) -> Bool {
        one.count == other.count && zip(one, other).reduce(0) { $0 | ($1.0 ^ $1.1) } == 0
    }

    private nonisolated static func answer(_ wire: NWConnection, stands: Bool) async throws {
        try await wire.write(Data([5, stands ? 0 : 1, 0, 1, 0, 0, 0, 0, 0, 0]))
    }
}

/// One connection that a page has.
private final class Client: Sendable {
    let id = UUID()
    let wire: NWConnection
    let job = Mutex<Task<Void, Never>?>(nil)
    /// When something last went over it, once its way stands.
    private let moved = Mutex<ContinuousClock.Instant?>(nil)

    init(_ wire: NWConnection) { self.wire = wire }

    var carries: Bool { moved.withLock { $0 != nil } }
    var quiet: Duration { moved.withLock { $0?.duration(to: .now) } ?? .zero }
    func move() { moved.withLock { $0 = .now } }
    func close() {
        wire.cancel()
        job.withLock { $0 }?.cancel()
    }
}

/// A connection that the computer has to a place.
private enum PageLink: Sendable {
    case pipe(SSHPipe)
    case stream(DirectStream)
    /// The same with the length before each piece, as an older Mac has it.
    case preview(DirectStream)
    /// This phone's own.
    case here(NWConnection)

    func close() {
        switch self {
        case .here(let wire): wire.cancel()
        case .pipe(let pipe): pipe.close()
        case .stream(let stream), .preview(let stream): stream.close()
        }
    }

    /// Hands every byte on, both ways, until the place has said its last.
    func carry(_ client: Client) async throws {
        client.move()
        if case .preview(let stream) = self { return try await stream.forwardPreview(client.wire) }
        try await withTaskCancellationHandler {
            try await withThrowingTaskGroup(of: Bool.self) { group in
                defer {
                    group.cancelAll()
                    close()
                    client.wire.cancel()
                }
                group.addTask {
                    while true {
                        let (bytes, last) = try await client.wire.some()
                        if let bytes, !bytes.isEmpty {
                            client.move()
                            try await send(bytes)
                        }
                        if last { return false }
                    }
                }
                group.addTask {
                    try await hear { bytes in
                        client.move()
                        try await client.wire.write(bytes)
                    }
                    try await client.wire.end()
                    return true
                }
                // A page that has asked for all it wants may still wait for
                // the answer, though not for ever.
                guard try await group.next() == false else { return }
                group.addTask {
                    while client.quiet < .seconds(60) { try await Task.sleep(for: .seconds(1)) }
                    return true
                }
                _ = try await group.next()
            }
        } onCancel: {
            close()
            client.wire.cancel()
        }
    }

    private func send(_ bytes: Data) async throws {
        switch self {
        case .here(let wire): try await wire.write(bytes)
        case .pipe(let pipe): try await pipe.send(bytes)
        case .stream(let stream), .preview(let stream): try await stream.send(bytes)
        }
    }

    /// Everything the place says. A command that carries it says beside why
    /// it cannot.
    private func hear(_ each: (Data) async throws -> Void) async throws {
        switch self {
        case .pipe(let pipe):
            var beside = Data()
            var heard = false
            for try await event in pipe.output {
                switch event {
                case .bytes(let bytes):
                    heard = true
                    try await each(bytes)
                case .stderr(let words): if beside.count < 4096 { beside.append(words.prefix(4096)) }
                case .status(let status):
                    if status != 0 && !heard { throw WayRefused(String(decoding: beside, as: UTF8.self)) }
                }
            }
        case .stream(let stream), .preview(let stream):
            while let bytes = try? await stream.receive(maximum: 65536) { try await each(bytes) }
        case .here(let wire):
            while let (bytes, last) = try? await wire.some() {
                if let bytes, !bytes.isEmpty { try await each(bytes) }
                if last { break }
            }
        }
    }
}

/// A port of this phone's loopback.
@MainActor
private final class Gate {
    private(set) var port: UInt16 = 0
    private let listener: NWListener
    private var ready: CheckedContinuation<Void, any Error>?
    private var ended: (@MainActor () -> Void)?
    /// The ports of every road: the system would let two have the same one.
    private static var held = Set<UInt16>()

    /// The first of these ports that is free; 0 is any.
    static func stand(
        at ports: [UInt16], ipv6: Bool, takes: @escaping @MainActor (NWConnection) -> Void,
        ended: @escaping @MainActor () -> Void
    ) async throws -> Gate {
        var failed: any Error = NWError.posix(.EADDRINUSE)
        // What is below is not for an app.
        for port in ports where port == 0 || port >= 1024 && !held.contains(port) {
            do {
                let gate = try Gate(at: port, ipv6: ipv6, takes: takes)
                try await gate.begin()
                gate.ended = ended
                return gate
            } catch { failed = error }
        }
        throw failed
    }

    private init(at port: UInt16, ipv6: Bool, takes: @escaping @MainActor (NWConnection) -> Void) throws {
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        let parameters = NWParameters(tls: nil, tcp: tcp)
        parameters.allowLocalEndpointReuse = true
        parameters.requiredLocalEndpoint = .hostPort(
            host: ipv6 ? .ipv6(.loopback) : .ipv4(.loopback), port: .init(rawValue: port) ?? .any)
        listener = try NWListener(using: parameters)
        listener.newConnectionHandler = { wire in Task { @MainActor in takes(wire) } }
    }

    private func begin() async throws {
        listener.stateUpdateHandler = { [weak self] state in
            Task { @MainActor in self?.hears(state) }
        }
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { waits in
                ready = waits
                listener.start(queue: .global(qos: .userInitiated))
            }
        } onCancel: {
            Task { @MainActor in self.close() }
        }
    }

    private func hears(_ state: NWListener.State) {
        switch state {
        case .ready:
            guard let waits = ready, let given = listener.port?.rawValue else { return }
            port = given
            Self.held.insert(given)
            ready = nil
            waits.resume()
        // The system takes the port away while the app sleeps.
        case .failed(let error), .waiting(let error): over(error)
        case .cancelled: over(CancellationError())
        default: break
        }
    }

    private func over(_ error: any Error) {
        listener.cancel()
        if port != 0 { Self.held.remove(port) }
        port = 0
        ready?.resume(throwing: error)
        ready = nil
        ended?()
        ended = nil
    }

    func close() {
        ended = nil
        over(CancellationError())
    }
}

extension NWConnection {
    /// One that stands, or why there is none.
    fileprivate static func open(_ place: FarPlace, within time: Duration) async throws -> NWConnection {
        let wire = NWConnection(host: .init(place.host), port: .init(rawValue: place.port) ?? .any, using: .tcp)
        let (states, tells) = AsyncStream.makeStream(of: NWConnection.State.self)
        wire.stateUpdateHandler = { tells.yield($0) }
        let late = Task {
            try await Task.sleep(for: time)
            tells.yield(.failed(.posix(.ETIMEDOUT)))
        }
        defer { late.cancel() }
        wire.start(queue: .global(qos: .userInitiated))
        for await state in states {
            switch state {
            case .ready:
                wire.stateUpdateHandler = nil
                return wire
            // Without a network it would wait for one.
            case .failed(let error), .waiting(let error):
                wire.cancel()
                throw error
            default: break
            }
        }
        wire.cancel()
        throw CancellationError()
    }

    /// So many bytes, and no more.
    fileprivate func read(_ count: Int) async throws -> Data {
        guard count > 0 else { return Data() }
        return try await withCheckedThrowingContinuation { told in
            receive(minimumIncompleteLength: count, maximumLength: count) { bytes, _, _, error in
                if let bytes, bytes.count == count {
                    told.resume(returning: bytes)
                } else {
                    told.resume(throwing: error ?? NWError.posix(.ECONNRESET))
                }
            }
        }
    }

    /// What has come, and whether that was the last.
    fileprivate func some() async throws -> (Data?, Bool) {
        try await withCheckedThrowingContinuation { told in
            receive(minimumIncompleteLength: 1, maximumLength: 32768) { bytes, _, last, error in
                if let error { told.resume(throwing: error) } else { told.resume(returning: (bytes, last)) }
            }
        }
    }

    fileprivate func write(_ bytes: Data) async throws { try await say(bytes, last: false) }
    fileprivate func end() async throws { try await say(nil, last: true) }

    private func say(_ bytes: Data?, last: Bool) async throws {
        try await withCheckedThrowingContinuation { (told: CheckedContinuation<Void, any Error>) in
            send(
                content: bytes, contentContext: last ? .finalMessage : .defaultMessage, isComplete: true,
                completion: .contentProcessed { error in
                    if let error { told.resume(throwing: error) } else { told.resume() }
                })
        }
    }
}
