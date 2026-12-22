import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// The field's draft, which a chat's computer keeps for every window and
/// phone: words it was not told of yet are never written over by it.
@MainActor @Suite(.serialized) struct ChatDraftTests {
    init() { ChatFeed.pause = .milliseconds(20) }

    /// Longer than it takes to tell what was typed.
    private func rest() async throws { try await Task.sleep(for: .milliseconds(80)) }
    private func said(_ talk: ScriptedChat) -> [String] { talk.asked("draft").compactMap { $0["text"] as? String } }
    /// The computer comes to hold these words, and nothing changes them.
    private func holds(_ talk: ScriptedChat, _ words: String, _ place: SourceLocation = #_sourceLocation) async throws {
        try await talk.until({ talk.draft?["text"] as? String == words }, place)
        try await rest()
        #expect(talk.draft?["text"] as? String == words, sourceLocation: place)
    }

    // MARK: Without a connection

    @Test func whatIsWrittenWithoutAConnectionStandsOnceItIsBackAndOnlyTheNewestIsTold() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        talk.feed.write("Draw")
        try await talk.until { said(talk) == ["Draw"] }
        talk.lose()
        for words in ["Draw the ring", "Draw the ring in blue"] {
            talk.feed.write(words)
            try await rest()
        }
        try await talk.reach()
        try await holds(talk, "Draw the ring in blue")
        #expect(talk.feed.draft == "Draw the ring in blue")
        #expect(said(talk) == ["Draw", "Draw the ring in blue"])
    }

    @Test func theNextMessageStandsWhereTheOneBeforeItWasSentWithoutAConnection() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        talk.feed.write("Draw the ring")
        try await talk.until { said(talk) == ["Draw the ring"] }
        talk.lose()
        // As Send does it.
        talk.feed.draft = ""
        talk.feed.sayDraft()
        talk.feed.send("Draw the ring", after: false, chat: talk.chat)
        talk.feed.write("Then the box")
        try await rest()
        try await talk.reach()
        try await holds(talk, "Then the box")
        try await talk.until { !talk.asked("send").isEmpty }
        #expect(talk.feed.draft == "Then the box")
        #expect(talk.asked("send").map { $0["text"] as? String } == ["Draw the ring"])
    }

    @Test func whatWasWrittenBeforeTheAppClosedWithoutAConnectionStandsAndIsTold() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        talk.feed.write("Draw the ring")
        try await talk.until { said(talk) == ["Draw the ring"] }
        talk.lose()
        talk.feed.write("Draw the ring in blue")
        try await rest()
        talk.startAnew()
        try await talk.reach()
        try await holds(talk, "Draw the ring in blue")
        #expect(talk.feed.draft == "Draw the ring in blue")
        // Told, it is as any other: what the desk makes of it stands here.
        talk.desk("Draw the ring in red")
        try await talk.until { talk.feed.draft == "Draw the ring in red" }
        #expect(talk.feed.fieldNote == nil)
    }

    /// When the computer answered for the words as a draft: before they were
    /// sent, after it, or never, whether they came there or not.
    enum Answered: CaseIterable { case before, after, neverThoughThere, never }

    /// The connection goes then, and with it the app or not (`closed`).
    @Test(arguments: Answered.allCases, [false, true])
    func aSentMessageIsNotInTheFieldAgainWhateverBecameOfItsDraft(answered: Answered, closed: Bool) async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        talk.holds = ["draft"]
        talk.feed.write("Draw the ring")
        try await talk.until { said(talk) == ["Draw the ring"] }
        /// It tells all what it has now, then the one that said it.
        func answers() {
            talk.desk("Draw the ring")
            talk.reply(to: "draft")
        }
        if answered == .before {
            answers()
            try await talk.until { !talk.feed.saying }
        }
        // As Send does it.
        talk.feed.draft = ""
        talk.feed.typed()
        if answered == .after {
            answers()
            try await talk.until { said(talk) == ["Draw the ring", ""] }
        }
        talk.lose()
        if answered == .neverThoughThere { talk.desk("Draw the ring") }
        talk.holds = []
        if closed { talk.startAnew() }
        try await talk.reach()
        try await talk.until { !talk.feed.writing.untold }
        try await rest()
        #expect(talk.feed.draft.isEmpty && talk.kept.isEmpty && talk.feed.fieldNote == nil)
        #expect(talk.draft?["text"] as? String ?? "" == "" && !talk.feed.writing.waits)
    }

    // MARK: Written here and elsewhere

    /// Back at what the computer had, which was told other words meanwhile
    /// and has not answered for them.
    @Test func wordsTakenBackToWhatTheComputerHadAreNotWrittenOver() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        talk.feed.write("Draw")
        try await talk.until { !talk.feed.writing.untold }
        talk.holds = ["draft"]
        talk.feed.write("Draw the ring")
        try await talk.until { said(talk) == ["Draw", "Draw the ring"] }
        talk.feed.write("Draw")
        talk.desk("Written at the desk")
        try await talk.until { talk.feed.draft != "Draw" }
        #expect(talk.feed.draft == "Draw\n\nWritten at the desk" && talk.feed.fieldNote == ChatWriting.differed)
    }

    @Test func whatWasWrittenHereAndAtTheDeskMeanwhileStandsTogether() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        talk.lose()
        talk.feed.write("Written on the way")
        talk.desk("Written at the desk")
        try await rest()
        try await talk.reach()
        try await holds(talk, "Written on the way\n\nWritten at the desk")
        #expect(talk.feed.draft == "Written on the way\n\nWritten at the desk")
        #expect(talk.feed.fieldNote == ChatWriting.differed)
    }

    @Test func whatGoesOnFromTheWordsHereTakesTheirPlaceAndIsNotSaidTwice() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        talk.lose()
        talk.feed.write("Draw the ring")
        talk.desk("Draw the ring in blue")
        try await talk.reach()
        try await talk.until { talk.feed.draft == "Draw the ring in blue" }
        try await rest()
        #expect(talk.feed.draft == "Draw the ring in blue" && talk.feed.fieldNote == nil)
    }

    @Test func aFieldEmptiedAtTheDeskIsEmptyHereUnlessTheseWordsWereNotTold() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        talk.feed.write("Draw the ring")
        try await talk.until { said(talk) == ["Draw the ring"] }
        talk.desk("")
        try await talk.until { talk.feed.draft.isEmpty }
        talk.lose()
        talk.feed.write("Then the box")
        talk.desk("")
        try await rest()
        try await talk.reach()
        try await holds(talk, "Then the box")
        #expect(talk.feed.draft == "Then the box")
    }

    @Test func quotesOfAWindowStayWithWordsWrittenOverThem() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        let quote: [String: Any] = ["from": "ring.ml, line 4", "text": "let ring = 4"]
        talk.desk("Rename it", ["quotes": [quote]])
        try await talk.until { talk.feed.extras.quotes.count == 1 }
        talk.lose()
        talk.feed.write("Rename it to shape")
        try await rest()
        talk.startAnew()
        try await talk.reach()
        try await holds(talk, "Rename it to shape")
        #expect(talk.feed.draft == "Rename it to shape" && talk.feed.extras.quotes.count == 1)
        #expect((talk.draft?["quotes"] as? [[String: Any]])?.count == 1)
    }

    // MARK: What the computer has

    /// A follower that started anew holds no draft: it is told again.
    @Test func aProgramThatHasNoDraftIsToldTheFieldsOwn() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        try await talk.reach()
        talk.feed.write("Draw the ring")
        try await talk.until { said(talk) == ["Draw the ring"] }
        talk.lose()
        talk.forget()
        try await talk.reach()
        try await talk.until { talk.draft?["text"] as? String == "Draw the ring" }
        #expect(talk.feed.draft == "Draw the ring")
    }

    /// Lost on its way, it may have come there all the same.
    @Test func whatWasSaidAsTheConnectionWentIsKnownWhenItComesBack() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        talk.holds = ["draft"]
        talk.feed.write("Draw the ring")
        try await talk.until { said(talk) == ["Draw the ring"] }
        talk.lose()
        talk.holds = []
        talk.desk("Draw the ring")
        talk.feed.write("Paint the ring")
        try await talk.reach()
        try await holds(talk, "Paint the ring")
        #expect(talk.feed.draft == "Paint the ring")
        #expect(said(talk) == ["Draw the ring", "Paint the ring"])
    }

    @Test func aDraftTheComputerDoesNotTakeStaysAndIsNotWrittenOver() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        talk.refuses["draft"] = "A draft says at most 1 MB."
        talk.feed.write("Draw the ring")
        try await talk.until { said(talk) == ["Draw the ring"] }
        try await rest()
        talk.desk("Written at the desk")
        try await rest()
        #expect(talk.feed.draft == "Draw the ring" && said(talk) == ["Draw the ring"])
        talk.refuses = [:]
        talk.feed.write("Draw")
        try await talk.until { talk.draft?["text"] as? String == "Draw" }
    }

    @Test func whatIsWrittenAtTheDeskWaitsBesideAMessageThatIsBeingChanged() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        let item = try #require(
            ChatItem(json: ["id": "u1", "kind": "user", "at": 1, "text": "Draw the ring", "key": "k"]))
        talk.feed.write("Half a thought")
        try await talk.until { said(talk) == ["Half a thought"] }
        talk.feed.change(item)
        talk.feed.write("Draw the ring in blue")
        talk.desk("Written at the desk")
        try await talk.until { talk.feed.editing?.before == "Half a thought\n\nWritten at the desk" }
        #expect(talk.feed.draft == "Draw the ring in blue")
        talk.feed.putBack()
        #expect(talk.feed.draft == "Half a thought\n\nWritten at the desk")
    }
}
