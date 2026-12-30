import Foundation

/// A piece of text with one style, as a chat's Markdown gives it.
public struct MarkdownSpan: Equatable, Sendable {
    public var text: String
    public var bold = false
    public var italic = false
    public var strike = false
    public var code = false
    /// Lower and higher than the words beside it, underlined, marked, and small: what small HTML says of words.
    public var sub = false, sup = false, under = false, mark = false, small = false
    /// The name of a note at the foot of the answer (`MarkdownNote`), as `[^1]`: its link leads there.
    public var note = false
    /// "" while the link is still being written.
    public var link: String?
    /// The formula it is, without its signs: its text has them, for where
    /// nothing draws it.
    public var formula: String?
    /// The words of a picture, `![words](target)`: a link to it, where nothing
    /// shows it. One without words has its target for them.
    public var picture = false
    /// The words of one that stands in a link, `[![Build](build.svg)](…)`: they lead where that does.
    public var badge = false
    /// Which of its line breaks were meant, and no line that was full: those after two blanks or a backslash, and
    /// `<br>`. By their place in its text, in UTF-16.
    public var breaks = [Int]()

    public init(
        _ text: String, bold: Bool = false, italic: Bool = false, strike: Bool = false, code: Bool = false,
        link: String? = nil, formula: String? = nil
    ) {
        self.text = text
        self.bold = bold
        self.italic = italic
        self.strike = strike
        self.code = code
        self.link = link
        self.formula = formula
    }

    /// Whether the two are read as one. A formula is always one of its own, and so is a picture.
    func sameStyle(_ other: Self) -> Bool {
        bold == other.bold && italic == other.italic && strike == other.strike && code == other.code
            && sub == other.sub && sup == other.sup && under == other.under && mark == other.mark && small == other.small
            && link == other.link && formula == nil && other.formula == nil && !picture && !other.picture
            && !note && !other.note && badge == other.badge
    }

    /// The same words with those of `other` behind them.
    mutating func add(_ other: Self) {
        let long = other.breaks.isEmpty ? 0 : text.utf16.count
        breaks += other.breaks.map { $0 + long }
        text += other.text
    }
}

public struct MarkdownItem: Equatable, Sendable {
    /// A box: checked or not; nil without one.
    public var check: Bool?
    public var blocks: [MarkdownBlock]
}

/// The blocks of a chat's Markdown, the subset every Moonship client reads
/// (`crates/moonship/tests/markdown/cases.json`).
public indirect enum MarkdownBlock: Equatable, Sendable {
    case paragraph([MarkdownSpan])
    case heading(level: Int, spans: [MarkdownSpan])
    /// `open`: its fence is still to close, in a text that streams. `file`: the
    /// one its fence names, "" where it names none.
    case code(lang: String, text: String, open: Bool, file: String)
    /// A formula on lines of its own, between `$$` and `$$` or `\[` and
    /// `\]`: what stands between the signs, and all of it as written.
    case formula(text: String, written: String)
    case quote([MarkdownBlock])
    /// A remark set apart from the words around it, by what it is.
    case callout(MarkdownRemark, [MarkdownBlock])
    /// A part that folds: its title, empty where it has none, whether it is open at first, and what is in it.
    case folded(title: [MarkdownSpan], open: Bool, blocks: [MarkdownBlock])
    /// What `[^1]: …` says for the `[^1]` in the words, where that was written.
    case notes([MarkdownNote])
    case list(ordered: Bool, start: Int, items: [MarkdownItem])
    case rule
    /// Alignment per column: none, left, center or right.
    case table(align: [String], head: [[MarkdownSpan]], rows: [[[MarkdownSpan]]])
    /// A page that its agent drew, in an answer alone (`ChatVisual`).
    case page(DrawnPage)
    /// Pictures alone in their paragraph, which an answer shows there (`ShownPicture`): no Markdown makes them.
    case pictures([ShownPicture])
}

/// On which lines of the text a block was written, or an item of a list:
/// the first and the last, counted from 1 in the whole text, wherever it is.
/// A blank line is no block's, and one at an item's end not the item's.
public struct MarkdownPlace: Equatable, Sendable {
    public let from: Int
    public let to: Int
    /// Those of the blocks in a quote, a remark, a part that folds, or in an item.
    public var blocks = [MarkdownPlace]()
    /// Those of a list's items, or of notes.
    public var items = [MarkdownPlace]()

    public var lines: ClosedRange<Int> { from...to }
}

public enum ChatMarkdown {
    /// Quotes and lists together, and spans: deeper marks are text.
    static let deepest = 8

    /// `open`: the text still streams, and only its end is unfinished.
    public static func blocks(_ source: String, open: Bool = false) -> [MarkdownBlock] {
        placed(source, open: open).blocks
    }

    /// Its words as one paragraph: the marks within a line are read, and
    /// nothing at a line's start makes a list or a heading of it.
    public static func inline(_ text: String) -> [MarkdownSpan] {
        MarkdownNotes.settled(Spans(Array(text), pipes: []).read(open: false))
    }

    /// The lines of a text, as they are counted and quoted.
    public static func lines(_ source: String) -> [String] {
        source.components(separatedBy: "\n").map { line in line.hasSuffix("\r") ? String(line.dropLast()) : line }
    }

    /// Its blocks, and for each of them its place in the text.
    public static func placed(
        _ source: String, open: Bool = false
    ) -> (blocks: [MarkdownBlock], places: [MarkdownPlace]) { placed(source, open: open, first: 1) }

    /// `first`: the number of its first line in the whole text.
    static func placed(
        _ source: String, open: Bool, first: Int
    ) -> (blocks: [MarkdownBlock], places: [MarkdownPlace]) {
        var lines = lines(source)
        if open { holdBack(&lines) }
        let read = Blocks(lines: lines, first: first, open: open, depth: 0).read()
        return source.contains("[^") ? (MarkdownNotes.settled(read.blocks, open: open), read.places) : read
    }

    /// Takes from the end of a text that streams what may still become something else than it
    /// looks like: a line that is only begun; an item's words where they are only such a mark
    /// yet, as the `*` of a bold word, which would be a list in the item; and the number of a
    /// list's next item before its dot. The answer would grow by a row there and lose it again
    /// with the next word.
    private static func holdBack(_ lines: inout [String]) {
        guard let last = lines.last else { return }
        let isMark = { (words: String) in (1...2).contains(words.count) && words.allSatisfy { "`~-*_+=".contains($0) } }
        if isMark(last.trimmingCharacters(in: .whitespaces)) || MarkdownInsight.isBegun(last) || MarkdownFolded.isBegun(last)
            || MarkdownNotes.isBegun(last) || isNextNumber(last, after: lines.dropLast())
        {
            lines.removeLast()
            return
        }
        var words = last.trimmingCharacters(in: .whitespaces)
        let whole = words
        for _ in 0..<deepest {
            guard let mark = ListMark(words), !mark.rest.isEmpty else { break }
            words = mark.rest.trimmingCharacters(in: .whitespaces)
            if words.count > 3, ["[ ]", "[x]", "[X]"].contains(words.prefix(3)), words.dropFirst(3).first.map({ " \t".contains($0) }) == true {
                words = words.dropFirst(3).trimmingCharacters(in: .whitespaces)
            }
        }
        guard words != whole, isMark(words), let end = last.lastIndex(where: { !$0.isWhitespace }) else { return }
        lines[lines.count - 1] = String(last[...end].dropLast(words.count))
    }

