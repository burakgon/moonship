import MoonshipBridge
import SwiftUI

extension Computer {
    var statusLabel: LocalizedStringKey {
        switch state {
        case .online: "Connected"
        case .dialing: "Connecting"
        case .idle: "Disconnected"
        case .suspended: "Offline"
        case .verify: "Verify identity"
        case .login: "Sign in"
        case .stopped: "Stopped"
        case .replaced: "Review terminals"
        }
    }
    var statusColor: Color {
        switch state {
        case .online: StatusInk.finished.color
        case .verify, .login, .replaced, .suspended, .dialing: StatusInk.waiting.color
        case .idle: .secondary
        case .stopped: StatusInk.error.color
        }
    }
}

extension Facts {
    var accent: Color {
        if exitStatus != nil { return .secondary }
        switch attentionStatus {
        case "blocked": return StatusInk.waiting.color
        case "done": return StatusInk.finished.color
        case "working": return StatusInk.working.color
        case "error": return StatusInk.error.color
        default: return .secondary
        }
    }
    var glyph: String {
        if exitStatus != nil { return "stop.circle" }
        if questions > 0 && attentionKind == "question" { return "questionmark.bubble.fill" }
        if conversation { return "bubble.left.and.bubble.right" }
        switch attentionStatus {
        case "blocked": return "hand.raised.fill"
        case "done": return "checkmark.circle"
        case "working": return "waveform"
        case "error": return "exclamationmark.triangle"
        default: return app.isEmpty ? "terminal" : "sparkle"
        }
    }
    var subtitle: String { statusLine(includeApp: true) }
    func statusLine(includeApp: Bool) -> String {
        if exitStatus != nil { return String(localized: "Exited") }
        if !attentionStatus.isEmpty {
            let word: String =
                switch attentionStatus {
                case "working": String(localized: "Working")
                case "blocked":
                    switch attentionKind {
                    case "question": String(localized: "Needs a reply")
                    case "permission": String(localized: "Needs approval")
                    case "auth": String(localized: "Sign in required")
                    default: String(localized: "Waiting for you")
                    }
                case "done": String(localized: "Done")
                case "idle": String(localized: "Idle")
                case "error": String(localized: "Error")
                default: status
                }
            let source = inferred ? " · " + String(localized: "Inferred") : ""
            return (app.isEmpty || !includeApp ? "" : app + " · ") + word + source
        }
        if !folder.isEmpty { return (folder as NSString).lastPathComponent }
        return program.isEmpty ? "#\(id)" : program
    }
}

struct TerminalStatusLine: View {
    let facts: Facts
    var includeApp = true
    var lines: Int? = 2

    var body: some View {
        let full = facts.subtitle
        let compact = facts.statusLine(includeApp: false)
        ViewThatFits(in: .horizontal) {
            if includeApp && full != compact {
                Text(verbatim: full).lineLimit(1).fixedSize()
            }
            Text(verbatim: compact).lineLimit(lines).fixedSize(horizontal: false, vertical: true)
        }
        .multilineTextAlignment(.leading)
        .accessibilityLabel(Text(verbatim: full))
    }
}

