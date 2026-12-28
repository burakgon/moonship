import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// A card says for which sub-agent it is, on a line of its own that leads to its step, and the
/// reason does not say it once more.
@MainActor @Suite(.serialized) struct ChatAskWhoseTests {
    private let whose = "For a sub-agent: Survey the parser"

    private func card(_ of: String, why: String, in step: String? = "s1") -> [String: Any] {
        var card: [String: Any] =
            of == "allow"
            ? [
                "id": "a1", "of": "allow", "title": "Run this command?", "code": "cargo bench",
                "choices": [
                    ["id": "allow", "name": "Allow", "main": true], ["id": "deny", "name": "Don’t Allow", "no": true],
                ],
            ]
            : [
                "id": "a1", "of": "choose", "title": "Which grammar?",
                "questions": [
                    [
                        "id": "q1", "title": "Which grammar?", "own": true,
                        "choices": [["id": "1", "name": "The old one"]],
                    ]
                ],
            ]
        card["why"] = why
        card["in"] = step
        return card
    }

    @Test func theReasonIsWhatStandsAfterThatLine() throws {
        func item(_ why: String?) throws -> ChatItem {
            try #require(
                ChatItem(
                    json: ["id": "a", "kind": "ask", "of": "allow"].merging(why.map { ["why": $0] } ?? [:]) { $1 }))
        }
        for (why, line, rest) in [
            (whose + "\nTo measure it\nTwice", whose, "To measure it\nTwice"), (whose, whose, ""),
            ("For a sub-agent\nTo measure it", "For a sub-agent", "To measure it"),
            ("For a sub-agent of another make", nil, "For a sub-agent of another make"),
            ("To measure it", nil, "To measure it"),
            (nil, nil, ""),
        ] as [(String?, String?, String)] {
            let item = try item(why)
            #expect(ChatAsk.whose(item) == line && ChatAsk.why(item) == rest, "\(why ?? "none")")
        }
    }

    @Test(arguments: ["allow", "choose"])
    func aPressOnItGoesToTheStepOfTheSubAgent(of: String) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [
            ["id": "u1", "kind": "user", "text": "Mend the parser"],
            ["id": "t1", "kind": "turn", "began": 0],
            [
                "id": "s1", "kind": "step", "turn": "t1", "verb": "agent", "title": "Survey the parser",
                "state": "doing",
            ],
        ])
        try await talk.appear()
        _ = try await talk.ask(card(of, why: whose + "\nTo measure it"))
        try await talk.until { talk.shows("ask-whose") }
        #expect(talk.label("ask-whose")?.contains(ChatWords.local(whose)) == true)
        if of == "allow" { #expect(talk.reads("To measure it") && !talk.reads(ChatWords.local(whose) + "\n")) }
        try await talk.press("ask-whose")
        #expect(talk.feed.aim == "s1" && talk.asked("answer").isEmpty)
    }

    /// Where its step is not known the line only says it, and a card of the agent's own has none.
    @Test func withoutAStepItIsNoButton() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        _ = try await talk.ask(card("allow", why: whose, in: nil))
        try await talk.until { talk.reads(ChatWords.local(whose)) }
        #expect(!talk.isButton(ChatWords.local(whose)))
        _ = try await talk.ask(card("allow", why: "To measure it").merging(["id": "a2"]) { $1 }, over: "a1")
        try await talk.until { talk.reads("To measure it") }
        #expect(!talk.shows("ask-whose"))
    }
}
