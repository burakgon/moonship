import MoonshipBridge
import SwiftUI

/// What deleting a workspace takes away and what it keeps, read from the
/// computer that has its folder. The key of this answer deletes exactly it.
struct WorkspaceDeletion: View {
    let host: Computer
    let item: ProjectWorkspace
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var preview: DeletionPreview?
    @State private var problem: String?
    @State private var busy = false
    @State private var connection: UUID?
    @State private var kept: DeletedWorkspace?

    var body: some View {
        Form {
            Section {
                Text(verbatim: fleet.computerName(host) + " · " + ReviewSource.visible(item.folder))
                    .font(.footnote).foregroundStyle(theme.muted).textSelection(.enabled)
            }
            if let kept {
                Section {
                    ForEach([kept.stash, kept.branch].filter { !$0.isEmpty }, id: \.self) { line in
                        Text(verbatim: line).textSelection(.enabled)
                    }
                } header: {
                    Text("Kept on the computer")
                }
            } else if let preview {
                Section {
                    Text(
                        preview.folder == "deleted"
                            ? "The workspace folder and its terminals will be removed."
                            : "The folder and files will stay on this computer.")
                    if !preview.terminals.isEmpty {
                        Text("Terminals to close · \(preview.terminals.count)")
                    }
                    if preview.uncommitted > 0 {
                        Text("Git will stash changes in \(preview.uncommitted) files.")
                    }
                    if preview.commits > 0 {
                        Text("Keeping \(ReviewSource.visible(preview.branch)) with \(preview.commits) unique commits.")
                    }
                }
                if !preview.lost.isEmpty {
                    Section {
                        ForEach(preview.lost, id: \.self) { name in
                            Text(verbatim: ReviewSource.visible(name)).font(.footnote.monospaced())
                                .textSelection(.enabled)
                        }
                        if preview.more > 0 { Text("And \(preview.more) more").foregroundStyle(theme.muted) }
                    } header: {
                        Text("These files will be deleted").foregroundStyle(StatusInk.error.color)
                    }
                }
            } else if problem == nil {
                ProgressView().frame(maxWidth: .infinity)
            }
            if let problem { Text(verbatim: problem).foregroundStyle(StatusInk.error.color) }
        }
        .safeAreaInset(edge: .bottom) {
            if kept == nil {
                Button(role: .destructive, action: delete) {
                    Text("Delete").fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 40)
                }
                .buttonStyle(.borderedProminent).tint(StatusInk.error.color)
                .disabled(preview == nil || busy || connection != host.connectionID)
                .accessibilityIdentifier("confirm-delete-workspace")
                .padding(.horizontal).padding(.vertical, 8)
            }
        }
        .sheetTitle("Delete \(ReviewSource.visible(item.name))?")
        .task {
            connection = host.connectionID
            guard let bridge = host.bridge, host.canInteract else {
                problem = WorkspaceIssue.offline.localizedDescription
                return
            }
            do { preview = try await bridge.previewDeletion(item.id) } catch {
                problem = error.localizedDescription
            }
        }
    }

    private func delete() {
        guard let preview, !busy, connection == host.connectionID, let bridge = host.bridge else { return }
        busy = true
        problem = nil
        Task {
            defer { busy = false }
            do {
                let done = try await bridge.delete(preview)
                host.projects.refresh(on: host)
                if done.stash.isEmpty && done.branch.isEmpty {
                    if case .delete = fleet.panel { fleet.panel = nil }
                } else {
                    kept = done
                }
            } catch {
                // Never again by itself: the list says what happened.
                host.projects.refresh(on: host)
                problem = error.localizedDescription
            }
        }
    }
}
