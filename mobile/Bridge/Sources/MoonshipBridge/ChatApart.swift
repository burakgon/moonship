import Foundation

// What stands apart from the words around it in an answer: a remark, as `> [!NOTE]` writes one and as Claude Code
// writes what there is to learn from what it did, between two rules it draws for a terminal (`★ Insight ─────`); a
// part that is folded under its title until one opens it, as `<details>` writes one; and what `[^1]: …` says for the
// `[^1]` in the words. The rules are the window's (`talk/apart.rs`, `talk/footnotes.rs`), the cases those of every
// client (`more` in `tests/markdown/cases.json`).
//
// What is a remark or an Insight is as in T3 Code's `assistantInsights.ts`, under the MIT License: see
// LICENSE-T3CODE.

/// What a remark is.
public enum MarkdownRemark: String, CaseIterable, Sendable {
    case note, tip, important, warning, caution
    /// What there is to learn from what was done.
    case insight

    private static let byMark = allCases.filter { $0 != .insight }

    /// What the first line of a quote makes of it: its mark, alone and in letters of any size.
    static func marked(_ line: String) -> Self? {
        let line = line.trimmingCharacters(in: .whitespaces).lowercased()
        return byMark.first { line == "[!\($0.rawValue)]" }
    }

    /// Whether more of the line may still make it such a mark.
    static func half(_ line: String) -> Bool {
        let line = line.trimmingCharacters(in: .whitespaces).lowercased()
        return !line.isEmpty && byMark.contains { "[!\($0.rawValue)]".hasPrefix(line) }
    }
}

/// A note at the foot of an answer, by the name that its words have for it.
public struct MarkdownNote: Equatable, Sendable {
    public let name: String
    public var blocks: [MarkdownBlock]
}

/// The mark that begins code on lines of its own.
struct MarkdownFence {
    private let mark: Character
    private let size: Int

    init?(_ line: String) {
        guard spaces(line) <= 3 else { return nil }
        let body = text(of: line)
        guard let mark = body.first, mark == "`" || mark == "~" else { return nil }
        let size = body.prefix { $0 == mark }.count
        guard size >= 3, mark == "~" || !body.dropFirst(size).contains("`") else { return nil }
        (self.mark, self.size) = (mark, size)
    }

    func closes(_ line: String) -> Bool {
        let body = text(of: line)
        return spaces(line) <= 3 && body.prefix(while: { $0 == mark }).count >= size
            && body.drop(while: { $0 == mark }).allSatisfy { $0 == " " }
    }
}

/// Between two rules that are drawn for a terminal.
enum MarkdownInsight {
    private static let name = "★ Insight"

    /// The blanks before what stands on a line, and that: without the backticks around it, or the one before it
    /// where the other is still to come.
    private static func ruled(_ line: String, open: Bool) -> (blanks: Int, words: Substring)? {
        let blanks = line.prefix { $0 == " " }.count
        guard blanks < 4 else { return nil }
        var words = line.dropFirst(blanks)
        while words.last?.isWhitespace == true { words.removeLast() }
        guard words.first == "`" else { return (blanks, words) }
        words.removeFirst()
        if words.last == "`" { return (blanks, words.dropLast()) }
        return open ? (blanks, words) : nil
    }

    private static func isRule(_ words: Substring, _ least: Int) -> Bool {
        words.allSatisfy { $0 == "─" } && words.count >= least
    }

    /// The blanks before the rule that begins one, where `line` is that: also one whose end is still to come, where
    /// it is the last of a text that streams.
    static func begins(_ line: String, open: Bool) -> Int? {
        guard let (blanks, words) = ruled(line, open: open), words.hasPrefix(name) else { return nil }
        let rest = words.dropFirst(name.count)
        let rule = rest.drop { $0 == " " || $0 == "\t" }
        return rule.count < rest.count && isRule(rule, 3) || open && isRule(rule, 0) ? blanks : nil
    }

    static func interrupts(_ line: String) -> Bool { ruled(line, open: true)?.words.hasPrefix(name) == true }

