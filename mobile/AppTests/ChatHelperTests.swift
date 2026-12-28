import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// What a sub-agent said and did, read as a conversation of its own, and the list of all of them.
@MainActor @Suite(.serialized) struct ChatHelperTests {
    private func json(_ object: Any) -> String {
        String(decoding: (try? JSONSerialization.data(withJSONObject: object, options: .withoutEscapingSlashes)) ?? Data(), as: UTF8.self)
    }
    private func words(_ key: String.LocalizationValue) -> String { String(localized: key) }

    private static var now: Double { Date.now.timeIntervalSince1970 * 1000 }
    private let turn: [String: Any] = ["id": "t", "kind": "turn", "began": 1]

    private func agent(_ id: String, _ what: String, _ more: [String: Any] = [:]) -> [String: Any] {
        [
            "id": id, "kind": "step", "verb": "agent", "title": "Asking a sub-agent", "what": what, "turn": "t", "state": "doing",
            "background": true, "stop": true, "began": Self.now - 65_000,
            "agent": ["type": "Explore", "model": "Haiku 5.5", "tokens": 41_200, "uses": 14, "task": what + ".", "opens": true],
        ].merging(more) { $1 }
    }

    private func said(_ id: String, _ text: String, _ at: Double, in step: String = "a") -> [String: Any] {
        ["id": id, "kind": "text", "text": text, "at": at, "in": step, "turn": "t"]
    }

    /// A conversation in a Terminal, whose agent began these.
    private func chat(_ steps: [[String: Any]], _ theme: Theme = .dark) async throws -> ScriptedChat {
        let talk = try await ScriptedChat(follows: true)
        talk.hello = ["follows": true]
        talk.theme = theme
        talk.working = true
        talk.begin(with: [turn] + steps)
        try await talk.reach()
        try await talk.appear()
        return talk
    }

    private func page(_ step: String, member: String? = nil, _ talk: ScriptedChat) -> ChatHelperPage {
        ChatHelperPage(host: talk.host, terminal: talk.terminal, chat: talk.feed, place: .init(step, member: member))
    }

    // MARK: The way to it

    @Test func aPressOnASubAgentLeadsToWhatItSaidAndDid() async throws {
        let talk = try await chat([agent("a", "Survey the parser"), agent("b", "Read the callers", ["agent": ["type": "Explore"]])])
        defer { talk.end() }
        try await talk.press("chat-step-a")
        #expect(talk.fleet.openPages.map(\.page) == [.helper(.init("a"))] && !talk.feed.opened.contains("a"))
        talk.fleet.closePages()
        // Of one whose program tells no more than its report, that unfolds as it did.
        try await talk.press("chat-step-b")
        #expect(talk.fleet.openPages.isEmpty && talk.feed.opened.contains("b"))
        // Its line says what kind it is.
        #expect(talk.reads("Explore"))
    }

    @Test func oneThatWorksInATerminalOfItsOwnLeadsThere() async throws {
        let talk = try await chat([agent("a", "Survey the parser", ["terminal": 7])])
        defer { talk.end() }
        func lead(_ step: [String: Any]) -> ChatLead? { ChatLead(ChatItem(json: step)!, on: talk.host) }
        // Its tab was closed: what it did is read as that of any other.
        #expect(talk.host.terminals[7] == nil && lead(agent("a", "Survey the parser", ["terminal": 7])) == .page(.helper(.init("a"))))
        talk.host.terminals[7] = Terminal(id: 7, host: talk.host)
        try await talk.press("chat-step-a")
        #expect(talk.host.selected == 7 && talk.fleet.openPages.isEmpty)
        #expect(lead(agent("w", "deep-research", ["workflow": ["name": "deep-research"]])) == .page(.agents))
        #expect(lead(["id": "r", "kind": "step", "verb": "run"]) == nil)
    }

    // MARK: What stands there

