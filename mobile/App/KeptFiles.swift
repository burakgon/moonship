import Foundation

/// A picture or file chosen for words that are not sent yet, as it is named
/// beside them while the app is closed.
struct KeptFile: Codable, Equatable {
    let id: UUID
    let name: String

    init(_ file: Attachment) {
        id = file.id
        name = file.name
    }

    /// What a field says of those that are not on this device any more.
    static func gone(_ files: [KeptFile]) -> String {
        files.count == 1
            ? String(localized: "“\(files[0].name)” is no longer on this device. Choose it again.")
            : String(localized: "\(files.count) files are no longer on this device. Choose them again.")
    }
}

/// What is in the pictures and files chosen for words that are not sent yet,
/// each in a file of its own for as long as the words name it: protected as
/// those are, and in no backup.
@MainActor enum KeptFiles {
    /// The most that is kept for one message, and for all: then the oldest go.
    static var most = 128 << 20
    nonisolated static let room = 512 << 20
    nonisolated static let folder =
        URL.applicationSupportDirectory.appending(path: "ChosenFiles", directoryHint: .isDirectory)
    /// Those of this run, by the words they go with; and those of them that
    /// are in the folder.
    private static var held = [String: [UUID: Attachment]](), written = Set<UUID>()
    private static var due = false

    nonisolated private static func file(_ id: UUID) -> URL { folder.appending(path: id.uuidString) }

    /// The files that go with `words` now, a list for each message. What
    /// goes with none any more is taken away.
    static func hold(_ messages: [[Attachment]], for words: String) {
        var now = [UUID: Attachment]()
        for files in messages {
            var size = 0
            for file in files where size + file.bytes.count <= most {
                size += file.bytes.count
                now[file.id] = file
            }
        }
        guard now.keys != held[words, default: [:]].keys else { return }
        held[words] = now.isEmpty ? nil : now
        // Words on their way from one place to the next are in neither for a moment.
        guard !due else { return }
        due = true
        Task { settle() }
    }

    static func settle() {
        guard due else { return }
        due = false
        let all = held.values.reduce(into: [UUID: Attachment]()) { $0.merge($1) { one, _ in one } }
        let new = all.values.filter { !written.contains($0.id) }
        let gone = written.subtracting(all.keys)
        written = Set(all.keys)
        ChatOutbox.disk.async {
            for id in gone { try? FileManager.default.removeItem(at: file(id)) }
            guard !new.isEmpty else { return }
            var root = folder
            var values = URLResourceValues()
            try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
            values.isExcludedFromBackup = true
            try? root.setResourceValues(values)
            for one in new {
                try? one.bytes.write(
                    to: file(one.id), options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
            }
            makeRoom(room, in: folder)
        }
    }

    nonisolated static func makeRoom(_ room: Int, in folder: URL) {
        let keys: Set<URLResourceKey> = [.fileSizeKey, .contentModificationDateKey]
        let all = try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: Array(keys))
        let files = (all ?? []).map { ($0, try? $0.resourceValues(forKeys: keys)) }
            .sorted { $0.1?.contentModificationDate ?? .distantPast < $1.1?.contentModificationDate ?? .distantPast }
        var size = files.reduce(0) { $0 + ($1.1?.fileSize ?? 0) }
        for (file, values) in files where size > room {
            try? FileManager.default.removeItem(at: file)
            size -= values?.fileSize ?? 0
        }
    }

    /// Those kept for `words` before the app was closed, and those that are
    /// not on this device any more. What is in them is read as it is needed.
    static func read(_ kept: [KeptFile], for words: String) -> (there: [Attachment], missing: [KeptFile]) {
        guard !kept.isEmpty else { return ([], []) }
        settle()
        ChatOutbox.disk.sync {}
        var there = [Attachment]()
        var missing = [KeptFile]()
        for one in kept {
            if let bytes = try? Data(contentsOf: file(one.id), options: .mappedIfSafe) {
                there.append(Attachment(id: one.id, bytes: bytes, name: one.name))
            } else {
                missing.append(one)
            }
        }
        for one in there { held[words, default: [:]][one.id] = one }
        written.formUnion(there.map(\.id))
        return (there, missing)
    }

    /// Once the app has opened: what no words name goes, where it ended
    /// before that was taken away.
    static func sweep() {
        let kept = UserDefaults.standard.dictionaryRepresentation()
        let words =
            kept.filter { $0.key.hasPrefix(ChatWriting.files) }.values.compactMap { $0 as? Data }
            + (kept[StartDraft.key] as? [String: Data] ?? [:]).values
        let named = words.map { String(decoding: $0, as: UTF8.self) }
        ChatOutbox.disk.async {
            let all = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
            for file in all where !named.contains(where: { $0.contains(file.lastPathComponent) }) {
                try? FileManager.default.removeItem(at: file)
            }
        }
    }
}
