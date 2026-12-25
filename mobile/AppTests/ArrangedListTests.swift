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
            rows: catalog.workspaces.map { Projects.row($0, positions: positions) }, groups: catalog.groups,
            facts: facts, layout: layout)
    }

    /// The groups of a computer, as it tells them: each by its id, which is
    /// its name in small letters, with its projects.
    private func groups(_ told: (name: String, colour: String, projects: [String])...) -> String {
        let all = told.map { group in
            let projects = group.projects.map { #""/code/\#($0)""# }.joined(separator: ",")
            return #"""
                {"id":"\#(group.name.lowercased())","name":"\#(group.name)","color":"\#(group.colour)","projects":[\#(projects)]}
                """#
        }
        return #""projectOrder":true,"groups":[\#(all.joined(separator: ","))],"#
    }

    private var four: [String] {
        [row("orbit", nil, [1]), row("orbit", "Flaky test", [2]), row("atlas", nil, [3]), row("lumen", nil, [4, 5]), row("kite", nil, [6])]
    }

    /// The headings and rows from the top down: a group as `[Work]`, a
    /// project by its name, a task as `w:`, an agent by its number, and the
    /// line of what is away.
    private func stands(_ page: ListPage) -> String {
        page.rows.map { row in
            let entry = page.entries[row.entry]
            return switch row.kind {
            case .group: "[\(row.group?.name ?? "")]"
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
        // One with nothing open in it is there as well: the line counts it.
        rows.append(row("empty", nil, [], #""archived":true"#))
        let all = try computer(rows).entries()
        #expect(stands(ListPage(all, computer: "Studio")) == "atlas a3 kite a6 archived:3")
        #expect(
            stands(ListPage(all, computer: "Studio", filter: .archived)) == "lumen a4 a5 orbit a1 w:Flaky_test empty")
        #expect(stands(ListPage(all, computer: "Studio", filter: .working)) == "")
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

    /// A group's heading stands before its first project, with its others
    /// after it; on top of the list stands what is pinned, by itself.
    @Test func aGroupStandsUnderItsHeading() throws {
        let two = groups(("Work", "blue", ["orbit", "atlas"]), ("Side", "mauve", ["kite"]))
        let page = ListPage(try computer(four, two).entries())
        #expect(stands(page) == "[Work] orbit a1 w:Flaky_test atlas a3 lumen a4 a5 [Side] kite a6")
        // The heading's project stands right under it, the next one apart.
        #expect(page.rows.filter { $0.kind == .project }.map(\.close) == [true, false, false, true])
        // A line ends the group over the one in none that comes after it.
        #expect(page.rows.filter { $0.kind == .project }.map(\.endsGroup) == [false, false, true, false])
        #expect(page.entries.map { $0.group?.colour } == ["blue", "blue", "blue", nil, nil])
        // What is pinned is without a heading while it is, and back under it then.
        var rows = four
        rows[2] = row("atlas", nil, [3], #""pinned":true"#)
        #expect(
            stands(ListPage(try computer(rows, two, pins: [6]).entries()))
                == "atlas a3 kite a6 [Work] orbit a1 w:Flaky_test lumen a4 a5")
        // One of which nothing is shown has no heading: all archived, or left out by the filter.
        rows = four
        rows[4] = row("kite", nil, [6], #""archived":true"#)
        #expect(
            stands(ListPage(try computer(rows, two).entries()))
                == "[Work] orbit a1 w:Flaky_test atlas a3 lumen a4 a5 archived:1")
        #expect(
            stands(ListPage(try computer(four, two, states: [3: "blocked"]).entries(), filter: .needsYou)) == "[Work] atlas a3")
        // What is typed finds a group's projects by its name, and says no headings of groups.
        #expect(stands(ListPage(try computer(four, two).entries(), search: CommandSearch("side"))) == "kite a6")
    }

    /// What a computer tells that cannot be: a folder no row has, a project in
    /// two groups, a group of none, and one that does not read.
    @Test func groupsAreReadAsFarAsTheyCanBe() throws {
        let odd = #"""
            "projectOrder":true,"groups":[7,{"id":"a","name":"A","color":"red","projects":["/code/gone","/code/atlas",3]},
            {"id":"b","name":"B","projects":["/code/atlas","/code/lumen"]},{"id":"c","name":"C","color":"","projects":["/code/gone"]},
            {"id":"b","name":"Again","color":"","projects":["/code/kite"]},{"id":"","name":"D","color":"","projects":["/code/kite"]}],
            """#
        let read = try computer(four, odd)
        #expect(read.groups.map(\.name) == ["A", "B"] && read.groups.map(\.projects) == [["/code/atlas"], ["/code/lumen"]])
        #expect(stands(ListPage(read.entries())) == "orbit a1 w:Flaky_test [A] atlas a3 [B] lumen a4 a5 kite a6")
        // Without the word for the order there are none, whatever stands there.
        #expect(try computer(four, odd.replacingOccurrences(of: "true", with: "1")).groups.isEmpty)
    }

    /// Folded, a group keeps in sight what needs the person, under its
    /// project, and its heading tells of all that is in it.
    @Test func aFoldedGroupKeepsInSightWhatNeedsThePerson() throws {
        let one = groups(("Work", "blue", ["orbit", "atlas", "lumen"]))
        let states: [TerminalID: String] = [1: "working", 2: "blocked", 5: "blocked"]
        let entries = try computer(four, one, states: states).entries()
        let page = ListPage(entries, folded: ["work"])
        #expect(stands(page) == "[Work] orbit w:Flaky_test lumen a5 kite a6")
        #expect(page.rows.filter { $0.kind == .project }.map(\.close) == [true, false, false])
        #expect(page.rows.filter { $0.kind == .project }.map(\.endsGroup) == [false, false, true])
        // With nothing of it in sight its heading alone stands over the next.
        #expect(!ListPage(try computer(four, one).entries(), folded: ["work"]).rows.contains(where: \.endsGroup))
        let sum = page.sum(of: try #require(page.entries[0].group))
        #expect(sum.agents == 5 && sum.state == .waiting)
        if case .tab(let id, _)? = sum.wants { #expect(id == 2) } else { Issue.record("No way to the one that waits") }
        // A project folded in it stays folded: its heading has the sign.
        #expect(stands(ListPage(entries, folded: ["work", "/code/orbit"])) == "[Work] orbit lumen a5 kite a6")
        // With nothing to ask, the heading stands alone.
        let quiet = ListPage(try computer(four, one).entries(), folded: ["work"])
        #expect(stands(quiet) == "[Work] kite a6")
        // What stands on top, or was archived, is not told by the heading under which it does not stand.
        var rows = four
        rows[2] = row("atlas", nil, [3], #""pinned":true"#)
        rows[3] = row("lumen", nil, [4, 5], #""archived":true"#)
        let few = ListPage(try computer(rows, one, states: states).entries(), folded: ["work"])
        #expect(stands(few) == "atlas a3 [Work] orbit w:Flaky_test kite a6 archived:1")
        #expect(few.sum(of: try #require(few.entries.first { $0.project == "orbit" }?.group)).agents == 2)
    }

    /// A folded heading counts nobody who was archived: its group or project
    /// opened has no row of them.
    @Test func aFoldedHeadingCountsNobodyWhoWasArchived() throws {
        let one = groups(("Work", "blue", ["orbit", "lumen"]))
        let entries = try computer(four, one, states: [2: "working", 5: "working"]).entries()
        let group = try #require(entries.first { $0.project == "orbit" }?.group)
        func told(_ away: (MarkedRow) -> Bool, filter: ListShows = .all) -> (group: ListSum, lumen: ListSum) {
            let page = ListPage(
                entries, folded: ["work", "/code/lumen"], put: { away($0) ? .archived : nil }, filter: filter)
            return (page.sum(of: group), page.sum(entries.firstIndex { $0.project == "lumen" } ?? 0))
        }
        func work(_ row: MarkedRow) -> Bool { if case .workspace = row { true } else { false } }
        func both(_ row: MarkedRow) -> Bool { work(row) || row == .terminal(5) }
        let all = told { _ in false }
        #expect(all.group.agents == 4 && all.group.state == .working && all.lumen.agents == 2)
        #expect(told(work).group.agents == 3 && told(work).group.state == .working)
        // An agent in a project's own folder is a row of its own.
        let few = told(both)
        #expect(few.group.agents == 2 && few.group.state == .quiet)
        #expect(few.lumen.agents == 1 && few.lumen.state == .quiet)
        // Where the list shows what was archived, all of it counts.
        #expect(told(both, filter: .archived).group.agents == 4)
    }

    /// A group was let go beside a project, and before the computer has answered another
    /// device put that one into it: the list stays as the computer tells it. A project of
    /// a group still comes to stand beside that.
    @Test func aGroupStaysWhereWhatItWasPutBesideIsInItNow() throws {
        let page = ListPage(try computer(four, groups(("Work", "blue", ["orbit", "atlas"]))).entries())
        #expect(stands(page) == "[Work] orbit a1 w:Flaky_test atlas a3 lumen a4 a5 kite a6")
        for landing in [ListLanding.before(.project("/code/atlas")), .after(.project("/code/atlas"))] {
            #expect(stands(page.moved(.group("work"), to: landing)) == stands(page))
        }
        let out = page.moved(.project("/code/atlas"), to: .before(.group("work")))
        #expect(stands(out) == "atlas a3 [Work] orbit a1 w:Flaky_test lumen a4 a5 kite a6")
    }

    /// What each thing is moved past: what stands beside it, as the list
    /// shows it.
    @Test func aThingMovesAmongWhatStandsBesideIt() throws {
        let two = groups(("Work", "blue", ["orbit", "atlas"]), ("Side", "", ["kite"]))
        func steps(_ thing: ListThing, _ page: ListPage) -> [String?] {
            let steps = page.steps(of: thing)
            return [steps.up?.word, steps.down?.word]
        }
        let more = four + [row("web", nil, [7]), row("web", "One", [8]), row("web", "Two", [9]), row("web", "Three", [10])]
        let page = ListPage(try computer(more, two).entries())
        #expect(stands(page).hasPrefix("[Work] orbit a1 w:Flaky_test atlas a3 lumen a4 a5 [Side] kite a6 web a7"))
        // In a group, among its projects; else over a whole group, never into it.
        #expect(steps(.project("/code/orbit"), page) == [nil, "/code/atlas"])
        #expect(steps(.project("/code/atlas"), page) == ["/code/orbit", nil])
        #expect(steps(.project("/code/kite"), page) == [nil, nil])
        #expect(steps(.project("/code/lumen"), page) == ["work", "side"])
        #expect(steps(.project("/code/web"), page) == ["side", nil])
        #expect(steps(.group("work"), page) == [nil, "/code/lumen"])
        #expect(steps(.group("side"), page) == ["/code/lumen", "/code/web"])
        // A task among those of its project, the project's own folder never.
        #expect(steps(.workspace("id-One"), page) == [nil, "id-Two"])
        #expect(steps(.workspace("id-Two"), page) == ["id-One", "id-Three"])
        #expect(steps(.workspace("id-web"), page) == [nil, nil])
        #expect(steps(.workspace("id-Flaky test"), page) == [nil, nil])
        // An agent among those of its folder, and nothing where it is alone.
        #expect(steps(.agent(4), page) == [nil, "5"] && steps(.agent(5), page) == ["4", nil])
        #expect(steps(.agent(1), page) == [nil, nil] && steps(.agent(2), page) == [nil, nil])
        #expect(steps(.project("/code/gone"), page) == [nil, nil])
        // Folded, a group moves as before, and nothing in it does.
        let folded = ListPage(try computer(more, two, states: [3: "blocked"]).entries(), folded: ["work"])
        #expect(stands(folded).hasPrefix("[Work] atlas a3 lumen"))
        #expect(steps(.group("work"), folded) == [nil, "/code/lumen"])
        #expect(steps(.project("/code/atlas"), folded) == [nil, nil])
        // Where less than all is shown, nothing moves.
        #expect(steps(.group("side"), ListPage(try computer(more, two).entries(), filter: .working)) == [nil, nil])
        #expect(
            steps(.project("/code/web"), ListPage(try computer(more, two).entries(), search: CommandSearch("web"))) == [nil, nil])
    }

    @Test func whatIsPinnedMovesAmongThePinned() throws {
        let one = groups(("Work", "blue", ["orbit", "atlas"]))
        var rows = four + [row("web", nil, [7])]
        for (at, name) in [(2, "atlas"), (3, "lumen"), (4, "kite")] {
            rows[at] = row(name, nil, [TerminalID(at + 10)], #""pinned":true"#)
        }
        rows[0] = row("orbit", nil, [1], #""pinned":true"#)
        rows[1] = row("orbit", "Flaky test", [2], #""pinned":true"#)
        let page = ListPage(try computer(rows, one, pins: [14]).entries())
        #expect(stands(page) == "kite a14 orbit a1 w:Flaky_test atlas a12 lumen a13 web a7")
        // Of the same group, or of none.
        let steps = page.steps(of: .project("/code/orbit"))
        #expect(steps.up == nil && steps.down == .project("/code/atlas"))
        #expect(page.steps(of: .project("/code/atlas")).down == nil && page.steps(of: .project("/code/lumen")).up == nil)
        // Kite stands by its pinned Terminal, though it is pinned itself.
        #expect(page.steps(of: .project("/code/kite")).down == nil)
        #expect(page.steps(of: .project("/code/web")).up == nil)
    }
}
