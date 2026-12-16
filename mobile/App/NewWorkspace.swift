import MoonshipBridge
import SwiftUI

/// The workspace is there, only its terminal is not.
private struct WorkspaceWithoutTerminal: LocalizedError {
    var errorDescription: String? {
        String(localized: "The workspace is saved, but its terminal didn’t start. Open it from Projects.")
    }
}

/// The first project has to come first. Its folder is asked for under its own
/// name, and the form follows in the same sheet.
struct NewWorkspaceSheet: View {
    let host: Computer
    let workspace: ProjectWorkspace?
    @State private var waiting = false

    var body: some View {
        NewWorkspace(host: host, workspace: workspace) { waiting = $0 }
            .sheetTitle(waiting ? "Add project" : "New workspace")
    }
}

/// One form, wherever a new workspace is asked for. It opens with a project
/// and a free name already in place, so one tap is enough to start.
struct NewWorkspace: View {
    private enum Start: Hashable {
        /// Where the project itself goes on.
        case usual
        case branch(String)
        /// The same files as the project, with terminals of its own.
        case folder
    }

    private enum Page: Hashable { case project, start }

    private struct Read: Hashable {
        let host: UUID
        let item: ProjectID?
        let attempt: Int
    }

    private let task: (GitHubTask, ProjectTasks)?
    /// A Git folder that Projects does not have. Only its branches are known.
    private let folder: WorkspaceProject?
    private let reload: () -> Void
    private let needsProject: (Bool) -> Void

    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var host: Computer
    @State private var chosen: ProjectWorkspace?
    @State private var listing: WorkspaceProject?
    @State private var problem: WorkspaceIssue?
    @State private var attempt = 0
    @State private var title = ""
    @State private var start = Start.usual
    @State private var program: AgentSetup.Program?
    @State private var refused = Set<String>()
    /// Create was pressed before the branches were read.
    @State private var eager = false
    /// What went wrong, where only a fresh look at the project helps.
    @State private var stuck: String?
    @State private var warning: String?
    @State private var saved = false
    @State private var visible = false
    @State private var page: Page?
    @FocusState private var focused: Bool

    init(
        host: Computer, workspace: ProjectWorkspace?, task: (GitHubTask, ProjectTasks)? = nil,
        needsProject: @escaping (Bool) -> Void = { _ in }
    ) {
        self.task = task
        self.needsProject = needsProject
        folder = nil
        reload = {}
        _host = State(initialValue: host)
        _chosen = State(initialValue: workspace)
    }

    init(host: Computer, folder: WorkspaceProject, reload: @escaping () -> Void) {
        task = nil
        needsProject = { _ in }
        self.folder = folder
        self.reload = reload
        _host = State(initialValue: host)
        _chosen = State(initialValue: nil)
        _listing = State(initialValue: folder)
    }

    /// The same workspace on the present connection. After a reconnection
    /// its earlier identity opens nothing.
    private var item: ProjectWorkspace? {
        guard let chosen else { return nil }
        return host.projects.catalog?.workspaces.first { $0.id.key == chosen.id.key } ?? chosen
    }

    private var named: Bool { host.projects.catalog?.named == true }
    private var unborn: Bool { problem == .noHistory || listing?.bases.isEmpty == true }
    private var separate: Bool { folder != nil || item?.isGit == true && !unborn && problem != .notRepo }
    private var canShare: Bool { item != nil && named && task == nil }
    private var sharing: Bool { canShare && (start == .folder || !separate) }
    private var reading: Bool { listing == nil && problem == nil && separate }

    private var base: WorkspaceBase? {
        guard let bases = listing?.bases else { return nil }
        if case .branch(let name) = start { return bases.first { $0.name == name } }
        return bases.first(where: \.main) ?? bases.first
    }

    private var names: WorkspaceNames {
        WorkspaceNames(
            host.projects.catalog?.workspaces ?? [],
            root: item?.root ?? folder?.workspaces.first(where: \.main)?.path ?? "", project: listing, refused: refused)
    }

    private var agents: [AgentSetup.Program] {
        listing?.agents ?? (host.projects.catalog?.agents ?? []).compactMap(AgentSetup.Program.init(rawValue:))
    }

