import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

struct PatchTests {
    @Test func reviewPreservesLineNumbersBoundariesAndMetadata() throws {
        let original = """
            diff --git a/File b/File
            --- a/File
            +++ b/File
            @@ -16,3 +41,3 @@
             keep
            ---delete
            +++insert
             last
            @@ -80 +93,2 @@ show()
            -London
            +İstanbul
            +東京
            \\ No newline at end of file
            """
        let patch = try ReviewPatch(original, untracked: false)
        #expect(patch.ranges == [3, 8])
        #expect(patch.additions == 3 && patch.deletions == 2)
        #expect(patch.firstChange == 5)
        #expect(patch.lines[5].before == 17 && patch.lines[5].after == nil)
        #expect(patch.lines[6].before == nil && patch.lines[6].after == 42)
        #expect(patch.lines[7].before == 18 && patch.lines[7].after == 43)
        #expect(patch.lines[9].before == 80 && patch.lines[10].after == 93)
        #expect(patch.lines[11].after == 94 && patch.lines[12].number == nil)
        let entire = try patch.excerpt(at: 6, file: "Window.swift", staged: true, wholeChange: true)
        #expect(entire.contains("Window.swift") && entire.contains("42"))
        #expect(entire.contains("    ---delete") && entire.contains("    +++insert"))
        #expect(!entire.contains("London") && !entire.contains("diff --git"))
        let line = try patch.excerpt(at: 11, file: "Window.swift", staged: false, wholeChange: false)
        #expect(line.contains("94") && line.hasSuffix("    +東京"))
        #expect(!line.contains("İstanbul"))
        #expect(throws: BridgeFailure.malformed) {
            try patch.excerpt(at: 1, file: "bad", staged: true, wholeChange: false)
        }
    }

    @Test func largePatchesAndNewFiles() throws {
        let source = "+café\r\n+\r\n+~~~"
        let patch = try ReviewPatch(source, untracked: true)
        #expect(patch.additions == 3)
        #expect(patch.lines[1].number == 2 && patch.lines[1].text == "+")
        #expect(patch.original == source)
        #expect(try ReviewPatch("", untracked: true).lines.isEmpty)
        let badNumber = try ReviewPatch("@@ -9223372036854775807 +1 @@\n+text", untracked: false)
        #expect(badNumber.ranges.isEmpty && badNumber.firstChange == nil)
        let big = try ReviewPatch(String(repeating: "+something\n", count: 1500), untracked: true)
        #expect(throws: BridgeFailure.self) {
            try big.excerpt(at: 50, file: "A", staged: false, wholeChange: true)
        }
        #expect(try big.excerpt(at: 50, file: "A", staged: false, wholeChange: false).hasSuffix("+something"))
        #expect(throws: BridgeFailure.overflow) {
            try ReviewPatch(String(repeating: "+\n", count: 100001), untracked: true)
        }
    }

    @Test @MainActor func reviewNeverSendsAndNeverDropsExistingDraft() throws {
        let draft = AgentDraft()
        draft.editing = true
        try draft.appendReview("Window.swift")
        #expect(!draft.editing && !draft.sending && draft.last == nil)
        draft.files = [try AttachmentReference(name: "file", path: "/tmp/file")]
        try draft.appendReview("+title")
        #expect(draft.text == "Window.swift\n\n+title")
        #expect(draft.files.count == 1)
        let before = draft.body
        #expect(throws: BridgeFailure.self) { try draft.appendReview(String(repeating: "あ", count: 16384)) }
        draft.sending = true
        #expect(throws: BridgeFailure.self) { try draft.appendReview("ignore") }
        #expect(draft.body == before)
    }
}

extension PatchTests {
    @Test func rangeNotesUseTheReviewedPatchAndKeepTheOriginalLineNumbers() async throws {
        let body = """
            @@ -4 +18 @@
            -İstanbul
            +London
            @@ -14 +44 @@
            -Tokyo
            +İSTANBUL
            """
        let patch = try ReviewPatch(body, untracked: false)
        let quote = try patch.excerpt(
            at: 2, file: "Cities\n.swift", staged: true, wholeChange: false,
            through: 1, revision: "main → 42")
        #expect(quote.contains("main → 42") && quote.contains("4") && quote.contains("18"))
        #expect(!quote.contains("Tokyo") && !quote.hasPrefix("Cities\n"))
        #expect(quote.hasSuffix("    -İstanbul\n    +London"))
        #expect(try await patch.matches(in: "istanbul") == [1, 5])
        #expect(try await patch.matches(in: "") == [])
        #expect(throws: BridgeFailure.self) { try patch.selection(1, through: 5) }
        #expect(throws: BridgeFailure.self) { try patch.selection(-1, through: 2) }
        #expect(throws: BridgeFailure.self) { try patch.selection(3, through: 4) }
    }

