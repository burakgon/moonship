import Foundation

/// Something that was shared into Moonship from another app: words, a link, files. The sheet leaves it here, whole,
/// and the app puts it into the field it was meant for. It is never sent by itself.
struct SystemIntake: Codable, Equatable, Identifiable, Sendable {
    enum Target: Codable, Equatable, Sendable {
        case newWork
        /// The conversation, and the token that leads to it.
        case chat(String, token: String)
        /// Moonship is locked: it is asked there, once it is open.
        case asks
    }

    var id = UUID()
    var at = Date.now
    var text = ""
    /// By name; what is in each lies beside it, under its number.
    var files = [String]()
    var target = Target.newWork

    var isEmpty: Bool { text.allSatisfy(\.isWhitespace) && files.isEmpty }

    static let folder = "Intake"
    /// As much as a file for an agent may be, and so many of them.
    static let largest = 64 << 20, most = 20
    private static let list = "what.json"

    /// Where one is made: nothing sees it before its list is written, last.
    func place(in folder: URL) -> URL { folder.appending(path: id.uuidString, directoryHint: .isDirectory) }
    func file(_ number: Int, in folder: URL) -> URL { place(in: folder).appending(path: String(number)) }

    func write(in folder: URL) throws {
        guard SystemGroup.made(place(in: folder)) != nil else { throw CocoaError(.fileWriteUnknown) }
        try JSONEncoder().encode(self).write(
            to: place(in: folder).appending(path: Self.list),
            options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
    }

    func remove(from folder: URL) { try? FileManager.default.removeItem(at: place(in: folder)) }

    /// Those that wait, in the order they were shared. One that was never finished goes after a day.
    static func waiting(in folder: URL?, now: Date = .now) -> [SystemIntake] {
        guard let folder,
            let places = try? FileManager.default.contentsOfDirectory(
                at: folder, includingPropertiesForKeys: [.contentModificationDateKey])
        else { return [] }
        return places.compactMap { place in
            if let data = try? Data(contentsOf: place.appending(path: list)),
                let one = try? JSONDecoder().decode(SystemIntake.self, from: data),
                one.id.uuidString == place.lastPathComponent
            {
                return one
            }
            let changed = (try? place.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
            if let changed, now.timeIntervalSince(changed) > 86_400 { try? FileManager.default.removeItem(at: place) }
            return nil
        }.sorted { $0.at < $1.at }
    }
}