struct TerminalRow: View {
    let host: Computer
    let id: TerminalID
    var selected = false
    var narrow = false
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Fleet.self) private var fleet
    var body: some View {
        let f = host.facts[id] ?? Facts(id: id)
        let title = fleet.mailbox.title(on: host, for: f)
        let helper = host.layout.parents[id] != nil
        HStack(spacing: narrow ? 7 : 11) {
            if type.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 6) {
                    Text(verbatim: title).font(.subheadline.weight(selected ? .semibold : .medium))
                        .lineLimit(3).truncationMode(.middle)
                    Text(verbatim: f.subtitle).font(.caption).foregroundStyle(
                        f.attentionStatus.isEmpty ? theme.muted : f.accent
                    )
                    .lineLimit(3)
                    HStack(spacing: 8) {
                        if helper { Image(systemName: "arrow.turn.down.right").accessibilityLabel("Helper") }
                        Text(verbatim: "#\(id)").monospacedDigit()
                        if host.layout.pins.contains(id) {
                            Image(systemName: "pin.fill").accessibilityLabel("Pinned")
                        }
                        if host.layout.unseen.contains(id) {
                            StatusDot(color: f.accent).accessibilityLabel("Unread")
                        }
                    }.font(.caption2).foregroundStyle(theme.muted)
                }
                .multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                if helper { Image(systemName: "arrow.turn.down.right").font(.caption2).foregroundStyle(theme.muted) }
                if !narrow {
                    Image(systemName: f.glyph).font(.system(size: 15, weight: .medium))
                        .frame(width: 32, height: 32)
                        .foregroundStyle(f.attentionStatus.isEmpty ? (selected ? theme.tint : .primary) : f.accent)
                        .background(
                            (f.attentionStatus.isEmpty ? theme.tint : f.accent).opacity(0.10),
                            in: .rect(cornerRadius: 10))
                }
                VStack(alignment: .leading, spacing: 4) {
                    Text(verbatim: title).font(.subheadline.weight(selected ? .semibold : .medium))
                        .lineLimit(f.conversation ? 2 : 1)
                    TerminalStatusLine(facts: f, lines: f.attentionStatus.isEmpty ? 1 : 2)
                        .font(.caption).foregroundStyle(f.attentionStatus.isEmpty ? theme.muted : f.accent)
                }.frame(maxWidth: .infinity, alignment: .leading)
                if host.layout.pins.contains(id) {
                    Image(systemName: "pin.fill").font(.caption2).foregroundStyle(theme.muted).accessibilityLabel(
                        "Pinned")
                }
                if host.layout.unseen.contains(id) {
                    StatusDot(color: f.accent).accessibilityLabel("Unread")
                } else if !narrow || !host.layout.pins.contains(id) {
                    Text(verbatim: "\(id)").font(.system(.caption2, design: .monospaced)).foregroundStyle(theme.muted)
                }
            }
        }
        .padding(.horizontal, narrow ? 8 : 11).padding(.vertical, narrow ? 5 : 8)
        .frame(minHeight: 44)
        .background(selected ? theme.tint.opacity(0.13) : .clear, in: .rect(cornerRadius: 9))
        .contentShape(.rect).accessibilityElement(children: .combine)
    }
}

