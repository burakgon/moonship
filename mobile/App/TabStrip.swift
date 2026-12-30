import MoonshipBridge
import SwiftUI

extension Computer {
    /// Interactive agents installed on this computer, in its own order.
    var installedAgents: [String] {
        guard let catalog = projects.catalog else { return [] }
        return catalog.workspaceTasks ? catalog.taskAgents : catalog.agents.filter(AgentName.interactive.contains)
    }

    /// Whether this computer can talk with the agent in a chat (`chatAgents`).
    func canChat(_ agent: String) -> Bool {
        !agent.isEmpty && (projects.catalog?.chatAgents ?? []).contains(AgentName.chatName(agent))
    }

    /// The tabs beside the one in front: the Terminals open in its project in
    /// the computer's order, those on a branch too, and in a folder of no project
    /// all there. The keys go round the same. A wide screen keeps a Split's panes
    /// together under one tab.
    var tabOrder: [TerminalID] {
        guard let selected, !comes(in: selected) else { return selected.map { [$0] } ?? layout.ordered }
        return projects.strip(with: selected, in: layout.ordered) ?? layout.ordered
    }

    /// What comes in front once `front` has closed, of what is still `there`,
    /// by the tabs as they stood `before`: the other pane of its Split, or who
    /// opened it as a helper; then the nearest tab of its folder, and then the
    /// nearest of its strip. The next one before the last, as they move up.
    func comes(after front: TerminalID, before: Sidebar, there: Set<TerminalID>) -> TerminalID? {
        if let pane = before.rows.first(where: { $0.ids.contains(front) })?.ids.first(where: there.contains) {
            return pane
        }
        if let opener = before.parents[front], there.contains(opener) { return opener }
        let order = before.ordered
        for tabs in [projects.folder(with: front, in: order), projects.strip(with: front, in: order)] {
            guard let tabs, let at = tabs.firstIndex(of: front) else { continue }
            let nearest = tabs.enumerated().filter { there.contains($1) }.min { one, other in
                let (near, far) = (abs(one.offset - at), abs(other.offset - at))
                return near == far ? one.offset > other.offset : near < far
            }
            if let nearest { return nearest.element }
        }
        return nil
    }

    /// Whether what begins in that Terminal waits for its project, which is
    /// still being cloned: it is alone there, and nothing opens beside it.
    func comes(in terminal: TerminalID?) -> Bool {
        terminal != nil && projects.coming.contains { $0.terminal == terminal }
    }

    /// A Terminal's sign, in the strip and at the head of its pane.
    func sign(of terminal: Terminal) -> TabSign {
        let facts = terminal.facts
        let state = state(of: terminal.id)
        let agent = AgentName.maker(facts)?.program
        // A Terminal with no agent in it: its own symbol, as on the desktop.
        // One that has not told how it goes yet is there all the same.
        let shell =
            state == .quiet && agent == nil && layout.chats[terminal.id] == nil && facts.status.isEmpty
            && !facts.conversation
        return TabSign(sign: StatusGlyph.State(state), agent: agent, shell: shell)
    }

    /// Opens an agent as a new tab in the workspace of the tab in front.
    func openAgent(_ program: String) { openAgent(words: [program]) }

    /// Opens an agent by the words of `open`: `agent:claude@work --model …`.
    func openAgent(words: [String], opened: ((Terminal) -> Void)? = nil) {
        open(opening(words), opened: opened)
    }

    /// What asks for `words` in the workspace of the tab in front. Its row
    /// names it: new work in a project's own folder shares that folder with
    /// the project, and by the folder alone the tab opened in the first row.
    func opening(_ words: [String]) -> Request {
        if let item = projects.row(for: selected)?.workspace { return opening(words, in: item) }
        return .open(words, selectedTerminal?.workspaceFolder ?? "")
    }

    /// The same in the workspace given. A computer of before profiles looks
    /// for an agent outside its PATH only where it is asked by folder.
    func opening(_ words: [String], in item: ProjectWorkspace) -> Request {
        guard !projects.older, projects.profiles != nil else { return .open(words, item.folder) }
        return .openIn(item.id, words, item.folder)
    }
}

