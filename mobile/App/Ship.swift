import MoonshipBridge
import SwiftUI

/// Asks beside a workspace's row whether to delete it, or to take it off
/// the list where the computer keeps its folder: first what goes and what
/// stays, read from the computer that has its folder. The key of that
/// answer deletes exactly it. A project's own row asks for the project
/// (``RemovalQuestion``).
struct DeletionQuestion: ViewModifier {
    let host: Computer
    /// The workspace of the row; none where the row has none to delete.
    let item: ProjectWorkspace?
    @Binding var asked: Bool
    @Environment(Fleet.self) private var fleet
    @State private var preview: DeletionPreview?
    @State private var connection: UUID?

    func body(content: Content) -> some View {
        if let item, host.removesProject(item) {
            content.modifier(RemovalQuestion(host: host, root: item.root, asked: $asked) { fleet.notice = $0 })
        } else if let item {
            let name = ReviewSource.visible(item.name)
            content
                .task(id: asked) {
                    preview = nil
                    guard asked else { return }
                    connection = host.connectionID
                    guard let bridge = host.bridge, host.canInteract else {
                        asked = false
                        fleet.notice = WorkspaceIssue.offline.localizedDescription
                        return
                    }
                    do {
                        let read = try await bridge.previewDeletion(item.id)
                        if !Task.isCancelled, asked { preview = read }
                    } catch {
                        guard !Task.isCancelled else { return }
                        asked = false
                        fleet.notice = error.localizedDescription
                    }
                }
                .confirmationDialog(
                    item.canDelete ? Text("Delete “\(name)”?") : Text("Remove “\(name)” from the list?"),
                    isPresented: Binding(get: { asked && preview != nil }, set: { if !$0 { asked = false } }),
                    titleVisibility: .visible, presenting: preview
                ) { plan in
                    Button(role: .destructive) {
                        delete(plan)
                    } label: {
                        item.canDelete ? Text("Delete Workspace") : Text("Remove")
                    }
                    .accessibilityIdentifier("confirm-delete-workspace")
                    Button("Cancel", role: .cancel) {}
                } message: { plan in
                    // One paragraph: each line is a sentence of its own.
                    Text(verbatim: WorkspaceDeletion.lines(plan, on: host).map(\.1).joined(separator: " "))
                }
        } else {
            content
        }
    }

    private func delete(_ plan: DeletionPreview) {
        asked = false
        guard connection == host.connectionID, let bridge = host.bridge else {
            fleet.notice = WorkspaceIssue.offline.localizedDescription
            return
        }
        Task {
            do {
                let done = try await host.projects.delete(plan, on: host, over: bridge)
                // What it kept, where it kept something.
                let kept = [done.stash, done.branch].filter { !$0.isEmpty }
                if !kept.isEmpty {
                    fleet.notice = ([String(localized: "Kept on the computer")] + kept).joined(separator: "\n")
                }
            } catch {
                // Never again by itself: the list says what happened.
                fleet.notice = error.localizedDescription
            }
        }
    }
}

/// What deleting a workspace takes away and what it keeps, read from the
/// computer that has its folder. The key of this answer deletes exactly it.
struct WorkspaceDeletion: View {
    let host: Computer
    let item: ProjectWorkspace
    @Environment(Fleet.self) private var fleet
    @State private var preview: DeletionPreview?
    @State private var problem: String?
    @State private var busy = false
    @State private var connection: UUID?
    @State private var kept: DeletedWorkspace?

    enum Tone { case lost, busy, plain }

    /// Who still works in these tabs; none where nobody does.
    @MainActor static func working(_ tabs: [TerminalID], on host: Computer) -> String? {
        let working = tabs.filter { host.state(of: $0) == .working }
        guard let first = working.first else { return nil }
        if working.count > 1 { return String(localized: "\(working.count) agents are still working there.") }
        return (host.facts[first]?.displayName).map {
            String(localized: "\(ReviewSource.visible($0)) is still working there.")
        }
    }

