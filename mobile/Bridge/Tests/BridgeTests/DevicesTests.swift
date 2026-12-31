import Foundation
import MoonshipLink
import Synchronization
import Testing

@testable import MoonshipBridge

/// A line whose far end a test plays.
private final class SamplePipe: FilePipe {
    let output: AsyncThrowingStream<SSHOutput, Error>
    private let source: AsyncThrowingStream<SSHOutput, Error>.Continuation
    private let got = Mutex(Data())
    let closed = Mutex(false)
    /// What the far end does with what it hears.
    let hears = Mutex<(@Sendable (ChatValue, SamplePipe) -> Void)?>(nil)

    init() { (output, source) = AsyncThrowingStream.makeStream() }

    func says(_ event: SSHOutput) { source.yield(event) }
    func says(_ told: [String: ChatValue]) { says(.bytes(try! DeviceReader.frame(told))) }
    func ends() { source.finish() }
    func send(_ packet: Data) async throws {
        got.withLock { $0 += packet }
        for told in heard() { hears.withLock { $0 }?(told, self) }
    }
    func close() {
        closed.withLock { $0 = true }
        source.finish()
    }
    /// Whole messages that came, and only once each.
    private func heard() -> [ChatValue] {
        got.withLock { got in
            var all = [ChatValue]()
            while got.count >= 5 {
                let size = got.prefix(4).reduce(0) { $0 << 8 | Int($1) }
                guard got.count >= 5 + size else { break }
                all.append(ChatValue(try! JSONSerialization.jsonObject(with: Data(got.dropFirst(5).prefix(size)))))
                got = Data(got.dropFirst(5 + size))
            }
            return all
        }
    }
}

private func told(_ text: String) -> ChatValue { ChatValue(try! JSONSerialization.jsonObject(with: Data(text.utf8))) }

struct DevicesTests {
    private static let picture = VideoFrame(
        number: 7, micros: 9, setup: [Data([1, 2]), Data([3])], payload: Data([0, 0, 0, 1, 0x65]))

    private static func packed(_ watch: UInt32) throws -> Data {
        let body = Swift.withUnsafeBytes(of: watch.bigEndian) { Data($0) } + (try picture.encode())
        return Swift.withUnsafeBytes(of: UInt32(body.count).bigEndian) { Data($0) } + [2] + body
    }

