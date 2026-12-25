import Foundation

/// The files of a workspace that a chat's field offers after "@", the
/// shortest path first: each beside itself as every search in the app
/// compares it (`CommandSearch`), made once as the list comes and not at
/// each letter. There may be a hundred thousand, searched while one types:
/// in bytes, for which that takes a few thousandths of a second.
struct ChatFiles: Sendable {
    private struct File: Sendable {
        let path: String
        let folded: [UInt8]
        /// Where the file's own name begins in that.
        let name: Int

        init(_ path: String) {
            self.path = path
            folded = ChatFiles.folded(path)
            name = (folded.lastIndex(of: UInt8(ascii: "/")) ?? -1) + 1
        }

        /// 0 where its name begins with `typed`, 1 where that holds it, 2
        /// where the whole path does.
        func rank(_ typed: [UInt8]) -> Int? {
            if typed.isEmpty { return 0 }
            guard let place = first(typed, from: name) else { return first(typed, from: 0) == nil ? nil : 2 }
            return place == name ? 0 : 1
        }

        private func first(_ typed: [UInt8], from start: Int) -> Int? {
            folded.withUnsafeBytes { all in
                guard let base = all.baseAddress else { return nil }
                return memmem(base + start, all.count - start, typed, typed.count).map { UnsafeRawPointer($0) - base }
            }
        }
    }

    private let all: [File]

    /// Of two as near to what was typed the agent's own is first: those of the
    /// project's other repositories lie outside its folder. One that is there
    /// twice is one.
    @concurrent static func of(_ paths: [String]) async -> ChatFiles {
        let sizes = Set(paths).map { ($0.hasPrefix("../") ? 1 : 0, $0.utf8.count, $0) }.sorted(by: <)
        return ChatFiles(all: sizes.map { File($0.2) })
    }

    /// A name may be written in two ways on a disk, with its accents or its
    /// syllables in one piece or in several: here in one.
    private static func folded(_ words: String) -> [UInt8] {
        Array(CommandSearch.normalize(words).precomposedStringWithCanonicalMapping.utf8)
    }

    /// The first of those that `typed` may mean, however it is written: names
    /// that begin so, then names that hold it, then what lies in such a folder.
    func named(_ typed: String, most: Int = 40) -> [String] {
        let typed = Self.folded(typed)
        var found = [[String]](repeating: [], count: 3)
        for file in all {
            guard let rank = file.rank(typed), found[rank].count < most else { continue }
            found[rank].append(file.path)
            if found[0].count == most { break }
        }
        return Array(found.joined().prefix(most))
    }
}
