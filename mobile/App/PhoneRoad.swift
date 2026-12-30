import Foundation
import MoonshipLink
import Synchronization

/// What carries this phone's links (ADR-0087): one endpoint for the whole app.
/// It finds a computer by its key, wherever that is, and goes on where the
/// phone comes from one network into another. The library `link/phone` does it.
final class PhoneRoad: Road {
    static let shared = PhoneRoad()

    private struct State {
        var secret: Data?
        var ends: Ends?
        /// The app was away since that was opened: the system may have taken
        /// what it had.
        var wasAway = false
        /// The doors into the person's Tailscale network that were opened a
        /// moment ago, by the computer they lead to.
        var doors = [String: ContinuousClock.Instant]()
        /// The phone's network changed then: what was heard before says
        /// nothing of whether it still leads there.
        var moved: ContinuousClock.Instant?
    }
    private let state = Mutex(State())
    /// What opens and closes it waits a moment.
    private static let steps = DispatchQueue(label: "com.bgnresearch.moonship.road", qos: .userInitiated)

    /// A new key, and what the computers know one by.
    static func key() -> Data {
        var secret = Data(count: 32)
        secret.withUnsafeMutableBytes { bytes in
            if let first = bytes.bindMemory(to: UInt8.self).baseAddress { moonship_link_key(first) }
        }
        return secret
    }

    static func id(of secret: Data) -> String? {
        guard secret.count == 32 else { return nil }
        var id = [UInt8](repeating: 0, count: 64)
        secret.withUnsafeBytes { bytes in
            if let first = bytes.bindMemory(to: UInt8.self).baseAddress { moonship_link_id(first, &id) }
        }
        return String(decoding: id, as: UTF8.self)
    }

    /// As the app starts, before it connects to a computer. Nothing is opened
    /// until there is one to be found.
    func begin(_ secret: Data) {
        state.withLock { $0.secret = secret }
        Roads.go(by: self)
    }

    /// The phone is on another network, or the app is in front again.
    func changed(wasAway: Bool) {
        let ends = state.withLock { state in
            state.wasAway = state.wasAway || wasAway
            (state.moved, state.doors) = (.now, [:])
            return state.ends
        }
        ends?.changed(wasAway: wasAway)
    }

    /// Which computers are connected, and by which address or relay.
    func ways() -> [String: String] {
        let ends = state.withLock { $0.ends }
        return Dictionary((ends?.connected() ?? []).map { ($0.id, $0.by) }, uniquingKeysWith: { first, _ in first })
    }

    func open(
        _ way: RoadWay, channel: LinkChannel, opening: Data, packed: Bool?, within: Duration, answers: Duration
    ) async throws -> any RoadStream {
        var way = way
        #if DEBUG && targetEnvironment(simulator)
            // The computer of tailnet-fixture.sh is reached in its network alone.
            if ProcessInfo.processInfo.environment["MS_TEST_TAILNET"] != nil { way.at = [] }
        #endif
        let ends = try await opened()
        try Task.checkCancellation()
        let door = goesByDoor(to: way, on: ends)
        defer { door?.cancel() }
        let asked = Asked(
            way: way, channel: channel.rawValue, pack: packed, within: within.milliseconds,
            answers: answers.milliseconds)
        do {
            return try await ends.dial(JSONEncoder().encode(asked), opening)
        } catch LinkFailure.timeout {
            // Where the app was away the next one is asked for with what the
            // system gives now.
            state.withLock { state in
                guard state.wasAway, state.ends === ends else { return }
                state.ends = nil
            }
            throw LinkFailure.timeout
        }
    }

    private struct Asked: Encodable {
        let way: RoadWay
        let channel: UInt8
        let pack: Bool?
        let within, answers: Int64
    }