    @Test func itsPageIsAConversationThatNobodyWritesTo() async throws {
        let talk = try await chat([agent("a", "Survey the parser")])
        defer { talk.end() }
        talk.answers["page a"] = #""items":"# + json([
            ["id": "r1", "kind": "step", "verb": "read", "title": "Read", "what": "parser.rs", "at": 2.1, "in": "a", "turn": "t", "state": "done"],
            said("w1", "The parser has 41.", 2.2),
        ])
        talk.answers["item a"] = #""item":"# + json(agent("a", "Survey the parser", ["agent": ["task": "Survey the parser, and say which tests are slow."]]))
        try await talk.show(page("a", talk))
        try await talk.until { talk.reads("The parser has 41.") }
        #expect(talk.asked("page").last?["in"] as? String == "a" && talk.asked("item").last?["id"] as? String == "a")
        // What it was given, whole; no line of a turn, and nothing that a person says there.
        #expect(talk.reads(words("What it was asked")) && talk.reads("Survey the parser, and say which tests are slow."))
        #expect(!talk.shows("chat-working-for") && !talk.shows("chat-reply") && !talk.shows("chat-fork-here") && !talk.shows("chat-edit-from-here"))
        let facts = [words("Read only"), "Explore", "Haiku 5.5", words("\("41K") tokens"), words("\(14) tools used")]
        #expect(talk.label("chat-helper-facts") == facts.joined(separator: " · "))
        // What it says now stands there, and nowhere in the chat.
        talk.say(#"{"n":0,"set":["# + json(said("w2", "And 3 are slow.", 2.3)) + "]}")
        try await talk.until { talk.reads("And 3 are slow.") }
        #expect(talk.feed.items.map(\.id) == ["t", "a"])
        // It is stopped from there, and says how it ended.
        try await talk.press("chat-stop-step-a")
        #expect(talk.asked("act").last?["id"] as? String == "a" && talk.asked("act").last?["action"] as? String == "stop")
        talk.begin(with: [turn, agent("a", "Survey the parser", ["state": "stopped", "stop": false, "ms": 64_000])])
        try await talk.until { talk.reads(words("Stopped")) && !talk.shows("chat-stop-step-a") }
        #expect(talk.reads(ChatTime.duration(64_000)!) && talk.reads("And 3 are slow."))
    }

    @Test func whyNothingOfItIsThereIsSaidAndAskedAgain() async throws {
        let talk = try await chat([agent("a", "Survey the parser", ["state": "done"])])
        defer { talk.end() }
        let why = "What this sub-agent said and did is no longer on this computer."
        talk.refuses["page"] = why
        try await talk.show(page("a", talk))
        try await talk.until { talk.reads(ChatWords.sentences(why)) }
        talk.refuses["page"] = nil
        talk.answers["page a"] = #""items":"# + json([said("w1", "The parser has 41.", 2.2)])
        try await talk.press(label: words("Try Again"))
        try await talk.until { talk.reads("The parser has 41.") && !talk.reads(ChatWords.sentences(why)) }
        #expect(talk.asked("page").count == 2)
    }

    @Test func whoComesBackToItSeesWhatCameMeanwhile() async throws {
        let talk = try await chat([agent("a", "Survey the parser")])
        defer { talk.end() }
        talk.answers["page a"] = #""items":"# + json([said("w1", "The parser has 41.", 2.2)])
        try await talk.show(page("a", talk))
        try await talk.until { talk.reads("The parser has 41.") }
        let feed = talk.feed.inner(.init("a"))
        #expect(feed.lookers == 1)
        try await talk.leavePage()
        try await talk.until { feed.lookers == 0 }
        // Nothing of it is taken while nobody looks.
        talk.say(#"{"n":0,"set":["# + json(said("w2", "And 3 are slow.", 2.3)) + "]}")
        try await talk.until { talk.feed.items.count == 2 }
        #expect(feed.items.contains { $0.id == "w1" } && !feed.items.contains { $0.id == "w2" })
        talk.answers["page a"] = #""items":"# + json([said("w1", "The parser has 41.", 2.2), said("w2", "And 3 are slow.", 2.3)])
        try await talk.show(page("a", talk))
        #expect(talk.feed.inner(.init("a")) === feed)
        try await talk.until { talk.reads("And 3 are slow.") }
        // The connection was lost meanwhile: it is asked for once more.
        let asked = talk.asked("page").count
        talk.lose()
        try await talk.reach()
        try await talk.until { talk.asked("page").count == asked + 1 && feed.ready }
        #expect(talk.reads("And 3 are slow."))
    }

    @Test func oneThatItBeganItselfOpensOverIt() async throws {
        let talk = try await chat([agent("a", "Survey the parser")])
        defer { talk.end() }
        talk.answers["page a"] = #""items":"# + json([agent("b", "Read the callers", ["in": "a", "at": 2.1])])
        talk.answers["page b"] = #""items":"# + json([said("w1", "Four of them.", 2.2, in: "b")])
        try await talk.show(page("a", talk))
        try await talk.press("chat-step-b")
        #expect(talk.fleet.openPages.map(\.page) == [.helper(.init("b"))])
        try await talk.show(page("b", talk))
        try await talk.until { talk.reads("Four of them.") }
        // Each has the way to the other: both can be read.
        talk.answers["agents"] = #""agents":"# + json([agent("b", "Read the callers", ["in": "a", "at": 2.1]), agent("a", "Survey the parser", ["at": 2])])
        await talk.feed.bringAgents()
        #expect(ChatHelperPage.others(talk.feed.everyHelper, of: .init("b")).map(\.id) == ["a", "b"])
    }

    @Test func whatItAsksIsAnsweredInTheChat() async throws {
        let talk = try await chat([agent("a", "Survey the parser")])
        defer { talk.end() }
        _ = try await talk.ask(["id": "p", "of": "allow", "in": "a", "title": "Run a command?", "body": "cargo test", "choices": [["id": "yes", "name": "Allow"]]])
        try await talk.show(page("a", talk))
        try await talk.until { talk.reads(words("Asks you")) && talk.shows("chat-helper-asks") }
        #expect(!talk.shows("chat-stop-step-a"))
        talk.fleet.pages = [WorkRoute(.helper(.init("a")), talk.terminal, on: talk.host)]
        try await talk.press("chat-helper-asks")
        #expect(talk.fleet.openPages.isEmpty)
    }

    @Test func anotherConversationThereHasNoneOfThese() async throws {
        let talk = try await chat([agent("a", "Survey the parser")])
        defer { talk.end() }
        talk.answers["page a"] = #""items":"# + json([said("w1", "The parser has 41.", 2.2)])
        try await talk.show(page("a", talk))
        try await talk.until { talk.reads("The parser has 41.") }
        let before = talk.feed.inner(.init("a"))
        talk.refuses["page"] = "There is no such item."
        talk.begin(with: [["id": "u", "kind": "user", "text": "Another"]])
        talk.helloAgain()
        try await talk.until { talk.feed.items.map(\.id) == ["u"] && !talk.reads("The parser has 41.") }
        try await talk.until { talk.reads(ChatWords.sentences("There is no such item.")) }
        try await talk.leavePage()
        try await talk.until { before.lookers == 0 }
        #expect(talk.feed.everyHelper.isEmpty)
    }

    // MARK: All of them

    private func workflow(_ more: [String: Any] = [:]) -> [String: Any] {
        func member(_ id: String, _ label: String, _ phase: Int, _ state: String) -> [String: Any] {
            ["id": id, "label": label, "phase": phase, "state": state, "opens": state != "waits", "model": "Haiku 5.5"]
        }
        let flow: [String: Any] = [
            "name": "deep-research", "phases": [["title": "Search"], ["title": "Verify"], ["title": "Write"]],
            "members": [
                member("m1", "search:a", 0, "done"), member("m2", "search:b", 0, "done"), member("m3", "verify:a", 1, "doing"),
                member("m4", "verify:b", 1, "waits"), member("m5", "report", 2, "waits"),
            ],
            "done": 2, "of": 5,
        ]
        return agent("w", "deep-research", ["workflow": flow, "agent": ["type": "workflow"]]).merging(more) { $1 }
    }

    @Test func allOfThemAreListedWithWhoBeganWhom() async throws {
        let talk = try await chat([agent("a", "Survey the parser")])
        defer { talk.end() }
        talk.answers["look"] = #""agents":[]"#
        talk.answers["agents"] = #""agents":"# + json([
            agent("b", "Read the callers", ["in": "a", "at": 2.1]), agent("a", "Survey the parser", ["at": 2]),
            agent("o", "Look at the tests", ["at": 1, "state": "done", "came": "All of them pass.", "ms": 4_000]),
        ])
        try await talk.show(ChatAgentsPage(host: talk.host, terminal: talk.terminal, feed: talk.feed))
        try await talk.until { talk.shows("chat-running-b") && talk.shows("chat-running-o") }
        #expect(talk.reads(words("Working now")) && talk.reads(words("Earlier")) && talk.reads("All of them pass."))
        let (own, inner) = (try #require(talk.frame(saying: "Survey the parser")), try #require(talk.frame(saying: "Read the callers")))
        #expect(inner.minX >= own.minX + 20 && inner.minY > own.minY)
        // A press opens what that one did, over the list.
        try await talk.press("chat-running-open-b")
        #expect(talk.fleet.openPages.map(\.page) == [.helper(.init("b"))])
        // What becomes of one is said there as it is told.
        talk.say(#"{"n":0,"set":["# + json(agent("b", "Read the callers", ["in": "a", "at": 2.1, "state": "failed", "came": "It was cut off."])) + "]}")
        try await talk.until { talk.reads("It was cut off.") }
    }

    @Test func aWorkflowStandsInItsPhasesAndIsStoppedAfterAQuestion() async throws {
        let talk = try await chat([workflow()])
        defer { talk.end() }
        talk.answers["look"] = #""agents":[]"#
        talk.refuses["agents"] = "This Moonship does not know that."
        try await talk.show(ChatAgentsPage(host: talk.host, terminal: talk.terminal, feed: talk.feed))
        try await talk.until { talk.shows("chat-phase-w/0") && talk.shows("chat-phase-w/2") }
        #expect(talk.reads("2/2") && talk.reads("0/2") && talk.reads("0/1"))
        #expect(talk.reads(words("\(2) of \(5) sub-agents done")) && !talk.reads(words("Sub-agent")))
        // Where work goes on is open by itself.
        #expect(talk.shows("chat-running-w/m/m3") && talk.shows("chat-running-w/m/m4") && !talk.shows("chat-running-w/m/m1") && !talk.shows("chat-running-w/m/m5"))
        try await talk.press("chat-phase-w/0")
        try await talk.until { talk.shows("chat-running-w/m/m1") }
        try await talk.press("chat-phase-w/1")
        try await talk.until { !talk.shows("chat-running-w/m/m3") }
        // It takes others with it.
        try await talk.press("chat-stop-step-w")
        try await talk.until { UIApplication.shared.isAsking }
        #expect(talk.asked("act").isEmpty)
    }

    @Test func oneOfAWorkflowsIsReadByItsName() async throws {
        let talk = try await chat([workflow()])
        defer { talk.end() }
        talk.answers["page w"] = #""items":"# + json([said("w1", "Three sources agree.", 2.2, in: "w").merging(["member": "m3"]) { $1 }])
        try await talk.show(page("w", member: "m3", talk))
        try await talk.until { talk.reads("Three sources agree.") }
        #expect(talk.asked("page").last?["member"] as? String == "m3" && talk.reads("verify:a"))
        #expect(!talk.shows("chat-stop-step-w") && ChatHelperPage.others(talk.feed.everyHelper, of: .init("w", member: "m3")).map(\.id) == ["w/m/m1", "w/m/m2", "w/m/m3"])
    }

    @Test func aStepNobodyCouldCheckSaysThat() {
        func end(_ more: [String: Any]) -> String { ChatStep.end(ChatItem(json: ["id": "s", "kind": "step", "verb": "run", "state": "refused"].merging(more) { $1 })!) }
        #expect(end([:]) == words("not allowed") && end(["by": "settings"]) == words("could not be checked"))
    }
}
