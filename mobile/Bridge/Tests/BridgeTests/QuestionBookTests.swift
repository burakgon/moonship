import Foundation
import Testing

@testable import MoonshipBridge

/// What a person chose and wrote for an agent's question is never lost
/// (0.31, as the window's 0.30.2): words of their own are data.
@Suite struct QuestionsKeepTheirWords {
    static func card(_ id: String, title: String = "Which renderer?", state: String = "open") -> ChatItem {
        let json: [String: Any] = [
            "id": id, "kind": "ask", "of": "choose", "state": state, "title": title,
            "questions": [[
                "id": "q1", "title": title, "own": true, "many": false,
                "choices": [["id": "a", "name": "Metal"], ["id": "b", "name": "Vulkan"]],
            ]],
        ]
        return ChatItem(json: json)!
    }

    @Test func theSameQuestionUnderANewIdKeepsWhatWasChosenAndWritten() throws {
        var book = QuestionBook()
        let print = try #require(QuestionBook.print(Self.card("a1")))
        #expect(book.asked(id: "a1", print: print, field: "") == "")
        book.draft = QuestionDraft(index: 0, chosen: ["q1": []], own: ["q1": "Use the one the window uses"])
        // Asked again under another id while it stood open: as it was.
        #expect(QuestionBook.print(Self.card("a2")) == print)
        #expect(book.asked(id: "a2", print: print, field: "draft") == "draft")
        #expect(book.ask == "a2" && book.draft.own["q1"] == "Use the one the window uses")
    }

    @Test func aQuestionThatWentLeavesItsWordsInTheFieldAndTakesThemBackOnce() throws {
        var book = QuestionBook()
        let print = try #require(QuestionBook.print(Self.card("a1")))
        _ = book.asked(id: "a1", print: print, field: "")
        book.draft = QuestionDraft(chosen: ["q1": []], own: ["q1": "Metal, but only on the cover"])
        let went = book.leave(field: "Fix the list")
        #expect(went.moved && went.field == "Fix the list\n\nMetal, but only on the cover")
        // Asked again, the field untouched since: the words go back into its row.
        #expect(book.asked(id: "a3", print: print, field: went.field) == "Fix the list")
        #expect(book.draft.own["q1"] == "Metal, but only on the cover")
        // Gone again and the field written on before it comes back: the words stay in the field alone.
        let again = book.leave(field: "Fix the list")
        let field = again.field + " now"
        #expect(book.asked(id: "a4", print: print, field: field) == field)
        #expect(book.draft.own.isEmpty)
    }

    @Test func anAnsweredQuestionIsNeverCarriedNorKept() throws {
        var book = QuestionBook()
        let print = try #require(QuestionBook.print(Self.card("a1")))
        _ = book.asked(id: "a1", print: print, field: "")
        book.draft = QuestionDraft(chosen: ["q1": ["a"]])
        book.answered(print: print)
        #expect(book.ask == nil && book.left.isEmpty)
        // Asked again: nothing chosen, and nothing in the field answers it.
        #expect(book.asked(id: "a2", print: print, field: "other words") == "other words")
        #expect(book.draft.isEmpty)
    }

    @Test func anotherQuestionIsNotTheSameAndWhatWasKeptSurvivesARestart() throws {
        var book = QuestionBook()
        let first = try #require(QuestionBook.print(Self.card("a1")))
        let other = try #require(QuestionBook.print(Self.card("b1", title: "Which colour?")))
        #expect(first != other)
        _ = book.asked(id: "a1", print: first, field: "")
        book.draft = QuestionDraft(own: ["q1": "mine"])
        let field = book.asked(id: "b1", print: other, field: "")
        #expect(field == "mine" && book.draft.isEmpty && book.left.count == 1)
        let kept = try JSONDecoder().decode(QuestionBook.self, from: JSONEncoder().encode(book))
        #expect(kept == book)
    }
}
