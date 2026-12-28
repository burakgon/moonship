import MoonshipBridge
import SwiftUI
import UIKit

/// One text of a message as it can be marked: a paragraph, a heading, the
/// words of a list's item, a block of code, a cell of a table.
struct ChatPiece: Equatable {
    /// What parts it from the one before it where both are copied.
    enum Gap: String { case paragraph = "\n\n", line = "\n", cell = "\t" }

    /// Where it stands in its row: the number of its block, of an item in
    /// that, of a cell.
    let path: [Int]
    /// Its words as they are read.
    var words: String
    /// What its list puts before it.
    var lead = ""
    var gap = Gap.paragraph

    /// The texts of an answer, in the order they are read. `path` is that of
    /// what holds these blocks, `inset` how far in their list stands.
    static func of(_ blocks: [MarkdownBlock], path: [Int] = [], inset: String = "") -> [ChatPiece] {
        blocks.enumerated().flatMap { at, block -> [ChatPiece] in
            let path = path + [at]
            switch block {
            case .paragraph(let spans), .heading(_, let spans):
                return [ChatPiece(path: path, words: words(spans), lead: inset)]
            case .code(_, let text, _, _), .formula(_, let text):
                return [ChatPiece(path: path, words: text)]
            case .quote(let blocks), .callout(_, let blocks):
                return of(blocks, path: path, inset: inset)
            case .folded(let title, _, let blocks):
                let name = title.isEmpty ? [] : [ChatPiece(path: path + [0], words: words(title), lead: inset)]
                return name + of(blocks, path: path + [1], inset: inset)
            case .notes(let notes):
                return notes.enumerated().flatMap { number, note -> [ChatPiece] in
                    var pieces = of(note.blocks, path: path + [number], inset: inset)
                    guard !pieces.isEmpty else { return [] }
                    pieces[0].lead = inset + "[\(note.name)] "
                    if number > 0 { pieces[0].gap = .line }
                    return pieces
                }
            case .list(let ordered, let start, let items):
                return items.enumerated().flatMap { number, item -> [ChatPiece] in
                    let mark = ordered ? "\(start + number). " : "- "
                    let further = inset + String(repeating: " ", count: mark.count)
                    var pieces = of(item.blocks, path: path + [number], inset: further)
                    guard !pieces.isEmpty else { return [] }
                    pieces[0].lead = inset + mark + (item.check.map { $0 ? "[x] " : "[ ] " } ?? "")
                    // The first item of a list in another follows what that one says.
                    if number > 0 || !inset.isEmpty { pieces[0].gap = .line }
                    return pieces
                }
            case .rule, .page, .pictures:
                return []
            case .table(_, let head, let rows):
                return ([head] + rows).enumerated().flatMap { row, cells in
                    cells.prefix(head.count).enumerated().map { column, spans in
                        ChatPiece(
                            path: path + [row, column], words: words(spans),
                            gap: column > 0 ? .cell : row > 0 ? .line : .paragraph)
                    }
                }
            }
        }
    }

    private static func words(_ spans: [MarkdownSpan]) -> String { spans.map(\.text).joined() }

    /// Those of a row of the chat: what was said in it, and what went wrong. Its steps and
    /// buttons are none, and of its thoughts those that are `opened`.
    @MainActor static func of(_ row: ChatFeed.Row, opened: Set<String> = []) -> [ChatPiece] {
        switch row {
        case .user(let item) where item.part != nil: of(ChatMarkdown.blocks(item.text))
        case .user(let item): item.ownWords.isEmpty ? [] : [ChatPiece(path: [0], words: item.ownWords)]
        case .text(let item, _): of(item.blocks)
        case .thought(let item) where opened.contains(item.id): of(ChatMarkdown.blocks(item.text, open: item.open))
        case .steps(_, _, let shown, _), .agents(_, _, let shown, _):
            // What a sub-agent said stands among them.
            shown.enumerated().flatMap { at, item in
                item.kind == "text" || item.kind == "thought" && opened.contains(item.id)
                    ? of(item.blocks, path: [at]) : []
            }
        case .note(let item) where item.clone == nil:
            [ChatPiece(path: [0], words: ChatNote.words(item))]
                + (ChatNote.more(item).map { [ChatPiece(path: [1], words: $0, gap: .line)] } ?? [])
        default: []
        }
    }
}

