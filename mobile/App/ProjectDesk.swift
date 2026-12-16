import MoonshipBridge
import SwiftUI

/// Keep the selected grid in one slot. Narrow windows tuck the inspector
/// away first. The existing pane fitter still owns splits and browser docks.
struct ProjectDesk: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var inspector = true

    var body: some View {
        GeometryReader { proxy in
            let width = proxy.size.width
            let immersive = host.fullScreen && host.selectedTerminal != nil && !host.overview.open
            let sidebar = fleet.visibility != .detailOnly && !immersive
            let listWidth = type.isAccessibilitySize ? 288 : max(212, min(260, (width * 0.19).rounded()))
            let toolWidth = max(236, min(318, (width * 0.215).rounded()))
            let center = width - 50 - (sidebar ? listWidth : 0) - toolWidth
            let preview = host.browser.dockedTo != nil && host.browser.dockedTo == host.selected
            let split = host.activeDocument == nil && (host.group?.ids.count ?? 0) > 1
            let fits = !type.isAccessibilitySize && width >= 940 && center >= (preview ? 800 : split ? 548 : 364)
            let showTools = !immersive && inspector && fits
            VStack(spacing: 0) {
                HStack(spacing: 0) {
                    if !immersive {
                        ProjectRail(sidebar: sidebar)
                        Divider()
                    }
                    if sidebar {
                        TerminalList(narrow: true, desktop: true).frame(width: listWidth)
                        Divider()
                    }
                    VStack(spacing: 0) {
                        if !immersive {
                            WorkspaceTabs(host: host, offerInspector: fits && !showTools) {
                                inspector = true
                            }
                            Divider()
                        }
                        MainArea(host: host, titleAtLeadingEdge: false, desktop: true)
                            .id(host.id)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                    .background(theme.sheet)
                    if showTools {
                        Divider()
                        ProjectInspector(host: host) { inspector = false }
                            .frame(width: toolWidth)
                    }
                }
                if !immersive {
                    Divider()
                    WorkspaceStatus(host: host)
                }
            }
            .buttonStyle(.plain)
            .background(theme.backdrop)
        }
    }
}

/// A 44-point hit area surrounds a quiet, compact symbol. Keep the
/// native large-content viewer available without inflating the rail.
struct DeskButton: View {
    let title: LocalizedStringKey
    let symbol: String
    let id: String
    var selected = false
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 16, weight: .medium))
                .foregroundStyle(selected ? .primary : .secondary)
                .frame(width: 33, height: 33)
                .background(selected ? Color.primary.opacity(0.1) : .clear, in: .rect(cornerRadius: 8))
                .frame(width: 44, height: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityIdentifier(id)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityShowsLargeContentViewer { Label(title, systemImage: symbol) }
        .help(title)
        .hoverEffect(.highlight)
    }
}

struct ProjectButtons: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        DeskButton(title: "Agent Inbox", symbol: "bubble.left.and.bubble.right", id: "rail-agents") {
            fleet.panel = .agentInbox
        }
        if let host = fleet.current, host.profile.mode == .moonship {
            DeskButton(title: "Workspace board", symbol: "rectangle.split.3x1", id: "rail-board") {
                fleet.panel = .board(host.id)
            }
            DeskButton(title: "GitHub tasks", symbol: "checklist", id: "rail-tasks") {
                fleet.panel = .githubTasks(host.id)
            }
            DeskButton(title: "Bots", symbol: "cpu", id: "rail-bots") {
                fleet.panel = .bots(host.id)
            }
        }
        DeskButton(title: "Activity", symbol: "bell", id: "rail-activity") {
            fleet.panel = .activity
        }
        .overlay(alignment: .topTrailing) {
            if !fleet.attention.isEmpty {
                Circle().fill(StatusInk.waiting.color).frame(width: 7, height: 7)
                    .padding(10).allowsHitTesting(false)
            }
        }
    }
}

struct ComputerButtons: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        DeskButton(title: "Computers", symbol: "laptopcomputer", id: "list-computers") {
            fleet.panel = .connections
        }
        DeskButton(title: "Settings", symbol: "gearshape", id: "rail-settings") {
            fleet.panel = .settings
        }
    }
}

private struct ProjectRail: View {
    let sidebar: Bool
    @Environment(Fleet.self) private var fleet

