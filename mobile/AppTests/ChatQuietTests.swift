import Foundation
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// The lines over a chat's field that ask nothing, and what several agents did that were given one task.
@MainActor @Suite(.serialized) struct ChatQuietTests {
    @Test func whatExtensionsSayIsOneLineThatOpens() async throws {
        let talk = try await ScriptedChat(agent: ("pi", "Pi"))
        defer { talk.end() }
        try await talk.appear()
        talk.plan(["status": [["id": "a", "text": "indexing"], ["id": "b", "text": "3 tests\nleft"], ["id": "c", "text": " "]]])
        try await talk.until { talk.shows("chat-status") }
        #expect(talk.feed.state?.status.map(\.text) == ["indexing", "3 tests left"])
        #expect(talk.label("chat-status") == "Pi · indexing · 3 tests left")
        try await talk.press("chat-status")
        #expect(talk.label("chat-status")?.contains(" · ") == false)
        // What waits for the person has the place.
        talk.plan(["status": [["id": "a", "text": "indexing"]], "waits": [["id": "w", "says": "Sign in", "since": 1]]])
        try await talk.until { !talk.shows("chat-status") }
    }

    @Test func whatWeighsOnItsComputerIsSaidAndCanSleep() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let words = "This agent uses 6.1 GB of memory, and little is left."
        talk.plan(["memory": ["bytes": 6_549_000_000, "text": words]])
        try await talk.until { talk.shows("chat-memory") }
        #expect(talk.reads(ChatWords.sentences(words)))
        // Nothing is offered that its computer cannot do.
        #expect(!talk.shows("chat-memory-sleep"))
        talk.plan([:])
        try await talk.until { !talk.shows("chat-memory") }
    }

    // MARK: Several on one task

    @Test func theyAreCalledByWhatPartsThem() {
        let named = AbreastShown.apart(["Login fix · Claude Code", "Login fix · Codex"])
        #expect(named.title == "Login fix" && named.whos == ["Claude Code", "Codex"])
        let other = AbreastShown.apart(["Login fix · Codex", "My own"])
        #expect(other.title == String(localized: "Several Agents on One Task") && other.whos == ["Login fix · Codex", "My own"])
    }

    @Test func theQuestionNamesWhatEachHolds() {
        var works = AbreastShown(id: "2", name: "Two", changed: .init(files: 2, added: 3, removed: 1))
        works.state = .working
        let told = AbreastPage.question([AbreastShown(id: "1", name: "One"), works, AbreastShown(id: "3", name: "Three")], but: "1")
        #expect(told.count == 3 && told[0].contains("Two: ") && told[0].contains("+3 −1"))
        #expect(told[0].hasSuffix(String(localized: "It is still working and goes on.")))
        #expect(told[1] == "Three: " + String(localized: "What it changed can’t be told here") + ".")
        #expect(AbreastShown.words(.init(files: 0, added: 0, removed: 0)) == String(localized: "Nothing changed"))
    }

    func three(_ talk: ScriptedChat) async throws {
        let ids = ["A", "B", "C"].map { "\(ScriptedComputer.id.dropLast())\($0)" }
        let rows = zip(ids, [("Claude Code", 5), ("Codex", 6), ("Pi", 7)]).map { id, one in
            #"{"id":"\#(id)","root":"/shop","project":"shop","name":"Login fix · \#(one.0)","folder":"/shop/\#(one.1)","branch":"b\#(one.1)","terminals":[\#(one.1)],"git":true,"abreast":"k1"}"#
        }
        talk.computer.answers["list"] = { _ in
            #"{"version":1,"workspaces":[\#(rows.joined(separator: ","))],"agents":["claude","codex"],"chatAgents":["claude"],"profiles":[]}"#
        }
        talk.computer.answers["abreast"] = { words in
            if words.count > 2 { return #"{"version":1,"others":["\#(ids[1])","\#(ids[2])","new"]}"# }
            return
                #"{"version":1,"workspaces":[{"id":"\#(ids[0])","name":"Login fix · Claude Code","files":2,"added":3,"removed":1},{"id":"\#(ids[1])","name":"Login fix · Codex","files":0,"added":0,"removed":0},{"id":"\#(ids[2])","name":"Login fix · Pi"}]}"#
        }
        for word in ["archive", "restore"] { talk.computer.answers[word] = { _ in "{}" } }
        talk.host.projects.refresh(on: talk.host)
        try await talk.until { talk.host.projects.abreast(with: 5).count == 3 }
    }

    @Test func thoseThatBeganTogetherStandBesideEachOther() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        #expect(!talk.shows("chat-abreast"))
        try await three(talk)
        try await talk.until { talk.shows("chat-abreast") }
        // Their Terminals are not open here: none is known to be at it still.
        #expect(talk.label("chat-abreast") == String(localized: "\(2) others worked on this"))
        #expect(ChatAbreastLine.says(2, true) == String(localized: "\(2) others work on this"))
        try await talk.press("abreast-compare")
        #expect(talk.fleet.openPages.map(\.page) == [.abreast])
        talk.answers["brief"] = #""last":{"answer":"**Done** with it.","ran":"2 of 14 tests failed","well":false}"#
        try await talk.show(AbreastPage(host: talk.host, terminal: talk.terminal))
        try await talk.until { talk.reads("2 of 14 tests failed") && talk.reads("+3 −1") }
        #expect(talk.reads("Done with it.") && talk.reads(String(localized: "Its conversation is not open.")))
        #expect(talk.reads(String(localized: "Nothing changed")))
        #expect(talk.reads(String(localized: "What it changed can’t be told here")))
    }

    @Test func oneIsKeptAndOnlyThoseThatWereNamedGo() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        try await three(talk)
        let ids = talk.host.projects.abreast(with: 5).map(\.id.word)
        let refused = await AbreastChoice.choose(
            talk.host, talk.terminal, ids[0], "Login fix · Claude Code", named: [ids[1]], in: talk.fleet)
        #expect(refused == nil)
        #expect(talk.computer.asked.contains(["abreast", ids[0], "keep"]))
        // Not one that came to them since, nor one that the question did not name.
        #expect(talk.computer.asked.filter { $0.first == "archive" } == [["archive", ids[1]]])
        #expect(
            talk.fleet.said(in: talk.terminal)?.text
                == String(localized: "Kept “\("Login fix · Claude Code")”. The other is archived, nothing was deleted."))
        #expect(talk.fleet.said(in: talk.terminal)?.undo != nil)
    }

    // MARK: Sub-agents

    @Test func oneStopIsForAllThatBeganTogether() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.working = true
        let agents = ["a", "b", "c"].map { id -> [String: Any] in
            [
                "id": id, "kind": "step", "verb": "agent", "title": "Asking a sub-agent", "what": "Read \(id)", "turn": "t",
                "state": id == "c" ? "done" : "doing", "background": true, "stop": id != "c", "began": 1,
            ]
        }
        talk.begin(with: [["id": "t", "kind": "turn", "began": 1]] + agents)
        try await talk.appear()
        try await talk.until { talk.shows("chat-stop-group-a") }
        #expect(talk.label("chat-stop-group-a") == String(localized: "Stop All"))
        try await talk.press("chat-stop-group-a")
        try await talk.until { talk.asked("act").count == 2 }
        #expect(Set(talk.asked("act").compactMap { $0["id"] as? String }) == ["a", "b"])
    }

    // MARK: Read out

    /// What VoiceOver comes to in the conversation, in its order.
    private func heard(_ talk: ScriptedChat) -> [NSObject] {
        ScriptedChat.heard
        var all = [NSObject]()
        func walk(_ one: NSObject) {
            if let view = one as? UIView, view.isHidden || view.alpha == 0 || view.accessibilityElementsHidden { return }
            if one.isAccessibilityElement { return all.append(one) }
            // What a view names as in it stands for its views: it does not come to those then.
            let named = ScriptedChat.inside(one).filter { !($0 is UIView) }
            for inner in named.isEmpty ? ScriptedChat.inside(one) : named { walk(inner) }
        }
        let list = ScriptedChat.element(in: talk.window) { ScriptedChat.name(of: $0) == "chat-feed" }
        if let list { walk(list) }
        var seen = Set<ObjectIdentifier>()
        return all.filter { seen.insert(ObjectIdentifier($0)).inserted }
            .sorted { ($0.accessibilityFrame.minY, $0.accessibilityFrame.minX) < ($1.accessibilityFrame.minY, $1.accessibilityFrame.minX) }
    }

    @Test func everyRowIsReadOutOnceAndInItsOrder() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.working = true
        talk.begin(with: [
            ["id": "u", "kind": "user", "text": "Mend the store."],
            ["id": "t", "kind": "turn", "began": 1],
            ["id": "s1", "kind": "step", "verb": "read", "title": "Read", "what": "store.rs", "turn": "t", "state": "done"],
            ["id": "x1", "kind": "text", "turn": "t", "text": "The store loses a line.\n\n> [!NOTE]\n> It is kept twice."],
            ["id": "s2", "kind": "step", "verb": "run", "title": "Run", "what": "cargo test", "turn": "t", "state": "doing"],
            ["id": "x2", "kind": "text", "turn": "t", "text": "I look at the last one", "open": true],
        ])
        try await talk.appear()
        try await talk.until { talk.reads("I look at the last one") }
        let all = heard(talk), words = all.map { $0.accessibilityLabel ?? "" }
        var last = -1
        for said in ["Mend the store.", "store.rs", "The store loses a line.", String(localized: "Note"), "It is kept twice.", "cargo test", "I look at the last one"] {
            let places = words.indices.filter { words[$0].contains(said) }
            #expect(places.count == 1, "\(said): \(words)")
            #expect((places.first ?? -1) > last, "\(said): \(words)")
            last = places.first ?? last
        }
        #expect(!words.contains(""), "\(all.filter { $0.accessibilityLabel?.isEmpty != false }.map { "\(type(of: $0)) \($0.accessibilityFrame) \($0.accessibilityValue ?? "") \($0.accessibilityTraits.rawValue)" })")
        // What is being written is no text that is said anew with each letter.
        let written = all.first { $0.accessibilityLabel?.contains("I look at the last one") == true }
        #expect(written?.accessibilityTraits.contains(.updatesFrequently) == false)
    }
}
