import Foundation
import Testing

@testable import MoonshipBridge

private let hello = Data("MOONBR01".utf8) + Data(0..<28)
private func frame(_ payload: Data) -> Data { Data(little: UInt32(payload.count)) + payload }
private func text(_ words: String) -> Data { frame(Data([18]) + frame(Data(words.utf8))) }

/// What a person says is heard by one of their computers.
struct HearingTests {
    @Test func whoHearsThereIsReadWithTheComputersOwnModelsFirst() throws {
        let told = """
            {"services":[{"id":"openai","name":"OpenAI","models":["gpt-4o-transcribe","whisper-1"]},
            {"id":"empty","name":"Empty","models":[]},
            {"id":"model","name":"Whisper","models":["large-v3-turbo","small"]}]}
            """
        let own = #"{"version":1,"helper":true,"models":[{"id":"large-v3-turbo","name":"Large v3 Turbo","size":1}]}"#
        let all = try #require(HearingOffer.all(told, own: own))
        #expect(all.map(\.id) == ["model", "openai"] && all.map(\.isOwn) == [true, false])
        // A model without a name goes by its id, as those of a service do.
        #expect(all[0].models.map(\.name) == ["Large v3 Turbo", "small"])
        #expect(all[1].models.map(\.name) == ["gpt-4o-transcribe", "whisper-1"])
        #expect(
            HearingOffer.all(#"{"services":[]}"#) == [] && HearingOffer.all("no") == nil
                && HearingOffer.all("{}") == nil)
    }

    @Test func aLineOfWhoHearsIsReadWholeOrAsAFailure() {
        #expect(HearingLine(#"{"listening":{"backend":"metal"}}"#) == .listening)
        #expect(
            HearingLine(#"{"heard":{"settled":" and so","tentative":" my"}}"#)
                == .words(settled: " and so", open: " my"))
        #expect(HearingLine(#"{"heard":7}"#) == .words(settled: "", open: ""))
        #expect(HearingLine(#"{"slow":true}"#) == .slow && HearingLine(#"{"done":{"cancelled":false}}"#) == .done)
        #expect(HearingLine(#"{"error":"No such model."}"#) == .failed("No such model."))
        for odd in ["", "{", "[]", "null", "{}"] { #expect(HearingLine(odd) == .failed("")) }
    }

    @Test func aRecordingHasTheTimeItsServiceMayTake() {
        func time(_ words: [String], _ bytes: Int = 0) -> Int? { Request.voice(words, Data(count: bytes)).hearsFor }
        #expect(time(["offers"]) == 25 && time(["hear", "openai", "m", "tr"], 640_000) == 50)
        #expect(Request.hear(["models"]).hearsFor == nil && Request.hear(["listen", "small", "tr", "0"]).hearsNow)
        #expect(!Request.hear(["models"]).hearsNow && !Request.sidebar.hearsNow)
    }

    /// The sound goes over one stream, and its words come back on it.
    @Test @MainActor func aPersonIsHeardOverOneStream() throws {
        var sent = [Data]()
        let bridge = Bridge(send: { sent.append($0) }, stop: {})
        try bridge.receive(hello)
        #expect(bridge.allowsUpgrade)
        var told = [Result<HearingLine, any Error>]()
        let id = try bridge.listen(by: "small", language: "tr") { told.append($0) }
        var call = Writer()
        call.tag(140, 4)
        for word in ["listen", "small", "tr", "0"] { call.string(word) }
        #expect(sent.last == Packet.make(1, id) + Packet.make(2, id, frame(call.data)))
        try bridge.receive(Packet.make(2, id, text(#"{"listening":{"backend":"cpu"}}"#)))
        bridge.say(Data([0, 0, 128, 63]), on: id)
        #expect(sent.last == Packet.make(2, id, frame(Data([141]) + frame(Data([0, 0, 128, 63])))))
        // The connection it goes over is not given up for a better one meanwhile.
        #expect(!bridge.allowsUpgrade)
        try bridge.receive(Packet.make(2, id, text(#"{"heard":{"settled":"","tentative":"iyi"}}"#)))
        bridge.say(Data(), on: id)
        #expect(sent.last == Packet.make(2, id, frame(Data([141]) + frame(Data()))))
        try bridge.receive(Packet.make(2, id, text(#"{"heard":{"settled":"İyi günler.","tentative":""}}"#)))
        try bridge.receive(Packet.make(2, id, text(#"{"done":{"cancelled":false}}"#)))
        #expect(
            told.compactMap { try? $0.get() } == [
                .listening, .words(settled: "", open: "iyi"), .words(settled: "İyi günler.", open: ""), .done,
            ])
        bridge.discard(id)
        let count = sent.count
        // Whoever is not heard any more says nothing, and what is no hearing takes no sound.
        bridge.say(Data([1, 2, 3, 4]), on: id)
        let other = try bridge.subscribe(.sidebar) { _ in }
        bridge.say(Data([1, 2, 3, 4]), on: other)
        #expect(sent.count == count + 1)
    }

    @Test @MainActor func aLongRecordingGoesInPieces() throws {
        var sent = [Data]()
        let bridge = Bridge(send: { sent.append($0) }, stop: {})
        try bridge.receive(hello)
        let id = try bridge.listen(by: "small", language: "tr") { _ in }
        sent = []
        let sound = Data((0..<600_000).map { UInt8(truncatingIfNeeded: $0 / 7) })
        bridge.say(sound, on: id)
        #expect(sent.count == 3)
        var framer = Framer()
        let packets = try framer.feed(hello + sent.reduce(Data(), +))
        #expect(packets.allSatisfy { $0.kind == 2 && $0.id == id })
        var (all, back) = (packets.reduce(into: Data()) { $0.append($1.body) }, Data())
        while all.count > 9 {
            let size = Int(all.little(UInt32.self, at: 0))
            #expect(all.little(UInt8.self, at: 4) == 141 && size <= 1 << 20)
            back.append(all.dropFirst(9).prefix(size - 5))
            all = Data(all.dropFirst(4 + size))
        }
        #expect(back == sound)
    }

    @Test @MainActor func aServiceIsGivenARecordingAndAnswersWithItsWords() async throws {
        var sent = [Data]()
        let bridge = Bridge(send: { sent.append($0) }, stop: {})
        try bridge.receive(hello)
        let heard = Task.immediate {
            try await bridge.hear(Data([82, 73]), by: "openai", model: "whisper-1", language: "tr")
        }
        var call = Writer()
        call.tag(75, 4)
        for word in ["hear", "openai", "whisper-1", "tr"] { call.string(word) }
        call.blob(Data([82, 73]))
        #expect(sent.last == Packet.make(1, 1) + Packet.make(2, 1, frame(call.data)))
        try bridge.receive(Packet.make(2, 1, text("İyi günler.")))
        #expect(try await heard.value == "İyi günler.")
    }

    @Test @MainActor func anOlderComputerSaysThatItCannot() async throws {
        let bridge = Bridge(send: { _ in }, stop: {})
        try bridge.receive(hello)
        let offers = Task.immediate { try await bridge.whoHears() }
        try bridge.receive(Packet.make(2, 1, frame(Data([4]) + frame(Data("malformed request".utf8)))))
        await #expect(throws: BridgeFailure.remote("malformed request")) { _ = try await offers.value }
    }
}
