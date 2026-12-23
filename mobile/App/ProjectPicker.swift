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
            guard folder.utf8.elementsEqual(target.folder.utf8) else { throw ProjectFileIssue.changed }
            guard host.has(terminal), let bridge = host.bridge else { throw ProjectFileIssue.offline }
            let files = try await bridge.projectFiles(terminal: terminal.id, in: folder)
            guard files.root.utf8.elementsEqual(target.root.utf8) else { throw ProjectFileIssue.changed }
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
            heading(files.names?.files.root ?? terminal.facts.folder)
            if let names = files.names {
                field
                ProjectOutline(
                    paths: names.files.paths, matches: results, filtering: !query.isEmpty,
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
        .task(id: Where(branch: terminal.workspaceBranch, folder: terminal.facts.folder, online: host.has(terminal))) {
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
        let branch: Data?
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
        let near = drafts.filter { FolderPath.holds(files.names?.files.root ?? terminal.facts.folder, $0.whole) }
        return near + drafts.filter { draft in !near.contains { $0 === draft } }
    }

    private func heading(_ folder: String) -> some View {
        HStack(spacing: 0) {
            Text(verbatim: ReviewSource.visible((folder as NSString).lastPathComponent))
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
        guard !opening, names.files.paths.indices.contains(i), searched == query else { return }
        let line = ProjectQuery(query).line
        opening = true
        action = Task {
            defer { if !Task.isCancelled { opening = false } }
            do {
                let value = try await host.read(names.files.paths[i], in: names.files, of: terminal)
                if !Task.isCancelled { present(value, line: line) }
            } catch {
                if !Task.isCancelled { notice = ProjectCopy.message(error) }
            }
        }
    }
}

extension Computer {
    /// Whether a terminal is still its own, and can be worked with.
    func has(_ terminal: Terminal) -> Bool { canInteract && terminals[terminal.id] === terminal }

    /// Throws when a project's files are no longer those of the terminal.
    func check(_ files: ProjectFiles, of terminal: Terminal) throws {
        guard has(terminal) else { throw ProjectFileIssue.offline }
        guard files.matches(bridge?.greeting, terminal: terminal.id, folder: terminal.facts.folder) else {
            throw ProjectFileIssue.changed
        }
    }

    /// A file of a terminal's project, or what is being written in it.
    func read(_ path: String, in files: ProjectFiles, of terminal: Terminal) async throws -> ProjectDraft {
        let shelf = FileShelf.of(self)
        await shelf.open(for: profile)
        if let draft = shelf.draft(at: FolderPath.join(files.root, path)) { return draft }
        try check(files, of: terminal)
        guard let bridge else { throw ProjectFileIssue.offline }
        let branch = terminal.workspaceBranch
        let file = try await bridge.openFile(path, in: files)
        try Task.checkCancellation()
        try check(files, of: terminal)
        guard branch == terminal.workspaceBranch else { throw ProjectFileIssue.changed }
        return shelf.one(ProjectDraft(SourceFile(file, branch: branch), root: files.root))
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
/// paths, ranking and line-number handling as Files.
private struct ProjectOutline: View {
    let paths: [String]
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
        var id: Data { Data(path.utf8) }
    }
    private struct Key: Equatable {
        let expanded: Set<Data>
        let paths: [String]
    }
    @State private var expanded = Set<Data>()
    @State private var rows = [Entry]()

    var body: some View {
        List {
            if !drafts.isEmpty { DraftRows(drafts: drafts, resume: resume) }
            if filtering {
                ForEach(matches, id: \.self) { i in
                    if paths.indices.contains(i) { entry(Entry(path: paths[i], depth: 0, file: i)) }
                }
            } else {
                ForEach(rows) { row in entry(row) }
            }
        }
        .listStyle(.plain).scrollContentBackground(.hidden)
        .environment(\.defaultMinListRowHeight, 40)
        .overlay {
            if paths.isEmpty, drafts.isEmpty {
                ContentUnavailableView("No project files", systemImage: "folder")
            } else if let missed {
                ContentUnavailableView.search(text: missed)
            }
        }
        .task(id: Key(expanded: expanded, paths: paths)) {
            let result = await Self.outline(paths, expanded: expanded)
            if !Task.isCancelled { rows = result }
        }
    }

    private func entry(_ row: Entry) -> some View {
        let folder = row.file == nil
        let showing = expanded.contains(row.id)
        let label = ReviewSource.visible(filtering ? row.path : (row.path as NSString).lastPathComponent)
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
                Text(verbatim: label).font(.subheadline).lineLimit(1).truncationMode(.middle)
            }
            .padding(.leading, CGFloat(min(5, row.depth)) * 13)
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: label))
        .accessibilityValue(folder ? Text(showing ? "Expanded" : "Collapsed") : Text(verbatim: ""))
        .accessibilityIdentifier((folder ? "inspector-folder-" : "inspector-file-") + row.path)
        .listRowSeparator(.hidden).listRowBackground(Color.clear)
        .listRowInsets(.init(top: 0, leading: 10, bottom: 0, trailing: 8))
    }

    @concurrent private static func outline(_ paths: [String], expanded: Set<Data>) async -> [Entry] {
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
                let folder = Entry(path: String(path[..<slash]), depth: depth, file: nil)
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
                pending[depth].append(Entry(path: path, depth: depth, file: i))
            }
        }
        finish(below: -1)
        return result
    }
}
