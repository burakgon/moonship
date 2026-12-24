import MoonshipBridge
import XCTest

@testable import Moonship

/// No press in the list starts anything by itself: it goes to a tab that is
/// there, or opens the page where new work is written, at the project or the
/// folder that was pressed.
@MainActor final class ListPressTests: XCTestCase {
    /// Four projects: one with a shell and an agent that waits, one with
    /// nothing open, one whose own folder is not in the list, and one folded
    /// with an agent that works. Two works on a branch have no tab any more.
    private static func list() -> String {
        func row(_ id: String, _ project: String, _ name: String? = nil, _ terminals: [Int] = []) -> String {
            #"""
            {"id":"\#(id)","project":"\#(project)","root":"/w/\#(project)","name":"\#(name ?? project)",
            "folder":"\#(name == nil ? "/w/" + project : "/w/trees/" + id)","branch":"\#(name == nil ? "main" : id)",
            "terminals":\#(terminals),"git":true,"deletable":\#(name != nil)}
            """#
        }
        let rows = [
            row("shop", "shop", nil, [1, 2]), row("ring", "shop", "Draw the ring"), row("notes", "notes"),
            row("other", "atlas", "Other work"), row("orbit", "orbit", nil, [3]),
        ]
        return #"{"version":1,"workspaces":[\#(rows.joined(separator: ","))],"agents":["claude"],"sharedWorkspaces":true}"#
    }

    /// What the computer is asked that opens a Terminal there.
    private static let starts: Set<String> = ["open", "create", "share", "resume"]

    private func stage() async throws -> Stage {
        let stage = try await Stage(["list": { _ in Self.list() }])
        let host = stage.host
        for (id, status) in [(TerminalID(2), "blocked"), (3, "working")] {
            var facts = Facts(id: id)
            (facts.program, facts.app, facts.status, facts.title) = ("claude", "claude-code", status, "Agent \(id)")
            host.facts[id] = facts
            host.terminals[id] = Terminal(id: id, host: host)
        }
        host.layout.rows = [1, 2, 3].map { .terminal($0) }
        host.projects.arrange(on: host)
        stage.fleet.compactColumn = .sidebar
        return stage
    }

    /// Presses a row and says what the page it opens is of.
    private func opens(_ row: String, on stage: Stage, line: UInt = #line) async throws -> String? {
        stage.fleet.compactColumn = .sidebar
        try await stage.press(row, line: line)
        try await stage.until("“\(row)” opens nothing", line: line) { stage.fleet.newWorkInSight }
        // The keyboard waits until the field is pressed: what is open is read first.
        XCTAssertFalse(stage.fleet.startDraft.typing, line: line)
        let id = stage.fleet.startDraft.source?.id.word
        stage.fleet.backFromNewWork()
        stage.fleet.leaveNewWork()
        return id
    }

    func testNoPressInTheListStartsATerminal() async throws {
        let folded = UserDefaults.standard.string(forKey: "folded-projects")
        defer { UserDefaults.standard.set(folded, forKey: "folded-projects") }
        UserDefaults.standard.removeObject(forKey: "folded-projects")
        let stage = try await stage()
        defer { stage.close() }
        let fleet = stage.fleet

        // A project's name is its page, with a tab open, with none, and where
        // only a work of it is in the list.
        for (row, project) in [("shop", "shop"), ("notes", "notes"), ("atlas", "other"), ("orbit", "orbit")] {
            let opened = try await opens("workspace-row-" + row, on: stage)
            XCTAssertEqual(opened, project, row)
        }
        // A work without a tab is the page at its folder.
        let opened = try await opens("workspace-row-Draw the ring", on: stage)
        XCTAssertEqual(opened, "ring")
        XCTAssertEqual(stage.host.selected, 1, "A press on a name changed the tab in front")

        // Folded, the name does the same, and the sign goes to the one that waits.
        UserDefaults.standard.set(
            ["/w/shop", "/w/orbit"].map { stage.host.id.uuidString + "\t" + $0 }.joined(separator: "\n"),
            forKey: "folded-projects")
        let name = try await opens("workspace-row-shop", on: stage)
        XCTAssertEqual(name, "shop")
        fleet.compactColumn = .sidebar
        try await stage.press("sign-shop")
        try await stage.until("The sign does not go to the agent that waits") { stage.host.selected == 2 }
        XCTAssertFalse(fleet.newWork)
        // One that works asks for nobody: its sign is no button.
        fleet.compactColumn = .sidebar
        try await stage.until("The list is not there") { stage.takes("workspace-row-orbit") }
        XCTAssertFalse(stage.takes("sign-orbit"))

        XCTAssertEqual(stage.computer.asked.compactMap(\.first).filter(Self.starts.contains), [])
    }

    func testAProjectOfAComputerThatIsAwayOpensItsPageAndTheComputerIsReached() async throws {
        let stage = try await stage()
        defer { stage.close() }
        stage.host.disconnect()
        let opened = try await opens("workspace-row-notes", on: stage)
        XCTAssertEqual(opened, "notes")
        XCTAssertNotEqual(stage.host.state, .idle)
    }

    /// The row of an agent leads to that agent, not to the tab that was in
    /// front there last; one of work that has no tab, to the page at its folder.
    func testARowOfAComputerThatIsAwayLeadsWhereItAlwaysDoesAndTheComputerIsReached() async throws {
        let stage = try await stage()
        defer { stage.close() }
        XCTAssertEqual(stage.host.selected, 1)
        // As the app's own window has it with a computer that is added.
        stage.host.onSelect = { [weak fleet = stage.fleet, weak host = stage.host] in
            if let host { fleet?.show(host) }
        }
        stage.host.disconnect()
        try await stage.press("agent-row-2")
        XCTAssertEqual(stage.host.selected, 2)
        XCTAssertEqual(stage.fleet.compactColumn, .detail)
        XCTAssertNotEqual(stage.host.state, .idle)

        stage.host.disconnect()
        stage.fleet.panel = nil
        let opened = try await opens("workspace-row-Draw the ring", on: stage)
        XCTAssertEqual(opened, "ring")
        XCTAssertNotEqual(stage.host.state, .idle)
    }

    /// So does a row of Notifications, to its tab, and where that was closed
    /// since to the one its work was left at; that of a pull request to its page.
    func testARowOfNotificationsLeadsThereTooAndItsComputerIsReached() async throws {
        let stage = try await stage()
        defer { stage.close() }
        let news = #"""
            {"version":1,"unread":0,"revision":1,"notifications":[
            {"number":3,"kind":"checks","title":"Checks failed","at":3,"read":true,"workspace":"orbit",
            "link":"https://github.com/a/b/pull/7"},
            {"number":2,"kind":"done","title":"Codex finished","at":2,"read":true,"terminal":9,"workspace":"shop"},
            {"number":1,"kind":"done","title":"Claude Code finished","at":1,"read":true,"terminal":3,"workspace":"orbit"}]}
            """#
        let inbox = stage.host.inbox
        inbox.take(try JSONDecoder().decode(ListNotices.self, from: Data(news.utf8)), asked: inbox.ask())
        stage.show(InboxPage())

        for (row, tab) in [("tab-3", TerminalID(3)), ("tab-9", 1), ("pull-https://github.com/a/b/pull/7", 3)] {
            stage.host.disconnect()
            stage.fleet.panel = nil
            try await stage.press("inbox-row-" + row)
            XCTAssertEqual(stage.host.selected, tab, row)
            XCTAssertNotEqual(stage.host.state, .idle, row)
        }
        XCTAssertEqual(stage.fleet.openPages.map(\.page), [.pull])
    }
}
