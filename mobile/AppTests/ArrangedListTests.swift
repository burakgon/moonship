import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// The list as a person arranged it, from any device: what stands first, what
/// was archived, the order and the groups, made of what the computer tells.
/// The window makes the same of it (`sidebar/list.rs`, `sidebar/list/bands.rs`).
@MainActor @Suite struct TheArrangedList {
    /// A workspace as the computer lists it: the project's own folder, or
    /// one of its works.
    private func row(_ project: String, _ work: String? = nil, _ terminals: [TerminalID] = [], _ more: String = "") -> String {
        let name = work ?? project
        let folder = work.map { "/ws/" + $0.replacingOccurrences(of: " ", with: "-") } ?? "/code/" + project
        return #"""
            {"id":"id-\#(name)","root":"/code/\#(project)","project":"\#(project)","name":"\#(name)","folder":"\#(folder)",
            "branch":"main","git":true,"deletable":\#(work != nil),"terminals":\#(terminals)\#(more.isEmpty ? "" : "," + more)}
            """#
    }

    /// Orbit with a task, Atlas, Lumen with two agents, and Kite: each agent
    /// at rest but those in `states`.
    private func computer(
        _ rows: [String], _ more: String = "", states: [TerminalID: String] = [:], pins: Set<TerminalID> = []
    ) throws -> ListComputer {
        let catalog = try ProjectCatalog(
            reading: Data(#"{"version":1,"agents":[],\#(more)"workspaces":[\#(rows.joined(separator: ","))]}"#.utf8))
        var layout = Sidebar()
        var facts = [TerminalID: Facts]()
        for id in catalog.workspaces.flatMap(\.terminals).sorted() {
            layout.rows.append(.terminal(id))
            var one = Facts(id: id)
            (one.program, one.app, one.status, one.title) = ("claude", "claude-code", states[id] ?? "idle", "Agent \(id)")
            facts[id] = one
        }
        layout.pins = pins
        let positions = Dictionary(uniqueKeysWithValues: layout.ordered.enumerated().map { ($1, $0) })
        return ListComputer(
            rows: catalog.workspaces.map { Projects.row($0, positions: positions) }, facts: facts, layout: layout)
    }

    private var four: [String] {
        [row("orbit", nil, [1]), row("orbit", "Flaky test", [2]), row("atlas", nil, [3]), row("lumen", nil, [4, 5]), row("kite", nil, [6])]
    }

    /// The headings and rows from the top down: a project by its name, a
    /// task as `w:`, an agent by its number, and the line of what is away.
    private func stands(_ page: ListPage) -> String {
        page.rows.map { row in
            let entry = page.entries[row.entry]
            return switch row.kind {
            case .project: entry.project
            case .task: "w:" + entry.name.replacingOccurrences(of: " ", with: "_")
            case .agent(let n): "a\(entry.agents[n].id)"
            case .helper(let n): "h\(entry.helpers[n].id)"
            case .away(let put, let count): "\(put):\(count)"
            }
        }.joined(separator: " ")
    }

    @Test func aPinnedProjectStandsBeforeTheOthersAndOneWithAPinnedTerminalAfterIt() throws {
        #expect(stands(ListPage(try computer(four).entries())) == "orbit a1 w:Flaky_test atlas a3 lumen a4 a5 kite a6")
        var rows = four
        rows[3] = row("lumen", nil, [4, 5], #""pinned":true"#)
        #expect(stands(ListPage(try computer(rows).entries())) == "lumen a4 a5 orbit a1 w:Flaky_test atlas a3 kite a6")
        // Two pinned ones stand as the list has them, before the one that a
        // pinned Terminal lifts.
        rows[2] = row("atlas", nil, [3], #""pinned":true"#)
        #expect(
            stands(ListPage(try computer(rows, pins: [6]).entries())) == "atlas a3 lumen a4 a5 kite a6 orbit a1 w:Flaky_test")
        // What a computer writes there that is no yes or no is none, and never the end of the list.
        rows = four
        rows[3] = row("lumen", nil, [4, 5], #""pinned":"yes","archived":1,"added":"soon""#)
        #expect(stands(ListPage(try computer(rows).entries())) == "orbit a1 w:Flaky_test atlas a3 lumen a4 a5 kite a6")
    }

    @Test func anArchivedProjectLeavesTheListForOneLineAtItsEnd() throws {
        var rows = four
        rows[0] = row("orbit", nil, [1], #""archived":true"#)
        rows[1] = row("orbit", "Flaky test", [2], #""archived":true"#)
        rows[3] = row("lumen", nil, [4, 5], #""pinned":true,"archived":true"#)
        let entries = try computer(rows, states: [2: "blocked"]).entries()
        #expect(stands(ListPage(entries, computer: "Studio")) == "atlas a3 kite a6 archived:2")
        // Opened, they stand under it, and a folded one stays folded.
        let line = ListPage.archivedLine("Studio")
        let shown = ListPage(entries, computer: "Studio", opened: [line])
        #expect(stands(shown) == "atlas a3 kite a6 archived:2 lumen a4 a5 orbit a1 w:Flaky_test")
        #expect(shown.rows.filter { $0.away == .archived }.count == 4)
        #expect(
            stands(ListPage(entries, folded: ["/code/orbit"], computer: "Studio", opened: [line]))
                == "atlas a3 kite a6 archived:2 lumen a4 a5 orbit")
        // What asks for the person's eye alone, or shows what works, has none of them; the filter for
        // what was archived has all that is in them.
        #expect(stands(ListPage(entries, computer: "Studio", opened: [line], filter: .needsYou)) == "")
        #expect(stands(ListPage(entries, computer: "Studio", filter: .archived)) == "lumen a4 a5 orbit a1 w:Flaky_test")
        // What is typed finds them, as it finds all that was put away.
        #expect(stands(ListPage(entries, search: CommandSearch("flaky"), computer: "Studio")) == "orbit w:Flaky_test")
        // One that has none has no line.
        #expect(!stands(ListPage(try computer(four).entries(), opened: [ListPage.archivedLine("")])).contains("archived"))
    }

    /// A project keeps the colour its name gives it wherever it is put in the list.
    @Test func aProjectThatIsMovedKeepsItsColour() throws {
        func hues(_ rows: [String]) throws -> [String: Int] {
            Dictionary(try computer(rows).entries().map { ($0.project, $0.hue) }, uniquingKeysWith: { a, _ in a })
        }
        // Two that would have the same colour: the one added first has it.
        let names = ["orbit", "orbit2", "moonship", "api-server", "web", "docs", "infra", "mobile", "cli"]
        let before = try hues(names.map { row($0) })
        let moved = names.enumerated().reversed().map { row($0.element, nil, [], #""added":\#($0.offset)"#) }
        #expect(try hues(moved) == before)
        // Listed as they were added, a computer of before tells no more than that.
        #expect(try hues(names.reversed().map { row($0) }) != before)
    }

    @Test func aProjectIsPinnedOrArchivedOnItsComputerForEveryDevice() async throws {
        var answer = #"{"version":1}"#
        let computer = try await ScriptedComputer(["settings": { _ in answer }])
        defer { computer.stop() }
        let marking = ListMarking()
        let lists = computer.asked("list").count
        marking.flag(computer.host, "/shop", .archived, true, done: "Archived.")
        try await computer.until { marking.said != nil && computer.asked("list").count > lists }
        #expect(marking.said?.words == "Archived." && computer.asked("settings") == [["settings", "/shop", "archived", "on"]])
        // Undo takes it back, and says nothing more.
        marking.said?.undo?()
        try await computer.until { computer.asked("settings").last == ["settings", "/shop", "archived", "off"] }
        #expect(marking.said == nil)
        // What the list shows by itself is not said; why it was not done is.
        marking.flag(computer.host, "/shop", .pinned, true)
        try await computer.until { computer.asked("settings").last == ["settings", "/shop", "pinned", "on"] }
        answer = "This project is not in Moonship. Refresh Projects."
        marking.flag(computer.host, "/shop", .pinned, false)
        try await computer.until { marking.said != nil }
        #expect(marking.said?.words == answer && marking.said?.undo == nil)
    }
}
