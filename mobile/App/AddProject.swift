import MoonshipBridge
import SwiftUI

/// Opens a folder of a computer as a project: its path is written, or found
/// by looking through the computer's folders.
struct AddProject: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @State private var error: String?
    @State private var connection: UUID?
    @State private var browsing = false
    @State private var origin = ""
    @FocusState private var focused: Bool

    private var folder: String { fleet.forms[.folder(host.id)] ?? "" }
    private var valid: Bool {
        (folder.hasPrefix("/") || folder.hasPrefix("~/") || folder == "~")
            && folder.utf8.count <= 4096 && host.canInteract
            && host.connectionID == connection && !host.projects.saving
    }
    /// The computer's folders are read through one of its Terminals: the one
    /// in front, or any that has a folder.
    private var reader: Terminal? {
        ([host.selectedTerminal].compactMap { $0 } + host.layout.ordered.compactMap { host.terminals[$0] })
            .first { !$0.facts.folder.isEmpty }
    }

    var body: some View {
        Group {
            if !host.canInteract || (connection != nil && connection != host.connectionID) {
                ContentUnavailableView("\(fleet.computerName(host)) is not connected", systemImage: "wifi.slash")
            } else if let failure = host.projects.failure {
                RetryNotice(error: failure) { host.projects.retry(on: host) }
            } else {
                form
            }
        }
        .navigationTitle("Open Folder").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(fleet.computerName(host), sheet: true)
        .closesSheet { fleet.forms[.folder(host.id)] = nil }
        // A path that was written does not go by a slip of the finger.
        .interactiveDismissDisabled(!folder.isEmpty)
        // The folder is written for the computer: reached anew, it is the same.
        .onChange(of: host.canInteract ? host.connectionID : nil, initial: true) { _, now in
            if let now, !host.projects.saving { connection = now }
        }
        .wholeSheet(browsing)
        .navigationDestination(isPresented: $browsing) {
            if let reader, host.connectionID == connection {
                ProjectFolders(host: host, terminal: reader, folder: origin) { choice in
                    fleet.forms[.folder(host.id)] = choice.path
                    browsing = false
                }
                .sheetPage()
            } else {
                Text(verbatim: WorkspaceIssue.changed.localizedDescription).padding()
            }
        }
    }

    private var form: some View {
        Form {
            Section {
                TextField(
                    "Folder on computer", text: fleet.forms.binding(.folder(host.id)),
                    prompt: Text(verbatim: "~/Projects").foregroundStyle(Ink.tertiary)
                )
                .literalInput().focused($focused).submitLabel(.done).onSubmit { focused = false }
                .accessibilityLabel("Folder on computer").accessibilityIdentifier("project-path")
                if let reader {
                    Button {
                        focused = false
                        origin = reader.facts.folder
                        browsing = true
                    } label: {
                        WayRow(name: "Browse Folders") {}
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("project-browse")
                }
            } footer: {
                if let error { Text(verbatim: ChatWords.sentences(error)).foregroundStyle(Ink.failedText) }
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                if host.projects.saving {
                    ProgressView().accessibilityLabel("Saving…")
                } else {
                    Button("Add Project", systemImage: "checkmark", action: save).tint(Brand.blue)
                        .disabled(!valid).accessibilityIdentifier("project-save")
                }
            }
        }
    }

    private func save() {
        guard valid else { return }
        let path = folder
        focused = false
        error = nil
        Task {
            do {
                guard connection == host.connectionID else { throw WorkspaceIssue.changed }
                let before = Set((host.projects.catalog?.workspaces ?? []).map(\.id))
                try await host.projects.update(on: host) { try await $0.addProject(path) }
                // Put away meanwhile, or written anew: this folder is not what
                // it waits for any more.
                guard folder == path else { return }
                fleet.forms[.folder(host.id)] = nil
                // The computer spells the home folder out. One that was saved
                // already is found by its end.
                let list = host.projects.catalog?.workspaces ?? []
                let end = path == "~" ? "/" : String(path.drop { $0 == "~" })
                fleet.added(
                    list.first { !before.contains($0.id) }
                        ?? list.filter { $0.folder.hasSuffix(end) }.min { $0.folder.utf8.count < $1.folder.utf8.count },
                    on: host)
            } catch { self.error = error.localizedDescription }
        }
    }
}
