import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// How an answer is read: what a voice is given, and what becomes of what it tells.
@MainActor @Suite(.serialized) struct ChatAloudTests {
    private final class Told: AloudVoice {
        var said = [(id: Int, words: String)]()
        var rate = 0.0
        var words: [String] { said.map(\.words) }
        func say(_ id: Int, _ words: String, language: String?, rate: Double) {
            said.append((id, words))
            self.rate = rate
        }
        func stop() { said = [] }
    }

    private final class Ends { var all = [Bool]() }

    private let voice = Told()
    private let ends = Ends()

    private func reads(slow: Duration = .seconds(60), lost: Duration = .seconds(120)) -> AloudReading {
        let speech = AloudSpeech(ChatMarkdown.blocks("One two three. Four five.\n\nSix."))
        let reading = AloudReading("a1", speech, rate: 1, voice: voice, slow: slow, lost: lost) { [ends] in
            ends.all.append($0)
        }
        reading.begin()
        return reading
    }

    @Test func aPauseGoesOnAtItsWordAndWhatWasStillToldOfBeforeCountsForNothing() throws {
        let reading = reads()
        #expect(voice.words == ["One two three.", "Four five.", "Six."])
        let first = try #require(voice.said.first).id
        reading.begins(first)
        reading.says(first, 4, 7)
        #expect(reading.light?.places == [AloudPlace(path: [0], from: 4, to: 7)])
        reading.pause()
        reading.says(first, 8, 13)
        reading.done(first + 2)
        #expect(ends.all.isEmpty)
        // Another speed leaves it paused.
        reading.reads(at: 1.5)
        #expect(voice.words.isEmpty)
        reading.goOn()
        #expect(voice.words == ["two three.", "Four five.", "Six."] && voice.rate == 1.5)
        reading.says(first, 8, 13)
        #expect(reading.light?.places.first?.from == 4)
        let last = try #require(voice.said.last).id
        reading.begins(last)
        reading.done(last)
        #expect(ends.all == [false] && reading.ended)
    }

    @Test func aPressReadsOnFromThereAlsoWhilePaused() {
        let reading = reads()
        reading.pause()
        reading.apart = true
        #expect(reading.press([0], 17) && voice.words == ["Four five.", "Six."])
        #expect(!reading.isPaused && !reading.apart)
        #expect(!reading.press([9], 0))
        reading.end()
    }

    @Test func aVoiceThatSaysNothingIsGivenUp() async throws {
        let reading = reads(slow: .milliseconds(10), lost: .milliseconds(60))
        for _ in 0..<100 where !reading.ended { try await Task.sleep(for: .milliseconds(20)) }
        #expect(ends.all == [true] && reading.prepares)
    }

    @Test func whatWasOpenedMeanwhileIsReadToo() {
        let reading = reads()
        reading.reads(AloudSpeech(ChatMarkdown.blocks("One two three. Four five.\n\nSix.\n\nSeven.")))
        #expect(voice.words.last == "Seven." && !reading.ended)
        reading.end()
    }

    @Test func whyNothingIsReadIsSaid() {
        #expect(String(localized: AloudLost.voiceless.words) != String(localized: AloudLost.silent.words))
    }

    @Test func thereIsOneAtATime() {
        let first = reads()
        let second = reads()
        #expect(first.ended && !second.ended)
        AloudReading.ends()
        #expect(second.ended)
    }

    @Test func aTextIsFoundByItsPath() {
        let blocks = ChatMarkdown.blocks(
            "Hello.\n\n- One\n- [Two](https://example.com)\n\n| A | B |\n|---|---|\n| c | d |")
        #expect(blocks.spans(at: [1, 1, 0]).first?.link == "https://example.com")
        #expect(blocks.spans(at: [2, 1, 1]).map(\.text) == ["d"])
        #expect(blocks.spans(at: [2, 5, 1]).isEmpty && blocks.spans(at: [7]).isEmpty)
        #expect(PhoneVoice.rate(0.75) == 0.375 && PhoneVoice.rate(1) == 0.5)
    }
}
