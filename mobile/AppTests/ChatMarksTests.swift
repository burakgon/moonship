import Foundation
import MoonshipBridge
import SwiftUI
import Testing
import UIKit

@testable import Moonship

/// What is marked over the texts of a chat, and what of it is copied.
@MainActor @Suite struct ChatMarksTests {
    private func marks(_ rows: [ChatFeed.Row]) -> ChatMarks {
        let marks = ChatMarks()
        marks.row = { id in rows.first { $0.id == id } }
        _ = marks.has(rows.map(\.id))
        return marks
    }

    private func said(_ id: String, _ text: String, by kind: String = "text") -> ChatFeed.Row {
        let item = ChatItem(json: ["id": id, "kind": kind, "turn": "t", "text": text])!
        return kind == "user" ? .user(item) : .text(item)
    }

    @Test func allThatIsMarkedIsCopiedAsItReads() throws {
        let answer = """
            Alpha **one**

            - first
              1. deeper
              2. and on
            - [x] done

            > said

            ```
            a
            b
            ```

            | Part | Time |
            |---|---|
            | Rows | 4 |
            """
        let marks = marks([said("a", "Question", by: "user"), said("b", answer), said("c", "Then this")])
        marks.mark(marks.end(last: false), marks.end(last: true))
        #expect(
            marks.copied == """
                Question

                Alpha one

                - first
                  1. deeper
                  2. and on
                - [x] done

                said

                a
                b

                Part\tTime
                Rows\t4

                Then this
                """)
        // A part of one text is only that, and one that begins within an item has no mark of the list.
        let first = ChatMarks.Key(row: "b", path: [1, 0, 0])
        marks.mark(.init(key: first, offset: 0), .init(key: first, offset: 3))
        #expect(marks.copied == "fir")
        marks.mark(.init(key: first, offset: 2), .init(key: .init(row: "b", path: [1, 0, 1, 0, 0]), offset: 6))
        #expect(marks.copied == "rst\n  1. deeper")
        // Whichever end was drawn, the earlier one is the first.
        marks.mark(marks.end(of: "c", last: false), .init(key: .init(row: "a", path: [0]), offset: 4))
        #expect(marks.range?.first.key.row == "a" && marks.copied.hasPrefix("tion\n\nAlpha one"))
    }

    @Test func aPlaceIsCountedOverTheEndsOfTexts() throws {
        let marks = marks([said("a", "ab\n\ncd"), said("b", "ef")])
        let start = try #require(marks.end(last: false))
        // Two characters and an end for each of them.
        #expect(marks.place(start, by: 3) == .init(key: .init(row: "a", path: [1]), offset: 0))
        let end = try #require(marks.end(last: true))
        #expect(marks.place(start, by: 8) == end && marks.place(start, by: 9) == nil)
        #expect(marks.distance(start, end) == 8 && marks.distance(end, start) == -8)
        #expect(marks.place(end, by: -8) == start && marks.place(end, by: -9) == nil)
        #expect(marks.text(start, end) == "ab\ncd\nef")
        // What was marked goes with its row.
        marks.mark(start, end)
        #expect(marks.has(["o", "a", "b"]) && !marks.has(["b"]))
    }

    /// SwiftUI says where each character of a text is drawn, and what is marked goes by that.
    @Test func everyCharacterIsFoundWhereItIsDrawn() async throws {
        let words = "ab\n\nof 日本 e\u{301}f 👩‍💻 x\nwords that go on in the next line, and then in one more of them"
        let marks = ChatMarks()
        let text = Text(verbatim: words).font(.system(size: 16, design: .monospaced)).lineSpacing(4)
            .frame(width: 240, alignment: .leading).modifier(ChatMarkable(path: [0], words: words))
            .environment(\.chatMarks, .together(marks)).environment(\.chatRow, "a")
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(rootView: text)
        window.isHidden = false
        defer { window.isHidden = true }
        marks.read(true)
        for _ in 0..<100 where marks.views.isEmpty { try await Task.sleep(for: .milliseconds(20)) }
        let view = try #require(marks.views[.init(row: "a", path: [0])])
        #expect(view.lines.map(\.from).prefix(4) == [0, 3, 4, 22] && view.lines.count == 6)
        var last = CGRect.zero
        for index in words.indices {
            let offset = index.utf16Offset(in: words)
            let caret = view.caret(offset)
            #expect(caret.minY > last.minY || caret.minX > last.minX, "\(offset): \(caret) after \(last)")
            #expect(view.offset(at: CGPoint(x: caret.midX + 1, y: caret.midY)) == offset, "\(offset) at \(caret)")
            last = caret
        }
        // Every line of all of it, one under the other, and each up to the next one.
        let ground = view.rects(0..<words.utf16.count, on: true)
        #expect(ground.count == 6 && zip(ground, ground.dropFirst()).allSatisfy { abs($0.maxY - $1.minY) < 0.01 })
    }
}
