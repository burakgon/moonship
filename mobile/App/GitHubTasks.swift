import MoonshipBridge
import SwiftUI

/// Use folder identities from this connection, including closed workspaces.
/// A removed workspace must never silently redirect a provider request.
struct WorkspaceChoice: View {
    let host: Computer
    let selected: ProjectWorkspace?
    let choose: (ProjectWorkspace) -> Void
    @Environment(Fleet.self) private var fleet
    @State private var showing = false
    @State private var query = ""

    var body: some View {
        Button {
            query = ""
            showing = true
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "folder")
                Text(
                    verbatim: selected.map { host.projects.workspaceName($0) }
                        ?? String(localized: "Choose a workspace")
                )
                .lineLimit(2).truncationMode(.middle)
                Image(systemName: "chevron.up.chevron.down").font(.caption)
            }.frame(minHeight: 44)
        }
        .font(.subheadline.weight(.medium))
        .accessibilityIdentifier("project-choice")
        .sheet(isPresented: $showing) {
            NavigationStack {
                let search = CommandSearch(query)
                let items = (host.projects.catalog?.workspaces ?? []).filter {
                    search.score(host.projects.workspaceName($0), $0.folder) != nil
                }
                List {
                    if items.isEmpty {
                        EmptySearch("No matching workspaces", text: $query, id: "project-choice")
                    }
                    Section {
                        ForEach(items) { item in
                            Button {
                                choose(item)
                                showing = false
                            } label: {
                                HStack {
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text(verbatim: host.projects.workspaceName(item)).font(.headline)
                                        Text(verbatim: ReviewSource.visible(item.folder))
                                            .font(.caption.monospaced()).foregroundStyle(.secondary)
                                            .lineLimit(2).truncationMode(.middle)
                                    }
                                    Spacer(minLength: 0)
                                    if item.id == selected?.id { Image(systemName: "checkmark") }
                                }.frame(minHeight: 44).contentShape(.rect)
                            }.buttonStyle(.plain)
                                .accessibilityIdentifier("choose-workspace-" + item.name)
                        }
                    } header: {
                        Text(verbatim: fleet.computerName(host))
                    }
                }
                .sheetTitle("Choose a workspace")
                .listFilter("Filter workspaces", text: $query, id: "project-choice")
            }
        }
    }
}

struct GitHubTasks: View {
    let host: Computer
    @State private var selected: ProjectID?

    private var workspace: ProjectWorkspace? {
        let items = host.projects.catalog?.workspaces
        if let selected { return items?.first { $0.id == selected } }
        return host.projects.row(for: host.selected)?.workspace ?? items?.first
    }

    var body: some View {
        VStack(spacing: 0) {
            ProjectToolbar(host: host, destination: Panel.githubTasks) {
                WorkspaceChoice(host: host, selected: workspace) { selected = $0.id }
            }
            ProjectContent(host: host) { _ in
                if let workspace {
                    GitHubBrowser(host: host, id: workspace.id)
                        .id(workspace.id)
                        .onAppear { if selected == nil { selected = workspace.id } }
                } else {
                    Text("Choose a workspace").foregroundStyle(.secondary)
                }
            }
        }
        .sheetTitle("GitHub tasks")
    }
}

/// A view-scoped query. Refreshing the workspace directory or linking a
/// card does not query GitHub. Only this page owns the provider request.
@Observable @MainActor private final class TaskListing {
    let host: Computer
    let workspace: ProjectID
    var result: ProjectTasks?
    var busy = false
    var failure: String?
    var notice: String?

    init(host: Computer, id: ProjectID) {
        self.host = host
        workspace = id
    }

    var current: ProjectWorkspace? {
        host.projects.catalog?.workspaces.first { $0.id == workspace }
    }

    func load() async {
        guard !busy, let bridge = host.bridge, host.canInteract, current != nil else { return }
        busy = true
        failure = nil
        defer { busy = false }
        do {
            let tasks = try await bridge.github(workspace)
            guard host.bridge === bridge, !Task.isCancelled else { return }
            result = tasks
        } catch {
            if !Task.isCancelled { failure = message(error) }
        }
    }

    func link(_ item: GitHubTask?, in tasks: ProjectTasks) async {
        guard !busy, current != nil else { return }
        busy = true
        defer { busy = false }
        do {
            try await host.projects.update(on: host) { bridge in
                if let item { return try await bridge.linkProject(item, in: tasks) }
                return try await bridge.unlinkProject(workspace)
            }
        } catch { notice = message(error) }
    }

