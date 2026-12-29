import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What the agent has not processed comes back into the field, as in its own program (0.55): with a
/// stop, with ↑ in the empty field, and by the Edit beside a message that waits to be read. And
/// every message can be gone back to, while the agent works as well.
@MainActor @Suite(.serialized) struct ChatTakesBackTests {
    private static let all = [
        "queue", "steer", "draft", "rewind", "stop", "midturn", "typed", "unsend", "change", "anytime", "recall",
    ]

    /// A turn runs that the first message began; the second was sent into it and is not read yet.
    private func open(_ can: [String] = all) async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.can = can
        talk.working = true
        try await talk.reach()
        talk.begin(with: [
            ["id": "u1", "kind": "user", "text": "Build it", "state": "sent", "key": "k1"],
            ["id": "t1", "kind": "turn"],
            ["id": "u2", "kind": "user", "text": "And test it", "state": "sent", "key": "k2", "turn": "t1", "unread": true],
        ])
        try await talk.until { talk.feed.items.count == 3 && talk.feed.ready }
        return talk
    }

    private func item(_ talk: ScriptedChat, _ id: String) throws -> ChatItem {
        try #require(talk.feed.items.first { $0.id == id })
    }

    @Test func aStopBringsBackWhatWasNotProcessed() async throws {
        let talk = try await open()
        defer { talk.end() }
        talk.answers["stop"] = #""text":"And test it","files":[]"#
        talk.feed.stop()
        try await talk.until { talk.feed.draft == "And test it" }
        #expect(talk.asked("stop").map { $0["take"] as? String } == ["all"] && talk.feed.goesOn)
    }

    /// What is being written is not lost for it, and the message that is being thought about stays then.
    @Test func overWordsInTheFieldOnlyWhatWasNotReadComesBackBeforeThem() async throws {
        let talk = try await open()
        defer { talk.end() }
        talk.feed.write("Half a thought")
        talk.answers["stop"] = #""text":"And test it","files":[]"#
        talk.feed.stop()
        try await talk.until { talk.feed.draft != "Half a thought" }
        #expect(talk.feed.draft == "And test it\n\nHalf a thought")
        #expect(talk.asked("stop").last?["take"] as? String == "unread")
    }

    @Test func whereAllWasProcessedTheFieldStaysAsItIs() async throws {
        let talk = try await open()
        defer { talk.end() }
        talk.feed.stop()
        try await talk.until { talk.asked("stop").count == 1 && !talk.feed.stopping.isAsked }
        #expect(talk.feed.draft.isEmpty && !talk.feed.goesOn)
        // A program of before is asked for the stop alone.
        let older = try await open(["queue", "steer", "draft", "rewind", "stop"])
        defer { older.end() }
        older.feed.stop()
        try await older.until { older.asked("stop").count == 1 }
        #expect(older.asked("stop").last?["take"] == nil)
    }

    @Test func oneThatWaitsToBeReadIsTakenUpToBeEdited() async throws {
        let talk = try await open()
        defer { talk.end() }
        try await talk.appear()
        try await talk.until { talk.shows("chat-unread-edit") }
        try await talk.press("chat-unread-edit")
        try await talk.until { talk.feed.draft == "And test it" && !talk.feed.items.contains { $0.id == "u2" } }
        #expect(talk.asked("drop").map { $0["id"] as? String } == ["u2"])
        // An agent that has it already, and gives nothing back, says so.
        let codex = try await open()
        defer { codex.end() }
        codex.refuses["drop"] = "Codex has it already and gives it back only when it is stopped: press Stop."
        codex.feed.takeUp(try item(codex, "u2"))
        try await codex.until { codex.feed.problemWithSend == codex.refuses["drop"] }
        #expect(codex.feed.draft.isEmpty && codex.feed.items.count == 3)
        // Nor is there an Edit where its program cannot.
        let older = try await open(["queue", "steer", "draft", "rewind", "stop"])
        defer { older.end() }
        #expect(!older.feed.comesBackUnread(try item(older, "u2")))
    }

    /// ↑ in the empty field: the last one that waits, whoever has it.
    @Test func theLastThatWaitsComesUpFirst() async throws {
        let talk = try await open()
        defer { talk.end() }
        _ = try await talk.wait("Then rest")
        #expect(talk.feed.takeUpLast())
        try await talk.until { talk.feed.draft == "Then rest" }
        #expect(talk.asked("drop").isEmpty && talk.feed.editing != nil)
        talk.feed.putBack()
        try await talk.until { talk.feed.editing == nil && talk.feed.draft.isEmpty }
        // Of these the one with the agent was said last.
        let other = try await open()
        defer { other.end() }
        #expect(other.feed.takeUpLast())
        try await other.until { other.feed.draft == "And test it" }
        #expect(!other.feed.takeUpLast() || other.asked("drop").count == 1)
    }

    @Test func everyMessageCanBeGoneBackToAlsoWhileItWorks() async throws {
        let talk = try await open()
        defer { talk.end() }
        let (first, unread) = (try item(talk, "u1"), try item(talk, "u2"))
        #expect(talk.feed.editable(first) && !talk.feed.editable(unread))
        talk.answers["rewind"] = #""text":"Build it","files":[]"#
        talk.feed.rewind(first, files: false)
        try await talk.until { talk.feed.draft == "Build it" }
        #expect(talk.asked("rewind").last?["stop"] as? Bool == true)
        // Read meanwhile, one that was sent into the turn is a place to go back to, its files left as they are.
        let read = try #require(ChatItem(json: ["id": "u3", "kind": "user", "at": 9, "state": "sent", "turn": "t1"]))
        #expect(talk.feed.editable(read) && talk.feed.filesStay(read, others: []) != nil)
        // A program of before goes back while nothing runs, and only to what began a turn.
        let older = try await open(["queue", "steer", "draft", "rewind", "stop"])
        defer { older.end() }
        #expect(!older.feed.editable(try item(older, "u1")) && !older.feed.editable(read))
    }
}
