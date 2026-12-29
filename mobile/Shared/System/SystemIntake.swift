import Foundation
import notify

/// Something that was shared into Moonship from another app: words, a link, files. The sheet leaves it in the group,
/// whole, and the app puts it into the field it was meant for. It is never sent by itself.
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

    /// So much may the files of one be together, for the way that they take, and so many of them.
    static let largest = 32 << 20, most = 20
    private static let list = "what.json"

    /// A folder for them: the app has one of its own, and so has the sheet. Read from the first unlock after a start
    /// on, and never copied with the phone.
    static func folder(in root: URL) -> URL? { made(root.appending(path: "Intake", directoryHint: .isDirectory)) }
    fileprivate static func made(_ folder: URL) -> URL? {
        var folder = folder
        do {
            try FileManager.default.createDirectory(
                at: folder, withIntermediateDirectories: true,
                attributes: [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication])
            var values = URLResourceValues()
            values.isExcludedFromBackup = true
            try folder.setResourceValues(values)
            return folder
        } catch { return nil }
    }

    /// Where one is made: nothing sees it before its list is written, last.
    func place(in folder: URL) -> URL { folder.appending(path: id.uuidString, directoryHint: .isDirectory) }
    func file(_ number: Int, in folder: URL) -> URL { place(in: folder).appending(path: String(number)) }
    func makePlace(in folder: URL) -> Bool { Self.made(place(in: folder)) != nil }

    func write(in folder: URL) throws {
        guard makePlace(in: folder) else { throw CocoaError(.fileWriteUnknown) }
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

/// Its way from the sheet to the app, by the group that both have.
extension SystemIntake {
    /// What it is comes last, and nothing is taken before that is there.
    fileprivate struct Parcel: Codable {
        let intake: SystemIntake
        /// Into how many each file was cut.
        let pieces: [Int]
    }

    private static let way = "intake/", what = "what", piece = 256 << 10
    private static func account(_ id: String, _ part: String) -> String { way + id + "/" + part }

    /// Leaves it for the app, with its files out of `folder`. Where that fails or is called off, nothing of it stays.
    func send(from folder: URL, by group: SystemGroup = .shared) -> Bool {
        do {
            var pieces = [Int]()
            for number in files.indices {
                let file = try FileHandle(forReadingFrom: file(number, in: folder))
                defer { try? file.close() }
                var count = 0
                while try autoreleasepool(invoking: {
                    guard !Task.isCancelled else { throw CancellationError() }
                    guard let data = try file.read(upToCount: Self.piece), !data.isEmpty else { return false }
                    guard group.put(data, as: Self.account(id.uuidString, "\(number)/\(count)")) else {
                        throw CocoaError(.fileWriteOutOfSpace)
                    }
                    count += 1
                    return true
                }) {}
                pieces.append(count)
            }
            let list = try JSONEncoder().encode(Parcel(intake: self, pieces: pieces))
            guard !Task.isCancelled, group.put(list, as: Self.account(id.uuidString, Self.what)) else {
                throw CocoaError(.fileWriteOutOfSpace)
            }
            return true
        } catch {
            leave(group)
            return false
        }
    }

    /// Said to the app as one was left for it: it may stand beside the app that shared, and is in front already.
    private static let word = "com.bgnresearch.moonship.mobile.intake"
    static func say() { notify_post(word) }
    static func hear(_ heard: @escaping @Sendable @MainActor () -> Void) {
        var token: Int32 = 0
        notify_register_dispatch(word, &token, .main) { _ in MainActor.assumeIsolated { heard() } }
    }

    /// Nothing of it stays there.
    func leave(_ group: SystemGroup) { Self.drop(id.uuidString, from: group, of: group.all()) }

    private static func drop(_ id: String, from group: SystemGroup, of all: [(account: String, made: Date)]) {
        // The list first: what has none is not taken again.
        group.drop(account(id, what))
        for one in all where one.account.hasPrefix(account(id, "")) { group.drop(one.account) }
    }

    /// Takes what waits there into the app's folder. One is gone from the group only once it lies here whole; one that
    /// was never finished goes after a day, and one that cannot be read after a week.
    static func receive(into folder: URL, by group: SystemGroup = .shared, now: Date = .now) {
        let all = group.all().filter { $0.account.hasPrefix(way) }
        let made = Dictionary(all.map { (String($0.account.dropFirst(way.count).prefix { $0 != "/" }), $0.made) }, uniquingKeysWith: max)
        for (id, made) in made {
            if let list = group.get(account(id, what)) {
                let parcel = try? JSONDecoder().decode(Parcel.self, from: list)
                guard parcel?.take(id, into: folder, by: group) == true || now.timeIntervalSince(made) > 7 * 86_400 else { continue }
            } else if now.timeIntervalSince(made) < 86_400 {
                continue
            }
            drop(id, from: group, of: all)
        }
    }
}

extension SystemIntake.Parcel {
    fileprivate func take(_ id: String, into folder: URL, by group: SystemGroup) -> Bool {
        guard intake.id.uuidString == id, intake.files.count == pieces.count, intake.makePlace(in: folder)
        else { return false }
        do {
            for (number, count) in pieces.enumerated() {
                let place = intake.file(number, in: folder)
                try Data().write(to: place, options: .completeFileProtectionUntilFirstUserAuthentication)
                let file = try FileHandle(forWritingTo: place)
                defer { try? file.close() }
                for piece in 0..<count {
                    try autoreleasepool {
                        guard let data = group.get("intake/\(id)/\(number)/\(piece)") else { throw CocoaError(.fileReadUnknown) }
                        try file.write(contentsOf: data)
                    }
                }
            }
            try intake.write(in: folder)
            return true
        } catch {
            intake.remove(from: folder)
            return false
        }
    }
}