    var body: some View {
        VStack(spacing: 0) {
            DeskButton(title: "Projects", symbol: "square.stack.3d.up", id: "rail-projects", selected: sidebar) {
                fleet.visibility = sidebar ? .detailOnly : .all
            }
            Divider()
            ScrollView {
                VStack(spacing: 4) { ProjectButtons() }.padding(.vertical, 5)
            }
            .scrollIndicators(.hidden)
            .scrollBounceBehavior(.basedOnSize)
            ComputerButtons()
        }
        .frame(width: 48)
        .background(.primary.opacity(0.025))
    }
}

struct WorkspaceTabs: View {
    let host: Computer
    var compact = false
    var offerInspector = false
    var showInspector: () -> Void = {}
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private struct Tab: Identifiable {
        let id: TerminalID
        let target: TerminalID
        let split: Bool
    }
    private struct FileTab: Identifiable {
        let terminal: Terminal
        let draft: ProjectDraft
        var id: UUID { draft.id }
    }

    private var order: [TerminalID] { host.projects.row(for: host.selected)?.terminals ?? host.layout.ordered }

    private var files: [FileTab] {
        order.flatMap { id -> [FileTab] in
            guard let terminal = host.terminals[id] else { return [] }
            return terminal.projectDrafts.reversed().compactMap { $0.inTab ? FileTab(terminal: terminal, draft: $0) : nil }
        }
    }

    /// Group split panes only where they have their own visible headers.
    /// On a phone or in a zoomed pane, every terminal needs its own tab.
    private var tabs: [Tab] {
        let ordered = order
        guard host.canShowPanes, !host.zoomed else {
            return ordered.map { Tab(id: $0, target: $0, split: false) }
        }
        let members = Set(ordered)
        var byPane = [TerminalID: Tab]()
        for row in host.layout.rows {
            let ids = row.ids.filter { members.contains($0) }
            guard let first = ids.first else { continue }
            let target = host.selected.flatMap { ids.contains($0) ? $0 : nil } ?? first
            let tab = Tab(id: first, target: target, split: ids.count > 1)
            for id in ids { byPane[id] = tab }
        }
        return ordered.compactMap { id in
            guard let tab = byPane[id] else { return Tab(id: id, target: id, split: false) }
            return tab.id == id ? tab : nil
        }
    }

    @ViewBuilder private func tab(_ item: Tab) -> some View {
        if let terminal = host.terminals[item.target] {
            let selected = host.activeDocument == nil && host.selected == item.target
            let facts = terminal.facts
            let title = fleet.mailbox.title(on: host, for: facts)
            // Visible panes already carry their own titles. Keep the
            // selected name on the tab when the split is zoomed or hidden.
            let panes = selected && item.split ? host.group?.ids.count ?? 0 : 0
            HStack(spacing: 0) {
                Button {
                    guard host.terminals[item.target] === terminal else { return }
                    fleet.select(host, item.target)
                } label: {
                    HStack(spacing: compact ? 5 : 7) {
                        Image(systemName: item.split ? "rectangle.split.2x1" : facts.glyph)
                            .foregroundStyle(
                                facts.attentionStatus.isEmpty ? (selected ? theme.tint : .secondary) : facts.accent)
                        if panes > 1 {
                            Text(panes, format: .number).monospacedDigit()
                        } else {
                            Text(verbatim: title).lineLimit(1).truncationMode(facts.conversation ? .tail : .middle)
                                .frame(maxWidth: compact ? (facts.conversation ? 138 : 104) : 164)
                        }
                    }
                    .font((compact ? Font.footnote : .subheadline).weight(selected ? .semibold : .regular))
                    .foregroundStyle(selected ? Color.primary : theme.muted)
                    .padding(.leading, compact ? 8 : 11).padding(.trailing, selected ? 0 : 10)
                    .frame(minWidth: panes > 1 ? 44 : 64, minHeight: 44).contentShape(.rect)
                }
                .accessibilityIdentifier("workspace-tab-\(item.id)")
                .accessibilityLabel(panes > 1 ? Text("\(panes) panes") : Text(verbatim: title))
                .accessibilityValue(
                    Text(
                        verbatim: [panes > 1 ? facts.displayName : "", fleet.computerName(host), facts.subtitle]
                            .filter { !$0.isEmpty }.joined(separator: " · "))
                )
                .accessibilityAddTraits(selected ? .isSelected : [])
                .buttonStyle(.plain)
                .contextMenu { TerminalMenu(host: host, id: terminal.id) }
                .draggablePane(terminal.id, on: host)
                if selected && host.online {
                    Button {
                        terminal.keyboard = false
                        fleet.panel = .close(host.id, terminal.id)
                    } label: {
                        Image(systemName: "xmark").font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(.secondary).frame(width: 44, height: 44).contentShape(.rect)
                    }
                    .disabled(!host.canInteract || terminal.isClosing)
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("active-close-terminal")
                    .accessibilityLabel("Close terminal")
                    .accessibilityValue(Text(verbatim: facts.displayName))
                }
            }
            .background(selected ? theme.sheet : Color.clear, ignoresSafeAreaEdges: [])
            .overlay(alignment: .bottom) {
                if selected { Rectangle().fill(theme.tint).frame(height: 2) }
            }
        }
    }

