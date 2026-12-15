import MoonshipBridge
import SwiftUI

private typealias Checkout = MoonshipBridge.Workspace

/// Routes carry immutable IDs, never positions in a possibly changing list.
private enum WorkspaceRoute: Hashable {
    case create
    case files
    case sessions(Data)
    case folders
}

struct WorkspacesView: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var path = [WorkspaceRoute]()
    @State private var project: WorkspaceProject?
    @State private var issue: String?
    @State private var noRepo = false
    @State private var query = ""
    @State private var folder = ""
    @State private var ticket = UUID()
    @State private var owner = UUID()
    @State private var notice: String?
    @State private var mustRefresh = false
    @State private var title = ""
    @State private var selected: Data?
    @State private var program: AgentSetup.Program?

    private var available: Bool {
        host.canInteract && host.terminals[terminal.id] === terminal && host.workspaceOpening == nil
    }

    var body: some View {
        NavigationStack(path: $path) {
            Group {
                if let project {
                    WorkspaceList(
                        host: host, terminal: terminal, project: project, query: $query,
                        create: {
                            path.append(.create)
                        }, details: { path.append(.sessions($0.id)) }, choose: select,
                        start: { start($0, in: project, agent: nil) }
                    )
                    .refreshable { await reload() }
                } else if noRepo {
                    ContentUnavailableView {
                        Label("Choose a project", systemImage: "folder")
                    } description: {
                        Text("Open a Git folder to switch branches or start a separate task.")
                    } actions: {
                        Button("Choose folder", systemImage: "folder.badge.plus") { path.append(.folders) }
                            .prominentAction().accessibilityIdentifier("workspace-choose-folder")
                    }
                } else if let issue {
                    RetryNotice(error: issue) { ticket = UUID() }
                } else {
                    ProgressView("Loading workspaces")
                }
            }
            .sheetTitle("Workspaces")
            .toolbar {
                if !noRepo {
                    ToolbarItem(placement: .primaryAction) {
                        Button("Open file", systemImage: "doc.text.magnifyingglass") { path.append(.files) }
                            .accessibilityIdentifier("workspace-open-file")
                    }
                    ToolbarItem(placement: .primaryAction) {
                        Button("Open folder", systemImage: "folder") { path.append(.folders) }
                            .accessibilityIdentifier("workspace-folders")
                    }
                }
            }
            .navigationDestination(for: WorkspaceRoute.self) { route in
                switch route {
                case .files:
                    ProjectPicker(host: host, terminal: terminal)
                case .create:
                    if let project {
                        WorkspaceForm(
                            project: project, host: host.profile.name, title: $title, baseID: $selected, agent: $program
                        ) { base in
                            let name = title
                            let selected = program
                            submit { bridge in
                                try await bridge.newWorkspace(name, in: project, from: base, agent: selected)
                            }
                        }
                    }
                case .sessions(let id):
                    if let project, let workspace = project.workspaces.first(where: { $0.id == id }) {
                        WorkspaceSessions(host: host, project: project, workspace: workspace, choose: select) { agent in
                            start(workspace, in: project, agent: agent)
                        }
                    }
                case .folders:
                    ProjectFolders(host: host, terminal: terminal, folder: folder) { rows in
                        submit { bridge in try await bridge.openFolder(rows) }
                    }
                }
            }
        }
        .disabled(host.workspaceOpening != nil)
        .overlay {
            if host.workspaceOpening != nil {
                VStack(spacing: 12) {
                    ProgressView("Opening workspace")
                    Button("Continue in background") { fleet.panel = nil }
                        .buttonStyle(.bordered)
                }
                .padding(22).background(.regularMaterial, in: .rect(cornerRadius: 24)).shadow(radius: 16)
            }
        }
        .alert("Workspaces", isPresented: Binding(get: { notice != nil }, set: { if !$0 { notice = nil } })) {
            Button("OK") {
                if mustRefresh {
                    path = []
                    ticket = UUID()
                }
            }
        } message: {
            if let notice { Text(verbatim: notice) }
        }
        .task(id: ticket) { await reload() }
        .onChange(of: host.workspaceOpening) { _, opening in
            // A new sheet may have opened during a background launch.
            if opening == nil && project == nil && issue == nil && !noRepo {
                ticket = UUID()
            }
        }
        .onChange(of: host.online) { _, online in
            if online && host.workspaceOpening == nil {
                path = []
                ticket = UUID()
            }
        }
        .onDisappear { owner = UUID() }
    }

    private func reload() async {
        guard host.workspaceOpening == nil else { return }
        let token = ticket
        folder = terminal.facts.folder
        let opening = folder
        issue = nil
        noRepo = false
        do {
            guard available, let bridge = host.bridge else { throw WorkspaceIssue.offline }
            let value = try await bridge.workspaces(terminal: terminal.id, in: opening)
            guard !Task.isCancelled, token == ticket, host.bridge === bridge else { return }
            guard opening.utf8.elementsEqual(terminal.facts.folder.utf8) else { throw WorkspaceIssue.changed }
            if !value.bases.contains(where: { $0.id == selected }) { selected = nil }
            if let program, !value.agents.contains(program) { self.program = nil }
            project = value
        } catch {
            guard !Task.isCancelled, token == ticket else { return }
            project = nil
            noRepo = (error as? WorkspaceIssue) == .notRepo
            issue = error.localizedDescription
        }
    }

    private func select(_ id: TerminalID) {
        guard available, host.terminals[id] != nil else {
            notice = WorkspaceIssue.changed.localizedDescription
            return
        }
        fleet.panel = nil
        fleet.select(host, id)
    }
    private func start(_ workspace: Checkout, in project: WorkspaceProject, agent: AgentSetup.Program?) {
        submit { bridge in try await bridge.openWorkspace(workspace, in: project, agent: agent) }
    }
    private func submit(_ open: @MainActor @escaping (Bridge) async throws -> WorkspaceResult) {
        guard available, let bridge = host.bridge else {
            notice = WorkspaceIssue.offline.localizedDescription
            return
        }
        guard terminal.facts.folder.utf8.elementsEqual(folder.utf8) else {
            mustRefresh = true
            notice = WorkspaceIssue.changed.localizedDescription
            return
        }
        let token = UUID()
        let visible = owner
        host.workspaceOpening = token
        mustRefresh = false
        Task {
            defer { if host.workspaceOpening == token { host.workspaceOpening = nil } }
            do {
                let result = try await open(bridge)
                guard host.workspaceOpening == token else { return }
                guard case .opened(let id) = result else { throw WorkspaceIssue.launch }
                guard owner == visible, host.bridge === bridge, fleet.current === host, host.selected == terminal.id,
                    case .workspaces(host.id, terminal.id) = fleet.panel
                else { return }
                fleet.panel = nil
                host.selectOpened(id)
            } catch {
                guard host.workspaceOpening == token else { return }
                if owner == visible, case .workspaces(host.id, terminal.id) = fleet.panel {
                    mustRefresh = ![WorkspaceIssue.invalid, .conflict, .busy].contains(
                        error as? WorkspaceIssue ?? .check)
                    notice = error.localizedDescription
                } else if host.bridge === bridge {
                    host.notice = error.localizedDescription
                }
            }
        }
    }
}