    /// Whether a line is only a number yet, after a numbered list that it may go on.
    private static func isNextNumber(_ line: String, after before: ArraySlice<String>) -> Bool {
        let digits = line.trimmingCharacters(in: .whitespaces)
        guard (1...9).contains(digits.count), digits.allSatisfy({ $0.isASCII && $0.isNumber }) else { return false }
        for at in before.indices.reversed() {
            let line = before[at]
            if let mark = ListMark(String(text(of: line))) {
                if mark.ordered { return true }
            } else if !isBlank(line), spaces(line) == 0, at == 0 || isBlank(before[at - 1]) {
                // A paragraph of its own: no list goes on past it.
                return false
            }
        }
        return false
    }

    /// Its first words without their marks, in one line: for a row that says
    /// what an answer is about.
    public static func line(_ source: String, most: Int = 384) -> String {
        words(blocks(String(source.prefix(most)), open: source.count > most))
            .split(whereSeparator: \.isWhitespace).joined(separator: " ")
    }

    /// The file that the words behind a fence name, as agents write it: `rust:src/a.rs`,
    /// `src/a.rs`, `rust title="src/a.rs"` (also `file=`, `filename=`, `path=`); "" where
    /// they name none. As the window's `named` (`talk/markdown.rs`).
    static func file(_ info: String) -> String {
        func isPath(_ word: Substring) -> Bool {
            guard !word.contains(where: { "=\"'`".contains($0) }) else { return false }
            if word.contains("/") { return true }
            guard let dot = word.lastIndex(of: "."), dot != word.startIndex else { return false }
            let end = word[word.index(after: dot)...]
            return (1...8).contains(end.count) && end.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber) }
        }
        for key in ["title=", "file=", "filename=", "path="] {
            guard let place = info.range(of: key),
                place.lowerBound == info.startIndex || info[info.index(before: place.lowerBound)].isWhitespace
            else { continue }
            let rest = info[place.upperBound...]
            let value =
                if let quote = rest.first, quote == "\"" || quote == "'" {
                    rest.dropFirst().prefix { $0 != quote }
                } else {
                    rest.prefix { !$0.isWhitespace }
                }
            let named = value.trimmingCharacters(in: .whitespaces)
            if !named.isEmpty { return named }
        }
        let first = info.prefix { !$0.isWhitespace }
        if let colon = first.firstIndex(of: ":") {
            let (lang, name) = (first[..<colon], first[first.index(after: colon)...])
            if !lang.isEmpty, !lang.contains("/"), !lang.contains("."), isPath(name) { return String(name) }
        }
        return isPath(first) ? String(first) : ""
    }

    private static func words(_ blocks: [MarkdownBlock]) -> String {
        func said(_ spans: [MarkdownSpan]) -> String { spans.map { $0.note ? "" : $0.formula ?? $0.text }.joined() }
        return blocks.map { block in
            switch block {
            case .paragraph(let spans), .heading(_, let spans): said(spans)
            case .code(_, let text, _, _), .formula(let text, _): text
            case .quote(let inside), .callout(_, let inside): words(inside)
            case .folded(let title, _, let inside): said(title) + " " + words(inside)
            case .notes(let notes): words(notes.flatMap(\.blocks))
            // Its items stand under each other: in a line they need a sign between them.
            case .list(_, _, let items): items.map { words($0.blocks) }.joined(separator: " · ")
            case .rule, .page, .pictures: ""
            case .table(_, let head, let rows): ([head] + rows).joined().map(said).joined(separator: " · ")
            }
        }.joined(separator: " ")
    }
}

/// The blocks of a text that grows, as an answer that is being written: with each word they are
/// read again only from where that can change them.
public struct MarkdownReading: Sendable {
    private var text = ""
    private var open = false
    private var blocks = [MarkdownBlock]()
    private var places = [MarkdownPlace]()

    public init() {}

    public mutating func blocks(of text: String, open: Bool = false) -> [MarkdownBlock] {
        if open == self.open, text == self.text { return blocks }
        // Which names in the words are those of notes is told by all of them.
        let kept = self.open && Self.isBegun(text, with: self.text) && !text.contains("[^") ? over : 0
        let line = kept > 0 ? places[kept].from : 1
        let rest = kept > 0 ? Self.lines(of: text, from: line) : text
        let read = ChatMarkdown.placed(rest, open: open, first: line)
        blocks = Array(blocks[..<kept]) + read.blocks
        places = Array(places[..<kept]) + read.places
        (self.text, self.open) = (text, open)
        return blocks
    }

    /// How many of the first blocks stay as they are, whatever comes. Only a list goes on over a
    /// blank line, and whether it does is told by the line behind that: so they end where a blank
    /// line stands before a block that is not the last.
    private var over: Int {
        guard blocks.count > 2 else { return 0 }
        return (1...blocks.count - 2).last { places[$0].from > places[$0 - 1].to + 1 } ?? 0
    }

    private static func isBegun(_ text: String, with start: String) -> Bool {
        text.utf8.withContiguousStorageIfAvailable { whole in
            start.utf8.withContiguousStorageIfAvailable { part in
                guard let one = whole.baseAddress, let other = part.baseAddress else { return part.isEmpty }
                return whole.count >= part.count && memcmp(one, other, part.count) == 0
            } ?? false
        } ?? false
    }

    private static func lines(of text: String, from line: Int) -> String {
        var (at, left) = (text.utf8.startIndex, line - 1)
        while left > 0, let end = text.utf8[at...].firstIndex(of: 10) { (at, left) = (text.utf8.index(after: end), left - 1) }
        return String(text[at...])
    }
}

/// The column where a line's text starts; a tab counts to the next multiple of four.
func spaces(_ line: String) -> Int {
    var column = 0
    for character in line {
        if character == " " {
            column += 1
        } else if character == "\t" {
            column += 4 - column % 4
        } else {
            break
        }
    }
    return column
}

/// The line without its leading spaces and tabs.
func text(of line: String) -> Substring { line.drop { $0 == " " || $0 == "\t" } }
func isBlank(_ line: String) -> Bool { line.allSatisfy { $0 == " " || $0 == "\t" } }
/// The line without up to `count` columns of its leading space; a tab cut
/// in two leaves the rest of its columns as spaces. Other tabs stay.
func dropping(_ count: Int, of line: String) -> String {
    var column = 0
    var index = line.startIndex
    while index < line.endIndex, column < count {
        let character = line[index]
        if character == " " {
            column += 1
        } else if character == "\t" {
            let width = 4 - column % 4
            if column + width > count {
                return String(repeating: " ", count: column + width - count) + line[line.index(after: index)...]
            }
            column += width
        } else {
            break
        }
        index = line.index(after: index)
    }
    return String(line[index...])
}

/// A list mark at the start of a line.
private struct ListMark {
    let indent: Int
    let ordered: Bool
    let number: Int
    /// The column where the item's content starts.
    let content: Int
    /// What follows the mark on its line.
    let rest: String

