import Foundation
import Testing

@testable import MoonshipBridge

@Suite struct PlanBookTests {
    private let plan = "# Retries\n\n- Retry on every error\n- Up to ten tries\n- Log every try\n"

    private func note(_ lines: ClosedRange<Int>, _ text: String, asked ask: String = "a") throws -> PlanNote {
        try #require(PlanNote(on: lines, of: "p", saying: plan, asked: ask, text: text))
    }

    private func book(_ notes: PlanNote...) -> PlanBook {
        var book = PlanBook()
        for note in notes {
            let kept = book.keep(note)
            #expect(kept)
        }
        return book
    }

    /// Lines are those of the text, and a note is on 400 of them at most.
    @Test func aNoteIsOnLinesThatThePlanHas() throws {
        #expect(try note(3...4, "Why?").lines == ["- Retry on every error", "- Up to ten tries"])
        for lines in [0...1, 6...7, 7...7] {
            #expect(PlanNote(on: lines, of: "p", saying: plan, asked: "a") == nil)
        }
        let long = String(repeating: "x\n", count: 500)
        #expect(PlanNote(on: 1...400, of: "p", saying: long, asked: "a") != nil)
        #expect(PlanNote(on: 1...401, of: "p", saying: long, asked: "a") == nil)
    }

    /// As much as an agent takes at once goes, the words said with the answer
    /// not counted; one more letter is not kept, and nothing changes for it.
    @Test func notesThatAreTooMuchForOneMessageAreNotKept() throws {
        let empty = try #require(PlanNote.message([note(3...3, "")])).utf8.count
        // The break before a note that says nothing counts already.
        let room = PlanNote.most - empty
        var full = book(try note(3...3, String(repeating: "a", count: room)))
        #expect(PlanNote.message(full.waiting(on: "p"), with: String(repeating: "b", count: 99_999)) != nil)
        let before = full
        let kept = full.keep(try note(4...4, "One more"))
        #expect(!kept && full == before)
        #expect(try PlanNote.message([note(3...3, String(repeating: "a", count: room + 1))]) == nil)
        // A letter may be more than one byte.
        #expect(try PlanNote.message([note(3...3, String(repeating: "ş", count: room / 2 + 1))]) == nil)
    }

    /// The same lines open the same note; what was put away for them is there
    /// again, and for others it is not.
    @Test func whatWasTypedForLinesIsThereAgainForThem() throws {
        var book = book(try note(3...3, "Only on 5xx."))
        let kept = try #require(book.note(on: 3...3, of: "p", saying: plan, asked: "a"))
        #expect(kept.text == "Only on 5xx." && book.keeps(kept.id))
        // What is typed in one that was kept goes as it is put away.
        var changed = kept
        changed.text = "Only on 5xx and time"
        book.type(changed)
        #expect(book.note(on: 3...3, of: "p", saying: plan, asked: "a")?.text == "Only on 5xx and time")
        book.leave(changed)
        #expect(book.note(on: 3...3, of: "p", saying: plan, asked: "a") == kept && book.typed.isEmpty)
        // And that for new lines stays, asked by whichever card.
        var new = try #require(book.note(on: 4...5, of: "p", saying: plan, asked: "a"))
        #expect(new.text.isEmpty)
        new.text = "Five at"
        book.leave(new)
        #expect(book.note(on: 4...4, of: "p", saying: plan, asked: "a")?.text == "")
        let again = try #require(book.note(on: 4...5, of: "p", saying: plan, asked: "b"))
        #expect(again.text == "Five at" && again.id == new.id && again.ask == "b")
        #expect(book.waiting(on: "p") == [kept] && book.notes(on: "q").isEmpty)
    }

    /// Words that wait or are being typed are the person's, and nobody has
    /// them yet. What was put away or given up is none of them.
    @Test func whatWaitsOrIsTypedHoldsWords() throws {
        var book = PlanBook()
        let one = try note(3...3, "Why?")
        #expect(!book.holdsWords)
        book.type(one)
        #expect(book.holdsWords)
        book.leave(one)
        #expect(!book.holdsWords && book.left == [one])
        let kept = book.keep(one)
        #expect(kept && book.holdsWords)
        _ = book.giveUp(["a"])
        #expect(!book.holdsWords)
    }

