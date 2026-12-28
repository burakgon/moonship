import Foundation
import MoonshipBridge

// What stands in a field's words with a name of its own, and is drawn as one thing: a file or a folder
// after an "@", a command or a skill after a "/", and a conversation, an agent or a computer as a
// message names it. The words are what the agent reads, and stay as they were written. Which of them are
// such things is the window's rule (`app/talk/pills.rs`).

/// One of them.
struct FieldPiece: Hashable, Sendable {
    enum Sort: Hashable, Sendable {
        case file, folder
        /// A command or a skill of the agent's: its "/" is its sign.
        case command
        /// A conversation, by the agent it is with.
        case talk(String)
        case agent(String)
        case computer
    }

    let sort: Sort
    /// Where its words are among the others, in UTF-16.
    let at: Range<Int>
    /// Those of them that are drawn, after its sign.
    var shown: Range<Int>
}

/// What a press on one opens.
enum FieldOpens: Equatable {
    case file(ChatLink)
    case talk(FieldTalk)
}

/// What is known, where a field stands, of what its words may name.
struct FieldNames: Equatable {
    /// The files of the chat's folder, or of where new work starts.
    var files: ChatFiles?
    /// The whole path of that folder.
    var folder = ""
    /// Folders that lie elsewhere on that computer, by their whole paths: its projects.
    var places = Set<String>()
    /// The commands there are: true for one that the agent can be told of within a message too.
    var commands = [String: Bool]()

    static func == (one: FieldNames, other: FieldNames) -> Bool {
        one.files?.id == other.files?.id && one.folder == other.folder && one.places == other.places
            && one.commands == other.commands
    }

    /// A text longer than this is not looked through, and no more files than so many are looked for in one.
    private static let long = 200 << 10, most = 500
    /// So many files of one text are told apart where they have one name.
    private static let toldApart = 64
    private static let signs = Set("@/“".utf16)
    /// What may stand before the sign of a name, but for a blank, and behind a name without being of it.
    private static let opens = Set("([{\"'“‘«".utf16)
    private static let ends = Set(",.;:!?)]}\"'”’»…".utf16)
    /// What stands within the name of a command beside letters and numbers.
    static let joins = Set("-_:.".utf16)

    /// One that was found; of a file its path as it is written, for the folders it may be called with.
    private struct Found {
        var piece: FieldPiece
        var path: Range<Int>?
    }

    /// How a message names the file or the folder at a path: in quotes where that has a blank.
    static func at(_ path: String) -> String { path.contains(where: \.isWhitespace) ? "@\"\(path)\"" : "@" + path }

    /// The paths that a text names so, as they stand there, whether they are there or not.
    static func named(in text: String) -> [String] {
        let all = Array(text.utf16)
        return all.indices.compactMap { at in
            guard all[at] == .at, at == 0 || all[at - 1].isBlank || opens.contains(all[at - 1]), at + 1 < all.count
            else { return nil }
            var name = all[(at + 1)...].prefix { !$0.isBlank }
            if all[at + 1] == .quote {
                let quoted = all[(at + 2)...].prefix { $0 != .quote && $0 != .end }
                guard quoted.endIndex < all.count, all[quoted.endIndex] == .quote else { return nil }
                name = quoted
            } else {
                while let last = name.last, ends.contains(last) { name.removeLast() }
            }
            return name.isEmpty ? nil : String(decoding: name, as: UTF16.self)
        }
    }

    /// The signs in a text that begin a name, whatever that may be: "@" and "/".
    static func signs(in text: String) -> Set<Character> {
        let all = Array(text.utf16)
        let found = all.indices.dropLast().filter { at in
            (all[at] == .at || all[at] == .slash) && !all[at + 1].isBlank
                && (at == 0 || all[at - 1].isBlank || opens.contains(all[at - 1]))
        }
        return Set(found.map { all[$0] == .at ? "@" : "/" })
    }

