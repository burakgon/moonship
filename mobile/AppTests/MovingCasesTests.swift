import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

private final class MovingCasesMarker {}

/// A row of the list that is moved with the finger lands where
/// `docs/cases/moving.txt` says, the one table the iPhone and Android are
/// tested by (ADR-0057).
@MainActor @Suite struct TheMovedRows {
    /// How tall every row is here.
    private static let row: CGFloat = 40

    /// A computer as a case describes it, and what is held of it.
    @MainActor private struct Case {
        let name: String
        var workspaces = [[String: Any]]()
        var groups = [[String: Any]]()
        /// Projects by their names, but the folded, which are what the page
        /// knows them by.
        var pinned = Set<String>(), archived = Set<String>(), folded = Set<String>()
        var shells = Set<TerminalID>(), waits = Set<TerminalID>(), done = Set<TerminalID>(), pins = Set<TerminalID>()
        var openers = [TerminalID: TerminalID]()
        var splits = [[TerminalID]]()
        var strip: [TerminalID]?
        /// From which row to which the list is in sight.
        var seen: ClosedRange<CGFloat>?
        var layout = Sidebar()
        var hold: ListHold?

        mutating func page() throws -> ListPage {
            for at in workspaces.indices {
                let project = workspaces[at]["project"] as? String ?? ""
                if pinned.contains(project) { workspaces[at]["pinned"] = true }
                if archived.contains(project) { workspaces[at]["archived"] = true }
            }
            let catalog = try ProjectCatalog(
                reading: JSONSerialization.data(withJSONObject: [
                    "version": 1, "agents": [], "projectOrder": true, "groups": groups, "workspaces": workspaces,
                ]))
            // Each Terminal is a tab, those of a Split are one; the computer
            // tells the pinned ones first.
            let tabs = strip ?? catalog.workspaces.flatMap(\.terminals).filter { openers[$0] == nil }
            var rows = [[TerminalID]]()
            for id in tabs where !rows.contains(where: { $0.contains(id) }) {
                rows.append(splits.first { $0.contains(id) } ?? [id])
            }
            let onTop = { [pins] (tab: [TerminalID]) in !pins.isDisjoint(with: tab) }
            layout = Sidebar()
            layout.rows = (rows.filter(onTop) + rows.filter { !onTop($0) }).map { tab in
                guard tab.count > 1 else { return .terminal(tab[0]) }
                return .split(horizontal: true, children: tab.map(Pane.terminal), weights: tab.map { _ in 1 })
            }
            (layout.pins, layout.parents) = (pins, openers)
            var facts = [TerminalID: Facts]()
            for id in tabs + openers.keys {
                var one = Facts(id: id)
                (one.program, one.title) = (shells.contains(id) ? "zsh" : "claude", "Agent \(id)")
                if !shells.contains(id) {
                    (one.app, one.status) = (
                        "claude-code", waits.contains(id) ? "blocked" : openers[id] == nil ? "idle" : "working"
                    )
                }
                facts[id] = one
            }
            let positions = Dictionary(uniqueKeysWithValues: layout.ordered.enumerated().map { ($1, $0) })
            let computer = ListComputer(
                rows: catalog.workspaces.map { Projects.row($0, positions: positions) }, groups: catalog.groups,
                facts: facts, layout: layout)
            let done = done
            return ListPage(
                computer.entries(), folded: folded, computer: "Studio",
                put: { row in done.contains { row == .terminal($0) } ? .done : nil }, hideDone: true)
        }

        /// How a row is called in the cases: its kind, and which one.
        func called(_ row: ListRow, _ page: ListPage) -> (kind: String, which: String) {
            let entry = page.entries[row.entry]
            return switch row.kind {
            case .group: ("group", row.group?.name ?? "")
            case .project: ("project", entry.project)
            case .task: ("work", entry.row.workspace?.id.word ?? "")
            case .agent(let n): ("agent", "\(entry.agents[n].id)")
            case .helper(let n): ("helper", "\(entry.helpers[n].id)")
            case .away: ("archived", "line")
            }
        }

        func thing(_ kind: String, _ which: String) -> ListThing? {
            switch kind {
            case "group": .group(which)
            case "project": .project("/code/" + which)
            case "work": .workspace(which)
            case "agent": TerminalID(which).map(ListThing.agent)
            default: nil
            }
        }

        /// The middle of what is held comes to this height.
        mutating func hover(_ y: CGFloat) {
            guard let rows = hold?.page.rows else { return }
            let height = TheMovedRows.row
            let spans = rows.enumerated().map { ($1.id, CGFloat($0) * height...CGFloat($0 + 1) * height) }
            let seen = seen ?? 0...CGFloat(rows.count)
            hold?.hover(
                at: y,
                ListSight(
                    rows: Dictionary(uniqueKeysWithValues: spans),
                    whole: seen.lowerBound * height...seen.upperBound * height,
                    tall: height))
        }

