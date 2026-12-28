import Foundation
import Testing

@testable import MoonshipBridge

private struct Case: Sendable {
    let name, md: String
    let open: Bool
    /// The blocks it gives, as the file writes them.
    let blocks: Data
}

/// The cases every Moonship client reads alike, and those of the clients
/// that draw diagrams and formulas, which tell whether a fence is still open.
private let cases = read("cases")
private let drawn = read("drawn")
/// Remarks, parts that fold, notes at the foot and small HTML.
private let more = read("more")

private func list(_ name: String) -> [[String: Any]] {
    let file = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .appending(path: "crates/moonship/tests/markdown/cases.json")
    guard let data = try? Data(contentsOf: file),
        let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
        let list = root[name] as? [[String: Any]]
    else { return [] }
    return list
}

private func read(_ name: String) -> [Case] {
    list(name).compactMap { item in
        guard let md = item["md"] as? String,
            let blocks = try? JSONSerialization.data(withJSONObject: item["blocks"] ?? [Any]())
        else { return nil }
        return Case(name: item["name"] as? String ?? "", md: md, open: item["open"] as? Bool ?? false, blocks: blocks)
    }
}

/// As the cases write them: members that are false or empty are left out.
private func plain(_ value: Any) -> Any? {
    switch value {
    case let object as [String: Any]:
        var kept = [String: Any]()
        for (key, member) in object {
            // An unchecked box is a box: its false stays.
            if key == "check" {
                kept[key] = member
            } else if let member = plain(member) {
                kept[key] = member
            }
        }
        return kept
    case let list as [Any]:
        return list.compactMap { plain($0) ?? NSNull() }
    case let number as NSNumber where CFGetTypeID(number) == CFBooleanGetTypeID():
        return number.boolValue ? true : nil
    default:
        return value
    }
}

private func json(_ spans: [MarkdownSpan]) -> [[String: Any]] {
    spans.map { span in
        var object: [String: Any] = [
            "text": span.text, "bold": span.bold, "italic": span.italic, "strike": span.strike, "code": span.code,
        ]
        for (name, has) in [
            ("sub", span.sub), ("sup", span.sup), ("under", span.under), ("mark", span.mark), ("small", span.small),
            ("note", span.note),
        ] { object[name] = has }
        if let link = span.link, !span.note { object["link"] = link }
        if let formula = span.formula { object["formula"] = formula }
        return object
    }
}

private func json(_ block: MarkdownBlock) -> [String: Any] {
    switch block {
    case .paragraph(let spans): ["kind": "paragraph", "spans": json(spans)]
    case .heading(let level, let spans): ["kind": "heading", "level": level, "spans": json(spans)]
    case .code(let lang, let text, let open, _): ["kind": "code", "lang": lang, "text": text, "open": open]
    case .formula(let text, _): ["kind": "formula", "text": text]
    case .quote(let blocks): ["kind": "quote", "blocks": blocks.map(json)]
    case .callout(let of, let blocks): ["kind": "callout", "of": of.rawValue, "blocks": blocks.map(json)]
    case .folded(let title, let open, let blocks):
        title.isEmpty
            ? ["kind": "folded", "open": open, "blocks": blocks.map(json)]
            : ["kind": "folded", "title": json(title), "open": open, "blocks": blocks.map(json)]
    case .notes(let notes):
        ["kind": "notes", "notes": notes.map { ["name": $0.name, "blocks": $0.blocks.map(json)] as [String: Any] }]
    case .list(let ordered, let start, let items):
        [
            "kind": "list", "ordered": ordered, "start": ordered ? start as Any : false,
            "items": items.map { item in
                var object: [String: Any] = ["blocks": item.blocks.map(json)]
                if let check = item.check { object["check"] = check ? true : NSNumber(value: false) }
                return object
            },
        ]
    case .rule: ["kind": "rule"]
    case .table(let align, let head, let rows):
        ["kind": "table", "align": align, "head": head.map(json), "rows": rows.map { $0.map(json) }]
    case .page(let page): ["kind": "page", "file": page.file, "title": page.title]
    case .pictures(let all): ["kind": "pictures", "of": all.map(\.target)]
    }
}

/// Where each block was written, and what goes with the answer to a plan.
private let lines = written("lines")
private let notes = written("notes")