    /// Whether the last line of a text that streams may come to be one.
    static func isBegun(_ line: String) -> Bool {
        var words = line.trimmingCharacters(in: .whitespaces)[...]
        if words.first == "`" { words.removeFirst() }
        return !words.isEmpty && words.count < name.count && name.hasPrefix(words)
    }

    /// The lines of the one whose first rule, after `blanks` blanks, is the line before `from`; and the line after
    /// the rule that ends it. One without that goes to the end of its text.
    static func lines(_ lines: [String], from: Int, blanks: Int, open: Bool) -> (inner: [String], next: Int?) {
        var fence: MarkdownFence?
        var inner = [String]()
        for at in lines.indices.dropFirst(from) {
            let line = lines[at]
            if let begun = fence {
                if begun.closes(line) { fence = nil }
            } else if let (own, words) = ruled(line, open: false), own == blanks, isRule(words, 3) {
                return (inner, at + 1)
            } else {
                fence = MarkdownFence(line)
            }
            inner.append(dropping(blanks, of: line))
        }
        // The rule that will end it is not shown while it is being written.
        if open, fence == nil, let last = inner.last, !isBlank(last), let (_, words) = ruled(last, open: true),
            isRule(words, 0)
        {
            inner.removeLast()
        }
        return (inner, nil)
    }
}

/// A part that folds, as it is written.
struct MarkdownFolded {
    /// Whether it is open at first.
    let isOpen: Bool
    /// What its title says, and whether more of that may come.
    private(set) var title = ""
    private(set) var more = false
    private(set) var lines: [String]
    /// The number of the first of its lines among those it is in.
    private(set) var first: Int
    /// Whether it ends, what stands behind that on the same line, and the line after it.
    let isClosed: Bool
    let after: String?
    let next: Int

    /// Where one ends that a line begins: that line, and where in it its last tag stands.
    typealias Ends = [Int: (line: Int, tag: Range<String.Index>)]

    /// A tag in a line, in letters of any size, which begins at `at`: where it ends.
    private static func tag(_ line: String, _ at: String.Index, _ name: String) -> String.Index? {
        guard let named = line.range(of: name, options: [.caseInsensitive, .anchored], range: at..<line.endIndex),
            named.upperBound < line.endIndex, " \t>".contains(line[named.upperBound]),
            let end = line[named.upperBound...].firstIndex(of: ">")
        else { return nil }
        return line.index(after: end)
    }

    /// Where the `<details>` that a line begins with stands.
    private static func details(_ line: String) -> Range<String.Index>? {
        guard spaces(line) <= 3, case let body = text(of: line), body.first == "<" else { return nil }
        return tag(line, body.startIndex, "<details").map { body.startIndex..<$0 }
    }

    static func interrupts(_ line: String) -> Bool { details(line) != nil }

    /// Whether the last line of a text that streams may come to be one of its tags.
    static func isBegun(_ line: String) -> Bool {
        let tag = line.trimmingCharacters(in: .whitespaces).lowercased()
        guard tag.count > 1, tag.first == "<" else { return false }
        return ["<details", "<summary", "</summary>", "</details>"].contains { $0.hasPrefix(tag) }
            || (tag.hasPrefix("<details ") || tag.hasPrefix("<summary ")) && !tag.contains(">")
    }

    /// Which of `lines` begins a part that ends. A tag in code is none.
    static func ends(_ lines: [String]) -> Ends {
        var ends = Ends()
        var begun = [Int?]()
        var fence: MarkdownFence?
        for (number, line) in lines.enumerated() {
            if let open = fence {
                if open.closes(line) { fence = nil }
                continue
            }
            fence = MarkdownFence(line)
            guard fence == nil, line.contains("<") else { continue }
            let first = details(line)?.lowerBound
            var (isCode, at) = (false, line.startIndex)
            while let next = line[at...].firstIndex(where: { $0 == "`" || $0 == "<" }) {
                if line[next] == "`" {
                    isCode.toggle()
                    at = line[next...].firstIndex { $0 != "`" } ?? line.endIndex
                    continue
                }
                let begins = isCode ? nil : tag(line, next, "<details")
                let closes = isCode ? nil : tag(line, next, "</details")
                if begins != nil {
                    begun.append(first == next ? number : nil)
                } else if let closes, let from = begun.popLast() ?? nil {
                    ends[from] = (number, next..<closes)
                }
                at = begins ?? closes ?? line.index(after: next)
            }
        }
        return ends
    }

