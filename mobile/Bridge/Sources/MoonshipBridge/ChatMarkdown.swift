import Foundation

/// A piece of text with one style, as a chat's Markdown gives it.
public struct MarkdownSpan: Equatable, Sendable {
    public var text: String
    public var bold = false
    public var italic = false
    public var strike = false
    public var code = false
    /// "" while the link is still being written.
    public var link: String?

    public init(
        _ text: String, bold: Bool = false, italic: Bool = false, strike: Bool = false, code: Bool = false,
        link: String? = nil
    ) {
        self.text = text
        self.bold = bold
        self.italic = italic
        self.strike = strike
        self.code = code
        self.link = link
    }

    func sameStyle(_ other: Self) -> Bool {
        bold == other.bold && italic == other.italic && strike == other.strike && code == other.code
            && link == other.link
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
    case code(lang: String, text: String)
    case quote([MarkdownBlock])
    case list(ordered: Bool, start: Int, items: [MarkdownItem])
    case rule
    /// Alignment per column: none, left, center or right.
    case table(align: [String], head: [[MarkdownSpan]], rows: [[[MarkdownSpan]]])
}

public enum ChatMarkdown {
    /// Quotes and lists together, and spans: deeper marks are text.
    static let deepest = 8

    /// `open`: the text still streams, and only its end is unfinished.
    public static func blocks(_ source: String, open: Bool = false) -> [MarkdownBlock] {
        var lines = source.components(separatedBy: "\n").map { line in
            line.hasSuffix("\r") ? String(line.dropLast()) : line
        }
        if open, let last = lines.last {
            let marks = last.trimmingCharacters(in: .whitespaces)
            if (1...2).contains(marks.count) && marks.allSatisfy({ "`~-*_+=".contains($0) }) { lines.removeLast() }
        }
        return Blocks(lines: lines, open: open, depth: 0).read()
    }

    /// Its first words without their marks, in one line: for a row that says
    /// what an answer is about.
    public static func line(_ source: String, most: Int = 384) -> String {
        words(blocks(String(source.prefix(most)), open: source.count > most))
            .split(whereSeparator: \.isWhitespace).joined(separator: " ")
    }

    private static func words(_ blocks: [MarkdownBlock]) -> String {
        func said(_ spans: [MarkdownSpan]) -> String { spans.map(\.text).joined() }
        return blocks.map { block in
            switch block {
            case .paragraph(let spans), .heading(_, let spans): said(spans)
            case .code(_, let text): text
            case .quote(let inside): words(inside)
            // Its items stand under each other: in a line they need a sign between them.
            case .list(_, _, let items): items.map { words($0.blocks) }.joined(separator: " · ")
            case .rule: ""
            case .table(_, let head, let rows): ([head] + rows).joined().map(said).joined(separator: " · ")
            }
        }.joined(separator: " ")
    }
}

/// The column where a line's text starts; a tab counts to the next multiple of four.
private func spaces(_ line: String) -> Int {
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
private func text(of line: String) -> Substring { line.drop { $0 == " " || $0 == "\t" } }
private func isBlank(_ line: String) -> Bool { line.allSatisfy { $0 == " " || $0 == "\t" } }
/// The line without up to `count` columns of its leading space; a tab cut
/// in two leaves the rest of its columns as spaces. Other tabs stay.
private func dropping(_ count: Int, of line: String) -> String {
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
        let after = body.dropFirst(length)
        let spaces = after.prefix { $0 == " " }.count
        guard after.isEmpty || spaces > 0 else { return nil }
        indent = lead
        let gap = after.count == spaces ? 1 : (spaces <= 4 ? spaces : 1)
        content = lead + length + gap
        rest = after.count == spaces ? "" : String(after.dropFirst(gap))
    }
}

private struct Blocks {
    let lines: [String]
    let open: Bool
    let depth: Int

    func read() -> [MarkdownBlock] {
        var blocks = [MarkdownBlock]()
        var at = 0
        while at < lines.count {
            let line = lines[at]
            if isBlank(line) {
                at += 1
                continue
            }
            let last = at == lines.count - 1
            if let fence = fence(at) {
                blocks.append(fence.block)
                at = fence.next
            } else if let heading = heading(line) {
                blocks.append(.heading(level: heading.level, spans: spans(heading.text, end: last)))
                at += 1
            } else if rule(line) {
                blocks.append(.rule)
                at += 1
            } else if depth < ChatMarkdown.deepest, quoted(line) != nil {
                var inner = [String]()
                while at < lines.count, let rest = quoted(lines[at]) {
                    inner.append(rest)
                    at += 1
                }
                blocks.append(.quote(Blocks(lines: inner, open: open && at == lines.count, depth: depth + 1).read()))
            } else if depth < ChatMarkdown.deepest, let mark = ListMark(line) {
                let list = list(at, mark)
                blocks.append(list.block)
                at = list.next
            } else if let table = table(at) {
                blocks.append(table.block)
                at = table.next
            } else {
                var text = [String]()
                while at < lines.count, !isBlank(lines[at]), text.isEmpty || !interrupts(at) {
                    text.append(lines[at].trimmingCharacters(in: .whitespaces))
                    at += 1
                }
                blocks.append(.paragraph(spans(text.joined(separator: "\n"), end: at == lines.count)))
            }
        }
        return blocks
    }

