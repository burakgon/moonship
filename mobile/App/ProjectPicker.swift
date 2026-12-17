import MoonshipBridge
import SwiftUI

/// The host returns only names. Search on-device, then request exactly the
/// file the user opened. Keep the older Files browser for arbitrary transfers.
struct ProjectPicker: View {
    let host: Computer
    let terminal: Terminal
    var standalone = false
    var inInspector = false
    var initial: ProjectTarget?
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var model: ProjectFiles?
    @State private var index: ProjectSearch?
    @State private var results: [Int] = []
    @State private var visible = 80
    @State private var ticket = UUID()
    @State private var query = ""
    @State private var searched = ""
    @State private var failure: String?
    @State private var notice: String?
    @State private var opening: Int?
    @State private var action: Task<Void, Never>?
    @State private var draft: ProjectDraft?
    @FocusState private var focused: Bool

    private var available: Bool { host.has(terminal) }

    private var drafts: [ProjectDraft] {
        terminal.projectDrafts.filter(\.retained)
    }

    var body: some View {
        Group {
            if let initial {
                if let draft {
                    ProjectEditor(terminal: terminal, host: host, draft: draft)
                } else if let failure {
                    RetryNotice(error: failure) { ticket = UUID() }
                        .navigationTitle((initial.path as NSString).lastPathComponent)
                } else {
                    ProgressView("Opening file").navigationTitle((initial.path as NSString).lastPathComponent)
                }
            } else {
                if inInspector {
                    picker
                } else if standalone {
                    fileBrowser.sheetTitle("Open file")
                } else {
                    fileBrowser.navigationTitle("Open file").navigationBarTitleDisplayMode(.inline)
                }
            }
        }
        .task(id: ticket) { await load() }
        .onChange(of: inInspector ? terminal.workspaceBranch : nil) { previous, branch in
            // A checkout can change beneath the same terminal. Refresh the
            // file names while preserving the search text and editor drafts.
            if previous != nil && branch != nil { ticket = UUID() }
        }
        .onChange(of: available) { _, online in
            if online && draft == nil && (failure != nil || model == nil) { ticket = UUID() }
        }
        .onDisappear {
            action?.cancel()
            action = nil
            opening = nil
        }
    }

    private var picker: some View {
        VStack(spacing: 0) {
            if inInspector { inspectorHeading(model?.root ?? terminal.facts.folder) }
            if let model {
                field
                Group {
                    if inInspector {
                        InspectorFiles(
                            paths: model.paths, matches: results, filtering: !query.isEmpty,
                            open: { open($0, in: model) }
                        )
                        .disabled(opening != nil || searched != query)
                    } else {
                        resultsList(model)
                    }
                }
                .scrollDismissesKeyboard(.interactively)
                .task(id: SearchID(current: ticket, text: query, ready: index != nil)) {
                    await filter()
                }
            } else if let failure {
                if drafts.isEmpty {
                    RetryNotice(error: failure) { ticket = UUID() }
                } else {
                    List {
                        draftRows
                        Section {
                            Text(verbatim: failure).font(.subheadline).foregroundStyle(.secondary)
                            Button("Try again") { ticket = UUID() }
                        }
                    }
                }
            } else {
                ProgressView("Loading project files")
            }
        }
        .alert("Open file", isPresented: Binding(get: { notice != nil }, set: { if !$0 { notice = nil } })) {
            Button("OK") {}
        } message: {
            Text(verbatim: notice ?? "")
        }
    }

