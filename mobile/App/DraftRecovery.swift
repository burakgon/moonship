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
        FileShelf.of(self).flush()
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