    private func fileTab(_ item: FileTab) -> some View {
        let selected = host.activeDocument === item.draft
        let name = (item.draft.file.path as NSString).lastPathComponent
        return HStack(spacing: 0) {
            Button {
                host.showDocument(item.draft, in: item.terminal)
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: item.draft.changed ? "pencil.circle.fill" : "doc.text")
                        .foregroundStyle(selected || item.draft.changed ? theme.tint : theme.muted)
                    Text(verbatim: ReviewSource.visible(name)).lineLimit(1).truncationMode(.middle)
                        .frame(maxWidth: compact ? 125 : 172)
                }
                .font((compact ? Font.footnote : .subheadline).weight(selected ? .semibold : .regular))
                .foregroundStyle(selected ? Color.primary : theme.muted)
                .padding(.leading, 10).padding(.trailing, selected ? 0 : 10)
                .frame(minWidth: 64, minHeight: 44).contentShape(.rect)
            }
            .accessibilityIdentifier("workspace-file-" + item.draft.file.path)
            .accessibilityLabel(Text(verbatim: ReviewSource.visible(item.draft.file.path)))
            .accessibilityValue(
                Text(
                    verbatim: [
                        fleet.computerName(host), item.terminal.facts.displayName,
                        item.draft.changed ? String(localized: "Unsaved draft") : "",
                    ].filter { !$0.isEmpty }.joined(separator: ", ")))
            .accessibilityAddTraits(selected ? .isSelected : [])
            if selected {
                Button {
                    host.closeDocument(item.draft, in: item.terminal)
                } label: {
                    Image(systemName: "xmark").font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(.secondary).frame(width: 44, height: 44).contentShape(.rect)
                }
                .accessibilityIdentifier("close-workspace-file")
                .accessibilityLabel("Close file")
                .accessibilityValue(Text(verbatim: name))
                .accessibilityHint("Unsaved edits stay in Drafts.")
                .disabled(item.draft.busy)
            }
        }
        .buttonStyle(.plain)
        .background(selected ? theme.sheet : Color.clear, ignoresSafeAreaEdges: [])
        .overlay(alignment: .bottom) { if selected { Rectangle().fill(theme.tint).frame(height: 2) } }
    }

    var body: some View {
        HStack(spacing: 0) {
            if host.overview.open {
                Text("Terminals").font(.headline).padding(.leading, 12)
                Spacer(minLength: 0)
                DeskButton(title: "All terminals", symbol: "magnifyingglass", id: "zoom-search") {
                    fleet.panel = .overview
                }
                if host.online {
                    DeskButton(title: "New terminal", symbol: "plus", id: "zoom-new") {
                        host.overview.interrupt(host: host)
                        newTerminal()
                    }
                }
                DeskButton(title: "Done", symbol: "checkmark", id: "zoom-done") {
                    host.overview.dismiss(on: host, reduce: reduceMotion)
                }
            } else {
                let items = tabs
                let file = host.activeDocument?.id
                let selected = file == nil ? items.first { $0.target == host.selected }?.id : nil
                ScrollViewReader { reader in
                    ScrollView(.horizontal) {
                        HStack(spacing: 0) {
                            ForEach(items) { item in tab(item).id(item.id) }
                            ForEach(files) { item in fileTab(item).id(item.id) }
                        }
                    }
                    .accessibilityIdentifier("workspace-tabs")
                    .scrollIndicators(.hidden)
                    .scrollBounceBehavior(.basedOnSize)
                    .scrollEdgeEffectHidden(true, for: .all)
                    .onChange(of: selected, initial: true) { _, id in
                        if let id { reader.scrollTo(id) }
                    }
                    .onChange(of: file, initial: true) { _, id in
                        if let id { reader.scrollTo(id) }
                    }
                }
                if host.online {
                    if host.selectedTerminal?.pendingOpen != nil {
                        ProgressView().controlSize(.small).frame(width: 44, height: 44)
                            .accessibilityLabel("Opening workspace")
                            .accessibilityIdentifier("terminal-opening")
                    } else if let terminal = host.selectedTerminal, !terminal.raw {
                        newTabMenu(terminal)
                    } else {
                        DeskButton(title: "New terminal", symbol: "plus", id: "workspace-new-terminal", action: newTerminal)
                            .disabled(!host.canInteract || host.workspaceOpening != nil)
                    }
                }
                if !compact, let terminal = host.selectedTerminal {
                    DeskButton(title: "All terminals", symbol: "rectangle.stack", id: "terminal-overview") {
                        fleet.panel = .overview
                    }
                    .accessibilityLabel(Text(verbatim: terminal.facts.displayName + ", " + fleet.computerName(host)))
                    .accessibilityValue(Text(verbatim: host.projects.heading(for: terminal.id)?.title ?? ""))
                    .accessibilityHint("Terminals")
                    if terminal.supportsChat {
                        ConversationSwitch(terminal: terminal).buttonStyle(IconAction())
                    } else if !terminal.raw {
                        DeskButton(title: "Agents", symbol: "bubble.left.and.bubble.right", id: "agents") {
                            fleet.panel = .agents(host.id, terminal.id)
                        }
                    }
                    if host.activeDocument == nil && host.group?.ids.count == 1 {
                        PaneFullScreenButton(terminal: terminal, host: host).buttonStyle(IconAction())
                    }
                    DeskButton(title: "Workspace tools", symbol: "ellipsis", id: "terminal-menu") {
                        terminal.keyboard = false
                        fleet.panel = .tools(host.id, terminal.id)
                    }
                }
                if offerInspector {
                    DeskButton(
                        title: "Show tools", symbol: "sidebar.right", id: "inspector-show", action: showInspector)
                }
            }
        }
        .frame(height: 44).background(theme.backdrop, ignoresSafeAreaEdges: [])
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    private func newTabMenu(_ terminal: Terminal) -> some View {
        Menu {
            Button("New conversation", systemImage: "bubble.left.and.bubble.right") {
                guard host.selectedTerminal === terminal else { return }
                terminal.keyboard = false
                fleet.panel = .newConversation(host.id, terminal.id)
            }
            Button("New agent tab", systemImage: "plus.bubble") {
                terminal.keyboard = false
                fleet.panel = .agentTab(host.id, terminal.id)
            }
            Button("New terminal", systemImage: "terminal") {
                guard host.selectedTerminal === terminal else { return }
                fleet.newTerminal(on: host, from: terminal)
            }
            Divider()
            if let item = host.projects.row(for: terminal.id)?.workspace, host.projects.canStart(in: item) {
                Button("New workspace", systemImage: "square.3.layers.3d") {
                    terminal.keyboard = false
                    fleet.panel = .newWorkspace(host.id, item)
                }
            }
            Button("Open file", systemImage: "doc.text.magnifyingglass") {
                terminal.keyboard = false
                fleet.panel = .project(host.id, terminal.id)
            }
            Button("Browser", systemImage: "globe") {
                terminal.keyboard = false
                fleet.panel = .browser(host.id)
            }
        } label: {
            Image(systemName: "plus").font(.body.weight(.medium)).frame(width: 44, height: 44).contentShape(.rect)
        }
        .buttonStyle(.plain).menuIndicator(.hidden)
        .accessibilityLabel("New tab")
        .accessibilityIdentifier("workspace-new-terminal")
        .disabled(!host.canInteract || terminal.isClosing || host.workspaceOpening != nil)
    }

    private func newTerminal() {
        fleet.newTerminal(on: host)
    }
}