    init?(_ line: String) {
        let lead = spaces(line)
        guard lead <= 3 else { return nil }
        let body = Array(dropping(lead, of: line))
        var length: Int
        if let first = body.first, "-*+".contains(first) {
            ordered = false
            number = 0
            length = 1
        } else {
            let digits = body.prefix { $0.isASCII && $0.isNumber }
            guard (1...9).contains(digits.count), body.count > digits.count, ".)".contains(body[digits.count]) else {
                return nil
            }
            ordered = true
            number = Int(String(digits)) ?? 0
            length = digits.count + 1
        }
        // Between the mark and the words, in columns: a tab goes on to the
        // next multiple of four.
        let after = body.dropFirst(length)
        let blanks = after.prefix { $0 == " " || $0 == "\t" }
        guard after.isEmpty || !blanks.isEmpty else { return nil }
        let words = after.dropFirst(blanks.count)
        let room = blanks.reduce(lead + length) { $0 + ($1 == " " ? 1 : 4 - $0 % 4) } - lead - length
        let gap = words.isEmpty || room > 4 ? 1 : room
        indent = lead
        content = lead + length + gap
        rest = words.isEmpty ? "" : String(repeating: " ", count: room - gap) + String(words)
    }
}

/// A table's cell: its letters, and which of them are a `|` that was
/// written `\|`.
private struct Cell {
    var text = [Character]()
    var pipes = Set<Int>()

    /// Without the spaces at its two ends.
    var trimmed: Self {
        let lead = text.prefix(while: \.isWhitespace).count
        let end = text.lastIndex { !$0.isWhitespace }.map { $0 + 1 } ?? lead
        return Self(text: Array(text[lead..<end]), pipes: lead == 0 ? pipes : Set(pipes.map { $0 - lead }))
    }
}

private struct Blocks {
    let lines: [String]
    /// The number of the first of them in the whole text: each of a quote or
    /// an item is one line there.
    let first: Int
    let open: Bool
    let depth: Int

    private static let signs = [(open: "$$", close: "$$"), (open: "\\[", close: "\\]")]

    /// The formula that the signs at the start of a line begin, and the line
    /// after it: nothing stands beside its signs, no line in it is blank, and
    /// it does close. `none` is, for each pair of signs, the line before which
    /// none that begins closes on another.
    private func formula(_ at: Int, _ none: inout [Int]) -> (block: MarkdownBlock, next: Int)? {
        let body = text(of: lines[at])
        guard let pair = Self.signs.firstIndex(where: { body.hasPrefix($0.open) }), spaces(lines[at]) <= 3 else {
            return nil
        }
        let close = Self.signs[pair].close
        // Whether the sign that closes stands at a line's end, or elsewhere
        // in it; nil without one.
        func closes(_ line: Substring) -> Bool? {
            line.range(of: close, options: .literal).map { $0.upperBound == line.endIndex }
        }
        var written = [lines[at].trimmingCharacters(in: .whitespaces)]
        var inner = written[0].dropFirst(2)
        while closes(inner) == nil {
            let next = at + written.count
            guard next >= none[pair], next < lines.count else {
                none[pair] = max(none[pair], next)
                return nil
            }
            written.append(lines[next].trimmingCharacters(in: .whitespaces))
            inner = Substring(written[written.count - 1])
            if inner.isEmpty || closes(inner) == false {
                none[pair] = next
                return nil
            }
        }
        guard closes(inner) == true else { return nil }
        let whole = written.joined(separator: "\n")
        let said = whole.dropFirst(2).dropLast(2).trimmingCharacters(in: .whitespacesAndNewlines)
        // `\[!NOTE\]` is the mark of a remark, written so that it is none.
        guard !said.isEmpty, pair == 0 || MarkdownRemark.marked("[\(said)]") == nil else { return nil }
        return (.formula(text: said, written: whole), at + written.count)
    }

    func read() -> (blocks: [MarkdownBlock], places: [MarkdownPlace]) {
        var blocks = [MarkdownBlock]()
        var none = [0, 0]
        var places = [MarkdownPlace]()
        // Where the parts that fold end, once it was looked for.
        var folds: MarkdownFolded.Ends?
        let isDeep = depth >= ChatMarkdown.deepest
        var at = 0
        while at < lines.count {
            let line = lines[at]
            if isBlank(line) {
                at += 1
                continue
            }
            let last = at == lines.count - 1
            let from = first + at
            var inside: MarkdownPlace?
            if let fence = fence(at) {
                blocks.append(fence.block)
                at = fence.next
            } else if let formula = formula(at, &none) {
                blocks.append(formula.block)
                at = formula.next
            } else if let heading = heading(line) {
                blocks.append(.heading(level: heading.level, spans: spans(Array(heading.text), end: last)))
                at += 1
            } else if rule(line) {
                blocks.append(.rule)
                at += 1
            } else if !isDeep, let blanks = MarkdownInsight.begins(line, open: open && last) {
                let (inner, next) = MarkdownInsight.lines(lines, from: at + 1, blanks: blanks, open: open)
                let said = Blocks(lines: inner, first: from + 1, open: open && next == nil, depth: depth + 1).read()
                blocks.append(.callout(.insight, said.blocks))
                at = next ?? lines.count
                inside = MarkdownPlace(from: from, to: first + at - 1, blocks: said.places)
            } else if !isDeep, let part = MarkdownFolded(lines, at: at, &folds, open: open) {
                at = part.next
                if part.comes { continue }
                let inner = Blocks(
                    lines: part.lines, first: first + part.first, open: open && !part.isClosed, depth: depth + 1
                ).read()
                blocks.append(
                    .folded(title: spans(Array(part.title), end: part.more), open: part.isOpen, blocks: inner.blocks))
                inside = MarkdownPlace(from: from, to: first + at - 1, blocks: inner.places)
                if let after = part.after, let place = inside {
                    // What stands behind its end is a paragraph of its own.
                    let rest = Blocks(lines: [after], first: place.to, open: open && at == lines.count, depth: depth + 1)
                        .read()
                    blocks += rest.blocks
                    places += [place] + rest.places
                    continue
                }
            } else if !isDeep, quoted(line) != nil {
                var inner = [String]()
                while at < lines.count, let rest = quoted(lines[at]) {
                    inner.append(rest)
                    at += 1
                }
                let isOpen = open && at == lines.count
                let marked = inner.firstIndex { !isBlank($0) }
                let remark = marked.flatMap { MarkdownRemark.marked(inner[$0]) }
                // Its mark is not shown, nor while it is being written.
                var skips = remark != nil ? marked.map { $0 + 1 } ?? 0 : 0
                if isOpen, remark == nil, let marked, marked + 1 == inner.count, MarkdownRemark.half(inner[marked]) {
                    skips = inner.count
                }
                let quote = Blocks(
                    lines: Array(inner[skips...]), first: from + skips, open: isOpen, depth: depth + 1
                ).read()
                blocks.append(remark.map { .callout($0, quote.blocks) } ?? .quote(quote.blocks))
                inside = MarkdownPlace(from: from, to: first + at - 1, blocks: quote.places)
            } else if !isDeep, MarkdownNotes.begins(line) != nil {
                var (notes, items) = ([MarkdownNote](), [MarkdownPlace]())
                while at < lines.count, let note = MarkdownNotes.begins(lines[at]) {
                    let (inner, next) = MarkdownNotes.lines(lines, at: at, says: note.says) { interrupts($0, &none) }
                    let said = Blocks(
                        lines: inner, first: first + at, open: open && next == lines.count, depth: depth + 1
                    ).read()
                    notes.append(MarkdownNote(name: note.name, blocks: said.blocks))
                    items.append(MarkdownPlace(from: first + at, to: first + next - 1, blocks: said.places))
                    at = next
                    // The next may stand after an empty line.
                    guard let then = (next..<lines.count).first(where: { !isBlank(lines[$0]) }),
                        MarkdownNotes.begins(lines[then]) != nil
                    else { break }
                    at = then
                }
                blocks.append(.notes(notes))
                inside = MarkdownPlace(from: from, to: items.last?.to ?? from, items: items)
            } else if !isDeep, let mark = ListMark(line) {
                let list = list(at, mark, &none)
                blocks.append(list.block)
                at = list.next
                inside = list.place
            } else if let table = table(at) {
                blocks.append(table.block)
                at = table.next
            } else {
                var text = [Character]()
                // Where a line ends that two blanks do not let go on.
                var breaks = Set<Int>()
                while at < lines.count, !isBlank(lines[at]), text.isEmpty || !interrupts(at, &none) {
                    if !text.isEmpty {
                        if lines[at - 1].hasSuffix("  ") { breaks.insert(text.count) }
                        text.append("\n")
                    }
                    text += lines[at].trimmingCharacters(in: .whitespaces)
                    at += 1
                }
                blocks.append(.paragraph(spans(text, breaks: breaks, end: at == lines.count)))
            }
            places.append(inside ?? MarkdownPlace(from: from, to: first + at - 1))
        }
        return (blocks, places)
    }

