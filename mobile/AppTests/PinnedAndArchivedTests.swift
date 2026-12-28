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

    /// One that works beside others in the project's own folder.
    private func beside(_ work: String, _ terminals: [TerminalID] = []) -> String {
        row("lumen", work, terminals, #""shared":true"#).replacingOccurrences(
            of: "/ws/" + work.replacingOccurrences(of: " ", with: "-"), with: "/code/lumen")
    }

    private func named(_ work: String) -> MarkedRow { .workspace("id-" + work) }

    /// Work in the project's own folder has a row for as long as something is
    /// open in it: closed, it is nowhere, also where it was put away before, and
    /// no list that is kept has it. A branch stays, for its files are there.
    @Test func whatWasClosedInTheProjectsFolderIsNowhere() throws {
        /// The names of the rows in their order, with what the line over those
        /// that are done counts.
        func shown(
            _ rows: [String], done: [String] = [], search: String = "", kept: Bool = false
        ) throws -> [String] {
            let put = Set(done.map(named))
            var drawers = try computer(rows).drawers(on: Self.id, called: "Studio") { put.contains($0) ? .done : nil }
            if kept {
                let date = Date(timeIntervalSince1970: TimeInterval(Self.clock))
                drawers = KeptList(drawers).drawers(on: Self.id, called: "Studio", at: date)
            }
            let page = ListPage(
                drawers, ListOrder.fresh(drawers, at: Self.clock), search: CommandSearch(search),
                opened: ["done-" + ListDrawer.key(Self.id, "/code/lumen")])
            return page.rows.map { row in
                if case .away(_, let count) = row.kind { return "\(count) done" }
                return row.kind.isWork ? page.look(row).name : page.drawers[row.drawer].name
            }
        }
        let own = row("lumen", nil, [4], #""shared":true"#)
        let closed = [own, beside("Look into it"), row("lumen", "Flaky test")]
        #expect(try shown(closed) == ["lumen", "Agent 4", "Flaky test"])
        #expect(try shown(closed, kept: true) == ["lumen", "Agent 4", "Flaky test"])
        #expect(try shown(closed, done: ["Look into it"]) == ["lumen", "Agent 4", "Flaky test"])
        #expect(
            try shown(closed, done: ["Look into it", "Flaky test"]) == ["lumen", "Agent 4", "1 done", "Flaky test"])
        #expect(try shown(closed, search: "look").isEmpty)
        #expect(try shown(closed, search: "flaky") == ["lumen", "Flaky test"])
        // With a tab in it, it is there.
        let open = [own, beside("Look into it", [5])]
        #expect(try shown(open) == ["lumen", "Agent 4", "Agent 5"])
        #expect(try shown(open, done: ["Look into it"]) == ["lumen", "Agent 4", "1 done", "Agent 5"])
    }

    /// The sign of a project whose drawer is shut leaves out what the person is
    /// through with, as a failure they marked as done, and the Helpers that went
    /// with it, unless one asks them something. So many as it says are in it.
    @Test func theSignOfAShutProjectLeavesOutWhatWasPutAwayUnlessItAsks() throws {
        func sum(_ states: [TerminalID: String], _ put: [TerminalID: PutAway], helper: Bool = false) throws -> ListSum {
            var all = try computer(four, states: states)
            if helper { all.layout.parents[5] = 4 }
            return try #require(drawers(all, put).first { $0.name == "lumen" }).sum
        }
        func wants(_ sum: ListSum) -> TerminalID? { if case .tab(let agent)? = sum.wants { agent.id } else { nil } }

        let failed = try sum([4: "error"], [:])
        #expect(failed.state == .failed && failed.count == 2 && wants(failed) == 4)
        for put in [PutAway.done, .snoozed, .archived] {
            let through = try sum([4: "error"], [4: put])
            #expect(through.state.rests && through.count == 1 && through.wants == nil, "\(put)")
            #expect(try sum([4: "working"], [4: put]).state.rests, "\(put)")
        }
        let asks = try sum([4: "blocked"], [4: .snoozed])
        #expect(asks.state == .waiting && asks.count == 1 && wants(asks) == 4)
        #expect(try sum([4: "blocked"], [4: .archived]).state.rests)
        // Its Helper went with it.
        #expect(try sum([5: "error"], [:], helper: true).state == .failed)
        #expect(try sum([5: "error"], [4: .done], helper: true).state.rests)
        let helper = try sum([5: "blocked"], [4: .done], helper: true)
        #expect(helper.state == .waiting && wants(helper) == 5)
    }

    /// What the work beside the list shows is told by one row: by its own, by
    /// the folded line it was put away under, or by its project's name, which
    /// says it of what was archived there and has no row.
    @Test func whatIsInFrontAndWasPutAwayIsLitByTheLineItIsUnder() throws {
        let all = try computer([
            row("lumen", nil, [4, 5]), row("lumen", "Flaky test", [6, 7]), row("lumen", "Skip"), row("kite", nil, [1]),
        ])
        func lit(
            _ focus: ListFocus, _ put: [MarkedRow: PutAway] = [:], opened: Bool = false, shut: Bool = false
        ) -> String? {
            let drawers = all.drawers(on: Self.id, called: "Studio") { put[$0] }
            let key = ListDrawer.key(Self.id, "/code/lumen")
            var order = ListOrder()
            _ = order.take(Self.clock, drawers.map { $0.told { time, _ in time } })
            if shut { order.shut(key) }
            let page = ListPage(
                drawers, order.take(Self.clock, drawers.map { $0.told { time, _ in time } }),
                opened: opened ? ["done-" + key, "snoozed-" + key] : [])
            guard let row = page.lit(focus).flatMap({ id in page.rows.first { $0.id == id } }) else { return nil }
            if case .away(let put, let count) = row.kind { return "\(put) \(count)" }
            return row.kind.isWork ? page.look(row).name : page.drawers[row.drawer].name
        }
        func tab(_ id: TerminalID) -> ListFocus { .tab(Self.id, id) }
        #expect(lit(tab(4)) == "Agent 4")
        for put in [PutAway.done, .snoozed] {
            #expect(lit(tab(4), [.terminal(4): put]) == "\(put) 1")
            #expect(lit(tab(5), [.terminal(4): put]) == "Agent 5")
            #expect(lit(tab(4), [.terminal(4): put], opened: true) == "Agent 4")
            #expect(lit(tab(4), [.terminal(4): put], shut: true) == "lumen")
            // A branch goes with all that is on it, also with its page.
            #expect(lit(tab(7), [named("Flaky test"): put]) == "\(put) 1")
        }
        #expect(lit(tab(4), [.terminal(4): .archived]) == "lumen")
        let skip = try #require(all.rows.compactMap(\.workspace).first { $0.name == "Skip" }?.id)
        let page = ListFocus.page(Self.id, root: "/code/lumen", work: skip)
        #expect(lit(page) == "Skip")
        #expect(lit(page, [named("Skip"): .done]) == "done 1")
        #expect(lit(tab(1), [named("Skip"): .done]) == "Agent 1")
    }

    /// A project stands by when they last wrote in it as its computer tells it.
    /// Only what they asked for on this phone lifts it before that one knows, and
    /// by the same time for as long as it is on its way.
    @Test func whatIsOnItsWayLiftsItsProjectAtOnce() throws {
        let source = try ProjectCatalog(
            reading: Data(#"{"version":1,"agents":[],"workspaces":[\#(row("kite", nil, [6]))]}"#.utf8)
        ).workspaces[0]
        let start = Starting(
            StartOrder(computer: Self.id, source: source, ask: StartAsk(), agent: "claude", place: .main, tasks: true))
        func list(_ starts: [Starting], after: UInt64 = 0) throws -> ListComputer {
            var all = try computer(four)
            let rows = try #require(all.layout.list?.wrote?.rows)
            func wrote(_ id: TerminalID) -> Wrote { rows[.terminal(id)] ?? Wrote(wrote: 0, looked: 0) }
            // An agent began the first one in Lumen a while after they wrote there.
            all.layout.list?.wrote?.projects = [
                "/code/orbit": wrote(1), "/code/atlas": wrote(3), "/code/lumen": wrote(5), "/code/kite": wrote(6),
            ]
            (all.starts, all.now) = (starts, Self.clock + after)
            all.ahead = TimeInterval(Self.clock) - start.began.timeIntervalSince1970
            return all
        }
        #expect(stands(try list([])) == "orbit a1 w:2 atlas a3 lumen a4 a5 kite a6")
        #expect(stands(try list([start])) == "kite w:0 a6 orbit a1 w:2 atlas a3 lumen a4 a5")
        let times = try [UInt64(0), 1, 30].map {
            try drawers(list([start], after: $0), [:]).first { $0.name == "kite" }?.time
        }
        #expect(times == Array(repeating: Wrote(wrote: Self.clock, looked: Self.clock), count: 3))
        let lumen = try #require(drawers(try list([]), [:]).first { $0.name == "lumen" })
        #expect(lumen.time.wrote == Self.clock - 300 && lumen.last == 5)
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
        // From its own page a conversation goes by the same row. One of several on a branch has none:
        // the others would go with it.
        func pages(_ put: [MarkedRow] = []) -> [String] {
            _ = marks(put)
            return (1...5).map { host.row(of: $0)?.word ?? "none" }
        }
        #expect(pages() == ["1", "2", "3", "none", "none"])
        #expect(pages([.workspace("id-Look")]) == ["1", "id-Look", "id-Look", "none", "none"])
        // Alone there it is the branch's row; one that another opened has its opener's.
        host.facts[5] = nil
        #expect(pages() == ["1", "2", "3", "id-Skip", "id-Skip"])
        host.layout.parents[3] = 2
        #expect(host.row(of: 3) == nil)
        host.layout.list = nil
        #expect(host.row(of: 1) == nil)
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
