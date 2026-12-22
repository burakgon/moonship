import Foundation

/// The files of a workspace that a chat's field offers after "@", the
/// shortest path first: each beside itself as every search in the app
/// compares it (`CommandSearch`), made once as the list comes and not at
/// each letter.
struct ChatFiles: Sendable {
    private struct File: Sendable {
        let path: String
        let folded: String
        /// Where the file's own name begins in that.
        let name: String.Index

        init(_ path: String) {
            self.path = path
            folded = CommandSearch.normalize(path)
            name = folded.lastIndex(of: "/").map(folded.index(after:)) ?? folded.startIndex
        }
    }

    private let all: [File]

    @concurrent static func of(_ paths: [String]) async -> ChatFiles {
        let sizes = paths.map { ($0.utf8.count, $0) }.sorted(by: <)
        return ChatFiles(all: sizes.map { File($0.1) })
    }

    /// The first of those that `typed` may mean, however it is written: names
    /// that begin so, then names that hold it, then what lies in such a folder.
    func named(_ typed: String, most: Int = 40) -> [String] {
        let typed = CommandSearch.normalize(typed)
        var found = [[String]](repeating: [], count: 3)
        for file in all {
            let name = file.folded[file.name...]
            let place = name.hasPrefix(typed) ? 0 : name.contains(typed) ? 1 : file.folded.contains(typed) ? 2 : 3
            guard place < 3, found[place].count < most else { continue }
            found[place].append(file.path)
            if found[0].count == most { break }
        }
        return Array(found.joined().prefix(most))
    }
}
