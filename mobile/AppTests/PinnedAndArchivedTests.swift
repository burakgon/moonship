import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// What a person does to a project for every device: it stands on top of the
/// list, or out of it, made of what the computer tells. The window makes the
/// same of it (`sidebar/list.rs`).
@MainActor @Suite struct WhatIsPinnedOrArchived {
    private static let clock: UInt64 = 1_800_000_000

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
    /// at rest but those in `states`, and written to a minute after the next.
    private func computer(
        _ rows: [String], states: [TerminalID: String] = [:], pins: Set<TerminalID> = []
    ) throws -> ListComputer {
        let catalog = try ProjectCatalog(
            reading: Data(#"{"version":1,"agents":[],"workspaces":[\#(rows.joined(separator: ","))]}"#.utf8))
        var layout = Sidebar()
        var facts = [TerminalID: Facts]()
        var wrote = [MarkedRow: Wrote]()
        for id in catalog.workspaces.flatMap(\.terminals).sorted() {
            layout.rows.append(.terminal(id))
            var one = Facts(id: id)
            (one.program, one.app, one.status, one.title) = ("claude", "claude-code", states[id] ?? "idle", "Agent \(id)")
            facts[id] = one
            let time = Self.clock - 60 * UInt64(id)
            wrote[.terminal(id)] = Wrote(wrote: time, looked: time)
        }
        layout.pins = pins
        var list = ListState()
        list.wrote = WroteTimes(rows: wrote, projects: [:])
        layout.list = list
        let positions = Dictionary(uniqueKeysWithValues: layout.ordered.enumerated().map { ($1, $0) })
        return ListComputer(
            rows: catalog.workspaces.map { Projects.row($0, positions: positions) }, facts: facts, layout: layout,
            now: Self.clock)
    }

    private var four: [String] {
        [row("orbit", nil, [1]), row("orbit", "Flaky test", [2]), row("atlas", nil, [3]), row("lumen", nil, [4, 5]), row("kite", nil, [6])]
    }

    /// The headings and rows from the top down: a project by its name, a task
    /// as `w:`, an agent by its number, and the line of what is away.
    private func stands(
        _ computer: ListComputer, shut: [String] = [], put: [TerminalID: PutAway] = [:], search: String = "",
        opened: Set<String> = [], filter: ListShows = .all
    ) -> String {
        let drawers = drawers(computer, put)
        var order = ListOrder()
        _ = order.take(Self.clock, drawers.map { $0.told { time, _ in time } })
        for name in shut { order.shut(ListDrawer.key(Self.id, "/code/" + name)) }
        let page = ListPage(
            drawers, order.take(Self.clock, drawers.map { $0.told { time, _ in time } }), search: CommandSearch(search),
            opened: opened, filter: filter)
        return page.rows.map { row in
            switch row.kind {
            case .project: page.drawers[row.drawer].name
            case .task: "w:\(ListPage.terminal(of: row, page.drawers[row.drawer].entries[row.entry]) ?? 0)"
            case .agent, .helper: "a\(ListPage.terminal(of: row, page.drawers[row.drawer].entries[row.entry]) ?? 0)"
            case .away(let put, let count): "\(put):\(count)"
            default: "\(row.kind)"
            }
        }.joined(separator: " ")
    }
    private static let id = UUID()

    private func drawers(_ computer: ListComputer, _ put: [TerminalID: PutAway]) -> [ListDrawer] {
        computer.drawers(on: Self.id, called: "Studio") { row in put.first { row == .terminal($0.key) }?.value }
    }

    @Test func aPinnedProjectStandsBeforeTheOthersAndAPinnedTabBeforeThoseOfItsProject() throws {
        #expect(stands(try computer(four)) == "orbit a1 w:2 atlas a3 lumen a4 a5 kite a6")
        var rows = four
        rows[3] = row("lumen", nil, [4, 5], #""pinned":true"#)
        #expect(stands(try computer(rows)) == "lumen a4 a5 orbit a1 w:2 atlas a3 kite a6")
        // Two pinned ones stand among them by when the person wrote there,
        // and a tab that is pinned holds its row, and not its project, on top.
        rows[2] = row("atlas", nil, [3], #""pinned":true"#)
        #expect(stands(try computer(rows, pins: [5, 6, 2])) == "atlas a3 lumen a5 a4 orbit w:2 a1 kite a6")
        // What a computer writes there that is no yes or no is none, and never the end of the list.
        rows = four
        rows[3] = row("lumen", nil, [4, 5], #""pinned":"yes","archived":1,"added":"soon""#)
        #expect(stands(try computer(rows)) == "orbit a1 w:2 atlas a3 lumen a4 a5 kite a6")
    }

    /// Nothing else says why one stands over others that were written in later:
    /// a pin after its name does, and after that of nothing else, also where
    /// its computer does not answer. VoiceOver says it right after the name.
    @Test func aPinSaysWhatStandsOnTopBecauseThePersonPutItThere() throws {
        var rows = four
        rows[4] = row("kite", nil, [6], #""pinned":true"#)
        let told = drawers(try computer(rows, pins: [2, 5]), [:])
        let kept = KeptList(told).drawers(
            on: Self.id, called: "Studio", at: Date(timeIntervalSince1970: TimeInterval(Self.clock)))
        let pinned = String(localized: "Pinned")
        for drawers in [told, kept] {
            let page = ListPage(drawers, ListOrder.fresh(drawers, at: Self.clock))
            let names = page.rows.map { row -> String in
                let (drawer, work) = (page.drawers[row.drawer], row.kind.isWork)
                let (name, spoken) = work ? (page.look(row).name, page.look(row).spoken) : (drawer.name, drawer.spoken)
                let pin = work ? page.look(row).pinned : drawer.pinned
                #expect(spoken.hasPrefix(name + ", " + pinned) == pin && spoken.contains(pinned) == pin, "\(spoken)")
                return name + (pin ? "*" : "")
            }
            #expect(
                names == [
                    "kite*", "Agent 6", "orbit", "Agent 2*", "Agent 1", "atlas", "Agent 3", "lumen", "Agent 5*", "Agent 4",
                ])
        }
    }

    @Test func anArchivedProjectLeavesTheListForOneLineAtItsEnd() throws {
        var rows = four
        rows[0] = row("orbit", nil, [1], #""archived":true"#)
        rows[1] = row("orbit", "Flaky test", [2], #""archived":true"#)
        rows[3] = row("lumen", nil, [4, 5], #""pinned":true,"archived":true"#)
        let some = try computer(rows, states: [2: "blocked"])
        #expect(stands(some) == "atlas a3 kite a6 archived:2")
        // Opened, they stand under it, each open or shut as it is anywhere.
        let line: Set = [ListPage.archivedLine]
        #expect(stands(some, opened: line) == "atlas a3 kite a6 archived:2 lumen a4 a5 orbit a1 w:2")
        #expect(stands(some, shut: ["orbit"], opened: line) == "atlas a3 kite a6 archived:2 lumen a4 a5 orbit")
        // What asks for the person's eye alone, or shows what works, has none of them; the filter for
        // what was archived has all that is in them.
        #expect(stands(some, opened: line, filter: .needsYou) == "")
        #expect(stands(some, filter: .archived) == "lumen a4 a5 orbit a1 w:2")
        // One with nothing open in it is there as well: the line counts it.
        rows.append(row("empty", nil, [], #""archived":true"#))
        let all = try computer(rows)
        #expect(stands(all) == "atlas a3 kite a6 archived:3")
        #expect(stands(all, filter: .archived) == "lumen a4 a5 orbit a1 w:2 empty")
        #expect(stands(all, filter: .working) == "")
        // What is typed finds them, as it finds all that was put away.
        #expect(stands(some, search: "agent 2") == "orbit w:2")
        // One that has none has no line.
        #expect(!stands(try computer(four), opened: line).contains("archived"))
    }

    /// What was put away stands at the foot of its project, the one written in
    /// last first, and the project's name leads there only where it has nothing
    /// else.
    @Test func whatWasPutAwayStandsAtTheFootOfItsProject() throws {
        var rows = four
        rows[3] = row("lumen", nil, [5, 4])
        let some = try computer(rows)
        let foot: Set = ["done-" + ListDrawer.key(Self.id, "/code/lumen")]
        #expect(stands(some, put: [4: .done, 5: .done]) == "orbit a1 w:2 atlas a3 lumen done:2 kite a6")
        #expect(stands(some, put: [4: .done, 5: .done], opened: foot) == "orbit a1 w:2 atlas a3 lumen done:2 a4 a5 kite a6")
        #expect(stands(some, put: [4: .snoozed], opened: foot) == "orbit a1 w:2 atlas a3 lumen a5 snoozed:1 kite a6")
        func last(_ put: [TerminalID: PutAway]) -> TerminalID? {
            drawers(some, put).first { $0.name == "lumen" }?.last
        }
        #expect(last([:]) == 4)
        #expect(last([4: .done]) == 5)
        #expect(last([4: .done, 5: .snoozed]) == 4)
    }

    /// What works in the project's own folder is put away and muted each by
    /// itself, also where several were opened as one piece of work, and a branch
    /// with all that is on it. What went as one comes back as one.
    @Test func aConversationInTheProjectsFolderGoesByItselfAndABranchWithAllThatIsOnIt() throws {
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "dev")))
        let shared = #""shared":true"#
        let beside = row("orbit", "Look", [2, 3], shared).replacingOccurrences(of: "/ws/Look", with: "/code/orbit")
        let rows = [row("orbit", nil, [1], shared), beside, row("orbit", "Skip", [4, 5])]
        host.projects.take(
            try ProjectCatalog(
                reading: Data(#"{"version":1,"agents":[],"workspaces":[\#(rows.joined(separator: ","))]}"#.utf8)), on: host)
        for id: TerminalID in 1...5 {
            var facts = Facts(id: id)
            (facts.program, facts.app, facts.status) = ("claude", "claude-code", "idle")
            host.facts[id] = facts
            host.layout.rows.append(.terminal(id))
        }
        host.projects.arrange(on: host)
        /// Each row by what its computer puts away for it, and what it mutes.
        func marks(_ put: [MarkedRow] = [], muted: Set<String> = []) -> [String] {
            var list = ListState()
            var wrote = [MarkedRow: Wrote]()
            for id: TerminalID in 1...5 { wrote[.terminal(id)] = Wrote(wrote: Self.clock - UInt64(id), looked: Self.clock) }
            list.wrote = WroteTimes(rows: wrote)
            for row in put { list.marks[row] = RowMark(put: .done, at: Self.clock, why: .person) }
            list.muted = muted
            host.layout.list = list
            let drawers = host.listing.drawers(on: Self.id, called: "Studio") { host.putAway($0) }
            var order = ListOrder()
            let foot = "done-" + ListDrawer.key(Self.id, "/code/orbit")
            let page = ListPage(drawers, order.take(Self.clock, drawers.map { $0.told { time, _ in time } }), opened: [foot])
            return page.rows.filter(\.kind.isWork).map { row in
                let entry = page.drawers[row.drawer].entries[row.entry]
                let (put, mute) = (host.marked(row, entry)?.word ?? "none", host.muted(row, entry)?.word ?? "none")
                return put == mute ? put : put + "/" + mute
            }
        }
        #expect(marks() == ["1", "2", "3", "id-Skip", "none", "none"])
        #expect(marks([.terminal(2)], muted: ["2"]) == ["1", "3", "id-Skip", "none", "none", "2"])
        #expect(marks([.workspace("id-Look")]) == ["1", "id-Skip", "none", "none", "id-Look/2", "id-Look/3"])
        #expect(marks(muted: ["id-Look"]) == ["1", "2/id-Look", "3/id-Look", "id-Skip", "none", "none"])
    }

    /// A project's name leads back to the conversation in front there, where
    /// nobody wrote in any: its computer tells no more often than once a minute
    /// that one was looked at. One that was written in later goes before it.
    @Test func aProjectsNameLeadsBackToWhatIsInFront() throws {
        func last(front: TerminalID, wrote: Bool) throws -> TerminalID? {
            var all = try computer([row("lumen", nil, [4, 5]), row("lumen", "Flaky test", [6, 7])])
            let rows = try #require(all.layout.list?.wrote?.rows)
            if !wrote {
                all.layout.list?.wrote = WroteTimes(
                    rows: rows.mapValues { Wrote(wrote: 0, looked: $0.looked) }, projects: [:])
            }
            all.selected = front
            for row in all.rows where row.terminals.contains(front) { all.last[row.id] = front }
            return drawers(all, [:]).first?.last
        }
        #expect(try [4, 5, 6, 7].map { try last(front: $0, wrote: false) } == [4, 5, 6, 7])
        #expect(try [4, 5, 6, 7].map { try last(front: $0, wrote: true) } == [4, 4, 4, 4])
    }

    /// A project keeps the colour its name gives it wherever the computer lists it.
    @Test func aProjectListedElsewhereKeepsItsColour() throws {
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
