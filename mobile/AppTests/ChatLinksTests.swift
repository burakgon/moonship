import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// The window's cases, `a_link_leads_to_a_file_by_its_path_or_its_address_and_to_its_line`.
@Test(
    arguments: [
        ("src/render.rs", "src/render.rs", nil),
        ("./src/render.rs", "src/render.rs", nil),
        ("src/render.rs:42", "src/render.rs", 42),
        ("src/render.rs#L42", "src/render.rs", 42),
        ("/w/orbit/notes.txt:12:7", "/w/orbit/notes.txt", 12),
        ("/w/orbit/Makefile", "/w/orbit/Makefile", nil),
        ("file:///w/orbit/my%20notes%C4%9F.txt", "/w/orbit/my notesğ.txt", nil),
        ("file:///w/orbit/notes.txt#L12-L30", "/w/orbit/notes.txt", 12),
        ("../server/src/draw.rs:4", "../server/src/draw.rs", 4),
        ("../../server/draw.rs#L7", "../../server/draw.rs", 7),
        ("~/orbit/notes.txt:12", "~/orbit/notes.txt", 12),
    ] as [(String, String, Int?)])
func aLinkLeadsToAFileAndToItsLine(target: String, path: String, line: Int?) throws {
    let link = try #require(ChatLink(target))
    #expect(link.path == path)
    #expect(link.line == line)
    // It comes back as it went through the words' own link.
    #expect(ChatLink(url: try #require(link.url)) == link)
}

@Test(arguments: [
    "file:///w/orbit/../secret.txt", "/w/../secret.txt", "~/../secret.txt", "src/../draw.rs", "../a/../b.rs", "../",
    "..", "../..", "//example.com/a.txt", "https://example.com/a.txt#L4", "https://example.com/",
    "mailto:a@example.com", "#usage", "usage", "",
])
func whatIsNoFileIsLeftToTheSystem(target: String) {
    #expect(ChatLink(target) == nil)
}

@Test func aFileIsFoundInItsProjectFromTheChatsFolder() throws {
    let here = try #require(ChatLink("src/render.rs:3"))
    #expect(here.inside("/w/orbit", from: "/w/orbit/crates/app") == "crates/app/src/render.rs")
    #expect(here.inside("/w/orbit", from: "/w/orbit") == "src/render.rs")
    #expect(here.inside("/w/other", from: "/w/orbit") == nil)
    let whole = try #require(ChatLink("/w/orbit/README.md"))
    #expect(whole.inside("/w/orbit", from: "/tmp") == "README.md")
    #expect(whole.inside("/w/orb", from: "/tmp") == nil)
    #expect(try #require(ChatLink("/w/orbit")).inside("/w/orbit", from: "/tmp") == nil)
    // Out of the chat's folder, and out of the project.
    let over = try #require(ChatLink("../../README.md"))
    #expect(over.inside("/w/orbit", from: "/w/orbit/crates/app") == "README.md")
    #expect(over.inside("/w/orbit", from: "/w/orbit") == nil && over.inside("/w/orbit", from: "/") == nil)
    // Under the home folder of whoever has the project.
    let home = try #require(ChatLink("~/orbit/README.md"))
    for root in ["/home/dev/orbit", "/Users/ada/orbit", "/root/orbit"] {
        #expect(home.inside(root, from: "/tmp") == "README.md", "\(root)")
    }
    #expect(home.inside("/srv/orbit", from: "/srv/orbit") == nil)
}

/// Where an agent works in one repository of a project and another lies beside it.
private let both = CodeFiles(from: "/home/dev/web", folders: ["/home/dev/web", "/home/dev/server"])
private typealias Underline = AttributeScopes.SwiftUIAttributes.UnderlineStyleAttribute

@Test(arguments: [
    "src/draw.rs", "draw.rs:12", "../server/src/draw.rs:12", "../server/README.md", "/home/dev/server/src/draw.rs",
    "~/server/src/draw.rs", "/home/dev/web/Makefile:3", "file:///home/dev/web/a.txt",
])
func codeThatNamesAFileOfTheProjectOpensIt(code: String) throws {
    #expect(both.file(code) == ChatLink(code) && both.file(code) != nil)
    // Its look is that of all code: neither the colour nor the line of a link.
    let blocks = ChatMarkdown.blocks("See `\(code)`, `cargo test` and [this](\(code)).")
    guard case .paragraph(let spans)? = blocks.first else {
        Issue.record("\(blocks)")
        return
    }
    let words = ChatSpans.attributed(spans, theme: .dark, files: both, ink: .red)
    func run(_ text: String) throws -> AttributedString.Runs.Run {
        try #require(words.runs.first { String(words[$0.range].characters) == text })
    }
    #expect(try run(code).link.flatMap(ChatLink.init(url:)) == ChatLink(code))
    #expect(try run(code)[Underline.self] == nil)
    #expect(try run(code)[AttributeScopes.SwiftUIAttributes.ForegroundColorAttribute.self] == .red)
    #expect(try run("cargo test").link == nil)
    #expect(try run("this")[Underline.self] == .single)
    // Outside of a conversation nothing says where it would be.
    let elsewhere = ChatSpans.attributed(spans, theme: .dark)
    #expect(elsewhere.runs.compactMap(\.link).count == 1)
}

