import Foundation
import MoonshipBridge
import XCTest

@testable import Moonship

/// Changes of a workspace with several Git repositories, as a person presses
/// it: what the button at the foot names is where it acts.
@MainActor final class RepositoryPageTests: XCTestCase {
    private var stage: Stage!

    /// Two of them, both with something to commit.
    private func page(_ more: [String] = []) async throws -> ToldRepositories {
        let there = try await ToldRepositories(
            "beside", row: 1, more: more, { $0[1].files = [("db.rs", false)] },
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
        let there = try await page()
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

    /// Six more have no changes: they are one row, until it is pressed.
    func testThoseWithoutChangesOpenFromOneRow() async throws {
        _ = try await page(["a", "b", "c", "d"])
        defer { stage.close() }
        XCTAssertFalse(stage.takes("changes-repository-c"))
        try await stage.press("changes-more-repositories")
        try await stage.until("They do not open") { self.stage.takes("changes-repository-c") }
    }
}