    /// The original Task and repo are kept together until the confirmation
    /// is resolved. Never replay a write after a timeout or a handoff.
    func confirm(_ item: GitHubTask, in tasks: ProjectTasks) async {
        guard !busy, let bridge = host.bridge, host.canInteract, current != nil else { return }
        busy = true
        defer { busy = false }
        do {
            try await bridge.confirmIssueChange(item, in: tasks)
            guard host.bridge === bridge, current != nil else { return }
            result = try await bridge.github(workspace)
        } catch {
            failure = message(error)
        }
    }

    private func message(_ error: Error) -> String {
        switch error as? BridgeFailure {
        case .remote("Choose a Git workspace with a github.com origin on this computer."):
            String(localized: "Choose a Git workspace with a github.com origin on this computer.")
        case .remote("Install GitHub CLI (gh) on this computer, then refresh Tasks."):
            String(localized: "Install GitHub CLI (gh) on this computer, then refresh Tasks.")
        case .remote("Check your connection and run gh auth login --hostname github.com on this computer."):
            String(localized: "Check your connection and run gh auth login --hostname github.com on this computer.")
        case .remote("The repository or issue changed. Refresh Tasks and confirm again."):
            String(localized: "The repository or issue changed. Refresh Tasks and confirm again.")
        case .remote:
            String(localized: "Check access to this repository and refresh GitHub tasks before trying again.")
        default: error.localizedDescription
        }
    }
}

extension GitHubTask.State {
    static let columns: [Self] = [.open, .draft, .closed, .merged]

    fileprivate var title: String {
        switch self {
        case .open: String(localized: "GitHub.Open", defaultValue: "Open")
        case .closed: String(localized: "Closed")
        case .merged: String(localized: "Merged")
        case .draft: String(localized: "Drafts")
        }
    }

    fileprivate var symbol: String {
        switch self {
        case .open: "circle"
        case .draft: "pencil"
        case .closed: "checkmark.circle"
        case .merged: "arrow.triangle.merge"
        }
    }

    fileprivate var color: Color {
        switch self {
        case .open: StatusInk.working.color
        case .draft: StatusInk.waiting.color
        case .closed: .secondary
        case .merged: StatusInk.finished.color
        }
    }
}

/// Both presentations filter the same response. Search once, preserving
/// GitHub's order within each column and section.
struct GitHubResults {
    private let matches: [GitHubTask]

    init(_ tasks: [GitHubTask], query: String) {
        let search = CommandSearch(query)
        matches = search.isEmpty ? tasks : tasks.filter { search.score($0.title, $0.summary) != nil }
    }

    func items(in state: GitHubTask.State?) -> [GitHubTask] {
        guard let state else { return matches }
        return matches.filter { $0.state == state }
    }
}

extension GitHubTask {
    fileprivate var status: String {
        state == .draft ? String(localized: "Draft") : state.title
    }

    fileprivate var summary: String {
        ["#" + String(number), status, ReviewSource.visible(author)].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    fileprivate var action: String {
        state == .open ? String(localized: "Close issue") : String(localized: "Reopen issue")
    }
}

private struct GitHubBrowser: View {
    @State private var model: TaskListing
    @State private var query = ""
    @State private var selected: Int?
    @State private var status: GitHubTask.State?
    @State private var prefersList = false
    @Environment(\.dynamicTypeSize) private var type

    init(host: Computer, id: ProjectID) {
        _model = State(initialValue: TaskListing(host: host, id: id))
    }