    var body: some View {
        Group {
            if item == nil && folder == nil {
                ProjectFolderForm(host: host) { if let item = $0 { use(item, on: host) } }
            } else {
                form
            }
        }
        .onAppear {
            visible = true
            needsProject(item == nil && folder == nil)
            if title.isEmpty, let (item, _) = task { title = names.suggestion(WorkspaceNames.title(for: item)) }
            if program == nil { program = fleet.workspaceProgram(on: host) }
        }
        .onDisappear { visible = false }
        .task(id: Read(host: host.id, item: item?.id, attempt: attempt)) { await read() }
        .navigationDestination(item: $page) { page in
            switch page {
            case .project:
                WorkspaceProjects(host: host, root: item?.root ?? "") { host, item in
                    use(item, on: host)
                    self.page = nil
                }
            case .start:
                WorkspaceStarts(
                    items: listing?.bases ?? [], selection: sharing ? nil : base?.id,
                    folder: canShare ? item?.folder : nil, sharing: sharing
                ) { base in
                    start = base.map { .branch($0.name) } ?? .folder
                }
            }
        }
        .alert("New workspace", isPresented: Binding(get: { warning != nil }, set: { if !$0 { warning = nil } })) {
            Button("OK", role: .cancel) { if saved { fleet.panel = nil } }
        } message: {
            if let warning { Text(verbatim: warning) }
        }
    }

    private var form: some View {
        let names = names
        let suggestion = names.suggestion()
        let empty = title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let name = empty ? suggestion : title
        let wrong = names.problem(name, sharing: sharing)
        let opening = host.workspaceOpening != nil
        return VStack(spacing: 0) {
            Form {
                Section {
                    if let (item, tasks) = task {
                        Label(tasks.reference(item), systemImage: "link").font(.subheadline.weight(.medium))
                            .accessibilityIdentifier("workspace-link")
                    }
                    // A free name stands in for an empty field. It shows that
                    // nothing has to be typed.
                    TextField(suggestion, text: $title).autocorrectionDisabled()
                        .textInputAutocapitalization(.sentences)
                        .accessibilityLabel("Workspace name")
                        .accessibilityIdentifier("workspace-name").focused($focused)
                        .frame(minHeight: 34).submitLabel(.done).onSubmit { focused = false }
                } header: {
                    Text("Workspace name")
                } footer: {
                    Group {
                        if let wrong {
                            Text(
                                wrong == .conflict
                                    ? "This name is already in use here." : "Use a short name with letters or numbers."
                            ).foregroundStyle(StatusInk.error.color)
                        } else if sharing {
                            Text("Separate terminals, shared files.")
                        } else {
                            let branch = "ms/" + WorkspaceProject.slug(name)
                            Text("New branch · \(Text(verbatim: branch).monospaced())")
                        }
                    }.accessibilityIdentifier("workspace-name-note")
                }
                Section {
                    projectRow
                    startRow
                    programRow
                } footer: {
                    note
                }
            }
            .scrollDismissesKeyboard(.immediately)
            .disabled(opening || !host.canInteract)
            action(wrong == nil, opening: opening)
        }
        .overlay {
            if opening {
                ProgressView("Opening workspace").padding(20)
                    .background(.regularMaterial, in: .rect(cornerRadius: 18))
            }
        }
    }

