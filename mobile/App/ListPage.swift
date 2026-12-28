import Foundation
import MoonshipBridge

/// What opens and shuts in the list: a project of one computer, all that is
/// in none there, a project on its way, or a computer without Moonship.
struct ListDrawer: Identifiable {
    enum Kind: Equatable {
        case project
        /// What runs on a computer in no project: "No Project".
        case loose
        case coming
        /// A computer reached over SSH alone: its shells and its sessions.
        case shells
    }

    /// Its computer and its folder there: one name for good, by which the
    /// order and what a hand did to it know it.
    let id: String
    let host: UUID
    let kind: Kind
    /// Its folder; "" for what is in no project.
    let root: String
    let name: String
    var letters = ""
    var hue = 0
    /// What its computer is called, and the same where it stands beside the
    /// project's name: wherever the list has more than one.
    var place = ""
    var computer: String?
    /// The branch of its own folder, where that is not main or master.
    var branch: String?
    var pinned = false
    var archived = false
    /// Its computer does not answer: how anything goes there nobody knows.
    var lost = false
    var coming: ComingProject?
    /// How much of that is there, in percent.
    var arrived: Int?
    var entries = [ListEntry]()
    var blocks = [ListBlock]()
    /// Of a computer reached over SSH alone: the shell that was in front last.
    var front: TerminalID?
    /// When the person last wrote in it at all and last looked at it, by the
    /// computer's clock, and by how many seconds that is ahead of this
    /// device's.
    var time = Wrote.never
    var ahead: TimeInterval = 0
    /// When they last gave a command to a shell that is there and has no row;
    /// of one that is kept on this device, by what it stood.
    var shells: UInt64 = 0
    /// How many seconds ago that was by which it stands in the list, and
    /// whether none of its rows says so.
    var age: Int?
    var untold = false

    static func key(_ host: UUID, _ root: String) -> String { host.uuidString + "\t" + root }

    /// The workspace of its own folder, for which its heading stands.
    var own: ProjectWorkspace? { entries.first { $0.place == .own }?.row.workspace }
    /// What new work here is for: its own folder, else what it has.
    var item: ProjectWorkspace? { own ?? entries.lazy.compactMap(\.row.workspace).first }
    /// What VoiceOver calls it: its project, that one's computer and its branch.
    var spoken: String {
        [name, pinned ? String(localized: "Pinned") : nil, computer, branch.map { String(localized: "on \($0)") }]
            .compactMap { $0 }.joined(separator: ", ")
    }
    /// Whether there is anything in it to be shown.
    var holds: Bool { kind == .shells || !blocks.isEmpty }

    /// As the order takes it. `here`: a time of its computer by this phone's
    /// clock, the same for good for what goes by that name. Each is turned for
    /// itself, and a second between two of them would tell one that a program
    /// began from one the person wrote in: they stay on the side of the
    /// project's own that their computer told them on.
    func told(_ here: (_ time: UInt64, _ of: String) -> UInt64) -> ListOrder.Told {
        let whole = here(time.wrote, id)
        return ListOrder.Told(
            key: id, pinned: pinned, wrote: whole, shells: here(shells, id + "\tshells"),
            rows: blocks.filter { $0.put == nil }.map { block in
                var line = block.line
                let wrote = here(line.wrote, id + "\t" + line.key)
                line.wrote = line.wrote > time.wrote ? max(wrote, whole + 1) : min(wrote, whole)
                return line
            })
    }

    /// All that goes on in it, told as one. What was archived has no row and is
    /// not among it. Nor is what they marked as done or put away for later,
    /// unless it asks: they are through with how it ended.
    var sum: ListSum {
        var sum = ListSum()
        for block in blocks where block.put != .archived {
            if block.put == nil {
                sum.count += block.rows.count { row in
                    if case .helper = row.kind { return false }
                    return row.kind != .task || !entries[row.entry].spreads
                }
            }
            for row in block.rows {
                let entry = entries[row.entry]
                let state = ListPage.state(of: row, entry)
                guard state > sum.state, block.put == nil || state == .waiting else { continue }
                sum.state = state
                let one: ListAgent? =
                    switch row.kind {
                    case .agent(let n): entry.agents[n]
                    case .helper(let n): entry.helpers[n].agent
                    default: entry.one
                    }
                sum.wants = state.wants ? entry.start.map(ListSum.Wants.start) ?? one.map(ListSum.Wants.tab) : nil
            }
        }
        return sum
    }
}

