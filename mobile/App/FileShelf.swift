import CryptoKit
import Foundation
import MoonshipBridge
import Observation

/// Whose file a draft is of: the computer as it was verified. Its name and
/// its address alone bring no draft back.
struct FileOwner: Codable, Sendable, Equatable {
    let computer: UUID
    let user: String
    let device: Data?
    let keys: [String]

    init?(_ profile: Profile) {
        computer = profile.id
        user = profile.draftAccount ?? profile.endpoint.user
        device = profile.installation
        keys = profile.endpoint.fingerprints
        guard device != nil || !keys.isEmpty else { return nil }
    }

    func matches(_ profile: Profile) -> Bool {
        computer == profile.id && user == profile.draftAccount ?? profile.endpoint.user
            && (device != nil && device == profile.installation
                || !Set(keys).isDisjoint(with: profile.endpoint.fingerprints))
    }
}

/// A draft as it is kept on this device: what was written, and the text it
/// began from, so that it opens and is compared with no computer in reach.
struct KeptDraft: Codable, Sendable, Equatable {
    let id: UUID
    let owner: FileOwner
    let root: String
    let path: String
    /// Nothing for a file that is not on the computer yet.
    let base: String?
    let revision: Data
    let text: String
    let caret: Int
    let date: Date
}

/// Drafts of files, each sealed in a file of its own under a key only this
/// device has, and out of its backups. What was typed may be the only copy:
/// nothing here goes by itself. A draft leaves when it is saved or deleted,
/// or with its computer. No file and no Keychain call is made on the main
/// thread.
actor FileArchive {
    nonisolated static let shared = FileArchive()

    private struct Key: Codable { let material: Data }
    private let folder: URL
    private let keyName: String
    private var opened: SymmetricKey?
    private var revisions = [UUID: UInt64]()
    private var forgotten = Set<UUID>()

    init(
        folder: URL = .applicationSupportDirectory.appending(path: "FileDrafts", directoryHint: .isDirectory),
        keyName: String = "file-draft-key.v1"
    ) {
        self.folder = folder
        self.keyName = keyName
    }

    private func key(making: Bool) throws -> SymmetricKey? {
        if let opened { return opened }
        if let saved = try Vault.read(Key.self, keyName), saved.material.count == 32 {
            opened = SymmetricKey(data: saved.material)
        } else if making {
            let new = SymmetricKey(size: .bits256)
            try Vault.save(Key(material: new.withUnsafeBytes { Data($0) }), keyName)
            opened = new
        }
        return opened
    }

    private func place(_ computer: UUID) -> URL {
        folder.appending(component: computer.uuidString, directoryHint: .isDirectory)
    }

    private func file(_ id: UUID, of computer: UUID) -> URL {
        place(computer).appending(component: id.uuidString + ".draft")
    }

    /// A computer's drafts, the last written first. One that cannot be
    /// opened stays where it is, and holds none of the others back.
    func drafts(of computer: UUID) throws -> [KeptDraft] {
        let place = place(computer)
        guard FileManager.default.fileExists(atPath: place.path) else { return [] }
        let files = try FileManager.default.contentsOfDirectory(at: place, includingPropertiesForKeys: nil)
            .filter { $0.pathExtension == "draft" }
        guard !files.isEmpty, let key = try key(making: false) else { return [] }
        return try files.compactMap { file -> KeptDraft? in
            let sealed = try Data(contentsOf: file)
            guard let box = try? AES.GCM.SealedBox(combined: sealed),
                let bytes = try? AES.GCM.open(box, using: key, authenticating: Data(file.lastPathComponent.utf8)),
                let draft = try? JSONDecoder().decode(KeptDraft.self, from: bytes),
                draft.owner.computer == computer, draft.id.uuidString + ".draft" == file.lastPathComponent
            else { return nil }
            return draft
        }
        .sorted { $0.date > $1.date }
    }

    /// `revision` grows with every change: one that comes late changes nothing.
    func store(_ draft: KeptDraft, revision: UInt64) throws {
        let computer = draft.owner.computer
        guard revision > revisions[draft.id] ?? 0, !forgotten.contains(computer) else { return }
        revisions[draft.id] = revision
        guard let key = try key(making: true) else { return }
        let manager = FileManager.default
        try manager.createDirectory(
            at: place(computer), withIntermediateDirectories: true,
            attributes: [.protectionKey: FileProtectionType.complete])
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        var root = folder
        try root.setResourceValues(values)
        let file = file(draft.id, of: computer)
        guard
            let sealed = try AES.GCM.seal(
                JSONEncoder().encode(draft), using: key, authenticating: Data(file.lastPathComponent.utf8)
            ).combined
        else { throw BridgeFailure.malformed }
        try sealed.write(to: file, options: [.atomic, .completeFileProtection])
    }

    func remove(_ id: UUID, of computer: UUID, revision: UInt64) throws {
        guard revision > revisions[id] ?? 0 else { return }
        revisions[id] = revision
        let file = file(id, of: computer)
        if FileManager.default.fileExists(atPath: file.path) { try FileManager.default.removeItem(at: file) }
    }

    /// The computer was removed, its drafts with it.
    func forget(_ computer: UUID) throws {
        forgotten.insert(computer)
        let place = place(computer)
        if FileManager.default.fileExists(atPath: place.path) { try FileManager.default.removeItem(at: place) }
    }
}

