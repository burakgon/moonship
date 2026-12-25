import MoonshipBridge
import SwiftUI

/// What a person moves in the list, by what its computer knows it by.
enum ListThing: Hashable {
    /// By its folder.
    case project(String)
    /// By their ids.
    case group(String)
    case workspace(String)
    /// An agent, by its Terminal: its tab is moved.
    case agent(TerminalID)

    var word: String {
        switch self {
        case .project(let word), .group(let word), .workspace(let word): word
        case .agent(let id): "\(id)"
        }
    }
}

/// Where a thing of the list comes to stand.
enum ListLanding: Equatable {
    /// Where it was: nothing is told.
    case home
    /// Right before another thing, or right after it.
    case before(ListThing)
    case after(ListThing)
    /// Into a group, or into a new one with a project.
    case into(ListThing)

    /// The change of the computer's list, in the words of its own command:
    /// none for an agent, whose tab goes by its number
    /// (`Sidebar.place(of:_:)`), and for a new group, which needs a name.
    func words(for thing: ListThing) -> [String]? {
        if case .agent = thing { return nil }
        return switch self {
        case .home, .into(.project), .into(.workspace), .into(.agent): nil
        case .before(let other): ["order", thing.word, "before", other.word]
        case .after(let other): ["order", thing.word, "after", other.word]
        case .into(.group(let group)): ["groups", "put", thing.word, group]
        }
    }
}

extension Sidebar {
    /// Which tab of the computer an agent's is to be, counted from 1 without
    /// it: right after the tab of another agent, or in the place of that.
    func place(of id: TerminalID, _ landing: ListLanding) -> UInt32? {
        let tabs = rows.map(\.ids).filter { !$0.contains(id) }
        let place = { (other: TerminalID) in tabs.firstIndex { $0.contains(other) }.map(UInt32.init) }
        guard tabs.count < rows.count else { return nil }
        return switch landing {
        case .after(.agent(let other)): place(other).map { $0 + 2 }
        case .before(.agent(let other)): place(other).map { $0 + 1 }
        default: nil
        }
    }
}

extension ListPage {
    /// A thing with the rows that are its own, one after the other.
    struct Block {
        let thing: ListThing
        fileprivate(set) var rows: Range<Int>
    }

    /// What a person takes hold of with a row: nothing with a Helper's, and
    /// nothing with a line that folds others or with what was put away.
    func thing(of row: ListRow) -> ListThing? {
        let entry = entries[row.entry]
        guard row.away == nil, !entry.archived else { return nil }
        return switch row.kind {
        case .group: row.group.map { .group($0.id) }
        case .project: .project(entry.root)
        case .task: entry.start == nil ? entry.row.workspace.map { .workspace($0.id.word) } : nil
        case .agent(let n): .agent(entry.agents[n].id)
        case .helper, .away: nil
        }
    }

    /// Whether a row goes along with a thing: it stands under it, or it is of
    /// an agent in the same Split.
    func goes(_ row: ListRow, with thing: ListThing) -> Bool {
        let entry = entries[row.entry]
        guard !entry.archived else { return false }
        switch (thing, row.kind) {
        case (_, .group): return false
        case (.group(let id), _): return entry.under?.id == id
        case (.project(let root), _): return row.kind != .project && entry.root == root
        case (.workspace(let id), .agent), (.workspace(let id), .helper): return entry.row.workspace?.id.word == id
        case (.agent(let id), .agent(let n)):
            return entry.agents[n].id != id && beside(id, in: entry).contains(entry.agents[n].id)
        case (.agent(let id), .helper(let n)):
            return entry.helpers[n].under.map(beside(id, in: entry).contains) == true
        default: return false
        }
    }

    /// The agents of a workspace whose tab an agent of it is in.
    private func beside(_ id: TerminalID, in entry: ListEntry) -> [TerminalID] {
        guard let one = entry.agents.first(where: { $0.id == id }) else { return [] }
        return one.tab.map { tab in entry.agents.filter { $0.tab == tab }.map(\.id) } ?? [id]
    }

    fileprivate func index(of thing: ListThing) -> Int? { rows.firstIndex { self.thing(of: $0) == thing } }

    /// The group under whose heading a thing stands.
    func group(over thing: ListThing) -> String? {
        index(of: thing).flatMap { rows[$0].kind == .group ? nil : entries[rows[$0].entry].under?.id }
    }

