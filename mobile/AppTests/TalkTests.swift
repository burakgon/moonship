import AVFAudio
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// One who hears what a test says.
@MainActor final class MadeUpEar: Ear {
    private final class Listening: Hearing {
        weak var ear: MadeUpEar?
        let said: KeptSound?
        init(_ said: KeptSound?) { self.said = said }
        func finish() { ear?.finished += 1 }
        func cancel() { ear?.cancelled += 1 }
    }

    private(set) var asked = [String]()
    private(set) var names = [String]()
    private(set) var (finished, cancelled) = (0, 0)
    private(set) var tell: @MainActor (Heard) -> Void = { _ in }
    /// What it is told was said before, and what it records of what is said now.
    private(set) var told = [KeptSound?]()
    var records: KeptSound?
    var isLate = false

    func listen(
        _ language: String, names: [String], said: KeptSound?, tell: @escaping @MainActor (Heard) -> Void
    ) -> any Hearing {
        asked.append(language)
        told.append(said)
        (self.names, self.tell) = (names, tell)
        let listening = Listening(said ?? records)
        listening.ear = self
        return listening
    }

    func hears(_ settled: String, _ open: String = "") { tell(.words(settled: settled, open: open)) }
}

/// What a person says stands in a field as they say it, beside what they write there, and nothing
/// of either is lost.
@MainActor @Suite(.serialized) struct TalkTests {
    @MainActor private final class Field: SpokenInto {
        var spoken: SpokenField
        init(_ text: String = "", _ caret: Int? = nil) { spoken = SpokenField(text, caret.map { $0..<$0 }) }
        /// The person writes `words` where its caret is.
        func write(_ words: String) {
            var letters = Array(spoken.text)
            letters.replaceSubrange(spoken.selection, with: words)
            let caret = spoken.selection.lowerBound + words.count
            spoken = SpokenField(String(letters), caret..<caret)
        }
    }

    private let ear = MadeUpEar()

    @Test func wordsComeWhileOneSpeaks() {
        let field = Field()
        let talk = Talk(into: field)
        talk.start(ear, "en-US", names: ["orbit"])
        #expect(talk.phase == .begins && ear.names == ["orbit"])
        ear.tell(.began)
        #expect(talk.phase == .listens && UIApplication.shared.isIdleTimerDisabled)
        ear.hears("", "fix this build")
        ear.hears("fix the build.", "then uh ship it")
        #expect(field.spoken.text == "Fix the build. then ship it")
        talk.finish()
        #expect(talk.phase == .ends && ear.finished == 1)
        ear.hears("fix the build. Then ship it.")
        ear.tell(.ended)
        #expect(field.spoken.text == "Fix the build. Then ship it." && !talk.isBusy && talk.note == nil)
        #expect(!UIApplication.shared.isIdleTimerDisabled)
    }

    @Test func sendWhileItListensWaitsForTheLastWords() {
        let field = Field()
        let talk = Talk(into: field)
        var sent = [String]()
        talk.start(ear, "en-US")
        ear.hears("", "ship")
        talk.finish { sent.append(field.spoken.text) }
        talk.finish { sent.append(field.spoken.text) }
        // Nothing goes before all of it is there, and then once.
        #expect(sent.isEmpty && talk.sends)
        ear.hears("Ship it today.")
        ear.tell(.ended)
        #expect(sent == ["Ship it today."] && !talk.sends)
        // Where the last words do not come nothing goes: it would be half of what was said.
        talk.start(ear, "en-US")
        ear.hears("", "and")
        talk.finish { sent.append("half") }
        ear.tell(.failed(.away("workbench")))
        #expect(sent.count == 1 && field.spoken.text == "Ship it today. And")
        #expect(talk.note == .trouble(.away("workbench")))
        // With nothing said, what was written there goes.
        talk.start(ear, "en-US")
        talk.finish { sent.append(field.spoken.text) }
        ear.tell(.ended)
        #expect(sent.last == "Ship it today. And" && talk.note == nil)
    }