    var body: some View {
        Group {
            if let failure = model.failure {
                RetryNotice(error: failure) { Task { await model.load() } }
            } else if let tasks = model.result {
                let results = GitHubResults(tasks.items, query: query)
                GeometryReader { space in
                    let wide = space.size.width >= 800 && !type.isAccessibilitySize
                    let board = wide && !prefersList
                    VStack(spacing: 0) {
                        header(tasks, board: board, wide: wide)
                        if board && !tasks.items.isEmpty {
                            columns(tasks, results: results)
                        } else {
                            list(tasks, showing: results.items(in: status))
                        }
                    }
                }
                .listFilter("Search GitHub tasks", text: $query, id: "github", enabled: !tasks.items.isEmpty)
            } else {
                ProgressView("Loading GitHub tasks")
            }
        }
        .task { if model.result == nil { await model.load() } }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("Refresh", systemImage: "arrow.clockwise") { Task { await model.load() } }
                    .disabled(model.busy)
            }
        }
        .navigationDestination(item: $selected) { id in
            GitHubDetail(model: model, number: id)
        }
    }

    private func header(_ tasks: ProjectTasks, board: Bool, wide: Bool) -> some View {
        let layout =
            type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0))
            : AnyLayout(HStackLayout(spacing: 8))
        let all = String(localized: "All statuses")
        let label = status?.title ?? all
        return layout {
            Text(verbatim: tasks.repo).font(.subheadline.weight(.semibold))
                .lineLimit(type.isAccessibilitySize ? nil : 1).truncationMode(.middle)
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
            if !board && !tasks.items.isEmpty {
                Menu {
                    Button {
                        status = nil
                    } label: {
                        Text(verbatim: all)
                        if status == nil { Image(systemName: "checkmark") }
                    }
                    ForEach(GitHubTask.State.columns, id: \.self) { state in
                        Button {
                            status = state
                        } label: {
                            Text(verbatim: state.title)
                            if status == state { Image(systemName: "checkmark") }
                        }
                    }
                } label: {
                    Label(label, systemImage: "line.3.horizontal.decrease")
                        .font(.subheadline).frame(minHeight: 45).contentShape(.rect)
                }
                .accessibilityIdentifier("github-status")
                .accessibilityLabel("Filter by status")
                .accessibilityValue(Text(verbatim: label))
            }
            if wide {
                DeskButton(
                    title: board ? "List" : "Board",
                    symbol: board ? "list.bullet" : "rectangle.split.3x1", id: "github-list"
                ) { prefersList.toggle() }
            }
        }.padding(.horizontal)
    }

    // GitHub columns display the returned states. Only the issue detail
    // screen can present a confirmation for a shared change.
    @ViewBuilder private func columns(_ tasks: ProjectTasks, results: GitHubResults) -> some View {
        if results.items(in: nil).isEmpty {
            EmptySearch("No matching tasks", text: $query, id: "github")
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            HStack(alignment: .top, spacing: 10) {
                ForEach(GitHubTask.State.columns, id: \.self) { state in
                    let items = results.items(in: state)
                    VStack(alignment: .leading, spacing: 0) {
                        HStack(spacing: 8) {
                            Image(systemName: state.symbol).foregroundStyle(state.color)
                            Text(verbatim: state.title).font(.subheadline.weight(.semibold))
                            Text(items.count, format: .number).font(.caption.monospacedDigit()).foregroundStyle(
                                .secondary)
                        }
                        .frame(minHeight: 44).padding(.horizontal, 12)
                        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
                        ScrollView {
                            LazyVStack(spacing: 8) {
                                ForEach(items) { item in
                                    taskButton(item, in: tasks, card: true)
                                }
                            }.padding(.horizontal, 8).padding(.bottom, 8)
                        }.scrollBounceBehavior(.basedOnSize)
                    }
                    .frame(maxWidth: .infinity, alignment: .topLeading)
                    .background(.primary.opacity(0.036), in: .rect(cornerRadius: 12))
                }
            }.padding(.horizontal, 12).padding(.bottom, 12)
        }
    }

    private func list(_ tasks: ProjectTasks, showing items: [GitHubTask]) -> some View {
        List {
            if tasks.items.isEmpty {
                Text("No issues or pull requests").foregroundStyle(.secondary)
            } else if items.isEmpty {
                EmptySearch("No matching tasks", text: $query, id: "github")
            }
            section(.issue, in: tasks, showing: items)
            section(.pr, in: tasks, showing: items)
        }
        .listStyle(.plain).scrollContentBackground(.hidden).listSectionSpacing(.compact)
        .refreshable { await model.load() }
    }

    @ViewBuilder private func section(_ kind: GitHubTask.Kind, in tasks: ProjectTasks, showing: [GitHubTask])
        -> some View
    {
        let items = showing.filter { $0.kind == kind }
        if !items.isEmpty {
            Section(kind == .issue ? "Issues" : "Pull requests") {
                ForEach(items) { item in
                    taskButton(item, in: tasks, card: false).listRowBackground(Color.clear)
                }
            }
        }
    }

    private func taskButton(_ item: GitHubTask, in tasks: ProjectTasks, card: Bool) -> some View {
        let linked = model.current?.issue == tasks.reference(item)
        let kind = item.kind == .issue ? String(localized: "Issue") : String(localized: "Pull request")
        let glyph = item.kind == .issue ? "circle.dotted" : "arrow.triangle.branch"
        let title = ReviewSource.visible(item.title)
        return Button {
            selected = item.number
        } label: {
            if card {
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 6) {
                        Image(systemName: glyph)
                        Text(verbatim: kind + " #" + String(item.number))
                        Spacer(minLength: 0)
                        if linked { Image(systemName: "link").foregroundStyle(StatusInk.working.color) }
                    }.font(.caption).foregroundStyle(.secondary)
                    Text(verbatim: title).font(.subheadline.weight(.medium)).lineLimit(4)
                    if !item.author.isEmpty {
                        Text(verbatim: "@" + ReviewSource.visible(item.author)).font(.caption)
                            .foregroundStyle(.secondary).lineLimit(1)
                    }
                }
                .multilineTextAlignment(.leading).padding(12)
                .background(.primary.opacity(0.055), in: .rect(cornerRadius: 9))
                .contentShape(.rect)
            } else {
                HStack(spacing: 10) {
                    Image(systemName: linked ? "link" : glyph)
                        .foregroundStyle(linked ? StatusInk.working.color : .secondary).frame(width: 22)
                    VStack(alignment: .leading, spacing: 5) {
                        Text(verbatim: title).font(.subheadline.weight(.medium)).lineLimit(
                            type.isAccessibilitySize ? nil : 3)
                        Text(verbatim: item.summary).font(.caption).foregroundStyle(.secondary)
                    }
                    Spacer(minLength: 0)
                    Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
                }.frame(minHeight: 44).contentShape(.rect)
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: [kind, title, item.summary].joined(separator: ", ")))
        .accessibilityValue(Text(verbatim: linked ? String(localized: "Linked") : ""))
        .accessibilityIdentifier("github-\(item.kind.rawValue)-\(item.number)")
    }
}

