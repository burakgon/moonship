import MoonshipBridge
import SwiftUI

/// One directory per computer and window. The sidebar supplies live terminal
/// order and splits. Projects supplies membership and remembers empty folders.
@MainActor @Observable
final class Projects {
    struct Group: Identifiable, Equatable {
        let id: Data
        let name: String
        var workspaces: [Row] = []

        /// The workspace of the project's own folder, once that is saved.
        var primary: ProjectWorkspace? {
            (workspaces.first { Data($0.folder.utf8) == id } ?? workspaces.first)?.workspace
        }
    }

    struct Row: Identifiable, Equatable {
        let workspace: ProjectWorkspace?
        let folder: String
        // Several workspaces may use one folder. Where Projects is missing,
        // the folder is all there is.
        var id: Data { workspace?.id.key ?? Data(folder.utf8) }
        var terminals: [TerminalID]
        var project: String { workspace?.project ?? (folder as NSString).lastPathComponent }
        var name: String { workspace?.name ?? project }
        var branch: String { workspace?.branch ?? "" }
        /// A branch, or the name somebody gave it.
        var symbol: String {
            !branch.isEmpty && branch == name ? "arrow.triangle.branch" : "square.3.layers.3d"
        }
    }

    private(set) var groups: [Group] = []
    private var labels = [Data: String]()
    private(set) var ungrouped: [TerminalID] = []
    private(set) var catalog: ProjectCatalog? {
        didSet {
            if !drafts.isEmpty {
                drafts = drafts.filter { id, draft in
                    catalog?.bots.contains {
                        $0.id == id && $0.workspace == draft.bot.workspace && $0.agent == draft.bot.agent
                    } == true
                }
            }
        }
    }
    // ProjectID includes the connection. A different agent, removal or
    // disconnect also discards this in-memory draft.
    private var drafts = [ProjectID: (bot: ProjectBot, text: String)]()
    private(set) var failure: String?
    private(set) var saving = false
    var boardRoot: Data?
    @ObservationIgnored private var read: Task<Void, Never>?
    @ObservationIgnored private var last = [Data: TerminalID]()
    @ObservationIgnored private var legacy = false
    @ObservationIgnored private var refreshAfterSave = false

    func draft(for bot: ProjectBot) -> String {
        guard let draft = drafts[bot.id], draft.bot.workspace == bot.workspace, draft.bot.agent == bot.agent
        else { return "" }
        return draft.text
    }

    func setDraft(_ text: String, for bot: ProjectBot) {
        guard
            catalog?.bots.contains(where: {
                $0.id == bot.id && $0.workspace == bot.workspace && $0.agent == bot.agent
            }) == true
        else { return }
        // Typing through a refresh must never bind an earlier answer
        // to a new question. Only the review action may do that.
        let original = drafts[bot.id]?.bot ?? bot
        drafts[bot.id] = text.isEmpty ? nil : (original, text)
    }

    func needsReview(_ bot: ProjectBot) -> Bool {
        drafts[bot.id].map { $0.bot != bot } ?? false
    }

    func acceptChanges(to bot: ProjectBot) {
        guard catalog?.bots.contains(bot) == true else { return }
        drafts[bot.id]?.bot = bot
    }

    func disconnect() {
        read?.cancel()
        read = nil
        last = [:]
        catalog = nil
        failure = nil
        saving = false
        refreshAfterSave = false
        legacy = false
        boardRoot = nil
        labels = [:]
        groups = []
        ungrouped = []
    }

    func retry(on host: Computer) {
        legacy = false
        failure = nil
        refresh(on: host)
    }

    func refresh(on host: Computer) {
        read?.cancel()
        arrange(on: host)
        if saving {
            refreshAfterSave = true
            return
        }
        guard !legacy, host.canInteract, let bridge = host.bridge else { return }
        read = Task { [weak self, weak host] in
            let result: Result<ProjectCatalog, Error>
            do { result = .success(try await bridge.projects()) } catch { result = .failure(error) }
            guard let self, let host, !Task.isCancelled, host.bridge === bridge, host.canInteract else { return }
            switch result {
            case .success(let catalog):
                self.catalog = catalog
                failure = nil
            case .failure(let error):
                legacy =
                    catalog == nil
                    && (error as? BridgeFailure == .ended || error as? BridgeFailure == .remote("malformed request"))
                failure =
                    legacy
                    ? String(localized: "Update Moonship on this computer and reconnect to use Projects.")
                    : error.localizedDescription
            }
            arrange(on: host)
            read = nil
        }
    }

