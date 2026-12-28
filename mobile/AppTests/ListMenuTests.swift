import MoonshipBridge
import XCTest

@testable import Moonship

/// A row of the list offers what is done with what it is of. The menu of a row
/// that is held and VoiceOver's actions have the same.
@MainActor final class ListMenuTests: XCTestCase {
    /// The project shop: in its own folder a shell and a conversation that is
    /// pinned, beside them work with a conversation and a shell, and a branch with
    /// two conversations.
    private func stage() async throws -> Stage {
        func row(_ name: String, _ folder: String, _ branch: String, _ terminals: [Int]) -> String {
            #"""
            {"id":"\#(name)","project":"shop","root":"/w/shop","name":"\#(name)","folder":"\#(folder)",
            "branch":"\#(branch)","terminals":\#(terminals),"git":true,"shared":\#(folder == "/w/shop"),
            "deletable":\#(name != "shop")}
            """#
        }
        let rows = [
            row("shop", "/w/shop", "main", [1, 2]), row("look", "/w/shop", "main", [3, 4]),
            row("bridge", "/w/trees/bridge", "ms/bridge", [5, 6]),
        ]
        let told = #"{"version":1,"agents":[],"begin":1,"workspaces":[\#(rows.joined(separator: ","))]}"#
        let stage = try await Stage(["list": { _ in told }])
        let (host, now) = (stage.host, UInt64(Date.now.timeIntervalSince1970))
        var list = ListState()
        list.wrote = WroteTimes()
        for id: TerminalID in 1...6 {
            var facts = Facts(id: id)
            facts.program = "zsh"
            if ![1, 4].contains(id) {
                (facts.program, facts.app, facts.status, facts.title) = ("claude", "claude-code", "idle", "Agent \(id)")
                list.wrote?.rows[.terminal(id)] = Wrote(wrote: now - 60 * UInt64(id), looked: now)
            }
            host.facts[id] = facts
            host.terminals[id] = Terminal(id: id, host: host)
        }
        (host.layout.rows, host.layout.pins, host.layout.list) = ((1...6).map { .terminal($0) }, [2], list)
        host.projects.arrange(on: host)
        stage.fleet.compactColumn = .sidebar
        try await stage.until("The list is not there") { stage.has("agent-row-6") }
        return stage
    }

    private let close = String(localized: "Close")
    private let delete = String(localized: "Delete…")

    /// A project's menu is of the project: a conversation that is pinned in it
    /// has its own way back.
    func testAPinIsTakenAwayWhereItStands() async throws {
        let stage = try await stage()
        defer { stage.close() }
        let (pin, unpin) = (String(localized: "Pin to Top"), String(localized: "Unpin"))
        let project = stage.offers("workspace-row-shop")
        XCTAssertTrue(project.contains(pin) && !project.contains(unpin), "\(project)")
        let row = stage.offers("agent-row-2")
        XCTAssertTrue(row.contains(unpin) && !row.contains(pin), "\(row)")
        XCTAssertFalse(stage.offers("agent-row-5").contains(unpin))
        try await stage.act("agent-row-2", unpin)
        try await stage.until("It is pinned still") { stage.computer.pinned == [[2, 0]] }
        XCTAssertTrue(stage.computer.asked("settings").isEmpty)
    }

    /// Done, Snooze, Mute and Archive take a branch whole: they are chosen at its
    /// own row, and one of the conversations on it has what is of that one alone.
    func testWhatIsDoneWithABranchIsChosenAtItsOwnRow() async throws {
        let stage = try await stage()
        defer { stage.close() }
        let whole = ["Mark as Done", "Snooze", "Archive", "Mute Notifications"].map {
            Bundle.main.localizedString(forKey: $0, value: nil, table: nil)
        }
        let branch = stage.offers("workspace-row-ms/bridge")
        XCTAssertTrue(Set(branch).isSuperset(of: whole + [delete]) && !branch.contains(close), "\(branch)")
        for id in ["agent-row-5", "agent-row-6"] {
            let one = stage.offers(id)
            XCTAssertTrue(Set(one).isDisjoint(with: whole + [delete]), "\(one)")
            XCTAssertTrue(Set(one).isSuperset(of: [String(localized: "Rename Tab…"), close]), "\(one)")
        }
        // In the project's own folder each goes by itself.
        XCTAssertTrue(stage.offers("agent-row-2").contains(whole[0]))
    }

    /// What works in the project's own folder is closed with all that is open in
    /// it, after one question, and leaves the list. Nothing of it is deleted.
    func testWorkInTheProjectsFolderIsClosedAndLeaves() async throws {
        let stage = try await stage()
        defer { stage.close() }
        let (host, work) = (stage.host, "workspace-row-Agent 3")
        let offers = stage.offers(work)
        XCTAssertTrue(offers.contains(close), "\(offers)")
        for gone in [delete, String(localized: "Remove from List…"), String(localized: "Remove from Moonship…")] {
            XCTAssertFalse(offers.contains(gone), "\(offers)")
        }
        stage.computer.programs[3] = "claude"
        try await stage.act(work, close)
        try await stage.sheet()
        let question = try XCTUnwrap(stage.over as? UIAlertController)
        XCTAssertEqual(question.title, String(localized: "Close “\("Agent 3")”?"))
        XCTAssertEqual(question.message, String(localized: "\("Claude Code") is running."))
        try await stage.answer(question, String(localized: "Close \(2) Tabs"))
        let ticket = try XCTUnwrap(stage.fleet.pendingClose)
        XCTAssertTrue(host.terminals[3]?.isClosing == true && host.terminals[4]?.isClosing == true)
        stage.fleet.finishClose(ticket)
        try await stage.until("Not all of it is closed") { stage.computer.closed == [[3], [4]] }
        XCTAssertTrue(stage.has(work), "It went before its tabs did")
        host.layout.rows.removeAll { [[3], [4]].contains($0.ids) }
        for id: TerminalID in [3, 4] { (host.facts[id], host.terminals[id]) = (nil, nil) }
        host.projects.arrange(on: host)
        try await stage.until("It stands there still") { !stage.has(work) && !stage.has("workspace-row-look") }
    }
}