/// A piece of work, or an agent in its project's own folder, with all that
/// stands under it: it has one place among those of its project, and is put
/// away with all of that.
struct ListBlock {
    /// How the order takes it, by its computer's clock.
    var line: ListOrder.Line
    /// Its own row first.
    let rows: [ListRow]
    /// Where the person put it away, if they did.
    let put: PutAway?
}

/// What a drawer that is shut tells in its heading.
struct ListSum {
    /// The one its sign tells of: an agent, or a start that failed.
    enum Wants {
        case tab(ListAgent)
        case start(Starting)
    }
    /// How many are in it, Helpers and the rows of branches left out.
    var count = 0
    var state = WorkspaceState.asleep
    /// Where a press on the sign goes: to the one that wants the person. One
    /// that works, or waits for its plan, wants nobody.
    var wants: Wants?
}

/// A row of the list.
struct ListRow: Identifiable {
    enum Kind: Equatable {
        /// The heading of a drawer.
        case project
        /// A piece of work, which is its first agent, or the branch that has
        /// several.
        case task
        case agent(Int)
        case helper(Int)
        /// A folder in no project that has shells alone.
        case folder
        /// The line of what was not written in for long: how many.
        case older(Int)
        /// The folded line of a project's rows put away, or of the
        /// archived projects: how many.
        case away(PutAway, Int)
        /// The shells and the sessions of a computer reached over SSH alone.
        case sessions

        /// It is of something in a drawer.
        var isWork: Bool {
            switch self {
            case .task, .agent, .helper, .folder: true
            case .project, .older, .away, .sessions: false
            }
        }
    }

    /// Whether what is under a heading is shown.
    enum Door {
        case open, shut
        /// There is nothing under it, or all of it is shown whatever a hand
        /// did: nothing to open or shut.
        case none
    }

    let kind: Kind
    /// The drawer it is in, by its place on the page, and what it is of there.
    var drawer = 0
    var entry = 0
    /// How far in it stands: a project at 0, and all that is in it a step under
    /// its name.
    var deep = 0
    var id: String
    /// The person keeps it on top of its project, with all that belongs to it.
    var pinned = false
    /// Of a heading.
    var door = Door.none
    /// Put away: it stands under its project's Done or Snoozed line, or on
    /// the archived page.
    var away: PutAway?
    /// Of a heading: what is in its drawer stands under it on the page, and
    /// so does what is in the one over it.
    var shows = false, follows = false
}

/// Where a row was put away, as its project's foot shows it.
enum PutAway: String {
    case done, snoozed, archived
}

/// What the list shows: everything, or only what asks, only what works,
/// only what was archived. The choice is kept.
enum ListShows: String, CaseIterable, Identifiable {
    case all, needsYou, working, archived
    var id: Self { self }

    var title: LocalizedStringResource {
        switch self {
        case .all: "All"
        case .needsYou: "Needs You"
        case .working: "Working"
        case .archived: "Archived"
        }
    }

    /// Whether a row in `state` stands under it.
    func shows(_ state: WorkspaceState) -> Bool {
        switch self {
        case .all, .archived: true
        case .needsYou: state == .waiting || state == .failed || state == .planNeedsYou
        case .working: state == .working || state == .plan
        }
    }
}

