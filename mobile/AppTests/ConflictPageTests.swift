import Foundation
import MoonshipBridge
import XCTest

@testable import Moonship

/// A merge that stopped at a conflict, as Changes shows it: a press on a file of it opens the file,
/// and one whose markers are gone says so.
@MainActor
final class ConflictPageTests: XCTestCase {
    private let marked = "let ring = 1\n<<<<<<< topic\nlet rows = 2\n=======\nlet rows = 3\n>>>>>>> main\n"

    /// A merge of main with `files`, of which those `open` still hold Git's markers. Beside the
    /// Terminal whose changes are shown the workspace has one in each folder of `beside`.
    private func stage(
        _ files: [String], open: [String], kinds: [String]? = nil, folder: String = "/shop", beside: [String] = []
    ) async throws -> Stage {
        func list(_ rows: [String]) -> String { rows.map { #""\#($0)""# }.joined(separator: ",") }
        let paused =
            #"{"operation":"merge","onto":"main","branch":"topic","conflicts":[\#(list(files))],"unresolved":[\#(list(open))],"kinds":[\#(list(kinds ?? files.map { _ in "both-changed" }))],"marked":[\#(list(open))]}"#
        let terminals = [1] + beside.indices.map { TerminalID($0 + 2) }
        let stage = try await Stage([
            "list": { _ in
                #"{"version":1,"workspaces":[{"id":"\#(ScriptedComputer.id)","root":"/shop","project":"shop","name":"draw-less","folder":"/shop/draw-less","branch":"topic","terminals":\#(terminals),"git":true,"deletable":true}],"agents":[]}"#
            },
            "ship": { _ in
                #"{"version":1,"workspace":"\#(ScriptedComputer.id)","git":true,"branch":"topic","base":"main","head":"\#(String(repeating: "a", count: 40))","remote":"origin","target":"topic","repo":"team/shop","next":"none","step":"resolve","files":\#(files.count),"paused":\#(paused)}"#
            },
        ])
        let host = stage.host
        host.facts[1]?.folder = folder
        for (at, folder) in beside.enumerated() {
            let id = terminals[at + 1]
            var facts = Facts(id: id)
            facts.folder = folder
            (host.facts[id], host.terminals[id]) = (facts, Terminal(id: id, host: host))
        }
        host.layout.rows = terminals.map { .terminal($0) }
        host.projects.arrange(on: host)
        stage.computer.conflicts = files
        stage.computer.files = files
        for file in files { stage.computer.texts[file] = marked }
        stage.fleet.open(.changes, of: 1, on: host)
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

    /// The folder of a Terminal can be elsewhere by now: another of its workspace reads the changes
    /// then, and it is also the one that opens a file of them.
    func testAFileIsOpenedByTheTerminalThatReadTheChanges() async throws {
        let stage = try await stage(
            ["rows.ml"], open: ["rows.ml"], folder: "/elsewhere", beside: ["/shop/draw-less/web"])
        defer { stage.close() }
        let host = stage.host
        let book = host.projects.changes(of: stage.computer.terminal, on: host)
        try await stage.until("The changes are not read") { book.repo != nil }
        let target = try XCTUnwrap(book.target("rows.ml"))
        XCTAssertEqual(target.terminal.id, 2)
        stage.show(ProjectPicker(host: host, terminal: target.terminal, initial: target))
        try await stage.until("The file does not open") { stage.area(self.marked) != nil }
    }

    /// Git still counts it as in conflict until the merge goes on: its row says that it is settled.
    func testAFileWhoseMarkersAreGoneSaysSo() async throws {
        let stage = try await stage(["ring.ml", "rows.ml"], open: ["ring.ml"])
        defer { stage.close() }
        let resolved = String(localized: "Resolved")
        try await stage.until("It does not say so") { stage.label("conflict-open-rows.ml")?.contains(resolved) == true }
        XCTAssertFalse(try XCTUnwrap(stage.label("conflict-open-ring.ml")).contains(resolved))
        // Undo there puts the markers back, once it is told what is lost; one that stands is
        // settled by a side.
        XCTAssertFalse(stage.takes("conflict-undo-ring.ml"))
        stage.computer.answers["resolve"] = { _ in #"{"version":1,"key":"k"}"# }
        try await stage.press("conflict-undo-rows.ml")
        let title = String(localized: "Undo the resolution of “\("rows.ml")”?")
        var asked: UIAlertController? { stage.over as? UIAlertController }
        try await stage.until("It does not ask first") { asked?.title == title && asked?.isBeingPresented == false }
        XCTAssertTrue(stage.computer.asked("resolve").isEmpty)
        try await stage.answer(try XCTUnwrap(asked), String(localized: "Undo Resolution"))
        try await stage.until("Nothing is asked to be taken back") {
            stage.computer.asked("resolve").contains { $0.suffix(2) == ["undo", "rows.ml"] }
        }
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