/// What is marked in a chat: from one place in its words to another, over all
/// that was said between them. A place is a row's, by its id: rows that come
/// in over it, or under it, change nothing.
@MainActor @Observable final class ChatMarks {
    struct Key: Hashable {
        let row: String
        let path: [Int]
    }

    /// Before the character of a text that has this number, in UTF-16.
    struct Place: Hashable {
        let key: Key
        let offset: Int
    }

    /// The texts on the screen tell where each of their characters is: only
    /// from a touch that may mark some of them until nothing is marked.
    private(set) var reads = false
    /// The row that is read aloud, whose texts tell it all the while.
    var aloud: String?
    /// The first and the last place, in the order they are read.
    @ObservationIgnored private(set) var range: (first: Place, last: Place)?
    var stands: Bool { range != nil }

    /// The rows of the chat now, from the top.
    @ObservationIgnored private var rows = [String]()
    @ObservationIgnored private var index = [String: Int]()
    @ObservationIgnored var row: (String) -> ChatFeed.Row? = { _ in nil }
    @ObservationIgnored var opened: () -> Set<String> = { [] }
    /// The texts of the rows that were asked for, until those change.
    @ObservationIgnored private var pieces = [String: [ChatPiece]]()
    /// The words of the texts that were on the screen since something is
    /// marked, as they were shown: a formula that is drawn is one character.
    @ObservationIgnored private var shown = [Key: (words: String, drawn: [String])]()
    /// Those on the screen.
    @ObservationIgnored private(set) var views = [Key: ChatPieceView]()
    /// Something of them moved, came or went.
    @ObservationIgnored var changed: () -> Void = {}

    // MARK: What is on the screen

    func read(_ reads: Bool) {
        guard self.reads != reads else { return }
        self.reads = reads
        if !reads { (pieces, shown) = ([:], shown.filter { $0.key.row == aloud }) }
    }

    func came(_ view: ChatPieceView) {
        views[view.key] = view
        shown[view.key] = (view.words, view.drawn)
        changed()
    }

    func went(_ view: ChatPieceView) {
        guard views[view.key] === view else { return }
        views[view.key] = nil
        changed()
    }

    /// The chat has these rows now. False where what was marked is no more.
    func has(_ rows: [String]) -> Bool {
        pieces = [:]
        if self.rows != rows {
            self.rows = rows
            index = Dictionary(rows.enumerated().map { ($1, $0) }, uniquingKeysWith: { a, _ in a })
        }
        guard let range else { return true }
        return index[range.first.key.row] != nil && index[range.last.key.row] != nil
    }

    func mark(_ first: Place?, _ last: Place?) {
        guard let first, let last, first != last else {
            range = nil
            return
        }
        range = isBefore(last, first) ? (last, first) : (first, last)
    }

    /// The word that a finger is on, by the place between two characters nearest to it. Of anything
    /// else, the character.
    func word(at place: Place) -> (first: Place, last: Place)? {
        let words = words(place.key) as NSString
        guard words.length > 0 else { return nil }
        let after = min(place.offset, words.length - 1)
        var found: NSRange?
        for at in [after, max(0, after - 1)] where found == nil {
            words.enumerateSubstrings(in: words.lineRange(for: NSRange(location: at, length: 0)), options: .byWords) {
                _, range, _, stop in
                if NSLocationInRange(at, range) { found = range }
                stop.pointee = ObjCBool(range.location > at || found != nil)
            }
        }
        let range = found ?? words.rangeOfComposedCharacterSequence(at: after)
        return (Place(key: place.key, offset: range.location), Place(key: place.key, offset: NSMaxRange(range)))
    }

    // MARK: The order of all texts

    private func pieces(of row: String) -> [ChatPiece] {
        if let known = pieces[row] { return known }
        let made = self.row(row).map { ChatPiece.of($0, opened: opened()) } ?? []
        pieces[row] = made
        return made
    }

    private func piece(_ key: Key) -> ChatPiece? { pieces(of: key.row).first { $0.path == key.path } }

