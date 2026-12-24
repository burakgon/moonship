import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// The chat of an agent in its own Terminal has the program there show
/// another conversation: back to before a message, that undone, or a new one.
@MainActor @Suite(.serialized) struct ThereTests {
    /// Two messages typed in the Terminal, each answered.
    private let said: [[String: Any]] = [
        ["id": "i1", "kind": "user", "text": "one", "state": "sent", "by": "Terminal"],
        ["id": "i2", "kind": "turn", "end": "done"], ["id": "i3", "kind": "text", "turn": "i2", "text": "Said one."],
        ["id": "i4", "kind": "user", "text": "two", "state": "sent", "by": "Terminal"],
        ["id": "i5", "kind": "turn", "end": "done"], ["id": "i6", "kind": "text", "turn": "i5", "text": "Said two."],
    ]

    private func chat(can: [String] = ["queue", "draft", "back"]) async throws -> ScriptedChat {
        let talk = try await ScriptedChat(follows: true)
        talk.can = can
        talk.begin(with: said)
        try await talk.appear()
        try await talk.until { talk.feed.items.count == 6 }
        return talk
    }

    private func item(_ talk: ScriptedChat, _ id: String) throws -> ChatItem {
        try #require(talk.feed.items.first { $0.id == id })
    }

    /// What this phone keeps for a conversation.
    private func kept(_ chat: String) -> String { UserDefaults.standard.string(forKey: "chat-draft-" + chat) ?? "" }

    @Test func aMessageTypedInItsTerminalHasThePencilWhereItsProgramSaysSo() async throws {
        let talk = try await chat()
        defer { talk.end() }
        #expect(talk.feed.lastEditable == "i4" && talk.shows("chat-edit-from-here"))
        // Said into a turn, it began none.
        #expect(!talk.feed.editable(try #require(ChatItem(json: ["id": "x", "kind": "user", "turn": "i5", "state": "sent"]))))
        // While it goes back, that is what stands over the field, and no
        // message is one to go back to.
        talk.plan(["going": "back"])
        try await talk.until { talk.shows("chat-going") }
        #expect(talk.feed.lastEditable == nil && !talk.shows("chat-edit-from-here"))
        talk.plan([:])
        try await talk.until { !talk.shows("chat-going") && talk.shows("chat-edit-from-here") }
        // Nor while it asks, or where its program cannot.
        talk.can = ["queue", "draft"]
        talk.plan([:])
        try await talk.until { !talk.shows("chat-edit-from-here") }
    }

    /// What was said before another conversation began, here or in the
    /// Terminal, is not in the one the agent has: it cannot go back to that.
    @Test(arguments: [
        "A new conversation begins here: Claude Code no longer has what was said above in mind.",
        "A new conversation began in the Terminal.",
    ]) func whatWasSaidBeforeAnotherConversationHasNone(_ note: String) async throws {
        let talk = try await chat()
        defer { talk.end() }
        #expect(talk.shows("chat-edit-from-here"))
        let anew: [[String: Any]] = said + [["id": "i7", "kind": "note", "tone": "plain", "text": note]]
        talk.begin(with: anew)
        try await talk.until { talk.feed.items.count == 7 && !talk.shows("chat-edit-from-here") }
        #expect(!talk.feed.editable(try item(talk, "i4")) && talk.feed.lastEditable == nil)
        // What is said in the new one has it again.
        talk.begin(
            with: anew + [
                ["id": "i8", "kind": "user", "text": "three", "state": "sent", "by": "Terminal"],
                ["id": "i9", "kind": "turn", "end": "done"],
            ])
        try await talk.until { talk.shows("chat-edit-from-here") }
        let before = try item(talk, "i4")
        #expect(talk.feed.lastEditable == "i8" && !talk.feed.editable(before))
    }

