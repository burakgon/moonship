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
    let host: Computer
    let id: TerminalID
    @Environment(Fleet.self) private var fleet
    var body: some View {
        Button("Find", systemImage: "magnifyingglass") {
            fleet.select(host, id)
            host.terminals[id]?.isFinding = true
        }
        Button("Files", systemImage: "folder") { fleet.panel = .files(host.id, id) }
        Button("Browser", systemImage: "globe") { fleet.panel = .browser(host.id) }
        Button("Screens", systemImage: "display") { fleet.panel = .live(host.id, nil) }
        Button("Full screen", systemImage: "arrow.up.left.and.arrow.down.right") { host.toggleFullScreen(id) }
        Divider()
        Button("Rename tab…", systemImage: "pencil") { fleet.panel = .rename(host.id, id) }
        Button("Close tab", systemImage: "xmark", role: .destructive) { fleet.panel = .close(host.id, id) }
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

extension Fleet {
    func nextWaitingAgent() {
        let waiting = computers.filter(\.online).flatMap { host in
            host.layout.ordered.filter { host.facts[$0]?.attentionStatus == "blocked" }.map { (host, $0) }
        }
        guard !waiting.isEmpty else {
            compactColumn = .sidebar
            return
        }
        let current = waiting.firstIndex { $0.0 === self.current && $0.1 == currentTerminal?.id }
        let next = waiting[current.map { ($0 + 1) % waiting.count } ?? 0]
        select(next.0, next.1)
    }
}

extension Computer {
    var workspaceRows: [Projects.Row] {
        if profile.mode != .moonship {
            return [Projects.Row(workspace: nil, folder: profile.name, terminals: layout.ordered)]
        }
        var rows = projects.rows
        if !projects.ungrouped.isEmpty && (projects.failure != nil || projects.catalog != nil) {
            rows.append(Projects.Row(workspace: nil, folder: profile.name, terminals: projects.ungrouped))
        }
        let pinned: (Projects.Row) -> Bool = { row in
            row.terminals.contains { self.layout.pins.contains($0) }
        }
        return rows.filter(pinned) + rows.filter { !pinned($0) }
    }

    func summary(_ row: Projects.Row) -> Facts? {
        let tabs = row.terminals.compactMap { facts[$0] }
        for status in ["blocked", "error", "working", "done"] {
            if let found = tabs.first(where: {
                $0.attentionStatus == status && (status != "done" || layout.unseen.contains($0.id))
            }) {
                return found
            }
        }
        return projects.preferred(in: row).flatMap { facts[$0] } ?? tabs.first
    }
}

struct ProjectTile: View {
    let name: String
    var edge: CGFloat = 38
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let colors: [UInt32] =
            scheme == .dark
            ? [0x91adff, 0xff998d, 0xdba9ff, 0x76d7ef, 0x78d9ad, 0xffcb7a]
            : [0x365cc9, 0xb43632, 0x8641b6, 0x007996, 0x06754c, 0x945007]
        let seed = name.lowercased().utf8.reduce(0) { ($0 &* 31 &+ Int($1)) % colors.count }
        let ink = Color(rgb: colors[seed])
        Text(verbatim: name.prefix(1).uppercased() + name.dropFirst().prefix(1).lowercased())
            .font(.system(size: edge * 0.4, weight: .semibold)).minimumScaleFactor(0.6)
            .foregroundStyle(ink).frame(width: edge, height: edge)
            .background(ink.opacity(scheme == .dark ? 0.15 : 0.10), in: .rect(cornerRadius: edge * 0.29))
            .accessibilityHidden(true)
    }
}

struct WorkspaceSignal: View {
    let status: String
    var body: some View {
        switch status {
        case "working":
            ProgressView().controlSize(.small).tint(.blue).accessibilityLabel("Working")
        case "blocked":
            Image(systemName: "questionmark.circle.fill").foregroundStyle(.orange).accessibilityLabel("Waiting for you")
        case "done":
            Image(systemName: "checkmark.circle").foregroundStyle(.green).accessibilityLabel("Done")
        case "error":
            Image(systemName: "exclamationmark.circle.fill").foregroundStyle(.red).accessibilityLabel("Error")
        default: EmptyView()
        }
    }
}