    /// The words of a text as it is on the screen, or would be.
    func words(_ key: Key) -> String { shown[key]?.words ?? piece(key)?.words ?? "" }

    func length(_ key: Key) -> Int { words(key).utf16.count }

    func isBefore(_ a: Place, _ b: Place) -> Bool {
        if a.key == b.key { return a.offset < b.offset }
        return isBefore(a.key, b.key)
    }

    func isBefore(_ a: Key, _ b: Key) -> Bool {
        guard a.row == b.row else { return index[a.row] ?? 0 < index[b.row] ?? 0 }
        return a.path.lexicographicallyPrecedes(b.path)
    }

    /// The text after that one, or before it, whatever stands between them.
    func neighbour(_ key: Key, after: Bool) -> Key? {
        let here = pieces(of: key.row)
        if let at = here.firstIndex(where: { $0.path == key.path }) {
            let next = after ? at + 1 : at - 1
            if here.indices.contains(next) { return Key(row: key.row, path: here[next].path) }
        }
        guard var at = index[key.row] else { return nil }
        while true {
            at += after ? 1 : -1
            guard rows.indices.contains(at) else { return nil }
            let there = pieces(of: rows[at])
            if let next = after ? there.first : there.last { return Key(row: rows[at], path: next.path) }
        }
    }

    /// The first text of a row, or the last.
    func end(of row: String, last: Bool) -> Place? {
        let here = pieces(of: row)
        guard let piece = last ? here.last : here.first else { return nil }
        let key = Key(row: row, path: piece.path)
        return Place(key: key, offset: last ? length(key) : 0)
    }

    /// Where all of the chat that is here begins, or ends.
    func end(last: Bool) -> Place? {
        (last ? rows.reversed() : rows).lazy.compactMap { self.end(of: $0, last: last) }.first
    }

    /// So many characters on from there, with one for the end of each text.
    func place(_ from: Place, by count: Int) -> Place? {
        var (key, offset) = (from.key, from.offset + count)
        while offset < 0 {
            guard let before = neighbour(key, after: false) else { return nil }
            key = before
            offset += length(key) + 1
        }
        while offset > length(key) {
            guard let next = neighbour(key, after: true) else { return nil }
            offset -= length(key) + 1
            key = next
        }
        return Place(key: key, offset: offset)
    }

    func distance(_ a: Place, _ b: Place) -> Int {
        if a.key == b.key { return b.offset - a.offset }
        if isBefore(b, a) { return -distance(b, a) }
        var count = length(a.key) - a.offset + 1
        var key = a.key
        while let next = neighbour(key, after: true), next != b.key {
            count += length(next) + 1
            key = next
        }
        return count + b.offset
    }

    /// The texts between two places, with what of each lies between them.
    func parts(_ first: Place, _ last: Place) -> [(key: Key, range: Range<Int>)] {
        var parts = [(key: Key, range: Range<Int>)]()
        var key = first.key
        while true {
            let from = key == first.key ? first.offset : 0
            let to = key == last.key ? last.offset : length(key)
            parts.append((key, min(from, to)..<max(from, to)))
            guard key != last.key, let next = neighbour(key, after: true), !isBefore(last.key, next) else { return parts }
            key = next
        }
    }

    /// The words between them, a line for each text.
    func text(_ first: Place, _ last: Place) -> String {
        parts(first, last).map { Self.cut(words($0.key), $0.range) }.joined(separator: "\n")
    }

    /// What is copied: as it is read, with a list's marks where the whole of
    /// an item's beginning is marked with others.
    var copied: String {
        guard let range else { return "" }
        let parts = parts(range.first, range.last)
        var copied = ""
        for (at, part) in parts.enumerated() {
            let piece = piece(part.key)
            if at > 0 { copied += (part.key.row == parts[at - 1].key.row ? piece?.gap ?? .line : .paragraph).rawValue }
            if parts.count > 1, part.range.lowerBound == 0 { copied += piece?.lead ?? "" }
            copied += written(part.key, part.range)
        }
        return copied
    }