    /// A chat with a program of its own goes back only to what went from a
    /// client, as before.
    @Test func inAChatOfItsOwnOneFromTheAgentsRecordHasNone() async throws {
        let talk = try await chat(can: ["queue", "draft", "rewind"])
        defer { talk.end() }
        #expect(talk.feed.lastEditable == nil)
        #expect(
            talk.feed.editable(
                try #require(ChatItem(json: ["id": "x", "kind": "user", "at": 9, "state": "sent", "key": "k"]))))
    }

    /// The conversation has another name after it: the message stands in
    /// the field by that one, over what was being written, and Undo has both
    /// as they were.
    @Test func theWordsGoToTheConversationItsTerminalShowsThen() async throws {
        let talk = try await chat(), next = UUID().uuidString
        defer {
            talk.end()
            for name in ["chat-draft-", "chat-untold-"] { UserDefaults.standard.removeObject(forKey: name + next) }
        }
        talk.feed.write("Half a thought")
        talk.answers["rewind"] = #""text":"two","files":[],"session":"\#(next)""#
        talk.feed.rewind(try item(talk, "i4"), files: false)
        try await talk.until { talk.feed.draft != "Half a thought" }
        #expect(talk.feed.draft == "two\n\nHalf a thought" && kept(next) == talk.feed.draft && talk.kept.isEmpty)
        // The computer names it a moment later, and nothing is said of that.
        talk.host.layout.talks = [5: next]
        try await talk.until { talk.feed.session.meant == next }
        #expect(talk.feed.draft == "two\n\nHalf a thought" && talk.feed.fieldNote == nil)
        talk.answers["act"] = #""session":"\#(talk.chat)""#
        talk.feed.undoRewind(note: "back-1")
        try await talk.until { talk.feed.draft == "Half a thought" }
        #expect(talk.kept == "Half a thought" && kept(next).isEmpty)
    }

    /// At the desk, or on another phone: the words written there come here,
    /// and the ones of before are not told again over them.
    @Test func whatAnotherDeviceHasItShowTakesTheFieldAlongWithoutAWord() async throws {
        let pause = ChatFeed.pause
        ChatFeed.pause = .milliseconds(20)
        let talk = try await chat(), next = UUID().uuidString
        defer {
            ChatFeed.pause = pause
            talk.end()
            for name in ["chat-draft-", "chat-untold-"] { UserDefaults.standard.removeObject(forKey: name + next) }
        }
        talk.feed.write("Half a thought")
        try await talk.until { talk.asked("draft").count == 1 && !talk.feed.writing.untold }
        talk.plan(["going": "back"])
        try await talk.until { talk.feed.going == "back" }
        talk.plan([:])
        try await talk.until { talk.feed.going == nil }
        talk.host.layout.talks = [5: next]
        try await talk.until { talk.feed.session.meant == next }
        #expect(talk.feed.draft == "Half a thought" && talk.feed.fieldNote == nil)
        try await Task.sleep(for: .milliseconds(200))
        #expect(talk.asked("draft").count == 1)
        talk.desk("two")
        try await talk.until { talk.feed.draft == "two" }
        #expect(kept(next) == "two")
    }

    /// What stands in the agent's own prompt is the person's: the words say
    /// so, and the button beside them leads there.
    @Test func theButtonThatHelpsStandsBesideWhyItWasNotDone() async throws {
        let talk = try await chat()
        defer { talk.end() }
        talk.refuses["rewind"] = "There is unsent text in the Terminal's own prompt."
        talk.offers["rewind"] = "terminal"
        talk.feed.write("Half a thought")
        talk.feed.rewind(try item(talk, "i4"), files: false)
        try await talk.until { talk.shows("chat-offer") }
        #expect(talk.feed.offer == .terminal && talk.feed.draft == "Half a thought")
        // Other words have none.
        talk.feed.problemWithSend = "It was not sent."
        #expect(talk.feed.offer == nil)
        talk.feed.problemWithSend = talk.refuses["rewind"]
        try await talk.press("chat-offer")
        #expect(talk.feed.problemWithSend == nil && !talk.terminal.talkShown)
    }

    /// Where no message can be gone back to, a press says why and asks
    /// nothing; what the agent needs first is asked with its file named.
    @Test func anAgentThatNeedsMoonshipsExtensionSaysSoAndIsAskedAboutFirst() async throws {
        let talk = try await chat()
        defer { talk.end() }
        let file = "~/.pi/agent/extensions/moonship.js"
        talk.plan(["back": ["why": "Going back in Pi needs Moonship's extension.", "offer": "set-up", "file": file]])
        try await talk.until { talk.feed.state?["back"] != nil }
        try await talk.press("chat-edit-from-here")
        try await talk.until { talk.shows("chat-offer") }
        #expect(talk.feed.rewinding == nil && talk.asked("rewind").isEmpty && talk.feed.offer == .setUp(file: file))
        talk.feed.take(.setUp(file: file))
        #expect(talk.feed.settingUp == file && talk.feed.problemWithSend == nil && talk.asked("set-up").isEmpty)
        talk.feed.settingUp = nil
        // Set up, it says so no more, and the question comes.
        talk.plan([:])
        try await talk.until { talk.feed.state?["back"] == nil }
        try await talk.press("chat-edit-from-here")
        #expect(talk.feed.rewinding?.id == "i4")
        talk.feed.rewinding = nil
    }

    /// The turn's own word first, then the note's under it, then the
    /// conversation's.
    @Test func whyTheFilesStayIsTheTurnsOwnWord() async throws {
        let talk = try await chat()
        defer { talk.end() }
        let message = try item(talk, "i4")
        func why() -> String? { talk.feed.filesStay(message, others: []) }
        #expect(why() == String(localized: "The files cannot be taken back: no checkpoint of them was kept when it was sent."))
        talk.begin(with: said + [["id": "unrecorded-i5", "kind": "note", "turn": "i5", "text": "…", "why": "the disk was full."]])
        try await talk.until { talk.feed.items.count == 7 }
        #expect(why() == String(localized: "The files cannot be taken back: \("the disk was full.")"))
        let own = "another agent worked in this folder at the same time."
        var told = said
        told[4]["checkpoint"] = ["why": own]
        talk.begin(with: told)
        try await talk.until { talk.feed.items.first { $0.id == "i5" }?["checkpoint"] != nil }
        #expect(why() == String(localized: "The files cannot be taken back: \(ChatWords.local(own))"))
        told[4]["checkpoint"] = ["before": "a1"]
        talk.begin(with: told)
        try await talk.until { why() == nil }
    }
}
