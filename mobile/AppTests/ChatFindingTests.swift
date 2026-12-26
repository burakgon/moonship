import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// Find in a chat, and the person's own messages: its program looks through all of the conversation,
/// and the chat goes to what it tells (0.49).
@MainActor @Suite(.serialized) struct ChatFindingTests {
    /// Twelve finished turns. The command of each is folded, and the last answer says it, too.
    private func chat() async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.hello = ["find": true]
        talk.begin(
            with: (1...12).flatMap { n -> [[String: Any]] in
                [
                    ["id": "u\(n)", "kind": "user", "text": "Question \(n)", "state": "sent"],
                    ["id": "t\(n)", "kind": "turn", "began": 0, "ms": 4_000, "end": "done"],
                    [
                        "id": "s\(n)", "kind": "step", "turn": "t\(n)", "verb": "run", "title": "Ran",
                        "what": "make ring\(n)", "state": "done",
                    ],
                    [
                        "id": "w\(n)", "kind": "text", "turn": "t\(n)",
                        "text": n == 12 ? "The ring is a Ring now." : "That one, too.",
                    ],
                ]
            })
        return talk
    }

    @Test func findOpensWhatIsFoldedAndAsksOnPastTheOldestItWasTold() async throws {
        let talk = try await chat()
        defer { talk.end() }
        talk.answers["find"] =
            #""found":[{"id":"w12","kind":"text","at":48,"line":"The ring is a Ring now.","turn":"t12","times":2}],"before":"w12""#
        // It looks through a part at a time: an answer may tell none, and where to go on.
        talk.answers["find w12"] = #""found":[],"before":"s5""#
        talk.answers["find s5"] = #""found":[{"id":"s2","kind":"step","at":7,"line":"make ring2","turn":"t2"}]"#
        try await talk.appear()
        talk.terminal.startFind()
        try await talk.until { talk.shows("find-field") }
        #expect(!talk.shows("chat-field") && !talk.terminal.isFinding)
        let finding = try #require(talk.feed.finding)
        finding.words = "ring"
        try await talk.until { talk.label("find-count") == "1/2+" && talk.feed.landed?.id == "w12" }
        #expect(talk.feed.lights == ChatLights(id: "w12", words: "ring"))
        #expect(!talk.reads("make ring2"))
        finding.older()
        try await talk.until { talk.label("find-count") == "3/3" && talk.feed.landed?.id == "s2" && talk.reads("make ring2") }
        #expect(talk.asked("find").map { $0["before"] as? String } == [nil, "w12", "s5"])
        // Round at the end. What was opened for the one before is folded again.
        finding.older()
        try await talk.until { talk.label("find-count") == "1/3" && talk.feed.landed?.id == "w12" }
        #expect(!talk.feed.opened.contains("t2"))
        try await talk.press("find-done")
        try await talk.until { talk.shows("chat-field") }
        #expect(talk.feed.finding == nil && talk.feed.lights == nil)
    }

    @Test func aMessageOfLongAgoIsGoneToFromTheListOfThem() async throws {
        let talk = try await chat()
        defer { talk.end() }
        talk.answers["find"] =
            #""found":[{"id":"u12","kind":"user","at":45,"line":"Question 12"},{"id":"u2","kind":"user","at":5,"line":"Question 2","said":1700000000000}]"#
        try await talk.appear()
        #expect(!talk.reads("Question 2"))
        try await talk.show(ChatMessagesPage(feed: talk.feed))
        try await talk.until { talk.shows("chat-message-u2") }
        let asked = try #require(talk.asked("find").first)
        #expect(asked["of"] as? String == "user" && asked["words"] == nil)
        try await talk.press("chat-message-u2")
        try await talk.leavePage()
        try await talk.until { talk.feed.landed?.id == "u2" && talk.reads("Question 2") }
    }

    /// Not the first time alone: SwiftUI takes what an answer's block is written by for unchanged
    /// wherever only the block tells it.
    @Test func wordsLightUpInARowThatIsInSightAlreadyEachTime() async throws {
        let talk = try await chat()
        defer { talk.end() }
        try await talk.appear()
        for words in ["ring", "", "now", "", "ring"] {
            talk.feed.lights = words.isEmpty ? nil : ChatLights(id: "w12", words: words)
            try await talk.until { talk.isLit == !words.isEmpty }
        }
    }

    @Test func wordsLightUpInCapitalsOrNotAndWithTheirMarksOrWithout() {
        #expect(AttributedString("Résumé, a resume").lit("RESUME").runs.count { $0.backgroundColor != nil } == 2)
        #expect("Çözüm".has("cozum") && !"Çözüm".has(""))
    }
}
