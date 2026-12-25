import MoonshipBridge
import QuickLook
import SwiftUI

/// A project's files in the column beside the work: its folders as an
/// outline, and a field that finds any of them. A file opens as a tab.
struct ProjectPicker: View {
    let host: Computer
    let terminal: Terminal
    /// The working file of a diff or of a conflict, opened at once in the
    /// list's place.
    var initial: ProjectTarget?

    var body: some View {
        if let initial {
            WorkingFile(host: host, terminal: terminal, target: initial)
        } else {
            ProjectColumn(host: host, terminal: terminal)
        }
    }
}

/// The file a diff or a conflict is of, as it is in its folder now. One
/// with no text to change, as a picture, is shown by the system.
private struct WorkingFile: View {
    let host: Computer
    let terminal: Terminal
    let target: ProjectTarget
    @State private var draft: ProjectDraft?
    @State private var failure: String?
    @State private var ticket = UUID()
    @State private var looking: URL?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Group {
            if let draft {
                ProjectEditor(terminal: terminal, host: host, draft: draft)
            } else if let failure {
                RetryNotice(error: failure) { ticket = UUID() }
            } else {
                ProgressView("Opening file")
            }
        }
        .navigationTitle(ReviewSource.visible((target.path as NSString).lastPathComponent))
        .navigationBarTitleDisplayMode(.inline)
        .task(id: ticket) { await load() }
        .onChange(of: host.has(terminal)) { _, online in
            if online && draft == nil && failure != nil { ticket = UUID() }
        }
        .quickLookPreview($looking)
        .onChange(of: looking) { old, new in
            if let old { PassingFile.remove(old) }
            if new == nil { dismiss() }
        }
    }

    private func load() async {
        guard draft == nil else { return }
        failure = nil
        let folder = terminal.facts.folder
        do {
            // What is being written opens with no computer in reach.
            let shelf = FileShelf.of(host)
            await shelf.open(for: host.profile)
            let whole = FolderPath.join(target.root, target.path)
            if let kept = shelf.draft(at: whole) { return show(kept) }
            guard host.has(terminal), let bridge = host.bridge else { throw ProjectFileIssue.offline }
            let files: ProjectFiles
            if let repository = target.repository {
                files = try await bridge.projectFiles(of: repository)
            } else {
                guard folder.utf8.elementsEqual(target.folder.utf8) else { throw ProjectFileIssue.changed }
                files = try await bridge.projectFiles(terminal: terminal.id, in: folder)
                guard files.root.utf8.elementsEqual(target.root.utf8) else { throw ProjectFileIssue.changed }
            }
            do {
                let value = try await host.read(target.path, in: files, of: terminal)
                if !Task.isCancelled { show(value) }
            } catch let issue as ProjectFileIssue where issue == .unsupported || issue == .large {
                looking = try await terminal.files.look(at: whole)
            }
        } catch {
            if !Task.isCancelled { failure = ProjectCopy.message(error) }
        }
    }

    private func show(_ value: ProjectDraft) {
        terminal.recentFiles.remember(value.file.path, in: value.file.key)
        value.go(to: target.line)
        draft = value
    }
}