        /// What its computer is told of the place it would come to.
        func told(_ landing: ListLanding?) -> String {
            guard let hold, let landing else { return "" }
            let words: [String]
            switch (landing, hold.thing) {
            case (.home, _): return "home"
            case (.into(.project(let other)), _): words = ["groups", "new", other, hold.thing.word]
            case (_, .agent(let id)):
                words = ["move", "\(id)"] + [layout.place(of: id, landing).map { "\($0)" } ?? "nowhere"]
            default: words = landing.words(for: hold.thing) ?? []
            }
            return words.joined(separator: " ").replacingOccurrences(of: "/code/", with: "")
        }
    }

    /// Takes in what a line tells of the computer; false for one that does
    /// something.
    private static func described(_ fields: [String], _ made: inout Case) -> Bool {
        let list = fields.count > 1 ? fields[1].split(separator: ",").map(String.init) : []
        let ids = list.compactMap { TerminalID($0) }
        switch fields[0] {
        case "workspace":
            let own = fields[2] == fields[3]
            made.workspaces.append([
                "id": fields[1], "root": "/code/" + fields[2], "project": fields[2], "name": fields[3],
                "folder": own ? "/code/" + fields[2] : "/ws/" + fields[1], "branch": "main", "git": true,
                "deletable": !own,
                "terminals": fields[4].split(separator: ",").compactMap { TerminalID($0) },
            ])
        case "group":
            made.groups.append([
                "id": fields[1], "name": fields[1], "color": "blue",
                "projects": fields[2].split(separator: ",").map { "/code/" + $0 },
            ])
        case "pinned": made.pinned.formUnion(list)
        case "archived": made.archived.formUnion(list)
        case "folded":
            let groups = made.groups.compactMap { $0["name"] as? String }
            made.folded.formUnion(list.map { groups.contains($0) ? $0 : "/code/" + $0 })
        case "shells": made.shells.formUnion(ids)
        case "waits": made.waits.formUnion(ids)
        case "done": made.done.formUnion(ids)
        case "pins": made.pins.formUnion(ids)
        case "helper":
            guard let helper = ids.first, let opener = TerminalID(fields[2]) else { return true }
            made.openers[helper] = opener
            // It is open in the folder of the one that opened it.
            for at in made.workspaces.indices {
                guard let open = made.workspaces[at]["terminals"] as? [TerminalID], open.contains(opener) else {
                    continue
                }
                made.workspaces[at]["terminals"] = open + [helper]
            }
        case "split": made.splits.append(ids)
        case "strip": made.strip = ids
        case "seen":
            if let from = Double(fields[1]), let to = Double(fields[2]) { made.seen = CGFloat(from)...CGFloat(to) }
        default: return false
        }
        return true
    }

