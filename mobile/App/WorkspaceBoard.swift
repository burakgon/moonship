import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers

/// Switch the computer explicitly. The selected account and its data
/// always change together, including on a window with duplicate names.
struct ProjectToolbar<Actions: View>: View {
    let host: Computer
    let destination: (UUID) -> Panel
    @ViewBuilder let actions: () -> Actions
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let layout =
            type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4))
            : AnyLayout(HStackLayout(spacing: 8))
        layout {
            computer
            if !type.isAccessibilitySize { Spacer(minLength: 0) }
            actions()
        }
        .lineLimit(type.isAccessibilitySize ? nil : 1)
        .truncationMode(.middle)
        .padding(.horizontal).padding(.vertical, 6)
        .frame(maxWidth: .infinity, alignment: .leading)
        Divider()
    }

    @ViewBuilder private var computer: some View {
        let computers = fleet.computers.filter { $0.profile.mode == .moonship }
        if computers.count > 1 {
            Menu {
                ForEach(computers) { computer in
                    Button {
                        guard computer !== host else { return }
                        fleet.panel = destination(computer.id)
                    } label: {
                        Text(verbatim: computer.profile.name)
                        Text(verbatim: computer.profile.accountLabel)
                        if computer === host { Image(systemName: "checkmark") }
                    }
                }
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "laptopcomputer")
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: host.profile.name).font(.subheadline.weight(.semibold))
                        Text(verbatim: host.profile.accountLabel).font(.caption).foregroundStyle(.secondary)
                    }
                    Image(systemName: "chevron.up.chevron.down").font(.caption).foregroundStyle(.secondary)
                }.frame(minHeight: 44)
            }
            .menuIndicator(.hidden).buttonStyle(.plain)
            .accessibilityIdentifier("project-computer")
        } else {
            Label(host.profile.name, systemImage: "laptopcomputer")
                .font(.subheadline.weight(.medium))
                .accessibilityValue(Text(verbatim: host.profile.accountLabel))
        }
    }
}

/// Never fetch a provider as part of restoring the sidebar. Board, Tasks
/// and Bots are separate destinations sharing the same local catalogue.
struct ProjectContent<Content: View>: View {
    let host: Computer
    @ViewBuilder let content: (ProjectCatalog) -> Content
    @Environment(Fleet.self) private var fleet

