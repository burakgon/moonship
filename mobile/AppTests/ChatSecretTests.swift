import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// A key that the agent asks for goes once to its computer, and is in nothing that is kept here.
@MainActor @Suite(.serialized) struct ChatSecretTests {
    /// In the form of a service's, and of none.
    private static let key = "npm_" + "aB3dEF7hiJ9kLMn0pQRs" + "tU1vWXy2zAb4cDEf"

    private func card(_ id: String = "k1", fields: [[String: Any]]? = nil) -> [String: Any] {
        [
            "id": id, "kind": "ask", "of": "secret", "title": "npm token", "why": "To publish notes.",
            "url": "https://www.npmjs.com/settings",
            "fields": fields ?? [["id": "NPM_TOKEN", "name": "npm token", "secret": true, "needed": true]],
        ]
    }

    @Test func itGoesOnceAndOnlyItsNameStays() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let item = try await talk.ask(card())
        let (feed, secret) = (talk.feed, try #require(ChatSecret(item)))
        #expect(secret.site == "npmjs.com" && talk.shows("ask-key-NPM_TOKEN") && talk.reads("To publish notes."))
        // Nothing goes of an empty one.
        await feed.give(secret)
        #expect(talk.asked("answer").isEmpty)
        feed.keys["k1", "NPM_TOKEN"] = " \(Self.key)\n"
        // Refused, it stands there as it was typed.
        talk.refuses["answer"] = "It could not be kept."
        await feed.give(secret)
        #expect(feed.keys["k1", "NPM_TOKEN"].contains(Self.key) && feed.refused["k1"] != nil)
        talk.refuses = [:]
        try await talk.press("ask-key-save")
        try await talk.until { talk.asks.isEmpty && feed.asked == nil }
        #expect(talk.asked("answer").last?["secret"] as? [String: String] == ["NPM_TOKEN": Self.key])
        #expect(feed.keys.asks.isEmpty && feed.fieldNote == nil && feed.draft.isEmpty)
        let done = try #require(feed.items.first { $0.id == "k1" })
        let line = ChatAsk.line(done, said: nil, me: "x", device: "iPhone")
        #expect(line.hasPrefix(String(localized: "Kept private: \("npm token")")) && !line.contains(Self.key))
        #expect(ChatAsk.sign(done) == "checkmark.circle" && !String(reflecting: feed.keys).contains(Self.key))
    }

    @Test func oneThatIsPastedIntoTheMessageGoesOnTheCard() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let feed = talk.feed
        feed.change(to: "Publish it ")
        feed.change(to: "Publish it " + Self.key)
        // Nobody asks for one: it is a word like any other.
        #expect(feed.draft.hasSuffix(Self.key))
        feed.change(to: "Publish it ")
        _ = try await talk.ask(
            card(fields: [
                ["id": "NPM_USER", "name": "user"], ["id": "OTHER", "name": "other", "secret": true],
                ["id": "NPM_TOKEN", "name": "npm token", "secret": true],
            ]))
        feed.change(to: "Publish it " + Self.key)
        #expect(feed.draft == "Publish it " && feed.fieldNote == ChatWriting.keyTaken)
        #expect(feed.keys["k1", "NPM_TOKEN"] == Self.key && feed.keys["k1", "OTHER"].isEmpty)
        // What is none stays among the words.
        feed.change(to: "Publish it tomorrow morning")
        #expect(feed.draft == "Publish it tomorrow morning")
        // The card goes, and what was on it lands in no message.
        talk.withdraw("k1")
        try await talk.until { feed.asked == nil }
        #expect(feed.keys.asks.isEmpty && feed.draft == "Publish it tomorrow morning")
        #expect(feed.fieldNote == ChatWriting.keysWent)
    }
}
