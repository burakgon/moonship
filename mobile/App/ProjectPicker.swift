import MoonshipBridge
import SwiftUI

/// The host returns only names. Search on-device, then request exactly the
/// file the user opened. Keep the older Files browser for arbitrary transfers.
struct ProjectPicker: View {
    let host: Computer
    let terminal: Terminal
    var standalone = false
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

    private var available: Bool {
        host.canInteract && host.terminals[terminal.id] === terminal
    }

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
                if standalone {
                    picker.sheetTitle("Open file")
                } else {
                    picker.navigationTitle("Open file").navigationBarTitleDisplayMode(.inline)
                }
            }
        }
        .task(id: ticket) { await load() }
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
            if let model {
                field
                resultsList(model)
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
        .navigationDestination(
            isPresented: Binding(
                get: { draft != nil },
                set: { shown in
                    if !shown {
                        if let draft, !draft.retained { terminal.projectDrafts.removeAll { $0 === draft } }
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
        .alert("Open file", isPresented: Binding(get: { notice != nil }, set: { if !$0 { notice = nil } })) {
            Button("OK") {}
        } message: {
            Text(verbatim: notice ?? "")
        }
    }

    private struct SearchID: Equatable {
        let current: UUID
        let text: String
        let ready: Bool
    }

    private var field: some View {
        HStack(spacing: 9) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField("File name or path:line", text: $query).literalInput()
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
                .labelStyle(.iconOnly).foregroundStyle(.secondary).frame(minWidth: 36, minHeight: 44)
            }
        }
        .padding(.leading, 13).padding(.trailing, 5).frame(minHeight: 46)
        .background(.quaternary.opacity(0.65), in: .rect(cornerRadius: 14))
        .padding(.horizontal, 16).padding(.vertical, 6)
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

    private static func symbol(_ path: String) -> String {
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
            try validate(files)
            if let initial {
                guard files.root.utf8.elementsEqual(initial.root.utf8) else { throw ProjectFileIssue.changed }
                let value = try await read(initial.path, in: files)
                guard ticket == token, !Task.isCancelled else { return }
                present(value, line: initial.line)
            } else {
                model = files
                results = Array(files.paths.indices)
                searched = ""
                if query.isEmpty && drafts.isEmpty && !files.paths.isEmpty { focused = true }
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

    private func validate(_ files: ProjectFiles) throws {
        guard available else { throw ProjectFileIssue.offline }
        guard files.matches(host.bridge?.greeting, terminal: terminal.id, folder: terminal.facts.folder) else {
            throw ProjectFileIssue.changed
        }
    }

    private func read(_ path: String, in files: ProjectFiles) async throws -> ProjectDraft {
        try validate(files)
        if let item = terminal.projectDrafts.first(where: {
            $0.file.key == files.key && $0.file.path.utf8.elementsEqual(path.utf8)
                && $0.matches(host, terminal) && $0.retained
        }) {
            return item
        }
        guard let bridge = host.bridge else { throw ProjectFileIssue.offline }
        let file = try await bridge.openFile(path, in: files)
        try Task.checkCancellation()
        try validate(files)
        return ProjectDraft(file, root: files.root)
    }

    private func present(_ value: ProjectDraft, line: Int?) {
        focused = false
        terminal.projectDrafts.removeAll { !$0.retained || $0 === value }
        terminal.projectDrafts.insert(value, at: 0)
        terminal.recentFiles.remember(value.file.path, in: value.file.key)
        if let line {
            value.selection = NSRange(location: SourceSelection.offset(line, in: value.text), length: 0)
        }
        draft = value
    }

    private func open(_ i: Int, in files: ProjectFiles) {
        guard opening == nil, files.paths.indices.contains(i), searched == query else { return }
        let line = ProjectQuery(query).line
        let token = ticket
        opening = i
        action = Task {
            defer { if token == ticket { opening = nil } }
            do {
                let value = try await read(files.paths[i], in: files)
                guard !Task.isCancelled, ticket == token else { return }
                present(value, line: line)
            } catch {
                if token == ticket && !Task.isCancelled { notice = ProjectCopy.message(error) }
            }
        }
    }
}
