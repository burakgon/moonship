import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What is written in a chat while its computer is out of reach goes as that
/// is reached again, though nobody opens the chat, and is given back where
/// its conversation ended meanwhile.
@MainActor @Suite(.serialized) struct ChatUnsentTests {
    /// A chat out of sight in which a message was written out of reach.
    private func written(_ words: String, follows: Bool = false) async throws -> ScriptedChat {
        let talk = try await ScriptedChat(follows: follows)
        try await talk.appear()
        talk.lose()
        talk.feed.write(words)
        try await talk.press("chat-send")
        try await talk.leave()
        return talk
    }

    @Test func aMessageGoesAsItsComputerIsReachedThoughItsChatStaysOutOfSight() async throws {
        let talk = try await written("Draw the ring")
        defer { talk.end() }
        #expect(talk.feed.outbox.map(\.text) == ["Draw the ring"])
        try await talk.back()
        try await talk.until { talk.feed.outbox.isEmpty }
        #expect(talk.asked("send").map { $0["text"] as? String } == ["Draw the ring"])
    }

    /// Who locks the phone right after Send has sent it; what waits for its computer keeps nothing awake.
    @Test func aMessageOnItsWayKeepsTheAppAwakeUntilItWasTaken() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let others = Awake.held
        talk.holds = ["send"]
        talk.feed.write("Draw the ring")
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("send").isEmpty }
        #expect(Awake.held == others + 1)
        talk.reply(to: "send")
        try await talk.until { Awake.held == others }
        #expect(talk.feed.outbox.isEmpty)
        talk.lose()
        talk.feed.write("And its shade")
        try await talk.press("chat-send")
        #expect(talk.feed.outbox.map(\.text) == ["And its shade"] && Awake.held == others)
    }

    @Test func aMessageGoesThoughTheAppWasClosedMeanwhile() async throws {
        let talk = try await written("Draw the ring")
        defer { talk.end() }
        talk.startAnew()
        try await talk.back()
        try await talk.until { !talk.asked("send").isEmpty }
        #expect(talk.asked("send").map { $0["text"] as? String } == ["Draw the ring"])
    }

    @Test func wordsInAFieldOutOfSightAreToldAsTheComputerIsReached() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.lose()
        talk.feed.write("Half a thought")
        try await talk.leave()
        try await talk.back()
        try await talk.until { talk.draft?["text"] as? String == "Half a thought" }
    }

    /// Another conversation is in its Terminal by then: it is not for that
    /// one, and stands in the field.
    @Test func aMessageForTheConversationBeforeStandsInTheField() async throws {
        let talk = try await written("Draw the ring", follows: true)
        let next = UUID().uuidString
        defer {
            talk.end()
            for name in ["chat-draft-", "chat-untold-"] { UserDefaults.standard.removeObject(forKey: name + next) }
        }
        talk.refuses["send"] = "The Terminal shows another conversation now."
        talk.host.layout.talks = [5: next]
        try await talk.back()
        try await talk.until { talk.feed.draft == "Draw the ring" }
        #expect(talk.asked("send").first?["for"] as? String == talk.chat && talk.feed.fieldNote == ChatWriting.moved)
    }

    // MARK: Its conversation ended

    /// Its tab was closed at the desk before the message could go.
    private func closed(_ files: [Moonship.Attachment] = []) async throws -> ScriptedChat {
        UnsentMessages.wait = .milliseconds(100)
        let talk = try await ScriptedChat()
        try await talk.appear()
        talk.lose()
        talk.feed.write("Draw the ring")
        talk.feed.attached = files
        try await talk.press("chat-send")
        try await talk.leave()
        try await talk.back(closed: true)
        try await talk.until { !talk.host.unsent.chats.isEmpty }
        return talk
    }

    @Test func aMessageWhoseTabWasClosedIsGivenBackToBeTakenAlong() async throws {
        let picture = try #require(UIImage(systemName: "circle")?.pngData())
        let talk = try await closed([Moonship.Attachment(bytes: picture, name: "ring.png")])
        let board = UIPasteboard.withUniqueName()
        defer {
            talk.end()
            UIPasteboard.remove(withName: board.name)
            UnsentMessages.wait = .seconds(20)
        }
        #expect(UnsentMessages.messages(for: talk.host.unsent.chats).map(\.text) == ["Draw the ring"])
        await talk.host.unsent.copy(talk.host.unsent.chats, to: board)
        #expect(board.string == "Draw the ring" && board.image != nil)
        #expect(talk.host.unsent.chats.isEmpty && ChatOutbox.waiting(on: talk.host.id).isEmpty)
    }

    @Test func aMessageLeftForLaterStaysAndIsNotAskedAboutAgain() async throws {
        let talk = try await closed()
        defer {
            talk.end()
            UnsentMessages.later = []
            UnsentMessages.wait = .seconds(20)
        }
        talk.host.unsent.keep(talk.host.unsent.chats)
        try await talk.back(closed: true)
        try await Task.sleep(for: .milliseconds(250))
        #expect(talk.host.unsent.chats.isEmpty && ChatOutbox.waiting(on: talk.host.id) == [talk.chat])
        // The app was closed and started again.
        UnsentMessages.later = []
        try await talk.back(closed: true)
        try await talk.until { talk.host.unsent.chats == [talk.chat] }
        talk.host.unsent.delete(talk.host.unsent.chats)
        #expect(ChatOutbox.waiting(on: talk.host.id).isEmpty)
    }
}
