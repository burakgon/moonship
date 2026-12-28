import Foundation
import Testing

@testable import MoonshipBridge

/// What a program printed, as a chat shows it. The first cases are those of T3 Code, under the MIT License: see
/// LICENSE-T3CODE.
@Suite struct PrintedTests {
    private static let kept = 64 * 1024

    private func feed(_ parts: [String], _ most: Int = kept) -> Printed {
        var printed = Printed(most: most)
        for part in parts { printed.add(part) }
        return printed
    }

    private static let cases: [(name: String, raw: String, shown: String)] = [
        ("progress bar", "[1/3]\r[2/3]\r[3/3] done\nnext", "[3/3] done\nnext"),
        ("bar that ends each frame with a return", "10%\r20%\r", "20%"),
        ("erased line", "installing\r\u{1b}[Kadded 3 packages\nold\u{1b}[2K\u{1b}[1Gnew", "added 3 packages\nnew"),
        ("stray return", "file.cpp\r|\nnext", "|ile.cpp\nnext"),
        ("trailing backspace", "[....]\u{8}\nnext", "[....]\nnext"),
        ("bar that moves within its line", "[   ] 1/2\u{1b}[8D=\u{1b}[4C2\u{1b}[2G==", "[== ] 2/2"),
        ("right-aligned status", "test\u{1b}[8Gok\u{1b}[2Cend", "test   ok  end"),
        ("tabbed status redraw", "lint:   FAIL\r\tPASS\tok", "lint:   PASS    ok"),
        ("spinner cleared at the end", "⠋ working\r\u{1b}[K", ""),
        ("spinner that backs up", "10%\u{8}\u{8}\u{8}20%\u{8}\u{8}\u{8}30%", "30%"),
        ("CRLF", "one\tfield\r\ntwo\tfield\r\r\n", "one\tfield\ntwo\tfield\n"),
        ("title, link and mode sequences", "a\u{1b}]0;title\u{7}b\u{1b}]8;;http://x\u{1b}\\c\u{1b}[?25l\u{1b}(Bd", "abcd"),
        ("title with a return inside", "a\u{1b}]0;x\ry\u{7}b", "ab"),
        ("unterminated title", "ok\u{1b}]0;title\nafter", "ok\nafter"),
        ("interrupted escape", "a\u{1b}[1;\u{1b}[32mb\u{1b}[0m", "a\u{1b}[32mb\u{1b}[0m"),
        ("redraw inside a cut-off escape", "50%\u{1b}[1\r\u{1b}]0;zsh\u{7}\u{1b}[K100%\n", "100%\n"),
        ("cursor movement between rows", "a: 10%\n\u{1b}[1A\u{1b}[2Ka: 90%\n", "a: 10%\na: 90%\n"),
    ]

    /// Each is read whole, letter by letter, and cut in two at every place.
    @Test func outputShowsTheSameHoweverItComes() {
        for (name, raw, shown) in Self.cases {
            #expect(feed([raw]).text == shown, "\(name)")
            let letters = raw.unicodeScalars.map { String($0) }
            #expect(feed(letters).text == shown, "\(name), letter by letter")
            for cut in 1..<letters.count {
                let halves = [letters[..<cut].joined(), letters[cut...].joined()]
                #expect(feed(halves).text == shown, "\(name), cut at \(cut)")
            }
        }
    }

    @Test func aColourStaysOnceWhereTheTextThatSetItIsWrittenOver() {
        #expect(feed(["\u{1b}[31mred\nstill\u{1b}[0m\rplain"]).text == "\u{1b}[31mred\n\u{1b}[0mplain")
        #expect(feed((0..<50).map { "\r\u{1b}[32m\($0)%" }).text == "\u{1b}[0;32m49%")
        #expect(feed(Array(repeating: "\u{1b}[32m|\u{1b}[0m\u{8}", count: 50)).text == "\u{1b}[0;32m|\u{1b}[0m")
    }

    @Test func aCodeThatNeverEndsIsNotKept() {
        var printed = feed(["a\u{1b}]1337;File=", String(repeating: "x", count: 200_000)])
        #expect(printed.pending.count < 10)
        printed.add("\u{7}b")
        #expect(printed.text == "ab")
        let long = feed(["a\u{1b}[" + String(repeating: "1", count: 200_000)])
        #expect(long.text == "a" && long.pending.isEmpty)
    }