    func update(on host: Computer, _ change: (Bridge) async throws -> ProjectCatalog) async throws {
        guard !saving else { throw WorkspaceIssue.busy }
        guard host.canInteract, let bridge = host.bridge else { throw WorkspaceIssue.offline }
        read?.cancel()
        saving = true
        defer {
            if host.bridge === bridge {
                saving = false
                if refreshAfterSave {
                    refreshAfterSave = false
                    refresh(on: host)
                }
            }
        }
        let catalog = try await change(bridge)
        guard host.bridge === bridge, host.canInteract else { throw WorkspaceIssue.check }
        self.catalog = catalog
        failure = nil
        arrange(on: host)
    }

    func receivedFolder(on host: Computer) {
        if catalog == nil && failure != nil { arrange(on: host) }
    }

    func arrange(on host: Computer) {
        let order = host.layout.ordered
        let positions = Dictionary(uniqueKeysWithValues: order.enumerated().map { ($1, $0) })
        var groups = [Group]()
        var roots = [Data: Int]()
        var grouped = Set<TerminalID>()
        for item in catalog?.workspaces ?? [] {
            let root = Data(item.root.utf8)
            if roots[root] == nil {
                roots[root] = groups.count
                groups.append(Group(id: root, name: item.project))
            }
            guard let i = roots[root] else { continue }
            let members = item.terminals.filter { positions[$0] != nil }
                .sorted { positions[$0, default: 0] < positions[$1, default: 0] }
            grouped.formUnion(members)
            groups[i].workspaces.append(Row(workspace: item, folder: item.folder, terminals: members))
        }
        if catalog == nil && failure != nil {
            var owners = [TerminalID: Int]()
            for id in order {
                if let parent = host.layout.parents[id], let i = owners[parent] {
                    owners[id] = i
                    groups[i].workspaces[0].terminals.append(id)
                } else {
                    guard let folder = host.terminals[id]?.firstFolder, !folder.isEmpty else { continue }
                    let key = Data(folder.utf8)
                    if let i = roots[key] {
                        owners[id] = i
                        groups[i].workspaces[0].terminals.append(id)
                    } else {
                        roots[key] = groups.count
                        owners[id] = groups.count
                        let row = Row(workspace: nil, folder: folder, terminals: [id])
                        groups.append(Group(id: key, name: row.project, workspaces: [row]))
                    }
                }
                grouped.insert(id)
            }
        }
        if self.groups != groups {
            self.groups = groups
            labels = Self.distinctNames(groups)
        }
        if let boardRoot, roots[boardRoot] == nil { self.boardRoot = nil }
        let remaining = order.filter { !grouped.contains($0) }
        if ungrouped != remaining { ungrouped = remaining }
        last = last.filter { positions[$0.value] != nil }
        if let current = host.selected { remember(current) }
    }

    // Keep the folder's simple name until another project on this
    // computer needs it too. If the parents also match, show both paths.
    private static func distinctNames(_ groups: [Group]) -> [Data: String] {
        var labels = [Data: String]()
        for matches in Dictionary(grouping: groups, by: \.name).values where matches.count > 1 {
            let parents = Dictionary(grouping: matches) { group in
                let path = String(decoding: group.id, as: UTF8.self)
                let parent = ((path as NSString).deletingLastPathComponent as NSString).lastPathComponent
                return (parent as NSString).appendingPathComponent(group.name)
            }
            for (label, items) in parents {
                for item in items {
                    labels[item.id] = items.count == 1 ? label : String(decoding: item.id, as: UTF8.self)
                }
            }
        }
        return labels
    }

    func projectName(_ group: Group) -> String { labels[group.id] ?? group.name }

    func projectName(_ row: Row) -> String {
        labels[Data((row.workspace?.root ?? row.folder).utf8)] ?? row.project
    }

    func projectName(for item: ProjectWorkspace) -> String {
        ReviewSource.visible(labels[Data(item.root.utf8)] ?? item.project)
    }

    struct Heading {
        let project: String
        let detail: String
        let symbol: String
        var title: String { detail.isEmpty ? project : project + " · " + detail }
    }

