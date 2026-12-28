import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// What a command printed, as the chat draws it.
@MainActor @Suite(.serialized) struct ChatPrintedWordsTests {
    private func look(_ theme: Theme, sheet: Bool = false) -> PrintedLook { PrintedLook(theme, contrast: .standard, sheet: sheet) }

    /// Whatever a program prints, in every look of the app.
    @Test func everyColourOfAProgramCanBeRead() {
        let mixed: [Printed.Tint] = [0, 0xffffff, 0xffff00, 0x000080].map(Printed.Tint.mixed)
        for theme in [Theme.dark, .oled, .light] {
            for look in [look(theme), look(theme, sheet: true)] {
                for tint in (0...255).map(Printed.Tint.named) + mixed {
                    var pen = Printed.Pen()
                    pen.ink = tint
                    let (ink, under) = look.inks(pen)
                    #expect(under == nil && Theme.contrast(ink, look.ground) >= 4.5, "\(theme.name) \(tint)")
                    var pens = [Printed.Pen](repeating: Printed.Pen(), count: 4)
                    pens[0].ground = tint
                    (pens[1].ink, pens[1].ground) = (tint, tint)
                    (pens[2].ink, pens[2].inverse) = (tint, true)
                    (pens[3].ink, pens[3].dim) = (tint, true)
                    for pen in pens {
                        let (ink, under) = look.inks(pen)
                        #expect(Theme.contrast(ink, under ?? look.ground) >= 2.9, "\(theme.name) \(pen)")
                    }
                }
            }
            // One that can be read is the theme's own.
            var red = Printed.Pen()
            red.ink = .named(1)
            #expect(look(theme).inks(red).ink == theme.palette[1])
        }
        // An imported theme may name fewer than sixteen.
        var few = Printed.Pen()
        few.ink = .named(12)
        #expect(PrintedLook(palette: [0, 0xff0000], plain: 1, ground: 0, strong: 0xffffff).inks(few).ink == 0xffffff)
    }

    @Test func wordsKeepTheirLookAndTheirLines() {
        let lines = Printed.lines("a\u{1b}[1;4;31mb\u{1b}[0m\n\n\u{1b}[41mc")
        let words = look(.dark).words(lines)
        #expect(String(words.characters) == "ab\n\nc")
        let runs = Array(words.runs)
        let bold = runs.first { $0.inlinePresentationIntent == .stronglyEmphasized }
        #expect(bold?.underlineStyle == .single && bold?.foregroundColor != nil)
        #expect(runs.last?.backgroundColor != nil && runs.first?.foregroundColor == nil)
    }

    /// The last rows of what runs, each no wider than the chat.
    @Test func theLastRowsStandThereAndNoMoreOfThem() {
        func rows(_ out: String, _ letters: Int = 10) -> [String] {
            ChatLiveTail.rows(out, letters: letters, most: 5).map(\.words)
        }
        #expect(rows("one\ntwo\n") == ["one", "two"])
        #expect(rows("1\n2\n3\n4\n5\n6\n7") == ["3", "4", "5", "6", "7"])
        #expect(rows(" 10%\r 60%\r100% done\n\u{1b}[?25l\u{1b}[31mno `main`\u{1b}[0m") == ["100% done", "no `main`"])
        // A line that is longer goes on in the next row, and an empty one is one.
        #expect(rows("a\n\n0123456789abcdefghijKLM") == ["a", "", "0123456789", "abcdefghij", "KLM"])
        #expect(rows(String(repeating: "x", count: 5_000)) == Array(repeating: String(repeating: "x", count: 10), count: 5))
        #expect(rows("\tx", 20) == ["        x"])
        // Of letters that are wider fewer have room; what belongs together stays so.
        #expect(rows("日本語日本語") == ["日本語日本", "語"] && rows("👩‍👩‍👧‍👦👍🏽", 2) == ["👩‍👩‍👧‍👦", "👍🏽"])
        // Of a long one no more than its end is read, and that begins with a line.
        let long = (1...4_000).map { "çığ \($0)" }.joined(separator: "\n")
        #expect(rows(long).last == "çığ 4000" && rows(long).count == 5)
        #expect(rows(String(repeating: "ğ", count: 9_001) + "\n").allSatisfy { $0.allSatisfy { $0 == "ğ" } })
    }

    @Test func whatIsPrintedStandsInItsRowsAndIsCopiedWithoutCodes() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let out = "\u{1b}[32m   Compiling\u{1b}[0m orbit\n\u{1b}[1;31merror\u{1b}[0m: no `main`"
        let turn: [String: Any] = ["id": "t", "kind": "turn", "began": 1]
        let step: [String: Any] = ["id": "s", "kind": "step", "turn": "t", "verb": "run", "title": "Running", "what": "cargo run", "state": "doing"]
        talk.working = true
        talk.begin(with: [turn, step.merging(["out": out]) { $1 }])
        try await talk.appear()
        try await talk.until { talk.reads("error: no `main`") }
        #expect(!talk.reads("[1;31m"))
        // It grows as it is printed: a bar that redraws itself is one line.
        talk.say(#"{"n":2,"grow":{"id":"s","out":"\n 10%\r 60%"}}"#)
        talk.say(#"{"n":3,"grow":{"id":"s","out":"\r100% \u001b[7mdone\u001b[0m"}}"#)
        try await talk.until { talk.reads("100% done") }
        #expect(!talk.reads("60%"))
    }

    /// What works by itself has its last rows under it in the list of that: fewer where there are several.
    @Test func whatRunsByItselfIsReadInTheListOfIt() async throws {
        for (commands, first) in [(["dev"], 9), (["dev", "docs"], 18)] {
            let talk = try await ScriptedChat()
            defer { talk.end() }
            talk.begin(
                with: commands.map { name in
                    [
                        "id": name, "kind": "step", "verb": "run", "title": "Running", "what": "npm run \(name)", "state": "doing",
                        "background": true, "out": (1...20).map { "\(name) says \($0)." }.joined(separator: "\n"),
                    ]
                })
            try await talk.appear()
            try await talk.show(List { ChatRunningRows(steps: talk.feed.running, beside: false, printed: true, feed: talk.feed) })
            for name in commands {
                try await talk.until { talk.reads("\(name) says 20.") }
                #expect(talk.reads("\(name) says \(first).") && !talk.reads("\(name) says \(first - 1)."))
            }
        }
    }
}
