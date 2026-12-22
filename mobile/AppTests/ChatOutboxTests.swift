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

    // MARK: After a command

    /// A chat with modes and commands, and `words` sent from its field.
    private func sent(_ words: String, refused: String? = nil) async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.can += ["compact", "clear", "fork"]
        talk.options = [
            [
                "id": "mode", "value": "ask",
                "choices": [
                    ["id": "ask", "name": "Ask", "access": "ask"], ["id": "plan", "name": "Plan", "plan": true],
                ],
            ]
        ]
        if let refused { for what in ["option", "compact"] { talk.refuses[what] = refused } }
        try await talk.reach()
        try await talk.appear()
        talk.feed.write(words)
        try await talk.press("chat-send")
        return talk
    }

    @Test func wordsAfterPlanArePlannedAndThoseAfterCompactGoWithIt() async throws {
        let plan = try await sent("/plan rewrite the importer")
        defer { plan.end() }
        try await plan.until { said(plan) == ["rewrite the importer"] }
        #expect(plan.asked("option").map { $0["value"] as? String } == ["plan"] && plan.feed.draft.isEmpty)
        let compact = try await sent("/compact keep the API notes")
        defer { compact.end() }
        try await compact.until { !compact.asked("compact").isEmpty }
        #expect(
            compact.asked("compact").first?["words"] as? String == "keep the API notes" && compact.feed.draft.isEmpty)
    }

    @Test func aCommandThatIsNotTakenGivesItsWordsBack() async throws {
        for words in ["/plan rewrite the importer", "/compact keep the API notes"] {
            let talk = try await sent(words, refused: "It can't change while it works.")
            defer { talk.end() }
            try await talk.until { talk.feed.problemWithSend != nil }
            #expect(talk.feed.draft == words && said(talk).isEmpty && talk.feed.outbox.isEmpty)
        }
    }

    @Test func wordsAfterACommandThatTakesNoneStayInTheField() async throws {
        for command in ["/clear", "/fork"] {
            let talk = try await sent(command + " and then the box")
            defer { talk.end() }
            try await talk.until { talk.feed.draft == "and then the box" }
            #expect(said(talk).isEmpty && talk.asked("clear").count == (command == "/clear" ? 1 : 0))
        }
    }

    // MARK: A waiting message that is changed

    /// Three wait, and something was begun in the field.
    private func threeWait() async throws -> (talk: ScriptedChat, second: ChatItem) {
        let talk = try await ScriptedChat()
        try await talk.reach()
        _ = try await talk.wait("One")
        let second = try await talk.wait("Two", files: [drawing])
        _ = try await talk.wait("Three")
        talk.feed.write("Half a thought")
        return (talk, second)
    }

    /// Its files, as it waits now.
    private func files(_ talk: ScriptedChat, of words: String) -> [String] {
        let item = talk.items.first { $0["text"] as? String == words }
        return (item?["files"] as? [[String: Any]] ?? []).compactMap { $0["path"] as? String }
    }

    @Test func aMessageBeingChangedStandsInTheFieldAfterTheAppClosedAndGoesBackWhole() async throws {
        let (talk, second) = try await threeWait()
        defer { talk.end() }
        talk.feed.change(second)
        try await talk.until { talk.waiting == ["One", "Three"] }
        talk.feed.write("Two and a half")
        talk.startAnew()
        #expect(talk.feed.draft == "Two and a half" && talk.feed.editing?.text == "Two")
        try await talk.reach()
        talk.feed.putBack()
        try await talk.until { talk.waiting == ["One", "Two", "Three"] }
        #expect(files(talk, of: "Two") == ["/shop/ring.png"] && talk.feed.draft == "Half a thought")
    }

    @Test func aChangedMessageAndOnePutBackGoToTheirPlaceWhereTheAppClosedBeforeTheyWereTaken() async throws {
        for save in [true, false] {
            let (talk, second) = try await threeWait()
            defer { talk.end() }
            talk.feed.change(second)
            try await talk.until { talk.waiting == ["One", "Three"] }
            talk.feed.write("Two and a half")
            talk.holds = ["send"]
            if save { talk.feed.saveChange("Two and a half") } else { talk.feed.putBack() }
            try await talk.until { !talk.asked("send").isEmpty }
            talk.startAnew()
            talk.holds = []
            try await talk.reach()
            talk.feed.resume(chat: talk.chat)
            let words = save ? "Two and a half" : "Two"
            try await talk.until { talk.waiting == ["One", words, "Three"] }
            #expect(files(talk, of: words) == ["/shop/ring.png"] && talk.feed.draft == "Half a thought")
        }
    }

    @Test func aMessageChangedWithoutAConnectionTakesThePlaceOfTheOneItWas() async throws {
        let (talk, second) = try await threeWait()
        defer { talk.end() }
        talk.lose()
        talk.feed.change(second)
        #expect(talk.feed.queued.map(\.text) == ["One", "Three"])
        talk.feed.write("Two and a half")
        talk.feed.saveChange("Two and a half")
        talk.startAnew()
        try await talk.reach()
        talk.feed.resume(chat: talk.chat)
        try await talk.until { talk.waiting.contains("Two and a half") }
        #expect(talk.waiting == ["One", "Two and a half", "Three"])
    }

    @Test func aRefusedChangeIsInTheFieldBeforeWhatWasWrittenSince() async throws {
        let (talk, second) = try await threeWait()
        defer { talk.end() }
        talk.feed.change(second)
        try await talk.until { talk.waiting == ["One", "Three"] }
        talk.refuses["send"] = "It works on something else."
        talk.feed.saveChange("Two and a half")
        talk.feed.write("Half a thought and more")
        try await talk.until { talk.feed.problemWithSend != nil }
        #expect(talk.feed.draft == "Two and a half\n\nHalf a thought and more")
        #expect(talk.feed.extras.files.count == 1)
    }

    /// The turn ended as Edit was pressed: the agent has the message.
    @Test func aMessageThatWentToTheAgentBeforeItCouldBeChangedIsNotSentAgain() async throws {
        for changed in ["", "Two and a half"] {
            let (talk, second) = try await threeWait()
            defer { talk.end() }
            talk.lose()
            talk.feed.change(second)
            if !changed.isEmpty { talk.feed.write(changed) }
            talk.next()
            talk.next()
            try await talk.reach()
            try await talk.until { talk.feed.problemWithSend == ChatFeed.wentOn }
            #expect(talk.feed.editing == nil && talk.asked("send").isEmpty && talk.waiting == ["Three"])
            #expect(talk.feed.draft == (changed.isEmpty ? "" : changed + "\n\n") + "Half a thought")
        }
    }

    @Test func aMessageNotTakenWhileAnotherIsChangedWaitsBesideIt() async throws {
        let (talk, second) = try await threeWait()
        defer { talk.end() }
        talk.refuses["send"] = "It works on something else."
        talk.feed.send("Then the box", after: true, chat: talk.chat)
        talk.feed.change(second)
        try await talk.until { talk.feed.problemWithSend != nil }
        #expect(talk.feed.draft == "Two" && talk.feed.editing?.before == "Then the box\n\nHalf a thought")
    }

    /// A chat that moves no messages changes them where they wait.
    @Test func aMessageChangedWhereItWaitsIsChangedAfterTheAppClosed() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.can = ["queue", "draft"]
        try await talk.reach()
        let item = try await talk.wait("One")
        talk.feed.change(item)
        #expect(talk.asked("drop").isEmpty)
        talk.lose()
        talk.feed.saveChange("One and a half")
        talk.startAnew()
        try await talk.reach()
        talk.feed.resume(chat: talk.chat)
        try await talk.until { talk.waiting == ["One and a half"] }
    }
}
