import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What is open in a project are the tabs of one strip, on a branch or not; what comes in front once
/// one has closed; and a chat nothing was said in, which another conversation can take the place of
/// (0.55).
@MainActor @Suite(.serialized) struct OneStripTests {
    private static let orbit = "/Users/ada/Developer/orbit", ledger = "/Users/ada/Developer/ledger"

    /// orbit has two Terminals of its own, two begun as work in its folder, and a branch in a folder of
    /// its own; ledger stands beside it.
    private func stand() async throws -> StartWays.Walk {
        let walk = try await StartWays.Walk(
            { walk in
                walk.near.rows = [
                    StartWays.row("orbit", root: Self.orbit, terminals: [1, 4]),
                    StartWays.row("colours", root: Self.orbit, terminals: [3]),
                    StartWays.row("log", root: Self.orbit, terminals: [2]),
                    StartWays.row("fix", root: Self.orbit, branch: "fix", terminals: [5])
                        .replacing(#""folder":"\#(Self.orbit)""#, with: #""folder":"/Users/ada/trees/orbit-fix""#),
                    StartWays.row("ledger", root: Self.ledger, terminals: [6]),
                ]
            }, alone: true)
        walk.fleet.leaveNewWork()
        walk.fleet.compactColumn = .detail
        try await has([1, 3, 4, 2, 5, 6], walk)
        return walk
    }

    /// These are open there now, in this order.
    private func has(_ open: [TerminalID], _ walk: StartWays.Walk) async throws {
        var layout = walk.mac.layout
        layout.rows = open.map { .terminal($0) }
        layout.projectsRevision += 1
        walk.mac.accept(layout)
        for _ in 0..<250 where Set(walk.mac.projects.rows.flatMap(\.terminals)) != Set(open) {
            try await Task.sleep(for: .milliseconds(20))
        }
        #expect(Set(walk.mac.projects.rows.flatMap(\.terminals)) == Set(open))
    }

    @Test func whatIsOpenInAProjectIsOneStripOnABranchOrNot() async throws {
        let walk = try await stand()
        defer { walk.close() }
        for id in [1, 2, 3, 4, 5] as [TerminalID] {
            walk.mac.select(id)
            #expect(walk.mac.tabOrder == [1, 3, 4, 2, 5])
        }
        // Another project has its own.
        walk.mac.select(6)
        #expect(walk.mac.tabOrder == [6])
        // What stands beside each other in one folder, whatever each was begun as.
        let projects = walk.mac.projects
        #expect(projects.folder(with: 3, in: [1, 3, 4, 2, 5, 6]) == [1, 3, 4, 2])
        #expect(projects.folder(with: 5, in: [1, 3, 4, 2, 5, 6]) == [5])
    }

    @Test func theNearestTabComesInFrontAndThenWhatIsLeftOfItsProject() async throws {
        let walk = try await stand()
        defer { walk.close() }
        let mac = walk.mac
        mac.select(4)
        try await has([1, 3, 2, 5, 6], walk)
        #expect(mac.selected == 2)
        try await has([1, 3, 5, 6], walk)
        #expect(mac.selected == 3)
        try await has([1, 5, 6], walk)
        #expect(mac.selected == 1)
        try await has([5, 6], walk)
        #expect(mac.selected == 5 && !walk.fleet.newWork)
        // Another tab that closes brings nothing in front.
        try await has([5], walk)
        #expect(mac.selected == 5 && !walk.fleet.newWork)
    }

    @Test func aProjectsLastSessionLeadsToThePageOfThatProject() async throws {
        let walk = try await stand()
        defer { walk.close() }
        let (fleet, mac) = (walk.fleet, walk.mac)
        mac.select(5)
        try await has([5, 6], walk)
        try await has([6], walk)
        #expect(fleet.newWork && fleet.startDraft.source?.root == Self.orbit)
        #expect(fleet.startDraft.back == .list)
        // Not that of one that is being taken out of Moonship.
        fleet.leaveNewWork()
        fleet.compactColumn = .detail
        mac.select(6)
        mac.projects.leaving = [Self.ledger]
        try await has([], walk)
        #expect(!fleet.newWork)
    }

    @Test func overTheListNoPageComesByItself() async throws {
        let walk = try await stand()
        defer { walk.close() }
        walk.mac.select(6)
        walk.fleet.compactColumn = .sidebar
        try await has([1, 2], walk)
        #expect(!walk.fleet.newWork && walk.fleet.compactColumn == .sidebar)
    }

    // MARK: Old conversations under a chat nothing was said in

    private func talk(
        _ id: String, _ agent: String = "claude", in folder: String, chat: Bool = true, running: Bool = false,
        terminal: TerminalID? = nil
    ) -> Conversation {
        Conversation(
            agent: agent, id: id, title: id, folder: folder, used: 1, chat: chat, running: running, terminal: terminal)
    }

    @Test func theOnesOfItsAgentInItsFolderCanTakeItsPlace() {
        let all = [
            talk("a", in: "/w/orbit"), talk("b", "codex", in: "/w/orbit"), talk("c", in: "/w/orbit/src"),
            talk("d", in: "/w/orbit-old"), talk("e", in: "/w/orbit", terminal: 4), talk("f", in: "/w/orbit", running: true),
            talk("g", in: "/w/orbit", chat: false), talk("h", "antigravity", in: "/w/orbit"),
        ]
        func of(_ agent: String, whole: Bool = true, most: Int = 6) -> [String] {
            ResumeRows.instead(all, of: agent, in: "/w/orbit", whole: whole, most: most).map(\.id)
        }
        #expect(of("claude") == ["a", "c"] && of("claude", whole: false) == ["a"] && of("claude", most: 1) == ["a"])
        #expect(of("codex") == ["b"] && of("agy") == ["h"] && of("antigravity") == ["h"] && of("pi").isEmpty)
        #expect(ResumeRows.instead(all, of: "claude", in: "", whole: true).isEmpty)
    }

    @Test func aPressGoesOnWithOneAndTheEmptyChatCloses() async throws {
        let chat = try await ScriptedChat()
        defer { chat.end() }
        // The app is in front: what opens may come there by itself.
        chat.fleet.started = true
        chat.fleet.locked = false
        chat.fleet.scene(.active)
        chat.computer.answers["list"] = { _ in
            StartWaysList.of([StartWays.row("shop", root: "/shop", terminals: [1, 5])])
        }
        chat.computer.answers["conversations"] = { _ in
            #"""
            {"version":1,"conversations":[
            {"agent":"claude","id":"a","title":"Fix the login","folder":"/shop","used":1797000000000,"chat":true,
            "terminal":1,"profile":"claude@work"},
            {"agent":"claude","id":"a","title":"Fix the login","folder":"/shop","used":1797000000000,"chat":true,
            "profile":"claude@home"},
            {"agent":"codex","id":"b","title":"Of another agent","folder":"/shop","used":1797000000000,"chat":true}]}
            """#
        }
        chat.computer.answers["resume"] = { _ in #"{"version":1,"terminal":7}"# }
        chat.host.projects.refresh(on: chat.host)
        try await chat.until { chat.host.resumes }
        try await chat.reach()
        try await chat.appear()
        try await chat.until { chat.shows("chat-beginning") && chat.shows("chat-resume") }
        #expect(chat.reads("Fix the login") && !chat.reads("Of another agent"))
        // With something written they make room for it.
        chat.feed.write("Something new")
        try await chat.until { !chat.shows("chat-resume") }
        chat.feed.write("")
        try await chat.until { chat.shows("chat-resume") }
        try await chat.press("chat-resume")
        try await chat.until { chat.computer.asked("resume").count == 1 }
        #expect(chat.computer.asked("resume").first == ["resume", "claude", "a", "chat", "through", "claude@home"])
        var layout = chat.host.layout
        layout.rows.append(.terminal(7))
        layout.chats[7] = "c7"
        chat.host.accept(layout)
        try await chat.until { chat.computer.closed == [[5]] }
        #expect(chat.host.selected == 7)
    }
}

/// A computer's list of its projects with these rows.
enum StartWaysList {
    static func of(_ rows: [String]) -> String {
        #"""
        {"version":1,"workspaces":[\#(rows.joined(separator: ","))],"agents":["claude"],"workspaceTasks":true,
        "taskAgents":["claude"],"chatAgents":["claude"],"sharedWorkspaces":true,"conversations":true}
        """#
    }
}