private func written(_ name: String) -> [Data] {
    list(name).compactMap { try? JSONSerialization.data(withJSONObject: $0) }
}

private func object(_ data: Data) throws -> [String: Any] {
    try #require(JSONSerialization.jsonObject(with: data) as? [String: Any])
}

private func json(_ place: MarkdownPlace, _ block: MarkdownBlock) -> [String: Any] {
    var object: [String: Any] = ["from": place.from, "to": place.to]
    switch block {
    case .quote(let blocks): object["blocks"] = zip(place.blocks, blocks).map { json($0, $1) }
    case .callout(_, let blocks), .folded(_, _, let blocks):
        if !blocks.isEmpty { object["blocks"] = zip(place.blocks, blocks).map { json($0, $1) } }
    case .notes(let notes):
        object["notes"] = zip(place.items, notes).map { place, note in
            ["from": place.from, "to": place.to, "blocks": zip(place.blocks, note.blocks).map { json($0, $1) }]
                as [String: Any]
        }
    case .list(_, _, let items):
        object["items"] = zip(place.items, items).map { place, item in
            [
                "from": place.from, "to": place.to,
                "blocks": zip(place.blocks, item.blocks).map { json($0, $1) },
            ] as [String: Any]
        }
    default: break
    }
    return object
}

@Suite struct ChatMarkdownCases {
    @Test func theSharedCasesAreThere() {
        #expect(cases.count >= 100 && drawn.count >= 37 && lines.count >= 15 && notes.count >= 4)
    }

    /// An answer that is being written is read on from where it can change: at each word that is
    /// all the same as read as a whole. One long text of all cases, and those that change what
    /// stands before them.
    @Test func aTextThatGrowsIsReadAsTheWholeOfIt() {
        let late = ["$$\n# x\ny\n$$\n\nz", "- a\n\n-", " b\n\n  c\n- d\n\ne", "```\na\n\nb\n\nc\n```", "| a |\n", "|---|\n| b |\n\nc"]
        let whole = late.joined() + "\n\n" + (cases + drawn + more.filter { !$0.open }).map(\.md).joined(separator: "\n\n")
        var reading = MarkdownReading()
        var (said, at) = ("", whole.startIndex)
        var steps = 1
        while at < whole.endIndex {
            // The first letters one by one, then as an agent's words come.
            let next = whole.index(at, offsetBy: said.count < 90 ? 1 : 11 + steps % 7, limitedBy: whole.endIndex) ?? whole.endIndex
            said += whole[at..<next]
            (at, steps) = (next, steps + 1)
            guard reading.blocks(of: said, open: true) == ChatMarkdown.blocks(said, open: true) else {
                Issue.record("not the same after \(said.suffix(60))")
                return
            }
        }
        #expect(reading.blocks(of: said) == ChatMarkdown.blocks(said) && steps > 200)
        // Another text in its place is read from its beginning.
        #expect(reading.blocks(of: "# b\n\nc", open: true) == ChatMarkdown.blocks("# b\n\nc", open: true))
    }

    @Test(arguments: lines.indices)
    func aBlockIsOnTheLinesItWasWrittenOn(_ index: Int) throws {
        let item = try object(lines[index])
        let md = try #require(item["md"] as? String)
        let read = ChatMarkdown.placed(md)
        #expect(read.blocks == ChatMarkdown.blocks(md) && read.blocks.count == read.places.count)
        let have = NSArray(array: zip(read.places, read.blocks).map { json($0, $1) })
        let want = NSArray(array: item["lines"] as? [Any] ?? [])
        #expect(want == have, "\(item["name"] ?? "")\nwant \(want)\nhave \(have)")
    }

