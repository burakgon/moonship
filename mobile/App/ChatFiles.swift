import Foundation
import MoonshipBridge

/// The files of a workspace that a field offers after "@", and the folders they are in,
/// each by its path with a "/" at its end. Each stands beside itself as every search in
/// the app compares it (`CommandSearch`), made once as the list comes and not at each
/// letter. There may be a hundred thousand, searched while one types: in bytes, for
/// which that takes a few thousandths of a second.
struct ChatFiles: Sendable {
    /// The most rows of the list: others are found sooner by one more letter.
    static let most = 12
    /// How near a name is to what was typed: the same, but for what ends a file's name; it begins so; it has that;
    /// the folder it is in has that; it has its letters in order.
    static let whole = 0, begins = 1, inName = 2, has = 3, letters = 4

    /// One that was found, and how near it is.
    struct Near: Equatable {
        let rank: Int
        let path: String
    }

    private static let slash = UInt8(ascii: "/")

    /// What was typed as it is compared, and each letter of it.
    private struct Typed {
        let bytes: [UInt8]
        let letters: [[UInt8]]
        /// It has a blank: letters in order would be found for every sentence.
        let isLong: Bool

        init(_ words: String) {
            let folded = ChatFiles.folded(words)
            bytes = Array(folded.utf8)
            letters = folded.map { Array($0.utf8) }
            isLong = words.contains(where: \.isWhitespace)
        }
    }

    private struct File: Sendable {
        let path: String
        let folded: [UInt8]
        /// Where its own name begins in that, a folder's with the "/" at its end.
        let name: Int

        init(_ path: String) {
            self.path = path
            folded = Array(ChatFiles.folded(path).utf8)
            name = (folded.dropLast().lastIndex(of: ChatFiles.slash) ?? -1) + 1
        }

        /// How near it is to what was typed; nil where it is not meant.
        func rank(_ typed: Typed) -> Int? {
            if typed.bytes.isEmpty { return ChatFiles.begins }
            if folded == typed.bytes { return ChatFiles.whole }
            guard let place = first(typed.bytes, from: name) else {
                if first(typed.bytes, from: 0) != nil { return ChatFiles.has }
                return typed.letters.count > 2 && !typed.isLong && inOrder(typed) ? ChatFiles.letters : nil
            }
            guard place == name else { return ChatFiles.inName }
            // What is typed may go without what ends a file's name.
            let rest = folded[(place + typed.bytes.count)...]
            let isWhole = rest.isEmpty || rest.first == UInt8(ascii: ".") || rest.elementsEqual([ChatFiles.slash])
            return isWhole ? ChatFiles.whole : ChatFiles.begins
        }

        func has(_ typed: Typed) -> Bool { typed.bytes.isEmpty || first(typed.bytes, from: 0) != nil }

        /// The letters typed stand there one after another, whatever is between them:
        /// "wrtq" in "writing_queue".
        private func inOrder(_ typed: Typed) -> Bool {
            var at = typed.bytes.contains(ChatFiles.slash) ? 0 : name
            for letter in typed.letters {
                guard let next = first(letter, from: at) else { return false }
                at = next + letter.count
            }
            return true
        }

        private func first(_ typed: [UInt8], from start: Int) -> Int? {
            folded.withUnsafeBytes { all in
                guard let base = all.baseAddress else { return nil }
                return memmem(base + start, all.count - start, typed, typed.count).map { UnsafeRawPointer($0) - base }
            }
        }
    }

    /// Another each time they are read.
    let id = UUID()
    private let all: [File]

    /// Of two as near to what was typed the agent's own is first: those of the
    /// project's other repositories lie outside its folder. Then a file before a
    /// folder, and the shortest path. One that is there twice is one.
    @concurrent static func of(_ paths: [String]) async -> ChatFiles {
        var folders = Set<Substring>()
        for path in paths {
            var folder = path[...]
            while let end = folder.utf8.lastIndex(of: slash), end > folder.startIndex {
                folder = folder[..<end]
                guard !folder.hasSuffix(".."), folders.insert(folder).inserted else { break }
            }
        }
        let sorted = Set(paths).union(folders.map { $0 + "/" }).map(place).sorted(by: <)
        return ChatFiles(all: sorted.map { File($0.3) })
    }

    /// Where a path stands in that order.
    private static func place(_ path: String) -> (Int, Int, Int, String) {
        (path.hasPrefix("../") ? 1 : 0, path.hasSuffix("/") ? 1 : 0, path.utf8.count, path)
    }

