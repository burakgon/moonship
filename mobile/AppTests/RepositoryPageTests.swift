import Foundation
import MoonshipBridge
import XCTest

@testable import Moonship

/// Changes of a workspace with several Git repositories, as a person presses
/// it: what the button at the foot names is where it acts.
@MainActor final class RepositoryPageTests: XCTestCase {
    private var stage: Stage!

    /// Two of them, both with something to commit. `staged`: what the
    /// second has besides, and staged already.
    private func page(_ more: [String] = [], staged: [String] = []) async throws -> ToldRepositories {
        let there = try await ToldRepositories(
            "beside", row: 1, more: more, { $0[1].files = [("db.rs", false)] + staged.map { ($0, true) } },
            make: { [self] in
                stage = try await Stage($0)
                return stage.computer
            })
        there.computer.conflicts = []
        stage.fleet.open(.changes, of: 1, on: stage.host)
        try await stage.until("The files are not listed") {
            self.stage.takes("changes-file-web:src/0.rs") && self.stage.takes("changes-file-server:db.rs")
        }
        return there
    }

    private func names(_ name: String) -> Bool { stage.label("next-step")?.contains(name) == true }

    func testAPressOnANameTurnsTheButtonThatThenCommitsThere() async throws {
        let there = try await page()
        defer { stage.close() }
        XCTAssertTrue(names("web"))
        try await stage.press("changes-repository-server")
        try await stage.until("The button is still for web") { self.names("server") && !self.names("web") }
        // Pressed as the name changes under the finger, it does nothing.
        try await stage.press("next-step")
        try await Task.sleep(for: .milliseconds(100))
        XCTAssertNil(there.book("server").writing)
        XCTAssertNil(there.book("web").writing)
        let several = try XCTUnwrap(stage.host.projects.repositories(of: there.terminal, on: stage.host))
        try await stage.until("It takes no press") { several.takes(there.key("server")) }
        try await stage.press("next-step")
        try await stage.until("The field does not open") { there.book("server").writing == .commit }
        there.book("server").message = CommitWords(text: "Add a table", proposed: "")
        try await stage.press("commit-confirm")
        try await stage.until("Nothing was committed") { !there.did.isEmpty }
        XCTAssertEqual(there.did, ["commit server: Add a table"])
        XCTAssertEqual(there.repositories[0].files.count, 3)
        // Nothing is left there: the button goes on to web.
        try await stage.until("It does not go on") { self.names("web") }
    }

    /// A tick chooses its repository; a press on a file's name opens its
    /// changes and chooses nothing.
    func testATickChoosesAndARowDoesNot() async throws {
        // Where nothing is staged every file goes in, and has its tick.
        let there = try await page(staged: ["api.rs"])
        defer { stage.close() }
        try await stage.press("changes-stage-server:db.rs")
        try await stage.until("The tick does not choose") { self.names("server") }
        try await stage.until("It is not staged there") { there.repositories[1].files[0].staged }
        try await stage.press("changes-file-web:src/0.rs")
        try await stage.until("Its changes do not open") { self.stage.fleet.openPages.count == 2 }
        XCTAssertEqual(stage.fleet.openPages.last?.repository, there.key("web"))
        let several = there.host.projects.repositories(of: there.terminal, on: there.host)
        XCTAssertEqual(several?.chosen, there.key("server"))
    }

