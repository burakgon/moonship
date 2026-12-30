import Foundation
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// Several questions on one card, each a press away with what was answered; a note beside a choice,
/// and files with an answer: none of it is lost, sent twice, or given for another question.
@MainActor @Suite(.serialized) struct ChatAskMoreTests {
    private func card(_ id: String = "q1", _ about: [String?] = ["Ring"], more: [String: Any] = ["notes": true])
        -> [String: Any]
    {
        let names = ["a", "b", "c", "d"]
        let questions = about.enumerated().map { at, header in
            [
                "id": names[at], "title": "Which \(header?.lowercased() ?? "lid")?", "own": true,
                "choices": [["id": "1", "name": "**Gold** (Recommended)"], ["id": "2", "name": "Silver"]],
            ].merging(header.map { ["header": $0] } ?? [:]) { $1 } as [String: Any]
        }
        return ["id": id, "of": "choose", "title": questions[0]["title"] ?? "", "questions": questions].merging(more) {
            $1
        }
    }

    private func file(_ name: String, _ bytes: Int = 3) -> Moonship.Attachment {
        Moonship.Attachment(bytes: Data(repeating: UInt8(name.utf8.count), count: bytes), name: name)
    }

    /// What it was answered: each question's own, its note, and the names of its files.
    private func given(_ talk: ScriptedChat) -> [(
        answers: [String: [String]], notes: [String: String], files: [String: [String]]
    )] {
        talk.asked("answer").map { line in
            (
                line["answers"] as? [String: [String]] ?? [:], line["notes"] as? [String: String] ?? [:],
                (line["files"] as? [String: [String]] ?? [:]).mapValues { $0.map { talk.named[$0] ?? $0 } }
            )
        }
    }

    // MARK: Several questions