    /// Those that an answer has among its words are sent; the others wait
    /// until they are given up, and then their words are told in the order
    /// of their lines.
    @Test func aNoteIsSentWithTheAnswerThatHasItAndElseGivenUp() throws {
        let first = try note(4...4, "Five at most.")
        let second = try note(3...3, "Only on 5xx.")
        var book = book(first, second, try note(5...5, "Why?", asked: "b"))
        let words = try #require(PlanNote.message([first], with: "And be quick."))
        book.went(with: words, for: "a", at: Date(timeIntervalSince1970: 9))
        #expect(book.notes.map(\.fate) == [.sent(Date(timeIntervalSince1970: 9)), .waits, .waits])
        // Its words cut short, or another's that begin as it does, are not it.
        for words in [String(words.dropLast(16)), "1. " + second.told + " And more."] {
            #expect(!second.went(with: words))
        }
        let left = book.giveUp(["a"])
        #expect(left == "Line 3\n> - Retry on every error\nOnly on 5xx.")
        #expect(book.notes.map(\.waits) == [false, false, true] && book.notes[1].fate == .moved)
        // It never goes twice.
        let again = book.giveUp(["a"])
        #expect(again.isEmpty && book.asked.map(\.ask) == ["b"])
    }

    /// The card goes while something is typed: that waits as the others do,
    /// and what was put away goes. One that went as it was, and was being
    /// changed, is another note from then on.
    @Test func whatIsTypedAsThePlanIsAskedAboutNoMoreIsANote() throws {
        var book = book(try note(3...3, "Only on 5xx."))
        var kept = try #require(book.editing(book.notes[0].id))
        kept.text = "Only on 5xx and timeouts."
        book.type(kept)
        book.type(try note(4...4, "Five"))
        book.leave(try note(5...5, "Why"))
        #expect(book.typed.count == 2 && book.left.count == 1)
        var one = book
        one.end("a")
        #expect(one.waiting(on: "p").map(\.text) == ["Only on 5xx and timeouts.", "Five"])
        #expect(one.typed.isEmpty && one.left.isEmpty)
        book.went(with: try #require(PlanNote.message(book.waiting(on: "p"))), for: "a")
        book.end("a")
        #expect(book.notes.map(\.text) == ["Only on 5xx.", "Only on 5xx and timeouts.", "Five"])
        #expect(book.notes.map(\.waits) == [false, true, true] && Set(book.notes.map(\.id)).count == 3)
    }

    /// The same plan asked about by another card: all goes on there.
    @Test func aPlanAskedAboutAgainKeepsItsNotes() throws {
        var book = book(try note(3...3, "Only on 5xx."))
        book.type(try note(4...4, "Five"))
        book.leave(try note(5...5, "Why"))
        book.follow("a", asked: "b")
        #expect(book.asked.map(\.ask) == ["b"] && book.asked.map(\.plan) == ["p"])
        book.end("a")
        #expect(book.typed.count == 1 && book.left.count == 1)
    }

    /// It is read again as it was, and holds two hundred that are done with.
    @Test func aBookIsKeptWithItsNotes() throws {
        var book = book(try note(3...3, "Waits"))
        book.type(try note(4...4, "Five"))
        #expect(try JSONDecoder().decode(PlanBook.self, from: JSONEncoder().encode(book)) == book)
        let deleted = book.notes[0]
        book.delete(deleted.id)
        #expect(book.notes.isEmpty)
        book.restore(deleted)
        #expect(book.notes == [deleted])
        for n in 0..<205 {
            let kept = book.keep(try note(5...5, "Note \(n)", asked: "z\(n)"))
            let words = book.giveUp(["z\(n)"])
            #expect(kept && words.hasSuffix("Note \(n)"))
        }
        #expect(book.notes.count == 201 && book.waiting(on: "p") == [deleted])
        #expect(book.notes[1].text == "Note 5")
    }
}