    private func opened() async throws -> Ends {
        if let ends = state.withLock({ $0.ends }) { return ends }
        return try await withCheckedThrowingContinuation { done in
            Self.steps.async { [self] in
                // Whoever asked before may have opened it since.
                let (ends, secret) = state.withLock { ($0.ends, $0.secret) }
                if let ends { return done.resume(returning: ends) }
                guard let secret, let made = Ends(secret) else {
                    return done.resume(throwing: LinkFailure.unavailable)
                }
                state.withLock { state in
                    (state.ends, state.wasAway) = (made, false)
                    state.doors = [:]
                }
                done.resume(returning: made)
            }
        }
    }

    /// Where the app itself is in the person's Tailscale network, the computer
    /// is looked for there, too: by a door, of which the search that is under
    /// way hears as soon as it is open.
    private func goesByDoor(to way: RoadWay, on ends: Ends) -> Task<Void, Never>? {
        let places = (way.at + way.names).compactMap(Self.place)
        let settled = state.withLock { $0.moved.map { $0.duration(to: .now) > .seconds(10) } ?? true }
        guard let place = places.first(where: { PhoneTailnet.leads(to: $0.host) }),
            !settled || !ends.connected().contains(where: { $0.id == way.id && $0.heard })
        else { return nil }
        let opens = state.withLock { state in
            // One that nobody goes through closes after a while.
            guard state.doors[way.id].map({ $0.duration(to: .now) > .seconds(60) }) ?? true else { return false }
            state.doors[way.id] = .now
            return true
        }
        guard opens else { return nil }
        return Task {
            guard let door = await PhoneTailnet.door(to: place.host, port: place.port),
                let found = RoadWay(id: way.id, at: ["127.0.0.1:\(door)"])
            else {
                state.withLock { $0.doors[way.id] = nil }
                return
            }
            ends.learn(found)
        }
    }

    private static func place(_ text: String) -> (host: String, port: UInt16)? {
        guard let colon = text.lastIndex(of: ":"), let port = UInt16(text[text.index(after: colon)...]) else {
            return nil
        }
        return (text[..<colon].trimmingCharacters(in: CharacterSet(charactersIn: "[]")), port)
    }

    /// The library's endpoint. It is closed once no stream uses it any more.
    private final class Ends: @unchecked Sendable {
        private let link: OpaquePointer

        init?(_ secret: Data) {
            let made = secret.withUnsafeBytes { bytes in
                bytes.bindMemory(to: UInt8.self).baseAddress.flatMap { moonship_link_open($0) }
            }
            guard let made else { return nil }
            link = made
        }

        deinit {
            nonisolated(unsafe) let link = link
            PhoneRoad.steps.async { moonship_link_close(link) }
        }

        func changed(wasAway: Bool) { moonship_link_changed(link, wasAway) }