private struct GitHubDetail: View {
    let model: TaskListing
    let number: Int
    @Environment(Fleet.self) private var fleet
    @State private var confirming: GitHubTask?
    @State private var creating = false
    @Environment(\.openURL) private var openURL

    var body: some View {
        Group {
            if let failure = model.failure {
                RetryNotice(error: failure) { Task { await model.load() } }
            } else if let tasks = model.result, let item = tasks.items.first(where: { $0.number == number }),
                let workspace = model.current
            {
                let reference = tasks.reference(item)
                let linked = workspace.issue == reference
                Form {
                    Section {
                        Text(verbatim: ReviewSource.visible(item.title)).font(.headline).textSelection(.enabled)
                        Text(verbatim: item.summary).font(.subheadline).foregroundStyle(.secondary)
                        Button("Open on GitHub", systemImage: "arrow.up.right.square") { openURL(item.url) }
                            .accessibilityIdentifier("github-web")
                    }
                    Section {
                        if !workspace.issue.isEmpty { Label(workspace.issue, systemImage: "link") }
                        Button("New workspace", systemImage: "arrow.triangle.branch") { creating = true }
                            .accessibilityIdentifier("github-new-workspace")
                            .disabled(model.busy || model.host.projects.saving || model.host.workspaceOpening != nil)
                        Button {
                            Task { await model.link(linked ? nil : item, in: tasks) }
                        } label: {
                            if linked {
                                Label("Unlink from workspace", systemImage: "minus.circle")
                            } else if workspace.issue.isEmpty {
                                Label("Link to workspace", systemImage: "link")
                            } else {
                                Label("Replace workspace link", systemImage: "link")
                            }
                        }
                        .accessibilityIdentifier(linked ? "github-unlink" : "github-link")
                        .disabled(model.busy || model.host.projects.saving)
                    } header: {
                        Text(
                            verbatim: fleet.computerName(model.host) + " · "
                                + model.host.projects.workspaceName(workspace))
                    } footer: {
                        Text("Links are saved on this computer. Linking leaves GitHub and the board stage unchanged.")
                    }
                    if item.kind == .issue {
                        Section {
                            Button(item.action, role: item.state == .open ? .destructive : nil) { confirming = item }
                                .accessibilityIdentifier("github-change")
                                .disabled(model.busy)
                        } footer: {
                            Text("Changes the shared issue on GitHub.")
                        }
                    }
                    if model.busy { ProgressView() }
                    if let notice = model.notice { Text(verbatim: notice).foregroundStyle(StatusInk.error.color) }
                }
                .navigationTitle(reference).navigationBarTitleDisplayMode(.inline)
                .navigationDestination(isPresented: $creating) {
                    NewWorkspace(host: model.host, workspace: workspace, task: (item, tasks))
                        .navigationTitle("New workspace").navigationBarTitleDisplayMode(.inline)
                }
                .alert(
                    Text(verbatim: item.action + " · " + reference),
                    isPresented: Binding(get: { confirming != nil }, set: { if !$0 { confirming = nil } }),
                    presenting: confirming
                ) { original in
                    Button(original.action, role: original.state == .open ? .destructive : nil) {
                        Task { await model.confirm(original, in: tasks) }
                    }
                    Button("Cancel", role: .cancel) {}
                } message: { original in
                    Text(
                        "Use GitHub on \(fleet.computerName(model.host)) to change the shared issue “\(ReviewSource.visible(original.title))”?"
                    )
                }
            } else {
                Text("This task is no longer listed.").foregroundStyle(.secondary)
            }
        }
    }
}
