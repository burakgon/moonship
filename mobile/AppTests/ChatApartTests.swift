import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What stands apart from the words around it in an answer: remarks, what is folded, notes, and a page as code.
@MainActor @Suite(.serialized) struct ChatApartTests {
    private func answer(_ id: String, _ text: String) -> [String: Any] {
        ["id": id, "kind": "text", "turn": "t", "text": text]
    }
    private func shows(_ text: String) async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.begin(with: [
            ["id": "u", "kind": "user", "text": "How does it work?"],
            ["id": "t", "kind": "turn", "began": 1000, "ms": 9000, "end": "done"], answer("a", text),
        ])
        try await talk.appear()
        return talk
    }

    @Test func aRemarkSaysWhatItIs() async throws {
        let talk = try await shows("> [!WARNING]\n> The table is written anew.")
        defer { talk.end() }
        try await talk.until { talk.reads(String(localized: "Warning")) }
        #expect(talk.reads("The table is written anew.") && !talk.reads("[!WARNING]"))
        for theme in [Theme.dark, .light] { #expect(MarkdownRemark.allCases.allSatisfy { $0.rgb(theme) != theme.background }) }
    }

    @Test func whatIsFoldedOpensAndStaysOpen() async throws {
        let talk = try await shows("<details><summary>All of them</summary>\n\nOne, two and three.\n\n</details>\n\nThe end.")
        defer { talk.end() }
        try await talk.until { talk.reads("All of them") }
        #expect(!talk.reads("One, two and three."))
        try await talk.press("chat-folded")
        try await talk.until { talk.reads("One, two and three.") }
        try await Task.sleep(for: .milliseconds(300))
        // The rows under it have made room for it.
        let title = try #require(talk.frame("chat-folded")), inside = try #require(talk.frame(saying: "One, two and three."))
        let end = try #require(talk.frame(saying: "The end."))
        #expect(title.maxY <= inside.minY + 1 && inside.maxY <= end.minY + 1)
        // It is so as the chat is come back to.
        try await talk.leave()
        try await talk.appear()
        #expect(talk.reads("One, two and three."))
        try await talk.press("chat-folded")
        try await talk.until { !talk.reads("One, two and three.") }
    }

    @Test func notesStandAtTheFoot() async throws {
        let talk = try await shows("It is kept twice.[^1]\n\n[^1]: Once in the store.")
        defer { talk.end() }
        try await talk.until { talk.reads("Once in the store.") }
        #expect(talk.reads(String(localized: "Note \("1")")) && !talk.reads("[^1]"))
    }

    @Test func aPageWrittenAsCodeIsSeenSealed() async throws {
        let talk = try await shows("```html\n<!doctype html>\n<html><body><h1>Orbit</h1><script>go()</script></body></html>\n```")
        defer { talk.end() }
        try await talk.until { talk.shows("chat-code-preview") }
        #expect(!talk.shows("chat-code-page"))
        try await talk.press("chat-code-preview")
        try await talk.until { talk.shows("chat-code-page") }
        try await talk.press("chat-code-preview")
        try await talk.until { !talk.shows("chat-code-page") }
        // Nothing of it runs, and it loads nothing.
        let page = VisualRules.sealed("<h1>Orbit</h1>")
        #expect(page.contains("script-src 'none'") && page.contains("default-src 'none'") && !page.contains("https://"))
        // It was no page that is asked of the computer.
        #expect(talk.asked("visual").isEmpty)
    }
}
