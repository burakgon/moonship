import MoonshipBridge
import XCTest

@testable import Moonship

/// No press in the list starts anything by itself: it goes to a tab that is
/// there, or opens the page where new work is written, at the project or the
/// folder that was pressed.
@MainActor final class ListPressTests: XCTestCase {
    /// Four projects: one with a shell and an agent that waits, one with
    /// nothing open, one whose own folder is not in the list, and one with an
    /// agent that works. Two works on a branch have no tab any more.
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
        return
            #"{"version":1,"workspaces":[\#(rows.joined(separator: ","))],"agents":["claude"],"sharedWorkspaces":true}"#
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
        // They wrote to both an hour ago.
        let time = UInt64(Date.now.timeIntervalSince1970) - 3600
        var list = ListState()
        list.wrote = WroteTimes(
            rows: [.terminal(2): Wrote(wrote: time, looked: time), .terminal(3): Wrote(wrote: time - 60, looked: time)])
        host.layout.list = list
        host.projects.arrange(on: host)
        // As the app's own window has it with a computer that is added.
        host.onSelect = { [weak fleet = stage.fleet, weak host] in
            guard let fleet, let host else { return }
            fleet.show(host)
            fleet.opensDrawer(of: host)
        }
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

    /// Presses a row and waits for the tab it leads to.
    private func leads(_ row: String, to tab: TerminalID, on stage: Stage, line: UInt = #line) async throws {
        stage.fleet.compactColumn = .sidebar
        try await stage.press(row, line: line)
        try await stage.until("“\(row)” does not lead to \(tab)", line: line) {
            stage.host.selected == tab && stage.fleet.compactColumn == .detail
        }
        XCTAssertFalse(stage.fleet.newWork, line: line)
    }

    func testNoPressInTheListStartsATerminal() async throws {
        let stage = try await stage()
        defer { stage.close() }
        let host = stage.host

        // A project's name leads to the conversation the person last wrote in,
        // whatever was in front there, and where it has none to the page for
        // new work: also where only a work of it is in the list.
        XCTAssertEqual(host.selected, 1)
        try await leads("workspace-row-shop", to: 2, on: stage)
        try await leads("workspace-row-orbit", to: 3, on: stage)
        for (row, project) in [("notes", "notes"), ("atlas", "other")] {
            let opened = try await opens("workspace-row-" + row, on: stage)
            XCTAssertEqual(opened, project, row)
        }
        // A work without a tab is the page at its folder. The drawer of the one
        // nobody wrote in stands open since its name was pressed.
        try await stage.until("The name does not open the drawer") { stage.has("workspace-row-Other work") }
        for (row, work) in [("Draw the ring", "ring"), ("Other work", "other")] {
            let opened = try await opens("workspace-row-" + row, on: stage)
            XCTAssertEqual(opened, work)
        }
        XCTAssertEqual(host.selected, 3, "A press on a work without a tab changed the one in front")
        XCTAssertEqual(stage.computer.asked.compactMap(\.first).filter(Self.starts.contains), [])
    }

    /// The arrow only opens and shuts, and what is in front stays. The name
    /// opens the drawer too, and never shuts it; the sign of one that is shut
    /// leads to the one that waits.
    func testTheArrowOnlyOpensAndShutsAndTheNameNeverShuts() async throws {
        let stage = try await stage()
        defer { stage.close() }
        let (fleet, host) = (stage.fleet, stage.host)
        host.selected = 3
        try await stage.act("workspace-row-shop", String(localized: "Fold"))
        try await stage.until("The drawer does not shut") { !stage.has("agent-row-2") }
        XCTAssertEqual(host.selected, 3)
        XCTAssertEqual(fleet.compactColumn, .sidebar)
        // It asks for the person, and says so shut.
        try await leads("sign-shop", to: 2, on: stage)

        host.selected = 3
        fleet.list.shut(ListDrawer.key(host.id, "/w/shop"))
        fleet.compactColumn = .sidebar
        try await stage.until("The drawer does not shut") { !stage.has("agent-row-2") }
        try await leads("workspace-row-shop", to: 2, on: stage)
        fleet.compactColumn = .sidebar
        try await stage.until("The name does not open the drawer") { stage.has("agent-row-2") }
        try await leads("workspace-row-shop", to: 2, on: stage)
        fleet.compactColumn = .sidebar
        try await stage.until("The name shut the drawer") { stage.has("agent-row-2") }

        // One that works asks for nobody: its sign is no button.
        try await stage.act("workspace-row-orbit", String(localized: "Fold"))
        try await stage.until("The drawer does not shut") { !stage.has("agent-row-3") }
        XCTAssertFalse(stage.takes("sign-orbit"))
    }

    func testAProjectOfAComputerThatIsAwayOpensAndTheComputerIsReached() async throws {
        let stage = try await stage()
        defer { stage.close() }
        stage.host.disconnect()
        try await leads("workspace-row-shop", to: 2, on: stage)
        XCTAssertNotEqual(stage.host.state, .idle)
        stage.host.disconnect()
        stage.fleet.panel = nil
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
