import CryptoKit
import Foundation
import MoonshipBridge

/// Terminal numbers are scoped to their Keeper. A raw interactive shell
/// has no stable identity. Never restore anything by host name alone.
struct DraftScope: Codable, Equatable, Sendable {
    enum Editor: String, Codable, Sendable { case command, agent }
    let host: UUID
    let editor: Editor
    let binding: Data

    init?(profile: Profile, terminal: TerminalID, session: ShellLayout.Target?, editor: Editor) {
        guard !profile.endpoint.fingerprints.isEmpty || profile.activeDirect != nil else { return nil }
        host = profile.id
        self.editor = editor
        var fields = [host.uuidString, profile.endpoint.user, editor.rawValue]
        if profile.mode == .moonship {
            guard let device = profile.installation, let keeper = profile.keeper,
                device.count == 16, keeper.count == 12
            else { return nil }
            fields += [device.base64EncodedString(), keeper.base64EncodedString(), String(terminal)]
        } else {
            guard editor == .command, let session, let program = session.program,
                Multiplexer.valid(session.session)
            else { return nil }
            fields += [program.rawValue, session.session] + profile.endpoint.fingerprints.sorted()
        }
        binding = Data(SHA256.hash(data: Data(fields.joined(separator: "\u{0}").utf8)))
    }
}

struct SavedDraft: Codable, Identifiable, Sendable, Equatable {
    let id: UUID
    let launch: UUID
    let scope: DraftScope
    let date: Date
    // Only explicit composer text and visible, already quoted file paths.
    // Never capture a live screen, typed shell input or a login field.
    let text: String
    var attempt: AgentDraft.Attempt?
}

/// The key is small, device-bound and accessible only while unlocked.
/// The ciphertext is an atomic, protected file excluded from backups.
/// No filesystem or Keychain calls take place on the UI executor.
actor DraftArchive {
    nonisolated static let shared = DraftArchive()
    nonisolated static let launch = UUID()
    nonisolated static let byteLimit = 64 * 1024
    private let file: URL
    private let keyName: String
    private var revisions = [UUID: UInt64]()
    private var forgotten = Set<UUID>()
    private struct Key: Codable {
        let id: UUID
        let material: Data
    }

    init(
        folder: URL = .applicationSupportDirectory.appending(path: "LocalDrafts", directoryHint: .isDirectory),
        keyName: String = "draft-key.v1"
    ) {
        self.file = folder.appending(path: "messages.v1")
        self.keyName = keyName
    }

    func enable() throws -> UUID {
        try disable()
        let key = SymmetricKey(size: .bits256)
        let record = Key(id: UUID(), material: key.withUnsafeBytes { Data($0) })
        try Vault.save(record, keyName)
        return record.id
    }

    func disable() throws {
        try Vault.delete(keyName)
        revisions = [:]
        forgotten.removeAll()
        if FileManager.default.fileExists(atPath: file.path) { try FileManager.default.removeItem(at: file) }
    }

    private func key(_ generation: UUID) throws -> SymmetricKey? {
        guard let record = try Vault.read(Key.self, keyName), record.id == generation, record.material.count == 32
        else { return nil }
        return SymmetricKey(data: record.material)
    }

    private func read(_ key: SymmetricKey) throws -> [SavedDraft] {
        guard FileManager.default.fileExists(atPath: file.path) else { return [] }
        let size = try file.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0
        guard size <= 8 << 20 else { throw BridgeFailure.overflow }
        let sealed = try AES.GCM.SealedBox(combined: Data(contentsOf: file))
        let bytes = try AES.GCM.open(sealed, using: key, authenticating: Data(keyName.utf8))
        return try JSONDecoder().decode([SavedDraft].self, from: bytes)
    }

    private func write(_ notes: [SavedDraft], _ key: SymmetricKey) throws {
        var folder = file.deletingLastPathComponent()
        try FileManager.default.createDirectory(
            at: folder, withIntermediateDirectories: true,
            attributes: [.protectionKey: FileProtectionType.complete])
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try folder.setResourceValues(values)
        let encoded = try JSONEncoder().encode(Array(notes.prefix(32)))
        guard encoded.count <= 8 << 20,
            let sealed = try AES.GCM.seal(encoded, using: key, authenticating: Data(keyName.utf8)).combined
        else { throw BridgeFailure.overflow }
        try sealed.write(to: file, options: [.atomic, .completeFileProtection])
    }

    private func fresh(_ item: SavedDraft) -> Bool {
        item.date >= Date().addingTimeInterval(-7 * 86400) && item.text.utf8.count <= Self.byteLimit
    }

    func recover(_ scope: DraftScope, generation: UUID, excluding launch: UUID = DraftArchive.launch) throws
        -> [SavedDraft]
    {
        guard !forgotten.contains(scope.host), let key = try key(generation) else { return [] }
        let saved = try read(key)
        let available = saved.filter(fresh)
        if available.count != saved.count { try write(available, key) }
        return available.filter { $0.scope == scope && $0.launch != launch }
    }

    func store(_ note: SavedDraft, generation: UUID, revision: UInt64) throws {
        guard revision > (revisions[note.id] ?? 0), !forgotten.contains(note.scope.host),
            let key = try key(generation)
        else { return }
        var saved = try read(key).filter { $0.id != note.id && fresh($0) }
        if !note.text.isEmpty && fresh(note) { saved.insert(note, at: 0) }
        try write(saved, key)
        revisions[note.id] = revision
    }

    func remove(id: UUID, generation: UUID) throws {
        guard let key = try key(generation) else { return }
        let kept = try read(key).filter { $0.id != id && fresh($0) }
        try write(kept, key)
        revisions[id] = .max
    }

    /// Move a previous launch's draft to the current window atomically.
    /// A second window cannot claim another copy from a stale review sheet.
    func claim(_ previous: SavedDraft, as id: UUID, generation: UUID, revision: UInt64) throws -> Bool {
        guard !forgotten.contains(previous.scope.host), previous.launch != Self.launch,
            revision > (revisions[id] ?? 0), let key = try key(generation)
        else { return false }
        let notes = try read(key).filter(fresh)
        guard notes.contains(previous), !notes.contains(where: { $0.id == id }) else { return false }
        let copy = SavedDraft(
            id: id, launch: Self.launch, scope: previous.scope, date: Date(), text: previous.text,
            attempt: previous.attempt)
        try write([copy] + notes.filter { $0.id != previous.id }, key)
        revisions[id] = revision
        revisions[previous.id] = .max
        return true
    }

    func forget(_ computer: UUID, generation: UUID) throws {
        guard let key = try key(generation) else { return }
        forgotten.insert(computer)
        try write(try read(key).filter { $0.scope.host != computer && fresh($0) }, key)
    }
}
