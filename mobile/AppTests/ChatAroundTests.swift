import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What an agent waits for that is done elsewhere, and what those ask that it began.
@MainActor @Suite(.serialized) struct ChatAroundTests {
    private func wait(_ id: String, _ says: String) -> [String: Any] { ["id": id, "says": says, "since": 1] }

    @Test func doneTakesItsLineAwayAndARefusalBringsItBack() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let feed = talk.feed
        talk.plan(["waits": ["a", "b", "c", "d"].map { wait($0, "Sign in at " + $0) }])
        try await talk.until { feed.elsewhere.count == 4 }
        // Three stand there, and the last of them says how many more there are.
        #expect(talk.shows("chat-waits-c") && !talk.shows("chat-waits-d"))
        #expect(talk.reads(String(localized: "Waits for you: \("Sign in at c") (and \(1) more)")))
        talk.refuses["waited"] = "Its computer did not take that."
        feed.did(feed.elsewhere[0])
        #expect(feed.elsewhere.map(\.id) == ["b", "c", "d"])
        // The next came under the finger: the same press is not for it.
        feed.did(feed.elsewhere[0])
        #expect(feed.elsewhere.count == 3)
        try await talk.until { feed.elsewhere.count == 4 && feed.problemWithSend != nil }
        #expect(talk.asked("waited").compactMap { $0["id"] as? String } == ["a"])
    }

    private func helper(_ ask: String, _ says: String, name: String = "Codex") -> [String: Any] {
        [
            "id": "h" + ask, "session": "s", "terminal": "12", "agent": "codex", "name": name,
            "about": "Check the page", "at": "asks", "says": says, "ask": ask,
        ]
    }

    @Test func aHelperIsAnsweredOnItsCardAndTheFieldStaysTheChats() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let feed = talk.feed
        talk.helpersAsk = ["r1"]
        talk.plan(["helpers": [helper("r1", "Which colour?"), helper("r2", "Which size?", name: "Pi")]])
        try await talk.until { talk.shows("chat-helper-asks") }
        #expect(
            talk.label("chat-helper-asks") == String(localized: "\("Codex") and \(1) more ask: \("Which colour?")"))
        // It comes as a line, and as a card once that is asked for.
        #expect(feed.helperInFront == nil && !talk.shows("helper-send"))
        try await talk.press("chat-helper-show")
        try await talk.until { talk.shows("helper-send") }
        #expect(feed.helperInFront?.id == "r1")
        feed.around.words["r1"] = "Blue"
        let ask = try #require(feed.helperInFront)
        async let one: Void = feed.answer(ask, "Blue")
        async let two: Void = feed.answer(ask, "Blue")
        _ = await (one, two)
        #expect(talk.asked("answer").count == 1 && feed.draft.isEmpty)
        #expect(talk.asked("answer").first?["answers"] as? [String: [String]] == ["q1": ["Blue"]])
        #expect(feed.around.open == nil && feed.around.words.isEmpty)
        // What was begun for one that asks no more is not lost.
        feed.around.open = "r2"
        feed.around.words["r2"] = "The small one"
        talk.plan(["helpers": [Any]()])
        try await talk.until { feed.around.open == nil }
        #expect(feed.draft == "The small one")
    }

    @Test func theListSaysWhatItWants() {
        var facts = Facts(id: 4)
        (facts.program, facts.questions, facts.questionRevision) = ("claude", 1, 2)
        facts.asksFor = "npm token"
        var listing = ListComputer(rows: [], facts: [4: facts], layout: Sidebar())
        // A row begins large, whatever the language puts first.
        func row(_ line: String) -> String { line.prefix(1).uppercased() + line.dropFirst() }
        #expect(listing.says(4) == row(String(localized: "Asks for \("npm token")")))
        facts.elsewhere = true
        listing = ListComputer(rows: [], facts: [4: facts], layout: Sidebar())
        #expect(listing.says(4) == row(String(localized: "Waits for you: \("npm token")")))
        facts.asksFor = ""
        #expect(facts.wantsLine == nil)
    }
}
