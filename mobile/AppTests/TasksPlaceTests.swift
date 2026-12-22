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
        XCTAssertFalse(stage.takes("task-new") || stage.takes("task-first"), "A task can be made where none is kept.")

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
        XCTAssertTrue(stage.takes("task-new"))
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
}