extension ListComputer {
    /// Its part of the list, in its own order. `put`: how it put a row away,
    /// where it did.
    func drawers(on host: UUID, called place: String, put: (MarkedRow) -> PutAway? = { _ in nil }) -> [ListDrawer] {
        var drawers = [ListDrawer]()
        var at = [String: Int]()
        func drawer(_ kind: ListDrawer.Kind, _ root: String, _ name: String) -> Int {
            if let known = at[root] { return known }
            at[root] = drawers.count
            drawers.append(
                ListDrawer(
                    id: ListDrawer.key(host, root), host: host, kind: kind, root: root, name: name, place: place,
                    lost: lost, ahead: ahead))
            return drawers.count - 1
        }
        for entry in entries(now: now) {
            let to = drawer(entry.place == .loose ? .loose : .project, entry.root, entry.project)
            if drawers[to].entries.isEmpty {
                (drawers[to].letters, drawers[to].hue) = (entry.letters, entry.hue)
                (drawers[to].pinned, drawers[to].archived) = (entry.lifted, entry.archived)
            }
            drawers[to].entries.append(entry)
        }
        for one in coming where at[one.folder] == nil {
            let to = drawer(.coming, one.folder, ReviewSource.visible(one.title))
            fill(&drawers[to], with: one)
        }
        return drawers.map { drawer in
            var drawer = drawer
            settle(&drawer, put: put)
            return drawer
        }
    }

    /// A project on its way, and its chat, where something begins in it.
    private func fill(_ drawer: inout ListDrawer, with coming: ComingProject) {
        let since = UInt64(max(0, coming.since))
        (drawer.coming, drawer.arrived) = (coming, arrived[coming.id.word])
        drawer.letters = Computer.letters(coming.title)
        drawer.hue = Computer.hues([(coming.folder, coming.title)])[coming.folder] ?? 0
        drawer.time = Wrote(at: since)
        guard let id = coming.terminal, facts[id] != nil || layout.ordered.contains(id) else { return }
        let row = Projects.Row(workspace: nil, folder: coming.folder, terminals: [id])
        drawer.entries = [entry(of: coming, in: row)]
    }

    /// What is told of a drawer by what is in it.
    func settle(_ drawer: inout ListDrawer, put: (MarkedRow) -> PutAway? = { _ in nil }) {
        // What was archived is out of the list with all that is in it.
        let (all, gone, id) = (drawer.entries, drawer.archived, drawer.id)
        drawer.blocks = all.indices.flatMap { at in
            blocks(of: all[at], at, in: id) { gone ? .archived : put($0) }
        }
        // So is a shell in a piece of work that was put away.
        let there = all.filter { Self.whole($0, put) == nil }
        drawer.shells = there.map(\.shells).reduce(drawer.shells, max)
        let branch = drawer.own.map { ReviewSource.visible($0.on) } ?? ""
        drawer.branch = ["", "main", "master"].contains(branch) ? nil : branch
        if drawer.time == .never { drawer.time = time(of: drawer) }
        let told = drawer.told { time, _ in time }
        (drawer.age, drawer.untold) = (Self.ago(told.stands, now: now), told.untold)
    }

    /// When the person last wrote anywhere in it, also in what was closed there
    /// since. What an agent or a scheduled task began there is later than that,
    /// and only where they never wrote is it by those. What was asked for on
    /// this device and is on its way no computer tells yet.
    private func time(of drawer: ListDrawer) -> Wrote {
        let told = layout.list?.wrote?.projects[drawer.root] ?? .never
        let known = told.wrote > 0
        return drawer.entries.filter { !known || $0.start != nil }.map(\.time)
            .reduce(known ? told : .never) { $0.or(later: $1) }
    }

    /// Where all that was opened as one piece of work was put away with it.
    private static func whole(_ entry: ListEntry, _ put: (MarkedRow) -> PutAway?) -> PutAway? {
        entry.place == .task ? entry.row.workspace.flatMap { put(.workspace($0.id.word)) } : nil
    }