    @Test @MainActor func notesAreKeptByFileUntilTheyAreHandedOver() throws {
        let book = ReviewBook()
        let anchor = ReviewAnchor(rows: [], above: [], below: [], alone: true)
        var first = ReviewComment(
            source: ReviewSource("Café", staged: false, version: nil), range: 4...5, anchor: anchor,
            quote: "A\n\n    +title")
        first.text = "Explain this name"
        let second = ReviewComment(
            source: ReviewSource("B", staged: true, version: nil), range: 7...7, anchor: anchor,
            quote: "B\n\n    -line", text: "Why remove this?")
        try book.save(first)
        try book.save(second)
        // A file's page shows both halves of it, and no other file's: names
        // are compared as the computer has them.
        #expect(book.notes(on: ReviewSource("Café", staged: true, version: nil)) == [first])
        #expect(book.notes(on: ReviewSource("Cafe\u{301}", staged: false, version: nil)).isEmpty)
        #expect(book.notes(on: ReviewSource("Café", staged: false, version: Data([3]))).isEmpty)
        first.text = "Explain this title"
        try book.save(first)
        #expect(book.notes == [first, second])
        book.remove(first)
        #expect(book.notes == [second] && book.canUndo)
        book.restore()
        #expect(book.notes == [first, second] && !book.canUndo)
        #expect(ReviewBook.message(book.notes) == first.message + "\n\n" + second.message)
        // More than an agent's field takes is refused, and nothing is lost.
        var long = second
        long.text = String(repeating: "0", count: 16_380)
        #expect(throws: BridgeFailure.self) { try book.save(long) }
        #expect(book.notes == [first, second])
        // What was handed over goes, also where its lines moved meanwhile;
        // a note that says something else by then stays.
        let given = book.notes
        var moved = first
        moved.range = 9...9
        book.place([moved])
        var changed = second
        changed.text = "Why remove this line?"
        try book.save(changed)
        book.handed(given)
        #expect(book.notes == [changed] && !book.canUndo)
    }

    @Test func aNotesLinesAreShownFromTheirFirstLetter() throws {
        let patch = try ReviewPatch(
            "@@ -9,3 +9,4 @@\n         one {\n-            two\n+            three\n+\n         }", untracked: false)
        func snippet(_ range: ClosedRange<Int>) throws -> String {
            let quote = try patch.excerpt(
                at: range.lowerBound, file: "a.rs", staged: false, wholeChange: false, through: range.upperBound)
            return ReviewComment(
                source: ReviewSource("a.rs", staged: false, version: nil), range: range, anchor: patch.anchor(range),
                quote: quote
            ).snippet
        }
        #expect(try snippet(1...1) == "one {")
        #expect(try snippet(1...5) == "  one {\n-     two\n+     three\n+ \n  }")
        #expect(try snippet(4...4) == "+ ")
    }

    @Test @MainActor func theFieldKeepsItsWordsWhileItsPageIsAway() throws {
        let book = ReviewBook()
        let page = ReviewSource("A", staged: false, version: nil)
        let anchor = ReviewAnchor(rows: [], above: [], below: [], alone: true)
        func note(_ row: Int) -> ReviewComment {
            ReviewComment(source: page, range: row...row, anchor: anchor, quote: "A")
        }
        let first = note(4)
        try book.open(first)
        book.type("Why this", on: page)
        #expect(book.draft(on: ReviewSource("A", staged: true, version: nil))?.text == "Why this")
        #expect(book.draft(on: ReviewSource("B", staged: false, version: nil)) == nil)
        // Another line is pressed: what was typed stands as the first one's note.
        try book.open(note(9))
        #expect(book.notes.map(\.text) == ["Why this"] && book.notes[0].id == first.id)
        #expect(book.draft(on: page)?.range == 9...9 && book.draft(on: page)?.text == "")
        // Nothing was typed for it: nothing is kept of it.
        try book.open(note(12))
        #expect(book.notes.count == 1)
        book.close(on: page)
        #expect(book.draft(on: page) == nil)
    }

    @Test @MainActor func aNoteOpenedAgainKeepsWhatWasChangedOfIt() throws {
        let page = ReviewSource("A", staged: false, version: nil)
        let note = ReviewComment(
            source: page, range: 4...4, anchor: ReviewAnchor(rows: [], above: [], below: [], alone: true), quote: "A",
            text: "Why two?")
        let book = ReviewBook([note])
        try book.open(note)
        book.type("Why two, and not three?", on: page)
        // Back to the list of the notes, and in again from there.
        try book.open(note)
        #expect(book.draft(on: page)?.text == "Why two, and not three?" && book.notes == [note])
        // Emptied, it is opened as it was saved.
        book.type(" ", on: page)
        try book.open(note)
        #expect(book.draft(on: page) == note)
        // Another note takes the field: what was changed is saved in its place.
        book.type("Why two of them?", on: page)
        try book.open(ReviewComment(source: page, range: 9...9, anchor: note.anchor, quote: "A"))
        #expect(book.notes.map(\.text) == ["Why two of them?"] && book.notes[0].id == note.id)
    }
}