enum InspectorTool: String, CaseIterable {
    case files, changes, servers, ports
    var title: LocalizedStringKey {
        switch self {
        case .files: "Files"
        case .changes: "Changes"
        case .servers: "Development servers"
        case .ports: "Forwarded ports"
        }
    }
    var symbol: String {
        switch self {
        case .files: "doc.on.doc"
        case .changes: "arrow.triangle.branch"
        case .servers: "server.rack"
        case .ports: "point.3.connected.trianglepath.dotted"
        }
    }
}

private struct ProjectInspector: View {
    let host: Computer
    let close: () -> Void
    @Environment(Fleet.self) private var fleet

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                ForEach(InspectorTool.allCases, id: \.self) { tool in
                    DeskButton(
                        title: tool.title, symbol: tool.symbol,
                        id: "inspector-" + tool.rawValue, selected: host.inspectorTool == tool
                    ) {
                        host.selectedTerminal?.endKeyPresses()
                        host.selectedTerminal?.keyboard = false
                        host.inspectorTool = tool
                    }
                }
                Spacer(minLength: 0)
                DeskButton(title: "Hide tools", symbol: "sidebar.right", id: "inspector-hide", action: close)
            }
            Divider()
            if host.canInteract {
                content
                    .id(host.connectionID)
            } else {
                Text("Connect to a computer first.").foregroundStyle(.secondary).font(.subheadline).padding()
            }
            Spacer(minLength: 0)
        }
    }

    @ViewBuilder private var content: some View {
        switch host.inspectorTool {
        case .files, .changes:
            if let terminal = host.selectedTerminal {
                Group {
                    if host.inspectorTool == .changes {
                        ChangesView(host: host, terminal: terminal, inInspector: true)
                    } else if terminal.raw {
                        Button("Files", systemImage: "folder") { fleet.panel = .files(host.id, terminal.id) }
                            .frame(minHeight: 44)
                    } else if !terminal.facts.folder.isEmpty {
                        ProjectPicker(host: host, terminal: terminal, inInspector: true)
                    }
                }
                .id(Data(terminal.facts.folder.utf8))
                .id(ObjectIdentifier(terminal))
            } else {
                Text("Choose a terminal").foregroundStyle(.secondary).font(.subheadline).padding()
            }
        case .servers:
            DevelopmentServers(hosts: [host], inInspector: true) { target, address in
                guard fleet.current === target, target.canInteract else { return }
                target.browser.visit(address)
                fleet.panel = .browser(target.id)
            }
            .listStyle(.plain).scrollContentBackground(.hidden).listSectionSpacing(.compact)
        case .ports:
            List {
                Button("Port forwarding", systemImage: "plus") { fleet.panel = .forwards(host.id) }
                    .frame(minHeight: 44)
                    .listRowBackground(Color.clear)
                    .accessibilityIdentifier("inspector-manage-ports")
                let previews = host.previewPorts
                if !previews.isEmpty {
                    PreviewPortRows(host: host, previews: previews, narrow: true).listRowBackground(Color.clear)
                }
                if !host.forwards.isEmpty {
                    Section("Local ports") {
                        PortRows(host: host, ports: host.forwards, narrow: true).listRowBackground(Color.clear)
                    }
                }
            }.listStyle(.plain).scrollContentBackground(.hidden).listSectionSpacing(.compact)
        }
    }
}