    /// In the order of what matters: what is lost, what still works there,
    /// and then what becomes of the rest. The desktop's words (`upkeep.rs`).
    @MainActor static func lines(_ plan: DeletionPreview, on host: Computer) -> [(Tone, String)] {
        var lines = [(Tone, String)]()
        if !plan.lost.isEmpty {
            let shown = plan.lost.prefix(4).map(ReviewSource.visible).joined(separator: ", ")
            let rest = max(0, plan.lost.count - 4) + plan.more
            lines.append(
                (
                    .lost,
                    rest > 0
                        ? String(localized: "Lost for good, as Git ignores them: \(shown) and \(rest) more.")
                        : String(localized: "Lost for good, as Git ignores them: \(shown).")
                ))
        }
        // Drafts stay on this device, and have no file left to be saved to.
        let place = host.projects.rows.first { $0.workspace?.id.key == plan.workspace.key }?.folder
        let unsaved = place.map { FileShelf.of(host).drafts(under: $0).count } ?? 0
        if unsaved > 0, plan.folder == "deleted" {
            lines.append((.lost, String(localized: "\(unsaved) open files with changes you did not save.")))
        }
        let chosen = plan.terminals.compactMap { host.terminals[$0]?.conversation }
            .contains { !ChatWriting.of($0).attached.isEmpty }
        if plan.takesWords, chosen || host.projects.shelf.holds(plan.workspace, on: host.profile) {
            lines.append((.lost, String(localized: "Notes and messages you wrote there and did not send go too.")))
        }
        if let working = working(plan.terminals, on: host) { lines.append((.busy, working)) }
        let branch = ReviewSource.visible(plan.branch)
        let fate: String =
            switch plan.folder {
            case "deleted" where plan.branch.isEmpty: String(localized: "Its folder goes.")
            case "deleted" where plan.commits > 0:
                String(
                    localized: "Its folder goes. The branch \(branch) stays: \(plan.commits) commits are nowhere else.")
            case "deleted": String(localized: "Its folder and its branch go.")
            case "missing": String(localized: "Its folder is gone already.")
            case "shared": String(localized: "The folder stays: another workspace uses it.")
            default: String(localized: "The folder and everything in it stay where they are.")
            }
        lines.append((.plain, fate))
        if plan.uncommitted > 0 {
            lines.append((.plain, String(localized: "\(plan.uncommitted) uncommitted files are kept in Git’s stash.")))
        }
        if !plan.terminals.isEmpty {
            lines.append((.plain, String(localized: "Its \(plan.terminals.count) tabs close.")))
        }
        return lines
    }

    var body: some View {
        let name = ReviewSource.visible(item.name)
        VStack(alignment: .leading, spacing: 14) {
            Text(item.canDelete ? "Delete “\(name)”?" : "Remove “\(name)” from the list?")
                .font(.title3.weight(.semibold)).fixedSize(horizontal: false, vertical: true)
            if let kept {
                Text("Kept on the computer").foregroundStyle(Ink.secondary)
                ForEach([kept.stash, kept.branch].filter { !$0.isEmpty }, id: \.self) { line in
                    Text(verbatim: line).font(.subheadline).textSelection(.enabled)
                }
            } else if let preview {
                ForEach(Array(Self.lines(preview, on: host).enumerated()), id: \.offset) { _, line in
                    Text(verbatim: line.1).font(.subheadline)
                        .foregroundStyle(
                            line.0 == .lost ? Ink.failedText : line.0 == .busy ? Ink.waitingText : Ink.secondary
                        )
                        .fixedSize(horizontal: false, vertical: true)
                }
            } else if problem == nil {
                ProgressView().frame(maxWidth: .infinity)
            }
            if let problem { Text(verbatim: problem).font(.subheadline).foregroundStyle(Ink.failedText) }
            Spacer(minLength: 0)
            HStack(spacing: 12) {
                Button(kept == nil ? "Cancel" : "Done") { fleet.panel = nil }
                    .buttonStyle(.bordered).controlSize(.large).frame(maxWidth: .infinity)
                    .keyboardShortcut(.cancelAction)
                if kept == nil {
                    Button(role: .destructive, action: delete) {
                        Text(item.canDelete ? "Delete" : "Remove").fontWeight(.semibold).frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent).tint(Ink.failed).controlSize(.large)
                    .disabled(preview == nil || busy || connection != host.connectionID)
                    .accessibilityIdentifier("confirm-delete-workspace")
                }
            }
        }
        .padding(22)
        .presentationDetents([.medium, .large])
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
                let done = try await host.projects.delete(preview, on: host, over: bridge)
                if done.stash.isEmpty && done.branch.isEmpty {
                    if case .delete = fleet.panel { fleet.panel = nil }
                } else {
                    kept = done
                }
            } catch {
                // Never again by itself: the list says what happened.
                problem = error.localizedDescription
            }
        }
    }
}

extension DeletionPreview {
    /// What was written there goes with it. A folder that is only taken off
    /// the list stays as it is, and is found with its words when it is added.
    fileprivate var takesWords: Bool { folder != "kept" }
}

extension Projects {
    /// Deletes a workspace as `plan` told it, and what was written there and
    /// not sent, once the computer says that it did.
    func delete(_ plan: DeletionPreview, on host: Computer, over bridge: Bridge) async throws -> DeletedWorkspace {
        defer { refresh(on: host) }
        let profile = host.profile
        let chats = plan.terminals.compactMap { host.terminals[$0]?.conversation }
        let done = try await bridge.delete(plan)
        if plan.takesWords {
            shelf.forget(plan.workspace, on: profile)
            for chat in chats { ChatWriting.of(chat).dropFiles() }
        }
        return done
    }
}
