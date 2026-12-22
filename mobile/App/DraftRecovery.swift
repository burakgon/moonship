import MoonshipBridge
import SwiftUI

/// Tells the archive what a Terminal's fields hold, a moment after the last
/// key, and once in a launch asks it what they held before.
@MainActor
final class DraftWriter {
    private struct Pending {
        let note: SavedDraft
        let revision: UInt64
    }

    private let archive: DraftArchive
    private var pending = [DraftScope.Editor: Pending]()
    private var waits = [DraftScope.Editor: Task<Void, Never>]()
    private var ids = [DraftScope.Editor: UUID]()
    private var looked = Set<DraftScope.Editor>()
    private var revision: UInt64 = 0

    init(archive: DraftArchive = .shared) { self.archive = archive }

    func schedule(
        _ scope: DraftScope, text: String, attempt: AgentDraft.Attempt?, open: Bool = true, sent: Bool = false,
        immediate: Bool = false
    ) {
        let editor = scope.editor
        guard ids[editor] != nil || !text.isEmpty else { return }
        let id = ids[editor] ?? UUID()
        ids[editor] = id
        // Words past the limit are not kept, nor is an earlier part of them.
        let kept = text.utf8.count <= DraftArchive.byteLimit
        let note = SavedDraft(
            id: id, launch: DraftArchive.launch, scope: scope, date: Date(), text: kept ? text : "",
            attempt: kept && attempt?.message.body == text ? attempt : nil, open: open, sent: sent ? true : nil)
        pending[editor] = Pending(note: note, revision: next())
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
        Task { [archive] in try? await archive.store(item.note, revision: item.revision) }
    }

    private func next() -> UInt64 {
        revision &+= 1
        return revision
    }

    /// What was in this field before the app was last closed, now this
    /// launch's. Nothing the second time it is asked for, unless it could not
    /// be read: the device may have been locked.
    func recover(_ scope: DraftScope) async -> SavedDraft? {
        let editor = scope.editor
        guard looked.insert(editor).inserted else { return nil }
        do {
            let id = UUID()
            guard let found = try await archive.recover(scope).first,
                try await archive.claim(found, as: id, revision: next())
            else { return nil }
            // Words written meanwhile join these, and are kept with them.
            if let written = ids.updateValue(id, forKey: editor) {
                Task { [archive] in try? await archive.remove(id: written) }
            }
            return found
        } catch {
            looked.remove(editor)
            return nil
        }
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
        guard let scope = draftScope(editor) else { return }
        recovery.schedule(
            scope, text: editor == .command ? unsent : agent.body, attempt: editor == .agent ? agent.last : nil,
            open: editor == .agent || composing, sent: editor == .command && maybeSent, immediate: immediate)
    }

    /// Puts what was written here before the app was last closed back in its
    /// field.
    func recoverDraft(_ editor: DraftScope.Editor) async {
        guard let scope = draftScope(editor), let found = await recovery.recover(scope) else { return }
        take(found)
    }

    /// Words written since stay, before the ones that come back.
    func take(_ found: SavedDraft) {
        switch found.scope.editor {
        case .command:
            // What was on its way as the app was closed is in sight, to be
            // compared with the last line.
            let sent = found.sent == true
            if sent { inputIssue = .unconfirmed }
            guard draft.isEmpty, found.open == false, !sent else { return compose(adding: found.text) }
            draft = found.text
        case .agent:
            guard agent.body.isEmpty else { return agent.appendScreen(found.text) }
            agent.review(found)
        }
    }
}

/// What was written here before the app was last closed is in its field again
/// as soon as the computer is known well enough to say whose it is.
private struct RecoversDraft: ViewModifier {
    let editor: DraftScope.Editor
    let terminal: Terminal
    @Environment(\.scenePhase) private var phase

    private struct Moment: Equatable {
        let field: Data?
        let active: Bool
    }

    func body(content: Content) -> some View {
        let now = Moment(field: terminal.draftScope(editor)?.binding, active: phase == .active)
        content.task(id: now) { if now.active { await terminal.recoverDraft(editor) } }
    }
}

extension View {
    func recoversDraft(_ editor: DraftScope.Editor, of terminal: Terminal) -> some View {
        modifier(RecoversDraft(editor: editor, terminal: terminal))
    }
}