@Test(arguments: [
    "cargo test", "src/app", "/compact", "/api/v1/users", "/etc/hosts", "/etc/hosts.allow", "../notes/a.md",
    "/home/dev/web", "/home/dev/web/src", "/home/dev/server-old/a.md", "https://example.com/a.txt", "--all", "",
])
func codeThatNamesNoFileOfTheProjectStaysWords(code: String) {
    #expect(both.file(code) == nil)
}

/// The window's cases, `plain_words_that_name_a_file_are_a_link_and_code_and_parts_of_words_stay`.
@Test func plainWordsThatNameAFileAreALinkAndCodeAndPartsOfWordsStay() {
    func links(_ text: String, _ words: String...) -> [String] {
        let files = words.compactMap { words in
            let path = "/w/" + words.prefix { $0 != ":" }
            return LinkedFile(.object(["words": .string(words), "path": .string(path), "line": .number(7)]))
        }
        func spans(_ block: MarkdownBlock) -> [MarkdownSpan] {
            switch block {
            case .paragraph(let spans), .heading(_, let spans): spans
            case .quote, .callout, .list, .notes: block.inside.map(\.block).flatMap(spans)
            case .folded(let title, _, let blocks): title + blocks.flatMap(spans)
            case .table(_, let head, let rows): (head + rows.flatMap(\.self)).flatMap(\.self)
            case .code, .formula, .rule, .page, .pictures: []
            }
        }
        let before = ChatMarkdown.blocks(text), after = before.map { $0.linking(files) }
        // Its words stay as they are.
        #expect(before.flatMap(spans).map(\.text).joined() == after.flatMap(spans).map(\.text).joined())
        return after.flatMap(spans).compactMap { span in span.link.map { "\(span.text) > \($0)" } }
    }
    let one = "src/a.rs > /w/src/a.rs#L7", line = "src/a.rs:7 > /w/src/a.rs#L7"
    #expect(links("Look at src/a.rs, src/a.rs:7 and **src/a.rs**.", "src/a.rs", "src/a.rs:7") == [one, line, one])
    #expect(links("- `src/a.rs` and [src/a.rs](b.rs)\n- x/src/a.rs or src/a.rs2", "src/a.rs") == ["src/a.rs > b.rs"])
    #expect(links("| File |\n|---|\n| src/a.rs |", "src/a.rs") == [one])
    #expect(links("> See (src/a.rs) … src/a.rs.\n\n# src/a.rs", "src/a.rs") == [one, one, one])
    #expect(links("Look at src/a.rs").isEmpty)
    #expect(ChatLink("/w/my notes/a.md#L7") == ChatLink(url: ChatLink("/w/my notes/a.md:7")!.url!))
}

/// The files that answers name are asked for as those are in sight, and once more when their
/// turn is over; one that no press opens from here stays words.
@MainActor @Test func theFilesOfAnAnswerInSightAreAskedForOnceAndOnceMoreAtTheEndOfItsTurn() async throws {
    let talk = try await ScriptedChat()
    defer { talk.end() }
    talk.hello = ["paths": true]
    let named = #"{"words":"src/a.rs:7","path":"/shop/src/a.rs","line":7},{"words":"/etc/hosts","path":"/etc/hosts"}"#
    talk.answers["paths"] = #""paths":{"i1":[\#(named)]}"#
    func turn(_ end: String? = nil) -> [[String: Any]] {
        [
            ["id": "t1", "kind": "turn", "began": 1].merging(end.map { ["end": $0, "ms": 9_000] } ?? [:]) { $1 },
            ["id": "i2", "kind": "text", "turn": "t1", "text": "I look at it first."],
            ["id": "i1", "kind": "text", "turn": "t1", "text": "I changed src/a.rs:7, as /etc/hosts says."],
        ]
    }
    talk.begin(with: turn())
    try await talk.appear()
    let place = CodeFiles(from: "/shop", folders: ["/shop"])
    func links() -> [String] {
        let blocks = ChatMarkdown.blocks("I changed src/a.rs:7, as /etc/hosts says.")
        let linked = talk.feed.linked.linked(blocks, of: "i1", in: place)
        guard case .paragraph(let spans)? = linked.first else { return [] }
        return spans.compactMap(\.link)
    }
    try await talk.until { links() == ["/shop/src/a.rs#L7"] }
    #expect(talk.asked("paths").map { $0["of"] as? [String] } == [["i1"]])
    talk.begin(with: turn("done"))
    try await talk.until { talk.asked("paths").count == 2 }
    #expect(talk.asked("paths").last?["of"] as? [String] == ["i1"])
}

/// What an agent or a stranger wrote opens a file, a page or a letter,
/// and no other app: a press runs nothing.
@Test func wordsLeadToFilesPagesAndLettersAlone() {
    for target in ["https://example.com/a?b=c#d", "http://localhost:3000", "mailto:hello@example.com"] {
        #expect(ChatLink.outside(target) != nil, "\(target)")
    }
    let others = [
        "shortcuts://run-shortcut?name=a", "moonship://pair", "tel:+905550000000", "sms:123", "facetime:a@b.c",
        "itms-apps://a", "javascript:alert(1)", "file:///etc/hosts", "https://user:secret@example.com", "#usage",
        "",
    ]
    for target in others {
        #expect(ChatLink.outside(target) == nil, "\(target)")
        let spans = ChatMarkdown.blocks("See [this](\(target)) now.")
        guard case .paragraph(let said)? = spans.first else { continue }
        let links = ChatSpans.attributed(said, theme: .dark).runs.compactMap(\.link)
        #expect(links.allSatisfy { ChatLink(url: $0) != nil }, "\(target)")
    }
}
