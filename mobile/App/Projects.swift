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
            (workspaces.first { Data($0.folder.utf8) == id && $0.workspace?.isAdditional != true }
                ?? workspaces.first { Data($0.folder.utf8) == id } ?? workspaces.first)?.workspace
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

    /// Keep the order supplied by this computer, including interleaved projects.
    private(set) var rows: [Row] = []
    private(set) var groups: [Group] = []
    private var labels = [Data: String]()
    private(set) var ungrouped: [TerminalID] = []
    private(set) var catalog: ProjectCatalog?
    private(set) var failure: String?
    private(set) var saving = false
    /// What comes next for each workspace, as last read in this connection.
    private(set) var ships = [Data: ShipStatus]()
    @ObservationIgnored private var shipping = [Data: Task<Void, Never>]()
    /// Workspaces on their way, shown last in their project until listed.
    var starts = [Starting]()
    @ObservationIgnored private var read: Task<Void, Never>?
    @ObservationIgnored private var last = [Data: TerminalID]()
    @ObservationIgnored private var recency = [Data: UInt64]()
    @ObservationIgnored private var tick: UInt64 = 0
    @ObservationIgnored private var legacy = false
    @ObservationIgnored private var refreshAfterSave = false

    func disconnect() {
        read?.cancel()
        read = nil
        for task in shipping.values { task.cancel() }
        shipping = [:]
        ships = [:]
        last = [:]
        recency = [:]
        tick = 0
        catalog = nil
        failure = nil
        saving = false
        refreshAfterSave = false
        legacy = false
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

    /// Read what comes next for a workspace, and with `refresh` what GitHub
    /// says. One read at a time per workspace; the newest answer stays.
    func ship(_ item: ProjectWorkspace, on host: Computer, refresh: Bool = false) {
        guard host.canInteract, let bridge = host.bridge, catalog != nil else { return }
        let key = item.id.key
        shipping[key]?.cancel()
        shipping[key] = Task { [weak self, weak host] in
            let local = try? await bridge.ship(item.id)
            guard let self, let host, !Task.isCancelled, host.bridge === bridge, let local else { return }
            ships[key] = local
            guard refresh, local.refresh else { return }
            let checked = try? await bridge.ship(item.id, refresh: true)
            guard !Task.isCancelled, host.bridge === bridge, let checked else { return }
            ships[key] = checked
        }
    }

    func receivedFolder(on host: Computer) {
        if catalog == nil && failure != nil { arrange(on: host) }
    }

    func arrange(on host: Computer) {
        let order = host.layout.ordered
        let positions = Dictionary(uniqueKeysWithValues: order.enumerated().map { ($1, $0) })
        var rows = [Row]()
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
            let row = Row(workspace: item, folder: item.folder, terminals: members)
            groups[i].workspaces.append(row)
            rows.append(row)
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
        if catalog == nil { rows = groups.flatMap(\.workspaces) }
        if (catalog != nil || !rows.isEmpty) && self.rows != rows { self.rows = rows }
        if self.groups != groups {
            self.groups = groups
            labels = Self.distinctNames(groups)
        }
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
        if let row = row(for: terminal) {
            last[row.id] = terminal
            tick &+= 1
            recency[Data((row.workspace?.root ?? row.folder).utf8)] = tick
        }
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
    /// From a Session, prefers the deepest saved project containing `cwd`, then
    /// the most recently used project, then any saved project, then the Session.
    func start(
        beside terminal: TerminalID? = nil, cwd: String? = nil, isSession: (ProjectWorkspace) -> Bool = { $0.isSession }
    ) -> ProjectWorkspace? {
        let active = row(for: terminal)?.workspace
        let root = active.map { Data($0.root.utf8) }
        let here = groups.first { $0.id == root }?.primary
        if let active, !isSession(active), let here, canStart(in: here) { return here }
        if let dir = cwd, dir.hasPrefix("/") {
            let match = (catalog?.workspaces ?? []).filter { item in
                !isSession(item) && !item.folder.isEmpty
                    && (dir == item.folder || (item.folder == "/" ? dir.hasPrefix("/") : dir.hasPrefix(item.folder + "/")))
            }.max { a, b in
                (a.folder.utf8.count, a.folder == a.root && !a.isAdditional ? 1 : 0)
                    < (b.folder.utf8.count, b.folder == b.root && !b.isAdditional ? 1 : 0)
            }
            if let match, let primary = groups.first(where: { $0.id == Data(match.root.utf8) })?.primary,
                canStart(in: primary)
            {
                return primary
            }
        }
        let nonSession = groups.filter { group in
            group.primary.map { !isSession($0) && canStart(in: $0) } == true
        }
        if let recent = nonSession.filter({ recency[$0.id, default: 0] > 0 })
            .max(by: { recency[$0.id, default: 0] < recency[$1.id, default: 0] })?.primary
        {
            return recent
        }
        if let first = nonSession.first?.primary { return first }
        if let here, canStart(in: here) { return here }
        return groups.lazy.compactMap(\.primary).first(where: canStart)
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
        let liveCwd = source?.facts.folder
        if let workspace = host.projects.row(for: source?.id)?.workspace {
            openProject(workspace, on: host, cwd: liveCwd)
        } else {
            host.openDefault(in: liveCwd.flatMap { $0.isEmpty ? nil : $0 } ?? source?.workspaceFolder ?? "")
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

    func openProject(_ item: ProjectWorkspace, on host: Computer, cwd: String? = nil) {
        let target = host.projects.catalog?.sessions == true ? cwd : nil
        openWorkspace(on: host) { try await $0.openProject(item.id, cwd: target) }
    }

    /// Starts a new numbered Session on the active (or specified) computer,
    /// falling back cleanly for 0.16–0.22 and pre-0.16 hosts.
    func startSession(on computer: Computer? = nil) {
        let host =
            computer ?? current.flatMap { $0.canInteract ? $0 : nil } ?? computers.first { $0.canInteract }
        guard let host else {
            panel = .connections
            return
        }
        let liveCwd = host === current ? host.selectedTerminal?.facts.folder : nil
        guard host.profile.mode == .moonship, let catalog = host.projects.catalog else {
            host.openDefault(in: liveCwd ?? "")
            return
        }
        if catalog.sessions {
            openWorkspace(on: host) { try await $0.startSession(cwd: liveCwd) }
            return
        }
        guard catalog.named else {
            host.openDefault(in: liveCwd ?? "")
            return
        }
        let known = Set(catalog.workspaces.map(\.id))
        let existing =
            catalog.workspaces.first { host.abbreviate($0.folder) == "~" && !$0.isAdditional }
            ?? catalog.workspaces.first { host.abbreviate($0.folder) == "~" }
        let canRename = catalog.workspaceTasks
        let initial = catalog.workspaces
        openWorkspace(on: host) { bridge in
            let home: ProjectWorkspace
            let listed: [ProjectWorkspace]
            let created: Bool
            if let existing {
                home = existing
                listed = initial
                created = false
            } else {
                let updated = try await bridge.addProject("~")
                listed = updated.workspaces
                guard
                    let found = listed.first(where: { !known.contains($0.id) })
                        ?? listed.first(where: { host.abbreviate($0.folder) == "~" && !$0.isAdditional })
                        ?? listed.first(where: { host.abbreviate($0.folder) == "~" })
                else { throw WorkspaceIssue.check }
                home = found
                created = !known.contains(found.id)
            }
            let used = Set(listed.filter { $0.folder == home.folder }.map { $0.name.lowercased() })
            if home.terminals.isEmpty && !home.isGit {
                if created && canRename && !used.contains("session 1") {
                    _ = try? await bridge.renameProject(home.id, name: "Session 1")
                }
                return try await bridge.openProject(home.id)
            }
            var last: Error = WorkspaceIssue.conflict
            for title in WorkspaceTitle.names("", defaultBase: "Session", used: used) {
                do {
                    return try await bridge.start(
                        from: home, name: title, base: nil, latest: false, agent: nil, task: nil
                    ).terminal
                } catch WorkspaceIssue.conflict {
                    last = WorkspaceIssue.conflict
                }
            }
            throw last
        }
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
            let cwd = host === current ? host.selectedTerminal?.facts.folder : nil
            if let item = host.projects.start(beside: host.selected, cwd: cwd, isSession: { host.isSession($0) }) {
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