    /// Those in a text, in their order.
    func pieces(in text: String) -> [FieldPiece] {
        let all = Array(text.utf16)
        guard all.count <= Self.long, all.contains(where: Self.signs.contains) else { return [] }
        var found = [Found]()
        var left = Self.most
        for words in FieldCode.words(in: all) {
            var at = words.lowerBound
            while let sign = all[at..<words.upperBound].firstIndex(where: Self.signs.contains) {
                let one = Self.begins(all, sign, in: words) ? piece(all, sign, words.upperBound, &left) : nil
                if let one { found.append(one) }
                at = one?.piece.at.upperBound ?? sign + 1
            }
        }
        return Self.tellApart(found, in: all).map(\.piece)
    }

    private static func begins(_ all: [UInt16], _ sign: Int, in words: Range<Int>) -> Bool {
        if sign == words.lowerBound { return sign == 0 || all[sign - 1] != .tick }
        return all[sign - 1].isBlank || opens.contains(all[sign - 1])
    }

    /// The thing that begins at `at` in the line that ends at `end`.
    private func piece(_ all: [UInt16], _ at: Int, _ end: Int, _ left: inout Int) -> Found? {
        switch all[at] {
        case .at: file(all, at, end, &left)
        case .slash: command(all, at, end).map { Found(piece: $0) }
        default:
            FieldNamed(all, at, end).flatMap { named in
                named.sort.map { Found(piece: FieldPiece(sort: $0, at: named.at, shown: named.name)) }
            }
        }
    }

    // MARK: Files

    private func file(_ all: [UInt16], _ at: Int, _ end: Int, _ left: inout Int) -> Found? {
        func of(_ name: Range<Int>) -> (sort: FieldPiece.Sort, path: Range<Int>)? {
            guard left > 0, !name.isEmpty else { return nil }
            left -= 1
            /// From the folder on, however it was written.
            func inside(_ path: Range<Int>) -> Range<Int> {
                path.upperBound - way(all.words(path)).utf16.count..<path.upperBound
            }
            if let sort = sort(of: all.words(name)) { return (sort, inside(name)) }
            let path = Self.withoutLines(all, name)
            guard path != name, sort(of: all.words(path)) == .file else { return nil }
            return (.file, inside(path))
        }
        // Its path has a blank in it.
        if at + 1 < end, all[at + 1] == .quote {
            guard let close = all[(at + 2)..<end].firstIndex(of: .quote), let (sort, path) = of(at + 2..<close) else {
                return nil
            }
            return Found(piece: FieldPiece(sort: sort, at: at..<close + 1, shown: at + 2..<close), path: path)
        }
        var name = at + 1..<(all[(at + 1)..<end].firstIndex(where: \.isBlank) ?? end)
        while !name.isEmpty {
            if let (sort, path) = of(name) {
                return Found(piece: FieldPiece(sort: sort, at: at..<name.upperBound, shown: name), path: path)
            }
            guard Self.ends.contains(all[name.upperBound - 1]) else { return nil }
            name = name.lowerBound..<name.upperBound - 1
        }
        return nil
    }

    /// Its way from the folder, as the files are known by it.
    private func way(_ name: String) -> String {
        if !folder.isEmpty, name.hasPrefix(folder + "/") { return String(name.dropFirst(folder.count + 1)) }
        return name.hasPrefix("./") ? String(name.dropFirst(2)) : name
    }

    private func sort(of name: String) -> FieldPiece.Sort? {
        if places.contains(name) { return .folder }
        guard let files else { return nil }
        let way = way(name)
        guard !way.isEmpty else { return nil }
        if files.has(way) { return way.hasSuffix("/") ? .folder : .file }
        return !way.hasSuffix("/") && files.has(way + "/") ? .folder : nil
    }

    /// A name but for the lines behind it: ":12", ":12-30", ":12:5", "#L12", "#L12-30", "#L12-L30".
    private static func withoutLines(_ all: [UInt16], _ name: Range<Int>) -> Range<Int> {
        let of = Set(":-L#".utf16)
        var from = name.upperBound
        while from > name.lowerBound, all[from - 1].isDigit || of.contains(all[from - 1]) { from -= 1 }
        guard let start = all[from..<name.upperBound].firstIndex(where: { $0 == .colon || $0 == .number }) else {
            return name
        }
        let first = start + (all[start] == .colon ? 1 : 2)
        guard first < name.upperBound, all[start] == .colon || all[start + 1] == .line, all[first].isDigit,
            all[name.upperBound - 1].isDigit
        else { return name }
        return name.lowerBound..<start
    }