    @Test func whoeverHearsAndNeverAnswersDoesNotHoldTheWords() async throws {
        let late = Talk.late
        Talk.late = .milliseconds(80)
        defer { Talk.late = late }
        let field = Field()
        let talk = Talk(into: field)
        var sent = [String]()
        talk.start(ear, "en-US")
        ear.hears("", "ship it")
        talk.finish { sent.append(field.spoken.text) }
        try await Task.sleep(for: .milliseconds(300))
        #expect(sent == ["Ship it"] && !talk.isBusy && ear.cancelled == 1)
        // What it tells after that comes nowhere.
        field.spoken = SpokenField("")
        ear.hears("ship it now")
        ear.tell(.ended)
        #expect(field.spoken.text.isEmpty)
    }

    @Test func whatWasSaidIsTakenBackAndBroughtAgain() {
        let field = Field("One. ")
        let talk = Talk(into: field)
        talk.start(ear, "en-US")
        ear.hears("two three")
        talk.drop()
        #expect(field.spoken.text == "One. " && ear.cancelled == 1 && talk.note == .dropped("Two three"))
        ear.hears("two three four")
        #expect(field.spoken.text == "One. ")
        talk.again("Two three")
        #expect(field.spoken.text == "One. Two three" && talk.note == nil)
        // Nothing was said: there is nothing to bring again.
        talk.start(ear, "en-US")
        talk.drop()
        #expect(talk.note == nil)
    }

    @Test func anotherLanguageGoesOnBehindWhatWasSaid() {
        let field = Field()
        let talk = Talk(into: field)
        talk.start(ear, "tr-TR")
        ear.hears("", "ıı iyi günler")
        #expect(field.spoken.text == "İyi günler")
        talk.speak("en-US")
        #expect(ear.asked == ["tr-TR", "en-US"] && ear.cancelled == 1 && talk.language == "en-US")
        ear.hears("", "open the parser")
        #expect(field.spoken.text == "İyi günler open the parser")
        field.write(" now")
        ear.hears("", "open the parser please")
        #expect(field.spoken.text == "İyi günler open the parser please now")
    }

    @Test func whoSaysNothingIsToldThatNothingWasHeard() {
        let field = Field()
        let talk = Talk(into: field)
        talk.start(ear, "en-US")
        ear.tell(.began)
        ear.tell(.ended)
        #expect(talk.note == .nothing)
        // It goes as one talks again.
        talk.start(ear, "en-US")
        #expect(talk.note == nil)
        talk.drop()
    }

    @Test func oneFieldListensAtATime() {
        let (first, second) = (Field(), Field())
        let (one, two) = (Talk(into: first), Talk(into: second))
        let beside = MadeUpEar()
        one.start(ear, "en-US")
        ear.hears("", "one")
        two.start(beside, "en-US")
        // What was said there is not lost.
        #expect(ear.finished == 1 && one.phase == .ends && Talk.now === two)
        ear.hears("one two")
        ear.tell(.ended)
        beside.hears("three")
        #expect(first.spoken.text == "One two" && second.spoken.text == "Three")
        // The one that ended leaves the screen awake for the other.
        #expect(UIApplication.shared.isIdleTimerDisabled)
        two.drop()
        #expect(!UIApplication.shared.isIdleTimerDisabled)
    }

    @Test func behindAnotherAppOrTheLockItHasHeardEnough() {
        let field = Field()
        let talk = Talk(into: field)
        talk.start(ear, "en-US")
        ear.hears("", "look at the parser")
        NotificationCenter.default.post(name: UIApplication.didEnterBackgroundNotification, object: nil)
        #expect(ear.finished == 1 && talk.phase == .ends)
        ear.hears("Look at the parser.")
        ear.tell(.ended)
        #expect(field.spoken.text == "Look at the parser." && !talk.isBusy)
        NotificationCenter.default.post(name: UIApplication.didEnterBackgroundNotification, object: nil)
        #expect(ear.finished == 1)
    }

