import Foundation
import Synchronization
import Testing

@testable import MoonshipBridge
@testable import MoonshipLink

/// Stands in for the app's library: a computer that is a closure here.
private final class SampleRoad: Road {
    struct Asked: Equatable, Sendable {
        let id: String
        let channel: LinkChannel
        let opening: Data
        let packed: Bool?
        let within, answers: Duration
    }
    let asked = Mutex<[Asked]>([])
    let answer: @Sendable (LinkChannel, SampleStream) throws -> Void

    init(_ answer: @escaping @Sendable (LinkChannel, SampleStream) throws -> Void) { self.answer = answer }

    func open(
        _ way: RoadWay, channel: LinkChannel, opening: Data, packed: Bool?, within: Duration, answers: Duration
    ) async throws -> any RoadStream {
        asked.withLock {
            $0.append(
                Asked(
                    id: way.id, channel: channel, opening: opening, packed: packed, within: within, answers: answers))
        }
        let stream = SampleStream()
        try answer(channel, stream)
        return stream
    }
}

private final class SampleStream: RoadStream {
    typealias Taker = @Sendable (Result<Data, LinkFailure>) -> Void
    struct State {
        var comes = Data()
        var over = false
        var broken = false
        var waits: (most: Int, done: Taker)?
        var got = Data()
        var finished = false
    }
    let state = Mutex(State())

    func says(_ data: Data, last: Bool = false) {
        state.withLock {
            $0.comes += data
            $0.over = $0.over || last
        }
        settle()
    }

    private func settle() {
        let ready: (Taker, Result<Data, LinkFailure>)? = state.withLock { state in
            guard let waits = state.waits else { return nil }
            if state.broken {
                state.waits = nil
                return (waits.done, .failure(.disconnected))
            }
            guard !state.comes.isEmpty || state.over else { return nil }
            state.waits = nil
            let piece = Data(state.comes.prefix(waits.most))
            state.comes = Data(state.comes.dropFirst(piece.count))
            return (waits.done, .success(piece))
        }
        if let ready { ready.0(ready.1) }
    }

    func receive(most: Int, _ done: @escaping Taker) {
        // A line hands on what it has: here never more than seven bytes.
        state.withLock { $0.waits = (min(most, 7), done) }
        settle()
    }
    func send(_ data: Data, _ done: @escaping @Sendable (LinkFailure?) -> Void) {
        let broken = state.withLock { state in
            if !state.broken { state.got += data }
            return state.broken
        }
        done(broken ? .disconnected : nil)
    }
    func finish() { state.withLock { $0.finished = true } }
    func end() {
        state.withLock { $0.broken = true }
        settle()
    }
}