/// Observe selection here. The lazy project list retains rows as the
/// center changes tabs, even when all terminal IDs stay the same.
private struct SidebarTerminal: View {
    let host: Computer
    let id: TerminalID
    let narrow: Bool
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let selected = fleet.current === host && host.selected == id && host.activeDocument == nil
        Button {
            fleet.select(host, id)
        } label: {
            TerminalRow(host: host, id: id, selected: selected, narrow: narrow)
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("terminal-\(id)")
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

struct CloseTerminalButton: View {
    let host: Computer
    let id: TerminalID
    let context: String
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme

    var body: some View {
        Button {
            host.selectedTerminal?.keyboard = false
            fleet.panel = .close(host.id, id)
        } label: {
            let expanded = type.isAccessibilitySize
            Image(systemName: "xmark").font(.system(size: expanded ? 17 : 12, weight: .semibold))
                .foregroundStyle(theme.muted).frame(width: expanded ? 34 : 25, height: expanded ? 34 : 25)
                .background(context == "row" ? .clear : theme.muted.opacity(0.1), in: .circle)
                .frame(width: 44, height: 44).contentShape(.rect)
        }.buttonStyle(.plain)
            .disabled(!host.canInteract || host.terminals[id]?.isClosing != false)
            .accessibilityLabel("Close terminal")
            .accessibilityValue(Text(verbatim: host.facts[id]?.displayName ?? "#\(id)"))
            .accessibilityIdentifier("\(context)-close-\(id)")
    }
}

/// Keep status updates out of the terminal list's layout and menu state.
/// Multiple computers can have a terminal with the same number.
private struct SidebarAttention: View {
    let narrow: Bool
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let items = fleet.attention
        if !items.isEmpty {
            let limit = narrow || type.isAccessibilitySize ? 1 : 2
            let multiple = fleet.computers.count > 1
            HStack(spacing: 6) {
                Text("Attention").font(.caption.weight(.semibold)).foregroundStyle(theme.muted)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                if items.count > limit {
                    Button {
                        fleet.panel = .activity
                    } label: {
                        HStack(spacing: 4) {
                            Text(verbatim: items.count.formatted()).monospacedDigit()
                            Image(systemName: "chevron.right").font(.caption2)
                        }.font(.caption.weight(.semibold)).foregroundStyle(theme.tint)
                            .frame(minWidth: 44, minHeight: 44).contentShape(.rect)
                    }
                    .buttonStyle(.plain).accessibilityLabel("Activity")
                    .accessibilityValue(Text(verbatim: items.count.formatted()))
                    .accessibilityIdentifier("attention-all")
                }
            }.padding(.leading, 12).padding(.top, 6)
            ForEach(items.prefix(limit)) { row in
                let f = row.facts
                Button {
                    fleet.openActivity(row)
                } label: {
                    HStack(spacing: 9) {
                        if !type.isAccessibilitySize {
                            Image(systemName: f.glyph).foregroundStyle(f.accent)
                        }
                        VStack(alignment: .leading, spacing: 3) {
                            Text(verbatim: fleet.mailbox.title(on: row.host, for: f)).font(.subheadline.weight(.medium))
                                .lineLimit(type.isAccessibilitySize ? nil : 1)
                            let note =
                                f.message.isEmpty || f.message == f.displayName
                                ? f.statusLine(includeApp: false) : f.message
                            let detail = [multiple ? fleet.computerName(row.host) : "", note]
                                .filter { !$0.isEmpty }.joined(separator: " · ")
                            Text(verbatim: detail).font(.caption).foregroundStyle(.secondary)
                                .lineLimit(type.isAccessibilitySize ? nil : 2)
                        }.multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 0)
                        if !type.isAccessibilitySize {
                            Image(systemName: "arrow.up.right").font(.caption2).foregroundStyle(.secondary)
                        }
                    }.padding(.horizontal, 12).padding(.vertical, 7)
                        .frame(minHeight: 44).background(f.accent.opacity(0.09), in: .rect(cornerRadius: 14))
                        .contentShape(.rect)
                }.buttonStyle(.plain).accessibilityIdentifier("attention-entry-\(row.id)")
                    .accessibilityValue(Text(verbatim: f.subtitle))
            }
        }
    }
}

struct TerminalList: View {
    var narrow = false
    var desktop = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var folded = Set<UUID>()
    @State private var hidden = Set<String>()
    @State private var expandedProjects = Set<RowID>()

    private enum RowID: Hashable {
        case workspace(UUID, Data)
        case terminal(UUID, TerminalID)
    }

    private var selection: RowID? {
        guard let host = fleet.current, let id = host.selected, !folded.contains(host.id) else { return nil }
        if let row = host.projects.row(for: id) {
            let key = RowID.workspace(host.id, row.id)
            if !expandedProjects.contains(key) { return key }
        }
        return visible(id, in: host) ? .terminal(host.id, id) : nil
    }

    private var projects: Bool { fleet.current?.profile.mode == .moonship }

