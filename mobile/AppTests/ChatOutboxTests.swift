import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What was sent from a chat's field goes whole and once, over a lost
/// connection and a restart of the app; what the chat does not take is in the
/// field again, with its files.
@MainActor @Suite(.serialized) struct ChatOutboxTests {
    init() { ChatFeed.pause = .milliseconds(20) }

    private func picture(_ name: String = "ring.png", bytes: Int = 3 << 20) -> Moonship.Attachment {
        Moonship.Attachment(bytes: Data(repeating: 7, count: bytes), name: name)
    }
    private let quote: [String: Any] = ["from": "ring.ml, line 4", "text": "let ring = 4"]
    private let drawing: [String: Any] = ["path": "/shop/ring.png", "name": "ring.png", "type": "image/png"]
    private func said(_ talk: ScriptedChat) -> [String] { talk.asked("send").compactMap { $0["text"] as? String } }

    // MARK: While its files go up

    @Test func theFieldIsFreeWhilePicturesGoUpAndWhatIsSentFromItGoesAfterThem() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.holds = ["part"]
        talk.feed.write("Look at this")
        talk.feed.attached = [picture()]
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("part").isEmpty }
        #expect(
            talk.feed.draft.isEmpty && talk.feed.attached.isEmpty && talk.feed.outbox.map(\.text) == ["Look at this"])
        talk.feed.write("Then the box")
        try await talk.press("chat-send")
        talk.feed.write("And the lid")
        #expect(said(talk).isEmpty)
        // Its upload goes on once the connection is there again.
        talk.holds = []
        talk.lose()
        try await talk.reach()
        try await talk.until { talk.feed.outbox.isEmpty }
        #expect(said(talk) == ["Look at this", "Then the box"] && talk.feed.draft == "And the lid")
        #expect(talk.files.values.map { $0 } == [3 << 20])
        #expect((talk.asked("send").first?["files"] as? [String])?.count == 1)
    }

    @Test func aQuotePutInTheFieldAtTheDeskWhilePicturesGoUpStays() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.holds = ["part"]
        talk.feed.write("Look at this")
        talk.feed.attached = [picture()]
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("part").isEmpty }
        try await Task.sleep(for: .milliseconds(100))
        talk.desk("Rename it", ["quotes": [quote]])
        try await talk.until { talk.feed.extras.quotes.count == 1 }
        talk.holds = []
        talk.lose()
        try await talk.reach()
        try await talk.until { said(talk) == ["Look at this"] }
        try await Task.sleep(for: .milliseconds(100))
        #expect(talk.feed.extras.quotes.count == 1 && talk.feed.draft == "Rename it")
        #expect((talk.draft?["quotes"] as? [Any])?.count == 1)
    }

    // MARK: Not taken

    @Test func aRefusedMessageIsInTheFieldAgainWithItsFilesBeforeWhatWasWrittenSince() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.desk("Look at this", ["quotes": [quote], "files": [drawing]])
        try await talk.until { talk.feed.extras.files.count == 1 }
        talk.feed.attached = [picture("box.png", bytes: 9)]
        talk.refuses["send"] = "It works on something else."
        talk.holds = ["part"]
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("part").isEmpty }
        talk.feed.write("Then the lid")
        talk.holds = []
        talk.lose()
        try await talk.reach()
        try await talk.until { talk.feed.problemWithSend != nil }
        try await Task.sleep(for: .milliseconds(100))
        #expect(talk.feed.draft == "Look at this\n\nThen the lid")
        #expect(talk.feed.attached.map(\.name) == ["box.png"] && talk.feed.attached.first?.bytes.count == 9)
        #expect(talk.feed.extras.quotes.count == 1 && talk.feed.extras.files.count == 1)
        #expect(talk.feed.outbox.isEmpty)
    }

    @Test func aFileThatCouldNotGoGivesItsMessageBack() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.refuses["file"] = "A file needs a name and is at most 50 MB."
        talk.feed.write("Look at this")
        talk.feed.attached = [picture()]
        try await talk.press("chat-send")
        try await talk.until { talk.feed.problemWithSend != nil }
        #expect(talk.feed.draft == "Look at this" && talk.feed.attached.map(\.name) == ["ring.png"])
        #expect(said(talk).isEmpty && talk.feed.outbox.isEmpty)
    }

    // MARK: Without a connection, over a restart

    @Test func aMessageWithAWindowsFilesWaitsForTheConnectionAsAnyOther() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.desk("Look at this", ["quotes": [quote], "files": [drawing]])
        try await talk.until { talk.feed.extras.files.count == 1 }
        talk.lose()
        try await talk.press("chat-send")
        talk.startAnew()
        try await talk.reach()
        try await talk.appear()
        try await talk.until { said(talk).count == 1 }
        #expect(said(talk) == ["> **ring.ml, line 4**\n> let ring = 4\n\nLook at this"])
        #expect((talk.asked("send").first?["files"] as? [[String: Any]])?.first?["path"] as? String == "/shop/ring.png")
        try await talk.until { talk.feed.outbox.isEmpty }
        #expect(talk.feed.draft.isEmpty && talk.feed.extras.empty)
    }

    @Test func picturesChosenHereGoWithTheirMessageAfterTheAppClosed() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.lose()
        talk.feed.write("Look at this")
        talk.feed.attached = [picture(), picture("box.png", bytes: 9)]
        try await talk.press("chat-send")
        talk.startAnew()
        try await talk.reach()
        try await talk.appear()
        try await talk.until { said(talk) == ["Look at this"] }
        #expect(talk.asked("file").compactMap { $0["name"] as? String } == ["ring.png", "box.png"])
        #expect(talk.files.values.sorted() == [9, 3 << 20])
        try await talk.until { talk.feed.outbox.isEmpty }
        #expect(talk.feed.draft.isEmpty && talk.feed.attached.isEmpty)
    }
}