    /// Of a formula that is drawn, what it was written as.
    private func written(_ key: Key, _ range: Range<Int>) -> String {
        let words = words(key)
        guard let drawn = shown[key]?.drawn, !drawn.isEmpty else { return Self.cut(words, range) }
        let before = Self.cut(words, 0..<range.lowerBound).count(where: { $0 == ChatSpans.drawn })
        var next = before
        return Self.cut(words, range).reduce(into: "") { text, character in
            if character == ChatSpans.drawn, drawn.indices.contains(next) {
                text += drawn[next]
                next += 1
            } else {
                text.append(character)
            }
        }
    }

    private static func cut(_ words: String, _ range: Range<Int>) -> String {
        let units = words.utf16
        let from = units.index(units.startIndex, offsetBy: range.lowerBound, limitedBy: units.endIndex) ?? units.endIndex
        let to = units.index(units.startIndex, offsetBy: range.upperBound, limitedBy: units.endIndex) ?? units.endIndex
        return String(words[from..<max(from, to)])
    }
}

/// How the texts of an answer are marked where they stand.
enum ChatMarking {
    /// Each by itself, as anywhere on the phone.
    case alone
    /// Together with all others of a chat.
    case together(ChatMarks)
    /// Not at all: they are only measured.
    case never

    @MainActor var list: ChatMarks? { if case .together(let marks) = self { marks } else { nil } }
}

extension EnvironmentValues {
    @Entry var chatMarks: ChatMarking?
    /// The row of the chat that a text is in, and where in it that begins.
    @Entry var chatRow = ""
    @Entry var chatPath = [Int]()
}

/// A text of an answer that can be marked: in a chat together with all that
/// stands around it, elsewhere by itself.
struct ChatMarkable: ViewModifier {
    let path: [Int]
    let words: String
    /// What the formulas among them that are drawn say.
    var drawn = [String]()
    /// How much further in what a line goes on with is drawn (`GoesOnFurther`).
    var further: CGFloat = 0
    /// A finger held on it begins to mark: not on a person's own message,
    /// which has a menu.
    var begins = true
    /// The links among them, in order.
    var links = [(words: String, url: URL)]()
    /// All of it as one text, where it is drawn in parts.
    var whole: AnyView?
    @Environment(\.chatMarks) private var marks
    @Environment(\.chatRow) private var row
    @Environment(\.chatPath) private var outer

    func body(content: Content) -> some View {
        switch marks ?? .alone {
        case .together(let marks):
            // SwiftUI lays a text out once more to tell where its letters are, for as long as somebody
            // asks: so nobody does but while some may be marked, and then of a copy that nobody sees,
            // as a text that is asked for the first time is another one and loses the finger on it.
            content.overlay {
                if marks.reads || marks.aloud == row {
                    Group { if let whole { whole } else { content } }.fixedSize(horizontal: false, vertical: true).hidden()
                        .overlayPreferenceValue(Text.LayoutKey.self) { layouts in
                            GeometryReader { place in
                                ChatPieceMark(
                                    marks: marks, key: .init(row: row, path: outer + path), words: words, drawn: drawn,
                                    further: further, begins: begins, links: links, texts: layouts.map { ($0.layout, place[$0.origin]) })
                            }
                        }
                        .allowsHitTesting(false).accessibilityHidden(true)
                }
            }
        case .alone where begins: content.textSelection(.enabled)
        case .alone, .never: content
        }
    }
}

private struct ChatPieceMark: UIViewRepresentable {
    let marks: ChatMarks
    let key: ChatMarks.Key
    let words: String
    let drawn: [String]
    let further: CGFloat
    let begins: Bool
    let links: [(words: String, url: URL)]
    let texts: [(layout: Text.Layout, origin: CGPoint)]

    func makeUIView(context: Context) -> ChatPieceView { ChatPieceView(marks) }

    func updateUIView(_ view: ChatPieceView, context: Context) {
        view.links = links
        view.show(key, words: words, drawn: drawn, further: further, begins: begins, texts: texts)
    }
}

/// Lies over a text while some of the chat is marked, or may be soon, and
/// knows where each of its characters is.
final class ChatPieceView: UIView {
    /// What a glyph stands for: characters from one to another, and where.
    struct Cell {
        let from: Int
        var to: Int
        let left, right: CGFloat
        let back: Bool
    }

