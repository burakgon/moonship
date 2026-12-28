import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What stands over a chat's field beside its turns: its pull requests, its goal, its side questions and what a long
/// conversation costs, and the menu of a link in its words.
@MainActor @Suite(.serialized) struct ChatStandsTests {
    static func pull(_ number: Int, _ state: String, _ more: [String: Any] = [:]) -> [String: Any] {
        [
            "url": "https://github.com/team/orbit/pull/\(number)", "repo": "team/orbit", "number": number, "own": true,
            "title": "Mend the parser", "state": state, "base": "main", "head": "abc\(number)",
        ].merging(more) { $1 }
    }

    @Test func aPullRequestStandsWithItsNextStepUntilItIsPutAway() async throws {
        let talk = try await ScriptedChat()
        defer {
            talk.end()
            UserDefaults.standard.removeObject(forKey: "chat-pulls-away")
        }
        try await talk.appear()
        let checks = ["of": 5, "passed": 3, "failed": 2]
        talk.plan(["pulls": [Self.pull(2, "open"), Self.pull(3, "open", ["checks": checks, "next": "fix"])]])
        // The one that a person can go on with, not the first.
        try await talk.until { talk.shows("chat-pull") }
        #expect(talk.feed.pullInSight?.number == 3)
        #expect(talk.label("chat-pull")?.contains("#3 Mend the parser") == true)
        #expect(talk.label("chat-pull")?.contains(String(localized: "\(2) of \(5) checks failed")) == true)
        #expect(talk.shows("chat-pulls-more"))
        // What mends it comes into the field, for the person to read first.
        talk.answers["pull"] = #""text":"Two checks fail. Mend them.""#
        try await talk.press("chat-pull-act")
        try await talk.until { talk.feed.draft.contains("Two checks fail.") }
        #expect(talk.asked("pull").map { $0["what"] as? String } == ["fix"])
        #expect(talk.asked("send").isEmpty)
        try await talk.press("chat-pull-away")
        #expect(talk.feed.pullInSight?.number == 2)
        // It stands another way: it is there again.
        talk.plan(["pulls": [Self.pull(3, "open", ["checks": ["of": 5, "passed": 5], "next": "merge", "methods": ["squash"]])]])
        try await talk.until { talk.feed.pullInSight?.number == 3 }
        talk.plan(["pulls": [Self.pull(3, "merged")]])
        try await talk.until { !talk.shows("chat-pull") }
    }