    @Test func theEndThatIsKeptBeginsWithALineAndNeverWithinACode() {
        let lines = (0..<2_000).map { "line \($0)\n" }
        let printed = feed(lines, 1_000)
        #expect(printed.left > 0 && printed.text.utf8.count <= 1_000)
        #expect(printed.left + printed.text.utf8.count == lines.joined().utf8.count)
        #expect(printed.text.hasPrefix("line ") && printed.text.hasSuffix("line 1999\n"))
        #expect(feed(["abcdefgh\nij\nklmnop"], 8).text == "klmnop")
        #expect(feed(["\u{1b}[31mred\n", "still red\n", "and here"], 10).text == "\u{1b}[0;31mand here")
        // The colour put back can be longer than what went.
        var cut = feed(["\u{1b}[31m!xxxxxxxx"], 8)
        #expect(cut.text == "\u{1b}[0;31mxxxxxxxx" && cut.left == 1)
        cut.add("\r\u{1b}[Kok")
        #expect(cut.left > 0)
        #expect(feed(["\u{1b}[31mxxxxxxxx"], 8).left == 0)
        for most in 1..<20 {
            let words = Printed.words(feed(["aaaa\u{1b}[31mbbbb\u{1b}[0mcccc"], most).text)
            #expect(words.drop { $0 == "a" }.drop { $0 == "b" }.allSatisfy { $0 == "c" } && words.hasSuffix("c"), "\(most)")
        }
        // Of letters of two bytes and more none is cut in two.
        for most in 1..<12 { #expect(feed(["çığöşü", "ğğğ"], most).text.allSatisfy { "çığöşü".contains($0) }, "\(most)") }
    }

    /// However it comes in pieces, long after its beginning was let go: what all of it at once gives.
    @Test func whatIsAddedBitByBitIsWhatAllOfItGives() {
        let kinds: [(name: String, part: (Int) -> String)] = [
            ("short lines", { "line \($0)\n" }),
            ("a colour left open across lines", { "\u{1b}[3\($0 % 8)mline \($0)\n" }),
            ("redraws and split codes", { ["10%", "\r\u{1b}[3", "1m20%", "\r\n"][$0 % 4] }),
            ("lines longer than what is kept", { $0 % 40 == 0 ? String(repeating: "z", count: 300) : "\($0)\n" }),
            ("one very large piece", { $0 == 100 ? String(repeating: "big\n", count: 500) : "\($0)\n" }),
        ]
        for (name, part) in kinds {
            let parts = (0..<400).map(part)
            let bits = feed(parts, 200)
            #expect(bits.text.utf8.count <= 200 + 16, "\(name)")
            let (end, all) = (Printed.words(bits.text), Printed.words(parts.joined()))
            #expect(all.hasSuffix(end) && end.utf8.count > 100, "\(name)")
        }
    }

    @Test func lettersAloneLoseNothingThatIsNone() {
        let names = "0 Bo\u{9e}ena\n1 Anna\n2 c\u{9c}ur\n3 x"
        #expect(Printed.words(names) == names)
        #expect(Printed.words("\u{1b}[1;32m   Compiling\u{1b}[0m orbit\r\n 10%\r100%\n") == "   Compiling orbit\n100%\n")
    }

    @Test func coloursAreReadHoweverTheyAreWritten() {
        func looks(_ text: String) -> [Printed.Pen] { Printed.lines(text).joined().map(\.pen) }
        var (bold, red) = (Printed.Pen(), Printed.Pen())
        bold.bold = true
        (red.bold, red.ink) = (true, .named(1))
        #expect(looks("\u{1b}[1;31ma\u{1b}[39mb\u{1b}[mc") == [red, bold, Printed.Pen()])
        let inks = looks("\u{1b}[38;5;196ma\u{1b}[38;2;1;2;3mb\u{1b}[38:2::12:34:56mc\u{1b}[38;5;244md\u{1b}[91me\u{1b}[31mf").map(\.ink)
        #expect(inks == [.named(196), .mixed(0x010203), .mixed(0x0c2238), .named(244), .named(9), .named(1)])
        // One that asks for what no colour is changes nothing.
        #expect(looks("\u{1b}[32;38;5;999;1mx").map(\.ink) == [.named(2)])
        let last = looks("\u{1b}[4:3mx\u{1b}[4:0my\u{1b}[7;9mz")
        #expect(last.map(\.underline) == [true, false, false] && last[2].inverse && last[2].strike)
    }

    @Test func aLineIsItsPiecesAndAfterVeryManyTheRestIsOne() {
        let lines = Printed.lines("a\u{1b}[31mb\nc\n\n\u{1b}[0md\n\n")
        #expect(lines.map(\.count) == [2, 1, 0, 1])
        #expect(lines[1].map(\.words) == ["c"] && lines[1][0].pen.ink == .named(1))
        let many = Printed.lines(String(repeating: "\u{1b}[31mx\u{1b}[32my", count: 2_000)).joined()
        #expect(many.count == Printed.pieces + 1 && many.last?.pen == Printed.Pen())
        #expect(many.map(\.words).joined() == String(repeating: "xy", count: 2_000))
        #expect(Printed.lines("") == [[]] && Printed.lines("\n\n") == [[]])
    }

    /// Output that nothing good prints, and very much of it, is read in a time in step with its length.
    @Test func hostileOutputIsReadInAMoment() {
        for raw in [
            String(repeating: "\u{1b}[", count: 100_000), String(repeating: "\u{1b}P", count: 100_000),
            String(repeating: "\u{1b}]0;", count: 60_000), String(repeating: "\r\u{1b}[K|", count: 60_000),
            String(repeating: "\t\r", count: 60_000), String(repeating: "\u{1b}[999999999Cx\r", count: 20_000),
            String(repeating: "\u{8}", count: 200_000), String(repeating: "\u{1b}[31mx", count: 50_000),
        ] {
            let began = ContinuousClock.now
            _ = Printed.lines(raw)
            #expect(ContinuousClock.now - began < .seconds(6), "\(raw.unicodeScalars.prefix(4).map(\.value))")
        }
    }
}