    /// Inline spans; only the very end of the text is open.
    private func spans(
        _ text: [Character], pipes: Set<Int> = [], breaks: Set<Int> = [], end: Bool
    ) -> [MarkdownSpan] {
        Spans(text, pipes: pipes, breaks: breaks).read(open: open && end)
    }

    private func spans(_ cell: Cell, end: Bool) -> [MarkdownSpan] { spans(cell.text, pipes: cell.pipes, end: end) }

    /// Whether the line at `at` starts a block that ends a paragraph.
    private func interrupts(_ at: Int, _ none: inout [Int]) -> Bool {
        let line = lines[at]
        if fence(at) != nil || formula(at, &none) != nil || heading(line) != nil || rule(line) || apart(line) { return true }
        if depth < ChatMarkdown.deepest, quoted(line) != nil { return true }
        if depth < ChatMarkdown.deepest, let mark = ListMark(line), !mark.rest.isEmpty,
            !mark.ordered || mark.number == 1
        {
            return true
        }
        return tableHead(at) != nil
    }

    /// Whether a line begins what stands apart from the words, or a paragraph of its own where it does not come to be
    /// that.
    private func apart(_ line: String) -> Bool {
        depth < ChatMarkdown.deepest
            && (MarkdownInsight.interrupts(line) || MarkdownFolded.interrupts(line) || MarkdownNotes.begins(line) != nil)
    }

    private func quoted(_ line: String) -> String? {
        guard spaces(line) <= 3 else { return nil }
        let body = text(of: line)
        guard body.first == ">" else { return nil }
        let after = body.dropFirst()
        return String(after.first == " " ? after.dropFirst() : after)
    }

    private func heading(_ line: String) -> (level: Int, text: String)? {
        guard spaces(line) <= 3 else { return nil }
        let body = text(of: line)
        let marks = body.prefix { $0 == "#" }.count
        guard (1...6).contains(marks) else { return nil }
        let after = body.dropFirst(marks)
        guard after.isEmpty || after.first == " " || after.first == "\t" else { return nil }
        var text = after.trimmingCharacters(in: .whitespaces)
        // A closing run of # after a space goes.
        if text.allSatisfy({ $0 == "#" }) {
            text = ""
        } else if let space = text.lastIndex(of: " "), text[text.index(after: space)...].allSatisfy({ $0 == "#" }) {
            text = String(text[..<space]).trimmingCharacters(in: .whitespaces)
        }
        return (marks, text)
    }

    private func rule(_ line: String) -> Bool {
        if line.contains("<") {
            return ["<hr>", "<hr/>", "<hr />"].contains(line.trimmingCharacters(in: .whitespaces).lowercased())
        }
        guard spaces(line) <= 3 else { return false }
        let marks = line.filter { $0 != " " && $0 != "\t" }
        guard marks.count >= 3, let mark = marks.first, "-*_".contains(mark) else { return false }
        return marks.allSatisfy { $0 == mark }
    }

    private func fence(_ at: Int) -> (block: MarkdownBlock, next: Int)? {
        let line = lines[at]
        let lead = spaces(line)
        guard lead <= 3 else { return nil }
        let body = Substring(dropping(lead, of: line))
        guard let mark = body.first, mark == "`" || mark == "~" else { return nil }
        let size = body.prefix { $0 == mark }.count
        guard size >= 3 else { return nil }
        let info = body.dropFirst(size)
        if mark == "`" && info.contains("`") { return nil }
        let lang = info.split(whereSeparator: { $0 == " " || $0 == "\t" }).first.map(String.init) ?? ""
        let file = ChatMarkdown.file(info.trimmingCharacters(in: .whitespaces))
        var content = [String]()
        var next = at + 1
        while next < lines.count {
            let candidate = lines[next]
            let close = text(of: candidate)
            if spaces(candidate) <= 3, close.prefix(while: { $0 == mark }).count >= size,
                close.drop(while: { $0 == mark }).allSatisfy({ $0 == " " })
            {
                return (.code(lang: lang, text: content.joined(separator: "\n"), open: false, file: file), next + 1)
            }
            content.append(dropping(lead, of: candidate))
            next += 1
        }
        return (.code(lang: lang, text: content.joined(separator: "\n"), open: open, file: file), next)
    }

