import MoonshipBridge
import SwiftUI
import Testing
import UIKit

@testable import Moonship

/// The pages that an agent drew, in the answers of a chat.
@MainActor @Suite(.serialized) struct ChatVisualTests {
    static let line = "::moonship-visual{file=\"latency-7c1e.html\" title=\"Latency by region\"}"

    static func answer(_ id: String, _ text: String, at: Int = 2) -> [String: Any] {
        ["id": id, "kind": "text", "at": at, "turn": "t", "text": text]
    }

    /// The line that shows a page is nobody's words: its page stands there by its name.
    @Test func aPageStandsInPlaceOfItsLine() async throws {
        let chat = try await ScriptedChat()
        defer { chat.end() }
        chat.begin(with: [Self.answer("a", "Look:\n\n\(Self.line)\n\nThe north is slowest.")])
        try await chat.appear()
        try await chat.until { chat.shows("chat-page") }
        #expect(chat.label("chat-page")?.contains("Latency by region") == true)
        #expect(chat.reads("The north is slowest.") && !chat.reads("moonship-visual"))
    }

    /// It is left out where the words of an answer go elsewhere, and only there: a person may write it,
    /// and a thought or a plan shows no page.
    @Test func itsLineIsNeitherCopiedNorQuotedNorMarked() async throws {
        func item(_ json: [String: Any]) throws -> ChatItem { try #require(ChatItem(json: json)) }
        let text = "Look:\n\n\(Self.line)\n\nThe north is slowest."
        let answer = try item(Self.answer("a", text))
        #expect(answer.copied == "Look:\n\nThe north is slowest.")
        #expect(ChatPiece.of(.text(answer)).map(\.words) == ["Look:", "The north is slowest."])
        #expect(try item(["id": "u", "kind": "user", "at": 1, "text": text]).copied == text)
        #expect(try item(["id": "p", "kind": "text", "at": 1, "text": text, "plan": true]).copied == text)
        #expect(try item(Self.answer("o", Self.line)).copied.isEmpty)
        let chat = try await ScriptedChat()
        defer { chat.end() }
        try await chat.appear()
        chat.feed.reply(to: answer)
        #expect(chat.feed.extras.quotes.map { $0["text"]?.string } == ["Look:\nThe north is slowest."])
    }
}