    /// Made anew, as while a phone is folded, its field goes on; out of sight nobody is heard.
    @Test func aFieldMadeAnewGoesOnAndOneOutOfSightEnds() async throws {
        let field = Field()
        let talk = Talk(into: field)
        talk.isSeen(true)
        talk.start(ear, "en-US")
        ear.hears("", "one")
        talk.isSeen(false)
        talk.isSeen(true)
        try await Task.sleep(for: .milliseconds(600))
        #expect(talk.isBusy && ear.finished == 0)
        talk.isSeen(false)
        try await Task.sleep(for: .milliseconds(600))
        #expect(ear.finished == 1)
        ear.tell(.ended)
        #expect(field.spoken.text == "One")
    }

    /// Another window of the app stays in front, so that it is not told of the back as a whole.
    @Test func inAWindowPutToTheBackNobodyIsHeard() async throws {
        let chat = try await asking()
        defer { chat.end() }
        let talk = chat.feed.talk
        talk.start(ear, "en-US")
        ear.hears("", "mend the")
        chat.phase = .background
        try await chat.until { ear.finished == 1 }
        ear.hears("mend the parser")
        ear.tell(.ended)
        #expect(chat.feed.draft == "Mend the parser" && !talk.isBusy)
        // One that was pressed as it went begins nothing there.
        chat.phase = .active
        try await Task.sleep(for: .milliseconds(100))
        let (known, knows) = AsyncStream.makeStream(of: Void.self)
        let ear = ear
        talk.begin {
            for await _ in known { break }
            return .ear(ear, language: "en-US")
        } asks: {
        }
        #expect(talk.isBusy)
        chat.phase = .background
        try await chat.until { !talk.isBusy }
        knows.yield()
        try await Task.sleep(for: .milliseconds(100))
        #expect(ear.asked.count == 1 && !talk.isBusy)
        // In front again it listens as ever.
        chat.phase = .active
        try await Task.sleep(for: .milliseconds(100))
        talk.start(ear, "en-US")
        #expect(talk.isBusy && ear.finished == 1)
        talk.drop()
    }

    /// The page of new work, in the chat's window.
    private struct NewWork: View {
        let chat: ScriptedChat
        var body: some View { StartPage().environment(\.scenePhase, chat.phase) }
    }

    @Test func onThePageOfNewWorkNobodyIsHeardInTheBackEither() async throws {
        let chat = try await asking()
        defer { chat.end() }
        try await chat.show(NewWork(chat: chat))
        try await Task.sleep(for: .milliseconds(300))
        let draft = chat.fleet.startDraft
        draft.talk.start(ear, "en-US")
        ear.hears("", "mend the list")
        chat.phase = .background
        try await chat.until { ear.finished == 1 }
        ear.hears("mend the list of orbit")
        ear.tell(.ended)
        #expect(draft.words == "Mend the list of orbit" && !draft.talk.isBusy)
    }

    /// At the desk its tab is closed, or the window of new work is: nobody would be there to stop it.
    @Test func whatOneTalksIntoLetsGoOfTheMicrophoneAsItGoes() async throws {
        let chat = try await asking()
        defer { chat.end() }
        let talk = chat.feed.talk
        talk.start(ear, "en-US")
        ear.hears("", "mend it")
        chat.feed.end()
        #expect(ear.cancelled == 1 && Talk.now == nil && !talk.isBusy && chat.feed.draft == "Mend it")
        #expect(!UIApplication.shared.isIdleTimerDisabled)
        let draft = StartDraft()
        draft.talk.start(ear, "en-US")
        draft.close()
        #expect(ear.cancelled == 2 && Talk.now == nil && !draft.talk.isBusy)
        #expect(!UIApplication.shared.isIdleTimerDisabled)
    }

    /// As over a screen that is watched in another window.
    @Test func theScreenStaysLitForWhoeverElseNeedsIt() {
        let (other, field) = (Field(), Field())
        let talk = Talk(into: field)
        LitScreen.keep(other, true)
        talk.start(ear, "en-US")
        talk.drop()
        #expect(UIApplication.shared.isIdleTimerDisabled)
        talk.start(ear, "en-US")
        LitScreen.keep(other, false)
        #expect(UIApplication.shared.isIdleTimerDisabled)
        talk.drop()
        #expect(!UIApplication.shared.isIdleTimerDisabled)
    }