    @Test func eachStepSaysWhatWasAnsweredAndLeadsToItsQuestion() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let card = try await talk.ask(card("q1", ["Ring", nil, "Box"]))
        let feed = talk.feed
        try await talk.until { talk.shows("ask-step-2") }
        #expect(
            talk.label("ask-step-0") == "Ring" && talk.label("ask-step-1") == "2" && talk.label("ask-step-2") == "Box")
        // Any of them, also one that was not there yet.
        try await talk.press("ask-step-2")
        #expect(feed.given(card).index == 2)
        feed.write("The tin\none")
        try await talk.press("ask-answer")
        // On to the next that has no answer, and round again.
        #expect(feed.given(card).index == 0 && talk.label("ask-answer") == String(localized: "Next"))
        feed.choose("1", of: card)
        try await talk.until { feed.given(card).index == 1 }
        let steps = ChatAskSteps.of(card, feed.given(card), field: ("Of wood", 2))
        #expect(
            steps == [
                .init(name: "Ring", answer: "Gold"),
                .init(name: "2", answer: "Of wood, " + String(localized: "\(2) files")),
                .init(name: "Box", answer: "The tin one"),
            ])
        // None is left after this one: it is said, and nothing goes on by itself.
        try await talk.until { talk.label("ask-answer") == String(localized: "Answer") }
        feed.choose("2", of: card)
        try await Task.sleep(for: .milliseconds(400))
        #expect(talk.asked("answer").isEmpty && feed.given(card).index == 1)
        // Another answer to one before, and all go at once.
        try await talk.press("ask-step-0")
        #expect(talk.label("ask-answer") == String(localized: "Answer"))
        try await talk.press("ask-choice-2")
        try await talk.press("ask-answer")
        try await talk.until { !talk.asked("answer").isEmpty }
        #expect(given(talk).map(\.answers) == [["a": ["2"], "b": ["2"], "c": ["The tin\none"]]])
    }

    @Test func oneThatWasPassedOverIsNotComeBackToByItself() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let card = try await talk.ask(card("q1", ["Ring", "Lid", "Box"]))
        let feed = talk.feed
        try await talk.press("ask-skip")
        #expect(feed.given(card).index == 1 && ChatAskSteps.of(card, feed.given(card), field: (nil, 0))[0].skipped)
        try await talk.press("ask-step-2")
        feed.choose("1", of: card)
        try await talk.until { feed.given(card).index == 1 }
        try await talk.until { talk.label("ask-answer") == String(localized: "Answer") }
        // Answered after all, it was not passed over.
        try await talk.press("ask-step-0")
        try await talk.press("ask-choice-2")
        #expect(feed.questions.draft.skipped.isEmpty)
        try await talk.until { feed.given(card).index == 1 }
        try await talk.press("ask-skip")
        try await talk.until { !talk.asked("answer").isEmpty }
        #expect(given(talk).map(\.answers) == [["a": ["2"], "b": [], "c": ["1"]]])
    }

    // MARK: A note

    @Test func wordsWrittenAfterAChoiceAreItsNote() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(card())
        #expect(talk.feed.wanted.first == String(localized: "Or answer in your own words"))
        try await talk.press("ask-choice-1")
        #expect(talk.feed.wanted.first == String(localized: "Add a note to your choice"))
        talk.feed.write("A deep one")
        #expect(talk.feed.questions.draft.chosen == ["a": ["1"]])
        try await talk.press("ask-answer")
        try await talk.until { talk.asks.isEmpty }
        let told = try #require(given(talk).first)
        #expect(told.answers == ["a": ["1"]] && told.notes == ["a": "A deep one"] && told.files.isEmpty)
        #expect(talk.feed.draft.isEmpty && talk.asked("send").isEmpty)
        // What was decided says both.
        let item = try #require(talk.feed.items.first { $0.id == "q1" })
        let line = ChatAsk.given(item, said: nil, me: "x", device: "iPhone")
        #expect(line[0].answer.map(\.text).joined() == "Gold (Recommended) · “A deep one”")
    }

    @Test func aChoicePressedAfterWordsLeavesThemAsItsNoteAndPressedAgainTheyAreTheAnswer() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let card = try await talk.ask(card())
        talk.feed.write("A deep one")
        try await talk.press("ask-choice-2")
        #expect(talk.feed.draft == "A deep one" && talk.feed.instead == "A deep one")
        // The second tap of a double one is no word against the first.
        ChatFeed.turning = .seconds(60)
        defer { ChatFeed.turning = .zero }
        try await talk.press("ask-choice-2")
        #expect(talk.feed.given(card).chosen == ["a": ["2"]])
        ChatFeed.turning = .zero
        try await talk.press("ask-choice-2")
        #expect(talk.feed.given(card).chosen == ["a": []])
        try await talk.press("ask-answer")
        try await talk.until { talk.asks.isEmpty }
        #expect(given(talk).first?.answers == ["a": ["A deep one"]] && given(talk).first?.notes == [:])
    }

    /// Of several answers words of one's own are one more, also where a note is taken.
    @Test func wordsForAQuestionOfSeveralAnswersAreOneOfThem() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        var asked = card()
        var questions = try #require(asked["questions"] as? [[String: Any]])
        questions[0]["many"] = true
        asked["questions"] = questions
        _ = try await talk.ask(asked)
        try await talk.press("ask-choice-1")
        #expect(talk.feed.wanted.first == String(localized: "Or answer in your own words"))
        talk.feed.write("And tin")
        try await talk.press("ask-answer")
        try await talk.until { talk.asks.isEmpty }
        #expect(given(talk).first?.answers == ["a": ["1", "And tin"]] && given(talk).first?.notes == [:])
    }

    // MARK: Files

    @Test func filesGoWithTheQuestionTheyWereChosenForAndAloneAreAnAnswer() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let card = try await talk.ask(card("q1", ["Ring", "Box"]))
        let feed = talk.feed
        #expect(!talk.takes("ask-answer"))
        feed.target().add(file("ring.png"))
        feed.write("As here")
        try await talk.press("ask-answer")
        // The next question has a field of its own.
        #expect(feed.given(card).index == 1 && feed.attached.isEmpty && feed.draft.isEmpty)
        feed.target().add(file("box.log"))
        #expect(feed.answers(card))
        // One picked for this question that is read once the person looks at the other goes to its own.
        let late = feed.target()
        try await talk.press("ask-back")
        #expect(feed.attached.map(\.name) == ["ring.png"] && feed.draft == "As here" && feed.instead == "As here")
        late.add(file("late.png"))
        #expect(feed.attached.map(\.name) == ["ring.png"])
        try await talk.press("ask-answer")
        try await talk.until { talk.asks.isEmpty }
        let told = try #require(given(talk).first)
        #expect(told.answers == ["a": ["As here"], "b": []])
        #expect(told.files == ["a": ["ring.png"], "b": ["box.log", "late.png"]])
        #expect(talk.asked("file").count == 3 && talk.asked("send").isEmpty)
        // Once it hears that they were taken, the phone has nothing of them left.
        try await talk.until { feed.writing.answers.isEmpty }
        #expect(feed.attached.isEmpty && feed.draft.isEmpty)
        let item = try #require(feed.items.first { $0.id == "q1" })
        let lines = ChatAsk.given(item, said: nil, me: "x", device: "iPhone").map { $0.answer.map(\.text).joined() }
        #expect(lines == ["As here · ring.png", "box.log · late.png"])
    }

    @Test func anAnswerTakesTenFilesAndTheSameOneOnce() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(card("q1", ["Ring", "Box"]))
        let picked = talk.feed.target()
        for _ in 0..<2 { picked.add(file("0.png")) }
        #expect(talk.feed.attached.count == 1)
        for at in 1...12 { picked.add(file("\(at).png", at)) }
        #expect(talk.feed.attached.count == 10 && talk.feed.attached.last?.name == "9.png")
        #expect(talk.feed.problemWithSend == String(localized: "An answer takes up to \(10) files."))
        // The other question has its own ten.
        try await talk.press("ask-step-1")
        talk.feed.target().add(file("11.png"))
        #expect(talk.feed.attached.map(\.name) == ["11.png"])
    }

    @Test func aRefusedAnswerGivesItsNoteAndItsFilesBackAndNothingIsTakenTwice() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(card())
        talk.refuses["answer"] = "There is an unsent answer in the Terminal."
        try await talk.press("ask-choice-1")
        talk.feed.target().add(file("ring.png"))
        talk.feed.write("A deep one")
        try await talk.press("ask-answer")
        try await talk.until { talk.feed.refused["q1"] != nil }
        try await talk.until { talk.feed.draft == "A deep one" && talk.feed.attached.map(\.name) == ["ring.png"] }
        #expect(talk.feed.questions.draft.chosen == ["a": ["1"]] && talk.feed.filesForCard.count == 1)
        talk.refuses = [:]
        try await talk.press("ask-answer")
        try await talk.until { talk.asks.isEmpty }
        let told = try #require(given(talk).last)
        #expect(told.answers == ["a": ["1"]] && told.notes == ["a": "A deep one"] && told.files == ["a": ["ring.png"]])
        // The same file, under the same key: the computer holds it once.
        #expect(Set(talk.asked("file").compactMap { $0["key"] as? String }).count == 1 && talk.files.count == 1)
        // The computer has the answer a moment before the phone knows.
        try await talk.until { talk.feed.attached.isEmpty && talk.feed.writing.answers.isEmpty }
    }

    @Test func aQuestionThatGoesLeavesWordsAndFilesInTheFieldAsAMessage() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let card = try await talk.ask(card("q1", ["Ring", "Box"]))
        talk.feed.write("As here")
        talk.feed.target().add(file("ring.png"))
        try await talk.press("ask-step-1")
        talk.feed.target().add(file("box.log"))
        #expect(talk.feed.given(card).files.count == 1)
        talk.withdraw("q1")
        try await talk.until { talk.feed.asked == nil && talk.feed.attached.count == 2 }
        #expect(talk.feed.draft == "As here" && talk.feed.writing.answers.isEmpty)
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("send").isEmpty }
        #expect(talk.asked("answer").isEmpty && (talk.asked("send").first?["files"] as? [Any])?.count == 2)
    }

    @Test func askedAgainUnderAnotherIdItHasItsFilesBack() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(card("q1", ["Ring", "Box"]))
        talk.feed.target().add(file("ring.png"))
        try await talk.press("ask-step-1")
        talk.withdraw("q1")
        try await talk.until { talk.feed.attached.count == 1 }
        let again = try await talk.ask(card("q2", ["Ring", "Box"]))
        try await talk.until { talk.feed.questions.ask == "q2" }
        #expect(talk.feed.attached.isEmpty && talk.feed.given(again).files["a"]?.count == 1)
        try await talk.press("ask-step-0")
        #expect(talk.feed.attached.map(\.name) == ["ring.png"] && talk.feed.filesForCard.count == 1)
    }

    @Test func whatWasGivenSoFarIsThereAfterTheAppClosed() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let asked = card("q1", ["Ring", "Box"])
        _ = try await talk.ask(asked)
        try await talk.press("ask-choice-1")
        try await talk.until { talk.feed.questions.draft.index == 1 }
        try await talk.press("ask-step-0")
        talk.feed.write("A deep one")
        talk.feed.target().add(file("ring.png"))
        try await talk.press("ask-step-1")
        talk.startAnew()
        try await talk.reach()
        try await talk.appear()
        try await talk.until { talk.feed.asked != nil }
        try await talk.press("ask-step-0")
        #expect(talk.feed.draft == "A deep one" && talk.feed.attached.map(\.name) == ["ring.png"])
        try await talk.press("ask-step-1")
        try await talk.press("ask-choice-2")
        try await talk.press("ask-answer")
        try await talk.until { talk.asks.isEmpty }
        let told = try #require(given(talk).first)
        #expect(told.answers == ["a": ["1"], "b": ["2"]] && told.notes == ["a": "A deep one"])
        #expect(told.files == ["a": ["ring.png"]])
    }

    /// Chosen for the next message and read only once a question was being answered, it goes with that
    /// message and with no answer.
    @Test func aFileChosenBeforeTheQuestionCameGoesWithTheNextMessage() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let picked = talk.feed.target()
        let card = try await talk.ask(card("q1", ["Ring", "Box"]))
        talk.feed.write("As here")
        picked.add(file("ring.png"))
        #expect(talk.feed.filesForCard.isEmpty && talk.feed.instead == "As here")
        try await talk.until { talk.shows("chat-files-aside") }
        // A choice goes on to the next question by itself.
        try await talk.press("ask-choice-1")
        try await talk.until { talk.feed.given(card).index == 1 }
        #expect(talk.feed.given(card).files.isEmpty)
        talk.feed.write("Of tin")
        try await talk.press("ask-answer")
        try await talk.until { talk.asks.isEmpty }
        let told = try #require(given(talk).first)
        #expect(told.answers == ["a": ["1"], "b": ["Of tin"]] && told.notes == ["a": "As here"] && told.files.isEmpty)
        // Then it stands in the field again.
        try await talk.until { talk.feed.attached.map(\.name) == ["ring.png"] && !talk.shows("chat-files-aside") }
        #expect(talk.feed.draft.isEmpty)
    }

    /// And also where the question is not answered yet as that message goes, or the app ended meanwhile.
    @Test(arguments: [false, true]) func thatFileGoesWithAMessageSentBeforeTheAnswer(ended: Bool) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let picked = talk.feed.target()
        let card = try await talk.ask(card())
        talk.feed.write("As here")
        picked.add(file("ring.png"))
        if ended {
            talk.startAnew()
            try await talk.reach()
            try await talk.appear()
            try await talk.until { talk.feed.asked != nil }
            #expect(talk.feed.filesForCard.isEmpty && talk.feed.instead == "As here")
        }
        talk.feed.fold(card, true)
        try await talk.until { talk.feed.attached.map(\.name) == ["ring.png"] && talk.feed.draft.isEmpty }
        talk.feed.write("Look at this")
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("send").isEmpty }
        #expect((talk.asked("send").first?["files"] as? [Any])?.count == 1 && talk.asked("answer").isEmpty)
        talk.feed.fold(card, false)
        #expect(talk.feed.draft == "As here" && talk.feed.attached.isEmpty)
    }

    /// The chat is open in two windows, and the other hears first that the answer was taken: its files
    /// went, and are in no field.
    @Test func theFilesOfAnAnswerAreInNoFieldOfAnotherWindow() async throws {
        let talk = try await ScriptedChat()
        let other = try await ScriptedChat(chat: talk.chat)
        defer {
            other.end()
            talk.end()
        }
        try await talk.appear()
        try await other.reach()
        for one in [other, talk] { _ = try await one.ask(card()) }
        #expect(talk.feed.writing === other.feed.writing)
        talk.feed.target().add(file("ring.png"))
        talk.feed.write("As here")
        talk.holds = ["answer"]
        try await talk.press("ask-answer")
        try await talk.until { !talk.asked("answer").isEmpty }
        other.withdraw("q1", as: "answered", ["by": "iPad", "answers": ["a": ["As here"]]])
        try await talk.until { other.feed.asked == nil && other.feed.questions.ask == nil }
        #expect(talk.feed.attached.isEmpty && talk.feed.draft.isEmpty)
        talk.withdraw("q1", as: "answered", ["by": "iPad", "answers": ["a": ["As here"]]])
        talk.reply(to: "answer")
        try await talk.until { talk.feed.writing.answers.isEmpty }
        #expect(talk.feed.attached.isEmpty && talk.feed.draft.isEmpty)
    }

    /// The app ended before it heard that its answer was taken: what the chat tells of it went.
    @Test func theFilesOfAnAnswerThatWentDoNotComeBackWithTheApp() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(card("q1", ["Ring", "Box"]))
        talk.feed.target().add(file("ring.png"))
        try await talk.press("ask-step-1")
        for name in ["box.png", "lid.png"] { talk.feed.target().add(file(name, name == "lid.png" ? 5 : 3)) }
        talk.holds = ["answer"]
        try await talk.press("ask-answer")
        try await talk.until { !talk.asked("answer").isEmpty }
        talk.startAnew()
        // One of them was not among those it was given.
        talk.withdraw(
            "q1", as: "answered",
            [
                "by": UIDevice.current.name, "answers": ["a": [String](), "b": [String]()],
                "files": ["a": [["name": "ring.png"]], "b": [["name": "box.png"]]],
            ])
        try await talk.reach()
        try await talk.appear()
        try await talk.until { talk.feed.questions.ask == nil && talk.feed.writing.answers.isEmpty }
        #expect(talk.feed.attached.map(\.name) == ["lid.png"])
    }

    /// A file that was in the field as the card came, or one for a card that takes none, is a message's.
    @Test func aFileForAMessageIsNoAnswer() async throws {
        for (before, more) in [(true, ["notes": true]), (false, [:])] as [(Bool, [String: Any])] {
            let talk = try await ScriptedChat()
            defer { talk.end() }
            try await talk.appear()
            if before { talk.feed.target().add(file("ring.png")) }
            _ = try await talk.ask(card(more: more))
            if !before { talk.feed.target().add(file("ring.png")) }
            #expect(!talk.feed.isForCard && talk.feed.filesForCard.isEmpty && !talk.takes("ask-answer"))
            try await talk.press("ask-choice-1")
            try await talk.press("ask-answer")
            try await talk.until { talk.asks.isEmpty }
            #expect(given(talk).first?.answers == ["a": ["1"]] && given(talk).first?.files == [:])
            #expect(talk.feed.attached.map(\.name) == ["ring.png"])
        }
    }
}