    /// What an entry has in the list, each piece with where it was put away:
    /// the mark of a piece of work holds for all that is under it, and for
    /// each that stands by itself. One that was closed in the project's own
    /// folder has nothing.
    private func blocks(
        of entry: ListEntry, _ at: Int, in drawer: String, put: (MarkedRow) -> PutAway?
    ) -> [ListBlock] {
        func row(_ kind: ListRow.Kind, _ deep: Int, _ id: String, _ away: PutAway?) -> ListRow {
            ListRow(kind: kind, entry: at, deep: deep, id: drawer + "\t" + id, away: away)
        }
        func helpers(_ deep: Int, _ away: PutAway?, _ under: (ListHelper) -> Bool) -> [ListRow] {
            entry.helpers.indices.filter { under(entry.helpers[$0]) }.map {
                row(.helper($0), deep, "h\(entry.helpers[$0].id)", away)
            }
        }
        func alive(_ rows: [ListRow]) -> Bool {
            !lost && rows.contains { !ListPage.state(of: $0, entry).rests }
        }
        guard !entry.closed else { return [] }
        let shown = Set(entry.agents.map(\.id))
        let orphans = { (helper: ListHelper) in helper.under.map { !shown.contains($0) } ?? true }
        let whole = Self.whole(entry, put)
        // Its own folder's agents, and those in no project, each for itself.
        if entry.each, !entry.agents.isEmpty || entry.place == .own {
            let agents = entry.agents.enumerated().map { n, agent in
                let away = whole ?? put(.terminal(agent.id))
                var rows = [row(.agent(n), 1, "a\(agent.id)", away)] + helpers(2, away) { $0.under == agent.id }
                rows[0].pinned = isPinned(agent.id)
                return ListBlock(
                    line: .init(
                        key: "a\(agent.id)", wrote: agent.time.wrote, alive: alive(rows),
                        front: selected != nil && rows.contains { ListPage.terminal(of: $0, entry) == selected },
                        pinned: rows[0].pinned),
                    rows: rows, put: away)
            }
            // One that a shell opened stands for itself, too.
            let alone = entry.helpers.indices.filter { orphans(entry.helpers[$0]) }.map { n in
                let helper = entry.helpers[n].agent
                let rows = [row(.helper(n), 1, "h\(helper.id)", nil)]
                return ListBlock(
                    line: .init(
                        key: "h\(helper.id)", wrote: helper.time.wrote, alive: alive(rows), front: helper.id == selected),
                    rows: rows, put: nil)
            }
            return agents + alone
        }
        let key = entry.start.map { "s" + $0.id.uuidString } ?? "w" + entry.id.base64EncodedString()
        let one = entry.one?.id
        var rows = [row(entry.place == .loose ? .folder : .task, 1, key, whole)]
        rows[0].pinned = entry.pinned
        rows += helpers(2, whole) { $0.under == one && one != nil }
        // Under a branch stand its agents, and what else wants the person there.
        let deep = entry.apart ? 2 : 1
        for (n, agent) in entry.agents.enumerated() where agent.id != one {
            rows.append(row(.agent(n), deep, "a\(agent.id)", whole))
            rows += helpers(deep + 1, whole) { $0.under == agent.id }
        }
        rows += helpers(2, whole, orphans)
        return [
            ListBlock(
                line: .init(
                    key: key, wrote: entry.time.wrote, alive: alive(rows),
                    front: selected.map(entry.row.terminals.contains) == true, pinned: entry.pinned),
                rows: rows, put: whole)
        ]
    }

    private func isPinned(_ id: TerminalID) -> Bool { !layout.pins(of: id).isEmpty }
}

extension Sidebar {
    /// What holds the row of a Terminal on top of its project: its tab is pinned
    /// with all that is beside it in a Split.
    func pins(of id: TerminalID) -> [TerminalID] {
        (rows.first { $0.ids.contains(id) }?.ids ?? [id]).filter(pins.contains)
    }
}

extension ComingProject {
    /// How its own row goes: with a chat of its own that one says it, until
    /// it failed. That a person stopped it is no failure.
    var goes: WorkspaceState {
        switch state {
        case .failed: stopped ? .quiet : .failed
        case .trust: terminal == nil ? .waiting : .quiet
        case .cloning, .stopping: terminal == nil ? .working : .quiet
        }
    }

    /// What is said of it: how far it is, `arrived` percent where that is
    /// known, or why it is not there.
    func line(_ arrived: Int? = nil) -> String {
        switch state {
        case .cloning:
            [String(localized: "Cloning…"), arrived.map(Self.percent)].compactMap { $0 }.joined(separator: " ")
        case .trust: String(localized: "Asks whether you trust this folder")
        case .stopping: String(localized: "Stopping…")
        case .failed: stopped ? String(localized: "Stopped") : ReviewSource.visible(ChatWords.sentences(why))
        }
    }

