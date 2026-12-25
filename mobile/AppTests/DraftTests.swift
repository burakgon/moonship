import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

@Suite(.serialized) @MainActor
struct DraftTests {
    private func profile() -> Profile {
        Profile(
            name: "Lab", endpoint: Endpoint(host: "fixture.invalid", user: "alex", fingerprints: ["verified"]),
            installation: Data(repeating: 1, count: 16), keeper: Data(repeating: 2, count: 12))
    }

    @Test func scopeRequiresAStableVerifiedDestination() throws {
        var p = profile()
        let original = try #require(DraftScope(profile: p, terminal: 4, session: nil, editor: .command))
        #expect(DraftScope(profile: p, terminal: 5, session: nil, editor: .command) != original)
        #expect(DraftScope(profile: p, terminal: 4, session: nil, editor: .agent) != original)
        p.endpoint.user = "someone"
        #expect(DraftScope(profile: p, terminal: 4, session: nil, editor: .command) != original)
        p = profile()
        p.id = original.host
        p.keeper = Data(repeating: 3, count: 12)
        #expect(DraftScope(profile: p, terminal: 4, session: nil, editor: .command) != original)
        p.keeper = nil
        #expect(DraftScope(profile: p, terminal: 4, session: nil, editor: .command) == nil)
        p.mode = .shell
        #expect(DraftScope(profile: p, terminal: 4, session: .init(program: nil, session: ""), editor: .command) == nil)
        let tmux = ShellLayout.Target(program: .tmux, session: "lab")
        let tab = try #require(DraftScope(profile: p, terminal: 4, session: tmux, editor: .command))
        #expect(DraftScope(profile: p, terminal: 11, session: tmux, editor: .command) == tab)
        #expect(
            DraftScope(profile: p, terminal: 4, session: .init(program: .zellij, session: "lab"), editor: .command)
                != tab)
        #expect(DraftScope(profile: p, terminal: 4, session: tmux, editor: .agent) == nil)
        p.endpoint.fingerprints = []
        #expect(DraftScope(profile: p, terminal: 4, session: tmux, editor: .command) == nil)
    }

    @Test func sealedOnDiskRevisionsAndClaims() async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        let file = folder.appending(path: "messages.v1")
        let key = "test-draft-\(UUID().uuidString)"
        defer {
            try? Vault.delete(key)
            try? FileManager.default.removeItem(at: folder)
        }
        let archive = DraftArchive(folder: folder, keyName: key)
        let scope = try #require(DraftScope(profile: profile(), terminal: 1, session: nil, editor: .command))
        let id = UUID()
        let note = SavedDraft(
            id: id, launch: UUID(), scope: scope,
            date: Date(timeIntervalSince1970: floor(Date.now.timeIntervalSince1970)),
            text: "echo confidential-Şubat")
        // Nothing was kept yet: no key and no file for asking.
        #expect(try await archive.recover(scope).isEmpty)
        let empty = SavedDraft(id: id, launch: UUID(), scope: scope, date: Date(), text: "")
        try await archive.store(empty, revision: 1)
        #expect(!FileManager.default.fileExists(atPath: file.path))
        try await archive.store(note, revision: 2)
        let bytes = try Data(contentsOf: file)
        #expect(bytes.range(of: Data("confidential".utf8)) == nil)
        #expect(try folder.resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup == true)
        let duplicate = DraftArchive(folder: folder, keyName: key)
        #expect(try await duplicate.recover(scope) == [note])
        #expect(try await duplicate.recover(scope, excluding: note.launch).isEmpty)
        let second = UUID()
        #expect(try await archive.claim(note, as: second, revision: 3))
        #expect(try await !archive.claim(note, as: UUID(), revision: 5))
        try await archive.store(note, revision: 4)
        #expect(try await archive.recover(scope).isEmpty)
        #expect(try await archive.recover(scope, excluding: UUID()).map(\.id) == [second])
        try await archive.store(
            SavedDraft(id: second, launch: UUID(), scope: scope, date: Date(), text: ""), revision: 5)
        let late = SavedDraft(id: second, launch: UUID(), scope: scope, date: Date(), text: "late")
        try await archive.store(late, revision: 4)
        #expect(try await archive.recover(scope, excluding: UUID()).isEmpty)
        try await archive.forget(scope.host)
        try await archive.store(late, revision: 6)
        #expect(try await duplicate.recover(scope).isEmpty)
    }

    /// A file that cannot be opened, or a key that is gone, takes nothing
    /// from what is written next.
    @Test func whatCannotBeOpenedGivesWay() async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        let file = folder.appending(path: "messages.v1")
        let key = "test-draft-\(UUID().uuidString)"
        defer {
            try? Vault.delete(key)
            try? FileManager.default.removeItem(at: folder)
        }
        let archive = DraftArchive(folder: folder, keyName: key)
        let scope = try #require(DraftScope(profile: profile(), terminal: 1, session: nil, editor: .command))
        func note(_ text: String) -> SavedDraft {
            SavedDraft(id: UUID(), launch: UUID(), scope: scope, date: Date(), text: text)
        }
        try await archive.store(note("first"), revision: 1)
        var damaged = try Data(contentsOf: file)
        damaged[damaged.count - 1] ^= 1
        try damaged.write(to: file)
        #expect(try await archive.recover(scope).isEmpty)
        try await archive.store(note("second"), revision: 1)
        #expect(try await archive.recover(scope).map(\.text) == ["second"])
        try Vault.delete(key)
        #expect(try await archive.recover(scope).isEmpty)
        try await archive.store(note("third"), revision: 1)
        #expect(try await archive.recover(scope).map(\.text) == ["third"])
    }

    @Test func draftArchiveIsBoundedAndRecoversOnlyVisibleText() async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        let key = "test-draft-\(UUID().uuidString)"
        defer {
            try? Vault.delete(key)
            try? FileManager.default.removeItem(at: folder)
        }
        let archive = DraftArchive(folder: folder, keyName: key)
        let scope = try #require(DraftScope(profile: profile(), terminal: 1, session: nil, editor: .agent))
        for index in 1...34 {
            let note = SavedDraft(id: UUID(), launch: UUID(), scope: scope, date: Date(), text: String(index))
            try await archive.store(note, revision: 1)
        }
        let old = SavedDraft(
            id: UUID(), launch: UUID(), scope: scope, date: Date().addingTimeInterval(-31 * 86400), text: "expired")
        try await archive.store(old, revision: 1)
        let huge = SavedDraft(
            id: UUID(), launch: UUID(), scope: scope, date: Date(), text: String(repeating: "Ö", count: 32769))
        try await archive.store(huge, revision: 1)
        let items = try await archive.recover(scope)
        #expect(items.count == 32 && items.first?.text == "34" && items.last?.text == "3")
        let writer = DraftWriter(archive: archive)
        let draft = AgentDraft()
        let req = AgentDraft.Message(parent: 1, program: "@3", model: "", body: "read sample", edits: true, reply: nil)
        _ = draft.request(for: req)
        let attempt = try #require(draft.last)
        writer.schedule(scope, text: "old value", attempt: nil)
        writer.schedule(scope, text: req.body, attempt: attempt)
        writer.flush()
        for _ in 0..<30 {
            if try await archive.recover(scope, excluding: UUID()).first?.text == req.body {
                break
            }
            try await Task.sleep(for: .milliseconds(20))
        }
        let recovered = try #require(try await archive.recover(scope, excluding: UUID()).first)
        #expect(recovered.attempt == attempt)
        let next = AgentDraft()
        next.editing = true
        next.review(recovered)
        #expect(!next.editing && next.body == req.body && next.files.isEmpty && !next.sending)
        _ = next.request(for: req)
        #expect(next.last == attempt)
        _ = next.request(for: .init(parent: 1, program: "@3", model: "", body: req.body, edits: false, reply: nil))
        #expect(next.last?.key != attempt.key)
    }

    /// The system ends an app that is not in front: what was written is in
    /// its field again, once.
    @Test func wordsOfAnEarlierLaunchComeBackOnce() async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        let key = "test-draft-\(UUID().uuidString)"
        defer {
            try? Vault.delete(key)
            try? FileManager.default.removeItem(at: folder)
        }
        let archive = DraftArchive(folder: folder, keyName: key)
        let scope = try #require(DraftScope(profile: profile(), terminal: 1, session: nil, editor: .command))
        let written = SavedDraft(
            id: UUID(), launch: UUID(), scope: scope,
            date: Date(timeIntervalSince1970: floor(Date.now.timeIntervalSince1970)), text: "make check", open: false)
        try await archive.store(written, revision: 1)
        let writer = DraftWriter(archive: archive)
        #expect(await writer.recover(scope) == written)
        #expect(await writer.recover(scope) == nil)
        // A second window has none of it, and what is sent is gone for good.
        #expect(await DraftWriter(archive: archive).recover(scope) == nil)
        writer.schedule(scope, text: "", attempt: nil)
        try await expectKept([], in: archive, scope)
    }

    private func expectKept(_ texts: [String], in archive: DraftArchive, _ scope: DraftScope) async throws {
        for _ in 0..<50 {
            if try await archive.recover(scope, excluding: UUID()).map(\.text) == texts { break }
            try await Task.sleep(for: .milliseconds(20))
        }
        #expect(try await archive.recover(scope, excluding: UUID()).map(\.text) == texts)
    }

    /// Words begun before the earlier ones were read are kept once, with them.
    @Test func wordsWrittenMeanwhileAreKeptOnce() async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        let key = "test-draft-\(UUID().uuidString)"
        defer {
            try? Vault.delete(key)
            try? FileManager.default.removeItem(at: folder)
        }
        let archive = DraftArchive(folder: folder, keyName: key)
        let scope = try #require(DraftScope(profile: profile(), terminal: 1, session: nil, editor: .command))
        let earlier = SavedDraft(id: UUID(), launch: UUID(), scope: scope, date: Date(), text: "make check")
        try await archive.store(earlier, revision: 1)
        let writer = DraftWriter(archive: archive)
        writer.schedule(scope, text: "git status", attempt: nil, immediate: true)
        try await expectKept(["git status", "make check"], in: archive, scope)
        #expect(await writer.recover(scope)?.text == "make check")
        writer.schedule(scope, text: "git status\nmake check", attempt: nil, immediate: true)
        try await expectKept(["git status\nmake check"], in: archive, scope)
    }

    @Test func wordsThatComeBackReplaceNoneWrittenSince() throws {
        let host = Computer(profile())
        let scope = try #require(DraftScope(profile: host.profile, terminal: 1, session: nil, editor: .command))
        func saved(_ text: String, open: Bool?) -> SavedDraft {
            SavedDraft(id: UUID(), launch: UUID(), scope: scope, date: Date(), text: text, open: open)
        }
        let closed = Terminal(id: 1, host: host)
        closed.take(saved("make check", open: false))
        #expect(closed.draft == "make check" && !closed.composing)
        let open = Terminal(id: 1, host: host)
        open.take(saved("make check", open: true))
        #expect(open.draft == "make check" && open.composing && !open.keyboard)
        let busy = Terminal(id: 1, host: host)
        busy.draft = "git status"
        busy.take(saved("make check", open: false))
        #expect(busy.draft == "git status\nmake check" && busy.composing)
    }

    /// Words begun before an answer or a question wait for a yes, and then go.
    @Test func wordsBegunBeforeAnAnswerWaitForAYes() {
        let draft = AgentDraft()
        draft.target = 4
        draft.text = "and the tests?"
        draft.bindQuestion(nil, following: "first")
        #expect(!draft.hasMoved(from: nil, following: "first"))
        #expect(draft.hasMoved(from: nil, following: "second"))
        draft.bindQuestion(nil, following: "second")
        #expect(draft.hasMoved(from: nil, following: "second"))
        draft.moveHere(nil, following: "second")
        #expect(!draft.hasMoved(from: nil, following: "second"))
    }
}