    /// Files of one name are called with the folder each is in too, as far as it takes to tell them apart.
    private static func tellApart(_ found: [Found], in all: [UInt16]) -> [Found] {
        let files = found.indices.filter { found[$0].path != nil }
        let ways = files.map { all[found[$0].path!].split(separator: .slash).map { Array($0) } }
        var found = found
        for (n, at) in files.enumerated() {
            let way = ways[n]
            guard let path = found[at].path, way.count > 0 else { continue }
            var parts = 1
            if files.count <= toldApart {
                while parts < way.count,
                    ways.contains(where: { $0 != way && $0.suffix(parts) == way.suffix(parts) })
                { parts += 1 }
            }
            // Its last parts, with the "/" of a folder.
            var from = path.upperBound - (all[path.upperBound - 1] == .slash ? 1 : 0)
            for part in way.suffix(parts).reversed() { from -= part.count + 1 }
            found[at].piece.shown = from + 1..<found[at].piece.shown.upperBound
        }
        return found
    }

    // MARK: Commands

    private func command(_ all: [UInt16], _ at: Int, _ end: Int) -> FieldPiece? {
        guard !commands.isEmpty else { return nil }
        let isFirst = all[..<at].allSatisfy(\.isBlank)
        var close = at + 1
        while close < end, all[close].isWord || Self.joins.contains(all[close]) { close += 1 }
        // What goes on behind it, as a path does, is no name of one.
        guard close == end || all[close] != .slash else { return nil }
        func of(_ close: Int) -> FieldPiece? {
            guard let isWithin = commands[all.words(at..<close)], isFirst || isWithin else { return nil }
            return FieldPiece(sort: .command, at: at..<close, shown: at + 1..<close)
        }
        if let whole = of(close) { return whole }
        while close > at, all[close - 1] == .dot || all[close - 1] == .colon { close -= 1 }
        return of(close)
    }

    // MARK: What a press opens

    /// Nothing for what opens nowhere on this device.
    func opens(_ piece: FieldPiece, of text: String) -> FieldOpens? {
        let all = Array(text.utf16)
        guard piece.at.upperBound <= all.count else { return nil }
        switch piece.sort {
        case .file:
            var name = piece.at.lowerBound + 1..<piece.at.upperBound
            if name.count > 2, all[name.lowerBound] == .quote { name = name.lowerBound + 1..<name.upperBound - 1 }
            let whole = all.words(name)
            let path = sort(of: whole) == nil ? all.words(Self.withoutLines(all, name)) : whole
            let line = whole.dropFirst(path.count).drop { !$0.isNumber }.prefix(while: \.isNumber)
            return .file(ChatLink(path: way(path), line: Int(line)))
        case .talk:
            return FieldNamed(all, piece.at.lowerBound, piece.at.upperBound)?.talk.map { .talk($0) }
        case .folder, .command, .agent, .computer: return nil
        }
    }
}

extension [FieldPiece] {
    /// Whoever takes away a part of one takes all of it. The words then, and where the caret stands; nil
    /// where nothing was taken from one. `caret`: what was marked before, or where the caret was.
    func whole(from before: String, to after: String, at caret: Range<Int>?) -> (words: String, caret: Int)? {
        guard !isEmpty else { return nil }
        let old = [UInt16](before.utf16)
        let new = [UInt16](after.utf16)
        let gone = old.count - new.count
        guard gone > 0 else { return nil }
        func fits(_ at: Int) -> Bool {
            at >= 0 && at <= new.count && old[..<at] == new[..<at] && old[(at + gone)...] == new[at...]
        }
        // Behind the caret, before it, what was marked, or where the two are no more the same.
        let places = caret.map { $0.isEmpty ? [$0.lowerBound - gone, $0.lowerBound] : [$0.lowerBound] } ?? []
        guard let at = (places + [zip(old, new).prefix { $0 == $1 }.count]).first(where: fits) else { return nil }
        let taken = at..<at + gone
        let all = filter { $0.at.overlaps(taken) }.reduce(taken) {
            Swift.min($0.lowerBound, $1.at.lowerBound)..<Swift.max($0.upperBound, $1.at.upperBound)
        }
        guard all != taken else { return nil }
        return ([UInt16](old[..<all.lowerBound] + old[all.upperBound...]).words(), all.lowerBound)
    }