    var body: some View {
        VStack(spacing: 0) {
            if desktop {
                HStack(spacing: 0) {
                    Button {
                        fleet.panel = .commands
                    } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "magnifyingglass").dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                            Text("Search").lineLimit(type.isAccessibilitySize ? nil : 1)
                            Spacer(minLength: 0)
                            if type <= .large { Text(verbatim: "⇧⌘P").font(.caption).accessibilityHidden(true) }
                        }
                        .foregroundStyle(.secondary).font(.subheadline)
                        .padding(.horizontal, 9).frame(minHeight: 32)
                        .background(.primary.opacity(0.06), in: .rect(cornerRadius: 8))
                        .padding(.horizontal, 8).frame(minHeight: 44).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("list-search")
                    if let host = fleet.current, host.online && host.profile.mode == .moonship {
                        DeskButton(title: "Add project", symbol: "folder.badge.plus", id: "project-add") {
                            fleet.panel = .addProject(host.id)
                        }
                        .accessibilityValue(Text(verbatim: host.profile.name))
                    }
                }
                if projects { StartWorkspace().padding(.horizontal, 8).padding(.bottom, 8) }
                Divider()
            }
            ScrollViewReader { reader in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 4) {
                        SidebarAttention(narrow: narrow)
                        ForEach(fleet.computers) { host in
                            ComputerHeading(
                                host: host, folded: folded.contains(host.id), narrow: narrow, desktop: desktop
                            ) {
                                if folded.remove(host.id) == nil { folded.insert(host.id) }
                            }
                            .dropDestination(for: PaneReference.self, isEnabled: host.canInteract) { values, session in
                                guard session.localSession != nil, !fleet.locked, values.count == 1,
                                    let item = values.first, item.belongs(to: host),
                                    host.layout.rows.contains(where: {
                                        $0.ids.count > 1 && $0.ids.contains(item.terminal)
                                    })
                                else { return }
                                host.perform(.tab(item.terminal, 0))
                            }
                            .dropConfiguration { _ in .init(operation: .move) }
                            if !folded.contains(host.id) {
                                let ids = host.layout.ordered
                                if host.profile.mode == .moonship, host.online {
                                    ForEach(host.projects.groups) { group in
                                        if group.workspaces.count > 1 {
                                            HStack(spacing: 0) {
                                                Text(verbatim: ReviewSource.visible(host.projects.projectName(group)))
                                                    .font(.subheadline.weight(.semibold)).padding(.horizontal, 10)
                                                    .accessibilityAddTraits(.isHeader)
                                                Spacer(minLength: 0)
                                                if let item = group.primary {
                                                    NewWorkspaceButton(host: host, workspace: item)
                                                }
                                            }
                                        }
                                        ForEach(group.workspaces) { workspace in
                                            let key = RowID.workspace(host.id, workspace.id)
                                            let expanded = expandedProjects.contains(key)
                                            ProjectHeading(
                                                host: host, row: workspace, single: group.workspaces.count == 1,
                                                expanded: expanded, column: desktop
                                            ) {
                                                if expanded {
                                                    expandedProjects.remove(key)
                                                } else {
                                                    expandedProjects.insert(key)
                                                }
                                            }.id(key)
                                            if expanded {
                                                terminalRows(workspace.terminals, on: host)
                                            }
                                        }
                                    }
                                    terminalRows(host.projects.ungrouped, on: host)
                                } else {
                                    terminalRows(ids, on: host)
                                }
                                if ids.isEmpty && host.online {
                                    Button {
                                        host.openDefault()
                                    } label: {
                                        Label("New terminal", systemImage: "terminal").font(.subheadline)
                                            .frame(maxWidth: .infinity, minHeight: 48)
                                            .background(theme.tint.opacity(0.08), in: .rect(cornerRadius: 16))
                                    }
                                } else if !host.online {
                                    Button {
                                        fleet.connect(host)
                                    } label: {
                                        HStack {
                                            StatusDot(color: host.statusColor)
                                            Text(host.statusLabel)
                                            Spacer()
                                            Image(systemName: "chevron.right").font(.caption)
                                        }
                                        .frame(minHeight: 44).font(.subheadline).padding(.horizontal, 10)
                                    }
                                }
                            }
                        }
                    }
                    .padding(.horizontal, narrow ? 8 : 12).padding(.bottom, 16)
                }
                .scrollIndicators(.hidden)
                .accessibilityIdentifier("terminal-list-scroll")
                .onAppear {
                    if let selection { reader.scrollTo(selection, anchor: .center) }
                }
                .onChange(of: selection) { _, id in
                    if let id, fleet.expanded { reader.scrollTo(id) }
                }
            }
            // Keep the action row out of the scroll view's hit area. The
            // transparent portions of a floating bar let a session look
            // tappable while the same touch would open Computers instead.
            Group {
                if desktop {
                    EmptyView()
                } else if narrow {
                    if projects { StartWorkspace().padding(.horizontal, 8).padding(.top, 8) }
                    actions.buttonStyle(.plain)
                        .padding(.horizontal, 6).padding(.vertical, 3).glassEffect().padding(.vertical, 8)
                } else if projects {
                    Divider()
                    StartWorkspace().padding(.horizontal, 12).padding(.top, 8)
                    HStack(spacing: 0) {
                        ProjectButtons()
                        Spacer(minLength: 0)
                        ComputerButtons()
                    }
                    .padding(.horizontal, 6).padding(.vertical, 3)
                } else {
                    actions.buttonStyle(.glass).padding(.horizontal, 14).padding(.vertical, 6)
                }
            }
        }
        .background(theme.backdrop)
        .navigationTitle(projects ? "Projects" : "Moonship")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if !narrow { ToolbarItem(placement: .topBarLeading) { MoonMark().frame(width: 39) } }
            ToolbarItem(placement: narrow ? .topBarLeading : .topBarTrailing) {
                Button("Find a command or terminal", systemImage: "magnifyingglass") { fleet.panel = .commands }
                    .accessibilityIdentifier("list-search")
            }
        }
    }

    private func terminalRows(_ ids: [TerminalID], on host: Computer) -> some View {
        ForEach(ids, id: \.self) { id in
            if visible(id, in: host) {
                row(id, host: host).id(RowID.terminal(host.id, id))
                if let browser = host.terminals[id]?.browser, let page = browser.current {
                    BrowserRow(page: page, host: host, terminal: id)
                        .padding(.leading, 16)
                        .contextMenu {
                            ForEach(Browser.Dock.allCases, id: \.self) { side in
                                Button(side.label, systemImage: side.symbol) {
                                    fleet.select(host, id)
                                    browser.dock = side
                                    browser.dockedTo = id
                                }
                            }
                            if browser.dockedTo != nil {
                                Button("Undock", systemImage: "rectangle") {
                                    browser.dockedTo = nil
                                }
                            }
                            Button("Close tab", systemImage: "xmark", role: .destructive) {
                                browser.close(page)
                            }
                        }
                }
            }
        }
    }

    private var actions: some View {
        HStack(spacing: narrow ? 8 : 4) {
            Button {
                fleet.panel = .connections
            } label: {
                if narrow {
                    ToolIcon(name: "laptopcomputer", label: "Computers")
                } else {
                    ViewThatFits(in: .horizontal) {
                        Label("Computers", systemImage: "laptopcomputer").font(.subheadline.weight(.medium)).fixedSize()
                        Image(systemName: "laptopcomputer").accessibilityLabel("Computers")
                    }.padding(.horizontal, 4).frame(minHeight: 36)
                }
            }
            .accessibilityIdentifier("list-computers")
            if !narrow { Spacer() }
            Button {
                fleet.panel = .activity
            } label: {
                ToolIcon(name: "waveform.path", label: "Activity")
            }.buttonBorderShape(.circle)
            Button {
                fleet.panel = .settings
            } label: {
                ToolIcon(name: "gearshape", label: "Settings")
            }.buttonBorderShape(.circle)
        }
    }

    private func visible(_ id: TerminalID, in host: Computer) -> Bool {
        var cursor = id
        while let parent = host.layout.parents[cursor] {
            if hidden.contains(host.id.uuidString + "-\(parent)") { return false }
            cursor = parent
        }
        return true
    }

    private func row(_ id: TerminalID, host: Computer) -> some View {
        let foldedKey = host.id.uuidString + "-\(id)"
        return HStack(spacing: 0) {
            SidebarTerminal(host: host, id: id, narrow: narrow)
                .contextMenu { TerminalMenu(host: host, id: id) }
                .draggablePane(id, on: host)
                .dropDestination(for: PaneReference.self, isEnabled: host.canInteract) { values, session in
                    guard session.localSession != nil, !fleet.locked, values.count == 1,
                        let source = values.first, source.terminal != id, source.belongs(to: host)
                    else { return }
                    host.perform(.join(source.terminal, id, .right))
                }
                .dropConfiguration { _ in .init(operation: .move) }
            let controls =
                narrow || type.isAccessibilitySize
                ? AnyLayout(VStackLayout(spacing: 0)) : AnyLayout(HStackLayout(spacing: 0))
            controls {
                if host.online { CloseTerminalButton(host: host, id: id, context: "row") }
                if host.layout.parents.values.contains(id) {
                    Button {
                        if hidden.remove(foldedKey) == nil { hidden.insert(foldedKey) }
                    } label: {
                        Image(systemName: hidden.contains(foldedKey) ? "chevron.right" : "chevron.down")
                            .font(.caption).frame(width: 44, height: 44).contentShape(.rect)
                    }.accessibilityLabel("Toggle helpers")
                }
            }
        }
    }
}

