import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// The window's cases, `a_link_leads_to_a_file_by_its_path_or_its_address_and_to_its_line`.
@Test(arguments: [
    ("src/render.rs", "src/render.rs", nil),
    ("./src/render.rs", "src/render.rs", nil),
    ("src/render.rs:42", "src/render.rs", 42),
    ("src/render.rs#L42", "src/render.rs", 42),
    ("/w/orbit/notes.txt:12:7", "/w/orbit/notes.txt", 12),
    ("/w/orbit/Makefile", "/w/orbit/Makefile", nil),
    ("file:///w/orbit/my%20notes%C4%9F.txt", "/w/orbit/my notesğ.txt", nil),
    ("file:///w/orbit/notes.txt#L12-L30", "/w/orbit/notes.txt", 12),
] as [(String, String, Int?)])
func aLinkLeadsToAFileAndToItsLine(target: String, path: String, line: Int?) throws {
    let link = try #require(ChatLink(target))
    #expect(link.path == path)
    #expect(link.line == line)
    // It comes back as it went through the words' own link.
    #expect(ChatLink(url: try #require(link.url)) == link)
}

@Test(arguments: [
    "file:///w/orbit/../secret.txt", "/w/../secret.txt", "../secret.txt", "//example.com/a.txt", "https://example.com/a.txt#L4",
    "https://example.com/", "mailto:a@example.com", "#usage", "usage", "",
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
