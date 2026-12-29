import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// How a message is sent while its agent works: into the turn at once, or after it, each by its
/// name, and only what this agent can do.
@MainActor @Suite(.serialized) struct ChatSendingTests {
    private func when(_ talk: ScriptedChat) -> [String?] { talk.asked("send").map { $0["when"] as? String } }

    @Test func whileItsAgentWorksSendNowLeadsAndQueueStandsBesideIt() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.working = true
        talk.plan([:])  // It tells how it stands.
        try await talk.until { talk.feed.busy }
        talk.feed.write("Draw the ring")
        try await talk.until { talk.shows("chat-queue") }
        // The one that leads is the one its field always sends with.
        try await talk.press("chat-send")
        try await talk.until { talk.asked("send").count == 1 }
        talk.feed.write("Then the rows")
        try await talk.press("chat-queue")
        try await talk.until { talk.asked("send").count == 2 }
        #expect(when(talk) == ["now", "after"])
        #expect(talk.asked("send").map { $0["text"] as? String } == ["Draw the ring", "Then the rows"])
        try await talk.until { talk.shows("chat-queue-now-0") }
    }

    /// As those over ACP: a message would only wait, so nothing says that it goes now.
    @Test func anAgentThatReadsNoMessageMeanwhileIsOfferedTheQueueAlone() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.can = ["queue", "draft", "move", "stop"]
        try await talk.appear()
        _ = try await talk.wait("Draw the ring")
        _ = try await talk.wait("Then the rows")
        try await talk.until { talk.shows("chat-queue-menu-1") }
        #expect(!talk.shows("chat-queue-now-0") && !talk.shows("chat-queue-send-all"))
        talk.feed.write("And the cover")
        try await talk.until { talk.shows("chat-queue") }
        #expect(!talk.shows("chat-send") && talk.shows("chat-stop"))
        try await talk.press("chat-queue")
        try await talk.until { talk.asked("send").count == 1 }
        #expect(when(talk) == ["after"])
    }

    /// Before its first turn an agent asks whether it may work in the folder: what is written
    /// meanwhile waits for the answer, and nobody says that a turn has to end first.
    @Test func whatWaitsForTheFirstQuestionIsNotSaidToWaitForATurn() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let turn = String(localized: "Sent when the turn ends")
        let waits = String(localized: "Waits")
        talk.begin(with: [
            [
                "id": "a1", "kind": "ask", "of": "approval", "state": "open", "title": "Trust this folder?",
                "ways": [["id": "yes", "name": "Trust Folder"]],
            ]
        ])
        try await talk.appear()
        _ = try await talk.wait("Draw the ring")
        talk.working = false
        talk.plan(["phase": "asking"])
        try await talk.until { talk.reads(waits) && !talk.reads(turn) }
        // The same question within a turn: that has to end.
        talk.begin(with: talk.items + [["id": "t1", "kind": "turn", "began": 1]])
        try await talk.until { talk.reads(turn) }
    }

    /// At the largest text when it goes is said over the whole width, and the ways to answer stand
    /// under that: beside them its words broke in their middle.
    @Test func atTheLargestTextWhatAWaitingMessageWaitsForHasTheWholeWidth() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let window = try #require(talk.field?.window)
        _ = try await talk.wait("Draw the ring")
        try await talk.until { talk.shows("chat-queue-now-0") }
        let words = String(localized: "Sent when the turn ends")
        func stand() -> (said: CGRect, now: CGRect)? {
            guard let said = talk.frame(saying: words), let now = talk.frame("chat-queue-now-0") else { return nil }
            return (said, now)
        }
        // In the usual text one line has both.
        let usual = try #require(stand())
        #expect(usual.said.maxX <= usual.now.minX && abs(usual.said.midY - usual.now.midY) < 2, "\(usual)")
        window.traitOverrides.preferredContentSizeCategory = .accessibilityExtraExtraExtraLarge
        try await talk.until { stand().map { $0.said.maxY <= $0.now.minY + 1 } == true }
        try await Task.sleep(for: .milliseconds(300))
        let large = try #require(stand())
        let font = UIFont.preferredFont(forTextStyle: .footnote, compatibleWith: window.traitCollection)
        let widest = words.split(separator: " ").map { String($0).size(withAttributes: [.font: font]).width }.max() ?? 0
        #expect(large.said.width > widest && large.now.maxX <= window.bounds.maxX, "\(large) \(widest)")
    }

    /// The same of one that did not surely arrive, and of the way to send it again.
    @Test(arguments: ["unsure", "failed"])
    func atTheLargestTextWhatBecameOfAMessageHasTheWholeWidth(state: String) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [["id": "u1", "kind": "user", "text": "Draw the ring", "state": state]])
        try await talk.appear()
        let window = try #require(talk.field?.window)
        let words = state == "failed" ? String(localized: "Not sent.") : ChatWords.local("It may have arrived.")
        func stand() -> (said: CGRect, again: CGRect)? {
            guard let said = talk.frame(saying: words), let again = talk.frame("chat-send-again") else { return nil }
            return (said, again)
        }
        try await talk.until { stand().map { $0.said.maxX <= $0.again.minX } == true }
        window.traitOverrides.preferredContentSizeCategory = .accessibilityExtraExtraExtraLarge
        try await talk.until { stand().map { $0.said.maxY <= $0.again.minY + 1 } == true }
        try await Task.sleep(for: .milliseconds(300))
        let large = try #require(stand())
        let font = UIFont.preferredFont(forTextStyle: .caption1, compatibleWith: window.traitCollection)
        let parts = words.split(separator: " ").map { String($0).size(withAttributes: [.font: font]).width }
        #expect(large.said.width >= (parts.max() ?? 0).rounded(.down), "\(large) \(parts)")
        #expect(large.again.maxX <= window.bounds.maxX, "\(large)")
    }

    /// Its agent writes while a menu of the chat is open, and that stays as it was opened: made anew
    /// under a finger it would lose the press. That of a message that waits, and that of what the agent may do.
    @Test(arguments: ["chat-queue-menu-0", "chat-mode"])
    func aMenuOfTheChatStaysAsItWasOpenedWhileTheAgentWrites(_ id: String) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let modes = [["id": "ask", "name": "Ask", "access": "ask"], ["id": "full", "name": "Full", "access": "full"]]
        talk.options = [["id": "mode", "value": "ask", "choices": modes]]
        try await talk.appear()
        _ = try await talk.wait("Draw the ring")
        try await talk.until { talk.shows("chat-queue-menu-0") && talk.shows("chat-mode") }
        let window = try #require(talk.field?.window)
        let scene = try #require(window.windowScene)
        let place = try #require(talk.frame(id))
        let button = try #require(
            window.menuButtons.first {
                $0.convert($0.bounds, to: nil).contains(CGPoint(x: place.midX, y: place.midY))
            })
        button.performPrimaryAction()
        try await talk.until { scene.menuRows.count > 1 }
        try await Task.sleep(for: .milliseconds(600))
        let opened = scene.menuRows
        for words in ["It", "It is", "It is drawn."] {
            talk.say(#"{"n":0,"set":[{"id":"w1","kind":"text","at":90,"text":"\#(words)"}]}"#)
            try await talk.until { talk.feed.items.contains { $0.id == "w1" && $0.text == words } }
            try await Task.sleep(for: .milliseconds(150))
        }
        let now = scene.menuRows
        #expect(!now.isEmpty && now.isSubset(of: opened), "\(opened) \(now)")
        for menu in button.interactions.compactMap({ $0 as? UIContextMenuInteraction }) { menu.dismissMenu() }
        try await talk.until { scene.menuRows.isEmpty }
    }

    /// Being changed, a waiting message goes back to its place: neither way is meant.
    @Test func aWaitingMessageThatIsChangedHasOneWayBack() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let item = try await talk.wait("Draw the ring")
        talk.feed.change(item)
        try await talk.until { talk.feed.draft == "Draw the ring" && talk.shows("chat-send") }
        #expect(!talk.shows("chat-queue") && talk.label("chat-send") == String(localized: "Send"))
        // It is said as what was pressed is called, and one is edited at a time.
        try await talk.until { talk.reads(String(localized: "Being edited in the field. Send puts it back here.")) }
        talk.feed.change(item)
        #expect(talk.feed.problemWithSend == String(localized: "Send or put back the one being edited first."))
        talk.feed.write("Draw the ring in blue")
        try await talk.press("chat-send")
        try await talk.until { talk.feed.editing == nil }
    }
}
