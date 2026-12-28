import AVFAudio
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// A microphone that hears what a test says into it.
final class MadeUpMicrophone: Recorder, @unchecked Sendable {
    @MainActor private(set) var starts = 0, stops = 0
    private var each: (@Sendable (AVAudioPCMBuffer) -> Void)?
    private var format: AVAudioFormat?
    @MainActor var isThere = true

    @MainActor func start(
        as format: AVAudioFormat, each: @escaping @Sendable (AVAudioPCMBuffer) -> Void,
        loud: @escaping @Sendable (Float) -> Void, stops: @escaping @Sendable () -> Void
    ) async throws {
        starts += 1
        guard isThere else { throw Microphone.None() }
        (self.each, self.format) = (each, format)
    }

    func stop(then: @escaping @Sendable () -> Void) {
        each = nil
        then()
        Task { @MainActor in stops += 1 }
    }

    /// `count` moments of sound, each as loud as `loud`.
    @MainActor func says(_ loud: Int16, _ count: Int = 800) {
        guard let format, let piece = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(count))
        else {
            return
        }
        piece.frameLength = AVAudioFrameCount(count)
        for at in 0..<count { piece.int16ChannelData?[0][at] = loud }
        each?(piece)
    }
}

/// One of the person's computers hears what they say into the phone, and nothing of it is lost.
@MainActor @Suite(.serialized) struct TalkThereTests {
    @MainActor private final class Field: SpokenInto {
        var spoken = SpokenField("")
    }

    private let field = Field()
    private let microphone = MadeUpMicrophone()

    private func ear(_ computer: ScriptedComputer, _ offer: String = "model", _ model: String = "small") -> ComputerEar
    {
        ComputerEar(host: computer.host, by: HeardBy(computer: computer.host.id, offer: offer, model: model)) {
            microphone
        }
    }
    private func words(_ settled: String, _ open: String = "") -> String {
        #"{"heard":{"settled":"\#(settled)","tentative":"\#(open)"}}"#
    }
    /// The moments of what a model was given, as they were said.
    private func said(_ computer: ScriptedComputer) -> [Int] {
        let all = computer.sound.reduce(Data(), +)
        return stride(from: 0, to: all.count, by: 4).map { at in
            let bits = all.dropFirst(at).prefix(4).reversed().reduce(UInt32(0)) { $0 << 8 | UInt32($1) }
            return Int((Float(bitPattern: bits) * 32_768).rounded())
        }
    }

    // MARK: The sound

