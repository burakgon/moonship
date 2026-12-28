import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// A question's card: its marks are read, of several questions there is a way
/// back, and it folds to a line without a word to the agent.
@MainActor @Suite(.serialized) struct ChatQuestionTests {
    private func said(_ spans: [MarkdownSpan]?) -> String { spans?.map(\.text).joined() ?? "" }

    @Test func theMarksInAQuestionAreReadAndNoneOfItsWordsAreLost() {
        let asked = "Keep `draw.rs` **whole**?\n\n- as it is\n- in two"
        let read = ChatAsked(asked, room: 300)
        #expect(
            said(read.title) == "Keep draw.rs whole?"
                && read.title?.contains { $0.code && $0.text == "draw.rs" } == true)
        #expect(read.rest.count == 1 && ChatAsked.begins("\n" + asked) == "Keep draw.rs whole?")
        // One that the first line would not hold stands whole over the choices.
        let long = String(repeating: "Which of them all? ", count: 8)
        #expect(ChatAsked(long).title == nil && ChatAsked(long).rest.count == 1)
        // A table wider than the card stays as it was written.
        let table = "Which?\n\n| a_long_name | another_long_name |\n|---|---|\n| one_more_name | the_last_of_them |"
        #expect(said(ChatAsked(table, room: 600).title) == "Which?")
        let plain = ChatAsked(table, room: 120)
        #expect(plain.title == nil && plain.rest == [.paragraph([MarkdownSpan(table)])])

        let split = ChatChoice(name: "1. Split `it` (recommended)", about: "See [the notes](https://example.com/n).")
        #expect(said(split.name) == "1. Split it" && split.recommended && split.name.contains { $0.code })
        #expect(
            said(split.about) == "See the notes (https://example.com/n)." && split.about.allSatisfy { $0.link == nil })
        let bare = ChatChoice(name: "(Recommended)", about: nil)
        #expect(said(bare.name) == "(Recommended)" && !bare.recommended && bare.about.isEmpty)
    }

    private func three(_ more: [String: Any] = [:]) -> [String: Any] {
        [
            "id": "q1", "of": "choose",
            "questions": ["Which ring?", "Which box?", "Which lid?"].enumerated().map { at, title in
                [
                    "id": "\(at)", "title": title, "own": true,
                    "choices": [["id": "1", "name": "The first"], ["id": "2", "name": "The second"]],
                ] as [String: Any]
            },
        ]
        .merging(more) { $1 }
    }

    @Test func ofSeveralQuestionsAChoiceIsSeenBeforeTheNextComesAndThereIsAWayBack() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let card = try await talk.ask(three())
        let feed = talk.feed
        #expect(talk.label("ask-answer") == String(localized: "Next") && !talk.shows("ask-back"))
        // Another choice in that time is for the same question.
        feed.choose("1", of: card)
        feed.choose("2", of: card)
        #expect(feed.given(card).index == 0 && feed.given(card).chosen == ["0": ["2"]])
        try await talk.until { feed.given(card).index == 1 }
        #expect(feed.given(card).chosen == ["0": ["2"]])
        // Words of one's own stay with their question.
        feed.write("The tin one")
        try await talk.press("ask-back")
        #expect(feed.given(card).index == 0 && feed.draft.isEmpty && feed.given(card).own == ["1": "The tin one"])
        feed.forth(card)
        #expect(feed.given(card).index == 1 && feed.draft == "The tin one" && feed.instead == "The tin one")
        // Also to one that was not there yet, and no further than the last.
        feed.forth(card)
        feed.forth(card)
        #expect(feed.given(card).index == 2 && feed.draft.isEmpty)
        feed.back(card)
        feed.finish(card)
        #expect(feed.given(card).index == 2)
        // The last waits for the button, which sends them all.
        try await talk.until { talk.label("ask-answer") == String(localized: "Answer") }
        feed.choose("1", of: card)
        try await Task.sleep(for: .milliseconds(400))
        #expect(talk.asked("answer").isEmpty)
        try await talk.press("ask-answer")
        try await talk.until { !talk.asked("answer").isEmpty }
        let given = talk.asked("answer").first?["answers"] as? [String: [String]]
        #expect(given == ["0": ["2"], "1": ["The tin one"], "2": ["1"]])
    }

    @Test func aFoldedQuestionLeavesTheFieldToAMessage() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let card = try await talk.ask(three())
        let feed = talk.feed
        feed.write("The gold one")
        try await talk.press("ask-fold")
        #expect(feed.draft.isEmpty && !talk.shows("ask-answer") && !feed.isForCard)
        feed.write("Then the string")
        try await talk.press("chat-send")
        try await talk.until { talk.waiting == ["Then the string"] }
        #expect(talk.asked("answer").isEmpty && feed.fieldNote == ChatWriting.queued)
        // Opened again it is as it was left.
        feed.fold(card, false)
        #expect(feed.draft == "The gold one" && feed.instead == "The gold one")
        try await talk.until { talk.shows("ask-answer") }
        // One that comes in its place comes open.
        feed.fold(card, true)
        _ = try await talk.ask(three(["id": "q2", "title": "Another"]), over: "q1", now: "answered")
        try await talk.until { talk.shows("ask-answer") }
    }
}