    /// Whether there is a file of this path, or a folder where it ends with a "/".
    func has(_ path: String) -> Bool {
        let wanted = Self.place(path)
        var (from, to) = (0, all.count)
        while from < to {
            let middle = (from + to) / 2
            if Self.place(all[middle].path) < wanted { from = middle + 1 } else { to = middle }
        }
        return from < all.count && all[from].path == path
    }

    /// A name may be written in two ways on a disk, with its accents or its
    /// syllables in one piece or in several: here in one.
    private static func folded(_ words: String) -> String {
        CommandSearch.normalize(words).precomposedStringWithCanonicalMapping
    }

    /// The first of those that `typed` may mean, however it is written: what is called
    /// so, then names that begin so, names that have it, what lies in such a folder, and
    /// names that have its letters in their order. Among each those used `lately` are
    /// first, the newest before the others.
    func named(_ typed: String, lately: [String] = [], most: Int = Self.most) -> [String] {
        near(typed, lately: lately, most: most).map(\.path)
    }

    /// The same with how near each is.
    func near(_ typed: String, lately: [String] = [], most: Int = Self.most) -> [Near] {
        let typed = Typed(typed)
        let places = Dictionary(lately.enumerated().map { ($1, $0) }, uniquingKeysWith: min)
        var used = [[(at: Int, path: String)]](repeating: [], count: 5)
        var found = [[String]](repeating: [], count: 5)
        for file in all {
            guard let rank = file.rank(typed) else { continue }
            if let at = places[file.path] {
                used[rank].append((at, file.path))
            } else if found[rank].count < most {
                found[rank].append(file.path)
            }
        }
        let best = zip(used, found).enumerated().flatMap { rank, all in
            (all.0.sorted { $0.at < $1.at }.map(\.path) + all.1).map { Near(rank: rank, path: $0) }
        }
        return Array(best.prefix(most))
    }

    /// Whether the way to one has these words in it: what is typed may go on to that.
    func any(with words: String) -> Bool {
        let typed = Typed(words)
        return all.contains { $0.has(typed) }
    }

    /// Those of these names that are a file or a folder here, as they are written.
    @concurrent func those(of names: [String]) async -> Set<String> {
        let all = Set(all.map { $0.path.hasSuffix("/") ? String($0.path.dropLast()) : $0.path })
        return Set(names.filter { all.contains($0.hasSuffix("/") ? String($0.dropLast()) : $0) })
    }

    /// What a file or a folder is called, and the folder it is in.
    static func parts(_ path: String) -> (name: String, folder: String) {
        let whole = path as NSString
        return (whole.lastPathComponent + (path.hasSuffix("/") ? "/" : ""), whole.deletingLastPathComponent)
    }
}

/// The files opened on this device by their whole paths on a computer, the last one
/// first: who writes "@" is likely to mean one of them.
struct OpenedFiles {
    private var all = [String]()

    mutating func opens(_ file: String) {
        all.removeAll { $0 == file }
        all.insert(file, at: 0)
        if all.count > 64 { all.removeLast() }
    }

    /// The last few by the way to each from `folder`, also those of what lies beside it.
    func from(_ folder: String, most: Int = 4) -> [String] {
        let own = folder.hasSuffix("/") ? folder : folder + "/"
        let beside = own.dropLast().lastIndex(of: "/").map { String(own[...$0]) }
        let near = all.compactMap { file -> String? in
            if file.hasPrefix(own) { return String(file.dropFirst(own.count)) }
            guard let beside, file.hasPrefix(beside) else { return nil }
            return "../" + file.dropFirst(beside.count)
        }
        return Array(near.prefix(most))
    }
}

extension Terminal {
    /// A file was opened from here.
    func opens(_ draft: ProjectDraft) {
        recentFiles.remember(draft.file.path, in: draft.file.key)
        host?.opened.opens(draft.whole)
    }
}

extension ChatFeed {
    /// The files a conversation is about, the newest first: what a message names with
    /// "@", and what the agent read or edited.
    static func used(in items: [ChatItem]) -> [String] {
        var used = [String]()
        for item in items.suffix(400).reversed() {
            switch item.kind {
            case "user":
                used += FieldNames.named(in: item.text).reversed()
            case "step":
                if ["read", "edit"].contains(item["verb"]?.string), let what = item["what"]?.string { used.append(what) }
            default: break
            }
            if used.count >= 24 { break }
        }
        return used
    }
}
