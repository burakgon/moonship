import Foundation
import MoonshipBridge
import XCTest

@testable import Moonship

/// Who starts from "+" and from "Open with Options…" where the plan of the one that was chosen is
/// used up: the account its row names, and the new tab says so once.
@MainActor
final class NewTabStartTests: XCTestCase {
    private let chats = StartForm.chats
    private let work = AgentProfile(
        id: "claude@work", agent: "claude", title: "Claude Code · Work", name: "Work", fallback: "claude@personal")
    private let personal = AgentProfile(
        id: "claude@personal", agent: "claude", title: "Claude Code · Personal", name: "Personal")
    private let codex = AgentProfile(id: "codex", agent: "codex", title: "Codex")

    override func tearDown() async throws { StartForm.chats = chats }

    /// A window with these accounts, where the plan of Work is used up.
    private func stage(_ profiles: [AgentProfile], chat: Bool) async throws -> Stage {
        StartForm.chats = chat
        let row = """
            {"id":"\(ScriptedComputer.id)","root":"/shop","project":"shop","name":"draw-less","folder":"/shop/draw-less","branch":"topic","terminals":[1],"git":true}
            """
        let stage = try await Stage([
            "list": { _ in
                #"{"version":1,"workspaces":[\#(row)],"agents":["claude","codex"],"chatAgents":["claude"],"profiles":[]}"#
            }
        ])
        stage.fleet.compactColumn = .detail
        stage.host.projects.profiles = profiles
        stage.host.plans["claude@work"] = PlanReading(
            json:
                #"{"read":1,"windows":[{"kind":"five_hours","scope":"","used":100,"resets":\#(stage.host.clockNow + 3600)}],"show":0}"#
        )
        return stage
    }

    private func said(_ stage: Stage, _ other: String) -> String {
        let when = ProfileWords.when(stage.host.clockNow + 3600, now: stage.host.clockNow)
        return String(localized: "\("Work")’s plan is used up until \(when): started with \(other).")
    }

    func testAPressOnAUsedUpAccountStartsTheOneItsRowNames() async throws {
        let stage = try await stage([work, personal], chat: false)
        defer { stage.close() }
        let words = said(stage, "Personal")
        stage.fleet.openTab(work, on: stage.host)
        try await stage.until("Nothing was opened") { !stage.computer.opened.isEmpty }
        XCTAssertEqual(stage.computer.opened, [["agent:claude@personal"]])
        // The new tab says so for a moment, and no other.
        try await stage.until("The new tab does not say so") { stage.host.selected == 100 && stage.says(words) }
        stage.host.select(1)
        try await stage.until("Another tab says so") { !stage.says(words) }
        // One whose plan has room starts itself, without a word.
        stage.fleet.openTab(personal, on: stage.host)
        try await stage.until("Nothing was opened") { stage.host.selected == 101 }
        XCTAssertEqual(stage.computer.opened.last, ["agent:claude@personal"])
        XCTAssertNil(stage.host.terminals[101].flatMap { stage.fleet.said(in: $0) })
    }

    func testTheOptionsStartItTooWithWhatWasChosenThere() async throws {
        let stage = try await stage([work, personal], chat: false)
        defer { stage.close() }
        let words = said(stage, "Personal")
        stage.fleet.panel = .options(stage.host.id)
        (stage.fleet.forms.tab.agent, stage.fleet.forms.tab.model) = (
            "claude@work", ModelSelection(id: "claude-haiku-5-5")
        )
        try await stage.confirm()
        try await stage.until("Nothing was opened") { !stage.computer.opened.isEmpty }
        XCTAssertEqual(stage.computer.opened, [["agent:claude@personal", "--model", "claude-haiku-5-5"]])
        try await stage.until("The new tab does not say so") { stage.fleet.panel == nil && stage.says(words) }
    }

    /// A model is of one agent, and an agent without a chat begins in a Terminal.
    func testAnotherAgentInItsPlaceTakesNoModelAndTheFormItCanTake() async throws {
        let other = AgentProfile(
            id: "claude@work", agent: "claude", title: "Claude Code · Work", name: "Work", fallback: "codex")
        let stage = try await stage([other, codex], chat: true)
        defer { stage.close() }
        stage.fleet.panel = .options(stage.host.id)
        (stage.fleet.forms.tab.agent, stage.fleet.forms.tab.model) = (
            "claude@work", ModelSelection(id: "claude-haiku-5-5")
        )
        try await stage.confirm()
        try await stage.until("Nothing was opened") { !stage.computer.opened.isEmpty }
        XCTAssertEqual(stage.computer.opened, [["agent:codex"]])
    }

    /// New work in a project's own folder has a row of its own there. What "+" opens in front of it is
    /// a tab of that row, not of the project's, which has the same folder.
    func testWhatOpensInARowThatSharesItsFolderIsATabOfThatRow() async throws {
        StartForm.chats = false
        let row = { (id: String, name: String, terminals: [Int]) in
            """
            {"id":"\(id)","root":"/shop","project":"shop","name":"\(name)","folder":"/shop","branch":"main","terminals":\(terminals),"git":true,"shared":true}
            """
        }
        let rows = row("shop", "shop", [2]) + "," + row(ScriptedComputer.id, "Fix the login", [1])
        let stage = try await Stage([
            "list": { _ in
                #"{"version":1,"workspaces":[\#(rows)],"agents":["claude","codex"],"chatAgents":["claude"],"sharedWorkspaces":true}"#
            }
        ])
        defer { stage.close() }
        stage.fleet.compactColumn = .detail
        stage.host.projects.profiles = [personal, codex]
        // From "Open with Options…".
        stage.fleet.panel = .options(stage.host.id)
        stage.fleet.forms.tab.agent = "codex"
        try await stage.confirm()
        try await stage.until("Nothing was opened") { stage.host.selected == 100 && stage.fleet.panel == nil }
        XCTAssertEqual(stage.computer.openedIn, [ScriptedComputer.id])
        // And from the list under "+".
        stage.host.select(1)
        stage.fleet.openTab(personal, on: stage.host)
        try await stage.until("Nothing was opened") { stage.host.selected == 101 }
        XCTAssertEqual(stage.computer.openedIn, [ScriptedComputer.id, ScriptedComputer.id])
        XCTAssertEqual(stage.computer.opened, [["agent:codex"], ["agent:claude@personal"]])
        // A computer that tells no profiles is asked by the folder, as before.
        stage.host.select(1)
        stage.host.projects.profiles = nil
        stage.host.openAgent("codex")
        try await stage.until("Nothing was opened") { stage.host.selected == 102 }
        XCTAssertEqual(stage.computer.openedIn.last, .some(nil))
    }

    /// New work kept its own choice, for each computer: a Terminal chosen there goes on where "+"
    /// was never asked, and nothing of it stays.
    func testChatOrTerminalIsOneChoice() {
        let kept = UserDefaults.standard
        let old = "workspace-chat-" + UUID().uuidString
        kept.removeObject(forKey: StartForm.key)
        kept.set(false, forKey: old)
        StartForm.settle()
        XCTAssertFalse(StartForm.chats)
        XCTAssertNil(kept.object(forKey: old))
        // What "+" was told stands over it.
        StartForm.chats = true
        kept.set(false, forKey: old)
        StartForm.settle()
        XCTAssertTrue(StartForm.chats)
        XCTAssertNil(kept.object(forKey: old))
    }
}