    private func list(
        _ start: Int, _ head: ListMark, _ none: inout [Int]
    ) -> (block: MarkdownBlock, place: MarkdownPlace, next: Int) {
        var items = [MarkdownItem]()
        var places = [MarkdownPlace]()
        var at = start
        var mark = head
        while true {
            let from = first + at
            var own = [mark.rest]
            var text = !mark.rest.isEmpty
            at += 1
            items: while at < lines.count {
                let line = lines[at]
                if isBlank(line) {
                    // Past blank lines while the item, or the list, goes on.
                    var next = at
                    while next < lines.count, isBlank(lines[next]) { next += 1 }
                    guard next < lines.count, spaces(lines[next]) >= mark.content else { break items }
                    own += Array(repeating: "", count: next - at)
                    at = next
                    text = false
                    continue
                }
                let lead = spaces(line)
                if lead >= mark.content {
                    own.append(dropping(mark.content, of: line))
                    text = true
                } else if let nested = ListMark(line), nested.indent > mark.indent {
                    own.append(dropping(lead, of: line))
                    text = true
                } else if text, ListMark(line) == nil, !startsBlock(at, &none) {
                    own.append(line.trimmingCharacters(in: .whitespaces))
                } else {
                    break items
                }
                at += 1
            }
            var check: Bool?
            if let box = own.first?.prefix(3), ["[ ]", "[x]", "[X]"].contains(box),
                own[0].count == 3 || own[0].dropFirst(3).first == " "
            {
                check = box != "[ ]"
                own[0] = String(own[0].dropFirst(own[0].count == 3 ? 3 : 4))
            }
            let inner = Blocks(lines: own, first: from, open: open && at == lines.count, depth: depth + 1).read()
            items.append(MarkdownItem(check: check, blocks: inner.blocks))
            places.append(MarkdownPlace(from: from, to: from + own.count - 1, blocks: inner.places))
            // The list goes on, past blank lines, while the next mark is of the same kind.
            var next = at
            while next < lines.count, isBlank(lines[next]) { next += 1 }
            guard next < lines.count, let following = ListMark(lines[next]), following.ordered == head.ordered,
                following.indent <= mark.indent || following.indent <= 3, !rule(lines[next])
            else { break }
            at = next
            mark = following
        }
        let place = MarkdownPlace(from: first + start, to: places.last?.to ?? first + start, items: places)
        return (.list(ordered: head.ordered, start: head.ordered ? head.number : 0, items: items), place, at)
    }

    private func startsBlock(_ at: Int, _ none: inout [Int]) -> Bool {
        let line = lines[at]
        return fence(at) != nil || formula(at, &none) != nil || heading(line) != nil || rule(line)
            || quoted(line) != nil || ListMark(line) != nil || apart(line)
    }

    // MARK: Tables

    /// The cells that rows shorter than their table's head are given, all
    /// together: rows past that are text.
    private static let mostGiven = 10_000

    private func cells(_ line: String) -> [Cell] {
        var row = line.trimmingCharacters(in: .whitespaces)
        if row.hasPrefix("|") { row.removeFirst() }
        if row.hasSuffix("|") && !row.hasSuffix("\\|") { row.removeLast() }
        var cells = [Cell]()
        var cell = Cell()
        var escaped = false
        for character in row {
            if escaped {
                if character == "|" { cell.pipes.insert(cell.text.count) } else { cell.text.append("\\") }
                cell.text.append(character)
                escaped = false
            } else if character == "\\" {
                escaped = true
            } else if character == "|" {
                cells.append(cell)
                cell = Cell()
            } else {
                cell.text.append(character)
            }
        }
        if escaped { cell.text.append("\\") }
        cells.append(cell)
        return cells.map(\.trimmed)
    }

    private func alignment(_ line: String) -> [String]? {
        guard line.contains("-") else { return nil }
        let marks = cells(line).map { String($0.text) }
        var align = [String]()
        for mark in marks {
            let dashes = mark.trimmingCharacters(in: CharacterSet(charactersIn: ":"))
            guard !dashes.isEmpty, dashes.allSatisfy({ $0 == "-" }) else { return nil }
            let left = mark.hasPrefix(":")
            let right = mark.hasSuffix(":") && mark.count > 1
            align.append(left && right ? "center" : left ? "left" : right ? "right" : "none")
        }
        return align
    }

    /// The head of a table at `at`: its cells and the alignment under them.
    private func tableHead(_ at: Int) -> (head: [Cell], align: [String])? {
        guard at + 1 < lines.count, lines[at].contains("|"), spaces(lines[at]) <= 3 else { return nil }
        let head = cells(lines[at])
        guard let align = alignment(lines[at + 1]), align.count == head.count else { return nil }
        return (head, align)
    }

    private func table(_ at: Int) -> (block: MarkdownBlock, next: Int)? {
        let end = open && at + 2 >= lines.count
        if let head = tableHead(at) {
            var rows = [[Cell]]()
            var given = 0
            var next = at + 2
            while next < lines.count, !isBlank(lines[next]), lines[next].contains("|") {
                let row = cells(lines[next])
                let missing = max(0, head.head.count - row.count)
                given += missing
                guard given <= Self.mostGiven else { break }
                rows.append(row.prefix(head.head.count) + Array(repeating: Cell(), count: missing))
                next += 1
            }
            return (
                .table(
                    align: head.align, head: head.head.map { spans($0, end: false) },
                    rows: rows.enumerated().map { index, row in
                        row.map { spans($0, end: next == lines.count && index == rows.count - 1) }
                    }), next
            )
        }
        // Streaming: a last line that starts with | is a head with no rows yet,
        // and so is one with a line of only | - : under it.
        guard open, lines[at].trimmingCharacters(in: .whitespaces).hasPrefix("|") else { return nil }
        if at == lines.count - 1 || (at == lines.count - 2 && lines[at + 1].allSatisfy({ "|-: ".contains($0) })) {
            let head = cells(lines[at])
            _ = end
            return (
                .table(align: head.map { _ in "none" }, head: head.map { spans($0, end: true) }, rows: []), lines.count
            )
        }
        return nil
    }
}

/// Where what begins at each letter of a part of a text ends, the part's own
/// end where it does not: found once for all of them, from the last to the
/// first, so that a text of many marks that close nothing is read in a time
/// in step with its length.
private struct Reach {
    private let c: [Character]

    init(_ c: [Character]) { self.c = c }

    /// At a backtick: the code that it and those after it begin, or these
    /// alone where no run of as many follows.
    private(set) lazy var code: [Int] = {
        var ends = Array(repeating: c.count, count: c.count)
        // The next run of each length.
        var next = [Int: Int]()
        var at = c.count
        while let last = c[..<at].lastIndex(of: "`") {
            at = last
            while at > 0, c[at - 1] == "`" { at -= 1 }
            // A backslash takes the first of a run: the others begin one.
            for start in at...last {
                let size = last + 1 - start
                ends[start] = next[size].map { $0 + size } ?? last + 1
            }
            next[last + 1 - at] = at
        }
        return ends
    }()

    /// In a link's label: the `]` that closes it, past brackets in it, code
    /// and what a backslash takes.
    private(set) lazy var label: [Int] = {
        var ends = Array(repeating: c.count, count: c.count + 2)
        for at in c.indices.reversed() {
            switch c[at] {
            case "]": ends[at] = at
            case "[": ends[at] = ends[ends[at + 1] + 1]
            case "\\": ends[at] = ends[at + 2]
            case "`": ends[at] = ends[code[at]]
            default: ends[at] = ends[at + 1]
            }
        }
        return ends
    }()

    /// In a link's target written bare: the space after it, or the `)` it
    /// did not open.
    private(set) lazy var target: [Int] = {
        var ends = Array(repeating: c.count, count: c.count + 1)
        for at in c.indices.reversed() {
            if c[at] == ")" || c[at].isWhitespace {
                ends[at] = at
            } else if c[at] == "(", case let close = ends[at + 1], close < c.count, c[close] == ")" {
                ends[at] = ends[close + 1]
            } else {
                ends[at] = ends[at + 1]
            }
        }
        return ends
    }()

    /// The next of these at or after each letter.
    private(set) lazy var angle = next { $0 == ">" }
    private(set) lazy var quote = next { $0 == "'" }
    private(set) lazy var quotes = next { $0 == "\"" }
    private(set) lazy var space = next(\.isWhitespace)
    private(set) lazy var written = next { $0 != " " }

