import Foundation

/// A page that an agent drew and an answer shows (0.51).
public struct DrawnPage: Hashable, Sendable {
    /// Its file's name alone, by which the program of the chat knows it.
    public let file: String
    /// What stands over it: its title, or the file's name where it has none.
    public let title: String

    public init(file: String, title: String) { (self.file, self.title) = (file, title) }
}

/// The line of an answer that shows a page, `::moonship-visual{file="…" title="…"}`, as every client
/// reads it: `crates/moonship/tests/markdown/pages.json` has the cases, and the program's own reader
/// is `chat/visuals/line.rs`. The answer's words stay as the agent wrote them; whoever draws, copies
/// or quotes them asks here.
public enum ChatVisual {
    static let mark = "::moonship-visual{"
    /// The longest line looked at, the longest name and the longest title, in code points.
    private static let line = 512, name = 128, title = 120
    /// No more of one answer are shown: the lines after them stay words.
    public static let most = 8

    /// The page that the whole of `line` shows. None where it is any other line.
    public static func named(_ line: String) -> DrawnPage? { named(line[...].unicodeScalars) }

    /// The blocks of an answer, the pages it shows among them; `open` while it still streams.
    public static func blocks(_ text: String, open: Bool = false) -> [MarkdownBlock] {
        var reading = AnswerReading()
        return reading.blocks(of: text, open: open)
    }

    /// The pages `text` shows, in their order; `open` while it still streams.
    public static func pages(_ text: String, open: Bool = false) -> [DrawnPage] {
        placed(open ? coming(text) : text[...]).map(\.page)
    }

    /// `text` without the lines that show a page, each with a blank line beside it: how an answer is
    /// copied and quoted.
    public static func without(_ text: String) -> String {
        guard !placed(text[...]).isEmpty else { return text }
        var kept = ""
        // Whether what stands before the next line is nothing, or ends in a blank one; and whether a
        // page stood there.
        var (blank, gone) = (true, false)
        var lines = Lines(text[...])
        while let (line, page) = lines.next() {
            let nothing = trimmed(line).isEmpty
            if page != nil {
                gone = blank
            } else if nothing, gone {
                gone = false
            } else {
                kept.unicodeScalars.append(contentsOf: line)
                (blank, gone) = (nothing, false)
            }
        }
        // Blank lines at its beginning go, but not what sets its first one in.
        let words = trimmed(kept[...].unicodeScalars)
        guard !words.isEmpty else { return "" }
        let first = kept.unicodeScalars[..<words.startIndex].lastIndex(of: "\n").map(kept.unicodeScalars.index(after:))
        return String(kept.unicodeScalars[(first ?? kept.startIndex)..<words.endIndex])
    }

    /// `text` without its last line where that may yet become one that shows a page: what is shown of
    /// words that still come.
    static func coming(_ text: String) -> Substring {
        let from = text.utf8.lastIndex(of: 10).map(text.utf8.index(after:)) ?? text.startIndex
        guard isBegun(text[from...].unicodeScalars) else { return text[...] }
        // In code it is as it stands there.
        var before = Lines(text[..<from])
        while before.next() != nil {}
        return before.code == nil ? text[..<from] : text[...]
    }

    /// The pages `text` shows, each with its line and the end of that.
    static func placed(_ text: Substring) -> [(line: Range<String.Index>, page: DrawnPage)] {
        guard holds(text) else { return [] }
        var all = [(line: Range<String.Index>, page: DrawnPage)]()
        var lines = Lines(text)
        while let (line, page) = lines.next() {
            if let page { all.append((line.startIndex..<line.endIndex, page)) }
        }
        return all
    }

    /// Whether the mark is anywhere in it: hardly any answer has it, and each is asked with every word
    /// that comes.
    private static func holds(_ text: Substring) -> Bool {
        let found = text.utf8.withContiguousStorageIfAvailable { whole in
            mark.utf8.withContiguousStorageIfAvailable { part in
                guard let one = whole.baseAddress, let other = part.baseAddress else { return false }
                return memmem(one, whole.count, other, part.count) != nil
            }
        }
        return (found ?? nil) ?? text.contains(mark)
    }

    // MARK: One line

    fileprivate typealias Scalars = Substring.UnicodeScalarView