private struct WorkspaceList: View {
    let host: Computer
    let terminal: Terminal
    let project: WorkspaceProject
    @Binding var query: String
    let create: () -> Void
    let details: (Checkout) -> Void
    let choose: (TerminalID) -> Void
    let start: (Checkout) -> Void
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.theme) private var theme

    var body: some View {
        let grouped = WorkspaceSessions.grouped(host: host, project: project)
        let rows = project.workspaces.filter { item in
            if query.isEmpty { return true }
            let titles = grouped[item.id, default: []].map(\.displayName)
            return ([item.branch, item.path, item.head] + titles).contains { $0.localizedStandardContains(query) }
        }
        List {
            Section {
                HStack(spacing: 13) {
                    Image(systemName: "square.stack.3d.up.fill").font(.title3)
                        .frame(width: 42, height: 42).foregroundStyle(theme.interfaceTint)
                        .background(theme.tint.opacity(0.12), in: .rect(cornerRadius: 13))
                        .accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(verbatim: ReviewSource.visible(project.name)).font(.headline).lineLimit(2)
                        Text(verbatim: host.profile.name).font(.subheadline).foregroundStyle(.secondary)
                    }
                }.padding(.vertical, 3)
                if project.bases.isEmpty {
                    Text("Make the first commit to create a workspace.").font(.subheadline).foregroundStyle(.secondary)
                } else {
                    Button(action: create) {
                        Label("New workspace", systemImage: "plus").font(.body.weight(.semibold)).frame(minHeight: 44)
                    }.accessibilityIdentifier("workspace-new")
                }
            } footer: {
                if project.workspaces.count == 1 && !project.bases.isEmpty {
                    Text("Work on a separate branch in its own folder. Your local edits stay here.")
                }
            }
            if rows.isEmpty {
                EmptySearch("No matching workspaces", text: $query, id: "workspace")
            } else {
                Section("Branches and folders") {
                    ForEach(rows) { item in
                        let live = grouped[item.id, default: []]
                        row(item, live)
                    }
                }
            }
        }
        .scrollDismissesKeyboard(.immediately)
        .listFilter("Find a branch, folder or terminal", text: $query, id: "workspace")
    }

    private func row(_ item: Checkout, _ sessions: [Facts]) -> some View {
        let waiting = sessions.first { $0.attentionStatus == "blocked" }
        let target = waiting ?? sessions.first { $0.id == terminal.id } ?? sessions.first
        let color: Color =
            item.missing
            ? StatusInk.error.color
            : waiting != nil ? StatusInk.waiting.color : item.current ? StatusInk.finished.color : theme.interfaceTint
        let name = ReviewSource.visible(item.title)
        return HStack(spacing: 0) {
            Button {
                if let target { choose(target.id) } else { start(item) }
            } label: {
                VStack(alignment: .leading, spacing: 6) {
                    Label {
                        Text(verbatim: name).font(.headline).foregroundStyle(.primary)
                            .lineLimit(type.isAccessibilitySize ? nil : 2).truncationMode(.middle)
                    } icon: {
                        Image(systemName: "arrow.triangle.branch").foregroundStyle(color)
                    }
                    Text(verbatim: ReviewSource.visible(project.shortPath(item.path)))
                        .font(.caption.monospaced()).lineLimit(type.isAccessibilitySize ? nil : 2)
                        .truncationMode(.head).foregroundStyle(.secondary)
                    if item.missing {
                        Text("Folder unavailable").font(.caption).foregroundStyle(color)
                    } else if let waiting {
                        Label(
                            waiting.displayName + " · " + waiting.statusLine(includeApp: false),
                            systemImage: waiting.glyph
                        )
                        .font(.caption.weight(.semibold)).foregroundStyle(color)
                    } else if item.current {
                        Label("Current workspace", systemImage: "checkmark.circle.fill")
                            .font(.caption.weight(.semibold)).foregroundStyle(color)
                    } else if let target {
                        Label(target.displayName, systemImage: target.glyph).font(.caption.weight(.semibold))
                            .foregroundStyle(color)
                    } else {
                        Label("Open in terminal", systemImage: "terminal").font(.caption.weight(.semibold))
                            .foregroundStyle(color)
                    }
                    if item.locked { Label("Locked", systemImage: "lock").font(.caption).foregroundStyle(.secondary) }
                }.frame(maxWidth: .infinity, minHeight: 56, alignment: .leading).contentShape(.rect)
                    .multilineTextAlignment(.leading)
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("workspace-row-" + item.branch)
            .disabled(item.missing)
            Button {
                details(item)
            } label: {
                VStack(spacing: 4) {
                    Image(systemName: "ellipsis.circle").font(.title3)
                    if !sessions.isEmpty { Text(sessions.count, format: .number).font(.caption.monospacedDigit()) }
                }.frame(minWidth: 48, minHeight: 52).contentShape(.rect)
            }
            .buttonStyle(.borderless)
            .accessibilityLabel("Sessions and new terminal")
            .accessibilityValue(Text(verbatim: name))
            .accessibilityIdentifier("workspace-sessions-" + item.branch)
            .disabled(item.missing)
        }.padding(.vertical, 4)
    }
}

