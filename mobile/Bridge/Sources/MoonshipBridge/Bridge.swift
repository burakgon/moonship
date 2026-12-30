import Foundation

/// MOONBR01, shared with crates/moonship/src/bridge/{worker,mux}.rs.
/// SSH verifies the host key, Direct pins the QUIC certificate.
/// The additional pins identify an installation and
/// an incarnation of its Keeper, which scopes every Terminal number.
public struct KeeperUnavailable: LocalizedError, Sendable {
    public let mac: Bool
    public var errorDescription: String? { BridgeFailure.disconnected.localizedDescription }
}

public struct Greeting: Equatable, Sendable {
    public let device: Data
    public let keeper: Data

    public init(_ data: Data) throws {
        if data.count == 36, data.starts(with: "MOONKP01".utf8) {
            throw KeeperUnavailable(mac: data.dropFirst(8).first == 1)
        }
        guard data.count == 36, data.starts(with: "MOONBR01".utf8) else { throw BridgeFailure.incompatible }
        device = Data(data.dropFirst(8).prefix(16))
        keeper = Data(data.suffix(12))
    }

    /// How many of these bytes come before the greeting, or before what may
    /// still become it: an account's shell can say something first.
    static func before(_ bytes: Data) -> Int {
        let all = [UInt8](bytes)
        return all.indices.first { start in
            ["MOONBR01", "MOONKP01"].contains { zip(all[start...], $0.utf8).allSatisfy(==) }
        } ?? all.count
    }

    public func validate(device expected: Data?, keeper previous: Data?) throws {
        if let expected, expected != device { throw BridgeFailure.changedDevice }
        if let previous, previous != keeper { throw BridgeFailure.changedKeeper }
    }
}

struct Packet {
    let kind: UInt8
    let id: UInt32
    let body: Data

    static func make(_ kind: UInt8, _ id: UInt32, _ data: Data = Data()) -> Data {
        var result = Data(capacity: data.count + 9)
        result.append(kind)
        result.append(Data(little: id))
        result.append(Data(little: UInt32(data.count)))
        result.append(data)
        return result
    }

    static func request(_ encoded: Data, id: UInt32, open: Bool) -> Data {
        var data = open ? make(1, id) : Data()
        for i in stride(from: encoded.startIndex, to: encoded.endIndex, by: 32768) {
            data.append(make(2, id, encoded[i..<min(i + 32768, encoded.endIndex)]))
        }
        return data
    }
}

/// No dependency on SSH read boundaries. Never reserve a peer-declared size.
struct Framer {
    var bytes = Data()
    var hello: Greeting?
    /// What a shell said before it: more than this is none.
    private var words = 64 << 10

    mutating func feed(_ incoming: Data) throws -> [Packet] {
        bytes.append(incoming)
        if hello == nil {
            let before = Greeting.before(bytes)
            bytes.removeFirst(before)
            words -= before
            guard words >= 0 else { throw BridgeFailure.incompatible }
            guard bytes.count >= 36 else { return [] }
            hello = try Greeting(bytes.prefix(36))
            bytes.removeFirst(36)
        }
        var packets: [Packet] = []
        while bytes.count >= 9 {
            let size = Int(bytes.little(UInt32.self, at: 5))
            guard size <= 32768 else { throw BridgeFailure.malformed }
            guard bytes.count >= size + 9 else { break }
            let id = bytes.little(UInt32.self, at: 1)
            let body = Data(bytes.dropFirst(9).prefix(size))
            packets.append(Packet(kind: bytes[bytes.startIndex], id: id, body: body))
            bytes.removeFirst(size + 9)
        }
        return packets
    }
}

@MainActor
public final class Bridge {
    public static let command = DesktopTool.bridge.command
    public typealias Callback = @MainActor (Result<Reply, Error>) -> Void

    private final class Stream {
        let receive: Callback
        let single: Bool
        let blocksRecovery: Bool
        let blocksUpgrade: Bool
        /// It takes what a person says.
        let sounds: Bool
        enum Payload {
            case terminal, review, workspace, projects, document
            /// A chat's lines, as its program writes them: no frames.
            case chat
            var limit: Int {
                switch self {
                case .terminal: 64 << 20
                case .review, .workspace: 6 << 20
                case .projects: 8 << 20
                case .document: 9 << 20
                case .chat: 0
                }
            }
        }
        let payload: Payload
        var tail = Data()
        var delivered = 0
        var deadline: ContinuousClock.Instant?
        /// What this side may still send on a chat stream, and what waits for it.
        var window = 1 << 20
        var outgoing = Data()

        // A complete, idle screen has no deadline. While waiting for the
        // first frame or a resize, only bytes on this subscription count.
        // Unrelated traffic and pongs must not keep a partial grid alive.
        private(set) var viewer = false
        private var sidebar = false
        private var hasList = false
        private var remaining: UInt64?
        private(set) var screenProgress: ContinuousClock.Instant?

        func progress() {
            if screenProgress != nil { screenProgress = .now }
        }

        func observe(_ result: Reply) {
            if sidebar, case .sidebar = result { hasList = true }
            guard viewer else { return }
            switch result {
            case .attached(_, _, let size):
                remaining = size
                screenProgress = size == 0 ? nil : .now
            case .output(let bytes):
                guard let left = remaining, left > 0 else { return }
                let count = UInt64(bytes.count)
                remaining = left > count ? left - count : 0
                if remaining == 0 { screenProgress = nil }
            case .done, .exited:
                screenProgress = nil
            default: break
            }
        }