    /// A thing's own rows.
    fileprivate func block(of thing: ListThing) -> Range<Int>? {
        guard let first = rows.firstIndex(where: { self.thing(of: $0) == thing || goes($0, with: thing) }) else {
            return nil
        }
        let own = rows[first...].prefix { self.thing(of: $0) == thing || goes($0, with: thing) }
        return own.startIndex..<own.endIndex
    }

    /// The things that begin with the rows told, each with what goes along.
    private func blocks(_ begins: (ListRow) -> Bool) -> [Block] {
        var blocks = [Block]()
        for (at, row) in rows.enumerated() {
            if let last = blocks.last, last.rows.upperBound == at, goes(row, with: last.thing) {
                blocks[blocks.count - 1].rows = last.rows.lowerBound..<at + 1
            } else if begins(row), let thing = thing(of: row) {
                blocks.append(Block(thing: thing, rows: at..<at + 1))
            }
        }
        return blocks
    }

    /// Whether a project's heading has a place in the computer's order: one
    /// that is only on its way has none yet, and the Terminals of no project
    /// never have one.
    private func placed(_ row: ListRow) -> Bool {
        row.kind == .project && project(row.entry).contains { $0.start == nil && $0.row.workspace != nil }
    }

    /// What stands by itself: the groups, and the projects of none.
    fileprivate var free: [Block] {
        blocks { row in
            row.kind == .group || placed(row) && entries[row.entry].top == nil && entries[row.entry].under == nil
        }
    }

    /// The projects under a group's heading.
    fileprivate func projects(of group: String) -> [Block] {
        blocks { placed($0) && entries[$0.entry].under?.id == group }
    }

    /// What a thing is moved past, a step at a time, from the top down and
    /// with itself among them: a project of a group among that group's, any
    /// other and a group among what stands by itself, a workspace among those
    /// of its project and an agent among those of its folder. Of what the
    /// page shows: while it shows less than all there is, nothing moves, as
    /// what lies between is not seen.
    fileprivate func mates(of thing: ListThing) -> [Block] {
        guard whole, let at = index(of: thing) else { return [] }
        let row = rows[at]
        let entry = entries[row.entry]
        // What a folded group shows of it is not all that is in it.
        if row.kind != .group, let group = entry.under, folded.contains(group.id) { return [] }
        switch thing {
        case .group: return free
        case .project:
            switch entry.top {
            // By the order of the pinned Terminals it stands where it is.
            case .terminal?: return []
            case .pinned?:
                return blocks { row in
                    let other = entries[row.entry]
                    return placed(row) && other.top == .pinned && other.group?.id == entry.group?.id
                }
            case nil: return entry.group.map { projects(of: $0.id) } ?? free
            }
        case .workspace:
            guard !entry.pinned else { return [] }
            return blocks { row in
                let other = entries[row.entry]
                return row.kind == .task && other.root == entry.root && !other.pinned
            }
        case .agent(let id):
            guard let one = entry.agents.first(where: { $0.id == id }), one.tab != nil else { return [] }
            return blocks { other in
                guard other.entry == row.entry, case .agent(let n) = other.kind else { return false }
                return entry.agents[n].tab != nil && entry.agents[n].pinned == one.pinned
            }
        }
    }

    /// What a thing would be moved past, one step up and one step down.
    func steps(of thing: ListThing) -> (up: ListThing?, down: ListThing?) {
        guard let row = index(of: thing) else { return (nil, nil) }
        let mates = mates(of: thing)
        guard let at = mates.firstIndex(where: { $0.rows.contains(row) }) else { return (nil, nil) }
        return (at > 0 ? mates[at - 1].thing : nil, at + 1 < mates.count ? mates[at + 1].thing : nil)
    }

    /// The page without the headings of groups in which nothing is left.
    var settled: ListPage {
        arranged(
            rows.filter { row in
                row.group.map { group in entries.contains { $0.under?.id == group.id && !$0.archived } } ?? true
            })
    }

