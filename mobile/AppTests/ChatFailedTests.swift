import Foundation
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// Why a turn failed, in the conversation, and what helps: only what can be done here and now, and
/// each once. A plan that is used up is said over the field for as long as it is.
@MainActor @Suite(.serialized) struct ChatFailedTests {
    private static let own =
        "529 {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"},\"request_id\":\"req_011CTest\"} after 10 tries, the last of them 38 seconds after the one before, on https://api.example.com/v1/messages"

    private func note(
        _ kind: String, _ text: String, _ actions: [(String, String)] = [], more: String? = nil,
        failure: [String: Any] = [:]
    ) -> [String: Any] {
        var note: [String: Any] = [
            "id": "n1", "kind": "note", "turn": "t1", "tone": kind == "limit" ? "warn" : "bad", "text": text,
            "failure": ["kind": kind].merging(failure) { $1 },
            "actions": actions.map { ["id": $0.0, "name": $0.1] },
        ]
        note["more"] = more
        return note
    }

    private func said(_ note: [String: Any]) -> [[String: Any]] {
        [
            ["id": "u1", "kind": "user", "text": "Mend the list."],
            ["id": "t1", "kind": "turn", "began": 0, "ms": 184_000, "end": "failed"],
            ["id": "x1", "kind": "text", "turn": "t1", "text": "I look for where it begins."], note,
        ]
    }

    /// Its computer has a chat with these accounts.
    private func accounts(_ talk: ScriptedChat, _ all: [AgentProfile]) async throws {
        talk.computer.answers["list"] = { _ in
            #"""
            {"version":1,"workspaces":[{"id":"\#(ScriptedComputer.id)","root":"/shop","project":"shop","name":"draw-less",
            "folder":"/shop/draw-less","branch":"topic","terminals":[1,5],"git":true}],"agents":["claude","codex"],
            "chatAgents":["claude","codex"],"profiles":[]}
            """#
        }
        talk.host.projects.refresh(on: talk.host)
        try await talk.until { talk.host.canChat("claude") }
        talk.host.projects.profiles = all
    }

    private let work = AgentProfile(id: "claude@work", agent: "claude", title: "Claude Code · Work", name: "Work")
    private let home = AgentProfile(id: "claude@home", agent: "claude", title: "Claude Code · Home", name: "Home")
    private let codex = AgentProfile(id: "codex", agent: "codex", title: "Codex")

    // MARK: Why

    @Test func aFailureIsOneSentenceWithTheAgentsOwnWordsFoldedUnderIt() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(
            with: said(note("busy", "Claude is overloaded at the moment.", [("carry-on", "Continue")], more: Self.own)))
        try await talk.appear()
        try await talk.until { talk.shows("note-own-n1") }
        #expect(talk.reads(ChatWords.local("Claude is overloaded at the moment.")))
        // Two lines of them stand there, and a press opens all.
        let folded = try #require(talk.frame("note-own-n1")).height
        try await talk.press("note-own-n1")
        #expect(talk.feed.opened.contains("whole-n1"))
        try await talk.until { talk.frame("note-own-n1").map { $0.height > folded * 1.5 } == true }
        #expect(talk.label("note-action-carry-on") == ChatWords.local("Continue"))
        try await talk.press("note-action-carry-on")
        try await talk.until { talk.asked("act").count == 1 }
        #expect(talk.asked("act").first?["id"] as? String == "n1")
        #expect(talk.asked("act").first?["action"] as? String == "carry-on")
    }

    @Test func aPressGoesOnceAndARefusalIsRead() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: said(note("server", "Claude’s service failed.", [("carry-on", "Continue")])))
        try await talk.appear()
        talk.holds = ["act"]
        try await talk.press("note-action-carry-on")
        try await talk.until { talk.asked("act").count == 1 }
        #expect(!talk.takes("note-action-carry-on"))
        talk.pressDim("note-action-carry-on")
        try await Task.sleep(for: .milliseconds(80))
        #expect(talk.asked("act").count == 1)
        talk.reply(to: "act", refusing: "It is over already.")
        try await talk.until { talk.takes("note-action-carry-on") }
        #expect(talk.feed.problemWithSend == "It is over already.")
    }

    // MARK: What helps

    @Test func onlyWhatCanBeDoneHereIsOffered() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let all = [
            ("sign-in", "Sign In"), ("other-account", "Continue with Another Agent…"), ("other-model", "Choose Model…"),
        ]
        talk.begin(with: said(note("model", "Claude does not have this model.", all)))
        try await talk.appear()
        func offered(_ note: [String: Any]? = nil) throws -> [String] {
            let item = try #require(
                note.map { ChatItem(json: $0) } ?? talk.feed.items.first { $0.id == "n1" })
            return talk.feed.offers(of: item, on: talk.host, in: talk.terminal).map(\.id)
        }
        // There is no other account, and no model to choose.
        #expect(try offered() == ["sign-in"])
        try await accounts(talk, [work])
        talk.host.layout.profiles[5] = "claude@work"
        #expect(try offered() == ["sign-in"])
        talk.host.projects.profiles = [codex, home, work]
        #expect(try offered() == ["sign-in", "other-account"])
        // Of its own agent the others come first, and never the one that has it.
        #expect(talk.feed.others(on: talk.host, in: talk.terminal).map(\.id) == ["claude@home", "codex"])
        func models(_ second: [String: Any], locked: Bool = false) async throws {
            let choices = [["id": "a", "name": "Model A"], ["id": "b", "name": "Model B"].merging(second) { $1 }]
            talk.options = [["id": "model", "value": "a", "choices": choices, "locked": locked]]
            talk.plan([:])
            try await talk.until {
                let model = ChatStart.option(talk.feed.state, "model")
                return model != nil && ChatStart.locked(model) == locked
                    && ChatStart.choices(model).last?.why == (second["why"] as? String).map(ChatWords.sentences)
            }
        }
        try await models(["why": "Not on this plan."])
        #expect(try offered() == ["sign-in", "other-account"])
        try await models([:])
        #expect(try offered() == ["sign-in", "other-account", "other-model"])
        try await models([:], locked: true)
        #expect(try offered() == ["sign-in", "other-account"])
        // Compact where the chat can.
        let long = note("long", "The conversation is too long for one request.", [("compact", "Compact")])
        #expect(try offered(long) == [])
        talk.can.append("compact")
        talk.plan([:])
        try await talk.until { talk.feed.state?.can.contains("compact") == true }
        #expect(try offered(long) == ["compact"])
    }

    @Test func whatTheAppDoesItselfIsNotSent() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await accounts(talk, [work, home])
        talk.host.layout.profiles[5] = "claude@work"
        talk.options = [
            ["id": "model", "value": "a", "choices": [["id": "a", "name": "A"], ["id": "b", "name": "B"]]]
        ]
        talk.begin(
            with: said(
                note(
                    "signin", "Claude Code is not signed in on this computer.",
                    [
                        ("sign-in", "Sign In"), ("other-account", "Continue with Another Agent…"),
                        ("other-model", "Choose Model…"),
                    ]
                )))
        try await talk.appear()
        try await talk.press("note-action-other-account")
        #expect(talk.feed.sheet == .elsewhere)
        try await talk.until { talk.shows("continue-claude@home") }
        #expect(!talk.shows("continue-claude@work"))
        talk.feed.sheet = nil
        try await talk.until { talk.sheet == nil }
        try await talk.press("note-action-other-model")
        #expect(talk.feed.sheet == .model)
        talk.feed.sheet = nil
        try await talk.until { talk.sheet == nil }
        // Its own program is where one signs in.
        try await talk.press("note-action-sign-in")
        try await talk.until { talk.asked("form").count == 1 }
        #expect(talk.asked("form").first?["form"] as? String == "terminal" && talk.asked("act").isEmpty)
    }

    @Test func signingInFromAFollowedChatShowsItsTerminal() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        talk.host.showTalk(5, as: .chat)
        talk.begin(
            with: said(note("signin", "Claude Code is not signed in on this computer.", [("sign-in", "Sign In")])))
        talk.plan(["follows": true])
        try await talk.appear()
        try await talk.press("note-action-sign-in")
        #expect(!talk.terminal.showsChatView && talk.asked("form").isEmpty && talk.asked("act").isEmpty)
    }

    // MARK: A plan that is used up

    /// The card says it, with whose it is and which of its limits; the note of it, by this phone's
    /// clock, is there again once something else happens.
    @Test(arguments: [false, true]) func aLimitIsSaidOnceForAsLongAsItHolds(follows: Bool) async throws {
        let talk = try await ScriptedChat(follows: follows)
        defer { talk.end() }
        if follows { talk.host.showTalk(5, as: .chat) }
        try await accounts(talk, [work, home])
        talk.host.layout.profiles[5] = "claude@work"
        let reset = (Date.now.timeIntervalSince1970 + 3_600).rounded(.down)
        let text = "Your weekly limit is used up until 03:00."
        talk.begin(
            with: said(
                note(
                    "limit", text, [("go-on", "Go On at 03:00")],
                    failure: ["name": "weekly limit", "until": reset * 1_000])))
        talk.can.append("go-on")
        talk.plan([
            "planStop": ["case": "used-up", "until": reset * 1_000, "limit": "weekly limit"],
            "usedUp": ["until": reset * 1_000],
        ])
        try await talk.appear()
        try await talk.until { talk.shows("chat-going-which") }
        #expect(talk.label("chat-going-which") == "Work · " + ChatWords.local("weekly limit"))
        #expect(talk.shows("chat-going-at") && talk.shows("chat-going-carry"))
        #expect(!talk.shows("note-action-go-on"))
        // Somebody wrote: the plan stands no more, and what happened then is in its place.
        talk.plan([:])
        try await talk.until { !talk.shows("chat-going-which") && talk.shows("note-action-go-on") }
        let now = UInt64(Date.now.timeIntervalSince1970)
        let name = ChatWords.local("weekly limit")
        let whole = String(localized: "Your \(name) is used up until \(PlanStopWords.when(UInt64(reset), now: now)).")
        #expect(talk.reads(whole.prefix(1).localizedUppercase + whole.dropFirst()))
        // The time on its button is this phone's too, and not the computer's.
        #expect(talk.label("note-action-go-on") == PlanStopWords.goOn(at: UInt64(reset), now: now))
    }

    @Test func aLimitThatIsOverOffersNoTimeToGoOnAt() throws {
        let told = note(
            "limit", "Your 5-hour limit is used up until 03:00.",
            failure: ["name": "5-hour limit", "until": 1_797_000_000_000])
        let item = try #require(ChatItem(json: told))
        let failed = try #require(ChatFailed(item))
        #expect(failed.limit == PlanStop(case: .usedUp, until: 1_797_000_000, limit: "5-hour limit"))
        #expect(ChatFailed(try #require(ChatItem(json: note("limit", "x"))))?.limit?.limit == PlanStop.unnamed)
        // Any other failure has none, whatever else it tells, and a plain note is no failure.
        #expect(
            ChatFailed(try #require(ChatItem(json: note("busy", "x", failure: ["until": 1_797_000_000_000]))))?.limit
                == nil)
        #expect(ChatFailed(try #require(ChatItem(json: ["id": "n2", "kind": "note", "text": "Compacted."]))) == nil)
    }

    @Test func whereNoOtherAccountIsItIsNotOfferedAndAnUnknownTimeIsSaid() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await accounts(talk, [work])
        talk.host.layout.profiles[5] = "claude@work"
        talk.begin(with: said(note("limit", "Your usage limit is used up.")))
        talk.plan(["planStop": ["case": "used-up", "limit": "usage limit"], "usedUp": [String: Any]()])
        try await talk.appear()
        try await talk.until { talk.shows("chat-going-now") }
        #expect(!talk.shows("chat-going-carry") && !talk.shows("chat-going-snooze"))
        #expect(talk.label("chat-going-which") == "Work" && talk.reads(String(localized: "Reset time unknown")))
        // To go on it is told what to go on with: a bare word lets it stay with a smaller model.
        try await talk.press("chat-going-now")
        try await talk.until { talk.asked("send").count == 1 }
        #expect(talk.asked("send").first?["text"] as? String == ChatBlocked.words)
    }

    @Test func itsRowLeavesTheListUntilThePlanRenews() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await accounts(talk, [work])
        talk.host.layout.list = ListState()
        for word in ["snooze", "restore"] { talk.computer.answers[word] = { _ in #"{"version":1}"# } }
        try await talk.until { talk.host.row(of: 5) != nil }
        let row = try #require(talk.host.row(of: 5))
        let until = UInt64(Date.now.timeIntervalSince1970) + 7_200
        talk.plan([
            "planStop": ["case": "goes-on", "until": Double(until) * 1_000, "limit": "5-hour limit"],
            "usedUp": ["until": Double(until) * 1_000], "goOn": ["at": Double(until) * 1_000],
        ])
        try await talk.appear()
        try await talk.press("chat-going-snooze")
        try await talk.until { !talk.computer.asked("snooze").isEmpty }
        let asked = try #require(talk.computer.asked("snooze").first)
        #expect(asked.prefix(2) == ["snooze", row.word])
        let seconds = try #require(asked.last.flatMap { Int($0.dropFirst()) })
        #expect(asked.last?.first == "+" && (7_100...7_200).contains(seconds))
        // It is said here, where its row is not in sight, with the way back.
        try await talk.until { talk.shows("session-undo") }
        // Once it is away it is not offered again.
        talk.host.layout.list?.marks[row] = RowMark(put: .snoozed(until: until), at: until - 7_200, why: .person)
        try await talk.until { !talk.shows("chat-going-snooze") && talk.shows("chat-going-now") }
        try await talk.press("session-undo")
        try await talk.until { talk.computer.asked("restore") == [["restore", row.word]] }
    }

    // MARK: Signing in

    /// Nobody is signed in: the agent's own sign-in goes on in the chat (0.57). A code to type on its page is
    /// copied as that opens, one that its page shows is given on a card, and no Terminal is needed.
    @Test func signingInGoesOnInTheChat() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let out = "Codex is not signed in on this computer."
        talk.begin(with: said(note("signin", out, [("sign-in-here", "Sign In")])))
        talk.plan(["signin": true, "signs": ["id": "n1"]])
        try await talk.appear()
        #expect(!talk.shows("chat-blocked-action") && !talk.shows("note-signs-n1"))
        try await talk.press("note-action-sign-in-here")
        try await talk.until { talk.asked("act").count == 1 }
        #expect(talk.asked("act").first?["action"] as? String == "sign-in-here")
        #expect(talk.asked("act").first?["id"] as? String == "n1")

        talk.plan(["signin": true, "signs": ["id": "n1", "says": "Waiting for you to sign in."]])
        let page = "https://auth.openai.com/codex/device"
        _ = try await talk.ask([
            "id": "k1", "of": "link", "signs": "codex", "types": "LAB1-23456", "server": "Codex", "url": page, "what": page,
            "title": "Sign in to Codex with the code LAB1-23456: open the page and type it there.",
        ])
        try await talk.until { talk.shows("note-signs-n1") && talk.shows("ask-page-code") }
        #expect(talk.reads(ChatWords.local("Waiting for you to sign in.")) && talk.reads("LAB1-23456"))
        #expect(talk.reads(String(localized: "Sign in to \("Codex")")) && !talk.shows("ask-page") && !talk.shows("ask-server"))
        // It opens as often as it is pressed, and nothing is answered by that.
        for _ in 0..<2 {
            UIPasteboard.general.string = ""
            try await talk.press("ask-page-open")
            #expect(talk.fleet.link?.url.absoluteString == page && UIPasteboard.general.string == "LAB1-23456")
            talk.fleet.link = nil
        }
        #expect(talk.asked("answer").isEmpty && !talk.shows("ask-page-done"))
        #expect(talk.label("ask-decline") == String(localized: "Cancel"))

        let item = try await talk.ask(
            [
                "id": "k2", "of": "secret", "signs": "claude", "title": "Sign in to Claude Code",
                "why": "Sign in on the page, then paste the code it shows here.",
                "url": "https://claude.ai/oauth/authorize?code=true",
                "fields": [["id": "CODE", "name": "Code", "needed": true]],
            ], over: "k1", now: "gone")
        try await talk.until { talk.shows("ask-key-CODE") }
        #expect(talk.reads(ChatWords.local("Sign in on the page, then paste the code it shows here.")))
        #expect(talk.label("ask-key-save") == String(localized: "Sign In") && talk.shows("ask-key-open"))
        talk.feed.keys[item.id, "CODE"] = "right#one"
        try await talk.press("ask-key-save")
        try await talk.until { talk.asks.isEmpty }
        #expect(talk.asked("answer").last?["secret"] as? [String: String] == ["CODE": "right#one"])
    }

    /// Where no failure says it, the line over the field does; a computer from before 0.57 leads to its Terminal.
    @Test func theLineOverTheFieldSignsInWhereItsComputerCan() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.plan(["signin": true, "signs": [String: Any]()])
        try await talk.appear()
        try await talk.until { talk.shows("chat-blocked-action") }
        #expect(talk.label("chat-blocked-action") == String(localized: "Sign In"))
        try await talk.press("chat-blocked-action")
        try await talk.until { talk.asked("act").count == 1 }
        #expect(talk.asked("act").first?["action"] as? String == "sign-in-here" && talk.asked("act").first?["id"] == nil)
        talk.plan(["signin": true])
        try await talk.until { talk.label("chat-blocked-action") == String(localized: "Sign In in Terminal") }
        try await talk.press("chat-blocked-action")
        try await talk.until { talk.asked("form").count == 1 }
    }
}