    @ViewBuilder private var projectRow: some View {
        let label = item.map { host.projects.projectName(for: $0) } ?? ReviewSource.visible(folder?.name ?? "")
        let value = VStack(alignment: .trailing, spacing: 2) {
            Text(verbatim: label).lineLimit(2).truncationMode(.middle)
            if fleet.computers.count > 1 {
                Text(verbatim: fleet.computerName(host)).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
        }
        if task == nil && folder == nil {
            row("Project", id: "workspace-project", open: .project) { value }
        } else {
            LabeledContent("Project") { value }.frame(minHeight: 32)
        }
    }

    @ViewBuilder private var startRow: some View {
        let choices = listing?.bases.isEmpty == false && (separate || canShare)
        let value = Group {
            if sharing {
                Text("This folder")
            } else if let base {
                Text(verbatim: ReviewSource.visible(base.name)).lineLimit(2).truncationMode(.middle)
            } else if reading {
                Text("Reading branches…")
            } else if listing != nil {
                Text("Choose a branch")
            } else {
                Text("Not available")
            }
        }
        if choices {
            row("Start from", id: "workspace-base", open: .start) { value }
        } else {
            LabeledContent("Start from") { value }.frame(minHeight: 32)
                .accessibilityIdentifier("workspace-base-only")
        }
    }

    @ViewBuilder private var programRow: some View {
        if agents.isEmpty {
            LabeledContent("Open with", value: String(localized: "Terminal"))
        } else {
            Picker("Open with", selection: $program) {
                Label("Terminal", systemImage: "terminal").tag(AgentSetup.Program?.none)
                ForEach(agents) { agent in Label(agent.name, systemImage: "sparkles").tag(Optional(agent)) }
            }
            .accessibilityIdentifier("workspace-program")
            .pickerStyle(.navigationLink)
            .frame(minHeight: 40)
        }
    }

    private func row(
        _ title: LocalizedStringKey, id: String, open next: Page, @ViewBuilder value: () -> some View
    ) -> some View {
        let value = value()
        return Button {
            // Resign the field before pushing. Restoring the keyboard on pop
            // can leave Create behind it on small phones.
            focused = false
            page = next
        } label: {
            // A button tints the plain styles. These are the colors of the
            // row below, which the system draws.
            LabeledContent {
                HStack {
                    value
                    Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).accessibilityHidden(true)
                }.foregroundStyle(Color.secondary)
            } label: {
                Text(title).foregroundStyle(Color.primary)
            }.frame(minHeight: 32).contentShape(.rect)
        }
        .accessibilityIdentifier(id)
    }

    private var note: some View {
        Group {
            if let path = sharing ? nil : destination, problem == nil {
                VStack(alignment: .leading, spacing: 4) {
                    words
                    Text(verbatim: ReviewSource.visible(path)).font(.caption.monospaced())
                        .lineLimit(type.isAccessibilitySize ? nil : 2).truncationMode(.middle)
                }.fixedSize(horizontal: false, vertical: true)
            } else {
                words
            }
        }.accessibilityIdentifier("workspace-note")
    }

    private var destination: String? {
        guard let listing else { return nil }
        let empty = title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let name = WorkspaceProject.slug(empty ? names.suggestion() : title)
        return name.isEmpty ? nil : listing.shortPath(listing.destination + "/" + name)
    }

    @ViewBuilder private var words: some View {
        if sharing {
            if item?.isGit == false || problem == .notRepo {
                Text("A separate branch needs a Git repository.")
            } else if unborn {
                Text("Make the first commit to start a separate branch.")
            } else {
                Text("No new branch. Edits land in this folder.")
            }
        } else if let problem {
            Text(verbatim: problem.localizedDescription).foregroundStyle(StatusInk.error.color)
        } else if unborn {
            Text("Make the first commit to create a workspace.").foregroundStyle(StatusInk.error.color)
        } else if listing != nil && base == nil {
            Text("This branch is no longer available. Choose another.").foregroundStyle(StatusInk.error.color)
        } else if eager {
            Text("Starts as soon as the branches are read.")
        } else if task != nil {
            Text("The link is saved on this computer. The task on GitHub stays unchanged.")
        } else {
            Text("Starts from the last commit. Uncommitted edits stay in the project’s folder.")
        }
    }

    private func action(_ valid: Bool, opening: Bool) -> some View {
        let again = stuck != nil || !sharing && problem != nil
        let ready = valid && (sharing || reading || base != nil)
        return VStack(spacing: 8) {
            if let stuck {
                Text(verbatim: stuck).font(.footnote).foregroundStyle(StatusInk.error.color)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("workspace-problem")
            }
            Button {
                focused = false
                if again { look() } else { create() }
            } label: {
                Label(again ? "Refresh" : "Create workspace", systemImage: again ? "arrow.clockwise" : "plus")
                    .font(.body.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 38)
            }
            .prominentAction().buttonBorderShape(.capsule)
            .disabled(opening || eager || !host.canInteract || !again && !ready)
            .accessibilityIdentifier(again ? "workspace-refresh" : "workspace-create")
        }
        .padding(.horizontal).padding(.vertical, 8)
        .background(.bar)
    }