    /// A workspace stays identifiable after cd and when a linked worktree
    /// has detached HEAD. The name somebody gave it says more than its
    /// branch. Use its folder where it has neither.
    func heading(for terminal: TerminalID?) -> Heading? {
        guard let row = row(for: terminal) else { return nil }
        var detail = row.branch
        var symbol = row.branch.isEmpty ? "folder" : "arrow.triangle.branch"
        if let item = row.workspace {
            let named = item.name != item.project && !item.name.isEmpty
            let apart = !item.folder.utf8.elementsEqual(item.root.utf8)
            if named && (apart || item.sharesFolder || !item.branch.isEmpty) {
                detail = item.name
                symbol = row.symbol
            } else if detail.isEmpty && apart {
                detail = item.folder
            }
        }
        return Heading(
            project: ReviewSource.visible(projectName(row)), detail: ReviewSource.visible(detail), symbol: symbol)
    }

    func workspaceName(_ item: ProjectWorkspace) -> String {
        let title = labels[Data(item.root.utf8)] ?? item.project
        return ReviewSource.visible(item.name == item.project ? title : title + " · " + item.name)
    }

    func remember(_ terminal: TerminalID) {
        if let row = row(for: terminal) { last[row.id] = terminal }
    }

    func row(for terminal: TerminalID?) -> Row? {
        guard let terminal else { return nil }
        return groups.lazy.flatMap(\.workspaces).first { $0.terminals.contains(terminal) }
    }

    func preferred(in row: Row) -> TerminalID? {
        if let id = last[row.id], row.terminals.contains(id) { return id }
        return row.terminals.first
    }

    /// A branch needs Git. The same files need a computer that keeps the
    /// names of workspaces.
    func canStart(in item: ProjectWorkspace) -> Bool { item.isGit || catalog?.named == true }

    /// The project a new workspace is for until the user chooses another.
    func start(beside terminal: TerminalID? = nil) -> ProjectWorkspace? {
        let root = row(for: terminal)?.workspace.map { Data($0.root.utf8) }
        let here = groups.first { $0.id == root }?.primary
        return ([here] + groups.map(\.primary)).lazy.compactMap { $0 }.first(where: canStart)
    }
}

extension Terminal {
    /// Used to start a sibling or group existing sessions. Reads, edits and
    /// transfers continue checking the live path advertised by the terminal.
    var workspaceFolder: String {
        host?.projects.row(for: id)?.folder ?? (firstFolder.isEmpty ? facts.folder : firstFolder)
    }

    var workspaceBranch: Data? {
        host?.projects.row(for: id)?.workspace.map { Data($0.branch.utf8) }
    }
}

extension Fleet {
    func split(_ terminal: Terminal, on host: Computer, toward side: Side) {
        guard acceptsNavigation, host.canInteract, host.bridge != nil,
            host.terminals[terminal.id] === terminal, !terminal.isClosing
        else { return }
        let folder = terminal.workspaceFolder
        if host.layout.projectsRevision != 0 || folder.isEmpty {
            host.open(.beside(terminal.id, side, folder))
            return
        }

        // Older Cores ignore Beside's folder and copy the live process's
        // directory. Open at the workspace root, then join only if the
        // original target and the connection are still current.
        guard host.workspaceOpening == nil else {
            notice = WorkspaceIssue.busy.localizedDescription
            return
        }
        if currentTerminal !== terminal { select(host, terminal.id) }
        guard let opening = TerminalOpening(on: host, from: terminal) else { return }
        let column = compactColumn
        let origin = panel?.id
        Task {
            defer { opening.finish() }
            @MainActor func valid() -> Bool {
                acceptsNavigation && host.canInteract && opening.current
                    && current === host && currentTerminal === terminal && !terminal.isClosing
                    && compactColumn == column && panel?.id == origin
                    && terminal.workspaceFolder.utf8.elementsEqual(folder.utf8)
            }
            guard valid() else { return }
            do {
                guard case .opened(let id) = try await host.request(.open([], folder)),
                    id != 0, id != terminal.id, valid(),
                    try await host.request(.join(id, terminal.id, side)) == .done
                else { throw WorkspaceIssue.check }
                if valid(), opening.shouldSelect { host.selectOpened(id) }
            } catch {
                guard opening.current else { return }
                host.notice = String(localized: "Check Terminals. The new shell may have opened in a separate tab.")
            }
        }
    }

