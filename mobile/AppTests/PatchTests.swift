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

    @Test func exactReviewAndLargePatches() throws {
        let source = "+café\r\n+\r\n+~~~"
        let patch = try ReviewPatch(source, untracked: true)
        #expect(patch.additions == 3)
        #expect(patch.lines[1].number == 2 && patch.lines[1].text == "+")
        #expect(patch.matches(source))
        #expect(!patch.matches("+cafe\u{0301}\r\n+\r\n+~~~"))
        #expect(!patch.matches("+café\n+\n+~~~"))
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
        let changed = try ReviewPatch(body + "\n+one", untracked: false)
        #expect(changed.fingerprint != patch.fingerprint)
    }

    @Test @MainActor func notesFollowOneTerminalFolderAndDraftAtomically() throws {
        let book = ReviewBook()
        let folder = "/app/Café"
        let source = ReviewSource("A", staged: false, version: nil)
        let stamp = Data(repeating: 4, count: 32)
        var first = ReviewComment(source: source, fingerprint: stamp, range: 4...5, quote: "A\n\n    +title")
        first.text = "Explain this name"
        let second = ReviewComment(
            source: ReviewSource("B", staged: true, version: nil), fingerprint: stamp,
            range: 7...7, quote: "B\n\n    -line", text: "Why remove this?")
        try book.save(first, in: folder)
        try book.save(second, in: folder)
        #expect(book.notes(in: "/app/Cafe\u{301}").isEmpty && ReviewBook().notes(in: folder).isEmpty)
        #expect(first.source != ReviewSource("A", staged: true, version: nil))
        #expect(first.source != ReviewSource("A", staged: false, version: Data([3])))
        first.text = "Explain this title"
        try book.save(first, in: folder)
        book.remove(first, in: folder)
        #expect(book.notes(in: folder) == [second] && book.canUndo(in: folder))
        book.restore(in: folder)
        let draft = AgentDraft()
        draft.text = String(repeating: "0", count: 16_380)
        let previous = draft.body
        #expect(throws: BridgeFailure.self) { try book.transfer(in: folder, to: draft) }
        #expect(draft.body == previous && book.notes(in: folder) == [first, second])
        draft.text = "Already here"
        try book.transfer(in: folder, to: draft)
        #expect(draft.body == "Already here\n\n" + first.message + "\n\n" + second.message)
        #expect(book.notes(in: folder).isEmpty && !book.canUndo(in: folder))
        #expect(!draft.sending && !draft.editing && draft.last == nil)
    }
}