struct ComputerHeading: View {
    let host: Computer
    let folded: Bool
    let narrow: Bool
    let desktop: Bool
    let toggle: () -> Void
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme

    var body: some View {
        HStack(spacing: 0) {
            Button(action: toggle) {
                HStack(spacing: narrow ? 3 : 6) {
                    Image(systemName: folded ? "chevron.right" : "chevron.down")
                        .font(.caption2.weight(.bold)).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(verbatim: host.profile.name).font(.subheadline.weight(.semibold))
                            .lineLimit(type.isAccessibilitySize ? 3 : narrow ? 2 : 1)
                        if fleet.needsAccount(host) {
                            Text(verbatim: host.profile.accountLabel)
                                .font(.caption.monospaced()).foregroundStyle(.secondary)
                                .lineLimit(type.isAccessibilitySize ? nil : 2).truncationMode(.middle)
                                .accessibilityLabel(Text(verbatim: host.profile.spokenAccount))
                        }
                    }
                    .multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                    if host.online { StatusDot(color: host.statusColor).accessibilityLabel(host.statusLabel) }
                }.frame(maxWidth: .infinity, minHeight: 44, alignment: .leading).contentShape(.rect)
            }.buttonStyle(.plain)
                .accessibilityValue(folded ? "Collapsed" : "Expanded")
            if host.online {
                if !desktop && host.profile.mode == .moonship {
                    Button {
                        fleet.panel = .addProject(host.id)
                    } label: {
                        ToolIcon(name: "folder.badge.plus", label: "Add project")
                    }
                    .accessibilityIdentifier("project-add")
                    .accessibilityValue(Text(verbatim: host.profile.name))
                }
                Button {
                    fleet.newTerminal(on: host)
                } label: {
                    ToolIcon(name: "terminal", label: "New terminal", adds: true)
                }.accessibilityIdentifier("new-terminal")
            }
            Menu {
                Button("View computer", systemImage: "display") { fleet.show(host) }
                if host.online {
                    if host.profile.mode == .moonship {
                        if desktop {
                            Button("Add project", systemImage: "folder.badge.plus") {
                                fleet.panel = .addProject(host.id)
                            }
                        }
                        Button("Run a program", systemImage: "play") { fleet.panel = .open(host.id) }
                    } else {
                        Button("Sessions and tabs", systemImage: "rectangle.stack") {
                            fleet.panel = .sessions(host.id, nil, nil)
                        }
                    }
                    Button("Disconnect", systemImage: "power") { host.disconnect() }
                } else {
                    Button("Connect", systemImage: "power") { fleet.connect(host) }
                }
                Button("Edit computer", systemImage: "pencil") { fleet.panel = .computer(host.id) }
            } label: {
                ToolIcon(name: "ellipsis", label: "Computer options")
            }
        }.padding(.leading, narrow ? 2 : 10).padding(.top, 8)
    }
}