    /// Its files are on their way there, or that is being stopped.
    var arrives: Bool { state == .cloning || state == .stopping }

    static func percent(_ of: Int) -> String {
        (Double(of) / 100).formatted(.percent.precision(.fractionLength(0)))
    }
}

extension [ListDrawer] {
    /// Each says which computer it is on, in a list that has several. One
    /// reached over SSH alone goes by that name itself.
    func naming() -> [ListDrawer] {
        map { drawer in
            var drawer = drawer
            drawer.computer = drawer.kind == .shells ? nil : drawer.place
            return drawer
        }
    }
}

/// The page: the drawers of all computers in the order they stand in, and
/// the rows shown of them, from the top down.
struct ListPage {
    let drawers: [ListDrawer]
    private(set) var rows = [ListRow]()

    /// The line of the archived projects, among those opened here.
    static let archivedLine = "archived"

    /// `order`: how the drawers stand and which are open. What is typed in
    /// the search finds projects, workspaces, agents and Helpers; while it
    /// finds, nothing is shut. `found`: whether it finds a Terminal by what
    /// this page does not know of it. `opened`: the Done and Snoozed lines
    /// opened here, by those words and their drawer, and the line of the
    /// archived projects. `filter` and `hideDone`, what the list shows.
    /// `untitled`: the one drawer's name stands over the page already.
    init(
        _ all: [ListDrawer], _ order: [ListOrder.Shown], search: CommandSearch = CommandSearch(""),
        found: (UUID, TerminalID) -> Bool = { _, _ in false }, opened: Set<String> = [], filter: ListShows = .all,
        hideDone: Bool = false, untitled: Bool = false
    ) {
        let by = Dictionary(all.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let order = order.filter { by[$0.key] != nil }
        drawers = order.compactMap { by[$0.key] }
        guard !untitled else {
            rows = drawers.indices.map { ListRow(kind: .sessions, drawer: $0, id: drawers[$0].id + "\tsessions") }
            return
        }
        guard search.isEmpty else {
            for at in drawers.indices { rows += self.found(in: at, order[at], search, found) }
            return
        }
        var archived = [Int]()
        for (at, shown) in order.enumerated() {
            if drawers[at].archived, filter != .archived {
                archived.append(at)
            } else {
                rows += rows(of: at, shown, opened: opened, filter: filter, hideDone: hideDone)
            }
        }
        // The archived projects, last: one line, until it is opened.
        if !archived.isEmpty, filter == .all {
            rows.append(ListRow(kind: .away(.archived, archived.count), drawer: archived[0], id: Self.archivedLine))
            if opened.contains(Self.archivedLine) {
                for at in archived { rows += rows(of: at, order[at], opened: [], filter: .archived, hideDone: false) }
            }
        }
        var shows = false
        for at in rows.indices where rows[at].kind == .project {
            rows[at].follows = shows
            shows = at + 1 < rows.count && rows[at + 1].kind != .project && rows[at + 1].id != Self.archivedLine
            rows[at].shows = shows
        }
    }

    /// A drawer's heading, and what is shown under it.
    private func rows(
        of at: Int, _ shown: ListOrder.Shown, opened: Set<String>, filter: ListShows, hideDone: Bool
    ) -> [ListRow] {
        let drawer = drawers[at]
        func placed(_ rows: [ListRow]) -> [ListRow] {
            rows.map { row in
                var row = row
                row.drawer = at
                return row
            }
        }
        var heading = ListRow(kind: .project, drawer: at, id: drawer.id)
        let by = Dictionary(drawer.blocks.map { ($0.line.key, $0) }, uniquingKeysWith: { first, _ in first })
        var live = shown.rows.compactMap { by[$0] }
        if filter == .archived {
            live = Self.away(drawer.blocks, .archived)
            guard drawer.archived else { return live.isEmpty ? [] : [heading] + placed(live.flatMap(\.rows)) }
            // An archived project is there though nothing is open in it.
            if !live.isEmpty { heading.door = shown.open ? .open : .shut }
            return [heading] + (shown.open ? placed(live.flatMap(\.rows)) : [])
        }
        if filter != .all {
            let kept = live.flatMap { Self.kept($0.rows, by: filter, in: drawer) }
            let whole = drawer.coming.map { filter.shows($0.goes) } ?? false
            return kept.isEmpty && !whole ? [] : [heading] + placed(kept)
        }
        var under = [ListRow]()
        for kind in [PutAway.snoozed, .done] where !(hideDone && kind == .done) {
            let put = Self.away(drawer.blocks, kind)
            guard !put.isEmpty else { continue }
            let key = "\(kind.rawValue)-" + drawer.id
            under.append(ListRow(kind: .away(kind, put.count), drawer: at, deep: 1, id: key))
            if opened.contains(key) { under += placed(put.flatMap(\.rows)) }
        }
        if drawer.kind == .coming { return [heading] + placed(live.flatMap(\.rows)) }
        if drawer.kind == .shells {
            heading.door = shown.open ? .open : .shut
            let sessions = ListRow(kind: .sessions, drawer: at, deep: 1, id: drawer.id + "\tsessions")
            return [heading] + (shown.open ? [sessions] : [])
        }
        guard !live.isEmpty || !under.isEmpty else { return [heading] }
        heading.door = shown.open ? .open : .shut
        guard shown.open else { return [heading] }
        var rows = placed(live.dropLast(shown.older).flatMap(\.rows))
        if shown.older > 0 {
            rows.append(ListRow(kind: .older(shown.older), drawer: at, deep: 1, id: drawer.id + "\tolder"))
        }
        return [heading] + rows + under
    }

    /// Those of a drawer that were put away so, the last written in first.
    private static func away(_ blocks: [ListBlock], _ kind: PutAway) -> [ListBlock] {
        blocks.filter { $0.put == kind }.enumerated()
            .sorted { ($1.element.line.wrote, $0.offset) < ($0.element.line.wrote, $1.offset) }.map(\.element)
    }

    /// The rows what is typed finds in a drawer, under its heading, in the
    /// order they stand in; those put away come after them.
    private func found(
        in at: Int, _ order: ListOrder.Shown, _ search: CommandSearch, _ found: (UUID, TerminalID) -> Bool
    ) -> [ListRow] {
        let drawer = drawers[at]
        // Of a computer reached over SSH alone only what is found is here.
        if drawer.kind == .shells {
            return [
                ListRow(kind: .project, drawer: at, id: drawer.id),
                ListRow(kind: .sessions, drawer: at, deep: 1, id: drawer.id + "\tsessions"),
            ]
        }
        // A project is found by where it is, too: its computer, its branch
        // and its folder.
        let place = [drawer.place, drawer.own?.branches.joined(separator: " ") ?? "", drawer.root].joined(
            separator: " ")
        let whole = search.score(drawer.name, place) != nil
        var shown = [ListRow]()
        let by = Dictionary(drawer.blocks.map { ($0.line.key, $0) }, uniquingKeysWith: { first, _ in first })
        for block in order.rows.compactMap({ by[$0] }) + drawer.blocks.filter({ $0.put != nil }) {
            guard let first = block.rows.first else { continue }
            let entry = drawer.entries[first.entry]
            let task = first.kind == .task || first.kind == .folder
            let called = [entry.row.workspace?.name ?? "", entry.branches, entry.row.folder, drawer.place]
            // A Terminal without a row of its own is found by its workspace's.
            let has = Set(entry.agents.map(\.id) + entry.helpers.map(\.id))
            let rowless = task && entry.row.terminals.contains { !has.contains($0) && found(drawer.host, $0) }
            if whole || rowless || task && search.score(entry.name, called.joined(separator: " ")) != nil {
                shown += block.rows
                continue
            }
            let hits = block.rows.filter { row in
                switch row.kind {
                case .agent(let n): Self.finds(entry.agents[n], search) || found(drawer.host, entry.agents[n].id)
                case .helper(let n):
                    Self.finds(entry.helpers[n].agent, search) || found(drawer.host, entry.helpers[n].id)
                case .task: entry.one.map { Self.finds($0, search) || found(drawer.host, $0.id) } ?? false
                default: false
                }
            }
            // What is found in a piece of work stands under it.
            if let one = hits.first, one.deep > first.deep { shown.append(first) }
            shown += hits
        }
        guard whole || !shown.isEmpty else { return [] }
        return ([ListRow(kind: .project, id: drawer.id)] + shown).map { row in
            var row = row
            row.drawer = at
            return row
        }
    }

    /// Those of a piece of work's rows that a filter keeps, under its own.
    private static func kept(_ rows: [ListRow], by filter: ListShows, in drawer: ListDrawer) -> [ListRow] {
        let kept = rows.filter { filter.shows(state(of: $0, drawer.entries[$0.entry])) }
        guard let first = rows.first, let one = kept.first, one.id != first.id else { return kept }
        return [first] + kept
    }

    /// How a row goes.
    static func state(of row: ListRow, _ entry: ListEntry) -> WorkspaceState {
        switch row.kind {
        case .agent(let n): entry.agents[n].state
        case .helper(let n): entry.helpers[n].agent.state
        default: entry.state
        }
    }

    /// The Terminal a row is of itself: a piece of work's is its agent's, and a
    /// branch that has several has none.
    static func terminal(of row: ListRow, _ entry: ListEntry) -> TerminalID? {
        switch row.kind {
        case .agent(let n): entry.agents[n].id
        case .helper(let n): entry.helpers[n].id
        case .task: entry.one?.id
        default: nil
        }
    }

    private static func finds(_ agent: ListAgent, _ search: CommandSearch) -> Bool {
        // Those that sleep are found by that, in the languages of those who
        // look for them.
        let asleep = agent.sleeps ? " asleep sleeping uykuda uyuyor" : ""
        return search.score(agent.name, "\(agent.line) \(agent.mark.map(AgentName.title) ?? "")\(asleep)") != nil
    }
}

/// What a drawer tells in its heading. Open it says nothing of how it goes, and
/// when the person last wrote there only where none of its rows does.
struct ListHeading {
    /// What is in it stands under it.
    var open = false
    var state = WorkspaceState.quiet
    /// How many are in it, where it is shut and has more than one.
    var count = 0
    /// How long ago the person last wrote in what is there.
    var age: Int?
    /// How much of a project on its way is there, in percent.
    var arrived: Int?
    /// Why it did not come.
    var line = ""
    /// The one its sign leads to.
    var wants: ListSum.Wants?
}

extension ListPage {
    func heading(_ row: ListRow) -> ListHeading {
        let drawer = drawers[row.drawer]
        var told = ListHeading(open: row.shows)
        let sum = row.door == .shut ? drawer.sum : nil
        if let coming = drawer.coming {
            told.state = coming.goes
            // With a chat of its own that one says it.
            if coming.state == .cloning, coming.goes == .working { told.arrived = drawer.arrived }
            if coming.state == .failed { told.line = coming.line() }
        } else if let sum {
            (told.state, told.wants) = (sum.state, sum.wants)
            if sum.count > 1 { told.count = sum.count }
        }
        if drawer.lost { (told.state, told.wants, told.arrived) = (.quiet, nil, nil) }
        if !told.open || drawer.untold, drawer.coming == nil, told.state.rests { told.age = drawer.age }
        return told
    }