        func finishPacket() {
            // A screen can freeze on a later, incomplete update as well as
            // on the initial snapshot. Complete idle streams have no timer.
            if !tail.isEmpty && (viewer || sidebar) {
                screenProgress = .now
            } else if (viewer && remaining == 0) || hasList {
                screenProgress = nil
            }
        }

        init(_ single: Bool, request: Request? = nil, _ receive: @escaping Callback) {
            self.single = single
            sounds = request?.hearsNow == true
            if case .attach = request, !single {
                viewer = true
                screenProgress = .now
            } else if case .sidebar = request, !single {
                sidebar = true
                screenProgress = .now
            }
            switch request {
            case .review: payload = .review
            case .workspace: payload = .workspace
            case .projects: payload = .projects
            case .document: payload = .document
            case .chat: payload = .chat
            default: payload = .terminal
            }
            // Fresh subscriptions re-offer size and focus. A speculative
            // history page or program list must not strand a silent path.
            // Leave all other commands and reads alone on a healthy path.
            switch request {
            case .resize, .focused:
                blocksRecovery = false
                blocksUpgrade = false
            case .projects(let call) where call.readOnly:
                blocksRecovery = false
                blocksUpgrade = single
            case .document(let call) where call.update == nil:
                blocksRecovery = false
                blocksUpgrade = single
            case .scroll, .above, .programs, .agentOverview, .agentTurn, .history, .inbox, .chat, .usage, .versions:
                blocksRecovery = false
                blocksUpgrade = single
            case .profiles where request?.readsServers == true || request?.readsBrowser == true:
                blocksRecovery = false
                blocksUpgrade = single
            case .list where request?.asksForAlerts == true:
                blocksRecovery = false
                blocksUpgrade = single
            case .hear where request?.hearsNow == true:
                blocksRecovery = false
                blocksUpgrade = true
            default:
                blocksRecovery = single
                blocksUpgrade = single
            }
            self.receive = receive
            if single {
                // A worktree checkout may have to populate many files.
                let seconds =
                    switch payload {
                    // It runs the program and asks its makers for the newest:
                    // each may take its time.
                    case .terminal where request?.readsVersions == true: 45
                    case .terminal where request?.waitsForServers != nil: request?.waitsForServers ?? 0
                    case .terminal where request?.hearsFor != nil: request?.hearsFor ?? 0
                    // A test alert is answered once the service that carries it answered.
                    case .terminal where request?.asksForAlerts == true: 30
                    case .terminal: 20
                    // GitHub's own answers through the computer (0.31): as long as
                    // a window waits for a remote one (`projects/mod.rs`).
                    case .projects where request?.waitsForGitHub == true: 75
                    // Git's own steps, which may merge, rebase or switch a large
                    // tree and run hooks: as long as the Core lets them run, and a little more.
                    case .projects where request?.waitsForGit == true: 205
                    case .review, .projects: 35
                    case .workspace: 125
                    case .document: 42
                    case .chat: 20
                    }
                deadline = .now + .seconds(seconds)
            }
        }
    }

    /// After a confirmed break, an already verified standby can ask for
    /// the list and selected grid alongside a fresh ping. Keep early replies
    /// private until the ping succeeds and the owner installs its callbacks.
    /// The only eligible requests are the two read-only subscriptions below.
    private final class InitialReads {
        let terminal: TerminalID
        var list: UInt32?
        var screen: UInt32?
        var packets = [Packet]()
        var bytes = 0

        var check: UpgradeCheck?

        init(terminal: TerminalID, list: UInt32, screen: UInt32) {
            self.terminal = terminal
            self.list = list
            self.screen = screen
        }
        func claim(_ request: Request) -> UInt32? {
            switch request {
            case .sidebar:
                defer { list = nil }
                return list
            case .attach(let id) where id == terminal:
                defer { screen = nil }
                return screen
            default: return nil
            }
        }
        func hold(_ packet: Packet) throws {
            guard packet.id == list || packet.id == screen else { throw BridgeFailure.malformed }
            bytes += packet.body.count
            guard packets.count < 512, bytes <= 2 << 20 else { throw BridgeFailure.overflow }
            if let check { try check.accept(packet, list: packet.id == list, terminal: terminal) }
            packets.append(packet)
        }
    }

    /// During an optional SSH → Direct switch, the old viewer can still
    /// take input. Require the complete new screen before giving that up.
    /// Only inspect the two bounded, read-only subscriptions above.
    private final class UpgradeCheck {
        private var sidebar = Data()
        private var screen = Data()
        private var listed = false
        private var remaining: UInt64?
        var complete: Bool { listed && remaining == 0 && sidebar.isEmpty && screen.isEmpty }

