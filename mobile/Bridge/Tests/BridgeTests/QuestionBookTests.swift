import Foundation
import Testing

@testable import MoonshipBridge

/// What a person chose and wrote for an agent's question is never lost
/// (0.31, as the window's 0.30.2): words of their own are data.
@Suite struct QuestionsKeepTheirWords {
    static func card(
        _ id: String, title: String = "Which renderer?", state: String = "open", answer: [String]? = nil,
        note: String? = nil
    ) -> ChatItem {
        var json: [String: Any] = [
            "id": id, "kind": "ask", "of": "choose", "state": state, "title": title,
            "questions": [[
                "id": "q1", "title": title, "own": true, "many": false,
                "choices": [["id": "a", "name": "Metal"], ["id": "b", "name": "Vulkan"]],
            ]],
        ]
        json["answer"] = answer.map {
            ["by": "MacBook", "answers": ["q1": $0]].merging(note.map { ["notes": ["q1": $0]] } ?? [:]) { $1 }
        }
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

    @Test func anAnswerOnItsWayIsInNoFieldUnlessItIsNotTaken() throws {
        let print = try #require(QuestionBook.print(Self.card("a1")))
        let other = try #require(QuestionBook.print(Self.card("b1", title: "Which colour?")))
        let given = QuestionDraft(own: ["q1": "Metal, but only on the cover"])
        var book = QuestionBook()
        _ = book.asked(id: "a1", print: print, field: "")
        book.draft = given
        book.sent("a1")
        // Not taken while it is asked still: as it was.
        var asked = book
        let stands = asked.unsent("a1", given, field: "Fix the list")
        #expect(!stands.moved && stands.field == "Fix the list" && asked.draft == given && !asked.sent)
        // The next one is asked, or the same one anew: nothing of it is carried.
        for (id, next) in [("b1", other), ("a2", print)] {
            var book = book
            #expect(book.asked(id: id, print: next, field: "") == "")
            #expect(book.ask == id && book.draft.isEmpty && book.left.isEmpty && !book.sent)
            // Not taken after all: after what was written since.
            let back = book.unsent("a1", given, field: "The blue one ")
            #expect(back.moved && back.field == "The blue one\n\nMetal, but only on the cover")
        }
    }

    @Test func anAnswerThatWasOnItsWayAsTheAppClosedIsStillWrittenForItsQuestion() throws {
        var book = QuestionBook()
        _ = book.asked(id: "a1", print: try #require(QuestionBook.print(Self.card("a1"))), field: "")
        book.draft = QuestionDraft(own: ["q1": "mine"])
        book.sent("a1")
        var kept = try JSONDecoder().decode(QuestionBook.self, from: JSONEncoder().encode(book))
        #expect(kept.ask == "a1" && kept.draft == book.draft && !kept.sent)
        #expect(kept.leave(field: "").field == "mine")
        // As a version before kept it.
        let before = #"{"ask":"a1","print":"p","draft":{"index":0,"chosen":{},"own":{"q1":"mine"}},"left":[]}"#
        #expect(try JSONDecoder().decode(QuestionBook.self, from: Data(before.utf8)).draft.own == ["q1": "mine"])
    }

    @Test func filesAreGivenWithWordsOrWithoutAndAreInOnePlace() throws {
        let file = UUID(), print = try #require(QuestionBook.print(Self.card("a1")))
        var draft = QuestionDraft(chosen: ["q1": []], own: ["q1": " \n"])
        #expect(draft.isEmpty && !draft.answers("q1"))
        draft.files = ["q1": [file]]
        #expect(!draft.isEmpty && draft.answers("q1") && !draft.answers("q2"))
        draft.skipped = ["q2"]
        var book = QuestionBook()
        _ = book.asked(id: "a1", print: print, field: "")
        book.draft = draft
        #expect(try JSONDecoder().decode(QuestionBook.self, from: JSONEncoder().encode(book)) == book)
        // It went, and is asked again: its files are its own again, but where the field was written on since.
        for (since, files) in [("", ["q1": [file]]), ("As here", [:])] as [(String, [String: [UUID]])] {
            var book = book
            #expect(book.leave(field: "").field == "")
            _ = book.asked(id: "a2", print: print, field: since)
            #expect(book.draft.files == files && book.draft.skipped == ["q2"])
        }
    }

    @Test func wordsForAQuestionSomebodyElseAnsweredAreInTheField() throws {
        for (answer, field) in [
            (["a"], "Fix the list\n\nMetal, but only on the cover"), (["Metal, but only on the cover"], "Fix the list"),
        ] {
            var book = QuestionBook()
            _ = book.asked(id: "a1", print: try #require(QuestionBook.print(Self.card("a1"))), field: "")
            book.draft = QuestionDraft(own: ["q1": "Metal, but only on the cover "])
            let after = book.answered(Self.card("a1", state: "answered", answer: answer), field: "Fix the list")
            #expect(after.field == field && after.moved == (answer == ["a"]))
            #expect(book.ask == nil && book.draft.isEmpty && book.left.isEmpty)
        }
        // Given beside a choice, they were its note.
        var book = QuestionBook()
        _ = book.asked(id: "a1", print: try #require(QuestionBook.print(Self.card("a1"))), field: "")
        book.draft = QuestionDraft(chosen: ["q1": ["a"]], own: ["q1": "On the cover "])
        let item = Self.card("a1", state: "answered", answer: ["a"], note: "On the cover")
        #expect(book.answered(item, field: "").field == "")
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
