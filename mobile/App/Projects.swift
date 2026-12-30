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
        var branch: String { workspace?.on ?? "" }
    }

    /// Keep the order supplied by this computer, including interleaved projects.
    private(set) var rows: [Row] = []
    private(set) var groups: [Group] = []
    private var labels = [Data: String]()
    /// The folders in no project that something runs in, each with its
    /// Terminals: known also while the computer is away.
    private(set) var loose: [Row] = []
    /// The projects on their way there, known in the same way.
    private(set) var coming = [ComingProject]()
    /// How much of each of them is there, in percent, by its id: asked for
    /// while its row is in sight.
    private(set) var arrived = [String: Int]()
    /// The folders of projects that are being taken out of the list: with
    /// their last tab closed there is no page of them to go to.
    @ObservationIgnored var leaving = Set<String>()
    /// The profile new work starts with, by the folder of its project and by ""
    /// that of every project that chose none: known in the same way.
    private(set) var usual = [String: String]()
    private(set) var catalog: ProjectCatalog? {
        didSet {
            profiles = catalog?.profiles
            if let catalog { (byItself, agentSetup) = (catalog.byItself, catalog.agentSetup) }
        }
    }
    /// The computer's profiles (0.25), as its list has them or as it told
    /// them since; nil for a computer of before them.
    var profiles: [AgentProfile]? { didSet { if let profiles { known = profiles } } }
    /// What the computer does of itself about new versions, and how Moonship
    /// is set up in its agents: told in the same two ways, and known also
    /// while it is away.
    var byItself: ByItself?
    var agentSetup: MoonshipSetup?
    /// Those it told last, and the projects with their work, also while it is
    /// away or reached anew: `profiles` and `groups` hold what holds now.
    private(set) var known = [AgentProfile]()
    private(set) var told = [Group]()
    private(set) var failure: String?
    private(set) var saving = false
    /// What comes next for each workspace, as last read in this connection.
    private(set) var ships = [Data: ShipStatus]()
    /// How often a page read of its pull request what the list may not know
    /// yet: it looks at them seldom by itself.
    var pullNews = 0
    @ObservationIgnored private var shipping = [Data: Task<Void, Never>]()
    /// The looks at the computer alone that are under way.
    @ObservationIgnored private var looks = [Data: Task<ShipStatus?, Never>]()
    /// What GitHub said last of each, for the looks at the computer alone.
    @ObservationIgnored private var seen = [Data: ShipStatus.Seen]()
    /// Why GitHub could not be asked of each, until it answers.
    @ObservationIgnored private var missed = [Data: String]()
    /// The workspaces GitHub is being asked about now, each by its look.
    private var asking = [Data: UUID]()
    /// Why the computer's newest look at each failed, until one goes well.
    private(set) var troubles = [Data: String]()
    /// What was written on the workspaces and is not sent yet.
    @ObservationIgnored var shelf = WorkShelf.shared
    /// What is done with each workspace's changes: the step at work, the
    /// commit being written. It outlives the page and the connection.
    @ObservationIgnored private var books = [Data: ChangesBook]()
    /// The same of each workspace's pull request.
    @ObservationIgnored private var pulls = [Data: PullBook]()
    /// The repositories of each row that has several, as its Changes shows them.
    @ObservationIgnored private var several = [Data: Repositories]()
    /// The workspace each Terminal was seen in last.
    @ObservationIgnored private var homes = [TerminalID: Data]()
    /// Workspaces on their way, shown last in their project until listed.
    var starts = [Starting]()
    /// By project, the names of started ones the list does not have yet.
    @ObservationIgnored var given = [String: Set<String>]()
    /// Those given up while nobody knew whether they started.
    @ObservationIgnored var gone = [Starting]()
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
        troubles = [:]
        last = [:]
        catalog = nil
        failure = nil
        arrived = [:]
        saving = false
        refreshAfterSave = false
        legacy = false
    }

    /// Another account's work is not this one's.
    func forget() {
        (rows, groups, told, labels, loose, coming, known) = ([], [], [], [:], [], [], [])
        (books, pulls, several, homes) = ([:], [:], [:], [:])
        (byItself, agentSetup) = (nil, nil)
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
            case .success(let catalog): take(catalog, on: host)
            case .failure(let error):
                legacy =
                    catalog == nil
                    && (error as? BridgeFailure == .ended || error as? BridgeFailure == .remote("malformed request"))
                failure =
                    legacy
                    ? String(localized: "Update Moonship on this computer and reconnect to use Projects.")
                    : error.localizedDescription
                arrange(on: host)
                if legacy { host.neighbours.listed(nil, on: host) }
            }
            read = nil
        }
    }

    /// `animated`: what changed its place in the list goes there in sight.
    func update(
        on host: Computer, animated: Bool = false, _ change: (Bridge) async throws -> ProjectCatalog
    ) async throws {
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
        let catalog: ProjectCatalog
        do { catalog = try await change(bridge) } catch { throw error.onceSent }
        guard host.bridge === bridge, host.canInteract else { throw WorkspaceIssue.check }
        withAnimation(animated ? .snappy : nil) { take(catalog, on: host) }
    }

    /// What the computer has, as it told it just now.
    func take(_ catalog: ProjectCatalog, on host: Computer) {
        let before = self.catalog?.coming ?? []
        self.catalog = catalog
        failure = nil
        arrange(on: host)
        for repositories in several.values { repositories.listed() }
        for item in catalog.workspaces { given[item.root]?.remove(item.name.lowercased()) }
        // What was started over a line that ended before the answer.
        for start in starts where start.unsure { start.look(in: catalog) }
        gone.removeAll(where: \.late)
        host.neighbours.listed(catalog.network, on: host)
        host.onListed?(before)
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
            let read: Result<ShipStatus, Error>
            do { read = .success(try await bridge.ship(item.id)) } catch { read = .failure(error) }
            guard let self, let host, !Task.isCancelled else { return nil }
            looks[key] = nil
            guard host.bridge === bridge else { return nil }
            switch read {
            case .success(let local):
                store(local.with(seen[key]).missing(missed[key]), for: key)
                return local
            case .failure(let error):
                troubles[key] = error.localizedDescription
                repositories(holding: key)?.missed(key)
                return nil
            }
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

    /// It is looked at once more: why the last look did not go is forgotten,
    /// so that a step that needs to know waits for the new answer.
    func forgive(_ key: Data) { if looks[key] != nil { troubles[key] = nil } }

    private func store(_ status: ShipStatus, for key: Data) {
        ships[key] = status
        troubles[key] = nil
        books[key]?.last = status
        repositories(holding: key)?.read(status, of: key)
    }

    /// The folder of a repository is gone: nothing that was read of it is
    /// true of it any more.
    func lose(_ key: Data) {
        guard ships[key]?.git != false, let gone = ShipStatus.gone else { return }
        shipping[key]?.cancel()
        looks[key]?.cancel()
        (looks[key], asking[key], seen[key], missed[key]) = (nil, nil, nil, nil)
        store(gone, for: key)
    }

    /// Reads what waits in a row that came in front, and what GitHub says of
    /// it. Of several repositories the computer looks at all of them once,
    /// and GitHub is asked of the chosen one.
    func look(at row: ProjectWorkspace, on host: Computer) {
        repositories(of: row.id.key, on: host)?.look()
        if let item = item(stands(for: row.id.key, on: host)) { ship(item, on: host, refresh: true) }
    }

    /// Returns once the computer's newest look at the workspace is there.
    func looked(_ key: Data) async {
        while let look = looks[key] { _ = await look.value }
    }

    /// GitHub is being asked about this workspace now.
    func asksGitHub(_ key: Data) -> Bool { asking[key] != nil }

    /// The changes of the workspace `terminal` works in; of its folder where
    /// the computer names no workspace. Where that has several Git
    /// repositories they are those of one: of `repository`, which a page
    /// names, else of the chosen one.
    func changes(of terminal: Terminal, on host: Computer, in repository: Data? = nil) -> ChangesBook {
        let folder = Data(terminal.changesFolder.utf8)
        let home = home(of: terminal)
        guard let key = repository ?? home.map({ stands(for: $0, on: host) }) else {
            return books[folder] ?? open(folder, of: nil, in: folder, on: host)
        }
        // Opened before the computer had named the workspace: the page goes
        // on with what it read, and the notes written on it stay. Those of a
        // folder elsewhere, where the tab only is by now, are not its own.
        let own = item(key).map { terminal.reads(in: $0.folder) } == true
        let row = home ?? row(holding: key)?.workspace?.id.key
        return books[key] ?? open(key, of: row, in: own ? folder : nil, on: host)
    }

    /// The changes of one of the repositories of a row, by its key.
    func changes(in repository: Data, of row: Data, on host: Computer) -> ChangesBook {
        books[repository] ?? open(repository, of: row, in: nil, on: host)
    }

    private func open(_ key: Data, of row: Data?, in folder: Data?, on host: Computer) -> ChangesBook {
        let book = folder.flatMap { books.removeValue(forKey: $0) } ?? ChangesBook(key: key, host: host)
        // The notes on several repositories go to the agent together: the row
        // keeps them.
        let notes = row == key ? nil : row.map { words(of: $0, in: nil, on: host).notes }
        book.moves(to: key, with: words(of: row == nil ? nil : key, in: folder, on: host), notes: notes)
        books[key] = book
        return book
    }

    /// The pull request of the workspace `terminal` works in, of the same
    /// repository as its changes.
    func pull(of terminal: Terminal, on host: Computer, in repository: Data? = nil) -> PullBook {
        let key = repository ?? home(of: terminal).map { stands(for: $0, on: host) }
        if let book = pulls[key ?? Data()] { return book }
        let book = PullBook(key: key ?? Data(), host: host, words: words(of: key, in: nil, on: host))
        pulls[key ?? Data()] = book
        return book
    }

    // MARK: Several repositories

    /// The Git repositories of the row `terminal` is in, where it has several.
    func repositories(of terminal: Terminal, on host: Computer) -> Repositories? {
        home(of: terminal).flatMap { repositories(of: $0, on: host) }
    }

    /// Those of a row, by its key.
    func repositories(of row: Data, on host: Computer) -> Repositories? {
        guard let item = rows.first(where: { $0.workspace?.id.key == row })?.workspace, item.repos.count > 1 else {
            return nil
        }
        if let known = several[row] { return known }
        let made = Repositories(row, on: host)
        several[row] = made
        return made
    }

    /// The pull request that a row's one way there leads to, and of which
    /// repository, where it has several.
    func request(of row: ProjectWorkspace, on host: Computer) -> (number: Int, repository: Data?)? {
        guard let several = repositories(of: row.id.key, on: host) else {
            return ships[stands(for: row.id.key, on: host)]?.pr.map { ($0.number, nil) }
        }
        return several.pull.map { ($0.number, Data($0.workspace.utf8)) }
    }

    /// How many files are changed in a row, in all of its repositories
    /// together; nil where nothing was read there yet.
    func files(of row: ProjectWorkspace, on host: Computer) -> Int? {
        repositories(of: row.id.key, on: host)?.files ?? ships[stands(for: row.id.key, on: host)]?.files
    }

    /// What was seen last of each repository of a row that names them, by
    /// its key.
    func looks(of row: ProjectWorkspace, on host: Computer) -> [Data: RepositoryLook] {
        if let several = repositories(of: row.id.key, on: host) { return several.looks }
        return row.repos.reduce(into: [:]) { looks, one in
            looks[one.id.key] = ships[one.id.key].map { RepositoryLook($0, of: one.id) }
        }
    }

    /// Those that one belongs to, where a page showed them.
    func repositories(holding key: Data) -> Repositories? {
        guard !several.isEmpty, let item = row(holding: key)?.workspace, item.repos.count > 1 else { return nil }
        return several[item.id.key]
    }

    /// What stands for a row where one repository is meant: itself; the
    /// chosen one of several; the only one in a folder that has no Git of its own.
    private func stands(for row: Data, on host: Computer) -> Data {
        if let several = repositories(of: row, on: host) { return several.chosen }
        return rows.first { $0.workspace?.id.key == row }?.workspace?.repos.first?.id.key ?? row
    }

    /// The row that a key is of: its own, or that of one of its repositories.
    func row(holding key: Data) -> Row? {
        rows.first { $0.workspace?.id.key == key }
            ?? rows.first { $0.workspace?.repos.contains { $0.id.key == key } == true }
    }

    /// What the repository with this key is called, where its row has several.
    func called(_ key: Data) -> String? {
        guard let item = row(holding: key)?.workspace, item.repos.count > 1 else { return nil }
        return item.repos.first { $0.id.key == key }.map { ReviewSource.visible($0.name) }
    }

    /// The same as a button says it.
    func short(_ key: Data) -> String? {
        guard let all = row(holding: key)?.workspace?.repos, all.count > 1 else { return nil }
        return all.first { $0.id.key == key }.map(all.short)
    }

    /// What a pull request of the repository with this key is called: "#8",
    /// and where its row has several "server #8".
    func called(_ number: Int, of key: Data) -> String {
        [short(key), "#\(number)"].compactMap(\.self).joined(separator: " ")
    }

    /// The repository with this key, of a row that names its repositories.
    func repository(_ key: Data) -> ProjectRepository? {
        row(holding: key)?.workspace?.repos.first { $0.id.key == key }
    }

    /// A workspace by its key; one repository of several as one of its own.
    func item(_ key: Data) -> ProjectWorkspace? {
        guard let item = row(holding: key)?.workspace else { return nil }
        return item.repos.first { $0.id.key == key }.map(item.alone) ?? item
    }

    /// The repository a note was written in, as a page names it; nothing
    /// where there are not several.
    func key(of note: ReviewSource, for terminal: Terminal) -> Data? {
        guard let item = row(for: terminal.id)?.workspace, item.repos.count > 1 else { return nil }
        return note.repository ?? item.id.key
    }

    /// Every id that is done something with in a row: its own and those of
    /// its repositories.
    static func ids(of item: ProjectWorkspace) -> [ProjectID] {
        [item.id] + item.repos.map(\.id).filter { $0 != item.id }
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

    /// Another Terminal, open now, of the workspace that a closed one was in.
    func neighbour(of closed: TerminalID, on host: Computer) -> TerminalID? {
        guard let key = homes[closed] else { return nil }
        return rows.first { $0.workspace?.id.key == key }?.terminals.first { $0 != closed && host.terminals[$0] != nil }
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
        if self.groups != groups { self.groups = groups }
        if (catalog != nil || failure != nil) && told != groups {
            told = groups
            labels = Self.distinctNames(groups)
        }
        if catalog != nil || failure != nil {
            let loose = loose(on: host, order.filter { !grouped.contains($0) }, positions)
            if self.loose != loose { self.loose = loose }
        }
        if let catalog {
            if coming != catalog.coming {
                coming = catalog.coming
                arrived = arrived.filter { at in coming.contains { $0.id.word == at.key } }
            }
            let usual = usual(on: host)
            if self.usual != usual { self.usual = usual }
        }
        last = last.filter { positions[$0.value] != nil }
        if let current = host.selected { remember(current, on: host) }
    }

    private func usual(on host: Computer) -> [String: String] {
        var usual = [String: String]()
        usual[""] = host.lastStarted(in: nil).profile
        for item in rows.compactMap(\.workspace) where item.lastStart != nil {
            usual[item.root] = host.lastStarted(in: item.root).profile
        }
        return usual
    }

    /// What is in no project: the folders the computer tells of, and of what
    /// it does not say a folder of, that in which each was opened.
    private func loose(
        on host: Computer, _ open: [TerminalID], _ positions: [TerminalID: Int]
    ) -> [Row] {
        var rows = (catalog?.temps ?? []).map { Self.row($0, positions: positions) }
        // The chat of a project on its way stands under that.
        let known = Set(rows.flatMap(\.terminals) + (catalog?.coming.compactMap(\.terminal) ?? []))
        for id in open where !known.contains(id) {
            // A Helper stands under the one that opened it, wherever that is.
            if let opener = host.layout.parents[id], positions[opener] != nil { continue }
            let first = host.terminals[id]?.firstFolder ?? ""
            let folder = first.isEmpty ? host.facts[id]?.folder ?? "" : first
            if let at = rows.firstIndex(where: { $0.workspace == nil && $0.folder.utf8.elementsEqual(folder.utf8) }) {
                rows[at].terminals.append(id)
            } else {
                rows.append(Row(workspace: nil, folder: folder, terminals: [id]))
            }
        }
        return rows.filter { !$0.terminals.isEmpty || $0.workspace?.isGone == true || $0.workspace?.isSaved == true }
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
        guard let group = told.first(where: { $0.id == Data(root.utf8) }) else { return nil }
        let items = group.workspaces.compactMap(\.workspace)
        let hue =
            items.lazy.compactMap(\.colour).first.flatMap(ProjectHue.index)
            ?? Computer.hues(of: groups.flatMap(\.workspaces))[root] ?? 0
        return (items.lazy.compactMap(\.letters).first ?? Computer.letters(group.name), hue)
    }

    func projectName(_ row: Row) -> String {
        labels[Data((row.workspace?.root ?? row.folder).utf8)] ?? row.project
    }

    func projectName(for item: ProjectWorkspace) -> String {
        ReviewSource.visible(labels[Data(item.root.utf8)] ?? item.project)
    }

    func workspaceName(_ item: ProjectWorkspace) -> String {
        let title = labels[Data(item.root.utf8)] ?? item.project
        return ReviewSource.visible(item.name == item.project ? title : title + " · " + item.name)
    }

    /// The tab of a row that the person was in last: where the row leads. A
    /// Helper is gone to by its own.
    func remember(_ terminal: TerminalID, on host: Computer) {
        guard let row = row(for: terminal) ?? loose(for: terminal), host.tabs(in: row).contains(terminal) else { return }
        last[row.id] = terminal
    }

    /// Asks once a second how much of a project on its way to `host` is there.
    /// One that the computer knows no more is there by now or was given up:
    /// the next list says which.
    func watch(_ project: ComingProject, on host: Computer) async {
        let id = project.id.word
        while !Task.isCancelled {
            if host.canInteract, case .success(let told) = await host.projectAnswer(["coming", id]),
                coming.contains(where: { $0.id == project.id })
            {
                let percent = CloneProgress(told)?.percent
                if arrived[id] != percent { arrived[id] = percent }
            }
            try? await Task.sleep(for: .seconds(1))
        }
    }

    /// The folder in no project that a Terminal is in.
    func loose(for terminal: TerminalID) -> Row? { loose.first { $0.terminals.contains(terminal) } }

    /// A workspace by its id in the computer's list, or by that of one of its
    /// repositories, and a project by its folder, as the computer told them last.
    func row(of workspace: String) -> Row? {
        rows.first { $0.workspace?.id.word == workspace }
            ?? rows.first { $0.workspace?.repos.contains { $0.id.word == workspace } == true }
    }
    func group(of root: String) -> Group? { told.first { $0.primary?.root.utf8.elementsEqual(root.utf8) == true } }
    /// The repositories of the project that `item` is in, where the computer
    /// tells of any: those that a piece of work was made in can be fewer.
    func projectRepositories(of item: ProjectWorkspace) -> [ProjectRepository] {
        let own = group(of: item.root)?.primary?.repos ?? []
        return own.isEmpty ? item.repos : own
    }

    func row(for terminal: TerminalID?) -> Row? {
        guard let terminal else { return nil }
        return groups.lazy.flatMap(\.workspaces).first { $0.terminals.contains(terminal) }
    }

    /// The tabs of one strip, in the `order` of the computer's: all that is
    /// open in the project of this Terminal, on a branch or not, as they are rows
    /// beside each other in the list. A folder in no project has its own strip;
    /// nothing where no row holds the Terminal.
    func strip(with terminal: TerminalID, in order: [TerminalID]) -> [TerminalID]? {
        guard let row = row(for: terminal) else { return loose(for: terminal)?.terminals }
        guard let item = row.workspace else { return row.terminals }
        return tabs(order) { $0.root.utf8.elementsEqual(item.root.utf8) }
    }

    /// Those of them in the same folder, whatever each was begun as.
    func folder(with terminal: TerminalID, in order: [TerminalID]) -> [TerminalID]? {
        guard let item = row(for: terminal)?.workspace else { return strip(with: terminal, in: order) }
        return tabs(order) {
            $0.root.utf8.elementsEqual(item.root.utf8) && $0.folder.utf8.elementsEqual(item.folder.utf8)
        }
    }

    private func tabs(_ order: [TerminalID], of those: (ProjectWorkspace) -> Bool) -> [TerminalID] {
        let open = Set(groups.flatMap(\.workspaces).filter { $0.workspace.map(those) == true }.flatMap(\.terminals))
        return order.filter(open.contains)
    }

    /// Whether something of this project is open among `there`.
    func opens(in root: String, among there: Set<TerminalID>) -> Bool {
        groups.first { $0.id == Data(root.utf8) }?.workspaces.contains { !there.isDisjoint(with: $0.terminals) } == true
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
        // Reached anew, the computer has not said yet what it can: the one here stays.
        return ([here] + groups.map(\.primary)).lazy.compactMap { $0 }.first { catalog == nil || canStart(in: $0) }
    }
}

extension Terminal {
    /// The one name of what is in it: in the list, on its tab and over its chat.
    var called: String { host?.called(id) ?? facts.displayName }

    /// Used to start a sibling or group existing sessions. Reads, edits and
    /// transfers continue checking the live path advertised by the terminal.
    var workspaceFolder: String {
        host?.projects.row(for: id)?.folder ?? (firstFolder.isEmpty ? facts.folder : firstFolder)
    }

    var workspaceBranch: Data? {
        host?.projects.row(for: id)?.workspace.map { Data($0.branch.utf8) }
    }

    /// The branches of all repositories of its workspace: another one checked
    /// out in any of them brings other files.
    var workspaceBranches: [String]? { host?.projects.row(for: id)?.workspace?.branches }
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

    /// A workspace: back to where the person was in it.
    func open(_ row: Projects.Row, on host: Computer) {
        if let terminal = host.projects.preferred(in: row), host.terminals[terminal] != nil {
            panel = nil
            select(host, terminal)
            return
        }
        // No tab is there to go to, and none is opened unasked.
        guard let item = row.workspace else { return }
        openPage(at: item, on: host)
    }

    /// A Terminal in a workspace's folder, as "New Tab" asks for one.
    func openProject(_ item: ProjectWorkspace, on host: Computer) {
        openWorkspace(on: host, of: item.id.word) { try await $0.openProject(item.id) }
    }

    /// Computers that can take a new workspace, the one on screen first.
    var workspaceComputers: [Computer] {
        ([current].compactMap { $0 } + computers.filter { $0 !== current })
            .filter { $0.profile.mode == .moonship && $0.canInteract && $0.projects.catalog != nil }
    }

    /// `row`: the workspace whose row was pressed for it. `opened`: called
    /// once it is in front.
    func openWorkspace(
        on host: Computer, of row: String? = nil, chat: Bool = false, failure: ((Error) -> Void)? = nil,
        open: @MainActor @escaping (Bridge) async throws -> TerminalID, opened: ((Terminal) -> Void)? = nil
    ) {
        let selected = currentTerminal
        guard let opening = TerminalOpening(on: host, from: selected) else {
            guard let row, host.workspaceOpening != nil else { return }
            // Pressed once more, it comes in front after all.
            if host.opens == row { host.opensBehind = false } else { notice = WorkspaceIssue.busy.localizedDescription }
            return
        }
        host.opens = row
        let computer = focused
        let origin = panel?.id
        let column = compactColumn
        let begun = newWorkInSight
        // Nothing was opened or done since that it would come in front of.
        @MainActor func wanted() -> Bool {
            panel?.id == origin && newWorkInSight == begun && !host.opensBehind
        }
        Task {
            defer { opening.finish() }
            do {
                guard opening.current else { return }
                let id = try await open(opening.bridge)
                guard opening.current else { return }
                host.projects.refresh(on: host)
                if chat { await host.awaitOpened(id, chat: true) }
                // On an empty computer the sidebar can select our new
                // terminal before the reply. Keep a later user choice.
                let first = selected == nil && current === host && currentTerminal?.id == id
                guard acceptsNavigation, opening.shouldSelect,
                    focused == computer, currentTerminal === selected || first, compactColumn == column, wanted()
                else { return }
                panel = nil
                host.selectOpened(id)
                if let terminal = host.terminals[id] { opened?(terminal) }
            } catch {
                guard opening.current else { return }
                // It may have been saved before its terminal failed.
                host.projects.refresh(on: host)
                if let failure, wanted() {
                    failure(error)
                } else {
                    notice = error.localizedDescription
                }
            }
        }
    }
}