        func accept(_ packet: Packet, list: Bool, terminal: TerminalID) throws {
            guard packet.kind == 2, !packet.body.isEmpty else { throw BridgeFailure.ended }
            if list {
                try Self.decode(packet.body, into: &sidebar) { reply in
                    switch reply {
                    case .sidebar(let state):
                        guard state.ordered.contains(terminal) else { throw BridgeFailure.ended }
                        listed = true
                    case .facts(let value):
                        if value.id == terminal && value.exitStatus != nil { throw BridgeFailure.ended }
                    default: throw BridgeFailure.malformed
                    }
                }
            } else {
                try Self.decode(packet.body, into: &screen) { reply in
                    switch reply {
                    case .attached(_, _, let size): remaining = size
                    case .numbered: break
                    case .output(let data):
                        guard let left = remaining else { throw BridgeFailure.malformed }
                        if left != 0 {
                            guard data.count <= left else { throw BridgeFailure.malformed }
                            remaining = left - UInt64(data.count)
                        }
                    default: throw BridgeFailure.ended
                    }
                }
            }
        }

        private static func decode(_ data: Data, into tail: inout Data, visit: (Reply) throws -> Void) throws {
            tail.append(data)
            while tail.count >= 4 {
                let size = Int(tail.little(UInt32.self, at: 0))
                guard (1...(2 << 20)).contains(size) else { throw BridgeFailure.overflow }
                guard tail.count >= size + 4 else { return }
                try visit(Reply.decode(tail.dropFirst(4).prefix(size)))
                tail.removeFirst(size + 4)
            }
        }
    }
    private var initialReads: InitialReads?

    nonisolated static func initialPackets(_ terminal: TerminalID) throws -> Data {
        try Packet.request(Request.sidebar.encode(), id: 1, open: true)
            + Packet.request(Request.attach(terminal).encode(), id: 2, open: true)
    }

    func prepareInitialReads(_ terminal: TerminalID, alreadySent: Bool = false, checking: Bool = false) throws {
        guard ready, next == 1, streams.isEmpty, initialReads == nil else { throw BridgeFailure.malformed }
        let list = try reserve()
        let screen = try reserve()
        let request = try Self.initialPackets(terminal)
        initialReads = InitialReads(terminal: terminal, list: list, screen: screen)
        if checking { initialReads?.check = UpgradeCheck() }
        if alreadySent { sentBytes &+= UInt64(request.count) } else { transmit(request) }
    }

    func deliverInitialReads() throws {
        guard let reads = initialReads else { return }
        initialReads = nil
        // Selection or visibility can change during the ping. Stop any
        // unclaimed stream; later packets on it follow normal close rules.
        if let list = reads.list { transmit(Packet.make(3, list)) }
        if let screen = reads.screen { transmit(Packet.make(3, screen)) }
        try dispatch(reads.packets)
    }

    private let send: (Data) -> Void
    private let stop: () -> Void
    private var framing = Framer()
    private var streams: [UInt32: Stream] = [:]
    private var next: UInt32 = 1
    private var pendingBytes = 0
    private var window: UInt32?
    private var supportsPresent: Bool?
    /// The computer said that it knows no request for what is above a program's screen: it is an
    /// older one, and not asked again.
    private var lacksAbove = false
    public var usesLegacySizing: Bool { supportsPresent == false }
    private var offers = [TerminalID: WindowSize]()
    private var windowPending: [TerminalID] = []
    public var onSizeFailure: ((TerminalID, Error) -> Void)?
    private var writer: UInt32?
    // Receipts are ordered across panes. Keep only the destination and
    // size and send time, never typed bytes. Wheel receipts have no key.
    private struct Write {
        let destination: TerminalID?
        let size: Int
        let sent: ContinuousClock.Instant
        let receipt: ((Bool) -> Void)?
    }
    private var writes: [Write] = []
    // Stream 1 can deliver output and the mux can answer heartbeats while
    // Core no longer acknowledges writes on another channel. New writes
    // do not prove progress. Only an ordered receipt restarts this clock.
    private var receiptProgress: ContinuousClock.Instant?
    public var onReceiptTimeout: ((_ hadKeys: Bool) -> Void)?

    private func checkWriter(at now: ContinuousClock.Instant) {
        guard let writer, let progress = receiptProgress, !writes.isEmpty,
            let lastPong, lastPong >= progress
        else { return }
        let lastKey = writes.last(where: { $0.destination != nil })
        let floor: Duration = lastKey == nil ? .milliseconds(2500) : .seconds(6)
        let limit = max(floor, min(.milliseconds(1500), roundTrip ?? .zero) * 8)
        guard now - progress >= limit else { return }
        if let lastKey, now - lastKey.sent < .seconds(2), now - progress < .seconds(12) { return }

        // Finish only this channel. A late receipt is ignored by stream ID.
        // Never replay an uncertain write, even if another pane is healthy.
        discard(writer)
        written(.failure(BridgeFailure.timeout))
        onReceiptTimeout?(lastKey != nil)
    }

    private var lastWrite: ContinuousClock.Instant?
    private var outstanding = 0
    private var serial: UInt32 = 0
    private var pingTime: ContinuousClock.Instant?
    private var lastProgress = ContinuousClock.now
    private var paused = false
    private var lastPong: ContinuousClock.Instant?
    private var roundTrip: Duration?
    /// Keep a hidden computer's sidebar up to date at lower radio cost.
    public var interactive = true {
        didSet { if !interactive { cancelQuietCheck() } }
    }
    public var onQuiet: (@MainActor () async -> Void)?
    public var hasStandby: (@MainActor () -> Bool)?
    private var accelerated: Bool { interactive && !paused && hasStandby?() == true }
    public var conserving = false
    private var lastActivity: ContinuousClock.Instant?

