import Foundation
import MoonshipBridge
import SwiftUI
import Testing

@testable import Moonship

/// One thing has one name wherever a person reads it: the window's.
@MainActor @Suite struct OneNameTests {
    @Test func aModeHasOneNameInItsMenuItsSheetAndATask() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        func mode(_ value: String) -> [[String: Any]] {
            [
                [
                    "id": "mode", "value": value, "before": "ask",
                    "choices": [
                        ["id": "ask", "name": "Default", "access": "ask"],
                        ["id": "all", "name": "Bypass", "access": "full"],
                        ["id": "plan", "name": "Plan", "plan": true],
                    ],
                ]
            ]
        }
        talk.options = mode("ask")
        try await talk.reach()
        let asks = try #require(ChatAccess(talk.feed.state))
        #expect(asks.name == String(localized: "Ask Before Edits") && asks.name == TaskWords.mode("ask").title)
        #expect(asks.current.map(ChatAccess.word) == String(localized: "Asks"))
        #expect(ChatAccess.word("full") == String(localized: "Full"))
        #expect(asks.choices.map(\.name) == [asks.name, String(localized: "Full Access")])
        talk.options = mode("plan")
        talk.plan([:])
        try await talk.until { ChatAccess(talk.feed.state)?.plan?.on == true }
        #expect(ChatAccess(talk.feed.state)?.name == String(localized: "Plan First"))
        // What the chats of its account begin with is said by a computer that knows it, and is the one it
        // goes back to that can be made it.
        #expect(ChatAccess(talk.feed.state)?.beginning == nil)
        talk.options = mode("plan").map { $0.merging(["begins": ["access": "full", "of": "Work"]]) { $1 } }
        talk.plan([:])
        try await talk.until { ChatAccess(talk.feed.state)?.beginning != nil }
        let begins = try #require(ChatAccess(talk.feed.state)?.beginning)
        #expect(begins == ("ask", "Work", false))
        talk.options = mode("all").map { $0.merging(["begins": ["access": "full", "of": "Work"]]) { $1 } }
        talk.plan([:])
        try await talk.until { ChatAccess(talk.feed.state)?.beginning?.holds == true }
    }

    /// A pull request's words name the agent they go to, where it is one.
    @Test func wordsAreHandedToAnAgentByItsName() throws {
        let host = Computer(Profile(name: "Office", endpoint: .init(host: "host.invalid", user: "test")))
        let list = """
            {"version":1,"workspaces":[{"id":"o","root":"/orbit","project":"orbit","name":"orbit","folder":"/orbit","branch":"main",\
            "terminals":[1,2,3],"git":true}],"agents":[]}
            """
        host.layout.rows = [.terminal(1), .terminal(2), .terminal(3)]
        host.projects.take(try ProjectCatalog(reading: Data(list.utf8)), on: host)
        func tab(_ id: TerminalID, _ app: String, _ status: String) {
            let terminal = Terminal(id: id, host: host)
            var facts = Facts(id: id)
            (facts.app, facts.program, facts.status) = (app, app, status)
            (host.terminals[id], host.facts[id]) = (terminal, facts)
        }
        tab(1, "zsh", "")
        #expect(host.handsTo(beside: 1) == String(localized: "Hand to an Agent"))
        tab(2, "claude-code", "idle")
        #expect(host.handsTo(beside: 1) == String(localized: "Hand to Claude Code"))
        tab(2, "codex", "idle")
        #expect(host.handsTo(beside: 1) == String(localized: "Hand to Codex"))
        tab(3, "pi", "working")
        #expect(host.handsTo(beside: 1) == String(localized: "Hand to an Agent"))
    }

    @Test func whatRingsAndWhatATaskDoesAreSaidAsInTheWindow() {
        #expect(HomeTab.inbox.title == "Notifications" && HomeTab.tasks.title == "Tasks")
        #expect(TaskWords.place(inFolder: false) == String(localized: "A New Workspace Each Run"))
        #expect(TaskWords.place(inFolder: true) == String(localized: "In the Folder Itself, Each Run"))
        #expect(
            ChatShows.allCases.map { String(localized: $0.title) }
                == ["All Steps", "Hide What Worked", "Messages Only", "Last Answers Only"].map {
                    Bundle.main.localizedString(forKey: $0, value: nil, table: nil)
                })
    }
}