    /// Does what a line says: what it says comes of it, and what does. None
    /// for a line of no kind there is.
    private static func done(_ fields: [String], _ made: inout Case) throws -> (said: String, got: String)? {
        switch fields[0] {
        case "hold":
            let page = try made.page()
            made.hold = made.thing(fields[1], fields[2]).flatMap { ListHold($0, on: page) }
            return (fields[3], made.hold == nil ? "stays" : "moves")
        case "over":
            let page = try #require(made.hold?.page)
            let at = page.rows.firstIndex { made.called($0, page) == (fields[1], fields[2]) }
            let row = fields[1] == "end" ? page.rows.count : try #require(at)
            made.hover((CGFloat(row) + CGFloat(try #require(Double(fields[3])))) * Self.row)
            let over = made.hold.flatMap(\.over).map { "on " + $0.word.replacingOccurrences(of: "/code/", with: "") }
            return (fields[4], over ?? made.told(made.hold?.landing))
        case "rest":
            made.hold?.join()
            return (fields[1], made.told(made.hold?.landing))
        case "go": return (fields[1], made.told(made.hold?.landing))
        case "inside": return (fields[1], made.hold.flatMap { $0.page.group(over: $0.thing) } ?? "none")
        case "rows":
            let page = try #require(made.hold?.page)
            return (fields[1], page.rows.map { made.called($0, page).which }.joined(separator: " "))
        default: return nil
        }
    }

    @Test func aMovedRowLandsWhereTheCasesSay() throws {
        let url = try #require(Bundle(for: MovingCasesMarker.self).url(forResource: "moving", withExtension: "txt"))
        var made = Case(name: "")
        var asked = 0
        for line in try String(contentsOf: url, encoding: .utf8).split(separator: "\n") where !line.hasPrefix("#") {
            let fields = line.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            if fields[0] == "case" {
                made = Case(name: fields[1])
            } else if !Self.described(fields, &made) {
                let (said, got) = try #require(try Self.done(fields, &made), "\(made.name): \(line)")
                #expect(got == said, "\(made.name): \(line)")
                asked += 1
            }
        }
        #expect(asked > 150)
    }

    /// The list under what is held: it stays as it was taken, whatever is told
    /// meanwhile, opens another place as it goes by, and lets two headings
    /// come together only after a moment on the same one.
    @Test func theListStandsStillUnderWhatIsHeld() throws {
        var made = Case(name: "")
        for line in [
            "workspace\tw1\torbit\torbit\t1", "workspace\tw2\tatlas\tatlas\t2", "workspace\tw3\tkite\tkite\t3",
        ] {
            #expect(Self.described(line.components(separatedBy: "\t"), &made))
        }
        let page = try made.page()
        let kite = ListThing.project("/code/kite")
        let atlas = ListThing.project("/code/atlas")
        let row = try #require(page.rows.first { page.thing(of: $0) == kite })
        let moving = ListMoving()
        let (host, other) = (UUID(), UUID())
        func names(_ computer: UUID) -> [String] {
            let shown = moving.page(of: computer) { page }
            return shown.rows.filter { $0.kind == .project }.map { shown.entries[$0.entry].project }
        }
        /// Over the rows as they stand, each of one height, so many of them down.
        func hover(_ down: CGFloat?, at time: TimeInterval) throws {
            let rows = try #require(moving.hold?.page.rows)
            let spans = rows.enumerated().map { ($1.id, CGFloat($0) * Self.row...CGFloat($0 + 1) * Self.row) }
            moving.hover(
                at: down.map { $0 * Self.row },
                ListSight(
                    rows: Dictionary(uniqueKeysWithValues: spans), whole: 0...CGFloat(rows.count) * Self.row,
                    tall: Self.row),
                at: time)
        }

        let place = ListPlace(host: host, row: row.id)
        // Lifted, its place in the list is empty, and nothing else is changed.
        moving.lift(place)
        #expect(moving.away == place && moving.page(of: host) { page }.rows.count == 6)
        let hold = try #require(ListHold(kite, on: page))
        moving.take(hold)
        #expect(moving.away == place)
        // Its agent went into it: orbit, its agent, atlas, its agent, kite.
        #expect(moving.page(of: host) { page }.rows.count == 5 && moving.page(of: other) { page }.rows.count == 6)
        try hover(2.5, at: 10)
        try hover(2.5, at: 10.4)
        #expect(moving.hold?.landing == .home && moving.places == 0)
        try hover(2.6, at: 10.5)
        #expect(moving.hold?.landing == .into(atlas) && moving.hold?.joins == true)
        #expect(names(host) == ["orbit", "atlas", "kite"] && moving.places == 0)
        // Gone on to another one it begins anew.
        try hover(0.5, at: 10.6)
        #expect(moving.hold?.landing == .home)
        try hover(0.1, at: 11)
        #expect(moving.hold?.landing == .before(.project("/code/orbit")) && moving.places == 1)
        #expect(names(host) == ["kite", "orbit", "atlas"] && names(other) == ["orbit", "atlas", "kite"])
        // Beside the list it has no place but its own.
        try hover(nil, at: 11.1)
        #expect(moving.hold?.landing == .home && moving.places == 2)
        try hover(0.1, at: 11.2)

        // Let go of, it stands where it landed until that is settled, and its
        // row is there once it came to rest.
        let last = try #require(moving.letGo())
        #expect(last == (kite, .before(.project("/code/orbit"))) && moving.hold == nil && moving.away != nil)
        #expect(names(host) == ["orbit", "atlas", "kite"])
        let landed = moving.land(last.thing, last.landing, on: host)
        #expect(names(host) == ["kite", "orbit", "atlas"] && names(other) == ["orbit", "atlas", "kite"])
        moving.rest()
        #expect(moving.away == nil && moving.letGo() == nil)
        moving.settle(landed)
        #expect(names(host) == ["orbit", "atlas", "kite"])
        // Carried about by a row that has no other place, nothing opens. The
        // row that was held last keeps its menu.
        moving.lift(place)
        moving.take(nil)
        #expect(moving.hold == nil && moving.away == place && moving.page(of: host) { page }.rows.count == 6)
        moving.rest()
        #expect(moving.away == nil && moving.held == place)
    }
}