    /// The one that begins on line `at`: none where it does not end, but in a text that streams (`open`). `known`:
    /// what `ends` says of these lines, once it was asked.
    init?(_ lines: [String], at: Int, _ known: inout Ends?, open: Bool) {
        let line = lines[at]
        guard let begins = Self.details(line) else { return nil }
        let ends = known ?? Self.ends(lines)
        known = ends
        let end = ends[at]
        guard end != nil || open else { return nil }
        if let end {
            self.lines =
                end.line == at
                ? [String(line[begins.upperBound..<end.tag.lowerBound])]
                : [String(line[begins.upperBound...])] + lines[(at + 1)..<end.line]
                    + [String(lines[end.line][..<end.tag.lowerBound])]
            let rest = String(lines[end.line][end.tag.upperBound...])
            after = isBlank(rest) ? nil : rest
        } else {
            self.lines = [String(line[begins.upperBound...])] + lines[(at + 1)...]
            after = nil
        }
        let said = line[begins].lowercased().dropLast().split(whereSeparator: \.isWhitespace).dropFirst()
        isOpen = said.contains { $0 == "open" || $0.hasPrefix("open=") }
        (isClosed, first) = (end != nil, at)
        next = min((end?.line ?? lines.count) + 1, lines.count)
        takeTitle(open: open && end == nil)
    }

    /// Takes its `<summary>` out of its lines, the first thing in them.
    private mutating func takeTitle(open: Bool) {
        guard let begins = lines.firstIndex(where: { !isBlank($0) }),
            var from = Self.tag(lines[begins], text(of: lines[begins]).startIndex, "<summary")
        else { return }
        var words = [String]()
        for at in begins..<lines.count {
            let line = lines[at]
            let close = line.range(of: "</summary>", options: .caseInsensitive, range: from..<line.endIndex)
            let part = line[from..<(close?.lowerBound ?? line.endIndex)].trimmingCharacters(in: .whitespaces)
            if !part.isEmpty { words.append(part) }
            if let close {
                title = words.joined(separator: "\n")
                lines = [String(line[close.upperBound...])] + lines[(at + 1)...]
                first += at
                return
            }
            if at + 1 < lines.count { from = lines[at + 1].startIndex }
        }
        // One that does not end is in the words, unless its end is to come.
        guard open else { return }
        (title, more, lines) = (words.joined(separator: "\n"), true, [])
    }

    /// Whether nothing is there to be shown of it yet.
    var comes: Bool { !isClosed && title.isEmpty && lines.allSatisfy(isBlank) }
}

/// The lines that begin a note, and what is in it.
enum MarkdownNotes {
    /// How the link of a name in the words begins, which leads to its note.
    static let to = "#^"

    static func isName(_ name: some Collection<Character>) -> Bool {
        !name.isEmpty && !name.contains { $0.isWhitespace || "[]^`".contains($0) }
    }

    /// The name of the note that a line begins, and what the note says there.
    static func begins(_ line: String) -> (name: String, says: String)? {
        guard spaces(line) <= 3 else { return nil }
        let body = text(of: line)
        guard body.hasPrefix("[^"), let end = body.range(of: "]:") else { return nil }
        let name = body[body.index(body.startIndex, offsetBy: 2)..<end.lowerBound]
        guard isName(name) else { return nil }
        return (String(name), String(body[end.upperBound...].drop(while: \.isWhitespace)))
    }

    /// Whether the last line of a text that streams may come to begin one.
    static func isBegun(_ line: String) -> Bool {
        let words = line.trimmingCharacters(in: .whitespaces)
        guard words.hasPrefix("[^") else { return false }
        return words.firstIndex(of: "]").map { words.index(after: $0) == words.endIndex } ?? true
    }

