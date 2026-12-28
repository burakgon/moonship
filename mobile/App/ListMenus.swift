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
            pinItem(drawer.pinned || own?.pinned == true, own, on: host, project: shelves ? drawer : nil)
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
        if let item { workItems(item, on: host, flat: flat) }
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
                tabMenu(
                    host, entry.agents[n].id, mark: host.marked(row, entry), mute: host.muted(row, entry), flat: flat)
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
    /// taking it away.
    @ViewBuilder private func taskMenu(_ entry: ListEntry, _ mark: MarkedRow?, on host: Computer, flat: Bool)
        -> some View
    {
        if let mark { RowMarkItems(host: host, row: mark, marking: marking, grouped: !flat) { ask(host, mark) } }
        Section {
            pinItem(entry.pinned, entry, on: host, project: nil)
            if let item = entry.row.workspace { renameItem(item, on: host) }
            if let mark, host.keepsList { MuteItem(host: host, row: mark, marking: marking) }
            SleepItem(host: host, terminals: entry.row.terminals, flat: flat, say: marking.say)
        }
        if let item = entry.row.workspace { workItems(item, on: host, flat: flat) }
    }

    /// Of one tab, an agent's or a Helper's: how to put it away where it stands
    /// for itself, then its name and closing it. `mute`: the row whose
    /// notifications are muted there.
    @ViewBuilder func tabMenu(
        _ host: Computer, _ id: TerminalID, mark: MarkedRow?, mute: MarkedRow? = nil, flat: Bool = false
    ) -> some View {
        if host.online {
            if let mark { RowMarkItems(host: host, row: mark, marking: marking, grouped: !flat) { ask(host, mark) } }
            Section { TurnItem(host: host, terminal: id, flat: flat) }
            if host.terminals[id] != nil {
                Section {
                    Button("Rename Tab…", systemImage: "pencil") { fleet.rename(id, on: host) }
                    CopyNumberItem(host: host, id: id, say: marking.say)
                    if let mute, host.keepsList { MuteItem(host: host, row: mute, marking: marking) }
                    SleepItem(host: host, terminals: [id], flat: flat, say: marking.say)
                }
                Section {
                    Button("Close Tab", systemImage: "xmark", role: .destructive) {
                        fleet.closeTab(host, id: id, file: false)
                    }
                }
            } else if let mute, host.keepsList {
                MuteItem(host: host, row: mute, marking: marking)
            }
        }
    }

    /// Holds a project on top of the list, for every device of a computer that
    /// keeps that (`project`), or a row on top of its project: by a Terminal
    /// that is open in it. And takes away all that does.
    @ViewBuilder private func pinItem(
        _ pinned: Bool, _ entry: ListEntry?, on host: Computer, project: ListDrawer?
    ) -> some View {
        let terminal = entry?.row.terminals.first { host.terminals[$0] != nil }
        if pinned {
            Button("Unpin", systemImage: "pin.slash") {
                if let project, project.pinned { marking.flag(host, project.root, .pinned, false) }
                for id in entry?.row.terminals ?? [] where host.layout.pins.contains(id) {
                    host.perform(.pin(id, false))
                }
            }
        } else if project != nil || terminal != nil {
            Button("Pin to Top", systemImage: "pin") {
                if let project {
                    marking.flag(host, project.root, .pinned, true)
                } else if let terminal {
                    host.perform(.pin(terminal, true))
                }
            }
        }
    }

    @ViewBuilder private func renameItem(_ item: ProjectWorkspace, on host: Computer) -> some View {
        if host.projects.catalog?.workspaceTasks == true {
            Button("Rename Workspace…", systemImage: "pencil") {
                fleet.panel = .name(.workspace(host.id, item.id.word))
            }
        }
    }

    /// What starts from a workspace, and taking it away.
    @ViewBuilder private func workItems(_ item: ProjectWorkspace, on host: Computer, flat: Bool) -> some View {
        Section {
            Button("New Tab", systemImage: "plus") { fleet.openProject(item, on: host) }
            if host.projects.canStart(in: item) {
                Button("New Workspace from Here…", systemImage: "arrow.triangle.branch") {
                    fleet.startBranch(from: item, on: host)
                }
            }
            JoinItems(host: host, item: item, marking: marking, flat: flat)
        }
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