    private func active(at now: ContinuousClock.Instant) -> Bool {
        !conserving && lastActivity.map { now - $0 < .seconds(1) } == true
    }

    func heartbeatInterval(at now: ContinuousClock.Instant) -> Duration {
        guard accelerated else { return .seconds(1) }
        guard active(at: now) else { return .milliseconds(500) }
        // Only a verified alternate can benefit from a quicker check.
        // Back off for idle terminals, reduced power and slow networks.
        return min(.milliseconds(500), max(.milliseconds(160), roundTrip ?? .milliseconds(160)))
    }

    private var quietCheck: Task<Void, Never>?
    private var preparing = false
    private var lastAttempt: ContinuousClock.Instant?
    private var failure: Error?
    public private(set) var greeting: Greeting?
    let projectConnection = UUID()
    public private(set) var receivedBytes: UInt64 = 0
    public private(set) var sentBytes: UInt64 = 0
    public var onLatency: ((Double) -> Void)?
    public var onWriteFailure: ((Set<TerminalID>, Error) -> Void)?
    public var ready: Bool { greeting != nil && failure == nil }
    /// Idle time when a live route failed, before a replacement was ready.
    /// Keep the report numeric. It never includes an address or a payload.
    public var lastResponseGapMs: Int {
        let elapsed = lastProgress.duration(to: .now).components
        return Int(elapsed.seconds * 1000 + elapsed.attoseconds / 1_000_000_000_000_000)
    }

    public var unacknowledgedWrites: Int { writes.count }
    public var hasPendingKeys: Bool { writes.contains { $0.destination != nil } }

    public var allowsUpgrade: Bool { allowsUpgrade(at: .now) }
    func allowsUpgrade(at now: ContinuousClock.Instant) -> Bool {
        ready && interactive && !paused && !preparing && writes.isEmpty
            && !streams.values.contains(where: { $0.blocksUpgrade })
            && lastWrite.map { now - $0 >= .milliseconds(650) } != false
    }

    /// A fresh ping came back on this very connection.
    var answered: Bool { ready && lastPong != nil }
    var upgradeReady: Bool { answered && initialReads?.check?.complete == true }

    /// The returned bridge owns the consumed framing prefix. run() installs
    /// the real subscriptions and drains the retained packets exactly once.
    /// Without a terminal in sight there is no screen to wait for.
    public static func prepareUpgrade(_ pipe: DirectPipe, matching proof: Greeting, terminal: TerminalID?) async throws
        -> Bridge
    {
        guard pipe.preview == terminal else { throw BridgeFailure.malformed }
        let bridge = Bridge(pipe)
        let timer = Task {
            try await Task.sleep(for: .seconds(2))
            pipe.close()
        }
        defer { timer.cancel() }
        do {
            for try await event in pipe.output {
                try Task.checkCancellation()
                guard case .bytes(let bytes) = event else { throw BridgeFailure.malformed }
                try bridge.receive(bytes, device: proof.device, keeper: proof.keeper) { _ in
                    if let terminal {
                        try bridge.prepareInitialReads(terminal, alreadySent: true, checking: true)
                    }
                }
                if terminal == nil ? bridge.answered : bridge.upgradeReady { return bridge }
            }
            throw BridgeFailure.disconnected
        } catch {
            bridge.close()
            throw error
        }
    }

    init(send: @escaping (Data) -> Void, stop: @escaping () -> Void) {
        self.send = send
        self.stop = stop
    }

    public convenience init(_ pipe: any BridgePipe) {
        self.init(send: pipe.write, stop: pipe.close)
    }

    /// The owner starts subscriptions inside onReady. A verification failure
    /// aborts the transport before the first application request.
    public func run(
        _ pipe: any BridgePipe, device: Data?, keeper: Data?,
        onReady: @MainActor (Greeting) throws -> Void
    ) async throws {
        let heartbeat = Task { [weak self] in
            while !Task.isCancelled {
                let interval = self?.heartbeatInterval(at: .now) ?? .seconds(1)
                try await Task.sleep(for: interval)
                self?.tick()
            }
        }
        defer {
            heartbeat.cancel()
            close()
        }
        if let greeting {
            try Task.checkCancellation()
            try greeting.validate(device: device, keeper: keeper)
            try onReady(greeting)
            try deliverInitialReads()
        }
        var stderr = Data()
        func take(_ data: Data) throws {
            try receive(data, device: device, keeper: keeper) { hello in
                if let terminal = (pipe as? DirectPipe)?.preview {
                    try prepareInitialReads(terminal, alreadySent: true)
                }
                try onReady(hello)
                try deliverInitialReads()
            }
        }
        if !pipe.begun.isEmpty { try take(pipe.begun) }
        for try await event in pipe.output {
            try Task.checkCancellation()
            switch event {
            case .bytes(let data): try take(data)
            case .stderr(let bytes):
                if stderr.count < 4096 { stderr.append(bytes.prefix(4096)) }
            case .status(let status):
                if status != 0, greeting == nil {
                    throw pipe.refusal(String(decoding: stderr, as: UTF8.self), status: status)
                }
            }
        }
        throw failure ?? (greeting == nil ? BridgeFailure.incompatible : .disconnected)
    }