    @Test func whatComesIsTakenApartHoweverItIsCut() throws {
        var line = Data("Last login: today\nMOONDV01".utf8)
        line += try DeviceReader.frame(["is": .string("hello"), "edition": .number(1)])
        line += Data([0, 0, 0, 2, 9, 1, 2])  // Of a kind that a later one has.
        line += try Self.packed(5)
        line += try DeviceReader.frame(["is": .string("drew")])
        for piece in [1, 7, 60, 4096] {
            var reader = DeviceReader()
            var said = [DeviceLine.Said]()
            for start in stride(from: 0, to: line.count, by: piece) {
                said += try reader.take(line.subdata(in: start..<min(line.count, start + piece)))
            }
            #expect(
                said == [
                    .told(.object(["is": .string("hello"), "edition": .number(1)])), .picture(5, Self.picture),
                    .told(.object(["is": .string("drew")])),
                ])
        }
        var reader = DeviceReader()
        #expect(throws: LinkFailure.overflow) { try reader.take(Data("MOONDV01".utf8) + [0xff, 0, 0, 0, 1]) }
        var chatter = DeviceReader()
        #expect(throws: LinkFailure.invalid) { try chatter.take(Data(repeating: 65, count: 70 << 10)) }
    }

    @Test func aLineStandsOnceItsWordsHaveComeAndMeasuresTheWay() async throws {
        let pipe = SamplePipe()
        pipe.hears.withLock {
            $0 = { told, pipe in
                guard told["do"]?.string == "beat", let ask = told["ask"] else { return }
                pipe.says(["answer": ask])
            }
        }
        pipe.says(.stderr(Data("a banner".utf8)))
        pipe.says(.bytes(Data("MOONDV01".utf8)))
        let line = try await DeviceLine.open(pipe, within: .seconds(5))
        guard case .trip(let took) = try await line.next().first else { throw LinkFailure.invalid }
        #expect(took >= .zero && took < .seconds(2))
        pipe.ends()
        #expect(try await line.next().isEmpty)
        line.close()
        #expect(!line.active && pipe.closed.withLock { $0 })
    }

    @Test func aComputerThatHasNoneSaysWhyOrNothing() async throws {
        let refused = SamplePipe()
        refused.says(.stderr(Data("moonship: Update Moonship on studio for this.\n".utf8)))
        refused.ends()
        await #expect(throws: WayRefused("Update Moonship on studio for this.")) {
            try await DeviceLine.open(refused, within: .seconds(5))
        }
        let older = SamplePipe()
        older.ends()
        await #expect(throws: WayRefused("")) { try await DeviceLine.open(older, within: .seconds(5)) }
        let silent = SamplePipe()
        await #expect(throws: LinkFailure.timeout) { try await DeviceLine.open(silent, within: .milliseconds(80)) }
    }

    @Test func aHandIsToldInOrderAndInParts() async throws {
        let pipe = SamplePipe()
        let heard = Mutex([ChatValue]())
        pipe.hears.withLock { $0 = { told, _ in if told["do"]?.string != "beat" { heard.withLock { $0.append(told) } } } }
        pipe.says(.bytes(Data("MOONDV01".utf8)))
        let line = try await DeviceLine.open(pipe, within: .seconds(5))
        for n in 0..<40 { line.touch("A", [DeviceTouch(0, n == 0 ? .down : .moved, x: Double(n) / 30, y: -1)], when: Double(n)) }
        line.say("press", ["device": .string("A"), "button": .string("home")])
        for _ in 0..<100 where heard.withLock({ $0.count }) < 41 { try await Task.sleep(for: .milliseconds(10)) }
        let all = heard.withLock { $0 }
        #expect(all.count == 41 && all.prefix(40).map { $0["when"]?.number } == (0..<40).map { Double($0) })
        #expect(all[1]["at"] == .array([.array([.number(0), .number(1), .number(0.03333), .number(0)])]))
        #expect(all[39]["at"]?.array?.first?.array?[2] == .number(1), "a finger outside stays at the edge")
        #expect(all.last?["button"]?.string == "home")
        line.close()
    }

    @Test func theListHasThoseThatRunFirstAndThoseUsedLastAfterThem() {
        let list = DeviceList(
            told(
                #"""
                {"is":"devices","ios":{"able":true,"why":""},"android":{"able":false,"why":"Android Studio is missing."},
                 "devices":[
                  {"id":"A","system":"ios","form":"phone","name":"iPhone 17","version":"iOS 27.2","state":"off","last":5},
                  {"id":"B","system":"ios","form":"foldable","name":"Duo","state":"on","hinge":100,"users":[3,4]},
                  {"id":"C","system":"ios","form":"phone","name":"iPhone 17e","state":"off","last":9,"broken":"No runtime"},
                  {"id":"avd:p","system":"android","form":"phone","name":"p","state":"starting"},
                  {"id":"","system":"ios"},{"id":"X","system":"palm"}]}
                """#))
        #expect(list.running.map(\.id) == ["B", "avd:p"] && list.off(.ios).map(\.id) == ["C", "A"])
        #expect(list.off(.android).isEmpty && list.means(.ios).able && list.means(.android).why.hasPrefix("Android"))
        #expect(list.devices[1].users == [3, 4] && list.devices[1].hinge == 100 && list.devices[2].broken == "No runtime")
        #expect(DeviceGlance(text: #"{"able":true,"running":["B"],"kept":false}"#) == DeviceGlance(able: true, running: ["B"]))
        #expect(DeviceGlance(text: "no") == nil)
    }

    @Test func aScreenAndWhyThereIsNoneAreRead() throws {
        let screen = try #require(
            DeviceScreen(told(#"{"width":942,"height":2048,"quarter":3,"corners":[1,2,3,4],"points":[402,874]}"#)))
        #expect(screen.size == CGSize(width: 942, height: 2048) && screen.quarter == 3 && screen.corners == [1, 2, 3, 4])
        #expect(screen.points == CGSize(width: 402, height: 874))
        #expect(DeviceScreen(told(#"{"width":0,"height":2048}"#)) == nil)
        #expect(DeviceWait(told(#"{"why":"starting"}"#)) == .starting)
        #expect(DeviceWait(told(#"{"why":"fault","told":"It broke."}"#)) == .fault("It broke."))
    }

    @Test func aNewDeviceIsTheNewestAndHasAFreeName() throws {
        let kinds = DeviceKinds(
            told(
                #"""
                {"ios":[{"id":"w","name":"watchOS 27","kinds":[{"id":"w10","name":"Watch","family":"Apple Watch"}]},
                        {"id":"iOS-27","name":"iOS 27","kinds":[{"id":"ipad","name":"iPad Air","family":"iPad"},
                          {"id":"p17","name":"iPhone 17","family":"iPhone"},{"id":"duo","name":"iPhone Duo","family":"iPhone","system":"iOS-27-duo"}]},
                        {"id":"iOS-26","name":"iOS 26","kinds":[{"id":"p16","name":"iPhone 16","family":"iPhone"}]}],
                 "android":[]}
                """#))
        var draft = DeviceDraft(.ios)
        #expect(draft.asked(kinds) == nil)
        draft.settle(kinds, taken: ["iphone 17", "iPhone 17 2"])
        #expect((draft.version, draft.kind, draft.name) == ("iOS-27", "p17", "iPhone 17 3"))
        #expect(draft.asked(kinds) == ["name": .string("iPhone 17 3"), "kind": .string("p17"), "system": .string("iOS-27")])
        // Another version has another phone, and that its own name.
        draft.version = "iOS-26"
        draft.settle(kinds, taken: [])
        #expect((draft.kind, draft.name) == ("p16", "iPhone 16"))
        // One that a person wrote stays.
        draft.name = "Mine"
        (draft.version, draft.kind) = ("iOS-27", "duo")
        draft.settle(kinds, taken: [])
        #expect(draft.asked(kinds) == ["name": .string("Mine"), "kind": .string("duo"), "system": .string("iOS-27-duo")])
        draft.name = "  "
        #expect(draft.asked(kinds) == nil)
    }

    @Test func aLinkAndAPlaceAreReadAsAPersonWritesThem() {
        #expect(DeviceWords.link("example.com/a") == "https://example.com/a")
        #expect(DeviceWords.link(" localhost:3000 ") == "http://localhost:3000")
        #expect(DeviceWords.link("myapp://profile/1") == "myapp://profile/1" && DeviceWords.link(" ") == nil)
        #expect(DeviceWords.place("41.0082° 28.9784°").map { [$0.north, $0.east] } == [41.0082, 28.9784])
        #expect(DeviceWords.place("41") == nil && DeviceWords.place("91, 3") == nil && DeviceWords.place("1, 2, 3") == nil)
        #expect(DeviceWords.notification(title: " ", text: "") == nil)
        #expect(DeviceWords.notification(title: "Hi", text: "")?["aps"]?["alert"]?["title"]?.string == "Hi")
    }
}