    struct Line {
        let from: Int
        var to: Int
        /// As high as its words, and up to the next line's.
        let words: CGRect
        var band: CGRect
        fileprivate let text: Text.Layout.Line
        fileprivate let origin: CGPoint
        /// Where its paragraph begins.
        fileprivate let start: Int
    }

    private(set) var key = ChatMarks.Key(row: "", path: [])
    private(set) var words = ""
    private(set) var drawn = [String]()
    var links = [(words: String, url: URL)]()
    private var further: CGFloat = 0
    private(set) var begins = true
    private var texts = [(layout: Text.Layout, origin: CGPoint)]()
    private weak var marks: ChatMarks?

    init(_ marks: ChatMarks) {
        self.marks = marks
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        isAccessibilityElement = false
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    func show(
        _ key: ChatMarks.Key, words: String, drawn: [String], further: CGFloat = 0, begins: Bool,
        texts: [(layout: Text.Layout, origin: CGPoint)]
    ) {
        let isSame = key == self.key && words == self.words && begins == self.begins && further == self.further
            && texts.elementsEqual(self.texts) { $0.origin == $1.origin && $0.layout == $1.layout }
        guard !isSame else { return }
        if key != self.key { marks?.went(self) }
        (self.key, self.words, self.drawn, self.begins, self.texts) = (key, words, drawn, begins, texts)
        self.further = further
        known = nil
        cells = [:]
        if window != nil { marks?.came(self) }
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil { marks?.came(self) } else { marks?.went(self) }
    }

    override var frame: CGRect {
        didSet { if frame != oldValue, window != nil { marks?.changed() } }
    }

    // MARK: Its lines

    private var known: [Line]?
    private var cells = [Int: [Cell]]()

    var lines: [Line] {
        if let known { return known }
        let units = Array(words.utf16)
        let starts = [0] + units.indices.filter { units[$0] == 10 || units[$0] == 0x2029 }.map { $0 + 1 }
        var (lines, paragraph) = ([Line](), 0)
        for (layout, origin) in texts {
            for line in layout {
                let first = line.first ?? 0
                let origin = CGPoint(x: origin.x + (first > 0 ? further : 0), y: origin.y)
                if first == 0, !lines.isEmpty { paragraph += 1 }
                // While a text gives way to another one, both of them are drawn.
                guard starts.indices.contains(paragraph) else { break }
                let from = starts[paragraph] + first
                let rect = line.typographicBounds.rect.offsetBy(dx: origin.x, dy: origin.y)
                if let last = lines.indices.last {
                    lines[last].to = from
                    lines[last].band.size.height = max(lines[last].band.height, rect.minY - lines[last].band.minY)
                }
                let top = lines.last?.band.maxY ?? rect.minY
                let band = CGRect(x: rect.minX, y: min(top, rect.minY), width: rect.width, height: rect.maxY - min(top, rect.minY))
                lines.append(
                    Line(
                        from: from, to: units.count, words: rect, band: band, text: line, origin: origin,
                        start: starts[paragraph]))
            }
        }
        known = lines
        return lines
    }

    private func cells(_ at: Int) -> [Cell] {
        if let known = cells[at] { return known }
        let line = lines[at]
        var made = [Cell]()
        for run in line.text {
            let back = run.layoutDirection == .rightToLeft
            for glyph in run {
                guard let from = glyph.characterIndices.map(\.number).min() else { continue }
                let rect = glyph.typographicBounds.rect.offsetBy(dx: line.origin.x, dy: 0)
                made.append(Cell(from: line.start + from, to: line.start + from, left: rect.minX, right: rect.maxX, back: back))
            }
        }
        made.sort { $0.from < $1.from }
        // Several glyphs can stand for one character, and one for several.
        var joined = [Cell]()
        for cell in made {
            if let last = joined.last, last.from == cell.from {
                joined[joined.count - 1] = Cell(
                    from: last.from, to: last.to, left: min(last.left, cell.left), right: max(last.right, cell.right), back: last.back)
            } else {
                joined.append(cell)
            }
        }
        for at in joined.indices { joined[at].to = at + 1 < joined.count ? joined[at + 1].from : max(line.to, joined[at].from + 1) }
        cells[at] = joined
        return joined
    }

    /// The line that has the place before that character. The end of one that
    /// goes on in the next is the beginning of that.
    private func line(of offset: Int) -> Int? {
        let lines = lines
        return lines.lastIndex { $0.from <= offset } ?? lines.indices.first
    }

    /// Where a caret before that character stands.
    func caret(_ offset: Int) -> CGRect {
        guard let at = line(of: offset) else { return CGRect(x: 0, y: 0, width: 2, height: bounds.height) }
        let line = lines[at]
        return CGRect(x: x(offset, in: at) - 1, y: line.band.minY, width: 2, height: line.band.height)
    }

    private func x(_ offset: Int, in at: Int) -> CGFloat {
        let cells = cells(at)
        guard let last = cells.last else { return lines[at].words.minX }
        guard let cell = cells.last(where: { $0.from <= offset }), offset < last.to || cell.from != last.from else {
            return offset <= cells[0].from ? (cells[0].back ? cells[0].right : cells[0].left) : last.back ? last.left : last.right
        }
        let part = CGFloat(offset - cell.from) / CGFloat(max(1, cell.to - cell.from))
        return cell.back ? cell.right - part * (cell.right - cell.left) : cell.left + part * (cell.right - cell.left)
    }

    /// The place nearest to a point of its own.
    func offset(at point: CGPoint) -> Int {
        let lines = lines
        guard let at = lines.firstIndex(where: { point.y < $0.band.maxY }) ?? lines.indices.last else { return 0 }
        let cells = cells(at)
        guard let nearest = cells.min(by: { Self.away(point.x, $0) < Self.away(point.x, $1) }) else { return lines[at].from }
        let isPast = point.x > (nearest.left + nearest.right) / 2
        let offset = isPast != nearest.back ? nearest.to : nearest.from
        // The blank that a line ends with is not drawn over the next one's beginning.
        guard at + 1 < lines.count, offset >= lines[at].to else { return whole(offset) }
        return whole(lines[at].to - 1)
    }

    private static func away(_ x: CGFloat, _ cell: Cell) -> CGFloat {
        x < cell.left ? cell.left - x : x > cell.right ? x - cell.right : 0
    }

    /// Never in the middle of a character that is made of several.
    private func whole(_ offset: Int) -> Int {
        let units = words.utf16
        guard offset > 0 else { return 0 }
        guard let index = units.index(units.startIndex, offsetBy: offset, limitedBy: units.endIndex), index < units.endIndex
        else { return units.count }
        return units.distance(from: units.startIndex, to: words.rangeOfComposedCharacterSequence(at: index).lowerBound)
    }

    /// The ground of what is marked from one character to another, line by
    /// line: all of a line that goes on in the next.
    func rects(_ range: Range<Int>, on: Bool) -> [CGRect] {
        let lines = lines
        let right = max(bounds.width, lines.map(\.words.maxX).max() ?? 0)
        return lines.indices.compactMap { at in
            let line = lines[at]
            let isLast = at == lines.count - 1
            guard line.from < range.upperBound || on && isLast, line.to > range.lowerBound || isLast && range.lowerBound >= line.from
            else { return nil }
            let from = max(range.lowerBound, line.from)
            let goesOn = range.upperBound >= line.to && (!isLast || on)
            let to = min(range.upperBound, line.to)
            let ends = cells(at)
            if ends.contains(where: \.back), from > line.from || !goesOn {
                let marked = ends.filter { $0.from < to && $0.to > from }
                guard let left = marked.map(\.left).min(), let end = marked.map(\.right).max() else { return nil }
                return CGRect(x: left, y: line.band.minY, width: end - left, height: line.band.height)
            }
            let left = from <= line.from ? min(line.words.minX, x(from, in: at)) : x(from, in: at)
            let end = goesOn ? right : x(to, in: at)
            guard end >= left else { return nil }
            return CGRect(x: left, y: line.band.minY, width: end - left, height: line.band.height)
        }
    }

    /// What of it is in sight where it moves sideways in a box of its own.
    var inSight: CGRect {
        var seen = bounds
        var view = superview
        while let one = view, !(one is UICollectionView) {
            if let box = one as? UIScrollView { seen = seen.intersection(box.convert(box.bounds, to: self)) }
            view = one.superview
        }
        return seen
    }
}