    @Test(arguments: notes.indices)
    func theNotesOnAPlanGoWithItsAnswerAsWritten(_ index: Int) throws {
        let item = try object(notes[index])
        let md = try #require(item["md"] as? String)
        let written = try (item["notes"] as? [[String: Any]] ?? []).map { note in
            let from = try #require(note["from"] as? Int)
            let to = try #require(note["to"] as? Int)
            return try #require(
                PlanNote(on: from...to, of: "p", saying: md, asked: "a", text: note["text"] as? String ?? ""))
        }
        #expect(PlanNote.message(written, with: item["words"] as? String ?? "") == item["message"] as? String)
        // Each of them is found in it again, and no other.
        let message = try #require(item["message"] as? String)
        #expect(written.allSatisfy { $0.went(with: message) })
        #expect(!written.contains { $0.went(with: "My notes on your plan.") })
    }

    @Test(arguments: cases.indices)
    func aCaseReadsAsWritten(_ index: Int) throws {
        try reads(cases[index]) { block in
            var block = block
            block["open"] = nil
            return block
        }
    }

    @Test(arguments: drawn.indices)
    func aCaseOfWhatIsDrawnReadsAsWritten(_ index: Int) throws {
        try reads(drawn[index]) { $0 }
    }

    @Test(arguments: more.indices)
    func aCaseOfWhatStandsApartReadsAsWritten(_ index: Int) throws {
        try reads(more[index]) { block in
            var block = block
            if block["kind"] as? String == "code" { block["open"] = nil }
            return block
        }
    }

    @Test func whatStandsApartIsOnTheLinesItWasWrittenOn() throws {
        var told = 0
        for item in list("more") {
            guard let md = item["md"] as? String, let lines = item["lines"] as? [Any] else { continue }
            let read = ChatMarkdown.placed(md)
            #expect(NSArray(array: lines) == NSArray(array: zip(read.places, read.blocks).map { json($0, $1) }), "\(item["name"] ?? "")")
            told += 1
        }
        #expect(told > 3 && more.count > 40)
    }

    /// A picture in a link is the words of that, as the badges of a project are written.
    @Test func aBadgeIsTheWordsOfItsLink() {
        let spans = ChatMarkdown.inline("[![Build](https://ci.example/b.svg)](https://ci.example) and [![](c.svg) Log](l.md)")
        #expect(spans.map(\.text) == ["Build", " and ", "c.svg", " Log"])
        #expect(spans.map(\.link) == ["https://ci.example", nil, "l.md", "l.md"])
        #expect(spans.map(\.badge) == [true, false, true, false] && !spans.contains(where: \.picture))
        #expect(ChatMarkdown.inline("![not a link").map(\.text) == ["![not a link"])
    }

    private func reads(_ item: Case, as told: ([String: Any]) -> [String: Any]) throws {
        let expected = plain(try JSONSerialization.jsonObject(with: item.blocks))
        let got = plain(ChatMarkdown.blocks(item.md, open: item.open).map(json).map(told))
        let want = NSArray(array: expected as? [Any] ?? [])
        let have = NSArray(array: got as? [Any] ?? [])
        #expect(want == have, "\(item.name)\nwant \(want)\nhave \(have)")
    }
}

/// Texts that anyone can write into a comment or an agent into its answer, made to ask for more work than they have
/// letters: each in the size it is asked for.
private struct Made: Sendable, CustomTestStringConvertible {
    let testDescription: String
    let text: @Sendable (_ size: Int) -> String

    init(_ name: String, _ text: @escaping @Sendable (_ size: Int) -> String) {
        testDescription = name
        self.text = text
    }

    /// `unit` again and again between `head` and `tail`.
    init(_ name: String, _ unit: String, after head: String = "", before tail: String = "") {
        self.init(name) { size in
            head + String(repeating: unit, count: (size - head.utf8.count - tail.utf8.count) / unit.utf8.count) + tail
        }
    }