    func newTerminal(on host: Computer, from source: Terminal? = nil) {
        let source = source ?? host.selectedTerminal
        if let workspace = host.projects.row(for: source?.id)?.workspace {
            openProject(workspace, on: host)
        } else {
            host.openDefault(in: source?.workspaceFolder ?? "")
        }
    }

    func open(_ row: Projects.Row, on host: Computer) {
        if let terminal = host.projects.preferred(in: row), host.terminals[terminal] != nil {
            panel = nil
            select(host, terminal)
            return
        }
        guard let item = row.workspace else { return }
        openProject(item, on: host)
    }

    func openProject(_ item: ProjectWorkspace, on host: Computer) {
        openWorkspace(on: host) { try await $0.openProject(item.id) }
    }

    /// Computers that can take a new workspace, the one on screen first.
    var workspaceComputers: [Computer] {
        ([current].compactMap { $0 } + computers.filter { $0 !== current })
            .filter { $0.profile.mode == .moonship && $0.canInteract && $0.projects.catalog != nil }
    }

    var canStartWorkspace: Bool { !workspaceComputers.isEmpty }

    /// What a computer's last new workspace was opened with.
    func workspaceProgram(on host: Computer) -> AgentSetup.Program? {
        let name = UserDefaults.standard.string(forKey: "workspace-program-" + host.id.uuidString)
        return name.flatMap(AgentSetup.Program.init(rawValue:))
    }

    func rememberWorkspaceProgram(_ program: AgentSetup.Program?, on host: Computer) {
        UserDefaults.standard.set(program?.rawValue, forKey: "workspace-program-" + host.id.uuidString)
    }

    /// The form needs no choice before it. It opens with the project on
    /// screen, and adds a first one where there is none.
    func startWorkspace() {
        currentTerminal?.keyboard = false
        let hosts = workspaceComputers
        for host in hosts {
            if let item = host.projects.start(beside: host.selected) {
                panel = .newWorkspace(host.id, item)
                return
            }
        }
        if let host = hosts.first { panel = .newWorkspace(host.id, nil) }
    }

    func openWorkspace(
        on host: Computer, visible: @escaping () -> Bool = { true }, failure: ((Error) -> Void)? = nil,
        open: @MainActor @escaping (Bridge) async throws -> TerminalID
    ) {
        let selected = currentTerminal
        guard let opening = TerminalOpening(on: host, from: selected) else { return }
        let computer = focused
        let origin = panel?.id
        let column = compactColumn
        Task {
            defer { opening.finish() }
            do {
                guard opening.current else { return }
                let id = try await open(opening.bridge)
                guard opening.current else { return }
                host.projects.refresh(on: host)
                // On an empty computer the sidebar can select our new
                // terminal before the reply. Keep a later user choice.
                let first = selected == nil && current === host && currentTerminal?.id == id
                guard acceptsNavigation, opening.shouldSelect,
                    focused == computer, currentTerminal === selected || first, panel?.id == origin,
                    compactColumn == column, visible()
                else { return }
                panel = nil
                host.selectOpened(id)
            } catch {
                guard opening.current else { return }
                // It may have been saved before its terminal failed.
                host.projects.refresh(on: host)
                if let failure, visible(), panel?.id == origin {
                    failure(error)
                } else {
                    notice = error.localizedDescription
                }
            }
        }
    }
}

/// The one action that stays on screen while the list scrolls. It says what
/// it does, unlike the plus of a single project.
struct StartWorkspace: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        Button {
            fleet.startWorkspace()
        } label: {
            Label("New workspace", systemImage: "plus")
                .font(.subheadline.weight(.semibold)).foregroundStyle(theme.tint)
                .lineLimit(type.isAccessibilitySize ? nil : 1)
                // It takes its room from the list it stands under.
                .dynamicTypeSize(...DynamicTypeSize.accessibility1)
                .padding(.horizontal, 12).padding(.vertical, 6)
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(theme.tint.opacity(0.14), in: .rect(cornerRadius: 12))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(!fleet.canStartWorkspace)
        .opacity(fleet.canStartWorkspace ? 1 : 0.45)
        .accessibilityIdentifier("new-workspace")
        .accessibilityHint("Starts a task in one of your projects")
        .accessibilityShowsLargeContentViewer { Label("New workspace", systemImage: "plus") }
        .hoverEffect(.highlight)
    }
}