    @Test func aGoalSaysWhatIsLeftAndEnds() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.can.append("goal")
        try await talk.appear()
        talk.plan(["goal": ["text": "All tests\npass", "why": "two fail"]])
        try await talk.until { talk.shows("chat-goal") }
        #expect(talk.label("chat-goal") == String(localized: "Goal: \("All tests pass") · Not yet: \("two fail")"))
        try await talk.press("chat-goal-end")
        try await talk.until { talk.asked("goal").count == 1 }
        #expect(talk.asked("goal").first?["text"] as? String == "")
        talk.plan(["goal": ["text": "All tests pass", "met": true]])
        try await talk.until { talk.label("chat-goal") == String(localized: "Goal met: \("All tests pass")") }
        #expect(!talk.shows("chat-goal-end"))
    }

    @Test func aLongConversationSaysWhatItCostsAndTurnsAround() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.can.append("shorten")
        try await talk.appear()
        talk.plan(["cold": ["tokens": 240_000, "first": true]])
        talk.desk("Go on.")
        try await talk.until { talk.shows("chat-cold") }
        #expect(talk.reads(ChatColdLine.says(try #require(talk.feed.state?.cold))))
        try await talk.press("chat-cold-choose")
        try await talk.until { talk.asked("shorten").count == 1 }
        #expect(talk.asked("shorten").first?["first"] as? Bool == false)
    }

    @Test func theLastTurnThatWasStoppedStaysOpen() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        func turns(_ next: Bool) -> [[String: Any]] {
            [
                ["id": "t1", "kind": "turn", "began": 1, "end": "stopped", "ms": 9_000],
                ["id": "s1", "kind": "step", "turn": "t1", "verb": "run", "what": "make check", "state": "done"],
                ["id": "s2", "kind": "step", "turn": "t1", "verb": "run", "what": "make all", "state": "stopped"],
            ] + (next ? [["id": "t2", "kind": "turn", "began": 2, "end": "done", "ms": 1_000]] : [])
        }
        talk.begin(with: turns(false))
        try await talk.appear()
        try await talk.until { talk.reads("make check") }
        talk.begin(with: turns(true))
        try await talk.until { !talk.reads("make check") }
    }

    @Test func aMenuOffersWhatCanBeDoneWithALink() throws {
        let file = try #require(ChatLink("src/a.rs:7")?.url)
        let menu = ChatLinkMenu(file, folder: "/w/orbit") { _ in true }
        #expect(menu.title == "/w/orbit/src/a.rs:7" && menu.acts == [.open, .changes, .copyPath, .share])
        #expect(ChatLinkMenu(file, folder: "/w/orbit") { _ in false }.acts == [.open, .copyPath, .share])
        let page = ChatLinkMenu(try #require(URL(string: "https://example.com/a?b=c")), folder: "/w") { _ in false }
        #expect(page.title == "example.com" && page.acts == [.open, .copyLink, .share])
        let mail = ChatLinkMenu(try #require(URL(string: "mailto:ada@example.com")), folder: "/w") { _ in false }
        #expect(mail.acts == [.copyLink] && mail.copied == "ada@example.com")
    }

    @Test func aFingerOnALinkFindsItAndOnOtherWordsNone() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [
            ["id": "t1", "kind": "turn", "began": 1, "end": "done", "ms": 1_000],
            ["id": "i1", "kind": "text", "turn": "t1", "text": "Read [the notes](https://example.com/n) before you go on."],
        ])
        try await talk.appear()
        func layer(_ view: UIView?) -> ChatMarkView? {
            guard let view else { return nil }
            return view as? ChatMarkView ?? view.subviews.lazy.compactMap { layer($0) }.first
        }
        let marks = try #require(layer(talk.window))
        // Where the letters are is only read once a finger is down.
        marks.marks.read(true)
        try await talk.until { marks.marks.views.values.contains { !$0.links.isEmpty } }
        let piece = try #require(marks.marks.views.values.first { !$0.links.isEmpty })
        func middle(_ words: String) throws -> CGPoint {
            let range = (piece.words as NSString).range(of: words)
            let place = try #require(piece.rects(range.location..<NSMaxRange(range), on: false).first)
            return piece.convert(CGPoint(x: place.midX, y: place.midY), to: marks)
        }
        #expect(marks.link(at: try middle("notes"))?.url.host() == "example.com")
        #expect(marks.link(at: try middle("before")) == nil)
    }

    @Test func sideQuestionsStandOverTheFieldAndCloseThere() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.can.append("kin")
        talk.host.terminals[9] = Terminal(id: 9, host: talk.host)
        talk.answers["kin"] =
            #""came":[{"chat":"c9","as":"side","agent":"claude","name":"Side: which port","terminal":9},{"chat":"c8","as":"side","agent":"claude","name":"Side: old","ended":true}]"#
        try await talk.appear()
        talk.plan(["came": ["side": 2, "rev": 1]])
        try await talk.until { talk.shows("chat-side-9") }
        #expect(talk.label("chat-side-9") == "which port")
        #expect(talk.feed.family.sides(on: talk.host).count == 1)
    }
}

@MainActor extension NewWorkRules {
    /// The page stays for the next one, with everything that was chosen.
    @Test func whatIsStartedWithoutLeavingEmptiesThePageAndKeepsWhatWasChosen() throws {
        let (_, host) = try window()
        let draft = host.projects.catalog.map { _ in StartDraft() } ?? StartDraft()
        let orbit = try item("orbit", on: host)
        draft.choose(orbit, on: host.id)
        draft.words = "Mend the parser"
        draft.agent = "codex"
        draft.place = .from("topic")
        let ask = draft.ask
        let sent = start(ask, on: host, in: orbit)
        draft.went(sent, noted: false)
        draft.sent = sent
        draft.stays(after: sent, chosen: ask)
        #expect(draft.words.isEmpty && draft.sent == nil && sent.stays)
        #expect(draft.agent == "codex" && draft.place == .from("topic") && draft.source?.id.word == "orbit")
        draft.say(sent)
        #expect(draft.stayed?.name == "Mend the parser" && draft.stayed?.failed == false)
    }
}