    // Nested pickers, such as Open file from Changes, stay in the
    // calling navigation stack. The workspace opens a persistent tab.
    private var fileBrowser: some View {
        picker.navigationDestination(
            isPresented: Binding(
                get: { draft != nil },
                set: { shown in
                    if !shown {
                        if let draft, !draft.inTab, !draft.retained {
                            terminal.projectDrafts.removeAll { $0 === draft }
                        }
                        draft = nil
                    }
                })
        ) {
            if let draft {
                ProjectEditor(terminal: terminal, host: host, draft: draft)
            }
        }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                if opening != nil {
                    ProgressView()
                } else {
                    Menu {
                        Button("Refresh", systemImage: "arrow.clockwise") { ticket = UUID() }
                        Button("Browse folders", systemImage: "folder") { fleet.panel = .files(host.id, terminal.id) }
                    } label: {
                        Label("File actions", systemImage: "ellipsis")
                    }
                    .accessibilityIdentifier("project-actions")
                }
            }
        }
    }

    private struct SearchID: Equatable {
        let current: UUID
        let text: String
        let ready: Bool
    }

    private func inspectorHeading(_ folder: String) -> some View {
        HStack(spacing: 0) {
            Text(verbatim: ReviewSource.visible((folder as NSString).lastPathComponent))
                .font(.subheadline.weight(.medium)).lineLimit(1).truncationMode(.middle)
                .padding(.leading, 12)
            Spacer(minLength: 0)
            if opening != nil {
                ProgressView().controlSize(.small).frame(width: 44, height: 44)
            } else {
                DeskButton(title: "Refresh", symbol: "arrow.clockwise", id: "inspector-refresh") { ticket = UUID() }
            }
            DeskButton(title: "Browse folders", symbol: "folder", id: "inspector-browse") {
                fleet.panel = .files(host.id, terminal.id)
            }
        }
    }

    private var field: some View {
        HStack(spacing: 9) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField("File name or path:line", text: $query).literalInput()
                .frame(minHeight: 44).contentShape(.rect)
                .onTapGesture { focused = true }
                .accessibilityIdentifier("project-search")
                .focused($focused).submitLabel(.go)
                .onSubmit {
                    if let model, searched == query, let i = results.first {
                        open(i, in: model)
                    }
                }
            if searched != query || index == nil {
                ProgressView().controlSize(.small)
            }
            if !query.isEmpty {
                Button("Clear search", systemImage: "xmark.circle.fill") {
                    query = ""
                    focused = true
                }
                .labelStyle(.iconOnly).foregroundStyle(.secondary).frame(minWidth: 44, minHeight: 44)
            }
        }
        .font(inInspector ? .subheadline : .body)
        .padding(.leading, inInspector ? 9 : 13).padding(.trailing, 5)
        .background(.quaternary.opacity(0.65), in: .rect(cornerRadius: inInspector ? 8 : 14))
        .padding(.horizontal, inInspector ? 8 : 16).padding(.vertical, inInspector ? 3 : 6)
        .onChange(of: focused) { _, active in
            if active && inInspector {
                terminal.endKeyPresses()
                terminal.keyboard = false
            }
        }
    }

    @ViewBuilder private var draftRows: some View {
        let items = drafts
        if !items.isEmpty {
            Section("On this device") {
                ForEach(items) { item in
                    Button {
                        present(item, line: nil)
                    } label: {
                        row(item.file.path, symbol: "square.and.pencil", accessory: String(localized: "Draft"))
                    }
                    .accessibilityIdentifier("project-draft")
                }
            }
        }
    }

    private func resultsList(_ model: ProjectFiles) -> some View {
        List {
            if query.isEmpty { draftRows }
            Section {
                if results.isEmpty && index != nil && searched == query {
                    if model.paths.isEmpty {
                        ContentUnavailableView(
                            "No project files", systemImage: "folder",
                            description: Text("Open another project, or browse folders in Files."))
                    } else {
                        ContentUnavailableView.search(text: query)
                    }
                } else {
                    ForEach(results.prefix(visible), id: \.self) { i in
                        let path = model.paths[i]
                        Button {
                            open(i, in: model)
                        } label: {
                            row(path, symbol: Self.symbol(path), accessory: nil, progress: opening == i)
                        }
                        .disabled(opening != nil || searched != query)
                        .accessibilityIdentifier("project-file-" + path)
                        .onAppear {
                            if visible < results.count && i == results[visible - 1] { visible += 80 }
                        }
                    }
                }
            } header: {
                HStack {
                    Label(
                        (model.root as NSString).lastPathComponent,
                        systemImage: model.git ? "arrow.triangle.branch" : "folder"
                    )
                    .lineLimit(1).truncationMode(.middle)
                    Spacer()
                    Text(results.count.formatted()).monospacedDigit()
                }.textCase(nil)
            } footer: {
                if !model.git {
                    Text("Outside Git, search covers visible files in this folder.")
                }
            }
        }
        .listStyle(.insetGrouped)
        .contentMargins(.top, 5, for: .scrollContent)
        .scrollContentBackground(.hidden)
        .refreshable { ticket = UUID() }
    }

    fileprivate static func symbol(_ path: String) -> String {
        switch (path as NSString).pathExtension.lowercased() {
        case "md", "txt", "rst": "doc.text"
        case "json", "yml", "yaml", "toml", "plist": "slider.horizontal.3"
        case "swift": "swift"
        case "jpg", "jpeg", "png", "svg", "gif", "webp": "photo"
        default: "chevron.left.forwardslash.chevron.right"
        }
    }

    private func row(_ path: String, symbol: String, accessory: String?, progress: Bool = false) -> some View {
        HStack(spacing: 12) {
            Image(systemName: symbol).font(.body.weight(.medium)).dynamicTypeSize(...DynamicTypeSize.xxLarge).frame(
                width: 27
            )
            .foregroundStyle(theme.interfaceTint)
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: (path as NSString).lastPathComponent)
                    .font(.body.weight(.medium)).lineLimit(2).truncationMode(.middle)
                if path.utf8.contains(47) {
                    Text(verbatim: (path as NSString).deletingLastPathComponent).font(.caption)
                        .lineLimit(1).truncationMode(.middle).foregroundStyle(.secondary)
                }
            }
            Spacer(minLength: 4)
            if let accessory {
                Text(verbatim: accessory).font(.caption.weight(.medium)).lineLimit(1).dynamicTypeSize(
                    ...DynamicTypeSize.xxLarge
                ).foregroundStyle(theme.interfaceTint)
            }
            if progress {
                ProgressView().controlSize(.small)
            } else {
                Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(.tertiary)
            }
        }
        .foregroundStyle(.primary).contentShape(.rect).frame(minHeight: 43).padding(.vertical, 1)
    }

    private func load() async {
        let token = ticket
        let folder = terminal.facts.folder
        action?.cancel()
        opening = nil
        failure = nil
        model = nil
        index = nil
        results = []
        do {
            if let initial, !folder.utf8.elementsEqual(initial.folder.utf8) { throw ProjectFileIssue.changed }
            guard available, let bridge = host.bridge else { throw ProjectFileIssue.offline }
            let files = try await bridge.projectFiles(terminal: terminal.id, in: folder)
            guard ticket == token, !Task.isCancelled else { return }
            try host.check(files, of: terminal)
            if let initial {
                guard files.root.utf8.elementsEqual(initial.root.utf8) else { throw ProjectFileIssue.changed }
                let value = try await host.read(initial.path, in: files, of: terminal)
                guard ticket == token, !Task.isCancelled else { return }
                present(value, line: initial.line)
            } else {
                model = files
                results = Array(files.paths.indices)
                searched = ""
                if !inInspector && query.isEmpty && drafts.isEmpty && !files.paths.isEmpty { focused = true }
                let recent = terminal.recentFiles.paths(in: files.key)
                let search = try await ProjectSearch.build(files.paths, recent: recent)
                guard ticket == token, !Task.isCancelled else { return }
                index = search
            }
        } catch {
            if ticket == token && !Task.isCancelled { failure = ProjectCopy.message(error) }
        }
    }

    private func filter() async {
        guard let index else { return }
        let value = query
        let token = ticket
        do {
            let matches = try await index.matches(ProjectQuery(value))
            guard !Task.isCancelled, query == value, ticket == token else { return }
            visible = 80
            searched = value
            results = matches
        } catch {}
    }

    private func present(_ value: ProjectDraft, line: Int?) {
        if inInspector && (fleet.panel != nil || fleet.currentTerminal !== terminal) { return }
        if standalone {
            guard case .project(host.id, terminal.id) = fleet.panel, fleet.currentTerminal === terminal else { return }
        }
        focused = false
        terminal.keep(value)
        if let line { value.go(to: line) }
        if inInspector || standalone {
            if standalone { fleet.panel = nil }
            host.showDocument(value, in: terminal)
        } else {
            draft = value
        }
    }

    private func open(_ i: Int, in files: ProjectFiles) {
        guard opening == nil, files.paths.indices.contains(i), searched == query else { return }
        let line = ProjectQuery(query).line
        let token = ticket
        opening = i
        action = Task {
            defer { if token == ticket { opening = nil } }
            do {
                let value = try await host.read(files.paths[i], in: files, of: terminal)
                guard !Task.isCancelled, ticket == token else { return }
                present(value, line: line)
            } catch {
                if token == ticket && !Task.isCancelled { notice = ProjectCopy.message(error) }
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
        try check(files, of: terminal)
        if let item = terminal.projectDrafts.first(where: {
            $0.file.key == files.key && $0.file.path.utf8.elementsEqual(path.utf8)
                && $0.matches(self, terminal) && ($0.retained || $0.inTab)
        }) {
            return item
        }
        guard let bridge else { throw ProjectFileIssue.offline }
        let branch = terminal.workspaceBranch
        let file = try await bridge.openFile(path, in: files)
        try Task.checkCancellation()
        try check(files, of: terminal)
        guard branch == terminal.workspaceBranch else { throw ProjectFileIssue.changed }
        let opened = ProjectDraft(file, root: files.root)
        opened.branch = branch
        return opened
    }
}

extension Terminal {
    /// Keeps a file that was opened before the others.
    func keep(_ file: ProjectDraft) {
        if !file.inTab {
            projectDrafts.removeAll { (!$0.inTab && !$0.retained) || $0 === file }
            projectDrafts.insert(file, at: 0)
        }
        recentFiles.remember(file.file.path, in: file.file.key)
    }
}

/// Show the visible part of the outline only. Search uses exactly the same
/// paths, ranking and line-number handling as Open file.
private struct InspectorFiles: View {
    let paths: [String]
    let matches: [Int]
    let filtering: Bool
    let open: (Int) -> Void

    private struct Entry: Identifiable, Sendable {
        let path: String
        let depth: Int
        let file: Int?
        var id: Data { Data(path.utf8) }
    }
    @State private var expanded = Set<Data>()
    @State private var rows = [Entry]()

    var body: some View {
        List {
            if paths.isEmpty || (filtering && matches.isEmpty) {
                Text(paths.isEmpty ? "No project files" : "No matching files")
                    .foregroundStyle(.secondary).font(.subheadline)
            } else if filtering {
                ForEach(matches, id: \.self) { i in
                    entry(Entry(path: paths[i], depth: 0, file: i))
                }
            } else {
                ForEach(rows) { row in entry(row) }
            }
        }
        .listStyle(.plain).scrollContentBackground(.hidden)
        .environment(\.defaultMinListRowHeight, 40)
        .task(id: expanded) {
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
                Image(systemName: folder ? "folder" : ProjectPicker.symbol(row.path))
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