    func receive(
        _ data: Data, device: Data? = nil, keeper: Data? = nil,
        onReady: (Greeting) throws -> Void = { _ in }
    ) throws {
        if let failure { throw failure }
        // A late response to an earlier window resize might arrive after
        // our ping. Restart the quiet interval in the existing timer without
        // allocating a new task on every output frame.
        if preparing { cancelQuietCheck() }
        lastProgress = .now
        receivedBytes &+= UInt64(data.count)
        let packets = try framing.feed(data)
        if greeting == nil, let hello = framing.hello {
            try hello.validate(device: device, keeper: keeper)
            greeting = hello
            try onReady(hello)
            probe()
        }
        try dispatch(packets)
    }
    private func dispatch(_ packets: [Packet]) throws {
        for packet in packets {
            if let initialReads, packet.kind == 2 || packet.kind == 3 {
                try initialReads.hold(packet)
                continue
            }
            let id = packet.id
            let body = packet.body
            switch packet.kind {
            case 2 where !body.isEmpty:
                guard let stream = streams[id] else { continue }  // Crossed a close.
                pendingBytes += body.count
                guard pendingBytes <= 80 << 20 else { throw BridgeFailure.overflow }
                if stream.viewer { lastActivity = lastProgress }
                stream.progress()
                if stream.payload == .chat {
                    // The chat's own lines; its reader splits them.
                    pendingBytes -= body.count
                    stream.receive(.success(.chat(body)))
                    stream.delivered += body.count
                    if stream.delivered >= 128 << 10, streams[id] != nil {
                        transmit(Packet.make(4, id, Data(little: UInt32(stream.delivered))))
                        stream.delivered = 0
                    }
                    continue
                }
                stream.tail.append(body)
                while stream.tail.count >= 4 {
                    let size = Int(stream.tail.little(UInt32.self, at: 0))
                    // Check the advertised size before waiting for the body.
                    // One invalid project reply must not drop live terminals.
                    guard (1...stream.payload.limit).contains(size) else {
                        if stream.payload == .terminal { throw BridgeFailure.malformed }
                        discard(id)
                        stream.receive(.failure(size == 0 ? BridgeFailure.malformed : BridgeFailure.overflow))
                        break
                    }
                    guard stream.tail.count >= size + 4 else { break }
                    let frame = stream.tail.dropFirst(4).prefix(size)
                    let result: Reply
                    switch stream.payload {
                    case .terminal: result = try Reply.decode(frame)
                    case .review: result = .review(frame)
                    case .workspace: result = .workspace(frame)
                    case .projects: result = .projects(frame)
                    case .document: result = .document(frame)
                    case .chat: result = .chat(frame)
                    }
                    stream.tail.removeFirst(4 + size)
                    pendingBytes -= size + 4
                    stream.observe(result)
                    if stream.single { discard(id) }
                    if case .failed(let message) = result {
                        stream.receive(.failure(BridgeFailure.remote(message)))
                    } else {
                        stream.receive(.success(result))
                    }
                    if streams[id] == nil { break }
                }
                stream.finishPacket()
                stream.delivered += body.count
                if stream.delivered >= 128 << 10, streams[id] != nil {
                    transmit(Packet.make(4, id, Data(little: UInt32(stream.delivered))))
                    stream.delivered = 0
                }
            case 4 where body.count == 4:
                // Credit for what this side sent on a chat stream; the host
                // takes at most its window unread.
                guard let stream = streams[id] else { continue }
                guard stream.payload == .chat else { throw BridgeFailure.malformed }
                let credit = Int(body.little(UInt32.self, at: 0))
                guard credit <= 1 << 20 else { throw BridgeFailure.malformed }
                stream.window = min(1 << 20, stream.window + credit)
                flushChat(id)
            case 3 where body.isEmpty:
                if let stream = streams.removeValue(forKey: id) {
                    pendingBytes -= stream.tail.count
                    stream.receive(.failure(BridgeFailure.ended))
                }
            case 6 where body.isEmpty:
                if id == serial, let since = pingTime {
                    let now = ContinuousClock.now
                    let measured = since.duration(to: now)
                    roundTrip = measured
                    lastPong = now
                    let elapsed = measured.components
                    pingTime = nil
                    cancelQuietCheck()
                    onLatency?(Double(elapsed.seconds) * 1000 + Double(elapsed.attoseconds) / 1e15)
                }
            case 7 where body.isEmpty: transmit(Packet.make(8, id))
            case 9 where body.isEmpty && id == 0: throw BridgeFailure.ended
            default: throw BridgeFailure.malformed
            }
        }
    }

    private func transmit(_ data: Data) {
        guard failure == nil else { return }
        sentBytes &+= UInt64(data.count)
        send(data)
    }

    public func pauseHeartbeat() {
        cancelQuietCheck()
        paused = true
        pingTime = nil
    }

    public func probe(fresh: Bool = false) {
        let returning = paused
        if fresh {
            if paused {
                if !ready { lastProgress = .now }
                for stream in streams.values { stream.progress() }
                if !writes.isEmpty { receiptProgress = .now }
            }
            paused = false
        }
        guard !paused, ready, pingTime == nil || fresh else { return }
        pingTime = .now
        serial &+= 1
        transmit(Packet.make(5, serial))
        checkSilence(returning: returning)
    }

