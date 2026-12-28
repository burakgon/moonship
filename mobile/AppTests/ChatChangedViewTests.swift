import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// An edit as it stands in its step.
@MainActor @Suite(.serialized) struct ChatChangedViewTests {
    private func shows(_ diff: String, more: [String: Any] = [:]) async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.host.facts[5] = {
            var facts = Facts(id: 5)
            facts.folder = "/shop"
            return facts
        }()
        talk.working = true
        talk.begin(with: [
            ["id": "t", "kind": "turn", "began": 1],
            [
                "id": "s", "kind": "step", "turn": "t", "verb": "edit", "title": "Edited", "what": "src/a.rs", "state": "done",
                "diff": diff,
            ].merging(more) { $1 },
        ])
        try await talk.reach()
        talk.feed.opens(try #require(talk.feed.items.first { $0.id == "s" }), in: "t")
        try await talk.appear()
        try await talk.until { talk.shows("chat-change-s") }
        return talk
    }

    @Test func anEditStandsWholeWithItsLongLinesBroken() async throws {
        let long = "    let greeting = " + (1...30).map { "word\($0)" }.joined(separator: " ")
        let talk = try await shows(
            "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -7,3 +7,3 @@\n fn main() {\n-    let greeting = 1\n+\(long)\n }\n@@ -60,1 +60,1 @@\n-one\n+two\n"
        )
        defer { talk.end() }
        let (went, came) = (String(localized: "Removed"), String(localized: "Added"))
        #expect(talk.reads(went + ":     let greeting = 1") && talk.reads(came + ": " + long))
        #expect(talk.reads(String(localized: "Lines not shown")))
        let (at, window) = (try #require(talk.frame(saying: "word30")), try #require(talk.window))
        #expect(at.minX >= 0 && at.maxX <= window.bounds.maxX && at.height > 80, "\(at)")
        // Its name leads to the file.
        #expect(talk.isButton("src/a.rs"))
    }

    /// The rest of a very long one is on the page of its file.
    @Test func aVeryLongOneSaysHowMuchMoreThereIs() async throws {
        let talk = try await shows(
            "--- /dev/null\n+++ b/src/a.rs\n@@ -0,0 +1,900 @@\n" + (1...900).map { "+line \($0)" }.joined(separator: "\n") + "\n")
        defer { talk.end() }
        #expect(talk.reads("line 400\n") && !talk.reads("line 401") && talk.reads(ChatAsk.moreLines(500)))
    }

    /// Each of its rows is drawn on one line of its text, whatever stands in it.
    @Test func whatIsWiderThanALetterBreaksNoRowAgain() {
        let words = ["日本語の長い行です。", "👍🏽🇹🇷✅", "çığöşü ÇIĞÖŞÜ", "مرحبا بالعالم", "ｆｕｌｌ　ｗｉｄｔｈ"]
        let text = words.map { String(repeating: $0, count: 9) }
        let rows = ChatChangedRows.of("@@ -1,0 +1,5 @@\n" + text.map { "+" + $0 }.joined(separator: "\n"), letters: 40, numbered: true)
        let parts = rows.files.flatMap(\.places).flatMap(\.parts)
        for part in parts {
            #expect(String(part.words.characters).split(separator: "\n", omittingEmptySubsequences: false).count == part.kinds.count)
        }
        let plain = parts.map { String($0.words.characters) }.joined()
        for letter in Set(text.joined()) where !letter.isWhitespace { #expect(plain.contains(letter), "\(letter)") }
        // What joins letters unseen is named, as wherever something is about to be trusted.
        let joined = ChatChangedRows.of("@@ -1,0 +1,1 @@\n+👩\u{200D}👧", letters: 40, numbered: true).files[0].places[0].parts[0]
        #expect(String(joined.words.characters).contains("‹U+200D›"))
    }
}