    private func next(_ wanted: (Character) -> Bool) -> [Int] {
        var ends = Array(repeating: c.count, count: c.count + 1)
        for at in c.indices.reversed() { ends[at] = wanted(c[at]) ? at : ends[at + 1] }
        return ends
    }
}

/// The spans of one paragraph, heading or cell.
private struct Spans {
    private let text: [Character]
    /// Where the formula in a line that begins at each letter ends, 0 where
    /// none begins; empty for a text without any.
    private var formulas = [Int]()
    /// Which of its line breaks were meant.
    private let breaks: Set<Int>

    /// `pipes`: which of its letters are a `|` that was written `\|`.
    init(_ text: [Character], pipes: Set<Int>, breaks: Set<Int> = []) {
        self.text = text
        self.breaks = breaks
        formulas = ends(pipes)
    }

    /// `open`: the text ends where the stream does.
    func read(open: Bool) -> [MarkdownSpan] {
        merge(parse(text, from: 0, MarkdownSpan(""), depth: 0, links: true, end: open))
    }

    // MARK: Formulas in a line

    /// `\(…\)`; and `$…$` or `$$…$$` with no space inside its signs, and
    /// nothing beside them that makes one the sign of a price or of a
    /// shell's variable.
    private func ends(_ pipes: Set<Int>) -> [Int] {
        let c = text
        guard c.contains("$") || c.indices.contains(where: { bracket(c, $0, "(") }) else { return [] }
        var ends = Array(repeating: 0, count: c.count)
        var reach = Reach(c)
        // Up to where no `\)`, and no `$`, comes any more on the line.
        var noBracket = 0
        var noSign = 0
        var at = 0
        while at < c.count {
            let end: Int?
            switch c[at] {
            case "`":
                at = reach.code[at]
                continue
            case "\\" where bracket(c, at, "("): end = bracketed(c, at, pipes, &noBracket)
            case "\\":
                at += 2
                continue
            case "$": end = signed(c, at, pipes, &noSign)
            default:
                at += 1
                continue
            }
            if let end {
                ends[at] = end
                at = end
            } else {
                at += c[at] == "$" ? run(c, at, "$") : 2
            }
        }
        return ends
    }

    /// Whether `\(`, or `\)`, stands at `at`.
    private func bracket(_ c: [Character], _ at: Int, _ bracket: Character) -> Bool {
        c[at] == "\\" && at + 1 < c.count && c[at + 1] == bracket
    }

    /// Where the formula that `\(` at `at` begins ends: before one of `pipes`,
    /// for what was not written as it reads is no formula.
    private func bracketed(_ c: [Character], _ at: Int, _ pipes: Set<Int>, _ none: inout Int) -> Int? {
        guard at >= none else { return nil }
        var scan = at + 2
        while scan < c.count, c[scan] != "\n", !pipes.contains(scan) {
            if bracket(c, scan, ")") { return c[(at + 2)..<scan].allSatisfy(\.isWhitespace) ? nil : scan + 2 }
            scan += escape(c, scan)
        }
        none = scan
        return nil
    }

    /// Where the formula that the one or two `$` at `at` begin ends: at the
    /// very next of these signs, or it is none; before one of `pipes` too.
    private func signed(_ c: [Character], _ at: Int, _ pipes: Set<Int>, _ none: inout Int) -> Int? {
        func plain(_ at: Int) -> Bool { c[at].isASCII && (c[at].isLetter || c[at].isNumber) }
        let size = run(c, at, "$")
        guard at >= none, size <= 2, at == 0 || !plain(at - 1), at + size < c.count, !c[at + size].isWhitespace else {
            return nil
        }
        var scan = at + size
        while scan < c.count, c[scan] != "$", c[scan] != "`", c[scan] != "\n", !pipes.contains(scan) {
            scan += escape(c, scan)
        }
        guard scan < c.count, c[scan] == "$" else {
            none = scan
            return nil
        }
        let end = scan + size
        guard run(c, scan, "$") == size, !c[scan - 1].isWhitespace else { return nil }
        // "$5-$10", "$HOME/bin:$PATH", "${a}${b}"; but the "$n$th" of many.
        let word = String((end..<min(end + 3, c.count)).prefix(while: plain).map { c[$0] })
        guard ["", "th", "st", "nd", "rd", "s"].contains(word), end == c.count || !"_{(".contains(c[end]) else {
            return nil
        }
        return end
    }

    /// How many letters stand for one at `at`: two where a mark takes the
    /// other's meaning, but never the line's end.
    private func escape(_ c: [Character], _ at: Int) -> Int {
        c[at] == "\\" && at + 1 < c.count && c[at + 1] != "\n" ? 2 : 1
    }

    /// Where the formula at `at` in the part `c` of the text, which begins at
    /// `from`, ends in it.
    private func formula(_ c: [Character], from: Int, at: Int) -> Int? {
        guard !formulas.isEmpty, case let end = formulas[from + at] - from, end > 0, end <= c.count else { return nil }
        return end
    }

    /// The span of a formula as it was written, its signs with it.
    private func formula(_ c: ArraySlice<Character>, _ style: MarkdownSpan) -> MarkdownSpan {
        let signs = c.starts(with: "$$") || c.first == "\\" ? 2 : 1
        var span = style
        span.text = String(c)
        span.formula = String(c.dropFirst(signs).dropLast(signs)).trimmingCharacters(in: .whitespaces)
        return span
    }

    // MARK: Marks

    private func merge(_ spans: [MarkdownSpan]) -> [MarkdownSpan] {
        var merged = [MarkdownSpan]()
        for span in spans where !span.text.isEmpty {
            if let last = merged.last, last.sameStyle(span) {
                merged[merged.count - 1].add(span)
            } else {
                merged.append(span)
            }
        }
        return merged
    }

    private func run(_ c: [Character], _ at: Int, _ mark: Character) -> Int {
        var end = at
        while end < c.count, c[end] == mark { end += 1 }
        return end - at
    }

    private func code(_ c: ArraySlice<Character>, _ style: MarkdownSpan) -> MarkdownSpan {
        var text = String(c).replacingOccurrences(of: "\n", with: " ")
        if text.count >= 2, text.first == " ", text.last == " ", !text.allSatisfy({ $0 == " " }) {
            text = String(text.dropFirst().dropLast())
        }
        var span = style
        span.text = text
        span.code = true
        return span
    }

    private static let trailing: Set<Character> = [".", ",", ":", ";", "!", "?", "'", "\"", "*", "_", "~"]

    /// Where an emphasis of `size` marks closes that begins before `first`:
    /// the start and the end of as many marks, or, where none do, of the last
    /// of more. `more`: it is known that none do.
    private func closer(
        _ c: [Character], from: Int, first: Int, _ mark: Character, _ size: Int, more: Bool, _ reach: inout Reach
    ) -> (start: Int, end: Int, more: Bool)? {
        var longer: (start: Int, end: Int, more: Bool)?
        var at = first
        while at < c.count {
            let character = c[at]
            if let end = formula(c, from: from, at: at) {
                at = end
                continue
            }
            if character == "\\" {
                at += 2
                continue
            }
            if character == "`" {
                at = reach.code[at]
                continue
            }
            guard character == mark else {
                at += 1
                continue
            }
            let length = run(c, at, mark)
            let after = at + length < c.count ? c[at + length] : nil
            let follows = at > first && !c[at - 1].isWhitespace
            let free = mark != "_" || !(after.map { $0.isLetter || $0.isNumber } ?? false)
            if follows && free {
                if length == size { return (at, at + length, false) }
                if length > size && longer == nil { longer = (at + length - size, at + length, true) }
                if more && longer != nil { return longer }
            }
            at += length
        }
        return longer
    }

