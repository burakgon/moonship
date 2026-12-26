import MoonshipBridge
import UIKit

/// What is marked in a Terminal: from one cell of its text to another, both of
/// them in it. It belongs to the rows of the text, wherever those stand.
struct TerminalMark: Equatable {
    struct Place: Comparable {
        var row: Int
        var col: Int
        static func < (a: Self, b: Self) -> Bool { (a.row, a.col) < (b.row, b.col) }
    }

    /// What its rows are numbered by.
    enum Text {
        /// As the computer numbers all that was printed: the history, and the
        /// screen under it. The rows of a program's own screen have such
        /// numbers, too, and stand where they are.
        case printed
        /// The text that a program scrolls by itself, as the phone numbers it
        /// while it goes (`ProgramScroll`).
        case scrolled
    }

    var text = Text.printed
    let first, last: Place

    /// Which columns of a row are marked, where it has so many.
    func columns(_ row: Int, of count: Int) -> Range<Int> {
        let from = row == first.row ? min(first.col, count) : 0
        return from..<max(from, row == last.row ? min(last.col + 1, count) : count)
    }

    /// The same words for a finger: what is a word on the computer is one here (`Screen::word_at`).
    enum Cells {
        private static let breaks = CharacterSet(charactersIn: "'\"`|\u{2502}:;,()[]{}<>").union(.whitespacesAndNewlines)

        /// The columns of the character there: a wide one's two, whichever of them it is.
        static func character(_ cells: [String?], at col: Int) -> ClosedRange<Int> {
            guard cells.indices.contains(col) else { return col...col }
            let first = cells[col] == nil && col > 0 ? col - 1 : col
            return first...(first + 1 < cells.count && cells[first + 1] == nil ? first + 1 : first)
        }

        /// Those of the word there; of anything else, the character's.
        static func word(_ cells: [String?], at col: Int) -> ClosedRange<Int> {
            func isIn(_ col: Int) -> Bool {
                guard cells.indices.contains(col), let said = cells[character(cells, at: col).lowerBound], !said.isEmpty
                else { return false }
                return said.unicodeScalars.allSatisfy { !breaks.contains($0) }
            }
            let one = character(cells, at: col)
            guard isIn(col) else { return one }
            var (first, last) = (one.lowerBound, one.upperBound)
            while isIn(first - 1) { first = character(cells, at: first - 1).lowerBound }
            while isIn(last + 1) { last = character(cells, at: last + 1).upperBound }
            return first...last
        }
    }

    /// The words of the rows it goes over, each on a line of its own, without the blanks at their ends.
    func words(_ rows: [Int: [String?]]) -> String {
        (first.row...last.row).map { row in
            guard let cells = rows[row] else { return "" }
            let words = cells[columns(row, of: cells.count)].compactMap { $0 }.joined()
            return String(words.reversed().drop { $0.isWhitespace }.reversed())
        }.joined(separator: "\n")
    }
}

extension RowInk {
    /// What stands in each of its columns; nil in the second one of a wide character.
    var cells: [String?] {
        var cells = [String?](repeating: " ", count: grid.columns)
        guard grid.starts.indices.contains(row + 1) else { return cells }
        for run in grid.runs[grid.starts[row]..<grid.starts[row + 1]] {
            let (start, length, col) = (Int(run.offset), Int(run.length), Int(run.col))
            guard col + Int(run.columns) <= cells.count, start + length <= grid.text.count else { continue }
            let text = grid.text[start..<start + length]
            if length == Int(run.columns) {
                for (at, byte) in text.enumerated() { cells[col + at] = String(UnicodeScalar(byte)) }
            } else if run.columns > 0 {
                cells[col] = String(decoding: text, as: UTF8.self)
                for at in 1..<max(1, Int(run.columns)) { cells[col + at] = nil }
            }
        }
        return cells
    }
}

