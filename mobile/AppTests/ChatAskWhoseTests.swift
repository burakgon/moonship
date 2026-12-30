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

    /// What it is for is read before the command: under a long one nobody saw it.
    @Test func theReasonStandsBeforeWhatIsAsked() throws {
        func parts(_ why: String, over lines: Bool = true) throws -> [String] {
            let item = try #require(ChatItem(json: ["id": "a", "kind": "ask", "of": "allow", "why": why]))
            let parts = ChatAsk.reason(item, over: lines)
            return [parts.over, parts.under]
        }
        let two = try parts("To measure it\nRuns outside the sandbox.")
        #expect(two == ["To measure it", "Runs outside the sandbox."])
        #expect(try parts(whose + "\nTo measure it") == ["To measure it", ""])
        // With no command between them it is one, and a long one leaves that its room.
        #expect(try parts("To measure it\nTwice", over: false) == ["", "To measure it\nTwice"])
        let long = String(repeating: "It tells all that it does. ", count: 20)
        #expect(try parts(long) == ["", long] && parts("") == ["", ""])
    }

    /// Once it was answered it stays, where it is the agent's own.
    @Test func theReasonStaysOnceTheCardWasAnswered() throws {
        func stays(_ more: [String: Any]) throws -> String? {
            let card: [String: Any] = [
                "id": "a", "kind": "ask", "of": "allow", "state": "answered",
                "why": whose + "\nTo measure it\n",
            ]
            return ChatAsk.stays(try #require(ChatItem(json: card.merging(more) { $1 })))
        }
        #expect(try stays([:]) == "To measure it")
        let others: [[String: Any]] = [
            ["state": "open"], ["state": "gone"], ["trust": true], ["signs": "codex"], ["of": "choose"], ["why": whose],
        ]
        for more in others { #expect(try stays(more) == nil, "\(more)") }
    }

    /// A notification has why it is asked where the card has it: before the command.
    @Test func aNotificationSaysWhyBeforeWhat() throws {
        func alert(_ why: String) throws -> AlertCard {
            let json = card("allow", why: why).merging(["kind": "ask", "state": "open"]) { $1 }
            let item = try #require(ChatItem(json: json))
            return try #require(AlertCard(item))
        }
        let title = ChatWords.local("Run this command?")
        let asks = try alert("To measure it\nTwice")
        #expect(asks.words == title + "\nTo measure it\nTwice\ncargo bench")
        #expect(asks.yes == "allow" && asks.no == "deny")
        #expect(try alert("").words == title + "\ncargo bench")
        // What has no room there is answered in the app.
        #expect(try alert(String(repeating: "word ", count: 60)).yes == nil)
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
        if of == "allow" {
            try await talk.until { talk.reads("To measure it") }
            #expect(!talk.reads(ChatWords.local(whose) + "\n"))
        }
        try await talk.press("ask-whose")
        #expect(talk.feed.aim == "s1" && talk.asked("answer").isEmpty)
    }

    /// The line that an answered card leaves has only the first of a long command and the reason
    /// under it: a press shows both whole.
    @Test func aPressOnTheLineWithTheReasonShowsTheCommandWhole() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let long = card("allow", why: "To measure it", in: nil).merging(["code": "make\nmake check"]) { $1 }
        _ = try await talk.ask(long)
        talk.withdraw("a1", as: "answered", ["by": "MacBook", "choice": "allow"])
        // Its card is seen for a moment yet, with who answered.
        try await talk.until { talk.shows("ask-line-a1") && !talk.reads("make check") }
        let line = try #require(talk.label("ask-line-a1"))
        #expect(line.contains("To measure it") && line.contains("MacBook"))
        try await talk.press(label: line)
        try await talk.until { talk.reads("make check") }
        #expect(talk.feed.opened.contains("whole-a1"))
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
