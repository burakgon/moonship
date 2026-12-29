import CryptoKit
import Foundation
import MoonshipBridge

/// The last of each conversation that was open on this device: it stands there at once, also after a restart
/// and while its computer is away. Each has a folder of its own, by its computer and by what names it, with
/// its words, sealed as those are that were not sent (`DraftArchive`), and the pictures and the pages seen in
/// it (`KeptPages.swift`). All of it is readable only while the device is unlocked, is in no backup, and goes
/// with the computer.
actor KeptChats {
    static let shared = KeptChats(folder: home)
    /// So many of one computer: what was not looked at for longest goes first.
    static let chats = 60
    /// So much of its pictures is kept with one of them; and after so much more of any it is looked how much all is.
    static let pictures = 64 << 20, seldom = 8 << 20

    private let folder: URL
    private let keyName: String
    /// So much of all is kept.
    private let room: Int
    private var key: SymmetricKey?
    private(set) var forgotten = Set<UUID>()
    /// How much came to the pictures and the pages since it was looked how much there is of all.
    private var came = 0

    init(folder: URL, keyName: String = "chats-key.v1", room: Int = 384 << 20) {
        (self.folder, self.keyName, self.room) = (folder, keyName, room)
    }

    nonisolated private static var home: URL {
        if DraftArchive.forgets {
            return .temporaryDirectory.appending(path: "Chats-\(DraftArchive.launch)", directoryHint: .isDirectory)
        }
        return .applicationSupportDirectory.appending(path: "Chats", directoryHint: .isDirectory)
    }

    nonisolated static func name(_ chat: String) -> String {
        SHA256.hash(data: Data(chat.utf8)).prefix(16).map { String(format: "%02x", $0) }.joined()
    }

    nonisolated func place(_ chat: String, on host: UUID) -> URL {
        folder.appending(path: host.uuidString, directoryHint: .isDirectory)
            .appending(path: Self.name(chat), directoryHint: .isDirectory)
    }

    func seal(making: Bool = false) throws -> SymmetricKey? {
        if key == nil { key = try Vault.seal(keyName, making: making) }
        return key
    }

    /// Whether something is kept, so that nobody waits for what is not there.
    nonisolated func holds(_ chat: String, on host: UUID) -> Bool {
        FileManager.default.fileExists(atPath: place(chat, on: host).appending(path: "said").path)
    }

    /// None where nothing is kept, or it cannot be read any more: that goes without a word.
    func read(_ chat: String, on host: UUID) -> ChatKept? {
        let file = place(chat, on: host).appending(path: "said")
        guard !forgotten.contains(host), let key = try? seal(), let bytes = try? Data(contentsOf: file) else { return nil }
        guard let sealed = try? AES.GCM.SealedBox(combined: bytes),
            let plain = try? AES.GCM.open(sealed, using: key, authenticating: Data(chat.utf8)), let kept = ChatKept(plain)
        else {
            try? FileManager.default.removeItem(at: file)
            return nil
        }
        // It was looked at again since, and was still the same (`stands`).
        let looked = (try? file.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
        return kept.known(until: looked ?? kept.at)
    }

    @discardableResult func keep(_ kept: ChatKept, of chat: String, on host: UUID) -> Bool {
        guard !forgotten.contains(host), let key = try? seal(making: true) else { return false }
        // What was kept of it before says itself how old it is: it stays where this has no room.
        guard let plain = kept.written() else { return false }
        let place = place(chat, on: host)
        do {
            // Its pictures and its pages may have been there before its words.
            let isNew = !holds(chat, on: host)
            if isNew { try make(place) }
            guard let sealed = try AES.GCM.seal(plain, using: key, authenticating: Data(chat.utf8)).combined else {
                return false
            }
            try sealed.write(to: place.appending(path: "said"), options: [.atomic, .completeFileProtection])
            if isNew { tidy() }
            return true
        } catch { return false }
    }

    /// Nothing changed in it since it was written: so much is known now, too.
    func stands(_ chat: String, on host: UUID, at date: Date) {
        let file = place(chat, on: host).appending(path: "said")
        try? FileManager.default.setAttributes([.modificationDate: date], ofItemAtPath: file.path)
    }

    func make(_ place: URL) throws {
        try FileManager.default.createDirectory(
            at: place, withIntermediateDirectories: true, attributes: [.protectionKey: FileProtectionType.complete])
        var (root, values) = (folder, URLResourceValues())
        values.isExcludedFromBackup = true
        try root.setResourceValues(values)
    }

    // MARK: The pictures seen in it

    nonisolated private func place(_ picture: String, of chat: String, on host: UUID) -> URL {
        place(chat, on: host).appending(path: "pictures", directoryHint: .isDirectory)
            .appending(path: Self.name(picture), directoryHint: .isDirectory)
    }

    /// The file of one that is kept.
    nonisolated func file(of picture: String, in chat: String, on host: UUID) -> URL? {
        Self.inside(place(picture, of: chat, on: host)).first
    }

    /// Keeps one that came whole, under the name it has.
    func keep(_ file: URL, of picture: String, in chat: String, on host: UUID) {
        let files = FileManager.default, own = place(picture, of: chat, on: host)
        guard !forgotten.contains(host), !files.fileExists(atPath: own.path) else { return }
        do {
            try make(own)
            let copy = own.appending(path: file.lastPathComponent)
            try files.copyItem(at: file, to: copy)
            try files.setAttributes([.protectionKey: FileProtectionType.complete], ofItemAtPath: copy.path)
        } catch { try? files.removeItem(at: own) }
        var room = Self.pictures
        let all = Self.inside(own.deletingLastPathComponent()).map { (place: $0, holds: Self.holds($0)) }
        for one in all.sorted(by: { $0.holds.at > $1.holds.at }) {
            room -= one.holds.bytes
            if room < 0 { try? files.removeItem(at: one.place) }
        }
        grows(by: Self.holds(own).bytes)
    }

    /// So much more is kept: now and then it is looked how much that is of all.
    func grows(by bytes: Int) {
        came += bytes
        if came > min(Self.seldom, room / 8) { tidy() }
    }

    func forget(_ host: UUID) throws {
        forgotten.insert(host)
        let place = folder.appending(path: host.uuidString)
        if FileManager.default.fileExists(atPath: place.path) { try FileManager.default.removeItem(at: place) }
    }

    /// How much of them is on this device.
    nonisolated func size() -> Int { Self.holds(folder).bytes }

    /// All of it goes: each chat comes whole from its computer as it is opened next. Words that were not sent
    /// are kept elsewhere, and stay.
    func clear() throws {
        for host in Self.inside(folder) { try FileManager.default.removeItem(at: host) }
        came = 0
    }

    /// Nothing is kept without end.
    func tidy() {
        came = 0
        var all = [(place: URL, holds: (bytes: Int, at: Date))]()
        for host in Self.inside(folder) {
            let chats = Self.inside(host).map { (place: $0, holds: Self.holds($0)) }.sorted { $0.holds.at > $1.holds.at }
            all += chats.prefix(Self.chats)
            for one in chats.dropFirst(Self.chats) { try? FileManager.default.removeItem(at: one.place) }
        }
        var room = room
        for one in all.sorted(by: { $0.holds.at > $1.holds.at }) {
            room -= one.holds.bytes
            if room < 0 { try? FileManager.default.removeItem(at: one.place) }
        }
    }

    nonisolated static func inside(_ url: URL) -> [URL] {
        (try? FileManager.default.contentsOfDirectory(at: url, includingPropertiesForKeys: nil)) ?? []
    }

    /// How much lies under a folder, and when the newest of it was written.
    nonisolated static func holds(_ url: URL) -> (bytes: Int, at: Date) {
        let keys: Set<URLResourceKey> = [.fileSizeKey, .contentModificationDateKey, .isRegularFileKey]
        var (bytes, at) = (0, Date.distantPast)
        for case let file as URL in FileManager.default.enumerator(at: url, includingPropertiesForKeys: Array(keys)) ?? .init() {
            guard let facts = try? file.resourceValues(forKeys: keys), facts.isRegularFile == true else { continue }
            bytes += facts.fileSize ?? 0
            at = max(at, facts.contentModificationDate ?? .distantPast)
        }
        return (bytes, at)
    }
}
