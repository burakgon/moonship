import SwiftUI
import UIKit

// How a thing in a field's words is drawn: its sign and its name, on a small round ground among the words.
// The text is never changed. What a line shows for it is a paragraph of as many letters, of which those
// that are not its name have no width: a caret, what is marked and what is copied go by the words as they
// were written.

extension NSAttributedString.Key {
    /// Marks the letters of one, for its ground and its sign.
    fileprivate static let fieldPiece = NSAttributedString.Key("moonship.field-piece")
}

/// What is known of one where it is drawn.
private final class PieceMark: NSObject {
    let sort: FieldPiece.Sort
    let size: PieceSize
    /// From its beginning to its end.
    let wide: CGFloat

    init(_ sort: FieldPiece.Sort, _ size: PieceSize, wide: CGFloat) {
        (self.sort, self.size, self.wide) = (sort, size, wide)
    }
}

/// The room around the letters of one, by the font of the words it stands among.
struct PieceSize {
    let font: UIFont
    private var unit: CGFloat { font.pointSize / 17 }
    var before: CGFloat { 5 * unit }
    var sign: CGFloat { 14 * unit }
    var after: CGFloat { 6 * unit }
    var round: CGFloat { 5 * unit }

    func between(_ sort: FieldPiece.Sort) -> CGFloat { (sort == .command ? 1 : 4) * unit }

    /// From where it begins to its name.
    func lead(_ sort: FieldPiece.Sort) -> CGFloat {
        before + (sort == .command ? wide("/") : sign) + between(sort)
    }

    func wide(_ words: String) -> CGFloat { (words as NSString).size(withAttributes: [.font: font]).width }

    /// The widest one is, where its line has as much: a comma or a bracket behind it stays with it.
    static func most(in room: CGFloat, _ font: UIFont) -> CGFloat {
        let unit = font.pointSize / 17
        return min(280 * unit, room - 12 * unit)
    }
}

/// The letters that are drawn for one.
struct PieceLetters {
    /// It has no width, and no line ends beside it.
    private static let hidden: UInt16 = 0x2060
    /// A blank and a hyphen where no line ends.
    private static let blank: UInt16 = 0xa0, hyphen: UInt16 = 0x2011
    private static let dots: UInt16 = 0x2026

    let piece: FieldPiece
    let size: PieceSize
    /// As many as its words have: the first is the room of its sign.
    private let all: [UInt16]
    /// The last of them that is seen.
    private let last: Int

    /// `words`: all that stands in the field. `most`: as wide as it may be.
    init(_ piece: FieldPiece, of words: [UInt16], _ size: PieceSize, most: CGFloat) {
        (self.piece, self.size) = (piece, size)
        var all = [UInt16](repeating: Self.hidden, count: piece.at.count)
        all[0] = Self.blank
        let name = words[piece.shown].map { letter -> UInt16 in
            switch letter {
            case 0x20, 0x09: Self.blank
            case 0x2d: Self.hyphen
            default: letter
            }
        }
        let first = piece.shown.lowerBound - piece.at.lowerBound
        let seen = Self.fitting(name, size, most - size.lead(piece.sort) - size.after)
        all.replaceSubrange(first..<first + name.count, with: seen)
        self.all = all
        last = all.lastIndex { $0 != Self.hidden } ?? 0
    }

    /// A name that has no room loses its middle, as in the window.
    private static func fitting(_ name: [UInt16], _ size: PieceSize, _ room: CGFloat) -> [UInt16] {
        func wide(_ letters: [UInt16]) -> CGFloat { size.wide(String(decoding: letters, as: UTF16.self)) }
        guard wide(name) > room, name.count > 3 else { return name }
        func cut(_ left: Int) -> [UInt16] {
            var (head, tail) = ((left + 1) / 2, left / 2)
            // Never within a letter of two.
            if head > 0, UTF16.isLeadSurrogate(name[head - 1]) { head -= 1 }
            if tail > 0, UTF16.isTrailSurrogate(name[name.count - tail]) { tail -= 1 }
            let gone = name.count - head - tail
            return name[..<head] + [dots] + [UInt16](repeating: hidden, count: gone - 1) + name[(name.count - tail)...]
        }
        var (least, most) = (0, name.count - 1)
        while least < most {
            let middle = (least + most + 1) / 2
            if wide(cut(middle)) <= room { least = middle } else { most = middle - 1 }
        }
        return cut(least)
    }