private struct WorkspaceSessions: View {
    let host: Computer
    let project: WorkspaceProject
    let workspace: Checkout
    let choose: (TerminalID) -> Void
    let start: (AgentSetup.Program?) -> Void

    static func grouped(host: Computer, project: WorkspaceProject) -> [Data: [Facts]] {
        var rows = [Data: [Facts]]()
        for id in host.layout.ordered {
            guard let item = host.terminals[id], !item.isClosing, item.facts.exitStatus == nil,
                let row = project.owner(of: item.workspaceFolder)
            else { continue }
            rows[row.id, default: []].append(item.facts)
        }
        return rows
    }

    var body: some View {
        let active = Self.grouped(host: host, project: project)[workspace.id, default: []]
        List {
            Section {
                Text(verbatim: ReviewSource.visible(project.shortPath(workspace.path)))
                    .font(.footnote.monospaced()).textSelection(.enabled)
            }
            if !active.isEmpty {
                Section("Open sessions") {
                    ForEach(active) { item in
                        Button {
                            choose(item.id)
                        } label: {
                            HStack {
                                Image(systemName: item.glyph).foregroundStyle(item.accent)
                                VStack(alignment: .leading, spacing: 4) {
                                    Text(verbatim: item.displayName).foregroundStyle(.primary)
                                    Text(verbatim: item.statusLine(includeApp: true)).font(.caption).foregroundStyle(
                                        .secondary)
                                }
                                Spacer()
                                if host.selected == item.id { Image(systemName: "checkmark") }
                            }.frame(minHeight: 44)
                        }.accessibilityIdentifier("workspace-switch-\(item.id)")
                    }
                }
            }
            Section("Start here") {
                Button("New terminal", systemImage: "terminal") { start(nil) }
                    .accessibilityIdentifier("workspace-terminal")
                ForEach(project.agents) { item in
                    Button(item.name, systemImage: "sparkles") { start(item) }
                }
            }
        }.navigationTitle(ReviewSource.visible(workspace.title)).navigationBarTitleDisplayMode(.inline)
    }
}

