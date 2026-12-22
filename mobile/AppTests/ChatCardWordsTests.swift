import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// Words over a card of the agent's: those begun under it are its answer, all
/// others are a message of their own that waits. None of either are lost.
@MainActor @Suite(.serialized) struct ChatCardWordsTests {
    private func question(
        _ id: String = "q1", own: Bool = true, many: Bool = false, then: Bool = false
    ) -> [String: Any] {
        func one(_ id: String, _ title: String) -> [String: Any] {
            [
                "id": id, "title": title, "own": own, "many": many,
                "choices": [["id": "1", "name": "The first"], ["id": "2", "name": "The second"]],
            ]
        }
        return [
            "id": id, "of": "choose", "title": "Which ring?",
            "questions": [one("a", "Which ring?")] + (then ? [one("b", "Which box?")] : []),
        ]
    }

    private func approval(_ id: String = "a1") -> [String: Any] {
        [
            "id": id, "of": "allow", "title": "Run make?", "code": "make",
            "choices": [
                ["id": "allow", "name": "Allow", "main": true], ["id": "deny", "name": "Don’t Allow", "no": true],
            ],
        ]
    }

    /// What it was answered, each question's own.
    private func given(_ talk: ScriptedChat) -> [[String: [String]]] {
        talk.asked("answer").map { $0["answers"] as? [String: [String]] ?? [:] }
    }

    // MARK: Begun before the card came

    @Test func aChoiceLeavesWordsWrittenBeforeTheQuestionCame() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.feed.write("Then the box")
        _ = try await talk.ask(question())
        try await talk.press("ask-choice-1")
        #expect(talk.feed.draft == "Then the box")
        try await talk.press("ask-answer")
        try await talk.until { !talk.asked("answer").isEmpty }
        #expect(given(talk) == [["a": ["1"]]])
        #expect(talk.feed.draft == "Then the box" && talk.kept == "Then the box")
    }

    @Test func aMessageBegunBeforeAQuestionWaitsAndIsNoAnswer() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.feed.write("Then the box")
        _ = try await talk.ask(question())
        try await talk.press("chat-send")
        try await talk.until { talk.waiting == ["Then the box"] }
        #expect(talk.asked("send").first?["when"] as? String == "after")
        #expect(talk.asked("answer").isEmpty && talk.feed.asked != nil && talk.feed.draft.isEmpty)
    }

    // MARK: Written under it

    @Test func whatIsWrittenUnderAQuestionIsItsAnswer() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question())
        talk.feed.write("The one on the left")
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("answer").isEmpty }
        #expect(given(talk) == [["a": ["The one on the left"]]])
        #expect(talk.asked("send").isEmpty && talk.feed.draft.isEmpty)
    }

    @Test func whatIsWrittenAfterAChoiceIsTheAnswerInItsPlaceAndGoesWithSeveral() async throws {
        for many in [false, true] {
            let talk = try await ScriptedChat()
            defer { talk.end() }
            try await talk.appear()
            _ = try await talk.ask(question(many: many))
            try await talk.press("ask-choice-1")
            talk.feed.write("The one on the left")
            try await talk.press("ask-answer")
            try await talk.until { !talk.asked("answer").isEmpty }
            #expect(given(talk) == [["a": (many ? ["1"] : []) + ["The one on the left"]]])
        }
    }

    @Test func wordsForOneOfItsQuestionsAreNotTheNextOnes() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question(then: true))
        talk.feed.write("The one on the left")
        try await talk.press("ask-choice-2")
        #expect(talk.feed.draft == "The one on the left")
        try await talk.press("ask-answer")
        // They were not taken, and are a message now.
        try await talk.press("ask-choice-1")
        try await talk.press("ask-answer")
        try await talk.until { !talk.asked("answer").isEmpty }
        #expect(given(talk) == [["a": ["2"], "b": ["1"]]] && talk.feed.draft == "The one on the left")
    }

    @Test func wordsForAQuestionGoOnAsItIsAskedUnderAnotherId() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question())
        talk.feed.write("The one on")
        talk.withdraw("q1")
        _ = try await talk.ask(question("q2"))
        talk.feed.write("The one on the left")
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("answer").isEmpty }
        #expect(
            talk.asked("answer").first?["ask"] as? String == "q2" && given(talk) == [["a": ["The one on the left"]]])
    }

    @Test func theWordsOfARefusedAnswerAreInTheFieldAgain() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question())
        talk.refuses["answer"] = "There is an unsent answer in the Terminal."
        talk.feed.write("The one on the left")
        try await talk.press("chat-send")
        try await talk.until { talk.feed.refused["q1"] != nil }
        try await talk.until { talk.feed.draft == "The one on the left" }
        // As its answer: sent once more, they are taken.
        talk.refuses = [:]
        try await talk.press("chat-send")
        try await talk.until { talk.asks.isEmpty }
        #expect(given(talk).last == ["a": ["The one on the left"]] && talk.asked("send").isEmpty)
    }

    // MARK: No words of its own

    @Test func notesPutInTheFieldUnderAQuestionAreAMessage() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question())
        #expect(await talk.host.hand("Line 4: rename it.", to: talk.terminal) {})
        try await talk.press("chat-send")
        try await talk.until { talk.waiting == ["Line 4: rename it."] }
        #expect(talk.asked("answer").isEmpty && talk.feed.asked != nil)
    }

    @Test func aQuestionThatTakesNoWordsGetsNone() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question(own: false))
        talk.feed.write("Then the box")
        try await talk.press("chat-send")
        try await talk.until { talk.waiting == ["Then the box"] }
        #expect(talk.asked("answer").isEmpty)
    }

    @Test func wordsForAQuestionThatWentAreNotTheNextCardsAnswer() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question())
        talk.feed.write("The one on the left")
        talk.withdraw("q1")
        _ = try await talk.ask(approval())
        try await talk.press("chat-send")
        try await talk.until { talk.waiting == ["The one on the left"] }
        #expect(talk.asked("answer").isEmpty && talk.feed.asked?.id == "a1")
    }
}
