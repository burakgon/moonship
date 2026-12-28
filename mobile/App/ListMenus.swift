import MoonshipBridge
import SwiftUI

/// What the rows of the list offer beside where a press leads: as the menu of
/// a row that is held, and `flat` as VoiceOver's actions, which have no menus
/// in them. A computer that is away can be asked for none of it.
extension WorkspaceList {
    /// Of a drawer: new work in it, what holds of its project, and what can be
    /// done with the project's own folder.
    @ViewBuilder func headingMenu(_ row: ListRow, of page: ListPage, on host: Computer, flat: Bool = false) -> some View
    {
        let drawer = page.drawers[row.drawer]
        switch drawer.kind {
        case .coming: EmptyView()
        case .shells: if host.online { shellItems(host) }
        case .project, .loose:
            if host.online {
                Section {
                    Button("New Work…", systemImage: "plus") {
                        fleet.follow(page.lead(.add, row), of: drawer, writes: true)
                    }
                }
                if drawer.kind == .project { projectItems(drawer, on: host, flat: flat) }
            }
        }
        if !flat, row.door != .none {
            Section {
                Button(
                    row.door == .shut ? String(localized: "Show Project") : String(localized: "Fold Project"),
                    systemImage: row.door == .shut ? "chevron.right" : "chevron.down"
                ) {
                    fleet.follow(page.lead(.arrow, row), of: drawer)
                }
            }
        }
    }

    @ViewBuilder private func projectItems(_ drawer: ListDrawer, on host: Computer, flat: Bool) -> some View {
        let own = drawer.entries.first { $0.place == .own }
        let item = own?.row.workspace
        let shelves = host.projects.catalog?.shelves == true
        Section {
            if shelves {
                // On top of the list, for every device: a conversation that is
                // pinned in it is so by its own row.
                Button(
                    drawer.pinned ? "Unpin" : "Pin to Top", systemImage: drawer.pinned ? "pin.slash" : "pin"
                ) {
                    marking.flag(host, drawer.root, .pinned, !drawer.pinned)
                }
            }
            if drawer.archived {
                Button("Restore", systemImage: "tray.and.arrow.up") {
                    marking.flag(host, drawer.root, .archived, false, done: String(localized: "Restored to the list."))
                }
            } else if shelves {
                Button("Archive", systemImage: "archivebox") {
                    marking.flag(
                        host, drawer.root, .archived, true,
                        done: String(localized: "Archived. Its folder and Terminals stay as they are."))
                }
            }
            if let item { renameItem(item, on: host) }
            if let own { SleepItem(host: host, terminals: own.row.terminals, flat: flat, say: marking.say) }
        }
        if let item {
            startItems(item, on: host, flat: flat)
            removeItem(item, on: host)
        }
    }

    /// Of a row under a heading.
    @ViewBuilder func menu(_ row: ListRow, _ entry: ListEntry, on host: Computer, flat: Bool = false) -> some View {
        if row.kind == .task, let start = entry.start {
            if start.failure != nil {
                Button("Try Again…", systemImage: "arrow.counterclockwise") { fleet.open(start) }
                Button("Dismiss", systemImage: "xmark", role: .destructive) { fleet.giveUp(start) }
            }
        } else if host.online {
            switch row.kind {
            case .agent(let n):
                let id = entry.agents[n].id
                tabMenu(
                    host, id, mark: host.marked(row, entry), mute: host.muted(row, entry),
                    pins: row.pinned ? host.layout.pins(of: id) : [], flat: flat)
            case .helper(let n): tabMenu(host, entry.helpers[n].id, mark: nil, flat: flat)
            case .task: taskMenu(entry, host.marked(row, entry), on: host, flat: flat)
            case .folder:
                if let item = entry.row.workspace, !item.isGone {
                    Button("New Tab", systemImage: "plus") { fleet.openProject(item, on: host) }
                }
                if let shell = entry.row.terminals.first { TurnItem(host: host, terminal: shell, flat: flat) }
                SleepItem(host: host, terminals: entry.row.terminals, flat: flat, say: marking.say)
            case .project, .older, .away, .sessions: EmptyView()
            }
        }
    }

    /// Of a piece of work: how to put it away, itself, what starts from it, and
    /// taking it away. What works in the project's own folder has no files of
    /// its own: it is closed, as from its tabs, and its row goes with it.
    @ViewBuilder private func taskMenu(_ entry: ListEntry, _ mark: MarkedRow?, on host: Computer, flat: Bool)
        -> some View
    {
        let open = entry.row.terminals.filter { host.terminals[$0] != nil }
        if let mark { RowMarkItems(host: host, row: mark, marking: marking, grouped: !flat) { ask(host, mark) } }
        Section {
            UnreadItem(host: host, terminals: open)
            pinItem(open.filter(host.layout.pins.contains), open.first, on: host)
            if let item = entry.row.workspace { renameItem(item, on: host) }
            if let mark, host.keepsList { MuteItem(host: host, row: mark, marking: marking) }
            SleepItem(host: host, terminals: entry.row.terminals, flat: flat, say: marking.say)
        }
        if let item = entry.row.workspace {
            startItems(item, on: host, flat: flat)
            if entry.apart { removeItem(item, on: host) }
        }
        if !entry.apart {
            let tabs = open.filter { host.layout.parents[$0].map { !open.contains($0) } ?? true }
            if let first = entry.one?.id ?? tabs.first {
                Section { closeItem(first, with: tabs.filter { $0 != first }, on: host) }
            }
        }
    }