/// A computer's files that are being written on this device: one draft for
/// a file, whichever tab or window it was opened in. It outlives the page,
/// the tab, the connection and the app.
@MainActor @Observable
final class FileShelf {
    private static var shelves = [UUID: FileShelf]()

    static func of(_ host: Computer) -> FileShelf {
        if let shelf = shelves[host.id] { return shelf }
        let shelf = FileShelf(host.id)
        shelves[host.id] = shelf
        return shelf
    }

    /// The computer was removed: its drafts go with it.
    static func forget(_ computer: UUID) async throws {
        shelves.removeValue(forKey: computer)?.empty()
        try await FileArchive.shared.forget(computer)
    }

    /// The last written first.
    private(set) var drafts = [ProjectDraft]()
    /// Why what is written is only in memory now, where it is.
    private(set) var issue: String?
    @ObservationIgnored private let computer: UUID
    @ObservationIgnored private let archive: FileArchive
    @ObservationIgnored private var owner: FileOwner?
    @ObservationIgnored private var reading: Task<Void, Error>?
    @ObservationIgnored private var waits = [UUID: Task<Void, Never>]()
    /// Those this device could not keep the last time: they are tried again.
    @ObservationIgnored private var unkept = Set<UUID>()
    @ObservationIgnored private var revision: UInt64 = 0
    /// The files open now, written in or not.
    private struct Live { weak var draft: ProjectDraft? }
    @ObservationIgnored private var live = [Live]()

    init(_ computer: UUID, archive: FileArchive = .shared) {
        self.computer = computer
        self.archive = archive
    }

    /// Brings back what was kept before the app was last closed, once.
    /// What cannot be read now, as on a locked device, is read the next time.
    func open(for profile: Profile) async {
        owner = FileOwner(profile) ?? owner
        guard owner != nil else { return }
        let reading =
            reading
            ?? Task { [archive, computer] in
                let kept = try await archive.drafts(of: computer)
                for draft in kept where draft.owner.matches(profile) && !drafts.contains(where: { $0.id == draft.id }) {
                    let draft = ProjectDraft(draft)
                    draft.shelf = self
                    drafts.append(draft)
                }
                drafts.sort { $0.written > $1.written }
            }
        self.reading = reading
        do { try await reading.value } catch { self.reading = nil }
    }

    /// The file at a whole path, where it is being written or is open now.
    func draft(at whole: String) -> ProjectDraft? {
        drafts.first { SourceFile.same($0.whole, whole) }
            ?? live.lazy.compactMap(\.draft).first { SourceFile.same($0.whole, whole) }
    }

    /// The one draft of a file that was just read: the one open already, in
    /// another tab or window, which takes in what was read; else this one.
    func one(_ draft: ProjectDraft) -> ProjectDraft {
        if let there = self.draft(at: draft.whole) {
            if !draft.file.isNew, !there.saving { there.meet(draft.file) }
            return there
        }
        draft.shelf = self
        live.removeAll { $0.draft == nil }
        live.append(Live(draft: draft))
        return draft
    }

    /// The drafts of files in a folder, and in those under it.
    func drafts(under folder: String) -> [ProjectDraft] {
        let folder = folder.hasSuffix("/") ? folder : folder + "/"
        return drafts.filter { $0.whole.utf8.starts(with: folder.utf8) }
    }

    /// Every change of a draft comes here: it is kept within a moment, also
    /// while the typing goes on, and goes once nothing of it differs from
    /// the computer's file.
    func note(_ draft: ProjectDraft) {
        guard draft.changed else { return drop(draft) }
        if drafts.first !== draft {
            drafts.removeAll { $0 === draft }
            drafts.insert(draft, at: 0)
        }
        guard waits[draft.id] == nil else { return }
        waits[draft.id] = Task { [weak self, weak draft] in
            do { try await Task.sleep(for: .milliseconds(500)) } catch { return }
            guard let self, let draft else { return }
            waits[draft.id] = nil
            keep(draft)
        }
    }

    /// It was saved, or deleted: nothing of it stays here.
    func drop(_ draft: ProjectDraft) {
        waits.removeValue(forKey: draft.id)?.cancel()
        guard drafts.contains(where: { $0 === draft }) else { return }
        drafts.removeAll { $0 === draft }
        revision += 1
        run(draft.id) { [archive, computer, revision, id = draft.id] in
            try await archive.remove(id, of: computer, revision: revision)
        }
    }

    /// Keeps at once what still waits for its pause: the page is left, or
    /// the app.
    func flush() {
        let late = drafts.filter { waits[$0.id] != nil || unkept.contains($0.id) }
        for wait in waits.values { wait.cancel() }
        waits.removeAll()
        for draft in late { keep(draft) }
    }

    private func keep(_ draft: ProjectDraft) {
        guard let owner else { return }
        let kept = draft.kept(for: owner)
        revision += 1
        run(draft.id) { [archive, revision] in try await archive.store(kept, revision: revision) }
    }

    private func run(_ id: UUID, _ work: @escaping @Sendable () async throws -> Void) {
        Task {
            do {
                try await work()
                unkept.remove(id)
            } catch {
                unkept.insert(id)
            }
            issue = unkept.isEmpty ? nil : String(localized: "Draft couldn’t be saved on this device.")
        }
    }

    private func empty() {
        for wait in waits.values { wait.cancel() }
        waits.removeAll()
        for draft in drafts { draft.shelf = nil }
        drafts.removeAll()
    }
}