    /// Keep the normal timeout for slow hosts. A foreground owner can
    /// prepare a replacement on a previously responsive but now silent
    /// route. Any progress immediately cancels the speculative connection.
    static func quietDelay(
        roundTrip: Duration?, returning: Bool = false, standby: Bool = false, active: Bool = false
    ) -> Duration? {
        // A verified Direct greeting and screen can precede the first
        // pong. A second cut in that interval has no RTT to scale by.
        guard let roundTrip else { return standby ? .milliseconds(750) : nil }
        // On return, input is paused until the original link or its
        // authenticated replacement answers. Starting after four trips
        // leaves only two for the new handshake before the foreground
        // deadline can tear down healthy preview channels.
        if active && !returning && standby && roundTrip < .milliseconds(400) {
            return max(.milliseconds(145), roundTrip * 2 + min(roundTrip, .milliseconds(90)))
        }
        if returning && standby && roundTrip < .milliseconds(400) {
            return max(.milliseconds(180), roundTrip * 2)
        }
        if standby && roundTrip >= .milliseconds(240) && roundTrip < .milliseconds(400) {
            return max(.milliseconds(720), roundTrip * 3)
        }
        guard roundTrip < .milliseconds(240) else { return nil }
        // During foreground validation input is already paused. A quick
        // network should answer well before the normal path timeout.
        // A pre-authenticated standby can be checked with just one ping.
        // Normal links still use the longer delay before making a new login.
        return max(.milliseconds(returning || standby ? 180 : 500), roundTrip * (standby ? 4 : 8))
    }

    private func cancelQuietCheck() {
        quietCheck?.cancel()
        quietCheck = nil
        preparing = false
    }

    private func checkSilence(returning: Bool) {
        cancelQuietCheck()
        guard interactive, let onQuiet,
            let delay = Self.quietDelay(
                roundTrip: roundTrip, returning: returning, standby: accelerated, active: active(at: .now)),
            lastAttempt.map({ $0.duration(to: .now) >= .seconds(15) }) != false
        else { return }
        let probe = serial
        quietCheck = Task { [weak self] in
            var until = ContinuousClock.now + delay
            while !Task.isCancelled {
                do { try await Task.sleep(until: until, clock: .continuous) } catch { return }
                guard let self, !Task.isCancelled, ready, !paused, interactive, serial == probe,
                    pingTime != nil, !hasPendingKeys, !streams.values.contains(where: { $0.blocksRecovery })
                else { return }
                until = lastProgress + delay
                // A single late pong between keystrokes is not enough
                // reason to switch a working interactive transport.
                if !returning, let lastWrite { until = max(until, lastWrite + .seconds(1)) }
                if until > .now { continue }
                preparing = true
                lastAttempt = .now
                await onQuiet()
                if !Task.isCancelled { preparing = false }
                return
            }
        }
    }

    /// Avoid tearing down a slow but moving connection. Cap the lifetime
    /// even if unrelated bytes keep arriving without a matching pong.
    static func expired(
        waiting: Duration, silent: Duration, roundTrip: Duration?, interactive: Bool, awaitingInput: Bool = false,
        sinceLastKey: Duration? = nil
    ) -> Bool {
        if waiting >= .seconds(12) { return true }
        guard interactive else { return false }
        // An outstanding ping can be older than the whole line. Give the
        // last pending key two seconds for ordered receipts to catch up.
        // Neither continuous typing nor wheel events can reset the clock.
        if awaitingInput, let sinceLastKey, sinceLastKey < .seconds(2), waiting < .milliseconds(6500) {
            return false
        }
        // Give the ordered transport a chance to recover an in-flight
        // write after a route change. A hard close still ends it at once.
        let limit = max(.seconds(awaitingInput ? 5 : 2), min(.milliseconds(1500), roundTrip ?? .zero) * 8)
        return waiting >= limit && silent >= .seconds(2)
    }

    func tick(now: ContinuousClock.Instant = .now) {
        if paused || failure != nil { return }
        if greeting == nil {
            // No bytes during handshaking means the route may have gone away.
            // A malformed greeting is still rejected by the framer itself.
            if now - lastProgress >= .seconds(12) { close(BridgeFailure.timeout) }
            return
        }
        if let pingTime {
            if Self.expired(
                waiting: now - pingTime, silent: now - lastProgress, roundTrip: roundTrip, interactive: interactive,
                awaitingInput: hasPendingKeys,
                sinceLastKey: writes.last(where: { $0.destination != nil })?.sent.duration(to: now))
            {
                close(BridgeFailure.timeout)
                return
            }
        } else if interactive || lastPong.map({ now - $0 >= .seconds(5) }) != false {
            probe()
        }
        checkWriter(at: now)
        let stall = max(.seconds(2), min(.seconds(1), roundTrip ?? .zero) * 6)
        for (id, stream) in streams {
            let stalled = stream.screenProgress.map { now - $0 >= stall } == true
            guard stalled || stream.deadline.map({ now >= $0 }) == true,
                streams[id] === stream
            else { continue }
            discard(id)
            stream.receive(.failure(BridgeFailure.timeout))
        }
    }

    private func reserve() throws -> UInt32 {
        guard ready else { throw BridgeFailure.disconnected }
        guard streams.count < 192, next < UInt32.max else { throw BridgeFailure.overflow }
        defer { next += 1 }
        return next
    }