    /// Where a caret goes, or what is marked, that would come to stand within one: a step from its edge
    /// leads over all of it. `last`: where it was.
    func outside(_ caret: Range<Int>, from last: Range<Int>?) -> Range<Int> {
        func within(_ at: Int) -> FieldPiece? { first { $0.at.lowerBound < at && at < $0.at.upperBound } }
        if caret.isEmpty {
            guard let piece = within(caret.lowerBound) else { return caret }
            let before = last?.lowerBound == piece.at.upperBound
            let after = last?.lowerBound == piece.at.lowerBound
            let nearer = caret.lowerBound * 2 < piece.shown.lowerBound + piece.shown.upperBound
            let to = before || nearer && !after ? piece.at.lowerBound : piece.at.upperBound
            return to..<to
        }
        var (start, end) = (caret.lowerBound, caret.upperBound)
        if let piece = within(start) {
            start = last?.lowerBound == piece.at.lowerBound ? piece.at.upperBound : piece.at.lowerBound
        }
        if let piece = within(end) {
            end = last?.upperBound == piece.at.upperBound ? piece.at.lowerBound : piece.at.upperBound
        }
        return Swift.min(start, end)..<Swift.max(start, end)
    }
}

// MARK: What a message calls by its name

/// A conversation as a message names it, alike in every client: its name in curly quotes, and the command
/// that reads it, which the agent runs.
struct FieldTalk: Equatable {
    var name: String
    /// The computer it is on, where that is another than the message's.
    var on: String?
    var agent: String
    var session: String

    /// So much of its name is said in a message.
    private static let most = 80

    /// How a message says it.
    var words: String {
        var name = name.split(whereSeparator: \.isWhitespace).joined(separator: " ")
            .replacing("“", with: "\"").replacing("”", with: "\"")
        if name.count > Self.most {
            name = name.prefix(Self.most).trimmingCharacters(in: .whitespaces) + "…"
        } else if name.isEmpty {
            name = "A conversation"
        }
        return "“\(name)” (moonship \(on.map { "--on \(Self.word($0)) " } ?? "")chat read \(agent):\(session))"
    }

    /// A word of a command, in quotes where it has a blank.
    static func word(_ word: String) -> String { word.contains(where: \.isWhitespace) ? "'\(word)'" : word }
}

/// What a message calls by its name in curly quotes with the command that reaches it.
struct FieldNamed {
    let at, name: Range<Int>
    private let called: String
    /// The computer its command names, and the rest of it.
    private let on: String?
    private let rest: Substring

    /// The one that begins at `at` in the line that ends at `end`.
    init?(_ all: [UInt16], _ at: Int, _ end: Int) {
        let between = Array("” (moonship ".utf16)
        guard at < end, all[at] == .opening,
            let close = all[(at + 1)..<end].firstIndex(where: { $0 == .closing || $0 == .opening }),
            close > at + 1, close + between.count < end, all[close..<close + between.count].elementsEqual(between),
            let last = all[(close + between.count)..<end].firstIndex(of: .bracket)
        else { return nil }
        (self.at, name) = (at..<last + 1, at + 1..<close)
        called = all.words(at + 1..<close)
        var command = all.words(close + between.count..<last)[...]
        guard command.hasPrefix("--on ") else {
            (on, rest) = (nil, command)
            return
        }
        command = command.dropFirst(5)
        let quote: Character = command.first == "'" ? "'" : " "
        if quote == "'" { command = command.dropFirst() }
        let computer = command.prefix { $0 != quote }
        guard !computer.isEmpty, quote == " " || computer.endIndex < command.endIndex else { return nil }
        on = String(computer)
        rest = command[computer.endIndex...].dropFirst(quote == "'" ? 1 : 0).drop { $0 == " " }
    }

