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
        let generation = try await archive.enable()
        let scope = try #require(DraftScope(profile: profile(), terminal: 1, session: nil, editor: .command))
        let id = UUID()
        let note = SavedDraft(
            id: id, launch: UUID(), scope: scope,
            date: Date(timeIntervalSince1970: floor(Date.now.timeIntervalSince1970)),
            text: "echo confidential-Şubat")
        try await archive.store(note, generation: generation, revision: 2)
        let bytes = try Data(contentsOf: file)
        #expect(bytes.range(of: Data("confidential".utf8)) == nil)
        #expect(try folder.resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup == true)
        let duplicate = DraftArchive(folder: folder, keyName: key)
        #expect(try await duplicate.recover(scope, generation: generation) == [note])
        #expect(try await duplicate.recover(scope, generation: generation, excluding: note.launch).isEmpty)
        let second = UUID()
        #expect(try await archive.claim(note, as: second, generation: generation, revision: 3))
        #expect(try await !archive.claim(note, as: UUID(), generation: generation, revision: 5))
        try await archive.store(note, generation: generation, revision: 4)
        #expect(try await archive.recover(scope, generation: generation).isEmpty)
        #expect(try await archive.recover(scope, generation: generation, excluding: UUID()).map(\.id) == [second])
        let empty = SavedDraft(id: second, launch: UUID(), scope: scope, date: Date(), text: "")
        try await archive.store(empty, generation: generation, revision: 5)
        let late = SavedDraft(id: second, launch: UUID(), scope: scope, date: Date(), text: "late")
        try await archive.store(late, generation: generation, revision: 4)
        #expect(try await archive.recover(scope, generation: generation, excluding: UUID()).isEmpty)
        try await archive.forget(scope.host, generation: generation)
        try await archive.store(late, generation: generation, revision: 6)
        #expect(try await duplicate.recover(scope, generation: generation).isEmpty)
        try await archive.disable()
        #expect(!FileManager.default.fileExists(atPath: file.path))
        let next = try await archive.enable()
        #expect(next != generation)
        try await duplicate.store(note, generation: generation, revision: 100)
        #expect(!FileManager.default.fileExists(atPath: file.path))
        try await archive.store(late, generation: next, revision: 1)
        var tampered = try Data(contentsOf: file)
        tampered[tampered.count - 1] ^= 1
        try tampered.write(to: file)
        await #expect(throws: (any Error).self) { try await archive.recover(scope, generation: next) }
    }

    @Test func draftArchiveIsBoundedAndRecoversOnlyVisibleText() async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        let key = "test-draft-\(UUID().uuidString)"
        defer {
            try? Vault.delete(key)
            try? FileManager.default.removeItem(at: folder)
        }
        let archive = DraftArchive(folder: folder, keyName: key)
        let generation = try await archive.enable()
        let scope = try #require(DraftScope(profile: profile(), terminal: 1, session: nil, editor: .agent))
        for index in 1...34 {
            let note = SavedDraft(id: UUID(), launch: UUID(), scope: scope, date: Date(), text: String(index))
            try await archive.store(note, generation: generation, revision: 1)
        }
        let old = SavedDraft(
            id: UUID(), launch: UUID(), scope: scope, date: Date().addingTimeInterval(-8 * 86400), text: "expired")
        try await archive.store(old, generation: generation, revision: 1)
        let huge = SavedDraft(
            id: UUID(), launch: UUID(), scope: scope, date: Date(), text: String(repeating: "Ö", count: 32769))
        try await archive.store(huge, generation: generation, revision: 1)
        let items = try await archive.recover(scope, generation: generation)
        #expect(items.count == 32 && items.first?.text == "34" && items.last?.text == "3")
        let writer = DraftWriter(archive: archive)
        let draft = AgentDraft()
        let req = AgentDraft.Message(parent: 1, program: "@3", model: "", body: "read sample", edits: true, reply: nil)
        _ = draft.request(for: req)
        let attempt = try #require(draft.last)
        writer.schedule(scope, generation: generation, text: "old value", attempt: nil)
        writer.schedule(scope, generation: generation, text: req.body, attempt: attempt)
        writer.flush()
        for _ in 0..<30 {
            if try await archive.recover(scope, generation: generation, excluding: UUID()).first?.text == req.body {
                break
            }
            try await Task.sleep(for: .milliseconds(20))
        }
        let recovered = try #require(try await archive.recover(scope, generation: generation, excluding: UUID()).first)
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
}