    /// The initial layout is required before a computer can go online.
    /// A truncated reply on this one channel must not stall a healthy mux
    /// or cause it to discard the user's other streams and pending keys.
    public func watchSidebar(onRetry: @escaping () -> Void, _ receive: @escaping Callback) throws {
        try readSidebar(since: .now, retries: 0, onRetry: onRetry, receive)
    }

    private func readSidebar(
        since: ContinuousClock.Instant, retries: Int, onRetry: @escaping () -> Void, _ receive: @escaping Callback
    ) throws {
        try subscribe(.sidebar) { [weak self] event in
            switch event {
            case .success(.sidebar), .success(.facts):
                receive(event)
            case .failure(let error) where error as? BridgeFailure == .ended || error as? BridgeFailure == .timeout:
                let now = ContinuousClock.now
                let attempts = now - since > .seconds(20) ? 0 : retries
                guard let self, ready, attempts < 2 else {
                    receive(event)
                    return
                }
                do {
                    try readSidebar(
                        since: attempts == 0 ? now : since, retries: attempts + 1, onRetry: onRetry, receive)
                    onRetry()
                } catch { receive(.failure(error)) }
            case .failure: receive(event)
            default: receive(.failure(BridgeFailure.malformed))
            }
        }
    }

    @discardableResult
    public func subscribe(_ request: Request, single: Bool = false, _ receive: @escaping Callback) throws -> UInt32 {
        if ready, !single, let reserved = initialReads?.claim(request) {
            streams[reserved] = Stream(false, request: request, receive)
            return reserved
        }
        let id = try reserve()
        let packet = try Packet.request(request.encode(), id: id, open: true)
        let stream = Stream(single, request: request, receive)
        if stream.blocksRecovery { cancelQuietCheck() }
        streams[id] = stream
        transmit(packet)
        return id
    }

    /// Opens the chat of `terminal`: from here on the stream carries the
    /// chat's lines both ways. A zero credit asks the host for credit back.
    public func openChat(_ terminal: TerminalID, _ receive: @escaping Callback) throws -> UInt32 {
        let id = try reserve()
        let packet = try Packet.request(Request.chat(terminal).encode(), id: id, open: true)
        streams[id] = Stream(false, request: .chat(terminal), receive)
        transmit(packet + Packet.make(4, id, Data(little: UInt32(0))))
        return id
    }

    /// Bytes for the chat on stream `id`, sent as the host's credit allows.
    public func sendChat(_ bytes: Data, on id: UInt32) {
        guard let stream = streams[id], stream.payload == .chat, !bytes.isEmpty else { return }
        stream.outgoing.append(bytes)
        flushChat(id)
    }

    private func flushChat(_ id: UInt32) {
        guard let stream = streams[id] else { return }
        while stream.window > 0, !stream.outgoing.isEmpty {
            let size = min(32768, stream.window, stream.outgoing.count)
            let chunk = stream.outgoing.prefix(size)
            stream.outgoing.removeFirst(size)
            stream.window -= size
            transmit(Packet.make(2, id, Data(chunk)))
        }
    }

    /// Whether somebody is heard over this stream.
    func sounds(on id: UInt32) -> Bool { streams[id]?.sounds == true }

    /// Another frame on a stream that is open.
    func more(_ frame: Data, on id: UInt32) {
        if streams[id] != nil { transmit(Packet.request(frame, id: id, open: false)) }
    }