private struct ProjectColumn: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @State private var results: [Int] = []
    @State private var query = ""
    @State private var searched = ""
    @State private var notice: String?
    @State private var opening = false
    @State private var reading = false
    @State private var action: Task<Void, Never>?
    @FocusState private var focused: Bool

    private var files: FilesModel { terminal.files }

    var body: some View {
        VStack(spacing: 0) {
            heading
            if let names = files.names {
                field
                ProjectOutline(
                    names: names, repositories: host.repositories(of: terminal), marked: marked,
                    first: first, matches: results,
                    filtering: !query.isEmpty,
                    missed: searched == query && !query.isEmpty && results.isEmpty ? query : nil,
                    drafts: query.isEmpty ? drafts : [], open: { open($0, in: names) }, resume: { present($0, line: nil) }
                )
                .disabled(opening || searched != query)
                .scrollDismissesKeyboard(.interactively)
                .task(id: SearchID(names: names.id, text: query)) { await filter(names) }
            } else if let trouble = files.namesTrouble {
                if drafts.isEmpty {
                    RetryNotice(error: ProjectCopy.message(trouble)) { Task { await read() } }
                } else {
                    List {
                        DraftRows(drafts: drafts) { present($0, line: nil) }
                        Section {
                            Text(verbatim: ProjectCopy.message(trouble)).font(.subheadline)
                                .foregroundStyle(Ink.secondary)
                            Button("Try Again") { Task { await read() } }
                        }
                        .listRowBackground(Color.clear)
                    }
                    .listStyle(.plain).scrollContentBackground(.hidden)
                }
            } else {
                ProgressView("Loading project files").frame(maxHeight: .infinity)
            }
        }
        .alert(
            "The file was not opened", isPresented: Binding(get: { notice != nil }, set: { if !$0 { notice = nil } })
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: notice ?? "")
        }
        // A checkout can change beneath the same terminal, and the terminal
        // go to another folder: the names are read again, the search and
        // the drafts stay.
        .task(
            id: Where(
                branches: terminal.workspaceBranches, folder: terminal.facts.folder, online: host.has(terminal))
        ) {
            await FileShelf.of(host).open(for: host.profile)
            await read()
        }
        .onDisappear {
            action?.cancel()
            action = nil
            opening = false
        }
    }

    private struct Where: Equatable {
        let branches: [String]?
        let folder: String
        let online: Bool
    }

    private struct SearchID: Equatable {
        let names: UUID
        let text: String
    }

    /// Those of this project first.
    private var drafts: [ProjectDraft] {
        let drafts = FileShelf.of(host).drafts
        let roots = files.names?.parts.map(\.files.root) ?? [terminal.facts.folder]
        let near = drafts.filter { draft in roots.contains { FolderPath.holds($0, draft.whole) } }
        return near + drafts.filter { draft in !near.contains { $0 === draft } }
    }

    /// The repositories with changes.
    private var marked: Set<Data> {
        guard let row = host.projects.row(for: terminal.id)?.workspace else { return [] }
        return Set(host.projects.looks(of: row, on: host).filter(\.value.changed).keys)
    }

    /// The one that stands open at first.
    private var first: Data? {
        host.projects.repositories(of: terminal, on: host)?.chosen ?? host.repositories(of: terminal).first?.id.key
    }

    /// The folder's name; that of the project where its repositories stand
    /// in it by theirs.
    private var title: String {
        let row = host.projects.row(for: terminal.id)
        if let row, row.workspace?.repos.isEmpty == false { return host.projects.projectName(row) }
        return ((files.names?.own.root ?? terminal.facts.folder) as NSString).lastPathComponent
    }

    private var heading: some View {
        HStack(spacing: 0) {
            Text(verbatim: ReviewSource.visible(title))
                .font(.subheadline.weight(.medium)).lineLimit(1).truncationMode(.middle)
                .padding(.leading, 12)
            Spacer(minLength: 0)
            if opening || reading {
                ProgressView().controlSize(.small).frame(width: 44, height: 44)
            } else {
                DeskButton(title: "Refresh", symbol: "arrow.clockwise", id: "inspector-refresh") {
                    Task { await read() }
                }
            }
            DeskButton(title: "Browse Folders", symbol: "folder", id: "inspector-browse") {
                fleet.browseFolders(of: terminal, on: host)
            }
        }
    }

    private var field: some View {
        HStack(spacing: 9) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField(
                "Name or path:line", text: $query, prompt: Text("Name or path:line").foregroundStyle(Ink.tertiary)
            )
            .literalInput()
            .frame(minHeight: 44).contentShape(.rect)
            .onTapGesture { focused = true }
            .accessibilityIdentifier("project-search")
            .focused($focused).submitLabel(.go)
            .onSubmit {
                if let names = files.names, searched == query, let i = results.first { open(i, in: names) }
            }
            if searched != query {
                ProgressView().controlSize(.small)
            }
            if !query.isEmpty {
                Button("Clear Search", systemImage: "xmark.circle.fill") {
                    query = ""
                    focused = true
                }
                .labelStyle(.iconOnly).foregroundStyle(.secondary).frame(minWidth: 44, minHeight: 44)
            }
        }
        .font(.subheadline)
        .padding(.leading, 9).padding(.trailing, 5)
        .background(.quaternary.opacity(0.65), in: .rect(cornerRadius: 8))
        .padding(.horizontal, 8).padding(.vertical, 3)
        .onChange(of: focused) { _, active in
            if active {
                terminal.endKeyPresses()
                terminal.keyboard = false
            }
        }
    }

    private func read() async {
        reading = true
        defer { reading = false }
        host.projects.repositories(of: terminal, on: host)?.look()
        _ = try? await files.project(fresh: true)
    }

    private func filter(_ names: ProjectNames) async {
        let value = query
        guard let matches = try? await names.index.matches(ProjectQuery(value)), !Task.isCancelled, query == value
        else { return }
        searched = value
        results = matches
    }

    private func present(_ value: ProjectDraft, line: Int?) {
        guard fleet.panel == nil, fleet.currentTerminal === terminal else { return }
        focused = false
        if let line { value.go(to: line) }
        host.showDocument(value, in: terminal)
    }

    private func open(_ i: Int, in names: ProjectNames) {
        guard !opening, let (part, path) = names.file(i), searched == query else { return }
        let line = ProjectQuery(query).line
        opening = true
        action = Task {
            defer { if !Task.isCancelled { opening = false } }
            do {
                let value = try await host.read(path, in: part.files, of: terminal)
                if !Task.isCancelled { present(value, line: line) }
            } catch {
                if !Task.isCancelled { notice = ProjectCopy.message(error) }
            }
        }
    }
}

