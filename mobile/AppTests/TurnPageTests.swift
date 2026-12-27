import MoonshipBridge
import SwiftUI
import XCTest

@testable import Moonship

/// The page on which a conversation becomes a project, as it stands in the
/// window: over its session, its name written on the keyboard. One after
/// another, never beside other tests: the app lock is one for the whole app.
@MainActor final class TurnPageTests: XCTestCase {
    /// How the conversation of Terminal 1 stands at its computer.
    @MainActor private final class Its {
        var made: String?
        var project: String?
        var held = false

        func list() -> String {
            let row = project.map { StartWays.row(FolderPath.name($0), root: $0, terminals: [1]) } ?? ""
            let temp = project == nil ? TurnsIntoAProject.Stand.row(made: made, terminals: [1]) : ""
            return #"""
                {"version":1,"begin":1,"turns":1,"workspaces":[\#(row)],"temps":[\#(temp)],"agents":["claude"],
                "workspaceTasks":true,"taskAgents":["claude"],"chatAgents":["claude"],"sharedWorkspaces":true}
                """#
        }

        func look() -> String {
            let own = made.map { #"{"folder":"\#($0)","how":"made","git":false,"goes":"whole"}"# } ?? ""
            return #"""
                {"version":1,"can":true,"waits":"","kind":"talk","agent":"claude","now":"/Users/ada","own":[\#(own)],
                "loose":[],"ends":[],"goes":"whole","prompt":""}
                """#
        }
    }

    private func stage(_ its: Its) async throws -> Stage {
        let stage = try await Stage([
            "list": { _ in its.list() },
            "places": { _ in
                #"""
                {"version":1,"home":"/Users/ada","usual":"/Users/ada/Developer","usualThere":true,"last":[],
                "general":["/Users/ada/Downloads"],"git":true,"gitInstall":"","github":"","folders":[]}
                """#
            },
            "check": { #"{"version":1,"folder":"\#($0[1])","makes":[],"writes":true}"# },
            "turn-look": { _ in its.look() },
            "turn": { words in
                guard !its.held else { return nil }
                let order = try? JSONDecoder().decode([String: String].self, from: Data(words[3].utf8))
                its.project = order?["folder"]
                return #"{"version":1,"state":"there","terminal":1,"id":"","with":[]}"#
            },
        ])
        stage.host.facts[1]?.app = "claude"
        stage.fleet.compactColumn = .detail
        try await stage.fold(open: false)
        return stage
    }

    /// The control of that name, as the window has it.
    private func control(_ id: String, _ stage: Stage) -> NSObject? {
        guard let window = stage.scene?.keyWindow else { return nil }
        ScriptedChat.heard
        return ScriptedChat.element(in: window) { ScriptedChat.name(of: $0) == id }
    }

    func testANameIsWrittenAndTheConversationGoesThere() async throws {
        let its = Its()
        let stage = try await stage(its)
        defer { stage.close() }
        let fleet = stage.fleet
        fleet.turn(1, on: stage.host)
        // Two ways only: a conversation without a project is what it is now.
        try await stage.until("The page is not there") { stage.has("new-workspace-kind-new") }
        XCTAssertTrue(stage.has("new-workspace-kind-project") && !stage.has("new-workspace-kind-none"))
        // Its computer is said, and cannot be another.
        let computer = try XCTUnwrap(control("new-workspace-computer", stage))
        XCTAssertEqual(computer.accessibilityValue, "Office")
        XCTAssertFalse(computer.accessibilityTraits.contains(.button))
        // The conversation stands where words would be.
        XCTAssertFalse(stage.has("new-workspace-task"))
        XCTAssertNotNil(stage.said(with: String(localized: "The whole conversation goes along.")))
        XCTAssertEqual(stage.label("start-workspace"), String(localized: "Name It"))

        // The name has the keys by itself.
        let name = try await stage.field(String(localized: "Project Name"))
        try await stage.until("The keyboard is not in the name") { name.isFirstResponder }
        try await stage.write("walks", in: name)
        let turn = String(localized: "Turn into Project")
        try await stage.until("It cannot be pressed") { stage.label("start-workspace") == turn }
        XCTAssertEqual(control("new-workspace-path", stage)?.accessibilityValue, "~/Developer/walks")

        // While its computer does it nothing else can be pressed.
        its.held = true
        try await stage.press("start-workspace")
        try await stage.until("It does not say what it does") {
            stage.label("start-workspace") == String(localized: "Turning…") && !stage.takes("start-workspace")
        }
        XCTAssertFalse(stage.takes("new-workspace-kind-project"))
        try await stage.until("It was not asked once") { stage.computer.asked("turn").count == 1 }
        its.held = false
        stage.computer.release()
        try await stage.until("Its page is still there") { !stage.has("turn-into-project") }
        XCTAssertTrue(fleet.openPages.isEmpty && stage.host.selected == 1)
        XCTAssertEqual(its.project, "/Users/ada/Developer/walks")
    }

    func testWhatItMadeAndANewFolderStandInItsCard() async throws {
        let its = Its()
        its.made = "/Users/ada/Developer/photo-names"
        let stage = try await stage(its)
        defer { stage.close() }
        stage.fleet.turn(1, on: stage.host)
        try await stage.until("Its folder is not offered") { stage.has("new-workspace-own") }
        XCTAssertTrue(stage.label("new-workspace-own")?.contains("photo-names") == true)
        XCTAssertTrue(try XCTUnwrap(control("new-workspace-own", stage)).accessibilityTraits.contains(.selected))
        XCTAssertEqual(stage.label("start-workspace"), String(localized: "Turn into Project"))
        // Nothing is to be written, so no keyboard comes up.
        XCTAssertTrue(stage.fields.allSatisfy { !$0.isFirstResponder })

        try await stage.press("new-workspace-fresh")
        let name = try await stage.field(String(localized: "Project Name"))
        try await stage.until("The keyboard is not in the name") { name.isFirstResponder }
        XCTAssertEqual(stage.label("start-workspace"), String(localized: "Name It"))
        // Grey is no end: it leads to the name.
        XCTAssertTrue(stage.takes("start-workspace"))
        try await stage.press("new-workspace-own")
        try await stage.until("It did not go back to what it made") {
            stage.label("start-workspace") == String(localized: "Turn into Project")
        }
        XCTAssertTrue(stage.computer.asked("turn").isEmpty)
    }

    /// At the largest letters the ways are a menu, and what is pressed keeps
    /// its name and its place in the window.
    func testAtTheLargestLettersNothingIsCutOff() async throws {
        let its = Its()
        its.made = "/Users/ada/Developer/photo-names"
        let stage = try await stage(its)
        defer { stage.close() }
        stage.type(.accessibilityExtraExtraExtraLarge)
        stage.fleet.turn(1, on: stage.host)
        try await stage.until("The page is not there") { stage.has("new-workspace-own") }
        XCTAssertTrue(stage.has("new-workspace-kind") && !stage.has("new-workspace-kind-new"))
        let window = try XCTUnwrap(stage.scene?.keyWindow).bounds
        for id in [
            "new-workspace-kind", "new-workspace-name", "new-workspace-own", "new-workspace-fresh", "start-workspace",
        ] {
            let frame = try XCTUnwrap(stage.frame(id), id)
            XCTAssertTrue(frame.minX >= 0 && frame.maxX <= window.width, "\(id) \(frame)")
        }
        let button = try XCTUnwrap(stage.frame("start-workspace"))
        XCTAssertLessThanOrEqual(button.maxY, window.height)
        XCTAssertEqual(stage.label("start-workspace"), String(localized: "Turn into Project"))
    }
}