    private func styled(_ style: MarkdownSpan, _ mark: Character, _ size: Int) -> MarkdownSpan {
        var style = style
        if mark == "~" {
            style.strike = true
        } else {
            if size != 2 { style.italic = true }
            if size >= 2 { style.bold = true }
        }
        return style
    }

    // MARK: Tags

    private enum Tag {
        /// Up to where a line break, or a comment, goes.
        case line(Int), comment(Int)
        /// What the two of a pair have between them, how it looks, and where the second one ends.
        case pair(Range<Int>, MarkdownSpan, Int)
        /// The words of a picture, which lead to it, or stand in a link; and where its tag ends.
        case picture(MarkdownSpan, Int)
    }

    /// The tag at the `<` that stands at `at`. `end`: the text ends where the stream does, and one
    /// that nothing ends goes up to there. `none`: those that nothing ends from here on, -1 a comment, -2 a link.
    /// `links`: these words are in no link.
    private func tag(
        _ c: [Character], _ at: Int, _ style: MarkdownSpan, links: Bool, end: Bool, _ none: inout Set<Int>
    ) -> Tag? {
        if let line = ["br", "br/", "br /"].first(where: { MarkdownTag.named(c, at + 1, $0) }) {
            // The line's end behind it in the source is the same one.
            var after = at + 2 + line.count
            while after < c.count, c[after] == " " { after += 1 }
            return .line(after < c.count && c[after] == "\n" ? after + 1 : after)
        }
        if c[at...].starts(with: "<!--") {
            let close = none.contains(-1) ? nil : (at + 4..<max(at + 4, c.count - 2)).first {
                c[$0] == "-" && c[$0 + 1] == "-" && c[$0 + 2] == ">"
            }
            if close == nil { none.insert(-1) }
            return close.map { .comment($0 + 3) } ?? (end ? .comment(c.count) : nil)
        }
        /// What is between it and the first `</name>` from `from` on, or, of one that is being written, up to the end.
        func pair(_ from: Int, _ name: some Collection<Character>, _ kind: Int, _ look: MarkdownSpan) -> Tag? {
            let close = none.contains(kind) ? nil : (from..<c.count).first {
                c[$0] == "<" && $0 + 1 < c.count && c[$0 + 1] == "/" && MarkdownTag.named(c, $0 + 2, name)
            }
            if let close { return .pair(from..<close, look, close + 3 + name.count) }
            none.insert(kind)
            return end ? .pair(from..<c.count, look, c.count) : nil
        }
        var look = style
        if let (said, past) = MarkdownTag.said(c, at, "img") {
            guard let target = MarkdownTag.target(said["src"]) else { return nil }
            look.text = said["alt"]?.nonEmpty ?? target
            // In a link it is the words of that.
            if links { (look.link, look.picture) = (target, true) } else { look.badge = true }
            return .picture(look, past)
        }
        if links, let (said, from) = MarkdownTag.said(c, at, "a") {
            guard let target = MarkdownTag.target(said["href"]) else { return nil }
            look.link = target
            return pair(from, "a", -2, look)
        }
        guard let kind = MarkdownTag.pairs.firstIndex(where: { MarkdownTag.named(c, at + 1, $0.name) }) else { return nil }
        let (name, looks) = MarkdownTag.pairs[kind]
        looks(&look)
        return pair(at + 2 + name.count, name, kind, look)
    }

    /// Where the name of a note ends that stands at `at` in the words, as `[^1]`: a link of that name is one.
    private func note(_ c: [Character], from: Int, _ at: Int, _ reach: inout Reach) -> Int? {
        guard at + 1 < c.count, c[at + 1] == "^", case let close = reach.label[at + 1], close < c.count,
            MarkdownNotes.isName(c[(at + 2)..<close]),
            link(c, from: from, at, MarkdownSpan(""), depth: ChatMarkdown.deepest, image: false, end: false, &reach) == nil
        else { return nil }
        return close + 1
    }

