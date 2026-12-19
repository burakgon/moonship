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

    /// The tabs of the workspace in front: its Terminals in the computer's
    /// order. A wide screen keeps a Split's panes together under one tab.
    var tabOrder: [TerminalID] { projects.row(for: selected)?.terminals ?? layout.ordered }

    /// Opens an agent as a new tab in the workspace of the tab in front.
    func openAgent(_ program: String) { openAgent(words: [program]) }

    /// Opens an agent by the words of `open`: `agent:claude@work --model …`.
    func openAgent(words: [String]) {
        let folder = selectedTerminal?.workspaceFolder ?? ""
        open(.open(words, folder))
    }
}

/// The strip of tabs under the title, as the desktop's: an icon that says
/// what goes on there, and the name. "+" stays at its end while it scrolls.
struct TabStrip: View {
    let host: Computer
    /// A short screen: the line is the top, thinner.
    var short = false
    /// No navigation bar over it: back (or the list) at its start, the
    /// workspace's menu at its end.
    var ends = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.horizontalSizeClass) private var widthClass
    @State private var choosing = false
    @State private var showingTabs = false
    @State private var after: (() -> Void)?
    /// How wide the column of the tabs is: the popover is no wider.
    @State private var column: CGFloat = 400
    private var wide: Bool { widthClass == .regular }

    private struct Tab: Identifiable {
        let id: TerminalID
        let target: TerminalID
        let panes: Int
    }
    private struct FileTab: Identifiable {
        let terminal: Terminal
        let draft: ProjectDraft
        var id: UUID { draft.id }
    }

    private var files: [FileTab] {
        host.tabOrder.flatMap { id -> [FileTab] in
            guard let terminal = host.terminals[id] else { return [] }
            return terminal.projectDrafts.reversed().compactMap {
                $0.inTab ? FileTab(terminal: terminal, draft: $0) : nil
            }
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

    private struct Front: Equatable {
        let id: TerminalID
        let name: String
    }
    private var front: Front? {
        guard let tab = tabs.first(where: { $0.target == host.selected }), let terminal = host.terminals[tab.target]
        else { return nil }
        return Front(id: tab.id, name: title(tab, terminal))
    }

    /// The line's height: thinner on a short screen, where every row of the
    /// terminal counts.
    private var line: CGFloat { short ? 40 : 44 }
    private var chip: CGFloat { short ? 30 : 34 }

    var body: some View {
        if wide { strip } else { phoneLine }
    }

    /// A phone's line (0.31): back, the tab in front with its whole name
    /// cut only at its end, "N tabs" for the rest and the workspace's
    /// places, and the chat's and the tab's menu.
    private var phoneLine: some View {
        let count = tabs.count
        return HStack(spacing: 0) {
            if ends { start }
            if let tab = tabs.first(where: { $0.target == host.selected }), let terminal = host.terminals[tab.target] {
                // The tab in front, by its name: a press opens the tabs too.
                Button {
                    host.selectedTerminal?.keyboard = false
                    showingTabs = true
                } label: {
                    HStack(spacing: 7) {
                        TabIcon(host: host, id: terminal.id)
                        Text(verbatim: title(tab, terminal)).lineLimit(1).truncationMode(.tail)
                    }
                    .font(.subheadline.weight(.semibold)).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .padding(.leading, ends ? 2 : 14).frame(maxWidth: .infinity, minHeight: line, alignment: .leading)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityValue(Text(verbatim: host.subtitle(of: terminal.id)))
                .accessibilityAddTraits(.isSelected)
                .accessibilityIdentifier("workspace-tab-\(tab.id)")
            } else {
                Spacer(minLength: 0)
            }
            if host.selectedTerminal?.pendingOpen != nil || host.workspaceOpening != nil {
                ProgressView().controlSize(.small).frame(width: 36, height: line)
                    .accessibilityLabel("Opening workspace").accessibilityIdentifier("terminal-opening")
            }
            Button {
                host.selectedTerminal?.keyboard = false
                showingTabs = true
            } label: {
                Text(count == 1 ? "1 tab" : "\(count) tabs").font(.subheadline.weight(.medium))
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .padding(.horizontal, 12).frame(height: chip)
                    .background(theme.onGround, in: .capsule)
                    .frame(minHeight: line).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.horizontal, 4)
            .accessibilityHint(Text("The workspace's tabs and its places"))
            .accessibilityIdentifier("workspace-tabs-count")
            if ends, let terminal = host.selectedTerminal {
                WorkspaceMenu(host: host, terminal: terminal, places: false).labelStyle(.iconOnly)
                    .font(.system(size: 17)).frame(width: 40, height: line).contentShape(.rect)
                    .padding(.trailing, 4)
            }
        }
        .frame(height: line)
        .sheet(isPresented: $showingTabs, onDismiss: {
            let next = after
            after = nil
            next?()
        }) {
            WorkspaceTabsSheet(host: host) { after = $0 }
        }
        .sheet(isPresented: $choosing) {
            NewTabSheet(host: host, popover: nil) { next in
                after = next
                choosing = false
            }
            .onDisappear {
                let next = after
                after = nil
                next?()
            }
        }
        .onChange(of: fleet.newTabRequested) { _, asked in
            guard asked else { return }
            fleet.newTabRequested = false
            if host.profile.mode == .moonship { choosing = true } else { fleet.newTerminal(on: host) }
        }
    }

    private var strip: some View {
        HStack(spacing: 0) {
            if ends { start }
            ScrollViewReader { reader in
                ScrollView(.horizontal) {
                    HStack(spacing: 4) {
                        ForEach(tabs) { tab($0).id($0.id) }
                        ForEach(files) { fileTab($0).id($0.id) }
                    }
                    .padding(.horizontal, 10)
                }
                .scrollIndicators(.hidden).scrollBounceBehavior(.basedOnSize)
                .scrollEdgeEffectHidden(true, for: .all)
                .accessibilityIdentifier("workspace-tabs")
                // The tab in front, also when it joins the strip after it is chosen.
                .onChange(of: front, initial: true) { was, now in
                    // In the middle: its width changes with what goes on there.
                    // The last one cannot stand there, so one that got another
                    // name is brought back whole.
                    if let now { reader.scrollTo(now.id, anchor: was?.id == now.id && was != now ? nil : .center) }
                }
            }
            // Always in sight, however many tabs there are.
            if host.online { newTab.padding(.trailing, ends ? 0 : 4) }
            if ends, let terminal = host.selectedTerminal {
                WorkspaceMenu(host: host, terminal: terminal).labelStyle(.iconOnly)
                    .font(.system(size: 17)).frame(width: 40, height: line).contentShape(.rect)
                    .padding(.trailing, 4)
            }
        }
        .frame(height: line)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { column = $0 }
    }

    @ViewBuilder private func tab(_ item: Tab) -> some View {
        if let terminal = host.terminals[item.target] {
            let selected = host.activeDocument == nil && host.selected == item.target
            Button {
                guard host.terminals[item.target] === terminal else { return }
                fleet.select(host, item.target)
            } label: {
                HStack(spacing: 7) {
                    TabIcon(host: host, id: terminal.id).foregroundStyle(selected ? .primary : Ink.secondary)
                    Text(verbatim: title(item, terminal))
                        .lineLimit(1).truncationMode(.tail).frame(maxWidth: 170, alignment: .leading)
                }
                .font(.subheadline.weight(selected ? .medium : .regular))
                // The row is 44 high: past xxxLarge a press and hold shows the name large.
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .foregroundStyle(selected ? Color.primary : Ink.secondary)
                .padding(.horizontal, 12).frame(height: chip)
                .background(selected ? theme.onGround : .clear, in: .rect(cornerRadius: 11))
                .frame(minHeight: line).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("workspace-tab-\(item.id)")
            .accessibilityShowsLargeContentViewer {
                Text(verbatim: title(item, terminal))
            }
            .accessibilityValue(Text(verbatim: host.subtitle(of: terminal.id)))
            .accessibilityAddTraits(selected ? .isSelected : [])
            .contextMenu { TerminalMenu(host: host, id: terminal.id) }
        }
    }

    private func title(_ item: Tab, _ terminal: Terminal) -> String {
        let name = TabNames.title(terminal.facts.displayName, folder: terminal.workspaceFolder)
        return item.panes > 1 ? "\(name) +\(item.panes - 1)" : name
    }

    private func fileTab(_ item: FileTab) -> some View {
        let selected = host.activeDocument === item.draft
        let name = (item.draft.file.path as NSString).lastPathComponent
        return Button {
            host.showDocument(item.draft, in: item.terminal)
        } label: {
            HStack(spacing: 7) {
                Image(systemName: item.draft.changed ? "pencil.circle.fill" : "doc.text").font(.system(size: 14))
                Text(verbatim: ReviewSource.visible(name)).lineLimit(1).truncationMode(.middle)
                    .frame(maxWidth: 150, alignment: .leading)
            }
            .font(.subheadline).foregroundStyle(selected ? Color.primary : Ink.secondary)
            .padding(.horizontal, 12).frame(height: chip)
            .background(selected ? theme.onGround : .clear, in: .rect(cornerRadius: 11))
            .frame(minHeight: line).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("workspace-file-" + item.draft.file.path)
        .contextMenu {
            Button("Close file", systemImage: "xmark") { host.closeDocument(item.draft, in: item.terminal) }
                .disabled(item.draft.busy)
        }
    }

    /// The start of a line with no bar over it: back to the list, with how
    /// many wait there, on a phone; the list again where it was put away.
    @ViewBuilder private var start: some View {
        if !wide {
            let waiting = fleet.waiting(besides: host)
            Button {
                fleet.compactColumn = .sidebar
            } label: {
                HStack(spacing: 2) {
                    Image(systemName: "chevron.left").font(.system(size: 17, weight: .semibold))
                }
                .padding(.leading, 10).padding(.trailing, 6).frame(minWidth: 40, minHeight: line).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(
                waiting > 0 ? String(localized: "Workspaces, \(waiting) waiting") : String(localized: "Workspaces")
            )
            .accessibilityIdentifier("workspace-back")
        } else if fleet.visibility == .detailOnly {
            Button("Show list", systemImage: "sidebar.left") { fleet.visibility = .all }
                .labelStyle(.iconOnly).font(.system(size: 17)).frame(width: 44, height: line).contentShape(.rect)
                .accessibilityIdentifier("show-list")
        }
    }

    /// "+": a Terminal at once where the computer has no Moonship, else the
    /// sheet New tab (a popover on a wide screen).
    private var newTab: some View {
        ZStack {
            if host.selectedTerminal?.pendingOpen != nil || host.workspaceOpening != nil {
                ProgressView().controlSize(.small).frame(width: 40, height: line)
                    .accessibilityLabel("Opening workspace").accessibilityIdentifier("terminal-opening")
            } else {
                Button {
                    if host.profile.mode == .moonship {
                        // The keyboard goes down under "+", as for Compose:
                        // a start asked first keeps Open in sight.
                        host.selectedTerminal?.keyboard = false
                        choosing = true
                    } else {
                        fleet.newTerminal(on: host)
                    }
                } label: {
                    Image(systemName: "plus").font(.system(size: 17, weight: .regular)).foregroundStyle(Ink.secondary)
                        .frame(width: 40, height: line).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .disabled(!host.canInteract)
                .accessibilityLabel("New tab").accessibilityIdentifier("workspace-new-tab")
            }
        }
        .popover(isPresented: $choosing, arrowEdge: .top) {
            NewTabSheet(host: host, popover: wide ? min(400, max(280, column - 16)) : nil) { next in
                after = next
                choosing = false
            }
            .onDisappear {
                // What was chosen opens once the sheet is away.
                let next = after
                after = nil
                next?()
            }
        }
    }
}

/// What goes on in a tab, the same marks as the list.
struct TabIcon: View {
    let host: Computer
    let id: TerminalID

    var body: some View {
        let facts = host.facts[id] ?? Facts(id: id)
        let state = host.state(of: id)
        Group {
            if state != .quiet {
                WorkspaceSignal(state: state, size: 16)
            } else if host.layout.chats[id] != nil {
                Image(systemName: "bubble.left").font(.system(size: 13))
            } else if !facts.status.isEmpty || facts.conversation {
                Image(systemName: "sparkle").font(.system(size: 13))
            } else {
                Text(verbatim: "›_").font(.system(size: 13, weight: .semibold, design: .monospaced))
                    .fixedSize()
            }
        }
        .frame(minWidth: 16, minHeight: 16)
    }
}