/// What was read of a project's files tells how it was asked for.
protocol ProjectAnswer {
    func matches(_ greeting: Greeting?, terminal: TerminalID, folder: String) -> Bool
    func matches(_ greeting: Greeting?, of id: ProjectID) -> Bool
}
extension ProjectFiles: ProjectAnswer {}
extension ProjectDocument: ProjectAnswer {}

extension Computer {
    /// Whether a terminal is still its own, and can be worked with.
    func has(_ terminal: Terminal) -> Bool { canInteract && terminals[terminal.id] === terminal }

    /// The repositories that the files of a terminal's project go by: each of
    /// several, and the one that lies in a folder without Git. None where the
    /// terminal's folder is all there is.
    func repositories(of terminal: Terminal) -> [ProjectRepository] {
        projects.row(for: terminal.id)?.workspace?.repos ?? []
    }

    /// The path of an open file among those of all repositories: after the
    /// name of its own, where that is another than the workspace's.
    func path(of draft: ProjectDraft, in terminal: Terminal) -> String {
        let one = repositories(of: terminal).first { SourceFile.same($0.folder, draft.root) }
        guard let one, !SourceFile.same(one.folder, terminal.workspaceFolder) else { return draft.file.path }
        return one.name + "/" + draft.file.path
    }

    /// The path of an open file as its agent finds it, from the folder it
    /// started in: "../server/src/lib.rs".
    func near(_ draft: ProjectDraft, in terminal: Terminal) -> String {
        let one = repositories(of: terminal).first { SourceFile.same($0.folder, draft.root) }
        return one?.path(draft.file.path) ?? draft.file.path
    }

    /// What files of a terminal's project are on: its own branch, or that of
    /// the workspace or the repository they were read in by its id.
    struct Stand: Equatable { let branch: Data? }

    /// Nothing once they are no longer the terminal's.
    func stand(of read: some ProjectAnswer, at terminal: Terminal) -> Stand? {
        let greeting = bridge?.greeting
        if read.matches(greeting, terminal: terminal.id, folder: terminal.facts.folder) {
            return Stand(branch: terminal.workspaceBranch)
        }
        guard let row = projects.row(for: terminal.id)?.workspace else { return nil }
        if let one = row.repos.first(where: { read.matches(greeting, of: $0.id) }) {
            return Stand(branch: Data(one.branch.utf8))
        }
        return read.matches(greeting, of: row.id) ? Stand(branch: Data(row.branch.utf8)) : nil
    }

    /// Throws when a project's files are no longer those of the terminal.
    @discardableResult
    func check(_ files: ProjectFiles, of terminal: Terminal) throws -> Stand {
        guard has(terminal) else { throw ProjectFileIssue.offline }
        guard let stand = stand(of: files, at: terminal) else { throw ProjectFileIssue.changed }
        return stand
    }