    /// As where a computer is taken away in another window: whoever has the field lets go of it, and says nothing.
    @Test func aFieldThatIsLetGoOfLetsGoOfTheMicrophone() async throws {
        let field = Field()
        var talk: Talk? = Talk(into: field)
        talk?.start(ear, "en-US")
        ear.hears("", "mend it")
        #expect(UIApplication.shared.isIdleTimerDisabled)
        talk = nil
        for _ in 0..<40 where ear.cancelled == 0 { try await Task.sleep(for: .milliseconds(25)) }
        #expect(ear.cancelled == 1 && Talk.now == nil && field.spoken.text == "Mend it")
        #expect(!UIApplication.shared.isIdleTimerDisabled)
    }

    @Test func aPressAsksFirstWhoHears() async throws {
        let field = Field()
        let talk = Talk(into: field)
        var asked = 0
        // The answer takes its time: the field shows at once that it was pressed.
        talk.begin {
            .asks
        } asks: {
            asked += 1
        }
        #expect(talk.phase == .begins)
        try await Task.sleep(for: .milliseconds(50))
        #expect(asked == 1 && !talk.isBusy && talk.note == nil)
        talk.begin {
            .trouble(.refused)
        } asks: {
        }
        try await Task.sleep(for: .milliseconds(50))
        #expect(talk.note == .trouble(.refused) && !talk.isBusy)
        // Taken back before anybody hears.
        let ear = ear
        talk.begin {
            .ear(ear, language: "tr-TR")
        } asks: {
        }
        talk.drop()
        try await Task.sleep(for: .milliseconds(50))
        #expect(ear.asked.isEmpty && !talk.isBusy)
        talk.begin(names: ["orbit"]) {
            .ear(ear, language: "tr-TR")
        } asks: {
        }
        try await Task.sleep(for: .milliseconds(50))
        #expect(ear.asked == ["tr-TR"] && ear.names == ["orbit"] && talk.language == "tr-TR")
        talk.drop()
    }

    // MARK: What is heard with

    @Test func theLevelIsKeptAsBars() {
        let bars = TalkBars()
        let now = ContinuousClock.now
        #expect(bars.all.count == TalkBars.most && bars.all.allSatisfy { $0 == 0 })
        bars.hear(1, at: now)
        bars.hear(1, at: now + .milliseconds(10))
        // One for each twentieth of a second.
        #expect(bars.all.count { $0 > 0 } == 1)
        bars.hear(.nan, at: now + .seconds(1))
        #expect(bars.all.allSatisfy(\.isFinite) && bars.all.count == TalkBars.most)
        // The noise of the room is no word.
        var level = TalkLevel()
        for _ in 0..<40 { _ = level.of(0.01) }
        #expect(level.of(0.01) < 0.05 && level.of(0.2) > 0.9 && level.of(.infinity) == 0)
    }