    @Test func aRecordingIsAFileThatAnyServiceReads() {
        var sound = KeptSound()
        sound.add(Data([1, 0, 255, 255, 0, 128]))
        let wav = sound.wav
        #expect(
            wav.count == 44 + 6 && wav.prefix(4) == Data("RIFF".utf8)
                && wav.dropFirst(8).prefix(8) == Data("WAVEfmt ".utf8))
        // One channel, 16,000 moments a second, 32,000 bytes, two for each moment, sixteen bits.
        #expect(Array(wav[16..<36]) == [16, 0, 0, 0, 1, 0, 1, 0, 128, 62, 0, 0, 0, 125, 0, 0, 2, 0, 16, 0])
        #expect(Array(wav[36...]) == Array("data".utf8) + [6, 0, 0, 0, 1, 0, 255, 255, 0, 128])
        // A model has each moment as a number from -1 to 1.
        #expect(Array(sound.moments(from: 2)) == [0, 0, 0, 184, 0, 0, 128, 191] && sound.moments(from: 6).isEmpty)
        #expect(!sound.isLong && !sound.isFull)
        sound.add(Data(count: KeptSound.most))
        // No longer than a computer takes at once.
        #expect(sound.isLong && sound.isFull && sound.all.count == KeptSound.most)
    }

    @Test func whatIsKeptIsHeardInAnotherForm() throws {
        var sound = KeptSound()
        sound.add(Data(repeating: 1, count: 80_000))
        // To its very end: the last word is in it.
        let form = try #require(AVAudioFormat(standardFormatWithSampleRate: 16_000, channels: 1))
        #expect(sound.pieces(as: form).reduce(0) { $0 + Int($1.frameLength) } == 40_000)
        let twice = try #require(AVAudioFormat(standardFormatWithSampleRate: 32_000, channels: 1))
        #expect(sound.pieces(as: twice).reduce(0) { $0 + Int($1.frameLength) } == 80_000)
    }

    // MARK: A model of the computer

    @Test func whatIsSaidBeforeTheModelIsThereIsHeardToo() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        let talk = Talk(into: field)
        talk.start(ear(computer), "tr-TR")
        try await computer.until { talk.phase == .listens && computer.listening == [["listen", "small", "tr", "0"]] }
        #expect(talk.hint == String(localized: "You can talk now"))
        microphone.says(100)
        microphone.says(200)
        try await Task.sleep(for: .milliseconds(50))
        #expect(computer.sound.isEmpty)
        computer.hears(#"{"listening":{"backend":"metal"}}"#)
        try await computer.until { said(computer).count == 1_600 }
        microphone.says(300)
        try await computer.until { said(computer).count == 2_400 }
        #expect(
            said(computer) == Array(repeating: 100, count: 800) + Array(repeating: 200, count: 800)
                + Array(repeating: 300, count: 800))
        computer.hears(words("", "ıı listeyi"))
        try await computer.until { field.spoken.text == "Listeyi" }
        computer.hears(words("Listeyi düzelt.", " Sonra"))
        try await computer.until { field.spoken.text == "Listeyi düzelt. Sonra" }
        microphone.says(400)
        talk.finish()
        // The last of it, and then that it was the last.
        try await computer.until { computer.sound.last?.isEmpty == true }
        #expect(said(computer).suffix(800).allSatisfy { $0 == 400 } && microphone.stops > 0)
        computer.hears(words(" Sonra dene."))
        computer.hears(#"{"done":{"cancelled":false}}"#)
        try await computer.until { !talk.isBusy }
        #expect(field.spoken.text == "Listeyi düzelt. Sonra dene." && talk.note == nil && !talk.keeps)
    }

    /// Whoever talks does not see that the way broke: it goes on recording.
    @Test func whatIsSaidWhileTheWayIsBrokenIsHeardOverTheNextOne() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        let talk = Talk(into: field)
        talk.start(ear(computer), "tr-TR")
        try await computer.until { talk.phase == .listens && computer.listening.count == 1 }
        computer.hears(#"{"listening":{}}"#)
        microphone.says(100)
        try await computer.until { said(computer).count == 800 }
        computer.hears(words("Listeyi düzelt."))
        try await computer.until { field.spoken.text == "Listeyi düzelt." }
        computer.host.bridge?.close()
        microphone.says(200)
        try await Task.sleep(for: .milliseconds(50))
        #expect(talk.phase == .listens && talk.note == nil)
        try await computer.connect()
        try await computer.until { computer.listening.count == 2 }
        computer.hears(#"{"listening":{}}"#)
        // All of it once more, from its beginning.
        try await computer.until { said(computer).count == 1_600 }
        #expect(said(computer).first == 100 && said(computer).last == 200)
        // The words that stand there do not go while the first of them come anew.
        computer.hears(words("", "listeyi"))
        try await Task.sleep(for: .milliseconds(50))
        #expect(field.spoken.text == "Listeyi düzelt.")
        computer.hears(words("Listeyi düzelt. Sonra dene."))
        try await computer.until { field.spoken.text == "Listeyi düzelt. Sonra dene." }
        talk.finish()
        try await computer.until { computer.sound.last?.isEmpty == true }
        computer.hears(#"{"done":{}}"#)
        try await computer.until { !talk.isBusy }
        #expect(field.spoken.text == "Listeyi düzelt. Sonra dene.")
    }

    @Test func aComputerThatIsGoneLeavesWhatWasSaidToBeHeardAgain() async throws {
        let patience = ComputerEar.patience
        ComputerEar.patience = .milliseconds(150)
        defer { ComputerEar.patience = patience }
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        field.spoken = SpokenField("One. ")
        let talk = Talk(into: field)
        talk.start(ear(computer), "en-US")
        try await computer.until { talk.phase == .listens && computer.listening.count == 1 }
        computer.hears(#"{"listening":{}}"#)
        computer.hears(words("Two"))
        microphone.says(100)
        try await computer.until { field.spoken.text == "One. Two" && said(computer).count == 800 }
        computer.host.bridge?.close()
        microphone.says(200)
        var sent = false
        talk.finish { sent = true }
        try await computer.until { !talk.isBusy }
        #expect(talk.keeps && talk.note == .trouble(.away(computer.host.profile.name)) && !sent)
        #expect(field.spoken.text == "One. Two")
        // Heard once more, by whoever is there: without the microphone, and in its place.
        try await computer.connect()
        let starts = microphone.starts
        talk.begin(again: true) {
            .ear(ear(computer), language: "en-US")
        } asks: {
        }
        try await computer.until { computer.listening.count == 2 }
        #expect(talk.phase == .ends && !talk.keeps && microphone.starts == starts)
        computer.hears(#"{"listening":{}}"#)
        try await computer.until { computer.sound.last?.isEmpty == true }
        #expect(said(computer).count == 1_600 && said(computer).last == 200)
        computer.hears(words("Two three."))
        computer.hears(#"{"done":{}}"#)
        try await computer.until { !talk.isBusy }
        #expect(field.spoken.text == "One. Two three." && talk.note == nil && !talk.keeps)
    }

    @Test func aModelThatIsNotThereSaysSo() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        let talk = Talk(into: field)
        talk.start(ear(computer), "en-US")
        try await computer.until { talk.phase == .listens && computer.listening.count == 1 }
        microphone.says(100)
        try await Task.sleep(for: .milliseconds(30))
        computer.hears(#"{"error":"No such model."}"#)
        try await computer.until { !talk.isBusy }
        #expect(talk.note == .trouble(.said("No such model.")) && talk.keeps)
        // It goes as one talks again.
        talk.start(ear(computer), "en-US")
        #expect(!talk.keeps && talk.note == nil)
        talk.drop()
        // Nothing was said into it: there is nothing to bring again.
        #expect(talk.note == nil && !talk.keeps)
    }

    @Test func withoutAMicrophoneNobodyIsHeard() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        microphone.isThere = false
        let talk = Talk(into: field)
        talk.start(ear(computer), "en-US")
        try await computer.until { !talk.isBusy }
        #expect(talk.note == .trouble(.microphone) && !talk.keeps)
    }

    // MARK: A service

    @Test func aServiceHearsAllOfItOnceItWasSaid() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        var asked = [(words: [String], recording: Data)]()
        computer.hearing = { words, recording in
            asked.append((words, recording))
            return .success("Fix the list.")
        }
        let talk = Talk(into: field)
        talk.start(ear(computer, "openai", "whisper-1"), "en-US")
        try await computer.until { talk.phase == .listens }
        #expect(talk.isLate && talk.hint == String(localized: "Your words come once you stop"))
        microphone.says(100)
        // In another language after all: it is one recording.
        talk.speak("tr-TR", by: ear(computer, "openai", "whisper-1"))
        microphone.says(200)
        try await Task.sleep(for: .milliseconds(50))
        #expect(asked.isEmpty && computer.listening.isEmpty && microphone.starts == 1 && talk.language == "tr-TR")
        var sent = [String]()
        talk.finish { sent.append(field.spoken.text) }
        try await computer.until { !talk.isBusy }
        #expect(asked.map(\.words) == [["hear", "openai", "whisper-1", "tr"]])
        #expect(asked.first?.recording.count == 44 + 3_200 && sent == ["Fix the list."])
    }

    @Test func aRecordingItsServiceRefusedIsHeardAgain() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        computer.hearing = { _, _ in .failure(.init(why: "OpenAI refused the key.")) }
        let talk = Talk(into: field)
        talk.start(ear(computer, "openai", "whisper-1"), "en-US")
        try await computer.until { talk.phase == .listens }
        microphone.says(100)
        talk.finish()
        try await computer.until { !talk.isBusy }
        #expect(talk.note == .trouble(.said("OpenAI refused the key.")) && talk.keeps && field.spoken.text.isEmpty)
        computer.hearing = { _, _ in .success("fix the list") }
        talk.begin(again: true) {
            .ear(ear(computer, "openai", "whisper-1"), language: "en-US")
        } asks: {
        }
        try await computer.until { !talk.isBusy && field.spoken.text == "Fix the list" }
        #expect(microphone.starts == 1 && talk.note == nil)
    }

    /// Taken back before anybody wrote it out, it is there as sound.
    @Test func whatWasTakenBackUnheardIsHeardAfterAll() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        let talk = Talk(into: field)
        talk.start(ear(computer, "openai", "whisper-1"), "en-US")
        try await computer.until { talk.phase == .listens }
        for _ in 0..<40 { microphone.says(100) }
        try await Task.sleep(for: .milliseconds(50))
        talk.drop()
        #expect(talk.keeps && talk.note == .dropped(""))
        computer.hearing = { _, _ in .success("fix the list") }
        talk.begin(again: true) {
            .ear(ear(computer, "openai", "whisper-1"), language: "en-US")
        } asks: {
        }
        try await computer.until { !talk.isBusy && field.spoken.text == "Fix the list" }
    }

    // MARK: Who hears

    @Test func aComputerHearsOnlyWhereItWasChosenAndIsThere() async throws {
        let before = Preferences.shared.heardBy
        defer { Preferences.shared.heardBy = before }
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let by = HeardBy(computer: talk.host.id, offer: "model", model: "small")
        func hears() async -> (computer: UUID?, instead: String?) {
            switch await Ears.chosen("tr-TR", in: talk.fleet) {
            case .ear(let ear, _, let instead): ((ear as? ComputerEar)?.host.id, instead)
            case .trouble(.away(let name)): (nil, name)
            default: (nil, nil)
            }
        }
        Preferences.shared.heardBy = nil
        #expect(await hears() == (nil, nil))
        Preferences.shared.heardBy = by
        #expect(await hears() == (talk.host.id, nil))
        talk.host.state = .stopped("")
        #expect(await hears() == (nil, talk.host.profile.name))
        // One that left the phone is asked no more.
        Preferences.shared.heardBy = HeardBy(computer: UUID(), offer: "model", model: "small")
        #expect(await hears() == (nil, nil))
    }

    @Test func whoHearsIsChosenOfThoseThatCan() async throws {
        let before = Preferences.shared.heardBy
        defer { Preferences.shared.heardBy = before }
        Preferences.shared.heardBy = nil
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.computer.hearing = { words, _ in
            words == ["models"]
                ? .success(#"{"models":[{"id":"small","name":"Small"}]}"#)
                : .success(
                    #"{"services":[{"id":"openai","name":"OpenAI","models":["whisper-1"]},{"id":"model","name":"Whisper","models":["small"]}]}"#
                )
        }
        var chosen = 0
        try await talk.appear()
        try await talk.show(HeardByPage { chosen += 1 })
        let row = "ear-" + talk.host.id.uuidString
        try await talk.until { talk.label(row)?.contains("Small") == true }
        #expect(talk.shows("ear-models-" + talk.host.id.uuidString))
        try await talk.press(row)
        #expect(
            chosen == 1 && Preferences.shared.heardBy == HeardBy(computer: talk.host.id, offer: "model", model: "small")
        )
        // One that knows nothing of it says that it is older, and is not chosen.
        talk.computer.hearing = nil
        Preferences.shared.heardBy = nil
        try await talk.show(HeardByPage { chosen += 1 })
        try await talk.until {
            talk.label(row)?.contains(String(localized: "\(talk.host.profile.name) has an older Moonship.")) == true
        }
        #expect(!talk.takes(row) && chosen == 1)
    }

    @Test func overTheFieldStandsWhatHelps() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [])
        try await talk.appear()
        let ear = MadeUpEar()
        ear.records = KeptSound()
        ear.records?.add(Data(count: 40_000))
        Ears.scripted = ear
        defer { Ears.scripted = nil }
        talk.feed.talk.start(ear, "en-US")
        ear.tell(.failed(.away("workbench")))
        try await talk.until { talk.shows("talk-again") }
        try await talk.press("talk-again")
        try await talk.until { ear.asked.count == 2 }
        #expect(ear.told.last??.all.count == 40_000 && talk.feed.talk.phase == .ends)
        ear.hears("look at the parser")
        ear.tell(.ended)
        try await talk.until { talk.field?.text == "Look at the parser" && !talk.shows("talk-note") }
    }
}
