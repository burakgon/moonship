import Foundation
import MoonshipBridge
import XCTest

@testable import Moonship

/// A merge that stopped at a conflict, as Changes shows it: a press on a file of it opens the file,
/// and one whose markers are gone says so.
@MainActor
final class ConflictPageTests: XCTestCase {
    private let marked = "let ring = 1\n<<<<<<< topic\nlet rows = 2\n=======\nlet rows = 3\n>>>>>>> main\n"

    /// A merge of main with `files`, of which those `open` still hold Git's markers.
    private func stage(_ files: [String], open: [String], kinds: [String]? = nil) async throws -> Stage {
        func list(_ rows: [String]) -> String { rows.map { #""\#($0)""# }.joined(separator: ",") }
        let paused =
            #"{"operation":"merge","onto":"main","branch":"topic","conflicts":[\#(list(files))],"unresolved":[\#(list(open))],"kinds":[\#(list(kinds ?? files.map { _ in "both-changed" }))]}"#
        let stage = try await Stage([
            "ship": { _ in
                #"{"version":1,"workspace":"\#(ScriptedComputer.id)","git":true,"branch":"topic","base":"main","head":"\#(String(repeating: "a", count: 40))","remote":"origin","target":"topic","repo":"team/shop","next":"none","step":"resolve","files":\#(files.count),"paused":\#(paused)}"#
            }
        ])
        stage.host.facts[1]?.folder = "/shop"
        stage.computer.conflicts = files
        stage.computer.files = files
        for file in files { stage.computer.texts[file] = marked }
        stage.fleet.open(.changes, of: 1, on: stage.host)
        return stage
    }

    func testAPressOpensAFileInConflict() async throws {
        let stage = try await stage(["ring.ml", "rows.ml"], open: ["ring.ml", "rows.ml"])
        defer { stage.close() }
        try await stage.press("conflict-open-rows.ml")
        try await stage.until("The file does not open") { stage.area(self.marked) != nil }
        // Nothing was settled by it.
        XCTAssertTrue(stage.computer.asked("resolve").isEmpty)
    }

    /// Git still counts it as in conflict until the merge goes on: its row says that it is settled.
    func testAFileWhoseMarkersAreGoneSaysSo() async throws {
        let stage = try await stage(["ring.ml", "rows.ml"], open: ["ring.ml"])
        defer { stage.close() }
        let resolved = String(localized: "Resolved")
        try await stage.until("It does not say so") { stage.label("conflict-open-rows.ml")?.contains(resolved) == true }
        XCTAssertFalse(try XCTUnwrap(stage.label("conflict-open-ring.ml")).contains(resolved))
        try await stage.press("conflict-open-rows.ml")
        try await stage.until("The file does not open") { stage.area(self.marked) != nil }
    }

    /// Both sides deleted it, or moved it elsewhere: there is no file to open.
    func testAFileThatIsNotThereOpensNothing() async throws {
        let stage = try await stage(
            ["ring.ml", "rows.ml"], open: ["ring.ml", "rows.ml"], kinds: ["both-deleted", "both-changed"])
        defer { stage.close() }
        try await stage.until("The files are not listed") { stage.takes("conflict-open-rows.ml") }
        XCTAssertFalse(stage.takes("conflict-open-ring.ml"))
        XCTAssertTrue(stage.takes("conflict-delete-ring.ml"))
    }
}