extension Screen {
    /// The words that are marked, where all of them stand on it.
    func copy(_ mark: TerminalMark) -> String? {
        let top = Int(clamping: first)
        guard mark.first.row >= top, mark.last.row < top + Int(rows) else { return nil }
        func cell(_ place: TerminalMark.Place) -> CellPoint {
            CellPoint(row: UInt16(place.row - top), col: UInt16(clamping: place.col))
        }
        return copy(cell(mark.first), cell(mark.last))
    }

    /// Whether what was marked on an earlier screen is the same text on this
    /// one: the keyboard, coming or going, changes the height and shifts every
    /// row, and they keep their numbers.
    func keeps(_ mark: TerminalMark, of old: Screen) -> Bool {
        guard columns == old.columns, !alternate, !old.alternate else { return false }
        let (before, now) = (Int(clamping: old.first), Int(clamping: first))
        guard mark.last.row < now + Int(rows) else { return false }
        // What stands on both of them says the same.
        let from = max(mark.first.row, before, now)
        let to = min(mark.last.row, before + Int(old.rows) - 1, now + Int(rows) - 1)
        guard from <= to else { return true }
        let part = TerminalMark(
            first: from == mark.first.row ? mark.first : .init(row: from, col: 0),
            last: to == mark.last.row ? mark.last : .init(row: to, col: Int(columns) - 1))
        return copy(part) == old.copy(part)
    }
}

extension Terminal {
    /// The words that are marked, where all of them are here.
    func words(of mark: TerminalMark) -> String? {
        mark.text == .scrolled ? mark.words(markedRows) : visible?.copy(mark)
    }

    /// All of them, also those that only the computer has.
    func allWords(of mark: TerminalMark) async throws -> String {
        if let words = words(of: mark) { return words }
        func position(_ place: TerminalMark.Place) -> Position {
            Position(UInt64(clamping: place.row), UInt32(clamping: place.col))
        }
        guard case .text(let words) = try await readHistory(.copy(id, position(mark.first), position(mark.last), 0))
        else { throw BridgeFailure.malformed }
        return words
    }

    /// Puts them on the clipboard, and lets them go. Where the computer has to
    /// be asked for them and gives no answer, they stay marked, and it is said.
    func copySelection() {
        guard let mark = selection else { return }
        if let words = words(of: mark) {
            UIPasteboard.general.string = words
            selection = nil
            return
        }
        Task { [weak self] in
            do {
                guard let words = try await self?.allWords(of: mark) else { return }
                UIPasteboard.general.string = words
                if self?.selection == mark { self?.selection = nil }
            } catch { self?.host?.notice = error.localizedDescription }
        }
    }
}

/// How the rows of a Terminal's text stand in its view.
struct TextLie {
    /// This row of it stands there.
    let row: Int
    let y: CGFloat
    let cell: CGSize
    let columns: Int
    /// What of the view shows it.
    let area: CGRect

    func y(_ row: Int) -> CGFloat { y + CGFloat(row - self.row) * cell.height }

    /// The cell nearest to a point, of those that are seen.
    func place(_ point: CGPoint) -> TerminalMark.Place {
        let height = max(area.minY, min(area.maxY - 1, point.y)) - y
        let col = Int(max(0, min(CGFloat(columns - 1), ((point.x - area.minX) / cell.width).rounded(.down))))
        return .init(row: row + Int((height / cell.height).rounded(.down)), col: col)
    }

    func middle(_ place: TerminalMark.Place) -> CGPoint {
        CGPoint(x: area.minX + (CGFloat(place.col) + 0.5) * cell.width, y: y(place.row) + cell.height / 2)
    }
}