struct TerminalList: View {
    var narrow = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var query = ""
    @FocusState private var searching: Bool
    @State private var editing: ProjectWorkspace?
    @State private var title = ""
    @State private var editor: Computer?
    @State private var forgetting: ProjectWorkspace?

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(fleet.computers) { host in
                    let search = CommandSearch(query)
                    let name = fleet.computerName(host)
                    let rows = host.workspaceRows.filter { row in
                        search.isEmpty
                            || search.score(row.name, "\(name) \(row.project) \(row.branch) \(row.folder)") != nil
                            || row.terminals.contains { id in
                                guard let t = host.terminals[id] else { return false }
                                return search.score(t.facts.displayName, t.facts.message) != nil
                                    || t.projectDrafts.contains { $0.inTab && search.score($0.file.path) != nil }
                            }
                    }
                    if !rows.isEmpty || search.isEmpty || search.score(name) != nil {
                        heading(host, name: name)
                        ForEach(rows) { row in
                            workspace(row, on: host)
                            if host.online {
                                ForEach(row.terminals, id: \.self) { id in
                                    if let parent = host.layout.parents[id], parent != 0, let facts = host.facts[id] {
                                        helper(facts, on: host)
                                    }
                                }
                            }
                        }
                        if rows.isEmpty, host.online, search.isEmpty {
                            Button("Open folder…", systemImage: "folder.badge.plus") {
                                fleet.panel = .addProject(host.id)
                            }.padding(.horizontal, 20).frame(minHeight: 44)
                        }
                    }
                }
            }.padding(.bottom, 12)
        }
        .scrollDismissesKeyboard(.interactively)
        .background(theme.backdrop)
        .navigationTitle("Workspaces")
        .navigationBarTitleDisplayMode(fleet.expanded ? .inline : .large)
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                Button("Computers", systemImage: "pc") { fleet.panel = .connections }
                    .accessibilityIdentifier("list-computers")
                Button("Settings", systemImage: "slider.horizontal.3") { fleet.panel = .settings }
                    .accessibilityIdentifier("list-settings")
            }
        }
        .safeAreaInset(edge: .bottom) { searchBar }
        .onChange(of: fleet.searchRequested) { searching = true }
        .alert(
            "Rename workspace", isPresented: Binding(get: { editing != nil }, set: { if !$0 { editing = nil } }),
            presenting: editing
        ) { item in
            TextField("Name", text: $title)
            Button("Rename") {
                let value = title
                update(item) { try await $0.renameProject(item.id, name: value) }
            }.disabled(title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || title.utf8.count > 512)
            Button("Cancel", role: .cancel) {}
        }
        .alert(
            "Forget workspace?", isPresented: Binding(get: { forgetting != nil }, set: { if !$0 { forgetting = nil } }),
            presenting: forgetting
        ) { item in
            Button("Forget", role: .destructive) { update(item) { try await $0.forgetProject(item.id) } }
            Button("Cancel", role: .cancel) {}
        } message: { item in
            Text("The files and branches in \(item.folder) stay on the computer.")
        }
    }

    private func update(_ item: ProjectWorkspace, action: @escaping (Bridge) async throws -> ProjectCatalog) {
        guard let host = editor else { return }
        Task {
            do { try await host.projects.update(on: host, action) } catch { fleet.notice = error.localizedDescription }
        }
    }

    private var searchBar: some View {
        HStack(spacing: 12) {
            HStack(spacing: 9) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField("Search", text: $query).focused($searching).autocorrectionDisabled()
                    .textInputAutocapitalization(.never).submitLabel(.search)
                    .accessibilityIdentifier("workspace-search")
                if !query.isEmpty {
                    Button("Clear", systemImage: "xmark.circle.fill") { query = "" }.labelStyle(.iconOnly)
                }
            }.padding(.horizontal, 16).frame(minHeight: 48).background(.primary.opacity(0.1), in: .capsule)
            Button {
                if fleet.canStartWorkspace { fleet.startWorkspace() } else { fleet.panel = .connections }
            } label: {
                Image(systemName: "plus").font(.title3.weight(.medium))
                    .foregroundStyle(theme.sheet).frame(width: 48, height: 48).background(.primary, in: .circle)
            }.accessibilityLabel("New workspace").accessibilityIdentifier("new-workspace")
        }.buttonStyle(.plain).padding(.horizontal, narrow ? 10 : 20).padding(.vertical, 9)
            .background(theme.backdrop)
    }

    private func heading(_ host: Computer, name: String) -> some View {
        HStack(spacing: 8) {
            Text(verbatim: name).lineLimit(1).truncationMode(.middle)
            if host.online {
                Circle().fill(.green).frame(width: 7, height: 7).accessibilityLabel("Connected")
            } else {
                Text(host.state == .dialing ? "Connecting" : "Offline")
                Spacer()
                Button("Connect") { fleet.connect(host) }.disabled(host.state == .dialing)
            }
            Spacer(minLength: 0)
        }
        .font(.subheadline.weight(.semibold)).foregroundStyle(.secondary)
        .padding(.horizontal, narrow ? 12 : 20).frame(minHeight: 34).padding(.top, 10).contentShape(.rect)
        .contextMenu {
            if host.online, host.profile.mode == .moonship {
                Button("New workspace…", systemImage: "plus") {
                    fleet.panel = .newWorkspace(host.id, host.projects.start())
                }
                Button("Open folder…", systemImage: "folder.badge.plus") { fleet.panel = .addProject(host.id) }
            }
            if host.online {
                Button("Disconnect", systemImage: "network.slash") { host.disconnect() }
            } else {
                Button("Connect", systemImage: "network") { fleet.connect(host) }
            }
            Button("Computer settings…", systemImage: "slider.horizontal.3") { fleet.panel = .computer(host.id) }
        }
    }

    private func workspace(_ row: Projects.Row, on host: Computer) -> some View {
        let primary =
            row.workspace.map { $0.folder == $0.root && ($0.name == $0.branch || $0.name == $0.project) } ?? false
        let label = primary ? row.project : row.name
        let detail = primary ? row.branch : row.name == row.project ? "" : row.project
        let facts = host.summary(row)
        let status =
            facts.map { f in
                f.attentionStatus == "done" && !host.layout.unseen.contains(f.id) ? "" : f.attentionStatus
            } ?? ""
        let text = [facts?.message, facts?.app, facts?.program].compactMap { $0 }.first { !$0.isEmpty } ?? row.folder
        let selected = fleet.expanded && host === fleet.current && host.selected.map(row.terminals.contains) == true
        return Button {
            if !host.online {
                fleet.connect(host)
            } else if row.terminals.isEmpty && row.workspace == nil {
                fleet.show(host)
            } else {
                fleet.open(row, on: host)
            }
        } label: {
            HStack(spacing: narrow ? 9 : 13) {
                ProjectTile(name: row.project, edge: narrow ? 31 : 38)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline, spacing: 7) {
                        Text(verbatim: ReviewSource.visible(label)).font(.callout.weight(.semibold)).layoutPriority(1)
                        if !detail.isEmpty {
                            Text(verbatim: ReviewSource.visible(detail)).font(.subheadline).foregroundStyle(.secondary)
                        }
                    }
                    Text(verbatim: ReviewSource.visible(text)).font(.subheadline)
                        .foregroundStyle(status == "blocked" ? StatusInk.waiting.color : .secondary)
                }.lineLimit(type.isAccessibilitySize ? 2 : 1)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if host.online { WorkspaceSignal(status: status).font(.subheadline) }
            }.padding(.horizontal, narrow ? 8 : 12).frame(minHeight: narrow ? 54 : 64)
                .background(.primary.opacity(selected ? 0.08 : 0), in: .rect(cornerRadius: 15))
                .contentShape(.rect).opacity(host.online ? 1 : 0.55)
        }.buttonStyle(.plain).padding(.horizontal, 8)
            .accessibilityIdentifier("project-workspace-" + label)
            .contextMenu { if host.online { actions(row, host) } }
    }

    private func helper(_ facts: Facts, on host: Computer) -> some View {
        Button {
            fleet.select(host, facts.id)
        } label: {
            HStack(spacing: 9) {
                Rectangle().fill(.separator).frame(width: 1)
                Image(systemName: "sparkle").padding(.leading, 10)
                Text(verbatim: facts.app.isEmpty ? facts.displayName : facts.app).fontWeight(.medium)
                Text(verbatim: ReviewSource.visible(facts.message)).foregroundStyle(.secondary)
                Spacer(minLength: 0)
            }.lineLimit(1).font(.subheadline).frame(height: 34).contentShape(.rect)
        }.buttonStyle(.plain).padding(.leading, narrow ? 30 : 38).padding(.trailing, 20)
    }

    @ViewBuilder private func actions(_ row: Projects.Row, _ host: Computer) -> some View {
        if let item = row.workspace {
            Button("New tab", systemImage: "plus") { fleet.openProject(item, on: host) }
            if host.projects.canStart(in: item) {
                Button("New workspace from here…", systemImage: "square.stack.3d.up.badge.plus") {
                    fleet.panel = .newWorkspace(host.id, item)
                }
            }
            if host.projects.catalog?.workspaceTasks == true {
                Button("Rename…", systemImage: "pencil") {
                    editor = host
                    title = item.name
                    editing = item
                }
            }
            if let id = row.terminals.first {
                let pinned = row.terminals.contains { host.layout.pins.contains($0) }
                Button(pinned ? "Unpin" : "Pin", systemImage: pinned ? "pin.slash" : "pin") {
                    for target in row.terminals where host.layout.pins.contains(target) || (!pinned && target == id) {
                        host.perform(.pin(target, !pinned))
                    }
                }
            }
            if item.canDelete {
                Button("Delete…", systemImage: "trash", role: .destructive) { fleet.panel = .delete(host.id, item) }
            } else if row.terminals.isEmpty {
                Button("Forget…", systemImage: "minus.circle", role: .destructive) {
                    editor = host
                    forgetting = item
                }
            }
        } else {
            Button("New tab", systemImage: "plus") { fleet.newTerminal(on: host) }
        }
    }
}
