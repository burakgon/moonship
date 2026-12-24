import Foundation
import MoonshipBridge
import SwiftUI
import Testing
import XCTest

@testable import Moonship

/// What the question names before a project is taken out of Moonship.
@MainActor @Suite struct RemovalWords {
    /// orbit, with a branch's workspace beside it and what is `more`, on a computer of three tabs and more.
    private func computer(_ more: (String, String, String, String)...) throws -> Computer {
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "host.invalid", user: "test")))
        let rows = ([("o", "orbit", "/orbit", "1,2,3"), ("f", "Fix login", "/w/fix", "4,5,6,7")] + more).map {
            #"{"id":"\#($0.0)","root":"/orbit","project":"orbit","name":"\#($0.1)","folder":"\#($0.2)","branch":"main","terminals":[\#($0.3)],"git":true,"shared":\#(!more.isEmpty)}"#
        }
        host.projects.take(
            try ProjectCatalog(
                reading: Data(
                    #"{"version":1,"actions":true,"workspaces":[\#(rows.joined(separator: ","))],"agents":[]}"#.utf8)),
            on: host)
        for (id, name) in [
            (1, "zsh"), (2, "Fix login"), (3, "npm run dev"), (4, "Codex"), (5, "Pi"), (6, "top"), (7, "vim"),
        ] {
            var facts = Facts(id: TerminalID(id))
            facts.name = name
            host.facts[TerminalID(id)] = facts
        }
        return host
    }

    private func said(_ removal: ProjectRemoval, on host: Computer) -> String {
        removal.lines(on: host, called: "studio").joined(separator: "\n")
    }

    @Test func itNamesWhatClosesWhatGoesAndWhatStays() throws {
        let host = try computer()
        let two = String(localized: "\("orbit") and \("Fix login")")
        #expect(
            said(ProjectRemoval(root: "/orbit", key: "k", rows: ["o"], tabs: [1]), on: host)
                == [
                    String(localized: "Its tab closes: \("zsh")."), String(localized: "Its row leaves the list."),
                    String(localized: "The folder and everything in it stay where they are."),
                ].joined(separator: "\n"))
        #expect(
            said(
                ProjectRemoval(
                    root: "/orbit", key: "k", rows: ["o", "f"], tabs: [1, 2, 3],
                    settings: ["new-work", "copied", "variables", "cleanup", "name-and-mark"], variables: 3), on: host)
                == [
                    String(
                        localized: "\(3) tabs close: \(String(localized: "\("zsh, Fix login") and \("npm run dev")"))."),
                    String(localized: "\(2) rows leave the list: \(two)."),
                    String(
                        localized:
                            "Its settings here go: \([String(localized: "New Work"), String(localized: "Copied Files"), String(localized: "\(3) variables"), String(localized: "Cleanup"), String(localized: "Name and Mark")].joined(separator: ", "))."
                    ),
                    String(localized: "Its folders and everything in them stay where they are."),
                ].joined(separator: "\n"))
        // Four names at most.
        let many = said(
            ProjectRemoval(root: "/orbit", key: "k", rows: ["o", "f"], tabs: [1, 2, 3, 4, 5, 6, 7]), on: host)
        let names = String(localized: "\("zsh, Fix login, npm run dev, Codex") and \(3) more")
        #expect(many.hasPrefix(String(localized: "\(7) tabs close: \(names).")))
        let one = said(
            ProjectRemoval(root: "/orbit", key: "k", rows: ["o"], settings: ["variables"], variables: 1), on: host)
        #expect(one.contains(String(localized: "Its settings here go: \(String(localized: "1 variable")).")))
        // What only a newer computer knows is no word for a person.
        let newer = said(ProjectRemoval(root: "/orbit", key: "k", rows: ["o"], settings: ["fleet-rules"]), on: host)
        #expect(newer.contains(String(localized: "Its settings here go.")) && !newer.contains("fleet"))
    }

    /// More work in the project's own folder goes by the name it was given,
    /// and its folder is the one that stays.
    @Test func eachRowInTheProjectsFolderGoesByItsOwnName() throws {
        let host = try computer(("r", "Read the log", "/orbit", ""))
        let lines = ProjectRemoval(root: "/orbit", key: "k", rows: ["o", "r"]).lines(on: host, called: "studio")
        let two = String(localized: "\("orbit") and \("Read the log")")
        #expect(
            lines == [
                String(localized: "\(2) rows leave the list: \(two)."),
                String(localized: "The folder and everything in it stay where they are."),
            ])
    }

    @Test func whoStillWorksAndWhatWasNotSentStandFirst() throws {
        let host = try computer()
        host.terminals[1] = Terminal(id: 1, host: host)
        host.terminals[1]?.draft = "ls"
        var facts = Facts(id: 4)
        (facts.name, facts.program, facts.app, facts.status) = ("Codex", "codex", "codex", "working")
        host.facts[4] = facts
        try #require(host.state(of: 4) == .working)
        var removal = ProjectRemoval(root: "/orbit", key: "k", rows: ["o", "f"], tabs: [1, 4])
        #expect(
            removal.lines(on: host, called: "studio").prefix(2) == [
                String(localized: "What you wrote there and did not send is lost."),
                String(localized: "\("Codex") is still working there."),
            ])
        removal.changed = true
        #expect(
            removal.lines(on: host, called: "studio").first
                == String(localized: "This project changed. Look again at what would go."))
    }

    /// Its own row stands for the project; a branch's beside it is one of its own.
    @Test func theProjectsOwnRowAsksForTheProject() throws {
        let host = try computer()
        let items = host.projects.rows.compactMap(\.workspace)
        #expect(items.map(host.removesProject) == [true, false])
    }

    /// It takes a project out only while nothing is open in it.
    @Test func anOlderComputerSaysOneTrueSentence() throws {
        let host = try computer()
        let open = ProjectRemoval(root: "/orbit", rows: ["o", "f"], tabs: [1, 2, 3])
        #expect(open.waits)
        #expect(
            said(open, on: host) == String(localized: "Close its \(3) tabs first, or update Moonship on \("studio")."))
        #expect(
            said(ProjectRemoval(root: "/orbit", rows: ["o"], tabs: [1]), on: host)
                == String(localized: "Close its tab first, or update Moonship on \("studio")."))
        // What was set for it is not told, and goes all the same.
        let closed = ProjectRemoval(root: "/orbit", rows: ["o"])
        #expect(!closed.waits)
        #expect(said(closed, on: host).contains(String(localized: "Its settings here go.")))
    }
}