    /// Inline spans; only the very end of the text is open.
    private func spans(_ text: String, end: Bool) -> [MarkdownSpan] {
        Spans(open: open && end).read(text)
    }

    /// Whether the line at `at` starts a block that ends a paragraph.
    private func interrupts(_ at: Int) -> Bool {
        let line = lines[at]
        if fence(at) != nil || heading(line) != nil || rule(line) { return true }
        if depth < ChatMarkdown.deepest, quoted(line) != nil { return true }
        if depth < ChatMarkdown.deepest, let mark = ListMark(line), !mark.rest.isEmpty,
            !mark.ordered || mark.number == 1
        {
            return true
        }
        return tableHead(at) != nil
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
        var content = [String]()
        var next = at + 1
        while next < lines.count {
            let candidate = lines[next]
            let close = text(of: candidate)
            if spaces(candidate) <= 3, close.prefix(while: { $0 == mark }).count >= size,
                close.drop(while: { $0 == mark }).allSatisfy({ $0 == " " })
            {
                return (.code(lang: lang, text: content.joined(separator: "\n")), next + 1)
            }
            content.append(dropping(lead, of: candidate))
            next += 1
        }
        return (.code(lang: lang, text: content.joined(separator: "\n")), next)
    }

    private func list(_ start: Int, _ first: ListMark) -> (block: MarkdownBlock, next: Int) {
        var items = [MarkdownItem]()
        var at = start
        var mark = first
        while true {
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
                } else if text, ListMark(line) == nil, !startsBlock(at) {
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
            let blocks = Blocks(lines: own, open: open && at == lines.count, depth: depth + 1).read()
            items.append(MarkdownItem(check: check, blocks: blocks))
            // The list goes on, past blank lines, while the next mark is of the same kind.
            var next = at
            while next < lines.count, isBlank(lines[next]) { next += 1 }
            guard next < lines.count, let following = ListMark(lines[next]), following.ordered == first.ordered,
                following.indent <= mark.indent || following.indent <= 3, !rule(lines[next])
            else { break }
            at = next
            mark = following
        }
        return (.list(ordered: first.ordered, start: first.ordered ? first.number : 0, items: items), at)
    }

    private func startsBlock(_ at: Int) -> Bool {
        let line = lines[at]
        return fence(at) != nil || heading(line) != nil || rule(line) || quoted(line) != nil || ListMark(line) != nil
    }

    // MARK: Tables

    private func cells(_ line: String) -> [String] {
        var row = line.trimmingCharacters(in: .whitespaces)
        if row.hasPrefix("|") { row.removeFirst() }
        if row.hasSuffix("|") && !row.hasSuffix("\\|") { row.removeLast() }
        var cells = [String]()
        var cell = ""
        var escaped = false
        for character in row {
            if escaped {
                cell += character == "|" ? "|" : "\\" + String(character)
                escaped = false
            } else if character == "\\" {
                escaped = true
            } else if character == "|" {
                cells.append(cell)
                cell = ""
            } else {
                cell.append(character)
            }
        }
        if escaped { cell += "\\" }
        cells.append(cell)
        return cells.map { $0.trimmingCharacters(in: .whitespaces) }
    }