    /// The project on its way of which a row says how much is there: that of its
    /// chat where it has one, else its heading.
    func arriving(_ row: ListRow) -> ComingProject? {
        let drawer = drawers[row.drawer]
        guard let coming = drawer.coming, coming.state == .cloning, !drawer.lost else { return nil }
        return (coming.terminal == nil ? row.kind == .project : row.kind == .agent(0)) ? coming : nil
    }

    /// The folder whose pull request a row tells: it stands once, on the row of
    /// the folder it is of, and on none while that is shut.
    func pulls(_ row: ListRow) -> ProjectWorkspace? {
        let drawer = drawers[row.drawer]
        switch row.kind {
        case .project: return row.shows ? drawer.own : nil
        case .task: return drawer.entries[row.entry].apart ? drawer.entries[row.entry].row.workspace : nil
        default: return nil
        }
    }

    /// What a row of the work under a heading shows.
    func look(_ row: ListRow) -> RowLook {
        let entry = drawers[row.drawer].entries[row.entry]
        let agent: ListAgent? =
            switch row.kind {
            case .agent(let n): entry.agents[n]
            case .helper(let n): entry.helpers[n].agent
            case .task: entry.one
            default: nil
            }
        let its = row.kind == .task ? nil : agent
        var look = RowLook(name: its?.name ?? entry.name, deep: row.deep)
        if case .helper = row.kind { look.helper = true }
        if let agent {
            look.head = agent.talks ? .agent(agent.mark, hue: agent.hue) : .shell
            look.maker = agent.maker
        } else if let asked = entry.asked {
            (look.head, look.maker) = (asked.head, asked.maker)
        } else {
            look.head = entry.apart ? .branch : .shell
        }
        if row.kind == .task, entry.apart, let branch = entry.row.workspace?.on {
            look.branch = ReviewSource.visible(branch)
            look.apart = agent?.talks == true
        }
        look.pinned = row.pinned
        look.shared = agent?.shared ?? 0
        look.state = its?.state ?? entry.state
        look.line = its?.said ?? entry.said
        look.age = if let its { its.age } else { entry.age }
        return look
    }
}

/// What the work beside the list shows.
enum ListFocus {
    case tab(UUID, TerminalID)
    /// The page of new work in a project, or in the folder a piece of work has.
    case page(UUID, root: String, work: ProjectID?)
    case start(UUID, Starting)
}

extension ListPage {
    /// The one row that is of it: its own, else that of the piece of work it is
    /// in, else the folded line it was put away under, else the heading of its
    /// drawer.
    func lit(_ focus: ListFocus) -> String? {
        typealias Of = (ListRow, ListEntry) -> Bool
        func first(_ host: UUID, _ of: Of) -> String? {
            rows.first { row in
                let drawer = drawers[row.drawer]
                return drawer.host == host && row.kind.isWork && of(row, drawer.entries[row.entry])
            }?.id
        }
        func line(_ host: UUID, _ of: Of) -> String? {
            rows.first { row in
                guard case .away(let put, _) = row.kind, put != .archived else { return false }
                let drawer = drawers[row.drawer]
                return drawer.host == host
                    && drawer.blocks.contains { $0.put == put && $0.rows.contains { of($0, drawer.entries[$0.entry]) } }
            }?.id
        }
        func heading(_ host: UUID, _ of: (ListDrawer) -> Bool) -> String? {
            rows.first { row in
                let drawer = drawers[row.drawer]
                return row.kind == .project && drawer.host == host && of(drawer)
            }?.id
        }
        switch focus {
        case .tab(let host, let id):
            let itself: Of = { Self.terminal(of: $0, $1) == id }
            let around: Of = { [.task, .folder].contains($0.kind) && $1.row.terminals.contains(id) }
            return first(host, itself) ?? first(host, around) ?? line(host) { itself($0, $1) || around($0, $1) }
                ?? heading(host) { drawer in
                    drawer.kind == .shells
                        || drawer.entries.contains {
                            $0.row.terminals.contains(id) || $0.helpers.contains { $0.id == id }
                        }
                }
        case .page(let host, let root, let work):
            let its: Of = { $0.kind == .task && work != nil && $1.row.workspace?.id == work }
            return first(host, its) ?? line(host, its)
                ?? heading(host) { $0.kind == .project && $0.root.utf8.elementsEqual(root.utf8) }
        case .start(let host, let start):
            let root = start.order.source.root
            return first(host) { $1.start === start } ?? heading(host) { $0.root.utf8.elementsEqual(root.utf8) }
        }
    }

    /// Those of these computers of which nothing is known to be shown.
    @MainActor func unheard(of hosts: [Computer]) -> [Computer] {
        hosts.filter { host in !drawers.contains { $0.host == host.id } }
    }
}
