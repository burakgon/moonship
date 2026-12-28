import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What a chat's field takes for words, for a line to run and for a file, what it says while it is
/// empty, and that no press beside it counts that was meant for what stood there before.
@MainActor @Suite(.serialized) struct ChatFieldTests {
    private final class Here {}

    @Test func aLongPasteIsAFileBesideTheWordsAndTurnsBackIntoThem() async throws {
        #expect(["", "a", "a\nb", "a\nb\n"].map { ChatPasted.count($0.utf8) } == [1, 1, 2, 2])
        let log = (1...41).map { "line \($0)" }.joined(separator: "\n")
        #expect(ChatPasted.isLong(log) && !ChatPasted.isLong(log.replacing("\nline 41", with: "")))
        #expect([5_000, 5_001].map { ChatPasted.isLong(String(repeating: "a", count: $0)) } == [false, true])
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let feed = talk.feed
        feed.write("Why? ")
        feed.change(to: "Why? " + log)
        #expect(feed.draft == "Why? ")
        let file = try #require(feed.attached.first)
        #expect(file.name == "Pasted text.txt" && file.lines == 41 && file.bytes == Data(log.utf8))
        try await talk.until { talk.reads(ChatPasted.title(41)) }
        feed.intoWords(file)
        #expect(feed.attached.isEmpty && feed.draft == "Why?\n" + log)
    }