    /// A file of a terminal's project, or what is being written in it.
    func read(_ path: String, in files: ProjectFiles, of terminal: Terminal) async throws -> ProjectDraft {
        let shelf = FileShelf.of(self)
        await shelf.open(for: profile)
        if let draft = shelf.draft(at: FolderPath.join(files.root, path)) { return draft }
        let stand = try check(files, of: terminal)
        guard let bridge else { throw ProjectFileIssue.offline }
        let file = try await bridge.openFile(path, in: files)
        try Task.checkCancellation()
        guard try check(files, of: terminal) == stand else { throw ProjectFileIssue.changed }
        return shelf.one(ProjectDraft(SourceFile(file, branch: stand.branch), root: files.root))
    }
}

/// The drafts that wait on this device, over the outline.
private struct DraftRows: View {
    let drafts: [ProjectDraft]
    let resume: (ProjectDraft) -> Void

    var body: some View {
        Section {
            ForEach(drafts) { draft in
                Button {
                    resume(draft)
                } label: {
                    HStack(spacing: 7) {
                        Image(systemName: "square.and.pencil").font(.subheadline).foregroundStyle(.secondary)
                            .frame(width: 16)
                        Text(verbatim: ReviewSource.visible(draft.name)).font(.subheadline).lineLimit(1)
                            .truncationMode(.middle)
                    }
                    .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading).contentShape(.rect)
                }
                .buttonStyle(.plain).accessibilityIdentifier("project-draft")
                .listRowSeparator(.hidden).listRowBackground(Color.clear)
                .listRowInsets(.init(top: 0, leading: 10, bottom: 0, trailing: 8))
            }
        } header: {
            HeadingWords("On this device")
        }
    }
}

/// Show the visible part of the outline only. Search uses exactly the same
/// paths, ranking and line-number handling as Files. Where the project has
/// several repositories they are its first rows, each a folder that opens by
/// itself.
private struct ProjectOutline: View {
    let names: ProjectNames
    let repositories: [ProjectRepository]
    /// Those with changes.
    let marked: Set<Data>
    /// The one that stands open at first.
    let first: Data?
    let matches: [Int]
    let filtering: Bool
    /// What was looked for in vain, once the search is through.
    let missed: String?
    let drafts: [ProjectDraft]
    let open: (Int) -> Void
    let resume: (ProjectDraft) -> Void

    private struct Entry: Identifiable, Sendable {
        let path: String
        let depth: Int
        let file: Int?
        /// The name of the repository that this row is.
        var repository: String?
        var id: Data { Data(path.utf8) }
    }
    private struct Key: Equatable {
        let expanded: Set<Data>
        let names: UUID
        let repositories: [ProjectID]
    }
    @State private var expanded = Set<Data>()
    @State private var rows = [Entry]()

    var body: some View {
        List {
            if !drafts.isEmpty { DraftRows(drafts: drafts, resume: resume) }
            if filtering {
                ForEach(matches, id: \.self) { i in
                    if let (part, path) = names.file(i) { entry(Entry(path: part.shown(path), depth: 0, file: i)) }
                }
                if !names.missed.isEmpty {
                    Text(verbatim: RepositoryWords.notSearched(names.missed)).font(.footnote)
                        .foregroundStyle(Ink.secondary).listRowSeparator(.hidden).listRowBackground(Color.clear)
                }
            } else {
                ForEach(rows) { row in entry(row) }
            }
        }
        .listStyle(.plain).scrollContentBackground(.hidden)
        .environment(\.defaultMinListRowHeight, 40)
        .overlay {
            if names.parts.allSatisfy(\.files.paths.isEmpty), repositories.isEmpty, drafts.isEmpty {
                ContentUnavailableView("No project files", systemImage: "folder")
            } else if let missed {
                ContentUnavailableView.search(text: missed)
            }
        }
        .onAppear {
            if expanded.isEmpty, let one = repositories.first(where: { $0.id.key == first }) {
                expanded = [Data(one.name.utf8)]
            }
        }
        .task(id: Key(expanded: expanded, names: names.id, repositories: repositories.map(\.id))) {
            let result = await Self.outline(names, repositories, expanded: expanded)
            if !Task.isCancelled { rows = result }
        }
    }