/// The question and its one act, asked as a project's row asks.
@MainActor
final class RemovalTests: XCTestCase {
    private struct Row: View {
        let host: Computer
        let say: (String) -> Void
        @State private var asked = true

        var body: some View {
            Text(verbatim: "orbit").modifier(RemovalQuestion(host: host, root: "/shop", asked: $asked, say: say))
        }
    }

    private var said = [String]()
    private var window: UIWindow?

    override func tearDown() async throws {
        window?.isHidden = true
        window = nil
    }

    private func look(_ key: String, _ tabs: String) -> String {
        #"{"version":1,"key":"\#(key)","root":"/shop","workspaces":["\#(ScriptedComputer.id)"],"terminals":[\#(tabs)],"settings":[],"variables":0}"#
    }

    private func ask(_ remove: @escaping ([String]) -> String) async throws -> Stage {
        said = []
        let shop = """
            {"id":"\(ScriptedComputer.id)","root":"/shop","project":"shop","name":"shop","folder":"/shop","branch":"main","terminals":[1],"git":true}
            """
        let stage = try await Stage([
            "list": { _ in #"{"version":1,"actions":true,"workspaces":[\#(shop)],"agents":[]}"# }, "remove": remove,
        ])
        // The row in a window of its own: a sheet under the question would go with it.
        let row = Row(host: stage.host) { [weak self] in self?.said.append($0) }
        let window = UIWindow(windowScene: try XCTUnwrap(stage.scene))
        window.rootViewController = UIHostingController(rootView: row.environment(stage.fleet))
        window.makeKeyAndVisible()
        self.window = window
        return stage
    }

    private func question(_ stage: Stage, not before: UIAlertController? = nil) async throws -> UIAlertController {
        func asked() -> UIAlertController? {
            guard let alert = window?.rootViewController?.presentedViewController as? UIAlertController,
                !alert.isBeingDismissed, alert !== before
            else { return nil }
            return alert
        }
        try await stage.until("Nothing is asked") { asked() != nil }
        return try XCTUnwrap(asked())
    }

    func testItsTabsCloseWithItInOneAct() async throws {
        let stage = try await ask { words in
            words.last == "--look" ? self.look("k1", "1") : #"{"version":1,"removed":1,"closed":1}"#
        }
        defer { stage.close() }
        let question = try await question(stage)
        XCTAssertTrue(try XCTUnwrap(question.message).contains(String(localized: "Its tab closes: \("Build").")))
        try await stage.answer(question, String(localized: "Remove"))
        try await stage.until("It was not removed") { stage.computer.asked("remove").count == 2 }
        XCTAssertEqual(stage.computer.asked("remove"), [["remove", "/shop", "--look"], ["remove", "/shop", "k1"]])
        XCTAssertEqual(said, [])
    }

    func testWhatChangedMeanwhileIsAskedAnew() async throws {
        var looks = 0
        let stage = try await ask { words in
            switch words.last {
            case "--look":
                looks += 1
                return self.look("k\(looks)", looks == 1 ? "1" : "1,7")
            case "k1": return ProjectRemoval.changed
            default: return #"{"version":1,"removed":1,"closed":2}"#
            }
        }
        defer { stage.close() }
        let first = try await question(stage)
        try await stage.answer(first, String(localized: "Remove"))
        let second = try await question(stage, not: first)
        let words = try XCTUnwrap(second.message)
        XCTAssertTrue(words.hasPrefix(String(localized: "This project changed. Look again at what would go.")), words)
        XCTAssertTrue(words.contains("Terminal 7"), words)
        try await stage.answer(second, String(localized: "Remove"))
        try await stage.until("It was not removed") { stage.computer.asked("remove").count == 4 }
        XCTAssertEqual(stage.computer.asked("remove").last, ["remove", "/shop", "k2"])
    }

    func testAnOlderComputerRemovesOnlyWhatIsClosed() async throws {
        let stage = try await ask { $0.last == "--look" ? "Unknown Projects command." : #"{"version":1,"removed":1}"# }
        defer { stage.close() }
        let question = try await question(stage)
        XCTAssertEqual(question.actions.map(\.title), [String(localized: "Cancel")])
        XCTAssertEqual(
            question.message, String(localized: "Close its tab first, or update Moonship on \("Office")."))
    }

    func testARefusalIsSaidWhereItWasAsked() async throws {
        let stage = try await ask {
            $0.last == "--look" ? self.look("k1", "") : "Close the project’s Terminal first: 1 is open."
        }
        defer { stage.close() }
        try await stage.answer(question(stage), String(localized: "Remove"))
        try await stage.until("It does not say why") { !self.said.isEmpty }
        XCTAssertEqual(said, [ProjectWords.busy(1)])
    }
}
