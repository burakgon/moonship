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

    /// Keep the order supplied by this computer, including interleaved projects.
    private(set) var rows: [Row] = []
    private(set) var groups: [Group] = []
    private var labels = [Data: String]()
    private(set) var ungrouped: [TerminalID] = []
    private(set) var catalog: ProjectCatalog? { didSet { profiles = catalog?.profiles } }
    /// The computer's profiles (0.25), as its list has them or as it told
    /// them since; nil for a computer of before them.
    var profiles: [AgentProfile]?
    private(set) var failure: String?
    private(set) var saving = false
    /// What comes next for each workspace, as last read in this connection.
    private(set) var ships = [Data: ShipStatus]()
    @ObservationIgnored private var shipping = [Data: Task<Void, Never>]()
    /// The looks at the computer alone that are under way.
    @ObservationIgnored private var looks = [Data: Task<ShipStatus?, Never>]()
    /// What GitHub said last of each, for the looks at the computer alone.
    @ObservationIgnored private var seen = [Data: ShipStatus.Seen]()
    /// Why GitHub could not be asked of each, until it answers.
    @ObservationIgnored private var missed = [Data: String]()
    /// The workspaces GitHub is being asked about now, each by its look.
    private var asking = [Data: UUID]()
    /// What is done with each workspace's changes: the step at work, the
    /// commit being written. It outlives the page and the connection.
    @ObservationIgnored private var books = [Data: ChangesBook]()
    /// The same of each workspace's pull request.
    @ObservationIgnored private var pulls = [Data: PullBook]()
    /// The workspace each Terminal was seen in last.
    @ObservationIgnored private var homes = [TerminalID: Data]()
    /// Workspaces on their way, shown last in their project until listed.
    var starts = [Starting]()
    @ObservationIgnored private var read: Task<Void, Never>?
    @ObservationIgnored private var last = [Data: TerminalID]()
    @ObservationIgnored private var legacy = false
    @ObservationIgnored private var refreshAfterSave = false

    func disconnect() {
        read?.cancel()
        read = nil
        for task in shipping.values { task.cancel() }
        for task in looks.values { task.cancel() }
        shipping = [:]
        looks = [:]
        ships = [:]
        seen = [:]
        missed = [:]
        asking = [:]
        last = [:]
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
        // A look at the computer alone must not end the question GitHub is
        // being asked: it is asked again with this one.
        let refresh = refresh || asking[key] != nil
        let look = UUID()
        shipping[key]?.cancel()
        looks[key]?.cancel()
        if refresh { asking[key] = look }
        let local = Task { [weak self, weak host] () -> ShipStatus? in
            let local = try? await bridge.ship(item.id)
            guard let self, let host, !Task.isCancelled else { return nil }
            looks[key] = nil
            guard host.bridge === bridge, let local else { return nil }
            store(local.with(seen[key]).missing(missed[key]), for: key)
            return local
        }
        looks[key] = local
        shipping[key] = Task { [weak self, weak host] in
            defer { if self?.asking[key] == look { self?.asking[key] = nil } }
            guard refresh, let local = await local.value, local.refresh, !Task.isCancelled else { return }
            let checked = try? await bridge.ship(item.id, refresh: true)
            guard let self, let host, !Task.isCancelled, host.bridge === bridge, let checked else { return }
            if let said = ShipStatus.Seen(checked, after: local) { seen[key] = said }
            missed[key] = checked.checked ? nil : checked.reason.nilIfEmpty
            store(checked.with(seen[key]).missing(missed[key]), for: key)
        }
    }

    private func store(_ status: ShipStatus, for key: Data) {
        ships[key] = status
        books[key]?.last = status
    }

    /// Returns once the computer's newest look at the workspace is there.
    func looked(_ key: Data) async {
        while let look = looks[key] { _ = await look.value }
    }

    /// GitHub is being asked about this workspace now.
    func asksGitHub(_ key: Data) -> Bool { asking[key] != nil }

    /// The changes of the workspace `terminal` works in; of its folder where
    /// the computer names no workspace.
    func changes(of terminal: Terminal, on host: Computer) -> ChangesBook {
        let folder = Data(terminal.changesFolder.utf8)
        let key = home(of: terminal) ?? folder
        if let book = books[key] { return book }
        // Opened before the computer had named the workspace: the page goes
        // on with what it read, and the notes written on it stay.
        let book = books.removeValue(forKey: folder) ?? ChangesBook(key: key, host: host)
        book.moves(to: key)
        books[key] = book
        return book
    }

    /// The pull request of the workspace `terminal` works in.
    func pull(of terminal: Terminal, on host: Computer) -> PullBook {
        let key = home(of: terminal) ?? Data()
        let book = pulls[key] ?? PullBook(key: key, host: host)
        pulls[key] = book
        return book
    }

    /// The workspace a Terminal is in. A computer reached anew has no list
    /// for a moment: until it comes, a page and the words in it stay with the
    /// workspace they were about.
    private func home(of terminal: Terminal) -> Data? {
        if let key = row(for: terminal.id)?.workspace?.id.key {
            homes[terminal.id] = key
            return key
        }
        return catalog == nil ? homes[terminal.id] : nil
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
            let row = Self.row(item, positions: positions)
            grouped.formUnion(row.terminals)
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

    /// A workspace with those of its Terminals that are open, in the order
    /// of their tabs (`positions`: each one's place in the computer's order).
    static func row(_ item: ProjectWorkspace, positions: [TerminalID: Int]) -> Row {
        let members = item.terminals.filter { positions[$0] != nil }
            .sorted { positions[$0, default: 0] < positions[$1, default: 0] }
        return Row(workspace: item, folder: item.folder, terminals: members)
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

    /// The letters and the hue of a project's tile: those it chose in its
    /// settings (0.29), else those its name gives, as the list draws it.
    func tile(root: String) -> (letters: String, hue: Int)? {
        guard let group = groups.first(where: { $0.id == Data(root.utf8) }) else { return nil }
        let items = group.workspaces.compactMap(\.workspace)
        let hue =
            items.lazy.compactMap(\.colour).first.flatMap(ProjectHue.index)
            ?? Computer.hues(groups.map { (root: String(decoding: $0.id, as: UTF8.self), name: $0.name) })[root] ?? 0
        return (items.lazy.compactMap(\.letters).first ?? Computer.letters(group.name), hue)
    }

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

    /// The computer is known to be of before 0.16: it refused the catalog as
    /// such a one does, or its catalog has no shared workspaces. Not while
    /// the catalog has not come: that says nothing of its age.
    var older: Bool { legacy || catalog.map { !$0.named } ?? false }
    /// The catalog is on its way: neither come nor refused. A new workspace
    /// waits for it, so that it goes the computer's own road.
    var awaited: Bool { catalog == nil && !legacy && failure == nil }

    /// Asks for the catalog where it is awaited and no read is on its way.
    func readIfAwaited(on host: Computer) {
        if awaited && read == nil { refresh(on: host) }
    }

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