    /// After "@" new work offers the files of each repository it takes. The
    /// choices give way to them until one is taken, by the way there.
    func testNewWorkNamesAFileOfAnotherRepository() async throws {
        let bases = Told.text(try Told.repositories("works", "bases"))
        let there = try await ToldRepositories(
            "beside", row: 1,
            make: { [self] in
                var answers = $0
                answers["bases"] = { _ in bases }
                answers["files"] = { $0[1].hasSuffix("2") ? "src/draw.rs\nsrc/page.rs\n" : "README.md\nsrc/draw.rs\n" }
                stage = try await Stage(answers)
                return stage.computer
            })
        defer { stage.close() }
        let fleet = stage.fleet
        fleet.openPage(of: try XCTUnwrap(stage.host.projects.catalog?.workspaces.first), on: stage.host)
        fleet.startDraft.place = .main
        try await stage.until("Its branches are not read") { fleet.startDraft.branches?.repos.isEmpty == false }
        try await stage.until("The choices are not there") { self.stage.takes("new-workspace-branch") }
        try await stage.write("Look at @draw", in: XCTUnwrap(stage.area("")))
        try await stage.until("The choices stand there too") {
            self.stage.takes("suggest-src/draw.rs") && !self.stage.takes("new-workspace-branch")
        }
        try await stage.press("suggest-../server/src/draw.rs")
        XCTAssertEqual(fleet.startDraft.words, "Look at @../server/src/draw.rs ")
        try await stage.until("The choices do not come back") { self.stage.takes("new-workspace-branch") }
        let (web, server) = (String(format: "%032x", 1), String(format: "%032x", 2))
        XCTAssertEqual(
            Array(there.computer.asked("files").prefix(2)),
            [["files", web, String(format: "%064x", 2)], ["files", server, String(format: "%064x", 3)]])
        // Wherever in the words one writes, and a list goes on with a Return.
        let field = try XCTUnwrap(stage.area(fleet.startDraft.words))
        try await stage.write("Fix @page, then:\n- the ring", in: field)
        field.selectedRange = NSRange(location: 9, length: 0)
        try await stage.press("suggest-../server/src/page.rs")
        let words = "Fix @../server/src/page.rs, then:\n- the ring"
        try await stage.until("It does not stand in its place") { field.text == words }
        XCTAssertEqual(field.selectedRange.location, 26)
        field.selectedRange = NSRange(location: words.utf16.count, length: 0)
        field.insertText("\n")
        try await stage.until("The list does not go on") { field.text == words + "\n- " }
        XCTAssertEqual(fleet.startDraft.words, words + "\n- ")
        XCTAssertEqual(field.selectedRange.location, words.utf16.count + 3)
        // It stands there as one thing: one backspace takes all of it, and one Undo brings it again.
        // What is typed in the very moment of the Return would be undone with that.
        try await Task.sleep(for: .milliseconds(100))
        field.selectedRange = NSRange(location: 26, length: 0)
        field.deleteBackward()
        try await stage.until("It does not go as one") { field.text == "Fix , then:\n- the ring\n- " }
        XCTAssertEqual(fleet.startDraft.words, field.text)
        XCTAssertEqual(field.selectedRange.location, 4)
        field.undoManager?.undo()
        try await stage.until("It does not come again") { fleet.startDraft.words == words + "\n- " }
    }

    /// The column beside the work has no bar of its own: what a page there gave
    /// its bar stood in the session's, under the tabs. A request says itself of
    /// which repository it is.
    func testTheSessionsBarHasNothingOfARequestBesideTheWork() async throws {
        let request: [String: Any] = ["number": 12, "head": "abc", "branch": "in", "base": "main"]
        let there = try await ToldRepositories(
            "beside", row: 1,
            make: { [self] in
                var answers = $0
                answers["pull-page"] = { _ in Told.text(["version": 1, "pull": request]) }
                stage = try await Stage(answers)
                return stage.computer
            })
        let tool = stage.host.inspectorTool
        defer {
            stage.host.inspectorTool = tool
            stage.close()
        }
        let several = try XCTUnwrap(stage.host.projects.repositories(of: there.terminal, on: stage.host))
        there.arrive(at: several)
        try await stage.until("They are not looked at") { several.pull?.number == 12 }
        stage.host.inspectorTool = .pull
        stage.show(WidePanel(host: stage.host, terminal: there.terminal))
        let line = "#12 · in → main"
        var heading: String { stage.said(with: line) ?? "nothing" }
        try await stage.until("The request says “\(heading)”") { heading.contains("web " + line) }
        try await stage.until("The session's bar says \(stage.barLines)") { stage.barLines.isEmpty }
        // Its files open over the work, and have the bar for themselves.
        try await stage.press("pull-files")
        try await stage.until("The bar over them says \(stage.barLines)") { stage.barLines.contains("web #12") }
    }

    /// Six more have no changes: they are one row, until it is pressed.
    func testThoseWithoutChangesOpenFromOneRow() async throws {
        _ = try await page(["a", "b", "c", "d"])
        defer { stage.close() }
        XCTAssertFalse(stage.takes("changes-repository-c"))
        try await stage.press("changes-more-repositories")
        try await stage.until("They do not open") { self.stage.takes("changes-repository-c") }
    }
}