/// Keep changes to the pane's title, status and unread count outside
/// an open menu. UIKit cancels an in-progress submenu transition when
/// even a sibling submenu is replaced.
struct PaneOptions: View, Equatable {
    let terminal: Terminal
    let host: Computer
    nonisolated static func == (a: Self, b: Self) -> Bool { a.terminal === b.terminal && a.host === b.host }
    var body: some View {
        Menu {
            TerminalMenu(host: host, id: terminal.id)
        } label: {
            Image(systemName: "ellipsis").dynamicTypeSize(...DynamicTypeSize.xxxLarge).frame(
                width: 44, height: 44
            )
            .accessibilityLabel("Pane options")
        }
        .accessibilityIdentifier("pane-options-\(terminal.id)")
    }
}

struct TerminalMenu: View {
    @Environment(\.supportsMultipleWindows) private var supportsWindows
    @Environment(\.openWindow) private var openWindow
    let host: Computer
    let id: TerminalID
    @Environment(Fleet.self) private var fleet
    private func leaveTools() {
        if case .tools = fleet.panel { fleet.panel = nil }
    }
    var body: some View {
        Group {
            if supportsWindows, host.profile.mode == .moonship, Destination.token(profile: host.profile, id: id) != nil
            {
                Button("Open in New Window", systemImage: "macwindow.badge.plus") {
                    guard let target = WorkspaceTarget(host.profile, id) else { return }
                    leaveTools()
                    openWindow(id: "workspace", value: target)
                }
            }
            if host.floating?.id == id {
                Button("Stop floating", systemImage: "pip.exit") {
                    leaveTools()
                    host.stopFloating()
                }
            } else if id != host.selected, let t = host.terminals[id], host.canInteract {
                Button("Keep in view", systemImage: "pip.enter") {
                    fleet.show(host)
                    leaveTools()
                    host.floatTerminal(t)
                    if fleet.expanded { fleet.visibility = .detailOnly }
                }
            }
            let pinned = host.layout.pins.contains(id)
            Button(pinned ? "Unpin" : "Pin", systemImage: pinned ? "pin.slash" : "pin") {
                leaveTools()
                host.perform(.pin(id, !pinned))
            }
            Button("Rename", systemImage: "pencil") { fleet.panel = .rename(host.id, id) }
            if host.profile.mode == .moonship || host.terminals[id]?.visible != nil {
                Button("Find", systemImage: "magnifyingglass") {
                    fleet.select(host, id)
                    leaveTools()
                    host.terminals[id]?.isFinding = true
                }
                Button("Copy mode", systemImage: "text.cursor") { fleet.panel = .copyMode(host.id, id) }
            }
            Menu("Split", systemImage: "rectangle.split.2x1") {
                ForEach(Side.allCases) { side in
                    Button(side.title, systemImage: side.symbol) {
                        if host.profile.mode == .moonship {
                            leaveTools()
                            guard let terminal = host.terminals[id] else { return }
                            fleet.split(terminal, on: host, toward: side)
                        } else {
                            fleet.panel = .sessions(host.id, id, side)
                        }
                    }
                }
                if !host.fixedDivision || host.group?.ids.contains(id) != true {
                    Button("Balance", systemImage: "equal") {
                        leaveTools()
                        host.perform(.balance(id))
                    }
                }
                if host.canShowPanes, !host.fullScreen, let tree = host.layout.mobileGroup(containing: id),
                    tree.ids.count > 1
                {
                    Button(
                        host.group?.ids == tree.ids ? "Zoom pane" : "Show split",
                        systemImage: "arrow.up.left.and.arrow.down.right"
                    ) {
                        fleet.show(host)
                        leaveTools()
                        host.togglePane(id)
                    }
                }
            }
            Menu("Move", systemImage: "arrow.up.arrow.down") {
                Button("Make tab") {
                    leaveTools()
                    host.perform(.tab(id, 0))
                }
                Button("Move to top") {
                    leaveTools()
                    host.perform(.move(id, 1))
                }
                ForEach(host.layout.ordered.filter { $0 != id }, id: \.self) { other in
                    if let source = host.terminals[id], let target = host.terminals[other] {
                        let name = target.menuName.isEmpty ? "#\(other)" : target.menuName + " · #\(other)"
                        Menu(name) {
                            ForEach(Side.allCases) { side in
                                Button(side.title, systemImage: side.symbol) {
                                    guard host.canInteract, host.terminals[id] === source,
                                        host.terminals[other] === target
                                    else { return }
                                    leaveTools()
                                    host.perform(.join(id, other, side))
                                }
                            }
                        }
                    }
                }
            }
            Button("History", systemImage: "clock") { fleet.panel = .history(host.id, id) }
            Divider()
            Button("Close terminal", systemImage: "xmark", role: .destructive) { fleet.panel = .close(host.id, id) }
        }
    }
}

extension Side {
    var title: LocalizedStringKey {
        switch self {
        case .left: "Left"
        case .right: "Right"
        case .up: "Above"
        case .down: "Below"
        }
    }
    var symbol: String {
        switch self {
        case .left: "arrow.left"
        case .right: "arrow.right"
        case .up: "arrow.up"
        case .down: "arrow.down"
        }
    }
}