/// The workspace's tabs as one slim strip (0.33): in the bar's row, or in
/// the first row of a Duo's cover. Each tab its sign and its name; a long
/// press offers what the tab's menu has. New Tab and the workspace's places
/// are the bar's "+" and "…".
struct TabStrip: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet

    /// A Terminal's tab (a Split's on a wide screen), or a file's.
    private enum Chip: Hashable {
        case terminal(TerminalID)
        case file(UUID)
    }

    private struct Tab: Identifiable {
        let id: TerminalID
        let target: TerminalID
        let panes: Int
    }
    private struct FileTab: Identifiable {
        let terminal: Terminal
        let draft: ProjectDraft
        /// Its path among the files of all repositories.
        let path: String
        var id: UUID { draft.id }
    }

    private var files: [FileTab] {
        host.tabOrder.flatMap { id -> [FileTab] in
            guard let terminal = host.terminals[id] else { return [] }
            return terminal.projectDrafts.reversed().map {
                FileTab(terminal: terminal, draft: $0, path: host.path(of: $0, in: terminal))
            }
        }
    }

    /// What the tabs of the files with these paths are called: each by its
    /// name, and by as many of the folders before that as tell it from others.
    static func names(_ paths: [String]) -> [String] {
        paths.map { path in
            let parts = path.split(separator: "/")
            let others = paths.filter { $0 != path }.map { "/" + $0 }
            var name = ""
            for part in parts.reversed() {
                name = "/" + part + name
                if !others.contains(where: { $0.hasSuffix(name) }) { break }
            }
            return String(name.dropFirst())
        }
    }

    /// A wide screen shows a Split together: one tab for its panes. On a
    /// phone every pane is a tab of its own.
    private var tabs: [Tab] {
        let order = host.tabOrder.filter { host.terminals[$0] != nil }
        guard host.canShowPanes, !host.zoomed else { return order.map { Tab(id: $0, target: $0, panes: 1) } }
        let members = Set(order)
        var byPane = [TerminalID: Tab]()
        for row in host.layout.rows {
            let ids = row.ids.filter(members.contains)
            guard let first = ids.first else { continue }
            let target = host.selected.flatMap { ids.contains($0) ? $0 : nil } ?? first
            for id in ids { byPane[id] = Tab(id: first, target: target, panes: ids.count) }
        }
        return order.compactMap { id in
            guard let tab = byPane[id] else { return Tab(id: id, target: id, panes: 1) }
            return tab.id == id ? tab : nil
        }
    }

    /// The numbers of the first nine, in the order that the keys go by; none while no ⌘ is held.
    private var numbers: [TerminalID: Int] {
        guard fleet.numbersTabs, host.selected != nil else { return [:] }
        return Dictionary(
            host.tabOrder.prefix(9).enumerated().map { ($1, $0 + 1) }, uniquingKeysWith: { one, _ in one })
    }

    private var chips: [TabChips<Chip>.Item] {
        let numbers = numbers
        let terminals = tabs.compactMap { tab -> TabChips<Chip>.Item? in
            guard let terminal = host.terminals[tab.target] else { return nil }
            let sign = host.sign(of: terminal)
            // On a branch in a folder of its own, beside its project's.
            let apart = host.projects.row(for: tab.target)?.workspace.flatMap { $0.isApart ? $0 : nil }
            let on = apart?.branchOn.map { String(localized: "on \($0)") }
            return TabChips<Chip>.Item(
                id: .terminal(tab.id), title: title(tab, terminal), sign: sign.sign, agent: sign.agent,
                shell: sign.shell, testID: "workspace-tab-\(tab.id)",
                value: [on, host.subtitle(of: tab.target)].compactMap(\.self).joined(separator: ", "),
                branch: apart != nil, number: numbers[tab.id])
        }
        let files = files
        return terminals
            + zip(files, Self.names(files.map(\.path))).map { file, name in
                TabChips<Chip>.Item(
                    id: .file(file.draft.id), title: ReviewSource.visible(name), testID: "workspace-file-" + file.path,
                    symbol: file.draft.changed ? "pencil.circle.fill" : "doc.text")
            }
    }

    /// The tab in front: a file shown in a tab, else the Terminal's.
    private var selection: Binding<Chip> {
        Binding(
            get: {
                if let document = host.activeDocument { return .file(document.id) }
                let tab = tabs.first { $0.target == host.selected }
                return .terminal(tab?.id ?? host.selected ?? 0)
            },
            set: { chip in
                switch chip {
                case .terminal(let id):
                    guard let tab = tabs.first(where: { $0.id == id }), host.terminals[tab.target] != nil else {
                        return
                    }
                    fleet.select(host, tab.target)
                case .file(let id):
                    guard let file = files.first(where: { $0.id == id }) else { return }
                    host.showDocument(file.draft, in: file.terminal)
                }
            })
    }

    var body: some View {
        HStack(spacing: 0) {
            TabChips(tabs: chips, selected: selection, menu: { chip in AnyView(menu(chip)) })
                .accessibilityIdentifier("workspace-tabs")
            if host.selectedTerminal?.pendingOpen != nil || host.workspaceOpening != nil {
                ProgressView().controlSize(.small).frame(width: 36, height: 36)
                    .accessibilityLabel("Opening workspace").accessibilityIdentifier("terminal-opening")
            }
        }
        // The row keeps its height: past xxxLarge a tab's name is read in the menus and the list.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    /// A long press on a tab: the tab's own menu, as the list's rows have it.
    @ViewBuilder private func menu(_ chip: Chip) -> some View {
        switch chip {
        case .terminal(let id):
            if let tab = tabs.first(where: { $0.id == id }), host.terminals[tab.target] != nil {
                TerminalMenu(host: host, id: tab.target)
            }
        case .file(let id):
            if let file = files.first(where: { $0.id == id }) {
                Button("Close File", systemImage: "xmark") { host.closeDocument(file.draft, in: file.terminal) }
            }
        }
    }

    private func title(_ item: Tab, _ terminal: Terminal) -> String {
        let name = TabNames.title(terminal.called, folder: terminal.workspaceFolder)
        return item.panes > 1 ? "\(name) +\(item.panes - 1)" : name
    }
}

/// A tab's name as the strip says it (0.31): a bare shell is named by its
/// folder, "orbit zsh", never "sh" alone.
enum TabNames {
    static let shells: Set<String> = ["sh", "zsh", "bash", "fish", "dash", "ksh", "tcsh", "nu", "-zsh", "-bash"]

    static func title(_ name: String, folder: String) -> String {
        let bare = name.trimmingCharacters(in: .whitespaces)
        guard shells.contains(bare) else { return name }
        let place = (folder as NSString).lastPathComponent
        return place.isEmpty || place == "/" ? bare.trimmingCharacters(in: CharacterSet(charactersIn: "-")) : place + " " + bare.trimmingCharacters(in: CharacterSet(charactersIn: "-"))
    }
}