    private func use(_ item: ProjectWorkspace, on host: Computer) {
        if host !== self.host {
            self.host = host
            program = fleet.workspaceProgram(on: host)
        }
        if chosen?.root != item.root { start = .usual }
        chosen = item
        needsProject(false)
        refused = []
        stuck = nil
        eager = false
    }

    private func look() {
        stuck = nil
        refused = []
        if folder != nil { return reload() }
        host.projects.refresh(on: host)
        attempt += 1
    }

    private func read() async {
        guard folder == nil else { return }
        listing = nil
        problem = nil
        guard let item, item.isGit || !named else { return }
        do {
            guard host.canInteract, let bridge = host.bridge else { throw WorkspaceIssue.offline }
            let value = try await bridge.workspaces(in: item, named: named, linking: task)
            guard !Task.isCancelled else { return }
            guard host.bridge === bridge else { throw WorkspaceIssue.changed }
            if let program, !value.agents.contains(program) { self.program = nil }
            listing = value
            if eager {
                eager = false
                create()
            }
        } catch {
            guard !Task.isCancelled else { return }
            eager = false
            problem = error as? WorkspaceIssue ?? .broken
        }
    }

    private func create() {
        let empty = title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let name = empty ? names.suggestion() : title
        let agent = program
        guard names.problem(name, sharing: sharing) == nil else { return }
        if sharing, let item {
            launch(name) { try await $0.shareProject(item.id, title: name, agent: agent) }
        } else if let listing, let base {
            launch(name) { try await $0.newWorkspace(name, in: listing, from: base, agent: agent) }
        } else if reading {
            eager = true
        }
    }

    private func launch(_ name: String, _ open: @MainActor @escaping (Bridge) async throws -> WorkspaceResult) {
        let agent = program
        let host = host
        fleet.openWorkspace(
            on: host, visible: { visible }, failure: { failed($0, name) },
            open: { bridge in
                guard case .opened(let id) = try await open(bridge) else { throw WorkspaceWithoutTerminal() }
                fleet.rememberWorkspaceProgram(agent, on: host)
                return id
            })
    }

    private func failed(_ error: Error, _ name: String) {
        switch error as? WorkspaceIssue {
        case .conflict:
            refused.insert(name)
            // Nobody typed this name, so nobody has to change it.
            let free = title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && refused.count < 8
            if free { Task { create() } }
        case .busy, .invalid, .full:
            warning = error.localizedDescription
        case .unavailable:
            program = nil
            warning = error.localizedDescription
        default:
            if error is WorkspaceWithoutTerminal {
                saved = true
                warning = error.localizedDescription
            } else {
                stuck = error.localizedDescription
            }
        }
    }
}

/// Projects of every connected computer that can take a new workspace.
private struct WorkspaceProjects: View {
    let host: Computer
    let root: String
    let choose: (Computer, ProjectWorkspace) -> Void
    @Environment(Fleet.self) private var fleet
    @State private var query = ""
    @State private var adding: UUID?

    var body: some View {
        let hosts = fleet.workspaceComputers
        List {
            ForEach(hosts) { computer in
                let groups = computer.projects.groups.filter { group in
                    guard let item = group.primary, computer.projects.canStart(in: item) else { return false }
                    return query.isEmpty
                        || [computer.projects.projectName(group), item.root].contains {
                            $0.localizedStandardContains(query)
                        }
                }
                Section {
                    ForEach(groups) { group in
                        if let item = group.primary {
                            Button {
                                choose(computer, item)
                            } label: {
                                row(computer.projects.projectName(group), item, on: computer)
                            }.accessibilityIdentifier("workspace-project-" + group.name)
                        }
                    }
                    if groups.isEmpty && !query.isEmpty {
                        Text("No matching projects").foregroundStyle(.secondary)
                    }
                    Button("Add project", systemImage: "folder.badge.plus") { adding = computer.id }
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("workspace-add-project")
                        .accessibilityValue(Text(verbatim: fleet.computerName(computer)))
                } header: {
                    if hosts.count > 1 { Text(verbatim: fleet.computerName(computer)) }
                }
            }
        }
        .listFilter("Find a project", text: $query, id: "workspace-project")
        .scrollDismissesKeyboard(.immediately)
        .navigationTitle("Project").navigationBarTitleDisplayMode(.inline)
        .navigationDestination(item: $adding) { id in
            if let computer = hosts.first(where: { $0.id == id }) {
                ProjectFolderForm(host: computer) { item in
                    if let item, computer.projects.canStart(in: item) {
                        choose(computer, item)
                    } else {
                        adding = nil
                    }
                }
                .navigationTitle("Add project").navigationBarTitleDisplayMode(.inline)
            }
        }
    }