    private func entry(_ row: Entry) -> some View {
        let folder = row.file == nil
        let showing = expanded.contains(row.id)
        let whole = filtering || row.repository != nil
        let label = ReviewSource.visible(whole ? row.path : (row.path as NSString).lastPathComponent)
        let one = row.repository.flatMap { name in repositories.first { $0.name == name } }
        let changed = one.map { marked.contains($0.id.key) } == true
        return Button {
            if let index = row.file {
                open(index)
            } else if showing {
                expanded.remove(row.id)
            } else {
                expanded.insert(row.id)
            }
        } label: {
            HStack(spacing: 7) {
                if folder {
                    Image(systemName: showing ? "chevron.down" : "chevron.right")
                        .font(.caption2.weight(.medium)).foregroundStyle(.secondary).frame(width: 10)
                }
                Image(systemName: folder ? "folder" : FolderRow(path: row.path, kind: .file).symbol)
                    .font(.subheadline).foregroundStyle(.secondary).frame(width: 16)
                Text(verbatim: label).font(.subheadline.weight(one == nil ? .regular : .medium)).lineLimit(1)
                    .truncationMode(.middle)
                if changed {
                    Spacer(minLength: 4)
                    ChangesDot().padding(.trailing, 6)
                }
            }
            .padding(.leading, CGFloat(min(5, row.depth)) * 13)
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: changed ? label + ", " + ChangesDot.words : label))
        .accessibilityValue(folder ? Text(showing ? "Expanded" : "Collapsed") : Text(verbatim: ""))
        .accessibilityIdentifier((folder ? "inspector-folder-" : "inspector-file-") + row.path)
        .listRowSeparator(.hidden).listRowBackground(Color.clear)
        .listRowInsets(.init(top: 0, leading: 10, bottom: 0, trailing: 8))
    }

    /// The rows in sight: those of each repository under its name, which is
    /// there before its files are listed, and last those that are in none.
    @concurrent private static func outline(
        _ names: ProjectNames, _ repositories: [ProjectRepository], expanded: Set<Data>
    ) async -> [Entry] {
        var result = [Entry]()
        for one in repositories where !one.isMissing {
            let row = Entry(path: one.name, depth: 0, file: nil, repository: one.name)
            result.append(row)
            guard expanded.contains(row.id), let part = names.parts.first(where: { $0.repository?.id == one.id })
            else { continue }
            result += outline(part.files.paths, in: one.name, from: part.first, expanded: expanded)
        }
        for part in names.parts where part.repository == nil {
            result += outline(part.files.paths, in: nil, from: part.first, expanded: expanded)
        }
        return result
    }

    /// Those of files listed together: `first` is the place of the first
    /// among all of them.
    nonisolated private static func outline(
        _ paths: [String], in repository: String?, from first: Int, expanded: Set<Data>
    ) -> [Entry] {
        let top = repository.map { $0 + "/" } ?? ""
        let above = repository == nil ? 0 : 1
        var result = [Entry]()
        var seen = Set<Data>()
        // The Bridge sorts paths bytewise. Keep each folder's files
        // until its subfolders are complete, without a second sort.
        var pending = [[Entry]]()
        func finish(below depth: Int) {
            while pending.count > depth + 1 { result.append(contentsOf: pending.removeLast()) }
        }
        for (i, path) in paths.enumerated() {
            if i.isMultiple(of: 128) && Task.isCancelled { return [] }
            var start = path.startIndex
            var depth = 0
            while let slash = path[start...].firstIndex(of: "/") {
                let folder = Entry(path: top + path[..<slash], depth: above + depth, file: nil)
                if seen.insert(folder.id).inserted {
                    finish(below: depth)
                    result.append(folder)
                }
                guard expanded.contains(folder.id) else { break }
                depth += 1
                start = path.index(after: slash)
            }
            if !path[start...].contains("/") {
                finish(below: depth)
                while pending.count <= depth { pending.append([]) }
                pending[depth].append(Entry(path: top + path, depth: above + depth, file: first + i))
            }
        }
        finish(below: -1)
        return result
    }
}