    /// The spans of the part `c` of the text, which begins at `from`. `end`:
    /// it reaches the stream's open end.
    private func parse(
        _ c: [Character], from: Int, _ style: MarkdownSpan, depth: Int, links: Bool, end: Bool
    ) -> [MarkdownSpan] {
        var out = [MarkdownSpan]()
        var plain = ""
        var meant = [Int]()
        func flush() {
            guard !plain.isEmpty else { return }
            var span = style
            (span.text, span.breaks) = (plain, meant)
            out.append(span)
            (plain, meant) = ("", [])
        }
        var reach = Reach(c)
        // Marks that nothing closed, and those that only more of them did:
        // so it is for what follows too.
        var unclosed = Set<ArraySlice<Character>>()
        var more = Set<ArraySlice<Character>>()
        var none = Set<Int>()
        var at = 0
        while at < c.count {
            let character = c[at]
            if links, depth < ChatMarkdown.deepest, let end = formula(c, from: from, at: at) {
                flush()
                out.append(formula(c[at..<end], style))
                at = end
                continue
            }
            switch character {
            case "\\":
                if at + 1 < c.count, c[at + 1].isASCII, c[at + 1].isPunctuation || c[at + 1].isSymbol {
                    plain.append(c[at + 1])
                    at += 2
                } else if at + 1 < c.count, c[at + 1] == "\n" {
                    meant.append(plain.utf16.count)
                    plain.append("\n")
                    at += 2
                } else {
                    plain.append(character)
                    at += 1
                }
            case "`":
                let size = run(c, at, "`")
                let past = reach.code[at]
                if past > at + size {
                    flush()
                    out.append(code(c[(at + size)..<(past - size)], style))
                    at = past
                } else if end {
                    // Unclosed at the open end: code to the end, marks at the very end not drawn.
                    flush()
                    if at + size < c.count { out.append(code(c[(at + size)...], style)) }
                    at = c.count
                } else {
                    plain += String(repeating: "`", count: size)
                    at += size
                }
            case "*", "_", "~":
                let size = run(c, at, character)
                let valid = character == "~" ? size == 2 : (1...3).contains(size)
                let next = at + size < c.count ? c[at + size] : nil
                let before = at > 0 ? c[at - 1] : nil
                var opens = valid && depth < ChatMarkdown.deepest && next.map { !$0.isWhitespace } ?? false
                if character == "_", let before, before.isLetter || before.isNumber { opens = false }
                let marks = c[at..<(at + size)]
                let close =
                    opens && !unclosed.contains(marks)
                    ? closer(c, from: from, first: at + size, character, size, more: more.contains(marks), &reach)
                    : nil
                if opens && close == nil { unclosed.insert(marks) }
                if close?.more == true { more.insert(marks) }
                if let close {
                    flush()
                    out += parse(
                        Array(c[(at + size)..<close.start]), from: from + at + size, styled(style, character, size),
                        depth: depth + 1, links: links, end: false)
                    at = close.end
                } else if opens && end {
                    // Opened and not closed at the open end: it runs to the end.
                    flush()
                    out += parse(
                        Array(c[(at + size)...]), from: from + at + size, styled(style, character, size),
                        depth: depth + 1, links: links, end: true)
                    at = c.count
                } else if end && at + size == c.count {
                    at = c.count
                } else {
                    plain += String(repeating: character, count: size)
                    at += size
                }
            case "!" where links && at + 1 < c.count && c[at + 1] == "[" && depth < ChatMarkdown.deepest:
                if let link = link(c, from: from, at + 1, style, depth: depth, image: true, end: end, &reach) {
                    flush()
                    out += link.spans
                    at = link.next
                } else {
                    plain.append(character)
                    at += 1
                }
            case "!" where !links && style.link != nil && at + 1 < c.count && c[at + 1] == "[":
                if let one = link(c, from: from, at + 1, style, depth: depth, image: true, end: false, &reach),
                    var shown = one.spans.first
                {
                    flush()
                    (shown.link, shown.picture, shown.badge) = (style.link, false, true)
                    out.append(shown)
                    at = one.next
                } else {
                    plain.append(character)
                    at += 1
                }
            case "[" where links && depth < ChatMarkdown.deepest:
                if let past = note(c, from: from, at, &reach) {
                    flush()
                    var span = style
                    (span.text, span.note) = (String(c[(at + 2)..<(past - 1)]), true)
                    span.link = MarkdownNotes.to + span.text
                    out.append(span)
                    at = past
                } else if end, at + 1 < c.count, c[at + 1] == "^",
                    at + 2 == c.count || MarkdownNotes.isName(c[(at + 2)...])
                {
                    // One that is being written.
                    at = c.count
                } else if let link = link(c, from: from, at, style, depth: depth, image: false, end: end, &reach) {
                    flush()
                    out += link.spans
                    at = link.next
                } else {
                    plain.append(character)
                    at += 1
                }
            case "<":
                if links, case let close = reach.angle[at + 1], close < reach.space[at + 1],
                    autolink(c[(at + 1)..<close])
                {
                    flush()
                    var span = style
                    span.text = String(c[(at + 1)..<close])
                    span.link = span.text
                    out.append(span)
                    at = close + 1
                } else if depth < ChatMarkdown.deepest, end, MarkdownTag.half(c, at) {
                    at = c.count
                } else if depth < ChatMarkdown.deepest, let tag = tag(c, at, style, links: links, end: end, &none) {
                    switch tag {
                    case .line(let next):
                        meant.append(plain.utf16.count)
                        plain.append("\n")
                        at = next
                    case .comment(let next):
                        at = next
                    case .pair(let inside, let look, let next):
                        flush()
                        out += parse(
                            Array(c[inside]), from: from + inside.lowerBound, look, depth: depth + 1,
                            links: links && look.link == nil, end: end && inside.upperBound == c.count)
                        at = next
                    case .picture(let shown, let next):
                        flush()
                        out.append(shown)
                        at = next
                    }
                } else {
                    plain.append(character)
                    at += 1
                }
            case "h" where links:
                if let address = address(c, at, end: end) {
                    flush()
                    var span = style
                    span.text = address
                    span.link = address
                    out.append(span)
                    at += address.count
                } else {
                    plain.append(character)
                    at += 1
                }
            default:
                if !breaks.isEmpty, character == "\n", breaks.contains(from + at) { meant.append(plain.utf16.count) }
                plain.append(character)
                at += 1
            }
        }
        flush()
        return out
    }

    /// Whether what stands between `<` and `>` begins with a scheme.
    private func autolink(_ c: ArraySlice<Character>) -> Bool {
        let scheme = c.prefix { $0.isASCII && ($0.isLetter || $0.isNumber || "+.-".contains($0)) }
        return scheme.first?.isLetter == true && c.dropFirst(scheme.count).first == ":"
    }

    /// A bare http:// or https:// address not inside a word.
    private func address(_ c: [Character], _ at: Int, end: Bool) -> String? {
        if at > 0, c[at - 1].isLetter || c[at - 1].isNumber { return nil }
        let rest = String(c[at..<min(c.count, at + 8)])
        guard rest.hasPrefix("http://") || rest.hasPrefix("https://") else { return nil }
        var stop = at
        // The `)` in it that it did not open.
        var closed = 0
        while stop < c.count, !c[stop].isWhitespace, c[stop] != "<" {
            closed += c[stop] == ")" ? 1 : c[stop] == "(" ? -1 : 0
            stop += 1
        }
        while case let last = c[stop - 1], Self.trailing.contains(last) || last == ")" && closed > 0 {
            if last == ")" { closed -= 1 }
            stop -= 1
        }
        let text = String(c[at..<stop])
        return text.count > (text.hasPrefix("https://") ? 8 : 7) ? text : nil
    }

    /// [label](target), or ![alt](source) with `image`.
    private func link(
        _ c: [Character], from: Int, _ at: Int, _ style: MarkdownSpan, depth: Int, image: Bool, end: Bool,
        _ reach: inout Reach
    ) -> (spans: [MarkdownSpan], next: Int)? {
        /// Its label up to `close`, read again with no links inside.
        func label(_ close: Int, link: String) -> [MarkdownSpan] {
            var style = style
            style.link = link
            return parse(
                Array(c[(at + 1)..<close]), from: from + at + 1, style, depth: depth + 1, links: false, end: false)
        }
        let close = reach.label[at + 1]
        let start = image ? at - 1 : at
        let word = start > 0 && (c[start - 1].isLetter || c[start - 1].isNumber)
        guard close < c.count else {
            // Being written at the open end: a link of "" with its label so far.
            guard end, !word, !image else { return nil }
            return (label(c.count, link: ""), c.count)
        }
        guard close + 1 < c.count, c[close + 1] == "(" else {
            if end, !word, !image, close + 1 == c.count {
                return (label(close, link: ""), c.count)
            }
            return nil
        }
        let angled = close + 2 < c.count && c[close + 2] == "<"
        let first = angled ? close + 3 : close + 2
        let last = angled ? reach.angle[first] : reach.target[first]
        // A title in quotes after the target goes.
        var cursor = reach.written[angled ? min(last + 1, c.count) : last]
        if cursor < c.count, c[cursor] == "\"" || c[cursor] == "'" {
            let title = c[cursor] == "'" ? reach.quote[cursor + 1] : reach.quotes[cursor + 1]
            cursor = reach.written[min(title + 1, c.count)]
        }
        guard cursor < c.count, c[cursor] == ")" else {
            // The target is still being written.
            return end && !word ? (label(close, link: ""), c.count) : nil
        }
        let target = String(c[first..<last])
        if image {
            var span = style
            let alt = String(c[(at + 1)..<close])
            span.text = alt.isEmpty ? target : alt
            span.link = target
            span.picture = true
            return ([span], cursor + 1)
        }
        return (label(close, link: target), cursor + 1)
    }
}

extension String {
    fileprivate var nonEmpty: String? { isEmpty ? nil : self }
}