/// The road's side of the package: that a stream of it is one like every
/// other. There is one road for the whole app, so these go one by one.
@Suite(.serialized) struct RoadTests {
    private let key = String(repeating: "ab", count: 32)
    private func ticket() throws -> LinkTicket { LinkTicket(road: try #require(RoadWay(id: key))) }

    @Test func aStreamByTheRoadIsReadWrittenAndEndedAsAnyOther() async throws {
        let far = Mutex<SampleStream?>(nil)
        let road = SampleRoad { _, stream in
            far.withLock { $0 = stream }
            stream.says(Data([1]))
        }
        Roads.go(by: road)
        let stream = try await DirectStream.dial(
            DirectStream.anywhere, ticket: ticket(), channel: .terminal, opening: Data("ab".utf8),
            timeout: .seconds(2), minimumReplyTime: .seconds(5))
        #expect(
            road.asked.withLock { $0 } == [
                .init(
                    id: key, channel: .terminal, opening: Data("ab".utf8), packed: true, within: .seconds(2),
                    answers: .seconds(5))
            ])
        #expect(stream.active && stream.offersFileAccess && !stream.usesTerminalBlocks)
        let other = try #require(far.withLock { $0 })
        let words = Data((0..<100).map { UInt8($0) })
        other.says(words)
        #expect(try await stream.read(count: 100) == words)
        try await stream.send(Data("one ".utf8))
        stream.write(Data("two".utf8))
        #expect(other.state.withLock { $0.got } == Data("one two".utf8))
        try await stream.finish()
        #expect(other.state.withLock { $0.finished })
        other.says(Data("last".utf8), last: true)
        #expect(try await stream.receive() == Data("last".utf8))
        await #expect(throws: LinkFailure.disconnected) { try await stream.receive() }

        // Whoever waits hears that it was closed here.
        let next = try await DirectStream.dial(DirectStream.anywhere, ticket: ticket(), channel: .files)
        let waits = Task { try await next.receive() }
        try await Task.sleep(for: .milliseconds(50))
        next.close()
        await #expect(throws: LinkFailure.disconnected) { try await waits.value }
        #expect(!next.active)
        await #expect(throws: LinkFailure.disconnected) { try await next.send(Data([1])) }
    }

    @Test func whatTheComputerAnswersMeansTheSameByTheRoad() async throws {
        func failure(_ channel: LinkChannel, _ said: Data) async throws -> (any Error)? {
            Roads.go(by: SampleRoad { _, stream in stream.says(said) })
            do {
                try await DirectStream.dial(DirectStream.anywhere, ticket: ticket(), channel: channel).close()
                return nil
            } catch { return error }
        }
        #expect(try await failure(.terminal, Data([1])) == nil)
        #expect(try await failure(.terminal, Data([0])) as? LinkFailure == .rejected)
        #expect(try await failure(.resume, Data([2])) as? LinkFailure == .changedKeeper)
        #expect(try await failure(.resume, Data([3])) as? LinkFailure == .changedHost)
        #expect(try await failure(.reach, Data([4])) is ReachFailure)
        let why = try LinkMessage.encode(["why": "studio does not answer."])
        #expect(try await failure(.through, Data([0]) + why) as? WayRefused == WayRefused("studio does not answer."))

        // It does not let this device in: that is told as Direct tells it.
        Roads.go(by: SampleRoad { _, _ in throw LinkFailure.untrusted })
        do {
            try await DirectStream.dial(DirectStream.anywhere, ticket: ticket(), channel: .terminal).close()
            Issue.record("it was let in")
        } catch { #expect(LinkFailure.refusesKey(error)) }
    }

    @Test func whatIsPackedAlreadyIsNotPackedAgain() async throws {
        let road = SampleRoad { _, stream in stream.says(Data([1])) }
        Roads.go(by: road)
        for channel in [LinkChannel.terminal, .resume, .network, .through, .servers, .displays] {
            try await DirectStream.dial(DirectStream.anywhere, ticket: ticket(), channel: channel).close()
        }
        for channel in [LinkChannel.latency, .video, .input] {
            try await DirectStream.dial(DirectStream.anywhere, ticket: ticket(), channel: channel).close()
        }
        for channel in [LinkChannel.files, .reach] {
            try await DirectStream.dial(DirectStream.anywhere, ticket: ticket(), channel: channel).close()
        }
        let packed = road.asked.withLock { $0.map(\.packed) }
        #expect(packed == Array(repeating: true, count: 6) + Array(repeating: false, count: 3) + [nil, nil])
    }

    @Test func aWayIsReadAsAComputerTellsItAndTakesInWhatThePhoneKnows() throws {
        let said = #"{"id":"\#(key)","at":["192.0.2.7:47762",7],"names":["studio.local:47762"],"relay":"","new":1}"#
        let odd = try JSONDecoder().decode(RoadWay.self, from: Data(said.utf8))
        // A list that cannot be read is none, and the key alone is enough.
        #expect(odd.at.isEmpty && odd.names == ["studio.local:47762"])
        for wrong in ["{}", #"{"id":"ab"}"#, #"{"id":"\#(key.uppercased())"}"#] {
            #expect(throws: (any Error).self) { try JSONDecoder().decode(RoadWay.self, from: Data(wrong.utf8)) }
        }
        var way = try #require(RoadWay(id: key, at: ["192.0.2.7:47762", "203.0.113.4:50112"]))
        for host in ["192.0.2.7", "100.64.0.9", "studio.example", "[2001:db8::7]", "studio.example", ""] {
            way = way.known(also: host)
        }
        #expect(way.at == ["192.0.2.7:47762", "203.0.113.4:50112", "100.64.0.9:47762", "[2001:db8::7]:47762"])
        #expect(way.names == ["studio.example:47762"])
        // The first port was taken there: every address has another one.
        let other = try #require(RoadWay(id: key, at: ["192.0.2.7:51000"]))
        #expect(other.known(also: "studio.example").names == ["studio.example:51000"])
    }

    @Test func aTicketHoldsTheRoadAndIsTheSameWhereverTheComputerIs() throws {
        let way = try #require(RoadWay(id: key, at: ["192.0.2.7:47762"]))
        let ticket = LinkTicket(road: way)
        #expect(ticket.valid && !ticket.direct && ticket.pin.isEmpty)
        let moved = LinkTicket(road: way.known(also: "198.51.100.3"))
        #expect(ticket == moved)
        #expect(ticket != LinkTicket(road: try #require(RoadWay(id: String(repeating: "cd", count: 32)))))
        let kept = try JSONDecoder().decode(LinkTicket.self, from: JSONEncoder().encode(ticket))
        #expect(kept == ticket && kept.road == way)
    }
}