    /// The page with a thing where it would stand, all that goes along with
    /// it. What it would stand beside may be gone meanwhile, or another device
    /// put it into the very group that is moved: then it stays.
    func moved(_ thing: ListThing, to landing: ListLanding) -> ListPage {
        guard let from = block(of: thing) else { return self }
        let beside: ListThing
        let after: Bool
        switch landing {
        case .home, .into(.project), .into(.workspace), .into(.agent): return self
        case .before(let other): (beside, after) = (other, false)
        case .after(let other): (beside, after) = (other, true)
        case .into(let into):
            guard case .group(let id) = into, let group = rows.lazy.compactMap(\.group).first(where: { $0.id == id })
            else { return self }
            // Its last one; in a folded group it is out of sight.
            guard let last = projects(of: id).last(where: { $0.thing != thing }), !folded.contains(id) else {
                return arranged(
                    Array(rows[..<from.lowerBound] + rows[from.upperBound...]), putting: thing.word, in: group)
            }
            (beside, after) = (last.thing, true)
        }
        guard beside != thing, let there = block(of: beside), !from.contains(there.lowerBound) else { return self }
        var rows = rows
        let own = rows[from]
        rows.removeSubrange(from)
        let at = after ? there.upperBound : there.lowerBound
        rows.insert(contentsOf: own, at: at > from.lowerBound ? at - from.count : at)
        guard case .project(let root) = thing, entries.first(where: { $0.root == root })?.top == nil else {
            return arranged(rows)
        }
        // It is of the group of the one beside it; beside a group, of none.
        return arranged(
            rows, putting: root,
            in: entries[self.rows[there.lowerBound].entry].under.flatMap { group in
                if case .group = beside { nil } else { group }
            })
    }
}

/// What is seen of the list while something in it is held, from the top down
/// and all in one measure.
struct ListSight {
    /// From where to where each row goes that is there, by what it goes by.
    var rows: [String: ClosedRange<CGFloat>]
    /// From where to where the list is in sight.
    var whole: ClosedRange<CGFloat>
    /// How tall that is which is held.
    var tall: CGFloat
    /// Whether rows of others stand over those of the page, and under them.
    var above = false, below = false
}

/// A thing of the list in a person's hand, over the rows as they are shown
/// meanwhile: what stood under it is in its own row, and that row is the room
/// where it would stand if it were let go of. `docs/cases/moving.txt` says
/// where that is, for both phones.
struct ListHold {
    let thing: ListThing
    /// The page as it was when it was taken, with all that is its own in one
    /// row.
    let home: ListPage
    /// The page as it is shown, with the room.
    private(set) var page: ListPage
    /// The heading it is held over: with that project it would make a group,
    /// or go into that one.
    private(set) var over: ListThing?
    /// It was held there long enough: let go, the two come together.
    private(set) var joins = false
    /// The place that is open for it.
    private(set) var room = ListLanding.home
    /// The one that was asked for last: it may be where it stood.
    private var asked = ListLanding.home
    /// The group it came from.
    private let group: String?
    /// It goes between all that stands by itself, and into groups.
    private let free: Bool

    /// The share of a heading at its top and at its foot over which it goes
    /// past, and does not come together with what is there.
    private static let edge: CGFloat = 0.28

    /// None for what has no other place to go to.
    init?(_ thing: ListThing, on page: ListPage) {
        guard let at = page.index(of: thing), page.mates(of: thing).contains(where: { $0.rows.contains(at) }) else {
            return nil
        }
        let entry = page.entries[page.rows[at].entry]
        if case .project = thing { free = entry.top == nil } else { free = false }
        group = free ? entry.group?.id : nil
        self.thing = thing
        home = page.arranged(page.rows.filter { !page.goes($0, with: thing) }, folding: thing.word)
        self.page = home
        // Out of its group it can always go.
        if group == nil, mates.isEmpty { return nil }
    }

    /// Where it stands once it is let go of.
    var landing: ListLanding { joins ? over.map(ListLanding.into) ?? room : room }

    /// It was held over a heading for long enough.
    mutating func join() { joins = over != nil }

    /// It is beside the list.
    mutating func leave() {
        (over, joins) = (nil, false)
        settle(.home)
    }

    /// What it goes past, as the rows stand now.
    private var mates: [ListPage.Block] { (free ? page.free : page.mates(of: thing)).filter { $0.thing != thing } }