    var body: some View {
        Group {
            if !host.online {
                ContentUnavailableView {
                    Label("Connect to a computer first.", systemImage: "laptopcomputer")
                } actions: {
                    Button("Connect") { fleet.connect(host) }.buttonStyle(.bordered)
                }
            } else if let failure = host.projects.failure {
                RetryNotice(error: failure) { host.projects.retry(on: host) }
            } else if let catalog = host.projects.catalog, host.canInteract {
                if catalog.workspaces.isEmpty {
                    ContentUnavailableView {
                        Label("No projects", systemImage: "folder")
                    } actions: {
                        Button("Add project") { fleet.panel = .addProject(host.id) }.buttonStyle(.bordered)
                    }
                } else {
                    content(catalog)
                }
            } else {
                ProgressView()
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onAppear { host.projects.refresh(on: host) }
    }
}

extension ProjectStage {
    var title: String {
        switch self {
        case .todo: String(localized: "To do")
        case .doing: String(localized: "In progress")
        case .review: String(localized: "In review")
        case .done: String(localized: "Done")
        }
    }

    var symbol: String {
        switch self {
        case .todo: "circle"
        case .doing: "circle.lefthalf.filled"
        case .review: "eye"
        case .done: "checkmark.circle.fill"
        }
    }

    var color: Color {
        switch self {
        case .todo: .secondary
        case .doing: StatusInk.working.color
        case .review: StatusInk.waiting.color
        case .done: StatusInk.finished.color
        }
    }
}

/// A workspace drag is local to one open board. A folder on another
/// computer may have exactly the same path.
private struct WorkspaceDrag: Codable, Transferable {
    let scope: UUID
    let row: Data

    static var transferRepresentation: some TransferRepresentation {
        CodableRepresentation(
            contentType: UTType(exportedAs: "com.bgnresearch.moonship.workspace", conformingTo: .data)
        )
        .visibility(.ownProcess)
    }
}

struct WorkspaceBoard: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    @State private var list = false
    @State private var page: ProjectStage?
    @State private var error: String?
    @State private var dragScope = UUID()
    @State private var target: ProjectStage?

    private var scope: Projects.Group? {
        host.projects.groups.first { $0.id == host.projects.boardRoot }
    }

    private var rows: [Projects.Row] {
        scope?.workspaces ?? host.projects.groups.flatMap(\.workspaces)
    }

    private var active: Binding<ProjectStage> {
        Binding(
            get: { page ?? host.projects.row(for: host.selected)?.workspace?.stage ?? .doing },
            set: { page = $0 })
    }

    var body: some View {
        VStack(spacing: 0) {
            ProjectToolbar(host: host, destination: Panel.board) {
                Menu {
                    Button("All projects") { host.projects.boardRoot = nil }
                    ForEach(host.projects.groups) { group in
                        Button {
                            host.projects.boardRoot = group.id
                            page = group.workspaces.first?.workspace?.stage
                        } label: {
                            Text(verbatim: ReviewSource.visible(host.projects.projectName(group)))
                            Text(verbatim: ReviewSource.visible(String(decoding: group.id, as: UTF8.self)))
                            if group.id == host.projects.boardRoot { Image(systemName: "checkmark") }
                        }
                    }
                } label: {
                    Label(
                        scope.map { ReviewSource.visible(host.projects.projectName($0)) }
                            ?? String(localized: "All projects"),
                        systemImage: "line.3.horizontal.decrease"
                    )
                    .font(.subheadline)
                    .frame(minHeight: 44)
                }
                .accessibilityIdentifier("board-scope")
            }
            ProjectContent(host: host) { _ in
                GeometryReader { space in
                    let visible = rows
                    if list || type.isAccessibilitySize {
                        ScrollView {
                            LazyVStack(spacing: 12) {
                                ForEach(ProjectStage.allCases, id: \.self) { stage in
                                    column(stage, rows: visible, vertical: true)
                                }
                            }.padding(12)
                        }
                    } else if space.size.width >= 800 {
                        HStack(alignment: .top, spacing: 10) {
                            ForEach(ProjectStage.allCases, id: \.self) { stage in
                                column(stage, rows: visible)
                            }
                        }
                        .padding(12)
                    } else {
                        VStack(spacing: 0) {
                            Picker("Stage", selection: active) {
                                ForEach(ProjectStage.allCases, id: \.self) { stage in
                                    Text(verbatim: stage.title).tag(stage)
                                }
                            }.pickerStyle(.segmented).padding(.horizontal, 12).padding(.top, 12)
                            TabView(selection: active) {
                                ForEach(ProjectStage.allCases, id: \.self) { stage in
                                    column(stage, rows: visible).padding(12).tag(stage)
                                }
                            }.tabViewStyle(.page(indexDisplayMode: .never))
                        }
                    }
                }
            }
        }
        .sheetTitle("Workspace board")
        .onChange(of: host.bridge.map(ObjectIdentifier.init)) {
            dragScope = UUID()
            target = nil
        }
        .toolbar {
            if type.isAccessibilitySize {
                ToolbarItem(placement: .principal) {
                    Text("Board").font(.headline).lineLimit(1).minimumScaleFactor(0.65)
                        .accessibilityLabel("Workspace board")
                        .accessibilityAddTraits(.isHeader)
                }
            } else {
                ToolbarItem(placement: .primaryAction) {
                    Button(list ? "Board" : "List", systemImage: list ? "rectangle.split.3x1" : "list.bullet") {
                        list.toggle()
                    }
                    .accessibilityIdentifier("board-list")
                }
            }
            ToolbarItem(placement: .primaryAction) {
                Button("Refresh", systemImage: "arrow.clockwise") { host.projects.retry(on: host) }
            }
        }
        .alert(
            "Couldn’t update workspace",
            isPresented: Binding(
                get: { error != nil }, set: { if !$0 { error = nil } })
        ) {
        } message: {
            Text(verbatim: error ?? "")
        }
    }

    private func column(_ stage: ProjectStage, rows: [Projects.Row], vertical: Bool = false) -> some View {
        let items = rows.filter { $0.workspace?.stage == stage }
        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: stage.symbol).foregroundStyle(stage.color)
                Text(verbatim: stage.title).font(.subheadline.weight(.semibold))
                Text(items.count, format: .number).font(.caption).monospacedDigit().foregroundStyle(.secondary)
                Spacer(minLength: 0)
            }
            .frame(minHeight: 44).padding(.horizontal, 12)
            .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
            if vertical {
                cards(items)
            } else {
                ScrollView {
                    cards(items)
                }.scrollBounceBehavior(.basedOnSize)
            }
        }
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .background(.primary.opacity(0.036), in: .rect(cornerRadius: 12))
        .accessibilityIdentifier("board-column-" + stage.rawValue)
        .overlay {
            if target == stage {
                RoundedRectangle(cornerRadius: 12).strokeBorder(stage.color, lineWidth: 2)
                    .allowsHitTesting(false)
            }
        }
        .contentShape(.rect)
        .dropDestination(for: WorkspaceDrag.self, isEnabled: host.canInteract && !host.projects.saving) {
            values, session in
            guard session.localSession != nil, !fleet.locked, values.count == 1,
                let drag = values.first, drag.scope == dragScope,
                let item = self.rows.first(where: { $0.id == drag.row })?.workspace,
                item.stage != stage
            else { return }
            move(item, to: stage)
        }
        .dropConfiguration { _ in .init(operation: .move) }
        .onDropSessionUpdated { session in
            switch session.phase {
            case .entering, .active: if session.localSession != nil { target = stage }
            default: if target == stage { target = nil }
            }
        }
    }

    private func cards(_ rows: [Projects.Row]) -> some View {
        LazyVStack(spacing: 8) {
            ForEach(rows) { row in
                if let item = row.workspace { card(row, item) }
            }
        }.padding(.horizontal, 8).padding(.bottom, 8)
    }

    private func card(_ row: Projects.Row, _ item: ProjectWorkspace) -> some View {
        HStack(alignment: .top, spacing: 0) {
            Button {
                fleet.open(row, on: host)
            } label: {
                VStack(alignment: .leading, spacing: 7) {
                    Text(verbatim: ReviewSource.visible(host.projects.projectName(row))).font(
                        .subheadline.weight(.semibold))
                    if !item.branch.isEmpty || item.name != item.project {
                        Label(ReviewSource.visible(item.name), systemImage: "arrow.triangle.branch")
                            .font(.caption.monospaced())
                    }
                    if !item.issue.isEmpty {
                        Label(ReviewSource.visible(item.issue), systemImage: "link").font(.caption)
                    }
                    Label {
                        switch row.terminals.count {
                        case 0: Text("Open in terminal")
                        case 1: Text("1 open terminal")
                        default: Text("\(row.terminals.count) open terminals")
                        }
                    } icon: {
                        Image(systemName: "terminal")
                    }
                    .font(.caption).foregroundStyle(.secondary)
                }
                .lineLimit(type.isAccessibilitySize ? nil : 2).truncationMode(.middle).multilineTextAlignment(.leading)
                .padding(.leading, 12).padding(.vertical, 12)
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                .contentShape(.rect)
            }
            .disabled(host.workspaceOpening != nil)
            .accessibilityLabel(Text(verbatim: fleet.computerName(host) + ", " + host.projects.workspaceName(item)))
            .accessibilityValue(
                Text(
                    verbatim: [item.stage.title, item.issue, ReviewSource.visible(item.folder)]
                        .filter { !$0.isEmpty }.joined(separator: ", "))
            )
            .accessibilityIdentifier("board-card-" + item.project)
            .draggable(WorkspaceDrag(scope: dragScope, row: row.id))
            .dragConfiguration(
                .init(operationsWithinApp: .init(allowMove: true), operationsOutsideApp: .init(allowCopy: false)))
            Menu {
                Section("Move to") {
                    ForEach(ProjectStage.allCases.filter { $0 != item.stage }, id: \.self) { stage in
                        Button(stage.title, systemImage: stage.symbol) { move(item, to: stage) }
                    }
                }
                if !item.issue.isEmpty {
                    Section(ReviewSource.visible(item.issue)) {
                        Button("Unlink from workspace", systemImage: "minus.circle") { unlink(item) }
                    }
                }
            } label: {
                ToolIcon(name: "ellipsis", label: item.issue.isEmpty ? "Move workspace" : "Workspace options")
            }
            .menuIndicator(.hidden).accessibilityIdentifier("board-move-" + item.project)
            .accessibilityValue(Text(verbatim: host.projects.workspaceName(item) + ", " + fleet.computerName(host)))
            .disabled(host.projects.saving)
        }
        .buttonStyle(.plain)
        .background(.primary.opacity(0.066), in: .rect(cornerRadius: 9))
    }

    private func unlink(_ item: ProjectWorkspace) {
        guard host.projects.catalog?.workspaces.first(where: { $0.id == item.id })?.issue == item.issue else { return }
        Task {
            do {
                try await host.projects.update(on: host) { try await $0.unlinkProject(item.id) }
            } catch {
                self.error = error.localizedDescription
            }
        }
    }

    private func move(_ item: ProjectWorkspace, to stage: ProjectStage) {
        Task {
            do {
                try await host.projects.update(on: host) { try await $0.moveProject(item.id, to: stage) }
                page = stage
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}
