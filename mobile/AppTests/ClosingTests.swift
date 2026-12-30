import Foundation
import MoonshipBridge
import SwiftUI
import XCTest

@testable import Moonship

/// Closing a tab: its programs live on for a moment, in which Undo keeps it. Whoever goes on to
/// something else has closed it; only Undo and a lost connection call it off.
@MainActor
final class ClosingTests: XCTestCase {
    /// Terminal 1, whose program has opened Terminal 2 as its helper, of a window.
    private func stage() async throws -> Stage {
        let stage = try await Stage()
        let host = stage.host
        host.terminals[2] = Terminal(id: 2, host: host)
        host.layout.rows = [.terminal(1)]
        host.layout.parents = [2: 1]
        return stage
    }

    private func close(_ stage: Stage, helpers: [TerminalID] = []) throws -> DeferredClose {
        XCTAssertTrue(stage.fleet.prepareClose(stage.host, id: 1, helpers: helpers))
        return try XCTUnwrap(stage.fleet.pendingClose)
    }

    func testGoingOnToSomethingElseClosesTheTabAtOnce() async throws {
        let stage = try await stage()
        defer { stage.close() }
        let (fleet, host) = (stage.fleet, stage.host)
        for (what, go) in [
            ("a sheet", { fleet.panel = .options(host.id) }),
            ("a page", { fleet.open(.changes, of: 1, on: host) }),
            ("another tab closed", { _ = fleet.prepareClose(host, id: 2, helpers: []) }),
            ("another app", { fleet.scene(.background) }),
        ] as [(String, () -> Void)] {
            let before = stage.computer.closed.count
            _ = try close(stage)
            go()
            XCTAssertNotEqual(fleet.pendingClose?.terminal.id, 1, what)
            try await stage.until("It was not closed by \(what)") { stage.computer.closed.count > before }
            XCTAssertEqual(stage.computer.closed.last, [1], what)
            fleet.cancelClose()
            fleet.scene(.active)
            fleet.panel = nil
            fleet.closePages()
            // The computer's word that it is closed comes a moment after it closed.
            try await stage.until("Something stands over the window after \(what)") {
                stage.over == nil && host.terminals[1]?.isClosing != true
            }
        }
        // The app was left: its computer is looked for anew.
        try await stage.reach()
        // A short message is none of the person's ways on, and holds nothing back.
        fleet.notice = "Something else"
        _ = try close(stage)
        XCTAssertNotNil(fleet.pendingClose)
        fleet.finishClose(try XCTUnwrap(fleet.pendingClose))
        try await stage.until("A message held it back") { stage.computer.closed.count == 5 }
    }

    /// Control Center, or a look at the other apps: the app is still there, and so is Undo.
    func testALookAwayOnlyWaits() async throws {
        DeferredClose.moment = 1
        defer { DeferredClose.moment = 8 }
        let stage = try await stage()
        defer { stage.close() }
        let ticket = try close(stage)
        stage.phase = .inactive
        try await stage.until("Its time goes on") { ticket.left(at: .now + 100) > 0 }
        try await Task.sleep(for: .milliseconds(1_200))
        XCTAssertTrue(stage.fleet.pendingClose === ticket && stage.computer.closed.isEmpty)
        stage.phase = .active
        try await stage.until("Its time does not go on") { stage.computer.closed == [[1]] }
        XCTAssertNil(stage.fleet.pendingClose)
    }

    func testUndoKeepsTheTab() async throws {
        DeferredClose.moment = 0.3
        defer { DeferredClose.moment = 8 }
        let stage = try await stage()
        defer { stage.close() }
        _ = try close(stage)
        stage.fleet.cancelClose()
        try await Task.sleep(for: .milliseconds(600))
        XCTAssertTrue(stage.computer.closed.isEmpty && !stage.computer.terminal.isClosing)
        XCTAssertNil(stage.fleet.unclosed)
    }

    /// Its computer closes those helpers alone that are under the tab: one that got a tab of its own
    /// meanwhile is there still, and can be used.
    func testAHelperThatGotATabOfItsOwnStaysOpen() async throws {
        let stage = try await stage()
        defer { stage.close() }
        let helper = try XCTUnwrap(stage.host.terminals[2])
        _ = try close(stage, helpers: [2])
        XCTAssertTrue(helper.isClosing)
        stage.fleet.finishClose()
        try await stage.until("Its computer was not asked") { stage.computer.closed == [[1, 2]] }
        var tabs = Sidebar()
        tabs.rows = [.terminal(2)]
        stage.host.accept(tabs)
        try await stage.until("It cannot be used") { stage.host.terminals[2] === helper && !helper.isClosing }
    }

    func testALostConnectionSaysThatTheTabWasNotClosed() async throws {
        let stage = try await stage()
        defer { stage.close() }
        _ = try close(stage)
        stage.host.disconnect()
        try await stage.until("Nothing says that it was not closed") { stage.fleet.unclosed?.name == "Build" }
        XCTAssertNil(stage.fleet.pendingClose)
        XCTAssertFalse(stage.computer.terminal.isClosing)
        try await stage.until("The window does not say it") {
            stage.says(String(localized: "“\("Build")” was not closed."))
        }
        // Reached again, it is not asked to close anything it was not told in time.
        try await stage.computer.connect()
        try await Task.sleep(for: .milliseconds(200))
        XCTAssertTrue(stage.computer.closed.isEmpty)
    }

