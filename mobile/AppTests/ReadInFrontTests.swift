import SwiftUI
import Testing
import XCTest

@testable import Moonship
@testable import MoonshipBridge

/// What comes in the session in front while the person looks at it is read: its
/// computer is told so, and has it wait for them no longer.
@MainActor @Suite(.serialized) struct WhatComesInFrontIsRead {
    /// A window with a computer of two Terminals, the first in front.
    private func window(_ seen: @escaping ([String]) -> String?) async throws -> (Fleet, ScriptedComputer) {
        let fleet = Fleet(windows: ProfileWindows())
        (fleet.started, fleet.locked) = (true, false)
        fleet.scene(.active)
        let host = fleet.add(Profile(name: "Office", endpoint: .init(host: "host.invalid", user: "test")))
        let computer = try await ScriptedComputer(["seen": seen], host: host)
        host.terminals[2] = Terminal(id: 2, host: host)
        host.layout.rows.append(.terminal(2))
        host.layout.list = ListState()
        host.selected = 1
        fleet.show(host)
        #expect(fleet.sessionInSight)
        return (fleet, computer)
    }

    @Test func itsComputerIsToldOnceEachTime() async throws {
        // Its answer is on the way for as long as nothing releases it.
        let (fleet, computer) = try await window { _ in nil }
        defer {
            fleet.shutdown()
            computer.stop()
        }
        await computer.tells(new: [1])
        await computer.tells(new: [1, 2])
        #expect(computer.asked("seen") == [["seen", "1"]])
        // Read, and the next answer comes; what another session says waits.
        await computer.tells(new: [2])
        #expect(computer.asked("seen").count == 1)
        await computer.tells(new: [1, 2])
        #expect(computer.asked("seen") == [["seen", "1"], ["seen", "1"]])
        // With the list in front none is read.
        await computer.tells(new: [])
        fleet.compactColumn = .sidebar
        await computer.tells(new: [1])
        #expect(computer.asked("seen").count == 2)
    }

    /// It is not asked again, and the person is told nothing.
    @Test func oneThatDoesNotKnowTheWordHasItWait() async throws {
        let (fleet, computer) = try await window { _ in "moonship list rows | done ROW | read NUMBER" }
        defer {
            fleet.shutdown()
            computer.stop()
        }
        let host = computer.host
        await computer.tells(new: [1])
        await computer.tells(new: [1, 2])
        #expect(computer.asked("seen").count == 1 && host.layout.unseen.contains(1))
        #expect(host.notice == nil && fleet.notice == nil && host.canInteract)
        // One that keeps no list has no such words at all.
        await computer.tells(new: [])
        host.layout.list = nil
        await computer.tells(new: [1])
        #expect(computer.asked("seen").count == 1)
    }
}

extension ScriptedComputer {
    /// It says which Terminals have something new, and has heard what the app
    /// says to that.
    fileprivate func tells(new: Set<TerminalID>) async {
        var layout = host.layout
        layout.unseen = new
        host.accept(layout)
        _ = await host.list(["rows"])
    }
}

@MainActor final class ReadInFrontTests: XCTestCase {
    /// Under the list, a page, a sheet or a question of the window, or while
    /// another app is in front, nothing is read; it is once that has gone.
    func testWhatLiesOverTheSessionHasItWaitUntilThatIsGone() async throws {
        let stage = try await Stage(["seen": { _ in #"{"done":true}"# }])
        defer { stage.close() }
        let (fleet, host, computer) = (stage.fleet, stage.host, stage.computer)
        // As the app's own window does with a computer that is added.
        host.inSight = { [weak fleet] in fleet?.sessionInSight != false }
        host.layout.list = ListState()
        try await stage.fold(open: false)
        fleet.show(host)
        try await stage.until("The session is not in sight") { fleet.sessionInSight }
        let over: [(String, () -> Void, () -> Void)] = [
            ("a page", { fleet.open(.changes, of: 1, on: host) }, { fleet.closePages() }),
            ("a sheet", { fleet.panel = .addProject(host.id) }, { fleet.panel = nil }),
            ("a question", { fleet.notice = "It is busy." }, { fleet.notice = nil }),
            ("another app", { stage.phase = .inactive }, { stage.phase = .active }),
            ("the list", { fleet.compactColumn = .sidebar }, { fleet.compactColumn = .detail }),
        ]
        for (read, (name, lay, lift)) in over.enumerated() {
            await computer.tells(new: [])
            lay()
            try await stage.until("The session is in sight under \(name)") { !fleet.sessionInSight }
            await computer.tells(new: [1])
            XCTAssertEqual(computer.asked("seen").count, read, "It is read under \(name)")
            lift()
            try await stage.until("It is not read once \(name) has gone") { computer.asked("seen").count == read + 1 }
        }
    }
}
