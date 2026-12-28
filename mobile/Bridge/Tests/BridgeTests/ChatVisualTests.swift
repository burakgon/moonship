import Foundation
import Testing

@testable import MoonshipBridge

/// The cases of the line that shows a page, the same for every client.
private func cases(_ name: String) -> [[String: Any]] {
    let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .appending(path: "crates/moonship/tests/markdown/pages.json")
    let all = (try? Data(contentsOf: file)).flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }
    return all?[name] as? [[String: Any]] ?? []
}

@Suite struct ChatVisualTests {
    @Test func theSharedCasesAreThere() {
        #expect(cases("lines").count >= 69 && cases("long").count >= 5)
        #expect(cases("answers").count >= 18 && cases("coming").count >= 15)
    }

    @Test func aLineShowsAPageOnlyWhenTheWholeOfItSaysSo() throws {
        for one in cases("lines") {
            let line = try #require(one["line"] as? String), why = one["why"] as? String
            let page = (one["page"] as? [String: String]).map { DrawnPage(file: $0["file"] ?? "", title: $0["title"] ?? "") }
            #expect((page == nil) == (why != nil), "\(line)")
            #expect(ChatVisual.named(line) == page, "\(line): \(why ?? "is one")")
        }
        for one in cases("long") {
            let name = try #require(one["name"] as? Int)
            var line = "::moonship-visual{file=\"\(String(repeating: "ö", count: name - 5)).html\""
            line += " title=\"\(String(repeating: "ğ", count: one["title"] as? Int ?? 1))\""
            if let whole = one["line"] as? Int { line += String(repeating: " ", count: whole - 1 - line.unicodeScalars.count) }
            #expect((ChatVisual.named(line + "}") != nil) == (one["page"] as? Bool), "\(one["about"] as? String ?? "")")
        }
    }

    @Test func anAnswerShowsItsPagesAndIsCopiedWithoutTheirLines() throws {
        for one in cases("answers") {
            let md = try #require(one["md"] as? String), name = one["name"] as? String ?? ""
            let titles = one["pages"] as? [String]
            #expect(ChatVisual.pages(md).map(\.title) == titles, "\(name)")
            #expect(ChatVisual.without(md) == one["plain"] as? String, "\(name)")
            // Where it is drawn they stand among its blocks, and nothing of a line is read twice.
            let blocks = ChatVisual.blocks(md)
            #expect(blocks.compactMap { if case .page(let page) = $0 { page.title } else { nil } } == titles, "\(name)")
            let words = blocks.filter { if case .page = $0 { false } else { true } }
            if titles?.isEmpty == false { #expect(words == plain(md), "\(name)") } else { #expect(words == ChatMarkdown.blocks(md)) }
        }
    }

    /// The blocks of the words between the pages of an answer, each read by itself.
    private func plain(_ md: String) -> [MarkdownBlock] {
        var from = md.startIndex, all = [MarkdownBlock]()
        for one in ChatVisual.placed(md[...]) {
            all += ChatMarkdown.blocks(String(md[from..<one.line.lowerBound]))
            from = one.line.upperBound
        }
        return all + ChatMarkdown.blocks(String(md[from...]))
    }

    @Test func theLastLineWaitsWhileItMayBecomeOne() throws {
        for one in cases("coming") {
            let md = try #require(one["md"] as? String), shown = try #require(one["shown"] as? String)
            #expect(String(ChatVisual.coming(md)) == shown, "\(md)")
            #expect(ChatVisual.blocks(md, open: true) == ChatVisual.blocks(shown, open: true), "\(md)")
        }
    }

    /// While it is written nobody sees a letter of the line, and with its end the page has its place,
    /// which it keeps whatever comes under it.
    @Test func aLineThatIsBeingWrittenIsNotSeenBeforeItIsAPage() {
        let line = "::moonship-visual{file=\"a.html\" title=\"Süre\"}"
        let whole = "Here:\n\n" + line + "\nThe *north* is slowest, and\n\n- the south\n- is not\n\nSo.\n"
        var reading = AnswerReading()
        for end in whole.indices.dropFirst() {
            let text = String(whole[..<end])
            let blocks = reading.blocks(of: text, open: true)
            let isThere = text.contains(line + "\n")
            #expect(blocks.contains(.page(DrawnPage(file: "a.html", title: "Süre"))) == isThere, "\(text)")
            if text.hasPrefix("Here:") {
                #expect(blocks.first == .paragraph([MarkdownSpan("Here:")]), "\(text)")
                #expect(isThere || blocks.count == 1, "\(text)")
            }
            if isThere { #expect(blocks == ChatVisual.blocks(text, open: true), "\(text)") }
        }
        // It is one with its last letter once nothing more comes.
        #expect(ChatVisual.blocks("Here:\n\n" + line).last == .page(DrawnPage(file: "a.html", title: "Süre")))
    }

    /// An answer that shows no page is read as it ever was, however it grows.
    @Test func anAnswerWithoutAPageIsReadAsBefore() {
        let whole = "# Latency\n\nIt is `slow`:\n\n```\n::moonship-visual{file=\"a.html\"}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n"
        var (one, other) = (AnswerReading(), MarkdownReading())
        for end in whole.indices {
            #expect(one.blocks(of: String(whole[..<end]), open: true) == other.blocks(of: String(whole[..<end]), open: true))
        }
        #expect(one.blocks(of: whole) == ChatMarkdown.blocks(whole))
        // Another text in the same place: nothing of the one before is left.
        #expect(one.blocks(of: "::moonship-visual{file=\"b.html\"}") == [.page(DrawnPage(file: "b.html", title: "b"))])
        #expect(one.blocks(of: "Plain.") == ChatMarkdown.blocks("Plain."))
    }

    /// Every answer is asked with every word that comes: that takes no time.
    @Test func aLongAnswerIsAskedAtOnce() {
        let long = String(repeating: "Words of an answer that go on and on.\n", count: 6000)
        let clock = ContinuousClock()
        let took = clock.measure { for _ in 0..<200 { _ = ChatVisual.coming(long); _ = ChatVisual.placed(long[...]) } }
        #expect(took < .milliseconds(400), "\(took)")
    }
}