struct NewWorkspaceButton: View {
    let host: Computer
    let workspace: ProjectWorkspace
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if host.projects.canStart(in: workspace) {
            let place = host.projects.workspaceName(workspace) + ", " + fleet.computerName(host)
            Button {
                fleet.panel = .newWorkspace(host.id, workspace)
            } label: {
                Image(systemName: "plus").font(.body.weight(.medium))
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .frame(width: 44, height: 44).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("New workspace")
            .accessibilityIdentifier("project-new-workspace-" + workspace.project)
            .accessibilityValue(Text(verbatim: place))
            .accessibilityShowsLargeContentViewer { Label("New workspace", systemImage: "plus") }
            .disabled(!host.canInteract || host.workspaceOpening != nil)
            .help("New workspace")
        }
    }
}

/// The plus of a project, where there is no room for it in the row.
private struct NewWorkspaceItem: View {
    let host: Computer
    let workspace: ProjectWorkspace
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if host.projects.canStart(in: workspace) {
            Button("New workspace", systemImage: "square.3.layers.3d") {
                fleet.panel = .newWorkspace(host.id, workspace)
            }
            .accessibilityIdentifier("project-menu-new-workspace")
            .disabled(!host.canInteract || host.workspaceOpening != nil)
        }
    }
}

struct ProjectHeading: View {
    let host: Computer
    let row: Projects.Row
    let single: Bool
    let expanded: Bool
    /// In the column beside the terminals the name needs the room of the
    /// plus. The named button is above it, and the row's menu has it too.
    let column: Bool
    let toggle: () -> Void
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .subheadline) private var symbolWidth: CGFloat = 21
    @State private var forgetting: ProjectWorkspace?

    private var selected: Bool { fleet.current === host && row.terminals.contains(host.selected ?? 0) }
    private var name: String { single ? host.projects.projectName(row) : row.name }

    private struct Activity: Identifiable {
        let id: String
        let example: Facts
        var count = 1
        var label: String { example.statusLine(includeApp: false) }
    }

    // The computer's attention signals already account for inference
    // and finished terminals. Never infer activity from the transcript.
    private var activity: [Activity] {
        guard host.online else { return [] }
        var groups = [String: Activity]()
        for id in row.terminals {
            guard let facts = host.facts[id], facts.exitStatus == nil else { continue }
            let status = facts.attentionStatus
            if var group = groups[status] {
                group.count += 1
                groups[status] = group
            } else {
                groups[status] = Activity(id: status, example: facts)
            }
        }
        return ["blocked", "error", "working", "done"].compactMap { groups[$0] }
    }

    var body: some View {
        HStack(spacing: 0) {
            heading
            if single, !column, let item = row.workspace { NewWorkspaceButton(host: host, workspace: item) }
            if let id = host.projects.preferred(in: row) {
                let count = row.terminals.count
                let summary =
                    count == 1 ? String(localized: "1 open terminal") : String(localized: "\(count) open terminals")
                let title = host.facts[id].map { fleet.mailbox.title(on: host, for: $0) } ?? "#\(id)"
                Button(action: toggle) {
                    HStack(spacing: 5) {
                        Text(count, format: .number).font(.caption.monospacedDigit())
                        Image(systemName: expanded ? "chevron.down" : "chevron.right")
                            .font(.caption2.weight(.semibold))
                    }
                    .foregroundStyle(.secondary)
                    .frame(minWidth: 48, minHeight: 45).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("project-disclosure-" + (single ? row.project : row.name))
                .accessibilityLabel(expanded ? "Hide terminals" : "Show terminals")
                .accessibilityValue(
                    Text(verbatim: [fleet.computerName(host), name, summary, title].joined(separator: ", "))
                )
                .help(expanded ? "Hide terminals" : "Show terminals")
            } else if let item = row.workspace {
                Menu {
                    Button("Open in terminal", systemImage: "terminal") { fleet.openProject(item, on: host) }
                    if single && column { NewWorkspaceItem(host: host, workspace: item) }
                    Button("Forget workspace", systemImage: "minus.circle", role: .destructive) {
                        forgetting = item
                    }
                } label: {
                    ToolIcon(name: "ellipsis", label: "Workspace options")
                }
                .menuIndicator(.hidden)
                .accessibilityIdentifier("project-options-" + (single ? item.project : item.name))
                .accessibilityValue(Text(verbatim: fleet.computerName(host) + ", " + host.projects.workspaceName(item)))
                .disabled(host.projects.saving || host.workspaceOpening != nil || !host.canInteract)
            }
        }
        .background(selected ? Color.primary.opacity(0.09) : .clear, in: .rect(cornerRadius: 9))
        .alert(
            "Forget workspace?",
            isPresented: Binding(get: { forgetting != nil }, set: { if !$0 { forgetting = nil } }),
            presenting: forgetting
        ) { item in
            Button("Forget", role: .destructive) {
                Task {
                    do {
                        try await host.projects.update(on: host) { try await $0.forgetProject(item.id) }
                    } catch { fleet.notice = error.localizedDescription }
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: { item in
            Text(
                "Remove \(ReviewSource.visible(item.folder)) from Projects on \(fleet.computerName(host))? Its files and branches stay on the computer."
            )
        }
    }

    private var heading: some View {
        let item = row
        let terminal = host.projects.preferred(in: row)
        let states = activity
        let link = ReviewSource.visible(row.workspace?.issue ?? "")
        let info = [link] + states.map { $0.count.formatted() + " " + $0.label } + [ReviewSource.visible(item.folder)]
        return Button {
            fleet.open(row, on: host)
        } label: {
            HStack(spacing: 8) {
                let folder = terminal == nil ? "folder.badge.plus" : "folder"
                Image(systemName: single ? folder : row.symbol)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .font(.subheadline).foregroundStyle(theme.muted)
                    // Symbols differ in width. The names under each other
                    // start at one edge.
                    .frame(minWidth: min(symbolWidth, 30))
                let title = Text(verbatim: ReviewSource.visible(name))
                    .font(.subheadline.weight(.semibold)).foregroundStyle(.primary)
                VStack(alignment: .leading, spacing: 5) {
                    ViewThatFits(in: .horizontal) {
                        if single && !item.branch.isEmpty && item.branch != name && !type.isAccessibilitySize {
                            HStack(spacing: 6) {
                                title
                                Text(verbatim: ReviewSource.visible(item.branch))
                                    .font(.caption).foregroundStyle(.secondary)
                            }.fixedSize()
                        }
                        title.lineLimit(type.isAccessibilitySize ? nil : 1).truncationMode(.middle)
                    }
                    if !link.isEmpty {
                        Label(link, systemImage: "link").font(.caption).foregroundStyle(theme.tint)
                            .lineLimit(1).truncationMode(.middle)
                    }
                    if !expanded && !states.isEmpty {
                        ViewThatFits(in: .horizontal) {
                            activityLine(states, named: true).fixedSize()
                            activityLine(states, named: false)
                        }.font(.caption).dynamicTypeSize(...DynamicTypeSize.xLarge)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                if !single && terminal == nil {
                    Image(systemName: "plus.rectangle").font(.subheadline).foregroundStyle(.secondary)
                }
            }
            .padding(.leading, 10).padding(.trailing, 4).padding(.vertical, 8).frame(minHeight: 44)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(terminal == nil && (host.workspaceOpening != nil || !host.canInteract))
        .accessibilityLabel(
            Text(
                verbatim: [name, item.branch, fleet.computerName(host)].filter { !$0.isEmpty }.joined(separator: ", "))
        )
        .accessibilityValue(Text(verbatim: info.filter { !$0.isEmpty }.joined(separator: ", ")))
        .accessibilityIdentifier("project-workspace-" + (single ? item.project : item.name))
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityHint(terminal == nil ? "Open in terminal" : "Switch to terminal")
        .contextMenu {
            if let workspace = row.workspace {
                Button("New terminal", systemImage: "terminal") { fleet.openProject(workspace, on: host) }
                if single { NewWorkspaceItem(host: host, workspace: workspace) }
                Button("Workspace board", systemImage: "rectangle.split.3x1") {
                    host.projects.boardRoot = Data(workspace.root.utf8)
                    fleet.panel = .board(host.id)
                }
            }
        }
    }

    private func activityLine(_ states: [Activity], named: Bool) -> some View {
        HStack(spacing: 9) {
            ForEach(states) { state in
                HStack(spacing: 4) {
                    Image(systemName: state.example.glyph).font(.caption2)
                    if named {
                        Text(verbatim: state.count == 1 ? state.label : state.count.formatted() + " " + state.label)
                    } else {
                        Text(state.count, format: .number).monospacedDigit()
                    }
                }.foregroundStyle(state.example.accent)
            }
        }.lineLimit(1)
    }
}

struct AddProject: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet

    var body: some View {
        ProjectFolderForm(host: host) { _ in
            if case .addProject(host.id) = fleet.panel { fleet.panel = nil }
        }
        .sheetTitle("Add project")
    }
}

/// Saves a folder of the computer in Projects. What asked for it goes on with
/// the workspace, where the computer's answer tells which one it is.
struct ProjectFolderForm: View {
    let host: Computer
    let added: (ProjectWorkspace?) -> Void
    @State private var folder = ""
    @State private var error: String?
    @State private var connection: UUID?
    @State private var browsing = false
    @State private var origin = ""
    @FocusState private var focused: Bool

    private var valid: Bool {
        let path = folder
        return (path.hasPrefix("/") || path.hasPrefix("~/") || path == "~")
            && path.utf8.count <= 4096 && host.canInteract
            && host.connectionID == connection && !host.projects.saving
    }

    var body: some View {
        Group {
            if !host.canInteract || (connection != nil && connection != host.connectionID) {
                Text(verbatim: WorkspaceIssue.offline.localizedDescription).padding()
            } else if let failure = host.projects.failure {
                RetryNotice(error: failure) { host.projects.retry(on: host) }
            } else {
                Form {
                    Section {
                        Label(host.profile.name, systemImage: "laptopcomputer")
                        Text(verbatim: host.profile.accountLabel).font(.caption.monospaced()).foregroundStyle(
                            .secondary)
                    }
                    Section {
                        TextField("~/Projects", text: $folder).literalInput().focused($focused)
                            .accessibilityLabel("Folder on computer")
                            .accessibilityIdentifier("project-path")
                            .onSubmit { focused = false }
                        if let terminal = host.selectedTerminal, !terminal.facts.folder.isEmpty {
                            Button("Browse folders", systemImage: "folder") {
                                focused = false
                                origin = terminal.facts.folder
                                browsing = true
                            }
                            .accessibilityIdentifier("project-browse")
                        }
                    } header: {
                        Text("Folder on computer")
                    } footer: {
                        Text("Choose an existing folder. Git is optional.")
                    }
                    if let error { Text(verbatim: error).foregroundStyle(StatusInk.error.color) }
                }
                .scrollDismissesKeyboard(.interactively)
                .safeAreaInset(edge: .bottom) {
                    Button(action: save) {
                        Label("Add project", systemImage: "folder.badge.plus")
                            .font(.body.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 38)
                    }
                    .prominentAction().buttonBorderShape(.capsule)
                    .accessibilityIdentifier("project-save")
                    .disabled(!valid)
                    .padding(.horizontal).padding(.vertical, 8).background(.bar)
                }
            }
        }
        .onAppear { if connection == nil { connection = host.connectionID } }
        .navigationDestination(isPresented: $browsing) {
            if let terminal = host.selectedTerminal, host.connectionID == connection {
                ProjectFolders(host: host, terminal: terminal, folder: origin, choosing: true) { choice in
                    folder = choice.path
                    browsing = false
                }
            } else {
                Text(verbatim: WorkspaceIssue.changed.localizedDescription).padding()
            }
        }
    }

    private func save() {
        guard valid else { return }
        let path = folder
        focused = false
        error = nil
        Task {
            do {
                guard connection == host.connectionID else { throw WorkspaceIssue.changed }
                let before = Set((host.projects.catalog?.workspaces ?? []).map(\.id))
                try await host.projects.update(on: host) { try await $0.addProject(path) }
                // The computer spells the home folder out. One that was saved
                // already is found by its end.
                let list = host.projects.catalog?.workspaces ?? []
                let end = path == "~" ? "/" : String(path.drop { $0 == "~" })
                added(
                    list.first { !before.contains($0.id) }
                        ?? list.filter { $0.folder.hasSuffix(end) }.min { $0.folder.utf8.count < $1.folder.utf8.count })
            } catch { self.error = error.localizedDescription }
        }
    }
}