    /// Of one tab, an agent's or a Helper's: how to put it away where it stands
    /// for itself, then its name and closing it. `mute`: the row whose
    /// notifications are muted there. `pins`: what holds its row on top.
    @ViewBuilder func tabMenu(
        _ host: Computer, _ id: TerminalID, mark: MarkedRow?, mute: MarkedRow? = nil, pins: [TerminalID] = [],
        flat: Bool = false
    ) -> some View {
        if host.online {
            if let mark { RowMarkItems(host: host, row: mark, marking: marking, grouped: !flat) { ask(host, mark) } }
            Section {
                UnreadItem(host: host, terminals: [id])
                TurnItem(host: host, terminal: id, flat: flat)
            }
            if host.terminals[id] != nil {
                Section {
                    pinItem(pins, on: host)
                    Button("Rename Tab…", systemImage: "pencil") { fleet.rename(id, on: host) }
                    CopyNumberItem(host: host, id: id, say: marking.say)
                    if let mute, host.keepsList { MuteItem(host: host, row: mute, marking: marking) }
                    SleepItem(host: host, terminals: [id], flat: flat, say: marking.say)
                }
                Section { closeItem(id, on: host) }
            } else if let mute, host.keepsList {
                MuteItem(host: host, row: mute, marking: marking)
            }
        }
    }

    /// Takes away all that holds a row on top of its project, or holds it there
    /// by a Terminal that is open in it (`first`).
    @ViewBuilder private func pinItem(_ pins: [TerminalID], _ first: TerminalID? = nil, on host: Computer) -> some View
    {
        if !pins.isEmpty {
            Button("Unpin", systemImage: "pin.slash") { for id in pins { host.perform(.pin(id, false)) } }
        } else if let first {
            Button("Pin to Top", systemImage: "pin") { host.perform(.pin(first, true)) }
        }
    }

    /// Closes a tab, or all that is open in one row, after the question that a
    /// program at work asks for. Nothing is deleted with it, so it is not red.
    private func closeItem(_ id: TerminalID, with others: [TerminalID] = [], on host: Computer) -> some View {
        Button("Close", systemImage: "xmark") { fleet.closeTab(host, id: id, with: others, file: false) }
    }

    @ViewBuilder private func renameItem(_ item: ProjectWorkspace, on host: Computer) -> some View {
        if host.projects.catalog?.workspaceTasks == true {
            Button("Rename Workspace…", systemImage: "pencil") {
                fleet.panel = .name(.workspace(host.id, item.id.word))
            }
        }
    }

    /// What starts from a workspace.
    private func startItems(_ item: ProjectWorkspace, on host: Computer, flat: Bool) -> some View {
        Section {
            Button("New Tab", systemImage: "plus") { fleet.openProject(item, on: host) }
            if host.projects.canStart(in: item) {
                Button("New Workspace from Here…", systemImage: "arrow.triangle.branch") {
                    fleet.startBranch(from: item, on: host)
                }
            }
            JoinItems(host: host, item: item, marking: marking, flat: flat)
        }
    }

    /// Taking a workspace away, with its folder and its branch, or a project out
    /// of Moonship.
    private func removeItem(_ item: ProjectWorkspace, on host: Computer) -> some View {
        Section {
            // Asked beside the row, with what goes and what stays.
            let delete = { deleting = RowAsk(host: host.id, row: .workspace(item.id.word)) }
            if item.canDelete {
                Button("Delete…", systemImage: "trash", role: .destructive, action: delete)
            } else {
                Button(
                    host.removesProject(item) ? "Remove from Moonship…" : "Remove from List…",
                    systemImage: "minus.circle", role: .destructive, action: delete)
            }
        }
    }
}

/// The menu of a row that is held. It stays as it was when the finger came
/// down, whatever the list is told meanwhile: where a menu is made anew while
/// a finger is on it, that press is lost.
private struct RowMenu<Items: View>: ViewModifier {
    @ViewBuilder let items: () -> Items
    @Environment(Fleet.self) private var fleet

    func body(content: Content) -> some View {
        content.contextMenu { Held(items: items).equatable().id(fleet.hand.touches) }
    }
}

/// Views as they were when they came into sight. What of them looks for itself
/// is kept apart from the rest for the same reason, as in `MuteItem`.
struct Held<Items: View>: View, Equatable {
    @State private var items: Items

    init(@ViewBuilder items: () -> Items) { _items = State(initialValue: items()) }

    nonisolated static func == (a: Self, b: Self) -> Bool { true }

    var body: some View { items }
}

extension View {
    /// The menu of a row of the list.
    func rowMenu<Items: View>(@ViewBuilder _ items: @escaping () -> Items) -> some View {
        modifier(RowMenu(items: items))
    }
}