    /// Whether a word is one that a command takes as it is.
    private static func isPlain(_ word: Substring) -> Bool {
        !word.isEmpty && word.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber) || "-_.@".contains($0) }
    }

    var talk: FieldTalk? {
        guard rest.hasPrefix("chat read "), let colon = rest.firstIndex(of: ":") else { return nil }
        let (agent, session) = (rest[..<colon].dropFirst("chat read ".count), rest[rest.index(after: colon)...])
        guard Self.isPlain(agent), Self.isPlain(session) else { return nil }
        return FieldTalk(name: called, on: on, agent: String(agent), session: String(session))
    }

    /// Nothing where its command is none of those.
    var sort: FieldPiece.Sort? {
        if let talk { return .talk(talk.agent) }
        if on != nil { return rest.isEmpty ? .computer : nil }
        guard rest.hasPrefix("ask ") else { return nil }
        let agent = rest.dropFirst(4)
        return Self.isPlain(agent) ? .agent(String(agent.prefix { $0 != "@" })) : nil
    }
}

// MARK: Code

/// What of a text is words: nothing between ticks, and nothing in a block of code.
enum FieldCode {
    /// Each line's words, without what stands between two rows of as many ticks.
    static func words(in all: [UInt16]) -> [Range<Int>] {
        var words = [Range<Int>]()
        var start = 0
        /// The row that opened a block of code: what it is made of, and how long it is.
        var block: (sign: UInt16, long: Int)?
        while start <= all.count {
            let end = all[start...].firstIndex(of: .end) ?? all.count
            let line = start..<end
            if let row = fence(all, line) {
                if let open = block {
                    if row.sign == open.sign, row.long >= open.long, row.isBare { block = nil }
                } else {
                    block = (row.sign, row.long)
                }
            } else if block == nil {
                outsideTicks(all, line, &words)
            }
            start = end + 1
        }
        return words
    }

    /// The row of three ticks or more, or of as many tildes, that a line begins with.
    private static func fence(_ all: [UInt16], _ line: Range<Int>) -> (sign: UInt16, long: Int, isBare: Bool)? {
        let words = all[line].drop { $0 == .space }
        guard words.startIndex - line.lowerBound < 4, let sign = words.first, sign == .tick || sign == .tilde
        else { return nil }
        let long = words.prefix { $0 == sign }.count
        let behind = words.dropFirst(long)
        guard long > 2, sign == .tilde || !behind.contains(.tick) else { return nil }
        return (sign, long, behind.allSatisfy(\.isBlank))
    }

    private static func outsideTicks(_ all: [UInt16], _ line: Range<Int>, _ words: inout [Range<Int>]) {
        func row(_ at: Int) -> Int { all[at..<line.upperBound].prefix { $0 == .tick }.count }
        var (from, at) = (line.lowerBound, line.lowerBound)
        while let opens = all[at..<line.upperBound].firstIndex(of: .tick) {
            let long = row(opens)
            var next = opens + long
            var closes: Int?
            while closes == nil, let tick = all[next..<line.upperBound].firstIndex(of: .tick) {
                next = tick + row(tick)
                if next - tick == long { closes = next }
            }
            at = closes ?? opens + long
            if closes != nil {
                words.append(from..<opens)
                from = at
            }
        }
        words.append(from..<line.upperBound)
    }
}

/// Letters of a field's text as they are counted here, in UTF-16.
extension UInt16 {
    init(of letter: Unicode.Scalar) { self = UInt16(letter.value) }
    static let at = UInt16(of: "@"), slash = UInt16(of: "/"), tick = UInt16(of: "`"),
        tilde = UInt16(of: "~")
    static let quote = UInt16(of: "\""), opening = UInt16(of: "“"), closing = UInt16(of: "”")
    static let colon = UInt16(of: ":"), number = UInt16(of: "#"), line = UInt16(of: "L")
    static let dot = UInt16(of: "."), bracket = UInt16(of: ")"), space = UInt16(of: " "),
        end = UInt16(of: "\n")

    var isBlank: Bool { Unicode.Scalar(self)?.properties.isWhitespace == true }
    var isDigit: Bool { (48...57).contains(self) }
    var isWord: Bool {
        guard let letter = Unicode.Scalar(self) else { return true }
        return letter.properties.isAlphabetic || letter.properties.numericType != nil
    }
}

extension [UInt16] {
    func words(_ part: Range<Int>) -> String { String(decoding: self[part], as: UTF16.self) }
    func words() -> String { String(decoding: self, as: UTF16.self) }
}