    /// Its middle is held at this height, over the rows as they are seen.
    mutating func hover(at y: CGFloat, _ sight: ListSight) {
        let before = over
        over = nil
        defer { if over != before { joins = false } }
        guard let own = page.index(of: thing) else { return }
        let mates = mates
        let first = min(mates.first?.rows.lowerBound ?? own, own)
        let end = max(mates.last?.rows.upperBound ?? own, own + 1)
        // Beyond all it goes past, where others stand, it is let go home.
        guard let all = extent(first..<end, sight)?.span else { return settle(.home) }
        if y < all.lowerBound - sight.tall && (sight.above || others(page.rows[..<first]))
            || y > all.upperBound + sight.tall && (sight.below || others(page.rows[end...]))
        {
            return settle(.home)
        }
        guard !mates.isEmpty else { return }
        guard free else { return settle(mates, passed(mates, at: y, own, sight)) }
        // Over the room for it nothing changes.
        if let room = sight.rows[page.rows[own].id], room.contains(y) { return }
        let seen = mates.indices.compactMap { at in extent(mates[at].rows, sight, but: own).map { (at, $0.span) } }
        guard let last = seen.last else { return }
        // Between two of them, or under the last.
        guard let (at, span) = seen.first(where: { y < $0.1.upperBound }) else { return settle(mates, last.0 + 1) }
        guard y >= span.lowerBound else { return settle(mates, at) }
        let mate = mates[at]
        // Under its heading, unless that is over what is seen.
        if let heading = sight.rows[page.rows[mate.rows.lowerBound].id], y < heading.upperBound {
            let part = (y - heading.lowerBound) / (heading.upperBound - heading.lowerBound)
            return part < Self.edge ? settle(mates, at) : hover(mate, middle: part < 1 - Self.edge, mates, at)
        }
        if let within = within(mate) {
            return within.isEmpty ? settle(.home) : settle(within, passed(within, at: y, own, sight))
        }
        settle(mates, at + passed([mate], at: y, own, sight))
    }

    /// Whether other things stand in these rows: what is archived is none.
    private func others(_ rows: ArraySlice<ListRow>) -> Bool { rows.contains { !page.entries[$0.entry].archived } }

    /// It is held over a heading, past the edge at its top.
    private mutating func hover(_ mate: ListPage.Block, middle: Bool, _ mates: [ListPage.Block], _ at: Int) {
        let mine = mate.thing.word == group
        if middle, !mine {
            on(mate)
        } else if let within = within(mate) {
            if within.isEmpty { settle(.home) } else { settle(within, 0) }
        } else if case .project = mate.thing, mate.rows.count > 1 {
            // Its own rows follow: after it there is no place but under them.
            on(mate)
        } else {
            settle(mates, at + 1)
        }
    }

    /// It is on a heading; at home again on the one that stands by now where
    /// it was taken from.
    private mutating func on(_ mate: ListPage.Block) {
        if mate.rows.lowerBound == home.index(of: thing) { settle(.home) } else { over = mate.thing }
    }

    /// The projects of a group that is open; none for anything else.
    private func within(_ mate: ListPage.Block) -> [ListPage.Block]? {
        guard case .group(let id) = mate.thing, !page.folded.contains(id) else { return nil }
        return page.projects(of: id).filter { $0.thing != thing }
    }

    /// How many of these it is held past. Each makes way as the near edge of
    /// what is held goes past its middle; one that is not all in sight, as the
    /// middle of that goes past the middle of what is seen of it.
    private func passed(_ mates: [ListPage.Block], at y: CGFloat, _ own: Int, _ sight: ListSight) -> Int {
        let first =
            page.rows.firstIndex { sight.rows[$0.id].map { $0.upperBound > sight.whole.lowerBound } == true } ?? 0
        return mates.lastIndex { mate in
            guard let (span, whole) = extent(mate.rows, sight, but: own) else { return mate.rows.lowerBound < first }
            let reach = whole ? sight.tall / 2 : 0
            let middle = (span.lowerBound + span.upperBound) / 2
            return mate.rows.lowerBound > own ? y + reach > middle : y - reach >= middle
        }.map { $0 + 1 } ?? 0
    }

    /// From where to where rows are seen, and whether all of them are.
    private func extent(_ rows: Range<Int>, _ sight: ListSight, but own: Int? = nil)
        -> (span: ClosedRange<CGFloat>, whole: Bool)?
    {
        var (top, foot, whole) = (CGFloat.infinity, -CGFloat.infinity, true)
        for at in rows where at != own {
            let row = sight.rows[page.rows[at].id]
            whole =
                whole && row.map { sight.whole.contains($0.lowerBound) && sight.whole.contains($0.upperBound) } == true
            guard let row = row?.clamped(to: sight.whole), row.lowerBound < row.upperBound else { continue }
            (top, foot) = (min(top, row.lowerBound), max(foot, row.upperBound))
        }
        return top < foot ? (top...foot, whole) : nil
    }

    /// Opens the room after so many of these.
    private mutating func settle(_ mates: [ListPage.Block], _ place: Int) {
        settle(place > 0 ? .after(mates[place - 1].thing) : .before(mates[0].thing))
    }

    private mutating func settle(_ landing: ListLanding) {
        guard landing != asked else { return }
        asked = landing
        let there = home.moved(thing, to: landing)
        let same = there.rows.map(\.id) == home.rows.map(\.id) && there.group(over: thing) == home.group(over: thing)
        (room, page) = same ? (.home, home) : (landing, there)
    }
}
