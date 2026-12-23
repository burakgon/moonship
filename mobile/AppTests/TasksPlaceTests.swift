import Foundation
import MoonshipBridge
import XCTest

@testable import Moonship

/// The place of scheduled tasks, by what their computer tells of them.
@MainActor final class TasksPlaceTests: XCTestCase {
    private let why = """
        The tasks file of this computer could not be read, so no task of it runs and it is kept as it is: /w/tasks.json. \
        Move it away to make tasks here again.
        """
    private func list(_ tasks: String, _ more: String = #""clock":true"#) -> String {
        #"{"version":1,"now":1797000000,"zone":0,"tasks":[\#(tasks)],\#(more)}"#
    }
    private var unread: String { list("", #""clock":true,"unreadable":"\#(why)""#) }
    private let task =
        #"{"id":"t1","name":"Nightly","words":"Run the tests","place":{"kind":"new","folder":"/w/orbit"},"edited":"00ff","whenWords":"Every day at 02:00","on":true}"#

    /// A computer that could not read them was shown as one that has none,
    /// with a way to make the first.
    func testTasksThatCouldNotBeReadAreSaidToBe() async throws {
        var told = unread
        let stage = try await Stage(["tasks": { _ in told }])
        defer { stage.close() }
        stage.fleet.homeTab = .tasks
        let words = String(localized: "The tasks could not be read")
        try await stage.until("It is not said that they could not be read") { stage.says(words) }
        XCTAssertTrue(stage.says(ChatWords.sentences(why)))
        XCTAssertFalse(stage.says(String(localized: "No tasks")))
        // The page's bar is told a moment after the page.
        try await stage.until("A task can be made where none is kept") {
            !stage.takes("task-new") && !stage.takes("task-first")
        }

        // The page of one says the same, not that it is gone.
        stage.fleet.openTask("t1", on: stage.host)
        try await stage.until("Its page does not say so") { stage.takes("task-again") }
        XCTAssertFalse(stage.says(String(localized: "This task is no longer there")))
        stage.fleet.tasksPlace.chosen = nil
        stage.fleet.tasksPlace.column = .sidebar

        // Asked once more, they are there.
        told = list(task)
        try await stage.press("tasks-again")
        try await stage.until("The tasks do not come back") { stage.label("task-t1") != nil && !stage.says(words) }
        try await stage.until("No task can be made again") { stage.takes("task-new") }
    }

    /// The runs of a task that did not come were not spoken of, as if it had
    /// no others than its last.
    func testRunsThatCouldNotBeReadAreSaidToBe() async throws {
        let tasks = list(task)
        // What is no answer of this kind is taken for words that refuse.
        var runs = "The store is busy."
        let stage = try await Stage(["tasks": { $0[1] == "history" ? runs : tasks }])
        defer { stage.close() }
        stage.fleet.openTask("t1", on: stage.host)
        let words = String(localized: "Its runs could not be read")
        try await stage.until("It is not said that they could not be read") { stage.says(words) }
        runs = #"{"version":1,"runs":[{"run":"r1","end":"done","began":1796990000,"ended":1796990252}]}"#
        try await stage.press("task-runs-again")
        try await stage.until("The runs do not come back") {
            stage.label("task-run-r1") != nil && !stage.says(words)
        }
    }

    /// One that has none, and runs none, says why.
    func testAComputerThatRunsNoneSaysWhy() async throws {
        let off = "This computer's Moonship does not run scheduled tasks: it is off."
        let told = list("", #""clock":false,"clockWhy":"\#(off)""#)
        let stage = try await Stage(["tasks": { _ in told }])
        defer { stage.close() }
        stage.fleet.homeTab = .tasks
        try await stage.until("It is not said") { stage.says(ChatWords.sentences(off)) }
        XCTAssertTrue(stage.says(String(localized: "No tasks")))
    }

    /// A run told nothing of what its agent answered, and one whose workspace
    /// is gone led nowhere. That one unfolds the whole answer, and a fold of
    /// the device leaves it open.
    func testARunSaysWhatItsAgentSaidLast() async throws {
        let runs = #"""
            {"version":1,"runs":[
              {"run":"r2","end":"done","began":1796990000,"ended":1796990252,"workspace":"gone","files":2,
               "answer":"**All green.**\n\nNothing to fix in `core`."},
              {"run":"r1","end":"failed","why":"Stopped by you.","answer":"The server did not answer."}]}
            """#
        let tasks = list(task)
        let stage = try await Stage(["tasks": { $0[1] == "history" ? runs : tasks }])
        defer { stage.close() }
        stage.fleet.openTask("t1", on: stage.host)
        try await stage.until("The run does not say it") {
            stage.label("task-run-r2")?.contains("All green. Nothing to fix in core.") == true
        }
        let failed = try XCTUnwrap(stage.label("task-run-r1"))
        XCTAssertTrue(failed.hasSuffix("The server did not answer."), failed)
        let last = "Nothing to fix in core."
        XCTAssertFalse(stage.says(last))
        try await stage.press("task-run-r2")
        try await stage.until("It does not unfold") { stage.says(last) }
        for open in [true, false] {
            try await stage.fold(open: open)
            try await stage.until("It is folded again") { stage.says(last) }
        }
        try await stage.press("task-run-r2")
        try await stage.until("It does not fold") { !stage.says(last) }
        XCTAssertEqual(stage.label("task-run-r2")?.contains("All green."), true)
    }
}
