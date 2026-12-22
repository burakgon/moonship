import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// Words over a card of the agent's: those begun under it are its answer, all
/// others are a message of their own that waits. None of either are lost.
@MainActor @Suite(.serialized) struct ChatCardWordsTests {
    private func question(
        _ id: String = "q1", title: String = "Which ring?", own: Bool = true, many: Bool = false, then: Bool = false
    ) -> [String: Any] {
        func one(_ id: String, _ title: String) -> [String: Any] {
            [
                "id": id, "title": title, "own": own, "many": many,
                "choices": [["id": "1", "name": "The first"], ["id": "2", "name": "The second"]],
            ]
        }
        return [
            "id": id, "of": "choose", "title": title,
            "questions": [one("a", title)] + (then ? [one("b", "Which box?")] : []),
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

    // MARK: An answer on its way

    /// The next question comes before the chat said that it took the answer
    /// to the one before, which it told as answered already, or not yet.
    @Test(arguments: ["answered", "open"])
    func whatWasGivenAsAnAnswerIsNotInTheFieldAgainAsTheNextQuestionComes(told: String) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question())
        talk.holds = ["answer"]
        talk.feed.write("The one on the left")
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("answer").isEmpty }
        _ = try await talk.ask(question("q2", title: "Which box?"), over: "q1", now: told)
        try await talk.until { talk.feed.questions.ask == "q2" }
        #expect(talk.feed.draft.isEmpty)
        // Of the next one nothing is undone as the answer is taken.
        try await talk.press("ask-choice-2")
        talk.reply(to: "answer")
        try await talk.until { talk.feed.answering.isEmpty }
        #expect(talk.feed.draft.isEmpty && talk.kept.isEmpty && talk.feed.fieldNote == nil)
        #expect(talk.feed.questions.draft.chosen == ["a": ["2"]])
    }

    @Test(arguments: ["answered", "open"])
    func whatARefusedAnswerSaidIsAMessageOnceTheNextQuestionIsThere(told: String) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question())
        talk.holds = ["answer"]
        talk.feed.write("The one on the left")
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("answer").isEmpty }
        _ = try await talk.ask(question("q2", title: "Which box?"), over: "q1", now: told)
        try await talk.until { talk.feed.questions.ask == "q2" }
        talk.feed.write("The blue one")
        talk.reply(to: "answer", refusing: "MacBook answered it already.")
        try await talk.until { talk.feed.answering.isEmpty }
        try await talk.until { talk.feed.draft == "The blue one\n\nThe one on the left" }
        #expect(talk.kept == talk.feed.draft && talk.feed.fieldNote == QuestionBook.moved)
        // No answer to the next one: a message of its own.
        talk.holds = []
        try await talk.press("chat-send")
        try await talk.until { talk.waiting == ["The blue one\n\nThe one on the left"] }
        #expect(talk.asked("answer").count == 1)
    }

    @Test func whatARefusedAnswerSaidIsInTheFieldWhereSomebodyElseAnsweredFirst() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question())
        talk.holds = ["answer"]
        talk.feed.write("The one on the left")
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("answer").isEmpty }
        talk.withdraw("q1", as: "answered")
        try await talk.until { talk.feed.asked == nil }
        talk.reply(to: "answer", refusing: "MacBook answered it already.")
        try await talk.until { talk.feed.draft == "The one on the left" }
        #expect(talk.kept == "The one on the left" && talk.feed.fieldNote == QuestionBook.moved)
    }

    /// Of several questions the first has words of one's own as all of them
    /// are answered at the desk: with the next question, or without one.
    @Test(arguments: [true, false])
    func wordsForAQuestionAnsweredElsewhereAreInTheField(next: Bool) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question(then: true))
        talk.feed.write("The one on the left")
        try await talk.press("chat-send")
        #expect(talk.feed.draft.isEmpty && talk.asked("answer").isEmpty)
        if next {
            _ = try await talk.ask(question("q2", title: "Which lid?"), over: "q1", now: "answered")
        } else {
            talk.withdraw("q1", as: "answered")
        }
        try await talk.until { talk.feed.draft == "The one on the left" }
        #expect(talk.kept == "The one on the left" && talk.feed.fieldNote == QuestionBook.moved)
    }

    // MARK: It went

    /// A card of two questions, the first of them answered in one's own words.
    private func halfAnswered(follows: Bool = false) async throws -> ScriptedChat {
        let talk = try await ScriptedChat(follows: follows)
        try await talk.appear()
        _ = try await talk.ask(question(then: true))
        talk.feed.write("The one on the left")
        try await talk.press("chat-send")
        #expect(talk.feed.draft.isEmpty && talk.asked("answer").isEmpty)
        return talk
    }

    private func saysItWent(_ talk: ScriptedChat, _ place: SourceLocation = #_sourceLocation) async throws {
        try await talk.until({ talk.feed.draft == "The one on the left" }, place)
        #expect(
            talk.kept == "The one on the left" && talk.feed.fieldNote == QuestionBook.moved, sourceLocation: place)
    }

    /// Another tab is in front as it is answered at the desk, or withdrawn.
    @Test(arguments: ["answered", "gone"])
    func wordsForAQuestionThatWentWhileItsChatWasOutOfSightAreInTheField(told: String) async throws {
        let talk = try await halfAnswered()
        defer { talk.end() }
        try await talk.leave()
        talk.withdraw("q1", as: told)
        try await saysItWent(talk)
        try await talk.appear()
        try await saysItWent(talk)
    }

    @Test func wordsForAQuestionThatWentWhileTheAppWasClosedAreInTheField() async throws {
        let talk = try await halfAnswered()
        defer { talk.end() }
        talk.startAnew()
        talk.withdraw("q1")
        try await talk.reach()
        try await saysItWent(talk)
    }

    @Test func wordsForAQuestionAreInTheFieldAsItsConversationEnds() async throws {
        let talk = try await halfAnswered(follows: true)
        defer { talk.end() }
        talk.feed.followed = { false }
        talk.feed.session.onFailure?(ChatFailure.none)
        try await saysItWent(talk)
        // The Terminal shows, then its chat again, made anew.
        let ended = talk.feed
        talk.host.endTalk(5)
        talk.host.showTalk(5, as: .chat)
        #expect(talk.feed !== ended)
        try await saysItWent(talk)
    }

    @Test func wordsForAQuestionAreInTheFieldAsItsTabIsClosed() async throws {
        let talk = try await halfAnswered()
        defer { talk.end() }
        try await talk.leave()
        try await talk.back(closed: true)
        #expect(talk.host.terminals[5] == nil)
        try await saysItWent(talk)
    }

    /// As where the list of its computer is read from its start, whether or
    /// not its answer was on its way.
    @Test(arguments: [false, true])
    func aQuestionStillAskedIsAsItWasLeftWhereItsChatIsMadeAnew(answering: Bool) async throws {
        let talk = try await halfAnswered()
        defer { talk.end() }
        try await talk.press("ask-choice-2")
        if answering {
            talk.holds = ["answer"]
            try await talk.press("ask-answer")
            try await talk.until { !talk.asked("answer").isEmpty }
        }
        let left = talk.feed.questions.draft
        #expect(left.own == ["a": "The one on the left"] && left.chosen["b"] == ["2"])
        talk.feed.end()
        talk.startAnew()
        try await talk.reach()
        #expect(talk.feed.questions.ask == "q1" && talk.feed.questions.draft == left)
        #expect(talk.feed.draft.isEmpty && talk.kept.isEmpty && talk.feed.fieldNote == nil)
    }

    @Test func wordsForAQuestionThatMadeWayForTheNextAreInTheFieldWhichSaysSo() async throws {
        let talk = try await halfAnswered()
        defer { talk.end() }
        _ = try await talk.ask(question("q2", title: "Which lid?"), over: "q1", now: "gone")
        try await saysItWent(talk)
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
