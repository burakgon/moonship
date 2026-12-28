import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// An edit as a chat shows it, read from what its step has of it.
@Suite struct ChatChangedTests {
    private static let two = """
        --- a/src/search.ts
        +++ b/src/search.ts
        @@ -8,3 +8,4 @@ export
         one
        -let x = pink
        +let x = blue
        +let y = 2
         two
        @@ -40,2 +41,1 @@
        -\tgone
         three
        \\ No newline at end of file
        --- a/old.md
        +++ b/new.md
        @@ -1 +1 @@
        -# Old
        +# New
        --- a/late.txt
        +++ /dev/null
        @@ -1,1 +0,0 @@
        -late
        """

    @Test func eachLineHasItsNumberAndItsPlace() {
        let change = ChatChanged(Self.two)
        #expect(change.files.map(\.path) == ["src/search.ts", "new.md", "late.txt"])
        #expect(change.files.map(\.was) == [nil, "old.md", nil] && change.files.map(\.isGone) == [false, false, true])
        let places = change.files[0].places
        #expect(places.count == 2 && places.allSatisfy(\.name.isEmpty))
        #expect(places[0].lines.map(\.number) == [8, 9, 9, 10, 11])
        #expect(places[0].lines.map(\.kind) == [.same, .removed, .added, .added, .same])
        #expect(places[1].lines.map(\.number) == [40, 41] && places[1].lines[0].text == "    gone")
        #expect(change.count == 10 && change.added == 3 && change.removed == 4)
        // A line in the place of one that is much the same says what of it is new.
        #expect(places[0].lines.map(\.part) == [nil, 8..<12, 8..<12, nil, nil])
    }

    /// As of an agent that tells the words before and after, and no more.
    @Test func aPlaceThatIsNamedInWordsHasNoNumbers() {
        let change = ChatChanged("--- a/a.py\n+++ b/a.py\n@@ def main():\n-a\n+b\n@@\n c\r\n")
        #expect(change.files[0].places.map(\.name) == ["def main():", ""])
        #expect(change.files[0].places.flatMap(\.lines).allSatisfy { $0.number == nil })
        #expect(change.files[0].places[1].lines.map(\.text) == ["c"])
        // Lines alone, without any head.
        let bare = ChatChanged("-a\n+b\n")
        #expect(bare.files.map(\.path) == [""] && bare.files[0].places[0].lines.count == 2)
        #expect(ChatChanged("").files.isEmpty)
    }

    @Test func ofALongOneAllLinesAreCountedAndTheFirstRead() {
        let diff = "--- /dev/null\n+++ b/long.txt\n@@ -0,0 +1,900 @@\n" + (1...900).map { "+line \($0)" }.joined(separator: "\n") + "\n"
        let change = ChatChanged(diff, most: 400)
        #expect(change.count == 900 && change.added == 900)
        #expect(change.files[0].places[0].lines.count == 400 && change.files[0].places[0].lines.last?.number == 400)
    }

    /// The window's cases.
    @Test(arguments: [
        ("    let step = self.panes[2].measure();", "    for pane in &mut self.panes {", "", ""),
        ("    draw(a, b);", "    paint(a, b);", "draw", "paint"), ("let x = pink", "let x = blue", "pink", "blue"),
        ("İl: Ada", "İl: Ankara", "d", "nkar"), ("👍 good", "👍🏽 good", "👍", "👍🏽"), ("ab", "abc", "", "c"), ("ababa", "aba", "ba", ""),
        ("same", "same", "", ""),
    ])
    func onlyWhatChangedWithinALineIsMarked(_ old: String, _ new: String, _ went: String, _ came: String) {
        func cut(_ text: String, _ part: Range<Int>?) -> String {
            part.map { String(decoding: Array(text.utf8)[$0], as: UTF8.self) } ?? ""
        }
        let parts = ChatChanged.difference(old, new)
        #expect(cut(old, parts.old) == went && cut(new, parts.new) == came)
    }

    @Test func aLongLineGoesOnFurtherInAndBreaksAfterABlank() {
        func rows(_ text: String, _ letters: Int = 12) -> [String] {
            ChatChanged.rows(text, letters: letters).map { String(decoding: Array(text.utf8)[$0], as: UTF8.self) }
        }
        #expect(rows("") == [""] && rows("short") == ["short"] && rows("exactly 12 l") == ["exactly 12 l"])
        // Two letters less from the second row on.
        #expect(rows("abcdefghijklmnopqrstuvwxyz") == ["abcdefghijkl", "mnopqrstuv", "wxyz"])
        #expect(rows("let cookies = request") == ["let cookies ", "= request"])
        // A blank before two thirds of the row leaves too much of it empty.
        #expect(rows("let abcdefghijklm = 1") == ["let abcdefgh", "ijklm = 1"])
        #expect(rows("日本語日本語日本語", 6) == ["日本語", "日本", "語日", "本語"])
        // Nothing of it is lost, however narrow the column.
        let long = "    pub fn çığ(öğe: &str) -> 👩‍👩‍👧‍👦 { \"" + String(repeating: "ab ", count: 40) + "\" }"
        for letters in 1...60 { #expect(rows(long, letters).joined() == long) }
    }
}
