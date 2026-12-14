import Foundation
import MoonshipBridge

struct ProjectQuery: Sendable {
    let term: String
    let line: Int?
    init(_ text: String) {
        var name = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if let i = name.lastIndex(of: ":"),
            !name[name.index(after: i)...].isEmpty,
            name[name.index(after: i)...].utf8.allSatisfy({ (48...57).contains($0) }),
            let number = Int(name[name.index(after: i)...]), number > 0
        {
            line = number
            name = name[..<i].trimmingCharacters(in: .whitespaces)
        } else {
            line = nil
        }
        while name.hasPrefix("./") { name.removeFirst(2) }
        term = CommandSearch.normalize(name)
    }
}

struct RecentProjectFiles {
    private var opened = [(Data, Data)]()
    mutating func remember(_ path: String, in key: Data) {
        let bytes = Data(path.utf8)
        opened.removeAll { $0.0 == key && $0.1 == bytes }
        opened.insert((key, bytes), at: 0)
        if opened.count > 96 { opened.removeLast() }
    }

    func paths(in key: Data) -> [Data] {
        Array(opened.lazy.filter { $0.0 == key }.prefix(12).map(\.1))
    }
}

/// Build the folded index once per listing. No network calls as the user
/// types, no copies of file contents and no path comparisons on the UI thread.
struct ProjectSearch: Sendable {
    private struct Name: Sendable {
        let path: String
        let base: String.Index
        let depth: Int
        let recent: Int

        init(_ original: String, recent: Int) {
            let folded = CommandSearch.normalize(original)
            path = folded
            base = folded.utf8.lastIndex(of: 47).map { folded.utf8.index(after: $0) } ?? folded.startIndex
            depth = folded.utf8.count(where: { $0 == 47 })
            self.recent = recent
        }

        func score(_ term: String, initials: [Unicode.Scalar]) -> (Int, Int)? {
            if path == term { return (0, 0) }
            let name = path[base...]
            if name == term { return (1, 0) }
            if name.hasPrefix(term) { return (2, name.utf8.count - term.utf8.count) }
            if let range = name.range(of: term, options: .literal) {
                return (3, name.utf8.distance(from: base, to: range.lowerBound))
            }
            if let range = path.range(of: term, options: .literal) {
                return (4, path.utf8.distance(from: path.startIndex, to: range.lowerBound))
            }
            var chars = path.unicodeScalars[...]
            var gaps = 0
            for scalar in initials {
                guard let i = chars.firstIndex(of: scalar) else { return nil }
                if i != chars.startIndex {
                    let previous = chars[chars.index(before: i)]
                    let boundary = "/._- ".unicodeScalars.contains(previous)
                    gaps += path.utf8.distance(from: chars.startIndex, to: i) + (boundary ? 1 : 7)
                }
                chars = chars[chars.index(after: i)...]
            }
            return (5, gaps)
        }
    }

    private let index: [Name]
    private let ordered: [Int]

    @concurrent static func build(_ paths: [String], recent: [Data]) async throws -> Self {
        var names: [Name] = []
        names.reserveCapacity(paths.count)
        var recents: [Int] = []
        var rest: [Int] = []
        rest.reserveCapacity(paths.count)
        let lookup = Dictionary(recent.enumerated().map { i, key in (key, i) }, uniquingKeysWith: min)
        for (i, path) in paths.enumerated() {
            if i % 256 == 0 { try Task.checkCancellation() }
            let rank = lookup.isEmpty ? nil : lookup[Data(path.utf8)]
            names.append(Name(path, recent: rank ?? 12))
            if rank != nil { recents.append(i) } else { rest.append(i) }
        }
        recents.sort { names[$0].recent < names[$1].recent }
        return Self(index: names, ordered: recents + rest)
    }

    @concurrent func matches(_ query: ProjectQuery) async throws -> [Int] {
        guard !query.term.isEmpty else { return ordered }
        let initials = Array(query.term.unicodeScalars.filter { !$0.properties.isWhitespace })
        var hits = [(Int, Int, Int, Int, Int)]()
        for (i, file) in index.enumerated() {
            if i % 256 == 0 { try Task.checkCancellation() }
            if let (kind, gap) = file.score(query.term, initials: initials) {
                hits.append((kind, file.recent, gap, file.depth, i))
            }
        }
        try Task.checkCancellation()
        hits.sort(by: <)
        return hits.map(\.4)
    }
}
