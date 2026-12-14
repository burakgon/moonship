import MoonshipBridge
import SwiftUI

@Observable @MainActor
final class DraftWriter {
    private struct Pending {
        let note: SavedDraft
        let generation: UUID
        let revision: UInt64
        let tooLarge: Bool
    }

    private(set) var issues = [DraftScope.Editor: String]()
    private let archive: DraftArchive
    @ObservationIgnored private var pending = [DraftScope.Editor: Pending]()
    @ObservationIgnored private var waits = [DraftScope.Editor: Task<Void, Never>]()
    @ObservationIgnored private var ids = [DraftScope.Editor: UUID]()
    @ObservationIgnored private var revision: UInt64 = 0

    init(archive: DraftArchive = .shared) { self.archive = archive }

    func schedule(
        _ scope: DraftScope, generation: UUID, text: String, attempt: AgentDraft.Attempt?, immediate: Bool = false
    ) {
        let editor = scope.editor
        guard ids[editor] != nil || !text.isEmpty else { return }
        let id = ids[editor] ?? UUID()
        ids[editor] = id
        revision &+= 1
        let tooLarge = text.utf8.count > DraftArchive.byteLimit
        // Oversized drafts must also remove any previous partial copy.
        let note = SavedDraft(
            id: id, launch: DraftArchive.launch, scope: scope, date: Date(),
            text: tooLarge ? "" : text, attempt: !tooLarge && attempt?.message.body == text ? attempt : nil)
        pending[editor] = Pending(note: note, generation: generation, revision: revision, tooLarge: tooLarge)
        waits[editor]?.cancel()
        if immediate || text.isEmpty {
            flush(editor)
            return
        }
        waits[editor] = Task { [weak self] in
            do { try await Task.sleep(for: .milliseconds(325)) } catch { return }
            self?.flush(editor)
        }
    }

    func flush() {
        flush(.command)
        flush(.agent)
    }

    private func flush(_ editor: DraftScope.Editor) {
        guard let item = pending.removeValue(forKey: editor) else { return }
        waits.removeValue(forKey: editor)?.cancel()
        Task { [weak self, archive] in
            do {
                try await archive.store(item.note, generation: item.generation, revision: item.revision)
                guard let self, pending[editor] == nil, ids[editor] == item.note.id else { return }
                issues[editor] = item.tooLarge ? String(localized: "Draft exceeds 64 KB and can’t be saved.") : nil
            } catch {
                self?.issues[editor] = String(localized: "Draft couldn’t be saved on this device.")
            }
        }
    }

    func claim(_ draft: SavedDraft, generation: UUID) async throws -> Bool {
        let editor = draft.scope.editor
        let id = UUID()
        revision &+= 1
        guard try await archive.claim(draft, as: id, generation: generation, revision: revision) else { return false }
        ids[editor] = id
        return true
    }
}

extension Computer {
    func flushDrafts() {
        for terminal in terminals.values { terminal.recovery.flush() }
    }
}

extension Terminal {
    func draftScope(_ editor: DraftScope.Editor) -> DraftScope? {
        guard let host else { return nil }
        return DraftScope(profile: host.profile, terminal: id, session: host.shells.targets[id], editor: editor)
    }

    func scheduleDraft(_ editor: DraftScope.Editor, immediate: Bool = false) {
        guard let generation = Preferences.shared.draftGeneration, let scope = draftScope(editor) else { return }
        recovery.schedule(
            scope, generation: generation, text: editor == .command ? draft : agent.body,
            attempt: editor == .agent ? agent.last : nil, immediate: immediate)
    }
}

struct DraftRecovery: View {
    let terminal: Terminal
    let editor: DraftScope.Editor
    @FocusState.Binding var focus: Bool
    @State private var resumeEditing = false
    @State private var drafts = [SavedDraft]()
    @State private var reviewing = false
    @State private var busy = false
    @State private var failed = false
    @State private var issue: String?
    private var generation: UUID? { Preferences.shared.draftGeneration }
    private var empty: Bool { editor == .command ? terminal.draft.isEmpty : terminal.agent.body.isEmpty }

    private struct Query: Equatable {
        let generation: UUID
        let scope: DraftScope
    }
    private var query: Query? {
        guard let generation, empty, let scope = terminal.draftScope(editor) else { return nil }
        return Query(generation: generation, scope: scope)
    }

    var body: some View {
        if generation != nil { savedDrafts }
    }