    private func alignment(_ line: String) -> [String]? {
        guard line.contains("-") else { return nil }
        let marks = cells(line)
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
    private func tableHead(_ at: Int) -> (head: [String], align: [String])? {
        guard at + 1 < lines.count, lines[at].contains("|"), spaces(lines[at]) <= 3 else { return nil }
        let head = cells(lines[at])
        guard let align = alignment(lines[at + 1]), align.count == head.count else { return nil }
        return (head, align)
    }

    private func table(_ at: Int) -> (block: MarkdownBlock, next: Int)? {
        let end = open && at + 2 >= lines.count
        if let head = tableHead(at) {
            var rows = [[String]]()
            var next = at + 2
            while next < lines.count, !isBlank(lines[next]), lines[next].contains("|") {
                var row = cells(lines[next])
                row =
                    Array(row.prefix(head.head.count))
                    + Array(repeating: "", count: max(0, head.head.count - row.count))
                rows.append(row)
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

/// The spans of one paragraph, heading or cell.
struct Spans {
    /// The text ends where the stream does.
    let open: Bool

    func read(_ text: String) -> [MarkdownSpan] {
        merge(parse(Array(text), MarkdownSpan(""), depth: 0, links: true, end: open))
    }

    private func merge(_ spans: [MarkdownSpan]) -> [MarkdownSpan] {
        var merged = [MarkdownSpan]()
        for span in spans where !span.text.isEmpty {
            if let last = merged.last, last.sameStyle(span) {
                merged[merged.count - 1].text += span.text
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

    /// The next run of exactly `size` backticks from `from`.
    private func codeClose(_ c: [Character], from: Int, _ size: Int) -> Int? {
        var at = from
        while at < c.count {
            if c[at] == "`" {
                let length = run(c, at, "`")
                if length == size { return at }
                at += length
            } else {
                at += 1
            }
        }
        return nil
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

    /// Where an emphasis of `size` marks closes: its marks' start and end.
    private func closer(_ c: [Character], from: Int, _ mark: Character, _ size: Int) -> (start: Int, end: Int)? {
        var longer: (start: Int, end: Int)?
        var at = from
        while at < c.count {
            let character = c[at]
            if character == "\\" {
                at += 2
                continue
            }
            if character == "`" {
                let length = run(c, at, "`")
                if let close = codeClose(c, from: at + length, length) {
                    at = close + length
                } else {
                    at += length
                }
                continue
            }
            guard character == mark else {
                at += 1
                continue
            }
            let length = run(c, at, mark)
            let after = at + length < c.count ? c[at + length] : nil
            let follows = at > from && !c[at - 1].isWhitespace
            let free = mark != "_" || !(after.map { $0.isLetter || $0.isNumber } ?? false)
            if follows && free {
                if length == size { return (at, at + length) }
                if length > size && longer == nil { longer = (at + length - size, at + length) }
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

    /// `end`: this text reaches the stream's open end.
    private func parse(
        _ c: [Character], _ style: MarkdownSpan, depth: Int, links: Bool, end: Bool
    ) -> [MarkdownSpan] {
        var out = [MarkdownSpan]()
        var plain = ""
        func flush() {
            guard !plain.isEmpty else { return }
            var span = style
            span.text = plain
            out.append(span)
            plain = ""
        }
        var at = 0
        while at < c.count {
            let character = c[at]
            switch character {
            case "\\":
                if at + 1 < c.count, c[at + 1].isASCII, c[at + 1].isPunctuation || c[at + 1].isSymbol {
                    plain.append(c[at + 1])
                    at += 2
                } else if at + 1 < c.count, c[at + 1] == "\n" {
                    at += 1
                } else {
                    plain.append(character)
                    at += 1
                }
            case "`":
                let size = run(c, at, "`")
                if let close = codeClose(c, from: at + size, size) {
                    flush()
                    out.append(code(c[(at + size)..<close], style))
                    at = close + size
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
                if opens, let close = closer(c, from: at + size, character, size) {
                    flush()
                    out += parse(
                        Array(c[(at + size)..<close.start]), styled(style, character, size), depth: depth + 1,
                        links: links, end: false)
                    at = close.end
                } else if opens && end {
                    // Opened and not closed at the open end: it runs to the end.
                    flush()
                    out += parse(
                        Array(c[(at + size)...]), styled(style, character, size), depth: depth + 1, links: links,
                        end: true)
                    at = c.count
                } else if end && at + size == c.count {
                    at = c.count
                } else {
                    plain += String(repeating: character, count: size)
                    at += size
                }
            case "!" where links && at + 1 < c.count && c[at + 1] == "[" && depth < ChatMarkdown.deepest:
                if let link = link(c, at + 1, style, depth: depth, image: true, end: end) {
                    flush()
                    out += link.spans
                    at = link.next
                } else {
                    plain.append(character)
                    at += 1
                }
            case "[" where links && depth < ChatMarkdown.deepest:
                if let link = link(c, at, style, depth: depth, image: false, end: end) {
                    flush()
                    out += link.spans
                    at = link.next
                } else {
                    plain.append(character)
                    at += 1
                }
            case "<" where links:
                if let close = c[(at + 1)...].firstIndex(of: ">"), autolink(c[(at + 1)..<close]) {
                    flush()
                    var span = style
                    span.text = String(c[(at + 1)..<close])
                    span.link = span.text
                    out.append(span)
                    at = close + 1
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
                plain.append(character)
                at += 1
            }
        }
        flush()
        return out
    }

    private func autolink(_ c: ArraySlice<Character>) -> Bool {
        guard let colon = c.firstIndex(of: ":"), colon > c.startIndex, !c.contains(where: \.isWhitespace),
            c[c.startIndex].isLetter
        else { return false }
        return c[c.startIndex..<colon].allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || "+.-".contains($0)) }
    }

    /// A bare http:// or https:// address not inside a word.
    private func address(_ c: [Character], _ at: Int, end: Bool) -> String? {
        if at > 0, c[at - 1].isLetter || c[at - 1].isNumber { return nil }
        let rest = String(c[at..<min(c.count, at + 8)])
        guard rest.hasPrefix("http://") || rest.hasPrefix("https://") else { return nil }
        var stop = at
        while stop < c.count, !c[stop].isWhitespace, c[stop] != "<" { stop += 1 }
        var address = Array(c[at..<stop])
        while let last = address.last {
            if Self.trailing.contains(last) {
                address.removeLast()
            } else if last == ")", address.filter({ $0 == ")" }).count > address.filter({ $0 == "(" }).count {
                address.removeLast()
            } else {
                break
            }
        }
        let text = String(address)
        return text.count > (text.hasPrefix("https://") ? 8 : 7) ? text : nil
    }

    /// [label](target), or ![alt](source) with `image`.
    private func link(
        _ c: [Character], _ at: Int, _ style: MarkdownSpan, depth: Int, image: Bool, end: Bool
    ) -> (spans: [MarkdownSpan], next: Int)? {
        // The label's end, past nested brackets, code and escapes.
        var close: Int?
        var nesting = 0
        var scan = at + 1
        while scan < c.count {
            let character = c[scan]
            if character == "\\" {
                scan += 2
                continue
            }
            if character == "`" {
                let size = run(c, scan, "`")
                scan = codeClose(c, from: scan + size, size).map { $0 + size } ?? scan + size
                continue
            }
            if character == "[" { nesting += 1 }
            if character == "]" {
                if nesting == 0 {
                    close = scan
                    break
                }
                nesting -= 1
            }
            scan += 1
        }
        let start = image ? at - 1 : at
        let word = start > 0 && (c[start - 1].isLetter || c[start - 1].isNumber)
        guard let close else {
            // Being written at the open end: a link of "" with its label so far.
            guard end, !word, !image else { return nil }
            return (label(c[(at + 1)...], style, link: "", depth: depth), c.count)
        }
        guard close + 1 < c.count, c[close + 1] == "(" else {
            if end, !word, !image, close + 1 == c.count {
                return (label(c[(at + 1)..<close], style, link: "", depth: depth), c.count)
            }
            return nil
        }
        var target = ""
        var cursor = close + 2
        if cursor < c.count, c[cursor] == "<" {
            guard let angle = c[(cursor + 1)...].firstIndex(of: ">") else {
                return end && !word ? (label(c[(at + 1)..<close], style, link: "", depth: depth), c.count) : nil
            }
            target = String(c[(cursor + 1)..<angle])
            cursor = angle + 1
        } else {
            var parens = 0
            while cursor < c.count {
                let character = c[cursor]
                if character.isWhitespace { break }
                if character == "(" { parens += 1 }
                if character == ")" {
                    if parens == 0 { break }
                    parens -= 1
                }
                target.append(character)
                cursor += 1
            }
        }
        // A title in quotes after the target goes.
        while cursor < c.count, c[cursor] == " " { cursor += 1 }
        if cursor < c.count, c[cursor] == "\"" || c[cursor] == "'" {
            let quote = c[cursor]
            guard let ending = c[(cursor + 1)...].firstIndex(of: quote) else {
                return end && !word ? (label(c[(at + 1)..<close], style, link: "", depth: depth), c.count) : nil
            }
            cursor = ending + 1
            while cursor < c.count, c[cursor] == " " { cursor += 1 }
        }
        guard cursor < c.count, c[cursor] == ")" else {
            // The target is still being written.
            return end && !word ? (label(c[(at + 1)..<close], style, link: "", depth: depth), c.count) : nil
        }
        if image {
            var span = style
            let alt = String(c[(at + 1)..<close])
            span.text = alt.isEmpty ? target : alt
            span.link = target
            return ([span], cursor + 1)
        }
        return (label(c[(at + 1)..<close], style, link: target, depth: depth), cursor + 1)
    }

    /// A link's label, read again with no links inside.
    private func label(_ c: ArraySlice<Character>, _ style: MarkdownSpan, link: String, depth: Int) -> [MarkdownSpan] {
        var style = style
        style.link = link
        return parse(Array(c), style, depth: depth + 1, links: false, end: false)
    }
}