    /// The microphone's sound comes to who hears in their form, with nothing of it missing.
    @Test func soundKeepsItsLengthInAnotherForm() throws {
        let own = try #require(AVAudioFormat(standardFormatWithSampleRate: 48_000, channels: 2))
        let theirs = try #require(
            AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16_000, channels: 1, interleaved: true))
        let pieces = SoundPieces(try #require(AVAudioConverter(from: own, to: theirs)), theirs)
        let piece = try #require(AVAudioPCMBuffer(pcmFormat: own, frameCapacity: 2_400))
        piece.frameLength = 2_400
        for channel in 0..<2 {
            let all = try #require(piece.floatChannelData)[channel]
            for at in 0..<2_400 { all[at] = sin(Float(at) / 20) / 2 }
        }
        #expect(abs(SoundPieces.loud(piece) - 0.354) < 0.01)
        var frames = 0
        var loudest: Int16 = 0
        for _ in 0..<20 {
            guard let made = pieces.made(of: piece), let all = made.int16ChannelData?[0] else { continue }
            frames += Int(made.frameLength)
            for at in 0..<Int(made.frameLength) { loudest = max(loudest, all[at]) }
        }
        // A second of it, but for what the converter holds back at its end.
        #expect((15_800...16_000).contains(frames) && loudest > 10_000)
    }

    @Test func theLanguagesOnesPhoneSpeaksComeFirstAndEnglishIsAmongThem() {
        func all(_ app: [String], _ phone: [String], chosen: String = "") -> [String] {
            Ears.languages(chosen, app: app, phone: phone)
        }
        // That of the app, with the country the phone says; each language once.
        #expect(all(["tr"], ["en-TR", "tr-TR"]) == ["tr-TR", "en-TR"])
        #expect(all(["en"], ["tr-TR"]) == ["en-US", "tr-TR"])
        #expect(all(["tr"], ["tr"]) == ["tr-TR", "en-US"])
        #expect(all(["tr"], ["tr-TR", "en-US"], chosen: "en-GB") == ["tr-TR", "en-GB"])
        #expect(all(["tr"], ["tr-TR"], chosen: "de-DE") == ["tr-TR", "de-DE", "en-US"])
        #expect(Ears.name("zz").isEmpty == false)
    }

    // MARK: In a chat

    @Test func whatIsSaidInAChatStandsInItsFieldAndGoesOnceItIsAllThere() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [])
        try await talk.appear()
        #expect(talk.shows("talk") && !talk.shows("talk-stop"))
        talk.feed.talk.start(ear, "en-US")
        ear.tell(.began)
        try await talk.until { talk.shows("talk-stop") && talk.shows("talk-cancel") && talk.shows("talk-language") }
        // The strip stands in the place of what is added and who answers.
        #expect(!talk.shows("chat-attach") && !talk.shows("chat-model") && !talk.shows("talk"))
        ear.hears("", "look at the parser")
        try await talk.until { talk.field?.text == "Look at the parser" }
        // One writes on by hand meanwhile.
        talk.field?.becomeFirstResponder()
        try await talk.until { talk.caret != nil }
        talk.field?.insertText(" today")
        try await talk.until { talk.feed.draft == "Look at the parser today" }
        ear.hears("", "look at the parser first")
        try await talk.until { talk.field?.text == "Look at the parser first today" }
        try await talk.press("chat-send")
        #expect(talk.asked("send").isEmpty && ear.finished == 1)
        ear.hears("look at the parser first,")
        ear.tell(.ended)
        try await talk.until { !talk.asked("send").isEmpty }
        #expect(
            talk.asked("send").count == 1
                && talk.asked("send").first?["text"] as? String == "Look at the parser first, today")
        try await talk.until { talk.field?.text.isEmpty == true && talk.shows("talk") }
    }

    @Test func aSaidAnswerIsTheQuestions() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [["id": "u1", "kind": "user", "text": "Begin."]])
        try await talk.appear()
        _ = try await talk.ask([
            "id": "a1", "kind": "ask", "of": "choose", "title": "Which store?",
            "questions": [
                ["id": "q1", "text": "Which store?", "own": true, "choices": [["id": "c1", "name": "Files"]]]
            ],
        ])
        try await talk.until { talk.feed.taking?.id == "a1" }
        talk.feed.talk.start(ear, "en-US")
        ear.hears("a small database")
        ear.tell(.ended)
        try await talk.until { talk.feed.instead == "A small database" }
        #expect(talk.asked("send").isEmpty)
    }

    /// A chat that asks one, whether to run a command or which store.
    private func asking() async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.begin(with: [["id": "u1", "kind": "user", "text": "Begin."]])
        try await talk.appear()
        return talk
    }
    private let running: [String: Any] = [
        "id": "a1", "of": "allow", "title": "Run this command?", "code": "rm -r build",
        "choices": [["id": "yes", "name": "Allow"], ["id": "no", "name": "Don’t Allow", "no": true]],
    ]
    private func store(_ headers: [String] = ["Store"], notes: Bool = true) -> [String: Any] {
        let questions = headers.enumerated().map { at, header in
            [
                "id": "q\(at)", "title": "Which \(header.lowercased())?", "header": header, "own": true,
                "choices": [["id": "1", "name": "Files"], ["id": "2", "name": "A server"]],
            ] as [String: Any]
        }
        return ["id": "a2", "of": "choose", "title": "Which store?", "questions": questions, "notes": notes]
    }

    /// Begun before the card, they are a message, whether Send was pressed before it came or after.
    @Test(arguments: [false, true]) func whatOneSaysAsACardComesIsNoAnswerToIt(early: Bool) async throws {
        for card in [running, store()] {
            let talk = try await asking()
            defer { talk.end() }
            talk.feed.talk.start(ear, "en-US")
            ear.tell(.began)
            if early { try await talk.press("chat-send") }
            _ = try await talk.ask(card)
            ear.hears("", "also add tests")
            try await talk.until { talk.feed.draft == "Also add tests" }
            #expect(talk.feed.instead == nil)
            if !early { try await talk.press("chat-send") }
            ear.hears("also add tests for it")
            ear.tell(.ended)
            try await talk.until { !talk.asked("send").isEmpty }
            #expect(talk.asked("answer").isEmpty && talk.asks.count == 1)
            #expect(talk.asked("send").first?["text"] as? String == "Also add tests for it")
        }
    }

    /// Said for a card, and sent, they are nothing else once that one went.
    @Test func whatOneSaidForACardThatWentStaysInTheField() async throws {
        let talk = try await asking()
        defer { talk.end() }
        _ = try await talk.ask(running)
        talk.feed.talk.start(ear, "en-US")
        ear.hears("", "only the cache")
        try await talk.until { talk.feed.instead == "Only the cache" }
        try await talk.press("chat-send")
        _ = try await talk.ask(store(), over: "a1", now: "answered")
        ear.hears("only the cache, please")
        ear.tell(.ended)
        try await Task.sleep(for: .milliseconds(100))
        #expect(talk.asked("send").isEmpty && talk.asked("answer").isEmpty && !talk.feed.talk.isBusy)
        #expect(talk.feed.draft == "Only the cache, please" && talk.feed.instead == nil && talk.feed.fieldNote != nil)
    }

    @Test func anAnswerPressedWhileOneTalksHasTheLastWords() async throws {
        let talk = try await asking()
        defer { talk.end() }
        let card = try await talk.ask(store(["Store", "Place"]))
        // Pressed before a word was heard, it goes with what was said; and where that was nothing, it does not.
        #expect(!talk.takes("ask-answer"))
        talk.feed.talk.start(ear, "en-US")
        try await talk.press("ask-answer")
        ear.tell(.ended)
        #expect(talk.feed.given(card).index == 0 && talk.feed.talk.note == .nothing)
        talk.feed.talk.start(ear, "en-US")
        ear.hears("", "a small")
        try await talk.press("ask-answer")
        #expect(ear.finished == 2 && talk.feed.given(card).index == 0)
        // Pressed once is enough.
        try await talk.until { !talk.takes("ask-answer") && !talk.takes("ask-skip") }
        ear.hears("a small database")
        ear.tell(.ended)
        try await talk.until { talk.feed.given(card).index == 1 }
        #expect(talk.feed.given(card).own == ["q0": "A small database"] && talk.feed.draft.isEmpty)
        // With nothing said to it, what was chosen goes all the same.
        talk.feed.choose("2", of: card)
        talk.feed.talk.start(ear, "en-US")
        ear.tell(.began)
        try await talk.press("ask-answer")
        ear.tell(.ended)
        try await talk.until { !talk.asked("answer").isEmpty }
        let given = talk.asked("answer").first?["answers"] as? [String: [String]]
        #expect(given == ["q0": ["A small database"], "q1": ["2"]])
        #expect(talk.asked("send").isEmpty)
    }

    @Test func aNoPressedWhileOneTalksHasTheLastWordsAndGoesToNoOtherCard() async throws {
        let talk = try await asking()
        defer { talk.end() }
        _ = try await talk.ask(running)
        talk.feed.talk.start(ear, "en-US")
        ear.hears("", "only the")
        try await talk.press("ask-deny")
        #expect(talk.asked("answer").isEmpty && ear.finished == 1)
        ear.hears("only the cache")
        ear.tell(.ended)
        try await talk.until { !talk.asked("answer").isEmpty }
        let told = try #require(talk.asked("answer").first)
        #expect(told["choice"] as? String == "no" && told["words"] as? String == "Only the cache")
        try await talk.until { talk.feed.draft.isEmpty && talk.feed.asked == nil }
        // Another card in its place by then is answered with nothing.
        _ = try await talk.ask(running.merging(["id": "a3"]) { $1 })
        talk.feed.talk.start(ear, "en-US")
        ear.hears("", "not that")
        try await talk.press("ask-deny")
        _ = try await talk.ask(running.merging(["id": "a4"]) { $1 }, over: "a3", now: "answered")
        ear.hears("not that one")
        ear.tell(.ended)
        try await Task.sleep(for: .milliseconds(100))
        #expect(talk.asked("answer").count == 1 && talk.asks == ["a4"] && talk.feed.draft == "Not that one")
    }

    /// A choice is there at once. One who talks says more to it, where it takes that, and goes on by
    /// themself; else it is the end of what they said.
    @Test(arguments: [true, false]) func aChoiceMadeWhileOneTalksStands(notes: Bool) async throws {
        let talk = try await asking()
        defer { talk.end() }
        let card = try await talk.ask(store(["Store", "Place"], notes: notes))
        talk.feed.talk.start(ear, "en-US")
        ear.hears("", "it is")
        try await talk.press("ask-choice-1")
        #expect(talk.feed.given(card).chosen == ["q0": ["1"]] && ear.finished == (notes ? 0 : 1))
        ear.hears("it is faster")
        if notes {
            try await Task.sleep(for: .milliseconds(400))
            #expect(talk.feed.given(card).index == 0)
            try await talk.press("ask-answer")
        }
        ear.tell(.ended)
        try await talk.until { talk.feed.given(card).index == 1 }
        #expect(talk.feed.given(card).chosen == ["q0": ["1"]])
        #expect(talk.feed.given(card).own == (notes ? ["q0": "It is faster"] : [:]))
        #expect(talk.feed.draft == (notes ? "" : "It is faster"))
    }

    /// What is said is no line to run, whatever it begins with; and not talked into where one is typed.
    @Test func whatIsSaidIsNeverRun() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.can.append("shell")
        talk.begin(with: [])
        try await talk.appear()
        talk.feed.talk.start(ear, "")
        ear.hears("!")
        ear.tell(.ended)
        #expect(talk.feed.draft == "!" && !talk.feed.isLine)
        talk.feed.write("")
        talk.feed.write("!")
        #expect(talk.feed.isLine)
        try await talk.until { !talk.shows("talk") }
    }

    @Test func whatWasTakenBackIsOfferedAgainOverTheField() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [])
        try await talk.appear()
        talk.feed.talk.start(ear, "en-US")
        ear.hears("look at the parser")
        try await talk.press("talk-cancel")
        try await talk.until { talk.shows("talk-undo") && talk.field?.text.isEmpty == true }
        try await talk.press("talk-undo")
        try await talk.until { talk.field?.text == "Look at the parser" && !talk.shows("talk-note") }
    }

    /// The conversation goes on in another Terminal's view, and what is said late in its own field.
    @Test func whatIsSaidStaysWithItsConversation() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [])
        try await talk.appear()
        talk.feed.talk.start(ear, "en-US")
        ear.hears("", "look at")
        try await talk.leave()
        try await talk.until { ear.finished == 1 }
        ear.hears("look at the parser")
        ear.tell(.ended)
        #expect(talk.feed.draft == "Look at the parser" && !talk.feed.talk.isBusy)
    }

    // MARK: On the page of new work

    @Test func whatIsSaidOnThePageOfNewWorkIsItsWords() {
        let draft = StartDraft()
        draft.write("Mend the list ", for: draft.id)
        draft.talk.start(ear, "en-US", names: [])
        ear.hears("of orbit")
        ear.tell(.ended)
        #expect(draft.words == "Mend the list of orbit" && draft.spoken.selection == 22..<22)
    }
}
