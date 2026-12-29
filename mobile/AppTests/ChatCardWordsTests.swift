import Foundation
import SwiftUI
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

    private let waits = "It waits its turn: it goes once the question above is answered."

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
        // The field says so until the question is answered.
        #expect(talk.feed.fieldNote == waits)
        talk.withdraw("q1", as: "answered")
        try await talk.until { talk.feed.asked == nil }
        #expect(talk.feed.fieldNote == nil)
    }

    // MARK: Written under it

    @Test func whatTheFieldAsksForStandsInItsLineAfterATurn() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question())
        let window = try #require(talk.field?.window)
        window.frame = CGRect(x: 0, y: 0, width: 300, height: 700)
        try await Task.sleep(for: .milliseconds(600))
        _ = try #require(talk.field).drawn()
        window.frame = CGRect(x: 0, y: 0, width: 800, height: 400)
        try await Task.sleep(for: .milliseconds(600))
        let field = try #require(talk.field)
        let words = try field.drawn()
        #expect(abs(words.midY - field.bounds.height / 2) < 5, "\(words) in \(field.bounds)")
    }

    @Test func aFieldTooNarrowForTheQuestionAsksInFewerWords() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question())
        let font = UIFont.systemFont(ofSize: ChatType.text)
        let wide = talk.feed.wanted.map { $0.size(withAttributes: [.font: font]).width }
        try #require(wide.count == 2)
        // It has room for the shorter words: beside what stands there, and where that leaves too
        // little for them, over it.
        let window = try #require(talk.field?.window)
        for _ in 0..<2 {
            let beside = window.bounds.width - (try #require(talk.field)).bounds.width
            window.frame = CGRect(x: 0, y: 0, width: beside + wide[1] + 20, height: 800)
            try await Task.sleep(for: .milliseconds(600))
        }
        let field = try #require(talk.field)
        let room = field.bounds.width
        try #require(wide[0] > room && wide[1] < room, "\(wide) in \(room)")
        let words = try field.drawn()
        #expect(abs(words.width - wide[1]) < 6, "\(words) for \(wide)")
    }

    /// The line over a turn that was stopped is a button only where a press
    /// opens something; else it is words, without the sign of one.
    @Test func howATurnEndedIsPressedOnlyWhereItOpensSomething() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [
            ["id": "t1", "kind": "turn", "began": 0, "ms": 4000, "end": "stopped"],
            ["id": "x1", "kind": "text", "turn": "t1", "text": "Half an ans"],
            ["id": "t2", "kind": "turn", "began": 0, "ms": 9000, "end": "stopped"],
            ["id": "s2", "kind": "step", "turn": "t2", "verb": "run", "title": "Ran", "what": "make", "state": "done"],
            ["id": "x2", "kind": "text", "turn": "t2", "text": "Half another"],
        ])
        try await talk.appear()
        func head(_ ms: Int, steps: Int) -> String { ChatTime.worked(ms, end: "stopped", steps: steps) }
        try await talk.until { talk.reads(head(4000, steps: 0)) && talk.reads(head(9000, steps: 1)) }
        #expect(!talk.isButton(head(4000, steps: 0)) && talk.isButton(head(9000, steps: 1)))
        let (words, pressed) = (talk.frame(saying: head(4000, steps: 0)), talk.frame(saying: head(9000, steps: 1)))
        let font = UIFont.systemFont(ofSize: ChatType.line)
        func wide(_ words: String) -> CGFloat { words.size(withAttributes: [.font: font]).width }
        // No wider than its words; the other has its sign after them.
        #expect(try #require(words).width < wide(head(4000, steps: 0)) + 6)
        #expect(try #require(pressed).width > wide(head(9000, steps: 1)) + 6)
    }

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
        try await talk.until { talk.feed.questions.draft.index == 1 }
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

    // MARK: What is allowed

    /// The card says which file a change is made to and shows its every line,
    /// also one that looks like the head of a file, and counts them.
    @Test func aChangeStandsOnItsCardToTheLastLine() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let diff = "--- a/.zshrc\n+++ b/.zshrc\n@@ -1,3 +1,3 @@\n so\n--- keep the old\n+++ drop the old\n on\n"
        let more = ["title": "Make this edit?", "what": "Update notes.md", "code": diff, "diff": diff]
        _ = try await talk.ask(approval().merging(more) { $1 })
        try await talk.until { talk.shows("ask-allow") }
        for words in [".zshrc", "-- keep the old", "++ drop the old", "+1 −1"] {
            #expect(talk.reads(words), "\(words)")
        }
    }

    // MARK: A press meant for what stood there

    /// As the second tap of a double one on the card before it.
    @Test func aPressInTheMomentACardComesIsNotForIt() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(approval())
        let stood = try await talk.pressEarly("ask-allow")
        try await Task.sleep(for: .milliseconds(100))
        #expect(stood || talk.asked("answer").isEmpty)
        try await talk.press("ask-deny")
        try await talk.until { talk.asked("answer").contains { $0["choice"] as? String == "deny" } }
    }

    /// Skip stands where it stood for the question before.
    @Test func aDoubleTapOnSkipPassesOverOneQuestion() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(question(then: true))
        try await talk.press("ask-skip")
        let stood = try await talk.pressEarly("ask-skip")
        try await Task.sleep(for: .milliseconds(100))
        #expect(stood || talk.asked("answer").isEmpty)
        if stood { return }
        try await talk.press("ask-choice-1")
        try await talk.press("ask-answer")
        try await talk.until { !talk.asked("answer").isEmpty }
        #expect(given(talk) == [["a": [], "b": ["1"]]])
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

    // MARK: A command

    /// A chat in sight that asks this. Its agent has a command, "/bench".
    private func asks(_ card: [String: Any]) async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.answers["commands"] = #""commands":[{"name":"/bench","about":"Measures it"}]"#
        talk.can.append("compact")
        try await talk.appear()
        _ = try await talk.ask(card)
        return talk
    }

    /// Writes it letter by letter or at once, until the agent's commands are
    /// known.
    private func write(_ words: String, pasted: Bool = false, in talk: ScriptedChat) async throws {
        talk.feed.write(pasted ? words : "/")
        try await talk.until { !talk.asked("commands").isEmpty }
        try await Task.sleep(for: .milliseconds(50))
        talk.feed.write(words)
    }

    /// One of the agent's own is no reason for a no.
    @Test(arguments: [false, true])
    func aCommandOfTheAgentWrittenUnderAnApprovalIsAMessageThatWaits(pasted: Bool) async throws {
        let talk = try await asks(approval())
        defer { talk.end() }
        try await write("/bench the idle one", pasted: pasted, in: talk)
        try await talk.press("chat-send")
        try await talk.until { talk.waiting == ["/bench the idle one"] }
        #expect(talk.asked("send").first?["when"] as? String == "after")
        #expect(talk.asked("answer").isEmpty && talk.feed.asked?.id == "a1" && talk.feed.draft.isEmpty)
        #expect(talk.feed.fieldNote == waits)
        // What is written next is for the card.
        talk.feed.write("Run the tests first")
        #expect(talk.feed.fieldNote == nil)
        try await talk.press("ask-deny")
        try await talk.until { !talk.asked("answer").isEmpty }
        #expect(talk.asked("answer").first?["words"] as? String == "Run the tests first")
    }

    /// Which ones it has is asked as the first "/" is written. One that is
    /// sent before the answer came, or where none comes, is none either: a
    /// busy computer, or one far away, is slower than a finger.
    @Test(arguments: [false, true])
    func aCommandSentBeforeTheAgentsOwnAreKnownIsNoAnswerToAnApproval(refused: Bool) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        if refused { talk.refuses["commands"] = "It is busy." } else { talk.holds = ["commands"] }
        try await talk.appear()
        _ = try await talk.ask(approval())
        try await write("/bench the idle one", in: talk)
        try await talk.press("chat-send")
        try await talk.until { talk.waiting == ["/bench the idle one"] }
        #expect(talk.asked("answer").isEmpty && talk.feed.asked?.id == "a1" && talk.feed.draft.isEmpty)
        #expect(talk.feed.fieldNote == waits)
    }

    /// Nor does the no take one along, Moonship's or the agent's.
    @Test(arguments: ["/bench the idle one", "/compact the API notes"])
    func aCommandStaysInTheFieldAsWhatStandsOverItIsNotAllowed(command: String) async throws {
        let talk = try await asks(approval())
        defer { talk.end() }
        try await write(command, in: talk)
        try await talk.press("ask-deny")
        try await talk.until { !talk.asked("answer").isEmpty }
        let answer = try #require(talk.asked("answer").first)
        #expect(answer["choice"] as? String == "deny" && answer["words"] == nil)
        #expect(talk.feed.draft == command)
    }

    /// Only a name the agent has makes one.
    @Test(arguments: ["/brench the idle one", "/usr/local is full", "Not before /bench"])
    func whatOnlyLooksLikeACommandIsTheNo(words: String) async throws {
        let talk = try await asks(approval())
        defer { talk.end() }
        try await write(words, in: talk)
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("answer").isEmpty && talk.feed.draft.isEmpty }
        let answer = try #require(talk.asked("answer").first)
        #expect(answer["choice"] as? String == "deny" && answer["words"] as? String == words)
        #expect(talk.asked("send").isEmpty && talk.feed.fieldNote == nil)
    }

    /// A question may ask for one.
    @Test func aCommandOfTheAgentIsAnAnswerToAQuestion() async throws {
        let talk = try await asks(question())
        defer { talk.end() }
        try await write("/bench", in: talk)
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("answer").isEmpty }
        #expect(given(talk) == [["a": ["/bench"]]] && talk.asked("send").isEmpty)
    }

    /// Not taken after all, it is where it was written, and does not wait.
    @Test func aMessageRefusedBehindACardIsNotSaidToWait() async throws {
        let talk = try await asks(approval())
        defer { talk.end() }
        talk.refuses["send"] = "The queue is full."
        try await write("/bench the idle one", in: talk)
        try await talk.press("chat-send")
        try await talk.until { talk.feed.draft == "/bench the idle one" }
        #expect(talk.feed.problemWithSend == "The queue is full." && talk.feed.fieldNote == nil)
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

    /// Whether a folder was trusted or not, the answer leaves its line, with who
    /// gave it: the same as in the window and on Android.
    @Test(arguments: ["yes", "no"])
    func theAnswerToAQuestionOfTrustLeavesItsLine(_ choice: String) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask([
            "id": "t1", "of": "allow", "trust": true, "title": "Do you trust this folder?", "what": "/work/shop",
            "choices": [
                ["id": "yes", "name": "Trust and Go On", "main": true],
                ["id": "no", "name": "Don’t Trust", "no": true],
            ],
        ])
        talk.withdraw("t1", as: "answered", ["by": "MacBook", "choice": choice])
        try await talk.until { talk.shows("ask-line-t1") }
        let said = choice == "yes" ? String(localized: "Trusted \("shop")") : String(localized: "Not trusted: \("shop")")
        #expect(talk.reads(said + " · MacBook"))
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