        func learn(_ way: RoadWay) {
            guard let said = try? JSONEncoder().encode(way) else { return }
            said.withUnsafeBytes { moonship_link_learn(link, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
        }

        struct Connected: Decodable {
            let id, by: String
            let heard: Bool
        }

        func connected() -> [Connected] {
            var told = [UInt8](repeating: 0, count: 4096)
            let count = moonship_link_connected(link, &told, told.count)
            guard count <= told.count else { return [] }
            return (try? JSONDecoder().decode([Connected].self, from: Data(told.prefix(count)))) ?? []
        }

        func dial(_ asked: Data, _ opening: Data) async throws -> any RoadStream {
            let dial = Dial()
            return try await withTaskCancellationHandler {
                try await withCheckedThrowingContinuation { waits in
                    guard dial.begins(waits) else { return }
                    let context = Unmanaged.passRetained(Told(dial, self)).toOpaque()
                    asked.withUnsafeBytes { asked in
                        opening.withUnsafeBytes { opening in
                            moonship_link_dial(
                                link, asked.bindMemory(to: UInt8.self).baseAddress, asked.count,
                                opening.bindMemory(to: UInt8.self).baseAddress, opening.count, context
                            ) { context, channel, why, count in
                                guard let context else { return }
                                let told = Unmanaged<Told>.fromOpaque(context).takeRetainedValue()
                                if let channel {
                                    told.dial.ends(.success(Channel(channel, told.ends)))
                                } else {
                                    let why = String(decoding: UnsafeBufferPointer(start: why, count: count), as: UTF8.self)
                                    told.dial.ends(.failure(Ends.failure(why)))
                                }
                            }
                        }
                    }
                }
            } onCancel: {
                dial.ends(.failure(CancellationError()))
            }
        }

        private static func failure(_ why: String) -> LinkFailure {
            switch why {
            case "refused": .untrusted
            case "silent": .timeout
            case "nowhere": .unavailable
            default: .disconnected
            }
        }

        private final class Told: Sendable {
            let dial: Dial
            let ends: Ends
            init(_ dial: Dial, _ ends: Ends) { (self.dial, self.ends) = (dial, ends) }
        }
    }

    /// Who waits for a stream. One that nobody waits for any more is ended as
    /// it comes.
    private final class Dial: Sendable {
        private enum State {
            case new
            case waits(CheckedContinuation<any RoadStream, any Error>)
            case over
        }
        private let state = Mutex(State.new)

        func begins(_ waits: CheckedContinuation<any RoadStream, any Error>) -> Bool {
            let begun = state.withLock { state in
                guard case .new = state else { return false }
                state = .waits(waits)
                return true
            }
            if !begun { waits.resume(throwing: CancellationError()) }
            return begun
        }

        func ends(_ result: Result<any RoadStream, any Error>) {
            let waits: CheckedContinuation<any RoadStream, any Error>? = state.withLock { state in
                defer { state = .over }
                if case .waits(let waits) = state { return waits }
                return nil
            }
            waits?.resume(with: result)
        }
    }

    /// The library's stream.
    private final class Channel: RoadStream, @unchecked Sendable {
        private let channel: OpaquePointer
        /// What it runs over is there as long as it is.
        private let ends: Ends

        init(_ channel: OpaquePointer, _ ends: Ends) { (self.channel, self.ends) = (channel, ends) }
        deinit { moonship_link_free(channel) }

        private final class Taker: Sendable {
            let done: @Sendable (Result<Data, LinkFailure>) -> Void
            init(_ done: @escaping @Sendable (Result<Data, LinkFailure>) -> Void) { self.done = done }
        }
        private final class Sender: Sendable {
            let done: @Sendable (LinkFailure?) -> Void
            init(_ done: @escaping @Sendable (LinkFailure?) -> Void) { self.done = done }
        }

        func receive(most: Int, _ done: @escaping @Sendable (Result<Data, LinkFailure>) -> Void) {
            let context = Unmanaged.passRetained(Taker(done)).toOpaque()
            moonship_link_receive(channel, most, context) { context, bytes, count, broken in
                guard let context else { return }
                let done = Unmanaged<Taker>.fromOpaque(context).takeRetainedValue().done
                done(broken ? .failure(.disconnected) : .success(bytes.map { Data(bytes: $0, count: count) } ?? Data()))
            }
        }

        func send(_ data: Data, _ done: @escaping @Sendable (LinkFailure?) -> Void) {
            let context = Unmanaged.passRetained(Sender(done)).toOpaque()
            data.withUnsafeBytes { bytes in
                moonship_link_send(channel, bytes.bindMemory(to: UInt8.self).baseAddress, bytes.count, context) {
                    context, broken in
                    guard let context else { return }
                    Unmanaged<Sender>.fromOpaque(context).takeRetainedValue().done(broken ? .disconnected : nil)
                }
            }
        }

        func finish() { moonship_link_finish(channel) }
        func end() { moonship_link_end(channel) }
    }
}

extension Duration {
    fileprivate var milliseconds: Int64 {
        let (seconds, parts) = components
        return max(0, seconds * 1000 + parts / 1_000_000_000_000_000)
    }
}