    private func row(_ name: String, _ item: ProjectWorkspace, on computer: Computer) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: ReviewSource.visible(name)).font(.headline).foregroundStyle(Color.primary)
                    .lineLimit(2).truncationMode(.middle)
                Text(verbatim: ReviewSource.visible(item.root)).font(.caption.monospaced())
                    .foregroundStyle(Color.secondary).lineLimit(2).truncationMode(.middle)
            }
            Spacer(minLength: 0)
            if computer === host && item.root.utf8.elementsEqual(root.utf8) {
                Image(systemName: "checkmark").accessibilityLabel("Selected")
            }
        }.frame(minHeight: 44).contentShape(.rect)
    }
}

/// The folder as it is, or a new branch from one of these.
private struct WorkspaceStarts: View {
    let items: [WorkspaceBase]
    let selection: Data?
    let folder: String?
    let sharing: Bool
    let choose: (WorkspaceBase?) -> Void
    @State private var query = ""
    @Environment(\.dismiss) private var dismiss

    private var filtered: [WorkspaceBase] {
        let rows = items.filter {
            query.isEmpty || $0.name.localizedStandardContains(query) || $0.short.localizedStandardContains(query)
        }
        return rows.filter(\.main) + rows.filter { !$0.main }
    }

    var body: some View {
        let rows = filtered
        List {
            if let folder, query.isEmpty {
                Section {
                    Button {
                        choose(nil)
                        dismiss()
                    } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 5) {
                                Text("This folder").font(.headline).foregroundStyle(Color.primary)
                                Text("Shared files · \(Text(verbatim: ReviewSource.visible(folder)).monospaced())")
                                    .font(.caption).foregroundStyle(Color.secondary).lineLimit(2)
                                    .truncationMode(.middle)
                            }
                            Spacer(minLength: 0)
                            if sharing { Image(systemName: "checkmark").accessibilityLabel("Selected") }
                        }.frame(minHeight: 44).contentShape(.rect)
                    }.accessibilityIdentifier("workspace-base-folder")
                } footer: {
                    Text("No new branch. Edits land in this folder.")
                }
            }
            if rows.isEmpty {
                EmptySearch("No matching branches", text: $query, id: "workspace-base")
            } else {
                Section("New branch from") {
                    ForEach(rows) { item in
                        Button {
                            choose(item)
                            dismiss()
                        } label: {
                            row(item)
                        }.accessibilityIdentifier("workspace-base-" + item.name)
                    }
                }
            }
        }
        .listFilter("Find a branch", text: $query, id: "workspace-base")
        .scrollDismissesKeyboard(.immediately)
        .navigationTitle("Start from").navigationBarTitleDisplayMode(.inline)
    }

    private func row(_ item: WorkspaceBase) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 5) {
                Text(verbatim: ReviewSource.visible(item.name)).font(.headline)
                    .foregroundStyle(Color.primary).lineLimit(2).truncationMode(.middle)
                HStack {
                    if item.main {
                        Text("Default branch")
                    } else if item.current {
                        Text("Current branch")
                    } else if item.remote {
                        Text("Remote branch")
                    } else {
                        Text("Local branch")
                    }
                    Text(verbatim: item.short).monospaced()
                }.font(.caption).foregroundStyle(Color.secondary)
            }
            Spacer(minLength: 0)
            if item.id == selection { Image(systemName: "checkmark").accessibilityLabel("Selected") }
        }.frame(minHeight: 44).contentShape(.rect)
    }
}