/// A saved folder can create a checkout even when its last terminal has
/// closed. Keep the selected base, folder and computer together until launch.
struct NewWorkspace: View {
    let host: Computer
    let workspace: ProjectWorkspace
    var task: (GitHubTask, ProjectTasks)?
    @Environment(Fleet.self) private var fleet
    @State private var project: WorkspaceProject?
    @State private var attempt = UUID()
    @State private var visible = false
    @State private var error: String?
    @State private var warning: String?
    @State private var title = ""
    @State private var base: Data?
    @State private var program: AgentSetup.Program?

    var body: some View {
        Group {
            if let error {
                RetryNotice(error: error) { attempt = UUID() }
            } else if let project {
                WorkspaceForm(
                    project: project, host: fleet.computerName(host),
                    reference: task.map { $0.1.reference($0.0) }, title: $title, baseID: $base, agent: $program
                ) { choice in
                    create(in: project, from: choice)
                }
                .disabled(host.workspaceOpening != nil || !host.canInteract)
                .overlay {
                    if host.workspaceOpening != nil {
                        ProgressView("Opening workspace").padding(20)
                            .background(.regularMaterial, in: .rect(cornerRadius: 18))
                    }
                }
            } else {
                ProgressView("Loading workspaces")
            }
        }
        .onAppear { visible = true }
        .onDisappear { visible = false }
        .task(id: attempt) {
            guard project == nil || error != nil else { return }
            if error == nil, let (item, _) = task {
                let prefix = item.kind == .issue ? "issue" : "pr"
                title = WorkspaceProject.slug("\(prefix)-\(item.number)-" + item.title)
            }
            project = nil
            error = nil
            do {
                guard host.canInteract, let bridge = host.bridge else { throw WorkspaceIssue.offline }
                let value = try await bridge.workspaces(in: workspace, linking: task)
                guard !Task.isCancelled else { return }
                guard host.bridge === bridge else { throw WorkspaceIssue.changed }
                if !value.bases.contains(where: { $0.id == base }) { base = nil }
                if let program, !value.agents.contains(program) { self.program = nil }
                project = value
            } catch {
                if !Task.isCancelled { self.error = error.localizedDescription }
            }
        }
        .alert("Workspaces", isPresented: Binding(get: { warning != nil }, set: { if !$0 { warning = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            if let warning { Text(verbatim: warning) }
        }
    }

    private func create(in project: WorkspaceProject, from choice: WorkspaceBase) {
        let name = title
        let agent = program
        fleet.openWorkspace(
            on: host, visible: { visible },
            failure: { problem in
                switch problem as? WorkspaceIssue {
                case .conflict, .busy, .invalid: warning = problem.localizedDescription
                default: error = problem.localizedDescription
                }
            }
        ) { bridge in
            let result = try await bridge.newWorkspace(name, in: project, from: choice, agent: agent)
            guard case .opened(let id) = result else { throw WorkspaceIssue.launch }
            return id
        }
    }
}

private struct WorkspaceForm: View {
    let project: WorkspaceProject
    let host: String
    var reference: String?
    @Binding var title: String
    @Binding var baseID: Data?
    @Binding var agent: AgentSetup.Program?
    let create: (WorkspaceBase) -> Void
    @FocusState private var focused: Bool
    @State private var opened = false
    @State private var choosingBase = false
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.theme) private var theme

    private var base: WorkspaceBase? { project.bases.first { $0.id == baseID } ?? project.bases.first }
    var body: some View {
        let name = WorkspaceProject.slug(title)
        let invalid = project.conflict(name) || name.isEmpty
        VStack(spacing: 0) {
            fields(name, invalid: invalid)
            submit(name, invalid: invalid)
        }
        .navigationTitle("New workspace").navigationBarTitleDisplayMode(.inline)
        .navigationDestination(isPresented: $choosingBase) {
            WorkspaceBases(items: project.bases, selection: base?.id) { baseID = $0.id }
        }
        .onAppear {
            // Restoring focus during the pop from the branch picker can
            // cover Create with the keyboard until the next dismissal.
            guard !opened else { return }
            opened = true
            focused = title.isEmpty && !type.isAccessibilitySize
        }
    }

    private func fields(_ name: String, invalid: Bool) -> some View {
        Form {
            Section {
                if let reference {
                    Label(reference, systemImage: "link").font(.subheadline.weight(.medium))
                        .accessibilityIdentifier("workspace-link")
                }
                TextField("Workspace name", text: $title).literalInput()
                    .accessibilityIdentifier("workspace-name").focused($focused)
                    .onChange(of: title) { _, value in
                        if value.count > 256 { title = String(value.prefix(256)) }
                    }
                    .frame(minHeight: 34).submitLabel(.done).onSubmit { focused = false }
                Button {
                    // Resign the field before pushing. Restoring the keyboard on
                    // pop can leave Create and open behind it on small phones.
                    focused = false
                    choosingBase = true
                } label: {
                    LabeledContent("Start from") {
                        HStack {
                            Text(verbatim: ReviewSource.visible(base?.name ?? "HEAD")).lineLimit(2).truncationMode(.middle)
                            Image(systemName: "chevron.right").font(.caption.weight(.semibold)).accessibilityHidden(true)
                        }
                    }.foregroundStyle(.primary, .secondary).frame(minHeight: 32)
                }
                .accessibilityIdentifier("workspace-base")
                if !name.isEmpty && !focused {
                    Label {
                        Text(verbatim: "ms/" + name).font(.subheadline.monospaced()).textSelection(.enabled)
                    } icon: {
                        Image(systemName: "arrow.triangle.branch").foregroundStyle(theme.interfaceTint)
                    }
                }
            } header: {
                Text(verbatim: ReviewSource.visible(project.name) + " · " + host)
            } footer: {
                if title.isEmpty {
                    Text("Give this task a short name. Moonship creates a branch for it.")
                } else if invalid {
                    Text(
                        verbatim: (name.isEmpty ? WorkspaceIssue.invalid : WorkspaceIssue.conflict).localizedDescription
                    )
                    .foregroundStyle(StatusInk.error.color)
                } else if reference != nil {
                    Text("The link is saved on this computer. The task on GitHub stays unchanged.")
                }
            }
            Section {
                if project.agents.isEmpty {
                    LabeledContent("Open with", value: String(localized: "Terminal"))
                } else {
                    Picker("Open with", selection: $agent) {
                        Label("Terminal", systemImage: "terminal").tag(AgentSetup.Program?.none)
                        ForEach(project.agents) { a in Label(a.name, systemImage: "sparkles").tag(Optional(a)) }
                    }
                    .accessibilityIdentifier("workspace-program")
                    .pickerStyle(.navigationLink)
                    .frame(minHeight: 40)
                }
            } footer: {
                Text("Starts from committed files. Your local edits stay here.")
            }
            if !name.isEmpty {
                Section("New folder") {
                    Text(verbatim: ReviewSource.visible(project.shortPath(project.destination + "/" + name)))
                        .font(.footnote.monospaced()).textSelection(.enabled)
                }
            }
        }
        .scrollDismissesKeyboard(.immediately)
    }

    private func submit(_ name: String, invalid: Bool) -> some View {
        Button {
            if let base, !invalid {
                focused = false
                create(base)
            }
        } label: {
            VStack(spacing: 2) {
                Label("Create and open", systemImage: "plus").font(.body.weight(.semibold))
                if focused && !invalid && !type.isAccessibilitySize {
                    Text(verbatim: "ms/" + name).font(.caption.monospaced()).lineLimit(1).truncationMode(.middle)
                }
            }.frame(maxWidth: .infinity, minHeight: 38)
        }.prominentAction().buttonBorderShape(.capsule)
            .disabled(invalid || base == nil)
            .accessibilityIdentifier("workspace-create")
            .padding(.horizontal).padding(.vertical, 8)
            .background(.bar)
    }
}

private struct WorkspaceBases: View {
    let items: [WorkspaceBase]
    let selection: Data?
    let choose: (WorkspaceBase) -> Void
    @State private var query = ""
    @Environment(\.dismiss) private var dismiss
    private var filtered: [WorkspaceBase] {
        items.filter {
            query.isEmpty || $0.name.localizedStandardContains(query) || $0.short.localizedStandardContains(query)
        }
    }
    var body: some View {
        List {
            if filtered.isEmpty { EmptySearch("No matching branches", text: $query, id: "workspace-base") }
            ForEach(filtered) { item in
                Button {
                    choose(item)
                    dismiss()
                } label: {
                    HStack {
                        VStack(alignment: .leading, spacing: 5) {
                            Text(verbatim: ReviewSource.visible(item.name)).font(.headline)
                                .foregroundStyle(.primary).lineLimit(2).truncationMode(.middle)
                            HStack {
                                if item.current {
                                    Text("Current branch")
                                } else if item.remote {
                                    Text("Remote branch")
                                } else {
                                    Text("Local branch")
                                }
                                Text(verbatim: item.short).monospaced()
                            }.font(.caption).foregroundStyle(.secondary)
                        }
                        Spacer()
                        if item.id == selection { Image(systemName: "checkmark") }
                    }.frame(minHeight: 44)
                }.accessibilityIdentifier("workspace-base-" + item.name)
            }
        }
        .listFilter("Find a branch", text: $query, id: "workspace-base")
        .scrollDismissesKeyboard(.immediately)
        .navigationTitle("Start from").navigationBarTitleDisplayMode(.inline)
    }
}

struct ProjectFolders: View {
    let host: Computer
    let terminal: Terminal
    let folder: String
    var choosing = false
    let open: (WorkspaceFolders) -> Void
    @State private var rows: WorkspaceFolders?
    @State private var location = WorkspaceLocation()
    @State private var query = ""
    @State private var loading = false
    @State private var failure: String?
    @State private var token = UUID()
    @Environment(\.theme) private var theme

    private func go(_ location: WorkspaceLocation) {
        self.location = location
        token = UUID()
        query = ""
        loading = true
    }

    var body: some View {
        List {
            Section {
                HStack {
                    Button("Home", systemImage: "house") { go(.init()) }
                        .accessibilityIdentifier("project-home")
                    Spacer()
                    Button("This terminal", systemImage: "terminal") { go(.init(here: true)) }
                        .accessibilityIdentifier("project-here")
                }.buttonStyle(.borderless).frame(minHeight: 38)
                if let parent = location.parent {
                    Button("Up one level", systemImage: "arrow.up") { go(parent) }
                        .accessibilityIdentifier("project-up")
                }
            } header: {
                Text(verbatim: host.profile.name)
            }
            if loading {
                ProgressView().frame(maxWidth: .infinity)
            } else if let failure {
                RetryNotice(error: failure) { go(location) }
            } else if let rows {
                let visible = rows.rows.filter { query.isEmpty || $0.name.localizedStandardContains(query) }
                Section {
                    Text(verbatim: ReviewSource.visible(rows.path)).font(.footnote.monospaced()).textSelection(.enabled)
                } header: {
                    if rows.project { Label("Git project", systemImage: "arrow.triangle.branch") }
                }
                Section {
                    ForEach(visible) { item in
                        Button {
                            go(location.inside(item.name))
                        } label: {
                            HStack {
                                Image(systemName: item.project ? "arrow.triangle.branch" : "folder")
                                    .foregroundStyle(item.project ? StatusInk.finished.color : theme.interfaceTint)
                                    .frame(width: 28)
                                Text(verbatim: ReviewSource.visible(item.name)).lineLimit(2).foregroundStyle(.primary)
                                Spacer()
                                Image(systemName: "chevron.right").foregroundStyle(.secondary).font(.caption)
                            }.frame(minHeight: 39)
                        }.accessibilityIdentifier("project-folder-" + item.name)
                    }
                    if visible.isEmpty {
                        if query.isEmpty {
                            Text("No subfolders").foregroundStyle(.secondary)
                        } else {
                            EmptySearch("No matching folders", text: $query, id: "project")
                        }
                    }
                } footer: {
                    if rows.limited { Text("Only the first folders are shown.") }
                }
            }
        }
        .navigationTitle("Open folder").navigationBarTitleDisplayMode(.inline)
        .scrollDismissesKeyboard(.immediately)
        .listFilter("Filter folders", text: $query, id: "project")
        .safeAreaInset(edge: .bottom) {
            if let rows, !loading, failure == nil {
                Button {
                    open(rows)
                } label: {
                    Label(
                        choosing ? "Choose folder" : "Open in terminal",
                        systemImage: choosing ? "checkmark" : "terminal"
                    )
                    .font(.body.weight(.semibold))
                    .frame(maxWidth: .infinity, minHeight: 38)
                }
                .accessibilityIdentifier(choosing ? "project-choose" : "project-open")
                .prominentAction().buttonBorderShape(.capsule)
                .padding(.horizontal).padding(.vertical, 8).background(.bar)
            }
        }
        .task(id: token) {
            let current = token
            loading = true
            failure = nil
            do {
                guard let bridge = host.bridge, host.canInteract else { throw WorkspaceIssue.offline }
                let result = try await bridge.workspaceFolders(terminal: terminal.id, in: folder, at: location)
                guard current == token, !Task.isCancelled, host.bridge === bridge else { return }
                rows = result
            } catch {
                guard current == token, !Task.isCancelled else { return }
                failure = error.localizedDescription
            }
            loading = false
        }
    }
}