    /// The lines of the one that `lines[at]` begins, which `says` that there, and the line after them: what goes on
    /// in its paragraph, which `ends` tells, and what is set in by four after that.
    static func lines(
        _ lines: [String], at: Int, says: String, ends: (Int) -> Bool
    ) -> (inner: [String], next: Int) {
        var (inner, next) = ([says], at + 1)
        while next < lines.count {
            let line = lines[next]
            if isBlank(line) {
                inner.append("")
            } else if spaces(line) >= 4 {
                inner.append(dropping(4, of: line))
            } else if inner.last.map(isBlank) != true, !ends(next) {
                inner.append(line)
            } else {
                break
            }
            next += 1
        }
        // Blank lines at its end belong to none.
        while inner.count > 1, let last = inner.last, isBlank(last) {
            inner.removeLast()
            next -= 1
        }
        return (inner, next)
    }

    /// The name of a note that nobody wrote is what it was in the text, as `[^a-z]` is. In one that streams (`open`)
    /// a number waits for its note.
    static func settled(_ blocks: [MarkdownBlock], open: Bool) -> [MarkdownBlock] {
        var written = Set<String>()
        names(blocks, &written)
        return blocks.map { $0.each { settled($0, written, open: open) } }
    }

    static func settled(_ spans: [MarkdownSpan], _ written: Set<String> = [], open: Bool = false) -> [MarkdownSpan] {
        guard spans.contains(where: \.note) else { return spans }
        var all = [MarkdownSpan]()
        for var span in spans {
            let waits = open && span.text.allSatisfy { $0.isASCII && $0.isNumber }
            if span.note, !waits, !written.contains(span.text.lowercased()) {
                (span.text, span.note, span.link) = ("[^\(span.text)]", false, nil)
            }
            if let last = all.last, last.sameStyle(span) {
                all[all.count - 1].add(span)
            } else {
                all.append(span)
            }
        }
        return all
    }

    private static func names(_ blocks: [MarkdownBlock], _ all: inout Set<String>) {
        for block in blocks {
            switch block {
            case .notes(let notes):
                for note in notes {
                    all.insert(note.name.lowercased())
                    names(note.blocks, &all)
                }
            case .quote(let inside), .callout(_, let inside), .folded(_, _, let inside): names(inside, &all)
            case .list(_, _, let items): for item in items { names(item.blocks, &all) }
            default: break
            }
        }
    }
}

extension MarkdownBlock {
    /// The same with all its words, a paragraph, a title or a cell at a time, as `with` has them.
    public func each(_ with: ([MarkdownSpan]) -> [MarkdownSpan]) -> Self {
        func all(_ blocks: [Self]) -> [Self] { blocks.map { $0.each(with) } }
        switch self {
        case .paragraph(let spans): return .paragraph(with(spans))
        case .heading(let level, let spans): return .heading(level: level, spans: with(spans))
        case .quote(let blocks): return .quote(all(blocks))
        case .callout(let of, let blocks): return .callout(of, all(blocks))
        case .folded(let title, let open, let blocks): return .folded(title: with(title), open: open, blocks: all(blocks))
        case .notes(let notes): return .notes(notes.map { MarkdownNote(name: $0.name, blocks: all($0.blocks)) })
        case .list(let ordered, let start, var items):
            for at in items.indices { items[at].blocks = all(items[at].blocks) }
            return .list(ordered: ordered, start: start, items: items)
        case .table(let align, let head, let rows):
            return .table(align: align, head: head.map(with), rows: rows.map { $0.map(with) })
        case .code, .formula, .rule, .page, .pictures: return self
        }
    }

    /// The blocks in it, each with its way from here: as the numbers of a list's item, a note or what a part that
    /// folds has under its title, which is 1.
    public var inside: [(way: [Int], block: Self)] {
        switch self {
        case .quote(let blocks), .callout(_, let blocks): blocks.enumerated().map { ([$0], $1) }
        case .folded(_, _, let blocks): blocks.enumerated().map { ([1, $0], $1) }
        case .list(_, _, let items):
            items.enumerated().flatMap { n, item in item.blocks.enumerated().map { ([n, $0], $1) } }
        case .notes(let notes):
            notes.enumerated().flatMap { n, note in note.blocks.enumerated().map { ([n, $0], $1) } }
        default: []
        }
    }
}