    fileprivate static func named(_ whole: Scalars) -> DrawnPage? {
        var line = whole
        if line.last == "\n" { line.removeLast() }
        if line.last == "\r" { line.removeLast() }
        let said = line.drop { $0 == " " }
        guard said.starts(with: mark.unicodeScalars), line.prefix(while: { $0 == " " }).count <= 3,
            line.count <= Self.line
        else { return nil }
        var rest = said.dropFirst(mark.unicodeScalars.count)
        while let last = rest.last, isGap(last) { rest.removeLast() }
        guard rest.last == "}" else { return nil }
        rest.removeLast()
        rest = rest.drop(while: isGap)
        var all = [String: Scalars]()
        while !rest.isEmpty {
            let name = rest.prefix { ("a"..."z").contains($0) }
            rest = rest[name.endIndex...]
            guard !name.isEmpty, rest.starts(with: "=\"".unicodeScalars) else { return nil }
            rest = rest.dropFirst(2)
            guard let end = rest.firstIndex(of: "\"") else { return nil }
            let value = rest[..<end]
            let after = rest[rest.index(after: end)...]
            rest = after.drop(while: isGap)
            guard !value.contains(where: { $0 == "\\" || $0.properties.generalCategory == .control }),
                all.updateValue(value, forKey: String(name)) == nil,
                rest.isEmpty || rest.startIndex != after.startIndex
            else { return nil }
        }
        guard let file = all["file"], isFile(file) else { return nil }
        let title = trimmed(all["title"] ?? Scalars())
        guard title.count <= Self.title else { return nil }
        return DrawnPage(file: String(file), title: title.isEmpty ? called(String(file)) : String(title))
    }

    fileprivate static func isGap(_ one: Unicode.Scalar) -> Bool { one == " " || one == "\t" }

    fileprivate static func trimmed(_ text: Scalars) -> Scalars {
        let words = text.drop { $0.properties.isWhitespace }
        guard let last = words.lastIndex(where: { !$0.properties.isWhitespace }) else { return words[words.endIndex...] }
        return words[...last]
    }

    /// Whether this is the name of a page's file: letters, marks and digits of any script, `.`, `_` and
    /// `-`, a letter or digit first; none that leads out of its folder, and none a system keeps for
    /// something else.
    private static func isFile(_ name: Scalars) -> Bool {
        let ending = ".html".unicodeScalars
        guard name.count <= Self.name, name.count > ending.count, name.suffix(ending.count).elementsEqual(ending) else {
            return false
        }
        let base = name.dropLast(ending.count)
        guard let first = base.first, isLetterOrDigit(first), !zip(name, name.dropFirst()).contains(where: { $0 == "." && $1 == "." })
        else { return false }
        return base.allSatisfy { isLetterOrDigit($0) || $0 == "." || $0 == "_" || $0 == "-" || isMark($0) }
            && !isKeptByWindows(String(base.prefix { $0 != "." }))
    }

    private static func isLetterOrDigit(_ one: Unicode.Scalar) -> Bool {
        if one.isASCII { return ("a"..."z").contains(one) || ("A"..."Z").contains(one) || ("0"..."9").contains(one) }
        return one.properties.isAlphabetic
            || [.decimalNumber, .letterNumber, .otherNumber].contains(one.properties.generalCategory)
    }

    /// A mark that is written on the letter before it, and nothing that only joins letters or turns them.
    private static func isMark(_ one: Unicode.Scalar) -> Bool {
        let joins = [0x200c...0x200d, 0x1f3fb...0x1f3ff, 0xe0000...0xe007f].contains { $0.contains(Int(one.value)) }
        guard !one.isASCII, !joins else { return false }
        var letter = "a"
        letter.unicodeScalars.append(one)
        return letter.count == 1
    }

    /// A name Windows gives to a device, whatever ends it: a page may be written on a disk of its.
    private static func isKeptByWindows(_ base: String) -> Bool {
        let base = base.lowercased()
        if ["con", "prn", "aux", "nul"].contains(base) { return true }
        return ["com", "lpt"].contains { of in
            base.hasPrefix(of) && base.count == 4 && base.last.map("0123456789¹²³".contains) == true
        }
    }

    /// What a page without a title goes by: its file's name, without the four letters at its end that
    /// make it a new one.
    private static func called(_ file: String) -> String {
        let name = file.unicodeScalars.dropLast(5)
        guard let sign = name.lastIndex(where: { $0 == "-" || $0 == "_" || $0 == "." }), sign > name.startIndex else {
            return String(name)
        }
        let tail = name[name.index(after: sign)...]
        let isNumber = tail.count == 4 && tail.allSatisfy { ("0"..."9").contains($0) || ("a"..."f").contains($0) }
        return String(isNumber ? name[..<sign] : name)
    }

    /// Whether `line`, the last of words that still come, may yet become one that shows a page.
    private static func isBegun(_ line: Scalars) -> Bool {
        let said = line.drop { $0 == " " }
        guard said.first == ":", line.prefix(while: { $0 == " " }).count <= 3, !line.contains("\r"),
            line.count <= Self.line
        else { return false }
        return mark.unicodeScalars.starts(with: said) || said.starts(with: mark.unicodeScalars)
    }

    // MARK: Where it stands