    /// Puts them in the place of its words; `start`: where the paragraph begins in the text.
    func put(into words: NSMutableAttributedString, from start: Int, ink: UIColor) {
        let at = NSRange(location: piece.at.lowerBound - start, length: piece.at.count)
        words.replaceCharacters(in: at, with: String(decoding: all, as: UTF16.self))
        words.removeAttribute(.kern, range: at)
        let mark = PieceMark(piece.sort, size, wide: size.lead(piece.sort) + size.wide(name) + size.after)
        // From left to right also among words that go the other way.
        let way = NSWritingDirection.leftToRight.rawValue | NSWritingDirectionFormatType.embedding.rawValue
        words.addAttributes([.foregroundColor: ink, .fieldPiece: mark, .writingDirection: [way]], range: at)
        words.addAttribute(
            .kern, value: size.lead(piece.sort) - size.wide("\u{a0}"), range: NSRange(location: at.location, length: 1))
        let end = words.mutableString.rangeOfComposedCharacterSequence(at: at.location + last)
        words.addAttribute(.kern, value: size.after, range: end)
    }

    /// The letters of it that are seen, without its sign.
    private var name: String { String(decoding: all.dropFirst().filter { $0 != Self.hidden }, as: UTF16.self) }

    /// The same as wide in one line, for who measures the words.
    var measured: AttributedString {
        var name = name
        let last = name.popLast().map(String.init) ?? ""
        // Where a line would end within it, it does not.
        let words = name.map { Self.mayEnd($0) ? "\($0)\u{2060}" : String($0) }.joined()
        var room = AttributedString("\u{a0}")
        room.kern = size.lead(piece.sort) - size.wide("\u{a0}") + size.wide(name) - size.wide(words)
        var end = AttributedString(last)
        end.kern = size.after
        return room + AttributedString(words) + end
    }

    /// Whether a line may end behind it.
    private static func mayEnd(_ letter: Character) -> Bool {
        guard let first = letter.unicodeScalars.first, first.value < 0xe00 else {
            return !letter.unicodeScalars.contains { $0.value == hyphen }
        }
        return !first.properties.isAlphabetic && first.properties.numericType == nil && !"._\u{a0}".contains(letter)
    }
}