private struct WorkspaceStatus: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let heading = host.projects.heading(for: host.selected)
        HStack(spacing: 7) {
            Circle().fill(host.statusColor).frame(width: 7, height: 7).accessibilityHidden(true)
            Text(verbatim: host.profile.name).fontWeight(.medium).accessibilityIdentifier("workspace-status")
                .accessibilityValue(host.statusLabel)
            if fleet.computers.count > 1 {
                Text(verbatim: host.profile.accountLabel).truncationMode(.middle)
            }
            if let heading {
                Divider().frame(height: 12)
                Label(heading.project, systemImage: "folder")
                if !heading.detail.isEmpty { Label(heading.detail, systemImage: heading.symbol) }
            }
            Spacer(minLength: 0)
            if let terminal = host.selectedTerminal, !terminal.facts.attentionStatus.isEmpty {
                Label(terminal.facts.subtitle, systemImage: terminal.facts.glyph)
                    .foregroundStyle(terminal.facts.accent)
            }
            if let latency = host.latency, host.online {
                Text(verbatim: String(Int(latency.rounded())) + " ms").monospacedDigit()
            }
        }
        .font(.caption).lineLimit(1).truncationMode(.middle).foregroundStyle(.secondary)
        .padding(.horizontal, 12).padding(.vertical, 5)
    }
}
