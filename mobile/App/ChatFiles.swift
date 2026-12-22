import Foundation

/// The files of a workspace that a chat's field offers after "@": each path
/// beside itself as every search in the app compares it (`CommandSearch`),
/// made once as the list comes and not at each letter.
struct ChatFiles: Sendable {
    private let all: [(path: String, folded: String)]

    @concurrent static func of(_ paths: [String]) async -> ChatFiles {
        ChatFiles(all: paths.map { ($0, CommandSearch.normalize($0)) })
    }

    /// The first of those that `typed` may mean, however it is written.
    func named(_ typed: String, most: Int = 40) -> [String] {
        let typed = CommandSearch.normalize(typed)
        return Array(all.lazy.filter { typed.isEmpty || $0.folded.contains(typed) }.prefix(most).map(\.path))
    }
}
