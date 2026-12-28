import CryptoKit
import Foundation

/// The pages seen in a conversation's answers, each sealed as its words are, and how high each of them was:
/// so they stand there at once, and while its computer is away.
extension KeptChats {
    /// So much of its pages is kept with one of them: what was not drawn anew for longest goes first.
    static let pages = 32 << 20

    nonisolated private func pages(of chat: String, on host: UUID) -> URL {
        place(chat, on: host).appending(path: "pages", directoryHint: .isDirectory)
    }

    /// None where it is not kept, or cannot be read any more: that goes without a word.
    func page(_ file: String, of chat: String, on host: UUID) -> VisualPage.Drawn? {
        opened(pages(of: chat, on: host).appending(path: Self.name(file)), as: chat + "\n" + file, on: host)
    }

    func keep(_ page: VisualPage.Drawn, of file: String, in chat: String, on host: UUID) {
        let own = pages(of: chat, on: host), place = own.appending(path: Self.name(file))
        seal(page, in: place, as: chat + "\n" + file, on: host)
        var room = Self.pages
        for one in Self.inside(own).map({ (file: $0, holds: Self.size($0)) }).sorted(by: { $0.holds.at > $1.holds.at }) {
            room -= one.holds.bytes
            if room < 0 { try? FileManager.default.removeItem(at: one.file) }
        }
        grows(by: Self.size(place).bytes)
    }

    func heights(of chat: String, on host: UUID) -> [String: VisualHeights] {
        opened(place(chat, on: host).appending(path: "heights"), as: chat + "\nheights", on: host) ?? [:]
    }

    func keep(_ heights: [String: VisualHeights], in chat: String, on host: UUID) {
        seal(heights, in: place(chat, on: host).appending(path: "heights"), as: chat + "\nheights", on: host)
    }

    private func opened<Kept: Decodable>(_ file: URL, as name: String, on host: UUID) -> Kept? {
        guard !forgotten.contains(host), let key = try? seal(), let bytes = try? Data(contentsOf: file) else { return nil }
        guard let sealed = try? AES.GCM.SealedBox(combined: bytes),
            let plain = try? AES.GCM.open(sealed, using: key, authenticating: Data(name.utf8)),
            let kept = try? JSONDecoder().decode(Kept.self, from: plain)
        else {
            try? FileManager.default.removeItem(at: file)
            return nil
        }
        return kept
    }

    private func seal(_ kept: some Encodable, in file: URL, as name: String, on host: UUID) {
        guard !forgotten.contains(host), let key = try? seal(making: true), let plain = try? JSONEncoder().encode(kept),
            let sealed = try? AES.GCM.seal(plain, using: key, authenticating: Data(name.utf8)).combined
        else { return }
        do {
            try make(file.deletingLastPathComponent())
            try sealed.write(to: file, options: [.atomic, .completeFileProtection])
        } catch {}
    }

    nonisolated private static func size(_ file: URL) -> (bytes: Int, at: Date) {
        let facts = try? file.resourceValues(forKeys: [.fileSizeKey, .contentModificationDateKey])
        return (facts?.fileSize ?? 0, facts?.contentModificationDate ?? .distantPast)
    }
}