    static let all = [
        Made("formulas that share one end", "\\[x\n", before: "\\]"),
        Made("formulas that share one end in a list", "\\[x\n", after: "- x\n", before: "\\]"),
        Made("formulas that share one end in quotes", "> > > \\[x\n", before: "> > > \\]"),
        Made("formulas without an end", "\\[x\n"),
        Made("formulas between $$", "$$x\n", before: "$$"),
        Made("$$ alone on each line", "$$\n"),
        Made("fences", "```\n"),
        Made("fences in fences", "~~~a\n```b\n"),
        Made("fences in a list", "- ```\n"),
        Made("a table of short rows") { size in
            let wide = size / 8
            return String(repeating: "|a", count: wide) + "\n" + String(repeating: "|-", count: wide) + "\n"
                + String(repeating: "|\n", count: size / 4)
        },
        Made("a table's line without its table", "|a", before: "\n|-"),
        Made("quotes in quotes", ">"),
        Made("lists in lists", "- "),
        Made("quotes and lists in each other", "> - > - > - x\n"),
        Made("blank lines in a list", "\n", after: "- a\n"),
        Made("numbers", "1. "),
        Made("#", "#"),
        Made("dashes", "-"),
        Made("spaces", " ", before: "a"),
        Made("backslashes", "\\"),
        Made("*", "*"),
        Made("~", "~"),
        Made("backticks", "`"),
        Made("$", "$"),
        Made("* and _", "*_"),
        Made("emphasis that only more marks close", "*a** "),
        Made("emphasis that only more marks close, in words", "_a__ "),
        Made("emphasis that nothing closes", "~~a **b *c "),
        Made("code after a backtick that is a letter", "\\``"),
        Made("code that is not closed") { size in
            // Every run of backticks is of a length of its own.
            let runs = (1..<Int((2 * Double(size)).squareRoot())).map { String(repeating: "`", count: $0) }
            return runs.joined(separator: "a")
        },
        Made("[", "["),
        Made("![", "!["),
        Made("[ with one end", "[a", before: "]"),
        Made("brackets in brackets") { size in
            String(repeating: "[", count: size / 2) + String(repeating: "]", count: size / 2)
        },
        Made("links in targets", "[a]("),
        Made("links in targets of <", "[a](<"),
        Made("links before one title") { size in
            String(repeating: "[a](", count: size / 8) + String(repeating: " ", count: size / 4) + "\""
                + String(repeating: "a", count: size / 4)
        },
        Made("the same link", "[a](b)"),
        Made("<", "<a"),
        Made("< with one end", "<a", before: ">"),
        Made("< of a scheme", "<ab:"),
        Made("an address and )", ")", after: "https://x"),
        Made("an address and (", "(", after: "https://x"),
        Made("addresses", "http://"),
        Made("prices", "$5 "),
        Made("formulas in a line without an end", "\\(a "),
        Made("formulas in a cell that a | ends", "\\(", after: "|a|\n|-|\n|", before: "\\|\\)|"),
        Made("$ in a cell that a | ends", "$a\\|", after: "|a|\n|-|\n|"),
    ]
}

/// One after another: all at once they would keep the tests that wait for a moment from theirs.
@Suite(.serialized) struct ChatMarkdownWork {
    /// What this thread has done so far, in instructions: the same however busy the computer is.
    private func instructions() throws -> UInt64 {
        typealias Counts = @convention(c) (_ kind: Int32, _ into: UnsafeMutableRawPointer, _ size: Int) -> Int32
        let found = try #require(dlsym(UnsafeMutableRawPointer(bitPattern: -2), "thread_selfcounts"))
        var said: [UInt64] = [0, 0]
        try #require(unsafeBitCast(found, to: Counts.self)(1, &said, 16) == 0)
        return said[0]
    }

    /// What is read stands in a chat or under a pull request, and is read before the page shows: four times the text is
    /// four times the work, not sixteen times.
    @Test(arguments: Made.all, [false, true])
    fileprivate func aTextTakesWorkInStepWithItsLength(_ made: Made, open: Bool) throws {
        var before: UInt64?
        for size in [4 << 10, 16 << 10, 64 << 10] {
            let text = made.text(size)
            let began = try instructions()
            _ = ChatMarkdown.blocks(text, open: open)
            let work = try instructions() - began
            if let before { try #require(work < 7 * before, "\(size) letters: \(work) after \(before)") }
            before = work
        }
    }

    /// Rows are as long as their table's head: those that would be given more cells than any table needs are text.
    @Test func rowsMuchTooShortForTheirTableAreText() throws {
        let head = String(repeating: "|a", count: 1000) + "\n" + String(repeating: "|-", count: 1000) + "\n"
        let blocks = ChatMarkdown.blocks(head + String(repeating: "|x|\n", count: 5000))
        guard case .table(_, let names, let rows)? = blocks.first, case .paragraph(let spans)? = blocks.last else {
            Issue.record("\(blocks.count) blocks")
            return
        }
        #expect(blocks.count == 2 && names.count == 1000 && rows.count == 10 && rows.allSatisfy { $0.count == 1000 })
        #expect(spans.map(\.text).joined() == Array(repeating: "|x|", count: 4990).joined(separator: "\n"))
    }
}