    /// A text line by line, each with its end, and the page it shows: in no code, list or quote, and
    /// `most` in all.
    fileprivate struct Lines {
        private var rest: Substring
        /// The signs that opened the code the next line is in, and from which column on it is code of a
        /// list's item.
        private(set) var code: (signs: Scalars, from: Int)?
        /// Where the words of the list's item begin that the next line may be in.
        private var item = 0
        /// Whether the line before had nothing in it.
        private var gap = true
        private var shown = 0

        init(_ text: Substring) { rest = text }

        mutating func next() -> (line: Scalars, page: DrawnPage?)? {
            guard !rest.isEmpty else { return nil }
            let end = rest.utf8.firstIndex(of: 10).map(rest.utf8.index(after:)) ?? rest.endIndex
            let line = rest[..<end].unicodeScalars
            rest = rest[end...]
            return (line, page(line))
        }

        private mutating func page(_ line: Scalars) -> DrawnPage? {
            let said = trimmed(line)
            let indent = line.prefix { $0 == " " }.count
            let signs = said.prefix { $0 == "`" || $0 == "~" }
            let after = said[signs.endIndex...]
            let isFence = indent <= 3 && signs.count >= 3 && signs.allSatisfy { $0 == signs.first }
            if let (opened, from) = code {
                if said.isEmpty || indent >= from {
                    if isFence, after.isEmpty, signs.first == opened.first, signs.count >= opened.count { code = nil }
                    return nil
                }
                // Out of the item it was in.
                (code, item) = (nil, 0)
            }
            let gap = gap
            self.gap = said.isEmpty
            if said.isEmpty { return nil }
            let isWithin = item > 0 && indent >= item
            if isFence, signs.first == "~" || !after.contains("`") {
                if !isWithin { item = 0 }
                code = (signs, item)
                return nil
            }
            if isWithin { return nil }
            if let words = Self.item(line) {
                item = words
                return nil
            }
            let page = shown < most ? named(line) : nil
            // A line right under an item's words goes on with them.
            if page != nil || gap || said.first == ">" || said.first == "#" || Self.isRule(said) { item = 0 }
            shown += page == nil ? 0 : 1
            return page
        }

        /// Whether it is a line across the page.
        private static func isRule(_ said: Scalars) -> Bool {
            guard let first = said.first, first == "-" || first == "*" || first == "_" else { return false }
            return said.allSatisfy { $0 == first || isGap($0) } && said.count { $0 == first } >= 3
        }

        /// Where the words of a list's item begin that `line` begins with.
        private static func item(_ line: Scalars) -> Int? {
            var said = line
            while let last = said.last, last.properties.isWhitespace { said.removeLast() }
            let indent = said.prefix { $0 == " " }.count
            said = said.dropFirst(indent)
            guard let first = said.first else { return nil }
            let digits = said.prefix { ("0"..."9").contains($0) }.count
            var sign = 0
            if digits == 0 {
                sign = first == "-" || first == "*" || first == "+" ? 1 : 0
            } else if digits <= 9, let next = said.dropFirst(digits).first, next == "." || next == ")" {
                sign = digits + 1
            }
            guard sign > digits, !isRule(said) else { return nil }
            let rest = said.dropFirst(sign)
            let blanks = rest.prefix(while: isGap).count
            guard blanks > 0 || rest.isEmpty else { return nil }
            return indent + sign + ((1...4).contains(blanks) ? blanks : 1)
        }
    }
}

/// The blocks of an answer as it grows, the pages it shows among them: the words before, between and
/// after them are read each as a text of its own, and only the last of them goes on.
public struct AnswerReading: Sendable {
    private var words = [MarkdownReading()]

    public init() {}

    /// `pages`: whether these are the words of an answer; a thought's and a plan's show none.
    public mutating func blocks(of text: String, open: Bool = false, pages: Bool = true) -> [MarkdownBlock] {
        guard pages else { return words[0].blocks(of: text, open: open) }
        let shown = open ? ChatVisual.coming(text) : text[...]
        let placed = ChatVisual.placed(shown)
        if words.count > placed.count + 1 { words.removeLast(words.count - placed.count - 1) }
        while words.count <= placed.count { words.append(MarkdownReading()) }
        guard !placed.isEmpty else { return words[0].blocks(of: String(shown), open: open) }
        var all = [MarkdownBlock]()
        var from = shown.startIndex
        for (at, one) in placed.enumerated() {
            all += words[at].blocks(of: String(shown[from..<one.line.lowerBound]))
            all.append(.page(one.page))
            from = one.line.upperBound
        }
        return all + words[placed.count].blocks(of: String(shown[from...]), open: open)
    }
}

extension ChatItem {
    /// It is an answer's words, which may show pages: no thought and no plan.
    public var isAnswer: Bool { kind == "text" && self["plan"]?.bool != true }

    /// What it says as it is drawn, the pages and the pictures of an answer among it.
    public var blocks: [MarkdownBlock] {
        isAnswer
            ? ShownPicture.placed(ChatVisual.blocks(text, open: open), of: self) : ChatMarkdown.blocks(text, open: open)
    }
}
