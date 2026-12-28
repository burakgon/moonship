import MoonshipBridge
import SwiftUI

/// What of a row is pressed.
enum ListPress {
    /// The row itself: all of it that is no button.
    case name
    /// The arrow of a drawer, for a look inside.
    case arrow
    /// New work in a project.
    case add
    /// The sign of a drawer that is shut.
    case sign
}

/// What a press in the list leads to.
enum ListLead {
    /// A Terminal: at once, or once its computer answers.
    case tab(TerminalID)
    /// The page where new work in this project is written, or in none.
    case page
    /// The same at the folder of a piece of work that has nothing open.
    case folder(ProjectWorkspace)
    /// A project on its way, or what was asked for where it failed.
    case coming(ComingProject)
    /// A start on its way, or what was written where it failed.
    case start(Starting)
    /// The drawer, and nothing else.
    case open, shut
    /// All its older rows.
    case more
    /// Nothing is there to go to.
    case none
}

extension ListPage {
    /// What a press on a row leads to. None starts a Terminal by itself.
    func lead(_ press: ListPress, _ row: ListRow) -> ListLead {
        let drawer = drawers[row.drawer]
        guard row.kind != .project else { return lead(press, drawer, row.door) }
        guard press == .name else { return .none }
        switch row.kind {
        case .agent(let n): return .tab(drawer.entries[row.entry].agents[n].id)
        case .helper(let n): return .tab(drawer.entries[row.entry].helpers[n].id)
        case .task, .folder: return lead(drawer.entries[row.entry])
        case .older: return .more
        case .project, .away, .sessions: return .none
        }
    }

    private func lead(_ press: ListPress, _ drawer: ListDrawer, _ door: ListRow.Door) -> ListLead {
        switch press {
        case .arrow:
            return switch door {
            case .open: .shut
            case .shut: .open
            case .none: .none
            }
        case .sign:
            guard door == .shut else { return .none }
            return switch drawer.sum.wants {
            case .tab(let agent): .tab(agent.id)
            case .start(let start): .start(start)
            case nil: .none
            }
        case .add: return drawer.kind == .coming || drawer.kind == .shells ? .none : .page
        case .name:
            if let coming = drawer.coming {
                return drawer.entries.first?.agents.first.map { .tab($0.id) } ?? .coming(coming)
            }
            return drawer.last.map(ListLead.tab) ?? (drawer.kind == .shells ? .none : .page)
        }
    }

    /// A piece of work leads back to the tab the person used in it last, or
    /// to its agent where that wants them or others have rows under it. A branch
    /// that has several always leads back: each of those has a row of its own.
    private func lead(_ entry: ListEntry) -> ListLead {
        if let start = entry.start { return .start(start) }
        if let one = entry.one, entry.agents.count > 1 || one.state.wants { return .tab(one.id) }
        if let last = entry.last ?? entry.agents.first?.id { return .tab(last) }
        // No tab is there to go to, and none is opened unasked.
        return entry.row.workspace.map { entry.place == .loose ? .none : .folder($0) } ?? .none
    }
}

extension ListDrawer {
    /// The conversation the person last wrote in, or where there is none the
    /// Terminal they last looked at: what a press on its name leads to. What was
    /// put away is gone to only where there is nothing else, and so is what an
    /// agent or a scheduled task began, where they wrote nothing.
    var last: TerminalID? {
        if kind == .shells { return front }
        let put = blocks.filter { $0.put != nil }.flatMap(\.rows)
        let agents = Set(put.compactMap { ListPage.terminal(of: $0, entries[$0.entry]) })
        let works = Set(put.filter { $0.kind == .task || $0.kind == .folder }.map(\.entry))
        // A piece of work is as late as its row says; of several agents in it
        // each has its own time beside that. The one in front was looked at
        // last: a computer tells that no more often than once a minute.
        let talks = entries.flatMap { entry in
            entry.agents.filter(\.talks).map { agent in
                let row = entry.each ? agent.time : entry.time.or(later: agent.time)
                let theirs = row.wrote <= time.wrote
                return (
                    id: agent.id, here: (agents.contains(agent.id) ? 0 : 2) + (theirs ? 1 : 0), wrote: row.wrote,
                    looked: entry.front && entry.last == agent.id ? .max : row.looked, own: agent.time
                )
            }
        }
        let talk = talks.max { a, b in
            (a.here, a.wrote, a.own.wrote, a.looked, a.own.looked, b.id)
                < (b.here, b.wrote, b.own.wrote, b.looked, b.own.looked, a.id)
        }
        if let talk { return talk.id }
        let open = entries.enumerated().filter { $0.element.last != nil }.map { at, entry in
            (at: at, here: works.contains(at) ? 0 : 1, front: entry.front ? 1 : 0, entry: entry)
        }
        return open.max { a, b in
            (a.here, a.front, a.entry.time.looked, b.at) < (b.here, b.front, b.entry.time.looked, a.at)
        }?.entry.last
    }
}

extension Fleet {
    /// Does what a press in the list leads to. `opens`: its drawer was shut and
    /// opens with it. `writes`: new work was asked for, and the keyboard comes
    /// with its page.
    func follow(_ lead: ListLead, of drawer: ListDrawer, opens: Bool = false, writes: Bool = false) {
        guard let host = computers.first(where: { $0.id == drawer.host }) else { return }
        if opens { withAnimation(.snappy) { list.open(drawer.id) } }
        switch lead {
        case .open: withAnimation(.snappy) { list.open(drawer.id) }
        case .shut: withAnimation(.snappy) { list.shut(drawer.id) }
        case .more: withAnimation(.snappy) { list.more(drawer.id) }
        case .tab(let id): show(id, on: host)
        case .folder(let item): openPage(at: item, on: host)
        case .start(let start): open(start)
        case .coming(let coming): open(coming, on: host)
        case .page:
            if drawer.kind == .loose {
                startLoose(on: host)
            } else if let item = drawer.item, !writes {
                openPage(of: item, on: host)
            } else {
                startWork(on: host, in: drawer.item)
            }
        case .none: break
        }
    }

    /// A Terminal in front: at once, or as soon as its computer, which is
    /// reached meanwhile, has it.
    func show(_ id: TerminalID, on host: Computer) {
        panel = nil
        if host.terminals[id] != nil {
            select(host, id)
        } else {
            host.selected = id
            show(host)
        }
        if !host.online { reconnect(host) }
    }
}