/// Draws the things of a text among its words: the paragraphs its view shows for its own, and the ground and
/// the sign of each.
@MainActor
class PieceParagraphs: NSObject, @preconcurrency NSTextContentStorageDelegate,
    @preconcurrency NSTextLayoutManagerDelegate
{
    /// A text, and those in it.
    struct Read {
        let words: String
        let letters: [UInt16]
        let pieces: [FieldPiece]
    }

    private(set) weak var layout: NSTextLayoutManager?
    /// What stands there now, until it is changed; and what stood there before.
    private var stands: Read?
    private(set) var stood: Read?
    /// Who was asked about this text before, and is asked for all else: on the main thread, as all of a
    /// text on the screen is.
    nonisolated(unsafe) private weak var contentsOwn: (any NSTextContentStorageDelegate)?
    nonisolated(unsafe) private weak var layoutsOwn: (any NSTextLayoutManagerDelegate)?

    var content: NSTextContentStorage? { layout?.textContentManager as? NSTextContentStorage }

    /// From now on it draws in this text; false for one of the older kind, whose words stay as they are.
    @discardableResult
    func draw(in new: NSTextLayoutManager?) -> Bool {
        guard new !== layout else { return new != nil }
        let changes = NSTextStorage.willProcessEditingNotification
        NotificationCenter.default.removeObserver(self, name: changes, object: nil)
        (layout, stands, stood, rooms) = (new, nil, nil, [])
        guard let new, let content, let storage = content.textStorage else { return false }
        (contentsOwn, layoutsOwn) = (content.delegate, new.delegate)
        (content.delegate, new.delegate) = (self, self)
        NotificationCenter.default.addObserver(self, selector: #selector(isChanged), name: changes, object: storage)
        return true
    }

    /// All of it is drawn anew.
    func drawAnew() {
        guard let content, let storage = content.textStorage, storage.length > 0 else { return }
        rooms = []
        content.performEditingTransaction {
            storage.edited(
                .editedAttributes, range: NSRange(location: 0, length: storage.length), changeInLength: 0)
        }
    }

    @objc private func isChanged() {
        if let stands { stood = stands }
        stands = nil
    }

    /// Those in a text that stands there now, and how wide its lines are.
    func find(in words: String, _ letters: [UInt16]) -> [FieldPiece] { [] }
    var room: CGFloat { .infinity }
    /// How wide they were as those that stand there were drawn.
    private var rooms = Set<CGFloat>()

    /// The widest one may be.
    func most(_ font: UIFont) -> CGFloat { PieceSize.most(in: room, font) }

    /// Whether one was drawn for lines of another width: SwiftUI makes a field narrow for a moment.
    var isOutgrown: Bool { rooms.contains { $0 != room } }

    /// What stands there now, looked through once for each change.
    var read: Read {
        if let stands { return stands }
        let words = content?.textStorage?.string ?? ""
        let letters = Array(words.utf16)
        let read = Read(words: words, letters: letters, pieces: find(in: words, letters))
        stands = read
        return read
    }

    func textContentStorage(
        _ content: NSTextContentStorage, textParagraphWith range: NSRange
    ) -> NSTextParagraph? {
        let read = read
        let here = read.pieces.filter {
            $0.at.lowerBound >= range.location && $0.at.upperBound <= NSMaxRange(range)
        }
        guard !here.isEmpty, let storage = content.textStorage, NSMaxRange(range) <= storage.length else {
            return contentsOwn?.textContentStorage?(content, textParagraphWith: range)
        }
        rooms.insert(room)
        let drawn = NSMutableAttributedString(attributedString: storage.attributedSubstring(from: range))
        for piece in here {
            let font = storage.attribute(.font, at: piece.at.lowerBound, effectiveRange: nil) as? UIFont
            let size = PieceSize(font: font ?? .systemFont(ofSize: ChatType.text))
            PieceLetters(piece, of: read.letters, size, most: most(size.font)).put(
                into: drawn, from: range.location, ink: UIColor(piece.sort.ink))
        }
        return NSTextParagraph(attributedString: drawn)
    }

    func textLayoutManager(
        _ layout: NSTextLayoutManager, textLayoutFragmentFor location: any NSTextLocation, in element: NSTextElement
    ) -> NSTextLayoutFragment {
        if let words = (element as? NSTextParagraph)?.attributedString {
            var holds = false
            words.enumerateAttribute(.fieldPiece, in: NSRange(location: 0, length: words.length)) { mark, _, stop in
                if mark != nil { (holds, stop.pointee) = (true, true) }
            }
            if holds { return PieceFragment(textElement: element, range: element.elementRange) }
        }
        return layoutsOwn?.textLayoutManager?(layout, textLayoutFragmentFor: location, in: element)
            ?? NSTextLayoutFragment(textElement: element, range: element.elementRange)
    }

    /// None is broken over two lines.
    func textLayoutManager(
        _ layout: NSTextLayoutManager, shouldBreakLineBefore location: any NSTextLocation, hyphenating: Bool
    ) -> Bool {
        if let content {
            let at = content.offset(from: content.documentRange.location, to: location)
            guard !read.pieces.contains(where: { $0.at.lowerBound < at && at < $0.at.upperBound }) else {
                return false
            }
        }
        return layoutsOwn?.textLayoutManager?(
            layout, shouldBreakLineBefore: location, hyphenating: hyphenating) ?? true
    }

    // Whatever else those asked before can be asked, they are asked still.

    override func responds(to asked: Selector!) -> Bool {
        super.responds(to: asked) || contentsOwn?.responds(to: asked) == true || layoutsOwn?.responds(to: asked) == true
    }

    override func forwardingTarget(for asked: Selector!) -> Any? {
        if contentsOwn?.responds(to: asked) == true { return contentsOwn }
        if layoutsOwn?.responds(to: asked) == true { return layoutsOwn }
        return super.forwardingTarget(for: asked)
    }
}

/// A paragraph with such things in it: their grounds and signs, and then its letters.
private final class PieceFragment: NSTextLayoutFragment {
    override var renderingSurfaceBounds: CGRect {
        super.renderingSurfaceBounds.union(CGRect(origin: .zero, size: layoutFragmentFrame.size))
    }

    override func draw(at point: CGPoint, in context: CGContext) {
        for line in textLineFragments {
            let words = line.attributedString
            let box = line.typographicBounds.offsetBy(dx: point.x, dy: point.y)
            words.enumerateAttribute(.fieldPiece, in: line.characterRange) { mark, range, _ in
                guard let mark = mark as? PieceMark else { return }
                // Where a caret stands at its end is in the middle of its last room.
                let from = min(
                    line.locationForCharacter(at: range.location).x,
                    line.locationForCharacter(at: NSMaxRange(range)).x)
                mark.draw(
                    in: CGRect(x: box.minX + from, y: box.minY + 1, width: mark.wide, height: box.height - 2), context)
            }
        }
        super.draw(at: point, in: context)
    }
}

extension PieceMark {
    fileprivate func draw(in rect: CGRect, _ context: CGContext) {
        UIGraphicsPushContext(context)
        defer { UIGraphicsPopContext() }
        let ink = UIColor(sort.ink)
        let isDark = UITraitCollection.current.userInterfaceStyle == .dark
        ink.withAlphaComponent(isDark ? 0.2 : 0.12).setFill()
        UIBezierPath(roundedRect: rect, cornerRadius: size.round).fill()
        guard sort != .command else {
            let sign = NSAttributedString(string: "/", attributes: [.font: size.font, .foregroundColor: ink])
            sign.draw(at: CGPoint(x: rect.minX + size.before, y: rect.midY - sign.size().height / 2))
            return
        }
        guard let sign = sort.sign(size.sign)?.withTintColor(ink, renderingMode: .alwaysOriginal) else { return }
        let whole = CGRect(
            x: rect.minX + size.before, y: rect.midY - size.sign / 2, width: size.sign, height: size.sign)
        let share = min(whole.width / sign.size.width, whole.height / sign.size.height, 1)
        let (wide, high) = (sign.size.width * share, sign.size.height * share)
        sign.draw(in: CGRect(x: whole.midX - wide / 2, y: whole.midY - high / 2, width: wide, height: high))
    }
}

extension FieldPiece.Sort {
    var ink: Color {
        switch self {
        case .file, .folder: Ink.namedFile
        case .command: Ink.namedCommand
        case .talk, .agent: Ink.namedTalk
        case .computer: Ink.namedComputer
        }
    }

    /// The sign before its name; a command's is its "/".
    func sign(_ size: CGFloat) -> UIImage? {
        func symbol(_ name: String) -> UIImage? {
            UIImage(
                systemName: name,
                withConfiguration: UIImage.SymbolConfiguration(pointSize: size * 0.82, weight: .medium))
        }
        return switch self {
        case .file: symbol("doc.text")
        case .folder: symbol("folder")
        case .computer: symbol("desktopcomputer")
        case .command: nil
        case .talk(let agent), .agent(let agent):
            UIImage(named: "agent-" + (agent == "agy" ? "antigravity" : agent))
                ?? symbol("bubble.left.and.bubble.right")
        }
    }
}