    private var savedDrafts: some View {
        ZStack {
            if let problem = terminal.recovery.issues[editor]
                ?? (failed ? String(localized: "Drafts couldn’t be opened.") : nil)
            {
                Button("Draft recovery", systemImage: "exclamationmark.triangle") { issue = problem }
                    .labelStyle(.iconOnly).buttonStyle(IconAction())
                    .accessibilityHint(Text(verbatim: problem))
            } else if query != nil, !drafts.isEmpty {
                Button("Review drafts", systemImage: "clock.arrow.circlepath") {
                    resumeEditing = focus
                    focus = false
                    reviewing = true
                }
                .accessibilityIdentifier("review-drafts")
                .labelStyle(.iconOnly).buttonStyle(IconAction())
            }
        }
        .task(id: query) {
            drafts = []
            failed = false
            guard let search = query else { return }
            do {
                let available = try await DraftArchive.shared.recover(search.scope, generation: search.generation)
                guard !Task.isCancelled, query == search else { return }
                drafts = available
            } catch { if !Task.isCancelled { failed = true } }
        }
        .sheet(
            isPresented: $reviewing,
            onDismiss: {
                // Wait for UIKit to finish dismissing the review sheet
                // before bringing back the editor and its software keyboard.
                if resumeEditing { focus = true }
                resumeEditing = false
            }
        ) {
            NavigationStack {
                List(drafts) { draft in
                    VStack(alignment: .leading, spacing: 12) {
                        Text(draft.date, format: .dateTime.day().month().hour().minute())
                            .font(.caption).foregroundStyle(.secondary)
                        Text(verbatim: draft.text).font(
                            editor == .agent ? .body : .system(.callout, design: .monospaced)
                        )
                        .textSelection(.enabled)
                        if draft.attempt != nil {
                            Label(
                                "It may have been delivered. Check the conversation before sending.",
                                systemImage: "info.circle"
                            )
                            .font(.callout).foregroundStyle(.secondary)
                        }
                        HStack {
                            Button("Discard draft", systemImage: "trash", role: .destructive) {
                                resolve(draft, restore: false)
                            }
                            .labelStyle(.iconOnly).buttonStyle(.bordered)
                            Spacer()
                            Button("Restore draft") { resolve(draft, restore: true) }
                                .accessibilityIdentifier("restore-draft").prominentAction()
                        }
                    }.padding(.vertical, 6)
                }
                .disabled(busy).sheetTitle("Review drafts")
                .alert("Draft recovery", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
                    Button("OK", role: .cancel) {}
                } message: {
                    Text(verbatim: issue ?? "")
                }
            }
            .interactiveDismissDisabled(busy)
        }
        .alert(
            "Draft recovery", isPresented: Binding(get: { issue != nil && !reviewing }, set: { if !$0 { issue = nil } })
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
    }

    private func resolve(_ draft: SavedDraft, restore: Bool) {
        guard !busy, let query, query.scope == draft.scope else {
            reviewing = false
            return
        }
        busy = true
        Task {
            defer { busy = false }
            do {
                if restore {
                    guard try await terminal.recovery.claim(draft, generation: query.generation), query == self.query
                    else {
                        drafts.removeAll { $0.id == draft.id }
                        reviewing = false
                        return
                    }
                    if editor == .command { terminal.draft = draft.text } else { terminal.agent.review(draft) }
                } else {
                    try await DraftArchive.shared.remove(id: draft.id, generation: query.generation)
                }
                drafts.removeAll { $0.id == draft.id }
                if restore || drafts.isEmpty { reviewing = false }
            } catch { issue = String(localized: "Drafts couldn’t be opened.") }
        }
    }
}

struct DraftSettings: View {
    @Environment(\.theme) private var theme
    @Environment(Preferences.self) private var preferences
    @State private var confirming = false
    @State private var failed = false
    @State private var busy = false

    var body: some View {
        Section {
            Toggle(
                "Recover unsent drafts",
                isOn: Binding(
                    get: { preferences.draftGeneration != nil },
                    set: { enabled in
                        if enabled { change(true) } else { confirming = true }
                    })
            ).disabled(busy).accessibilityIdentifier("draft-recovery").id(SettingsSection.drafts)
        } footer: {
            Text(
                "Keep up to 32 encrypted drafts on this device for 7 days. Covers Compose in Moonship and named sessions, and agent messages. Review before sending."
            ).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
        }
        .confirmationDialog(
            "Delete all saved drafts on this device?", isPresented: $confirming, titleVisibility: .visible
        ) {
            Button("Turn off and delete", role: .destructive) { change(false) }
            Button("Cancel", role: .cancel) {}
        }
        .alert("Couldn’t update draft recovery", isPresented: $failed) { Button("OK", role: .cancel) {} }
    }

    private func change(_ enabled: Bool) {
        guard !busy else { return }
        busy = true
        Task {
            defer { busy = false }
            do {
                if enabled {
                    preferences.draftGeneration = try await DraftArchive.shared.enable()
                } else {
                    try await DraftArchive.shared.disable()
                    preferences.draftGeneration = nil
                }
            } catch { failed = true }
        }
    }
}
