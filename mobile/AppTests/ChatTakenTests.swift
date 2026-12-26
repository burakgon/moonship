import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What a person does with the messages that wait and with those that were not sent (0.48).
@MainActor @Suite(.serialized) struct ChatTakenTests {
    private let drawing: [String: Any] = ["name": "ring.png", "path": "/shop/ring.png", "type": "image/png"]

    private func open() async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.can.append("instead")
        try await talk.reach()
        return talk
    }

    /// One that was not sent stands in the conversation.
    private func notSent(_ id: String, _ talk: ScriptedChat, _ state: String = "failed") async throws -> ChatItem {
        talk.begin(with: [
            ["id": id, "kind": "user", "text": "What is wrong here?", "state": state, "files": [drawing]]
        ])
        try await talk.until { talk.feed.items.contains { $0.id == id } }
        // The press before this one was a while ago.
        talk.feed.pressedBelow = nil
        return try #require(talk.feed.items.first { $0.id == id })
    }

    @Test(arguments: [nil, "Paused since you stopped it."]) func whatWasTakenOutIsBackAtItsPlaceAndHeldAsItWas(
        held: String?
    ) async throws {
        let talk = try await open()
        defer { talk.end() }
        _ = try await talk.wait("One")
        let second = try await talk.wait("Two", files: [drawing])
        _ = try await talk.wait("Three")
        talk.hold(held)
        try await talk.until { talk.feed.state?.held == held }
        // Two touches take one.
        for _ in 1...2 { talk.feed.takeOut([second]) }
        try await talk.until { talk.feed.taken.last.map(\.message.text) == ["Two"] }
        #expect(talk.waiting == ["One", "Three"] && talk.asked("drop").count == 1)
        talk.feed.undoTaken()
        try await talk.until { talk.waiting == ["One", "Two", "Three"] }
        let back = talk.asked("send").last
        #expect(back?["hold"] as? Bool == (held == nil ? nil : true) && (back?["files"] as? [Any])?.count == 1)
        #expect(talk.feed.taken.gone.isEmpty)
        // All of them go back by one Undo, in their order.
        talk.feed.takeOut(talk.feed.queued)
        try await talk.until { talk.feed.taken.last.count == 3 }
        talk.feed.undoTaken()
        try await talk.until { talk.waiting == ["One", "Two", "Three"] }
        #expect(talk.held == held)
        // What was taken out before the next message stays out.
        talk.feed.takeOut([try #require(talk.feed.queued.first)])
        try await talk.until { talk.feed.taken.last.count == 1 }
        talk.feed.send("Four", after: true, chat: talk.chat)
        #expect(talk.feed.taken.gone.isEmpty)
    }

    @Test func oneThatWasNotSentGoesInItsPlaceOnce() async throws {
        let talk = try await open()
        defer { talk.end() }
        let first = try await notSent("u1", talk)
        for _ in 1...2 { talk.feed.sendAgain(first, chat: talk.chat) }
        try await talk.until { talk.feed.outbox.isEmpty && !talk.feed.items.contains { $0.id == "u1" } }
        #expect(talk.asked("send").count == 1 && talk.asked("send").first?["instead"] as? String == "u1")
        // It arrived meanwhile: its words stand in the chat, and not in the field.
        let second = try await notSent("u2", talk, "unsure")
        talk.refuses["send"] = "It arrived after all, and was not sent again."
        talk.feed.sendAgain(second, chat: talk.chat)
        try await talk.until { talk.feed.problemWithSend != nil }
        #expect(talk.feed.outbox.isEmpty && talk.feed.draft.isEmpty)
    }

    @Test func oneThatWasNotSentIsEditedOrDismissed() async throws {
        let talk = try await open()
        defer { talk.end() }
        let first = try await notSent("u1", talk)
        talk.feed.write("Half a thought")
        talk.feed.edit(first)
        try await talk.until { talk.feed.draft == "What is wrong here?\n\nHalf a thought" }
        #expect(talk.feed.extras.files.count == 1 && talk.feed.taken.gone.isEmpty)
        talk.feed.draft = ""
        let second = try await notSent("u2", talk)
        talk.feed.dismiss(second)
        try await talk.until { talk.feed.taken.last.map(\.dismissed) == [true] }
        talk.feed.undoTaken()
        #expect(talk.feed.draft == "What is wrong here?")
    }

    @Test func aMessageIsCalledByItsFirstWords() {
        func name(_ text: String, _ files: [String] = []) -> String? {
            let files = files.map { ["name": $0] }
            return ChatTaken.name(ChatItem(json: ["id": "u", "kind": "user", "at": 1, "text": text, "files": files])!)
        }
        #expect(
            name("\n  Then write the changelog for the parser and the two readers\nand more")
                == "Then write the changelog for the parser…")
        #expect(name("> **src/a.rs**\n> fn main\n\nWhy is this here?") == "Why is this here?")
        #expect(name("> **src/a.rs**\n> fn main") == nil)
        #expect(name("", ["a.png", "b.png"]) == "a.png")
    }
}
