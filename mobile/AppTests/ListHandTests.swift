import MoonshipBridge
import UIKit
import XCTest

@testable import Moonship

/// While a person has a hand on the list nothing of it moves away from under
/// that, and what a hand did to it stays.
@MainActor final class ListHandTests: XCTestCase {
    /// Three projects, each with an agent; that of the last waits.
    private func stage() async throws -> Stage {
        let rows = ["shop", "orbit", "atlas"].enumerated().map { at, name in
            #"""
            {"id":"\#(name)","project":"\#(name)","root":"/w/\#(name)","name":"\#(name)","folder":"/w/\#(name)",
            "branch":"main","terminals":[\#(at + 1)],"git":true}
            """#
        }
        let told = #"{"version":1,"agents":[],"begin":1,"workspaces":[\#(rows.joined(separator: ","))]}"#
        let stage = try await Stage(["list": { _ in told }])
        let host = stage.host
        for id: TerminalID in 1...3 {
            var facts = Facts(id: id)
            (facts.program, facts.app, facts.status) = ("claude", "claude-code", id == 3 ? "blocked" : "working")
            facts.title = "Agent \(id)"
            host.facts[id] = facts
            host.terminals[id] = Terminal(id: id, host: host)
        }
        host.layout.rows = [1, 2, 3].map { .terminal($0) }
        host.layout.list = ListState()
        host.projects.arrange(on: host)
        stage.fleet.compactColumn = .sidebar
        return stage
    }

    /// The menu of a row that was held stays the one that was opened, whatever
    /// the list is told of other rows and of this one: made anew under a finger
    /// it would lose the press, and an agent at work has news all the time.
    func testTheMenuOfARowStaysAsItWasOpenedWhateverTheListIsTold() async throws {
        let stage = try await stage()
        defer { stage.close() }
        let host = stage.host
        for (at, row) in ["workspace-row-shop", "agent-row-2"].enumerated() {
            let menu = try await stage.hold(row)
            try await stage.until("The menu of \(row) does not open") { stage.menuRows.count > 1 }
            try await Task.sleep(for: .milliseconds(600))
            let opened = stage.menuRows

            // An agent says something, another row is put away, another one is
            // mute, and the computer's list is read again.
            host.facts[3]?.message = "News \(at)"
            host.layout.list?.marks[.terminal(TerminalID(90 + at))] = RowMark(put: .done, at: 1, why: .person)
            host.layout.list?.muted.insert("\(90 + at)")
            host.projects.refresh(on: host)
            try await Task.sleep(for: .milliseconds(400))
            let now = stage.menuRows
            XCTAssertTrue(
                !now.isEmpty && now.isSubset(of: opened), "The menu of \(row) was made anew: \(opened) \(now)")

            menu.dismissMenu()
            try await stage.until("The menu of \(row) does not close") { stage.menuRows.isEmpty }
        }
    }

    /// A row that offers nothing, as an agent's on a computer that does not
    /// answer, opens nothing as it is held, and is not lifted from the list.
    func testARowThatOffersNothingOpensNoMenu() async throws {
        let stage = try await stage()
        defer { stage.close() }
        stage.host.disconnect()
        let menu = try await stage.hold("agent-row-2")
        defer { menu.dismissMenu() }
        try await Task.sleep(for: .milliseconds(900))
        func lifted(_ view: UIView) -> [String] {
            let kind = "\(type(of: view))"
            return (kind.contains("ContextMenu") ? [kind] : []) + view.subviews.flatMap(lifted)
        }
        let windows = try XCTUnwrap(stage.scene).windows
        XCTAssertEqual(windows.flatMap(lifted), [])
    }

    /// What there is to say of the computers comes in over all of the list and
    /// moves it down: not under a finger. Once the hand is gone it is there.
    func testTheLineOverTheListWaitsWhileAPersonHasAHandOnIt() async throws {
        let passed = Preferences.shared.passed
        defer { Preferences.shared.passed = passed }
        let stage = try await stage()
        defer { stage.close() }
        let (fleet, host) = (stage.fleet, stage.host)
        XCTAssertNil(fleet.standNetwork("three", on: host))
        try await stage.until("It does not come") { stage.has("network-more") }
        fleet.pass(try XCTUnwrap(fleet.offering))
        try await stage.until("It stays") { !stage.has("network-more") }

        fleet.hand.finger(on: try XCTUnwrap(stage.list?.visibleCells.last))
        Preferences.shared.passed = []
        XCTAssertNotNil(fleet.offering)
        try await Task.sleep(for: .milliseconds(700))
        XCTAssertFalse(stage.has("network-more"), "It came under the finger")
        fleet.hand.finger(on: nil)
        try await stage.until("It does not come after that") { stage.has("network-more") }
    }

    /// A drawer opens and shuts where it stands, whatever goes on in it, and
    /// stays so when the app begins again.
    func testWhatAHandDidToADrawerIsKeptOnThisPhone() async throws {
        let stage = try await stage()
        defer { stage.close() }
        let (fleet, host) = (stage.fleet, stage.host)
        let key = ListDrawer.key(host.id, "/w/orbit")
        defer { fleet.list.forget(host.id) }
        try await stage.act("workspace-row-orbit", String(localized: "Fold"))
        try await stage.until("The drawer does not shut") { !stage.has("agent-row-2") }
        let places = ["shop", "orbit", "atlas"].compactMap { stage.frame("workspace-row-" + $0)?.minY }
        XCTAssertEqual(places, places.sorted())
        XCTAssertEqual(places.count, 3)
        // Another list of this phone, as after a new start, has it shut too.
        let drawers = fleet.drawers(of: [host])
        XCTAssertEqual(ListKeeper().take(drawers).first { $0.key == key }?.open, false)
        XCTAssertEqual(ListKeeper().take(drawers).filter(\.open).count, 2)
    }
}