    /// The connection broke before the computer answered: whether it closed the tab, its tabs tell
    /// once it is reached again.
    func testWithoutAnAnswerTheTabsTellWhetherItWasClosed() async throws {
        for there in [true, false] {
            let fleet = Fleet(windows: ProfileWindows())
            (fleet.started, fleet.locked) = (true, false)
            let host = fleet.add(Profile(name: "Office", endpoint: .init(host: "host.invalid", user: "test")))
            let computer = try await ScriptedComputer([:], host: host)
            defer {
                fleet.shutdown()
                computer.stop()
            }
            host.facts[1]?.name = "Build"
            computer.keepsStill = true
            XCTAssertTrue(fleet.prepareClose(host, id: 1, helpers: []))
            fleet.finishClose()
            _ = try await comes { !computer.closed.isEmpty }
            XCTAssertEqual(computer.closed, [[1]])
            host.disconnect()
            try await computer.connect()
            XCTAssertNil(fleet.unclosed)
            var tabs = Sidebar()
            tabs.rows = there ? [.terminal(1)] : []
            host.accept(tabs)
            XCTAssertEqual(fleet.unclosed != nil, there)
            XCTAssertFalse(computer.terminal.isClosing)
        }
    }

    // MARK: What is asked

    func testItsHelpersCloseWithItUnlessThePersonKeepsThem() async throws {
        for (answer, closed) in [("Close Tab", [[1, 2]]), ("Keep Its Helpers", [[1]])] as [(String, [[TerminalID]])] {
            let stage = try await stage()
            defer { stage.close() }
            stage.fleet.closeTab(stage.host, id: 1)
            try await stage.sheet()
            let question = try XCTUnwrap(stage.over as? UIAlertController)
            XCTAssertEqual(question.message, String(localized: "Its helper closes with it."))
            try await stage.answer(question, Bundle.main.localizedString(forKey: answer, value: nil, table: nil))
            let ticket = try XCTUnwrap(stage.fleet.pendingClose)
            stage.fleet.finishClose(ticket)
            try await stage.until("\(answer) closes nothing") { !stage.computer.closed.isEmpty }
            XCTAssertEqual(stage.computer.closed, closed, answer)
        }
    }

    /// Words that nobody has yet go with the tab: the question says so, also where nothing else
    /// would be lost.
    func testWhatWasNotSentIsNamedBeforeTheTabCloses() async throws {
        let lost = String(localized: "What you wrote there and did not send is lost.")
        let stage = try await stage()
        defer { stage.close() }
        let (fleet, host, terminal) = (stage.fleet, stage.host, stage.computer.terminal)
        host.layout.parents = [:]
        let quiet = await Closing.read(host, id: 1)
        XCTAssertFalse(quiet.words.contains(lost))
        for (what, write) in [
            ("the field over the keys", { terminal.draft = "cargo test" }),
            (
                "a chat's field",
                {
                    host.layout.chats[1] = "closing-test"
                    terminal.chatFeed().draft = "And then the ring"
                }
            ),
        ] as [(String, () -> Void)] {
            write()
            let asked = await Closing.read(host, id: 1)
            XCTAssertEqual(asked.words, lost, what)
            fleet.closeTab(host, id: 1)
            try await stage.until("Nothing is asked for \(what)") { fleet.pendingClose != nil || fleet.panel != nil }
            guard case .close = fleet.panel else { return XCTFail("It closes without a word: \(what)") }
            fleet.panel = nil
            try await stage.until("The question stays") { stage.over == nil }
            terminal.draft = ""
        }
        terminal.chatFeed().draft = ""
        // A helper's go as well, where it closes too.
        host.layout.parents = [2: 1]
        host.terminals[2]?.draft = "Yes, do"
        let helpers = await Closing.read(host, id: 1)
        XCTAssertTrue(helpers.words.contains(lost))
    }

    /// A row of the list is the agent's: its Close Tab closes that tab, with a file in front of it
    /// too. ⌘W and the session's own menu close what is in front.
    func testARowClosesItsAgentsTabAndNeverAFile() async throws {
        let stage = try await stage()
        defer { stage.close() }
        let (fleet, host, terminal) = (stage.fleet, stage.host, stage.computer.terminal)
        host.layout.parents = [:]
        let file = FileShelf.of(host).one(ProjectDraft(.new("/shop/draw-less/new.txt"), root: ""))
        host.showDocument(file, in: terminal)
        XCTAssertTrue(host.activeDocument === file)
        fleet.closeTab(host, id: 1, file: false)
        try await stage.until("The tab does not close") { fleet.pendingClose != nil }
        XCTAssertTrue(terminal.projectDrafts.contains { $0 === file })
        fleet.cancelClose()
        fleet.closeTab(host, id: 1)
        XCTAssertNil(host.activeDocument)
        XCTAssertNil(fleet.pendingClose)
    }
}
