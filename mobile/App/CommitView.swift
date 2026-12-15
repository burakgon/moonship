import MoonshipBridge
import SwiftUI

/// Keep the terminal, folder and connection the user opened Changes on.
/// Core independently checks the checkout and staged contents at commit time.
struct CommitTarget: Identifiable {
    let id = UUID()
    let connection: UUID
    let folder: String
    let branch: Data?
}

struct CommitView: View {
    let host: Computer
    let terminal: Terminal
    let target: CommitTarget
    let finished: (String?) -> Void
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @FocusState private var editing: Bool
    @State private var message = ""
    @State private var preview: StagedCommit?
    @State private var reviewing = false
    @State private var sending = false
    @State private var failure: CommitIssue?
    @State private var refresh = UUID()

    private var current: Bool {
        host.canInteract && host.connectionID == target.connection && host.terminals[terminal.id] === terminal
            && target.folder.utf8.elementsEqual(terminal.facts.folder.utf8) && target.branch == terminal.workspaceBranch
    }

    var body: some View {
        NavigationStack {
            Group {
                if let failure {
                    issue(failure)
                } else if !current && !sending {
                    issue(.changed)
                } else if let preview {
                    details(preview)
                } else {
                    ProgressView("Checking staged changes…")
                }
            }
            .navigationTitle(reviewing ? "Review commit" : "Commit staged")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", role: .cancel) { dismiss() }
                        .disabled(sending).accessibilityIdentifier("commit-cancel")
                }
                if reviewing && failure == nil && current {
                    ToolbarItem(placement: .primaryAction) {
                        Button("Edit message", systemImage: "pencil") { reviewing = false }
                            .labelStyle(.iconOnly).disabled(sending).accessibilityIdentifier("commit-edit")
                    }
                }
            }
        }
        .interactiveDismissDisabled(sending)
        .task(id: refresh) { await load() }
    }

    private func details(_ staged: StagedCommit) -> some View {
        Form {
            Section {
                if reviewing {
                    Text(verbatim: message).textSelection(.enabled)
                } else {
                    TextField("Commit message", text: $message, axis: .vertical)
                        .focused($editing).lineLimit(3...8)
                        .accessibilityIdentifier("commit-message")
                }
            } footer: {
                if !message.isEmpty && !StagedCommit.accepts(message) {
                    Text("Enter a nonempty message of up to 8 KB.").foregroundStyle(StatusInk.error.color)
                }
            }
            Section {
                Label(fleet.computerName(host), systemImage: "laptopcomputer")
                HStack {
                    Label(staged.branch, systemImage: "arrow.triangle.branch")
                    if !staged.head.isEmpty {
                        Spacer()
                        Text(verbatim: staged.head).font(.caption.monospaced()).foregroundStyle(.secondary)
                    }
                }
                Text(verbatim: ReviewSource.visible(target.folder)).font(.caption.monospaced())
                    .foregroundStyle(.secondary).textSelection(.enabled)
                if staged.hooks {
                    Text("Git hooks can run commands on this computer.").foregroundStyle(StatusInk.waiting.color)
                        .accessibilityIdentifier("commit-hooks")
                }
                if staged.signing {
                    Text("Git signing may need approval on this computer.").foregroundStyle(StatusInk.waiting.color)
                        .accessibilityIdentifier("commit-signing")
                }
            } footer: {
                Text("The commit stays on this computer. Moonship won’t push it.")
            }
            Section {
                ForEach(staged.paths.indices, id: \.self) { i in
                    Text(verbatim: staged.paths[i]).font(.subheadline.monospaced()).textSelection(.enabled)
                }
            } header: {
                HStack {
                    Text("Staged")
                    Spacer()
                    Text(staged.paths.count, format: .number).monospacedDigit()
                }
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            Group {
                if sending {
                    ProgressView("Committing…").frame(maxWidth: .infinity, minHeight: 44)
                } else if reviewing {
                    Button {
                        commit(staged)
                    } label: {
                        Label("Commit staged changes", systemImage: "checkmark.circle").frame(maxWidth: .infinity)
                    }
                    .accessibilityIdentifier("commit-confirm")
                } else {
                    Button {
                        editing = false
                        reviewing = true
                    } label: {
                        Label("Review commit", systemImage: "doc.text.magnifyingglass").frame(maxWidth: .infinity)
                    }
                    .accessibilityIdentifier("commit-review")
                }
            }
            .disabled(!current || !StagedCommit.accepts(message))
            .prominentAction().controlSize(.large).padding(.horizontal).padding(.vertical, 8)
            .background(.bar)
        }
    }

    private func issue(_ issue: CommitIssue) -> some View {
        Form {
            Section {
                Text(verbatim: Self.reason(issue)).foregroundStyle(StatusInk.error.color)
                    .accessibilityIdentifier("commit-issue")
                if current {
                    if issue == .unconfirmed {
                        Button("Check History", systemImage: "clock.arrow.circlepath") {
                            finished(nil)
                            dismiss()
                        }.accessibilityIdentifier("commit-history")
                    } else if issue != .update {
                        Button("Refresh", systemImage: "arrow.clockwise") {
                            reviewing = false
                            failure = nil
                            refresh = UUID()
                        }.accessibilityIdentifier("commit-refresh")
                    }
                }
            }
            if !message.isEmpty {
                Section("Commit message") { Text(verbatim: message).textSelection(.enabled) }
            }
        }
    }

    private func load() async {
        guard current, let bridge = host.bridge, !sending && preview == nil else { return }
        do {
            let next = try await bridge.previewCommit(terminal: terminal.id, in: target.folder)
            guard !Task.isCancelled, current, host.bridge === bridge else { return }
            preview = next
        } catch {
            if !Task.isCancelled { failure = (error as? CommitIssue) ?? .unavailable("") }
        }
    }

    private func commit(_ staged: StagedCommit) {
        guard reviewing, !sending, current, let bridge = host.bridge, StagedCommit.accepts(message) else { return }
        sending = true
        let submitted = message
        Task {
            do {
                _ = try await bridge.commit(staged, message: submitted, terminal: terminal.id, in: target.folder)
                finished(String(localized: "Committed on \(staged.branch)."))
                dismiss()
            } catch {
                preview = nil
                failure = (error as? CommitIssue) ?? .unconfirmed
                sending = false
            }
        }
    }

    private static func reason(_ issue: CommitIssue) -> String {
        switch issue {
        case .changed:
            String(localized: "The staged files or checkout changed. Review the current changes again.")
        case .message: String(localized: "Enter a nonempty message of up to 8 KB.")
        case .unconfirmed: String(localized: "Git did not confirm this commit. Check History before trying again.")
        case .update: String(localized: "Update Moonship on this computer to commit staged changes.")
        case .busy: String(localized: "Another Git operation is in progress. Wait for it to finish.")
        case .unavailable(let reason):
            switch reason {
            case "Set your Git name and email before committing.":
                String(localized: "Set your Git name and email before committing.")
            case "Stage at least one change before committing.":
                String(localized: "Stage at least one change before committing.")
            case "Resolve conflicts before committing.":
                String(localized: "Resolve conflicts before committing.")
            case "Finish the current Git operation in Terminal first.":
                String(localized: "Finish the current Git operation in Terminal first.")
            case "Too many staged paths to review. Commit a smaller group of files.":
                String(localized: "Too many staged paths to review. Commit a smaller group of files.")
            case "This repository configures an external Git command. Review it in Terminal.":
                String(localized: "This repository configures an external Git command. Review it in Terminal.")
            case "Cannot preview this commit. Check the connection and update Moonship on the host.":
                String(localized: "Update Moonship on this computer to commit staged changes.")
            default: String(localized: "Cannot inspect this checkout. Refresh Changes or check Git in Terminal.")
            }
        }
    }
}
