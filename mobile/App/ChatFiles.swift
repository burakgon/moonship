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
    private static let slash = UInt8(ascii: "/")

    /// What was typed as it is compared, and each letter of it.
    private struct Typed {
        let bytes: [UInt8]
        let letters: [[UInt8]]

        init(_ words: String) {
            let folded = ChatFiles.folded(words)
            bytes = Array(folded.utf8)
            letters = folded.map { Array($0.utf8) }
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
            if typed.bytes.isEmpty { return 1 }
            if folded == typed.bytes { return 0 }
            guard let place = first(typed.bytes, from: name) else {
                if first(typed.bytes, from: 0) != nil { return 3 }
                return typed.letters.count > 2 && inOrder(typed) ? 4 : nil
            }
            guard place == name else { return 2 }
            // What is typed may go without what ends a file's name.
            let rest = folded[(place + typed.bytes.count)...]
            return rest.isEmpty || rest.first == UInt8(ascii: ".") || rest.elementsEqual([ChatFiles.slash]) ? 0 : 1
        }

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
        let sorted = Set(paths).union(folders.map { $0 + "/" }).map {
            ($0.hasPrefix("../") ? 1 : 0, $0.hasSuffix("/") ? 1 : 0, $0.utf8.count, $0)
        }
        .sorted(by: <)
        return ChatFiles(all: sorted.map { File($0.3) })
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
        let best = zip(used, found).flatMap { used, found in used.sorted { $0.at < $1.at }.map(\.path) + found }
        return Array(best.prefix(most))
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

/// A "/" or "@" whose list was closed: where it is, and the words as they stood then.
/// Nothing is offered for it again until it is written anew.
struct ShutWord: Equatable {
    let at: Int
    let words: String

    /// That of the word being written at the end of `words`.
    init(_ words: String) { self.init(at: words.count - words.lastWord.count, words: words) }

    private init(at: Int, words: String) { (self.at, self.words) = (at, words) }

    /// The same one in the words as they stand `now`: what was written before it moves
    /// it. None once it is gone itself.
    func moved(to now: String) -> ShutWord? {
        if now == words { return self }
        let (before, after) = (Array(words), Array(now))
        let head = zip(before, after).prefix { $0 == $1 }.count
        var place = at
        if at >= head {
            let tail = zip(before[head...].reversed(), after[head...].reversed()).prefix { $0 == $1 }.count
            guard at >= before.count - tail else { return nil }
            place += after.count - before.count
        }
        return place < after.count && after[place] == before[at] ? ShutWord(at: place, words: now) : nil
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
                for word in item.text.split(whereSeparator: \.isWhitespace).reversed() where word.first == "@" {
                    var path = word.dropFirst()
                    while let last = path.last, ",;:)?!".contains(last) { path.removeLast() }
                    if !path.isEmpty { used.append(String(path)) }
                }
            case "step":
                if ["read", "edit"].contains(item["verb"]?.string), let what = item["what"]?.string { used.append(what) }
            default: break
            }
            if used.count >= 24 { break }
        }
        return used
    }
}
