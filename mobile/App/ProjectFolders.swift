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