    @Test func anEmptyFieldSaysWhatItTakesAsFarAsThatHasRoom() throws {
        // The tests' own bundle has no table.
        let english = Bundle(for: Here.self)
        let turkish = try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init))
        #expect(
            ChatFeed.asks(lines: true, bundle: english) == [
                "Ask anything · @ files · / commands · ! run a line", "Ask anything · @ files · / commands",
                "Ask anything · @ files", "Ask anything",
            ])
        #expect(ChatFeed.asks(lines: false, bundle: turkish).first == "İstediğinizi yazın · @ dosya · / komut")
    }

    @Test func aLineBegunByHandIsRunAndStandsInTheFieldAgainWhereItIsRefused() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.can.append("shell")
        talk.plan([:])
        try await talk.appear()
        let feed = talk.feed
        try await talk.until { feed.runsLines }
        // The keyboard made one dash of two.
        for words in ["!", "!make —all"] { feed.write(words) }
        #expect(feed.isLine)
        try await talk.press("chat-send")
        try await talk.until { talk.asked("shell").count == 1 }
        #expect(talk.asked("shell").first?["command"] as? String == "make --all" && feed.draft.isEmpty)
        talk.refuses["shell"] = "The command did not start (no such folder)."
        for words in ["!", "!make"] { feed.write(words) }
        try await talk.press("chat-send")
        try await talk.until { feed.problemWithSend != nil }
        #expect(feed.draft == "!make" && feed.isLine)
        // Pasted it is a message, whatever it begins with.
        for words in ["", "!make"] { feed.write(words) }
        #expect(!feed.isLine)
        try await talk.press("chat-send")
        try await talk.until { talk.asked("send").count == 1 }
        #expect(talk.asked("shell").count == 2)
    }

    @Test func aPressMeantForWhatStoodThereDoesNothingAndAStopIsARingUntilItCanEndTheAgent() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        ChatFeed.turning = .milliseconds(700)
        talk.working = true
        talk.plan([:])
        try await talk.press("chat-stop")
        #expect(talk.asked("stop").isEmpty)
        try await Task.sleep(for: .milliseconds(800))
        try await talk.press("chat-stop")
        try await talk.until { talk.asked("stop").count == 1 && talk.shows("chat-stopping") }
        talk.plan(["phase": "stopping"])
        try await Task.sleep(for: .milliseconds(800))
        #expect(talk.shows("chat-stopping") && !talk.shows("chat-stop"))
        talk.can.append("hard")
        talk.plan(["phase": "stopping"])
        try await talk.until { talk.label("chat-stop") == String(localized: "End \("Claude Code")") }
        try await talk.press("chat-stop")
        try await talk.until { talk.asked("stop").count == 2 }
        #expect(talk.asked("stop").map { $0["hard"] as? Bool } == [nil, true])
    }

    @Test func whatWaitsForTheConnectionSaysForWhomAndCanBeChangedOrTakenBack() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let feed = talk.feed
        talk.lose()
        feed.write("Draw the ring")
        try await talk.press("chat-send")
        try await talk.until {
            talk.shows("chat-outbox-menu") && talk.reads(String(localized: "Goes when \(talk.host.profile.name) is back"))
        }
        feed.edit(try #require(feed.outbox.first))
        try await talk.until { feed.outbox.isEmpty && feed.draft == "Draw the ring" }
        try await talk.press("chat-send")
        feed.takeOut(try #require(feed.outbox.first))
        #expect(feed.outbox.isEmpty && feed.draft.isEmpty)
        feed.undoTaken()
        #expect(feed.outbox.map(\.text) == ["Draw the ring"])
        feed.takeOut(try #require(feed.outbox.first))
        try await talk.reach()
        try await Task.sleep(for: .milliseconds(200))
        #expect(talk.asked("send").isEmpty)
    }

    @Test func aCardNamesItsQuestionsAndAChoiceShowsWhatItWouldLookLike() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let looks = ["┌──┐\n│  │", "```\n\n[ring]  \n\t[lid]\n\n```"].enumerated().map { at, look in
            ["id": "\(at)", "name": "Layout \(at)", "preview": look]
        }
        let questions = ["Layout", "Colours"].enumerated().map { at, about in
            ["id": "\(at)", "title": "Which?", "header": about, "choices": looks] as [String: Any]
        }
        let card = try await talk.ask(["id": "q1", "of": "choose", "questions": questions])
        try await talk.until { talk.label("ask-step-0") == "Layout" && talk.label("ask-step-1") == "Colours" }
        #expect(ChatPreview("```\n\n[ring]  \n\t[lid]\n\n```").lines == ["[ring]", "    [lid]"])
        // A look at it chooses nothing, and a choice leaves room for a look at the others.
        try await talk.press("ask-look-1")
        #expect(talk.feed.sheet == .choice(.init(ask: "q1", choice: "1")) && talk.feed.given(card).chosen.isEmpty)
        talk.feed.sheet = nil
        talk.feed.choose("1", of: card)
        try await Task.sleep(for: .milliseconds(500))
        #expect(talk.feed.given(card).index == 0)
        _ = try await talk.ask([
            "id": "a1", "of": "approval", "title": "Run make?", "ways": [["id": "yes", "name": "Allow"]],
        ])
        #expect(talk.feed.cards == String(localized: "\(1) of \(2)"))
    }

    @Test func whatAPartOfMoonshipSentIsNoBubbleAndHasNoNoteOverIt() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [
            ["id": "u1-task", "kind": "note", "text": "Pull requests sent this."],
            ["id": "u1", "kind": "user", "by": "Pull requests", "text": "**The checks failed.**\n\n- lint\n- tests\n- docs\n- size"],
            ["id": "u2", "kind": "user", "text": "Draw the ring"],
        ])
        try await talk.appear()
        try await talk.until { talk.shows("chat-given") && talk.shows("chat-said-whole") }
        #expect(!talk.reads("Pull requests sent this.") && !talk.reads("You said, **The checks failed.**"))
        #expect(ChatCount.nearlyFull(used: 812_000, of: 1_000_000) != nil && ChatCount.nearlyFull(used: 79, of: 100) == nil)
    }

    @Test func whatStandsInTheTerminalsPromptGoesOnInTheField() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        talk.plan(["unsent": ["text": "and then\nthe tests", "take": true]])
        try await talk.appear()
        let feed = talk.feed
        try await talk.until { talk.shows("chat-unsent-move") }
        #expect(feed.unsentThere?.line == String(localized: "Unsent in the Terminal: “\("and then the tests")”"))
        feed.write("Mend it\n")
        try await talk.press("chat-unsent-move")
        try await talk.until { talk.asked("take").count == 1 && !talk.shows("chat-unsent-move") }
        #expect(feed.draft == "Mend it\nand then\nthe tests")
        #expect(talk.asked("take").first?["text"] as? String == "and then\nthe tests")
        // Known from its screen alone, the words are there still: it is shown.
        #expect(ChatUnsentThere(ChatValue(["text": "and"]))?.takes == false && ChatUnsentThere(ChatValue(["text": " \n"])) == nil)
        // What Claude Code proposes stands in the field once that is pressed, and only where it is empty.
        talk.plan(["proposes": "run the tests"])
        try await talk.until { feed.state?["proposes"] != nil }
        #expect(!talk.shows("chat-proposed"))
        feed.write("")
        try await talk.press("chat-proposed")
        #expect(feed.draft == "run the tests" && talk.asked("send").isEmpty)
        try await talk.until { !talk.shows("chat-proposed") }
    }
}