    public func request(_ request: Request) async throws -> Reply {
        try Task.checkCancellation()
        let id = try reserve()
        let packet = try Packet.request(request.encode(), id: id, open: true)
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                let stream = Stream(true, request: request) { continuation.resume(with: $0) }
                if stream.blocksRecovery { cancelQuietCheck() }
                streams[id] = stream
                transmit(packet)
            }
        } onCancel: {
            Task { @MainActor [weak self] in
                guard let self, let stream = streams[id] else { return }
                discard(id)
                stream.receive(.failure(CancellationError()))
            }
        }
    }

    /// The rows of the screen that Claude Code in that Terminal would have if it were so many rows
    /// tall. Nil where the computer has no such, or knows no such request.
    public func above(_ id: TerminalID, rows: UInt16) async -> (columns: UInt16, rows: UInt16, bytes: Data)? {
        guard ready, !lacksAbove else { return nil }
        do {
            guard case .above(let columns, let rows, let bytes) = try await request(.above(id, rows)) else { return nil }
            return (columns, rows, bytes)
        } catch {
            let isUnknown = (error as? BridgeFailure) == .ended || (error as? BridgeFailure) == .remote("malformed request")
            if isUnknown { lacksAbove = true }
            return nil
        }
    }

    /// Window-aware hosts need a priority claim even when the grid
    /// already fits. A legacy Resize produces a new snapshot on *every*
    /// call. Reissue it only if the offer or the actual grid changed.
    public func claim(_ id: TerminalID, size: WindowSize, visibleColumns: UInt16, visibleRows: UInt16) throws {
        let needsResize = size.columns != visibleColumns || size.rows != visibleRows
        try present(id, size: size, claim: supportsPresent != false || needsResize)
    }

    /// A window has a single persistent stream. Its offers expire when
    /// the stream closes. Hosts before tag 42 close just this stream, so
    /// fall back to the original Resize without touching the input channel.
    public func present(_ id: TerminalID, size: WindowSize?, claim: Bool = false) throws {
        guard ready else { throw BridgeFailure.disconnected }
        if size == nil && offers[id] == nil { return }
        if !claim && offers[id] == size { return }
        if supportsPresent == false {
            offers[id] = size
            if let size { try legacySize(id, size) }
            return
        }
        guard windowPending.count < 128 else { throw BridgeFailure.overflow }
        let request = Request.present(id, size, claim: claim)
        if let window {
            let bytes = try request.encode()
            windowPending.append(id)
            offers[id] = size
            transmit(Packet.request(bytes, id: window, open: false))
        } else {
            let stream = try reserve()
            let bytes = try request.encode()
            window = stream
            windowPending.append(id)
            offers[id] = size
            streams[stream] = Stream(false) { [weak self] reply in self?.presented(reply) }
            transmit(Packet.request(bytes, id: stream, open: true))
        }
    }

    private func presented(_ result: Result<Reply, Error>) {
        guard ready else { return }
        let id = windowPending.isEmpty ? nil : windowPending.removeFirst()
        switch result {
        case .success: supportsPresent = true
        case .failure(let error):
            let refused = (error as? BridgeFailure) == .remote("malformed request")
            if (error as? BridgeFailure) == .ended || refused {
                if let window { discard(window) }
                window = nil
                windowPending.removeAll()
                supportsPresent = false
                for (terminal, size) in offers {
                    do { try legacySize(terminal, size) } catch { onSizeFailure?(terminal, error) }
                }
            } else if let id {
                onSizeFailure?(id, error)
            }
        }
    }

    private func legacySize(_ id: TerminalID, _ size: WindowSize) throws {
        try subscribe(size.resize(id), single: true) { [weak self] reply in
            guard let self, ready, case .failure(let error) = reply else { return }
            onSizeFailure?(id, error)
        }
    }

    /// All keystrokes travel on the same stream, in order, with bounded
    /// outstanding acknowledgements. Never enqueue a key for a future link.
    /// `receipt` is told once whether the computer has these bytes: false
    /// where the stream ended before it said so, and they may have arrived.
    public func write(
        to terminal: TerminalID, _ bytes: Data, wheel: Bool = false, receipt: ((Bool) -> Void)? = nil
    ) throws {
        guard ready else { throw BridgeFailure.disconnected }
        guard !bytes.isEmpty else {
            receipt?(true)
            return
        }
        // Receipts must stay ordered, but a fling must not consume any
        // of the 64 keyboard slots. Once 32 writes of either kind are in
        // flight, stop adding scroll events. This bounds the queue at 96.
        let budget = wheel ? (1 << 20) : (2 << 20)
        guard bytes.count <= budget - outstanding else { throw BridgeFailure.overflow }
        if wheel {
            guard writes.count < 32 else { throw BridgeFailure.overflow }
        } else if writes.count >= 64, writes.count(where: { $0.destination != nil }) >= 64 {
            throw BridgeFailure.overflow
        }
        let frame = try Request.write(terminal, bytes).encode()
        // A fling can continue after the route has died. Do not restart
        // the quiet timer for scroll events that will never be replayed.
        if !wheel { cancelQuietCheck() }
        let opening = writer == nil
        if opening {
            let id = try reserve()
            writer = id
            streams[id] = Stream(false) { [weak self] result in self?.written(result) }
        }
        guard let writer else { throw BridgeFailure.disconnected }
        let sent = ContinuousClock.now
        if !wheel { lastWrite = sent }
        lastActivity = sent
        if writes.isEmpty { receiptProgress = sent }
        writes.append(
            Write(destination: wheel ? nil : terminal, size: bytes.count, sent: sent, receipt: receipt))
        outstanding += bytes.count
        transmit(Packet.request(frame, id: writer, open: opening))
    }

    private func written(_ result: Result<Reply, Error>) {
        if case .success(.done) = result, !writes.isEmpty {
            let taken = writes.removeFirst()
            outstanding -= taken.size
            receiptProgress = writes.isEmpty ? nil : .now
            taken.receipt?(true)
            return
        }
        let reason: Error
        if case .failure(let error) = result {
            reason = error
        } else {
            reason = BridgeFailure.malformed
        }
        if let writer { discard(writer) }
        writer = nil
        let lost = writes
        let affected = Set(lost.compactMap(\.destination))
        writes.removeAll()
        receiptProgress = nil
        outstanding = 0
        for write in lost { write.receipt?(false) }
        if !affected.isEmpty { onWriteFailure?(affected, reason) }
    }

    public func discard(_ id: UInt32) {
        guard let stream = streams.removeValue(forKey: id) else { return }
        pendingBytes -= stream.tail.count
        transmit(Packet.make(3, id))
    }

    public func close(_ reason: Error = BridgeFailure.disconnected) {
        guard failure == nil else { return }
        failure = reason
        cancelQuietCheck()
        onQuiet = nil
        hasStandby = nil
        stop()
        initialReads = nil
        let subscriptions = streams
        streams.removeAll()
        pendingBytes = 0
        for (id, stream) in subscriptions where id != writer || !writes.isEmpty {
            stream.receive(.failure(reason))
        }
    }
}
