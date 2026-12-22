import MoonshipBridge
import SwiftUI

/// Chooses a folder of the computer, for a project to be added. As in Files,
/// a folder in it opens as a page of its own, so that going back goes up,
/// and the name in the bar leads to those over it.
struct ProjectFolders: View {
    let host: Computer
    let terminal: Terminal
    /// The folder the Terminal is in.
    let folder: String
    let choose: (WorkspaceFolders) -> Void
    @State private var start = WorkspaceLocation()
    /// The folder opened from the first page.
    @State private var next: WorkspaceLocation?

    var body: some View {
        FolderChoice(
            host: host, terminal: terminal, folder: folder, location: start, first: $next, choose: choose
        ) { place in
            // The first page shows the place gone to from the menu, and
            // those opened over it go.
            next = nil
            start = place
        }
    }
}

/// One folder of it.
private struct FolderChoice: View {
    let host: Computer
    let terminal: Terminal
    let folder: String
    let location: WorkspaceLocation
    /// What is opened from the first page, which the menu closes.
    var first: Binding<WorkspaceLocation?>?
    let choose: (WorkspaceFolders) -> Void
    let go: (WorkspaceLocation) -> Void
    @State private var folders: WorkspaceFolders?
    @State private var failure: String?
    @State private var token = UUID()
    @State private var query = ""
    @State private var own: WorkspaceLocation?

    private var next: Binding<WorkspaceLocation?> { first ?? $own }

    private var rows: [WorkspaceFolders.Row] {
        folders?.rows.filter { query.isEmpty || $0.name.localizedStandardContains(query) } ?? []
    }

    var body: some View {
        List {
            if let failure {
                RetryNotice(error: failure) { token = UUID() }.listRowSeparator(.hidden).listRowBackground(Color.clear)
            } else if let folders {
                Section {
                    ForEach(rows) { row in
                        Button {
                            next.wrappedValue = location.inside(row.name)
                        } label: {
                            FolderRowLabel(
                                symbol: row.project ? "arrow.triangle.branch" : "folder",
                                name: ReviewSource.visible(row.name),
                                detail: row.project ? String(localized: "Git project") : "", opens: true)
                        }
                        .modifier(FolderRowLook(id: "project-folder-" + row.name))
                    }
                    if folders.limited {
                        Text("Only the first folders are shown.").font(.footnote).foregroundStyle(Ink.secondary)
                            .listRowSeparator(.hidden).listRowBackground(Color.clear)
                    }
                }
                if rows.isEmpty, query.isEmpty {
                    ContentUnavailableView("No subfolders", systemImage: "folder")
                        .frame(maxWidth: .infinity).padding(.vertical, 40)
                        .listRowSeparator(.hidden).listRowBackground(Color.clear)
                }
            } else {
                ProgressView().frame(maxWidth: .infinity).padding(.vertical, 40)
                    .listRowSeparator(.hidden).listRowBackground(Color.clear)
            }
        }
        .listStyle(.plain)
        // Over the list, not in a row of it: a row cuts what was typed to one line.
        .overlay {
            if folders != nil, failure == nil, rows.isEmpty, !query.isEmpty {
                ContentUnavailableView.search(text: query)
            }
        }
        .contentMargins(.top, 0, for: .scrollContent)
        .scrollDismissesKeyboard(.immediately)
        .clearTop()
        .navigationTitle(Text(verbatim: title(location)))
        .barSubtitle(folders.map { ReviewSource.visible(host.abbreviate($0.path)) }, sheet: true)
        .navigationBarTitleDisplayMode(.inline)
        .toolbarTitleMenu { way }
        .searchable(
            text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: Text("Filter folders")
        )
        .literalInput()
        .background { SearchFieldName(id: "project-filter").frame(width: 0, height: 0) }
        .pageFoot {
            if let folders {
                MainAction("Choose Folder") { choose(folders) }.accessibilityIdentifier("project-choose")
            }
        }
        .navigationDestination(item: next) {
            FolderChoice(host: host, terminal: terminal, folder: folder, location: $0, choose: choose, go: go)
                .sheetPage()
        }
        .onChange(of: location) {
            folders = nil
            query = ""
            token = UUID()
        }
        .task(id: token) { await read() }
    }

    private func read() async {
        failure = nil
        do {
            guard let bridge = host.bridge, host.canInteract else { throw WorkspaceIssue.offline }
            let read = try await bridge.workspaceFolders(terminal: terminal.id, in: folder, at: location)
            guard !Task.isCancelled else { return }
            guard host.bridge === bridge else { throw WorkspaceIssue.changed }
            folders = read
        } catch {
            if !Task.isCancelled { failure = error.localizedDescription }
        }
    }

    private func title(_ location: WorkspaceLocation) -> String {
        if let name = location.steps.last { return ReviewSource.visible(name) }
        return location.here ? String(localized: "Terminal’s Folder") : FolderPath.homeName
    }

    /// The folders over this one, the nearest first, then the two it can
    /// begin from.
    @ViewBuilder private var way: some View {
        let chain = Array(sequence(first: location, next: \.parent))
        Picker("Folder", selection: Binding(get: { location }, set: { if $0 != location { go($0) } })) {
            ForEach(chain, id: \.self) { place in
                Label {
                    Text(verbatim: title(place))
                } icon: {
                    Image(systemName: !place.steps.isEmpty ? "folder" : place.here ? "apple.terminal" : "house")
                }
                .tag(place)
            }
        }
        .pickerStyle(.inline)
        Divider()
        if location.here {
            Button(FolderPath.homeName, systemImage: "house") { go(WorkspaceLocation()) }
        } else {
            Button("Terminal’s Folder", systemImage: "apple.terminal") { go(WorkspaceLocation(here: true)) }
        }
    }
}