/// What is marked, over the rows of a Terminal, with an end of it for a finger
/// on either side.
final class TerminalMarkView: UIView {
    /// A finger took an end of it, the last or the first; goes on with it; and lets it go.
    var took: (_ last: Bool, _ point: CGPoint) -> Void = { _, _ in }
    var goes: (CGPoint) -> Void = { _ in }
    var left: () -> Void = {}
    /// What of the text is in sight: the wash is not seen beside it.
    private let pane = CALayer()
    private let wash = CAShapeLayer()
    private let grips = [CAShapeLayer(), CAShapeLayer()]
    /// Where the dots of the first end and the last one are; nil out of sight.
    private var dots = [CGPoint?](repeating: nil, count: 2)
    private static let dot: CGFloat = 5
    /// So far around a dot a finger takes it.
    private static let reach: CGFloat = 24

    init() {
        super.init(frame: .zero)
        isMultipleTouchEnabled = false
        isExclusiveTouch = true
        layer.zPosition = 1
        pane.masksToBounds = true
        pane.addSublayer(wash)
        layer.addSublayer(pane)
        for grip in grips { layer.addSublayer(grip) }
        isHidden = true
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    func clear() {
        if !isHidden { isHidden = true }
        dots = [nil, nil]
    }

    func show(_ mark: TerminalMark, _ lie: TextLie, color: UIColor, scale: CGFloat) {
        func pixel(_ value: CGFloat) -> CGFloat { (value * scale).rounded() / scale }
        let top = lie.place(lie.area.origin).row
        let bottom = lie.place(CGPoint(x: lie.area.minX, y: lie.area.maxY)).row
        let path = CGMutablePath()
        for row in max(top, mark.first.row)...max(top, mark.first.row, min(bottom, mark.last.row)) {
            guard row <= mark.last.row else { break }
            let columns = mark.columns(row, of: lie.columns)
            let (from, to) = (pixel(lie.y(row)), pixel(lie.y(row + 1)))
            path.addRect(
                CGRect(
                    x: CGFloat(columns.lowerBound) * lie.cell.width, y: from - lie.area.minY,
                    width: CGFloat(columns.count) * lie.cell.width, height: to - from))
        }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        pane.frame = lie.area
        wash.path = path
        wash.fillColor = color.withAlphaComponent(0.36).cgColor
        for (at, place) in [mark.first, mark.last].enumerated() {
            let (from, to) = (lie.y(place.row), lie.y(place.row + 1))
            // An end goes with its row, and is out of sight with it.
            let isSeen = (from + to) / 2 > lie.area.minY && (from + to) / 2 < lie.area.maxY
            let x = lie.area.minX + CGFloat(at == 0 ? place.col : min(place.col + 1, lie.columns)) * lie.cell.width
            let dot = CGPoint(x: x, y: at == 0 ? from - Self.dot + 1 : to + Self.dot - 1)
            dots[at] = isSeen ? dot : nil
            grips[at].isHidden = !isSeen
            guard isSeen else { continue }
            let grip = CGMutablePath()
            grip.addRect(CGRect(x: x - 1, y: from, width: 2, height: to - from))
            grip.addEllipse(in: CGRect(x: dot.x - Self.dot, y: dot.y - Self.dot, width: 2 * Self.dot, height: 2 * Self.dot))
            grips[at].path = grip
            grips[at].fillColor = color.cgColor
        }
        CATransaction.commit()
        if isHidden { isHidden = false }
    }

    /// Which end a finger there takes: the nearer one of them.
    private func end(at point: CGPoint) -> Int? {
        dots.enumerated().compactMap { at, dot in
            dot.map { (at, max(abs($0.x - point.x), abs($0.y - point.y))) }
        }.filter { $0.1 <= Self.reach }.min { $0.1 < $1.1 }?.0
    }

    override func point(inside point: CGPoint, with event: UIEvent?) -> Bool { end(at: point) != nil }

    /// A finger on an end of it is no drag of the text, no tap and no way back.
    override func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool { false }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let point = touches.first?.location(in: self), let end = end(at: point) else { return }
        took(end == 1, point)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let point = touches.first?.location(in: self) { goes(point) }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) { left() }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { left() }
}
