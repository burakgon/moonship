import SwiftUI

/// Persist identifiers, never bytes to write. Every key still goes through
/// the terminal's live keyboard modes, just like the hardware keyboard.
enum StripKey: Hashable, Identifiable {
    case code(UInt16)
    case modifier(UInt8)
    case control(String)
    case character(String)
    /// Shift and Tab, which Claude Code takes to change its mode (0.31).
    case backTab

    static let common: [Self] = [.code(1), .code(3), .backTab, .modifier(4), .modifier(2), .modifier(1)]
    static let navigation = [7, 8, 9, 10, 13, 14, 11, 12, 5, 6, 4, 2].map { Self.code(UInt16($0)) }
    static let functions = (21...55).map { Self.code(UInt16($0)) }
    static let controls = "ABCDEFGHIJKLMNOPQRSTUVWXYZ".map { Self.control(String($0)) }
    static let characters = "/-|~:_$\u{60}\\&*!={}()[]<>'\"?@+#%.^,; ".map { Self.character(String($0)) }
    private static let all = Dictionary(
        uniqueKeysWithValues: (common + navigation + controls + characters + functions).map { ($0.id, $0) })
    static func named(_ name: String) -> Self? { all[name] }
    private static let special = [
        "", "esc", "↩", "tab", "⌫", "Ins", "⌦", "←", "→", "↑", "↓", "PgUp", "PgDn", "Home", "End",
    ]
    static func title(_ code: Int) -> String {
        special.indices.contains(code) ? special[code] : "F" + String(code - 20)
    }

    var id: String {
        switch self {
        case .code(let value): "key-\(value)"
        case .modifier(let bit): "mod-\(bit)"
        case .control(let letter): "ctrl-" + letter
        case .character(let text): "char-" + text
        case .backTab: "backtab"
        }
    }

    /// Pictographic keys use the same symbols in settings and in the
    /// terminal. A monospaced font shrinks some glyphs to half a key.
    func icon(symbols: Bool) -> String? {
        switch self {
        case .code(2): "arrow.turn.down.left"
        case .code(3) where symbols: "arrow.right.to.line"
        case .code(4): "delete.left"
        case .code(6): "delete.right"
        case .code(7): "arrow.left"
        case .code(8): "arrow.right"
        case .code(9): "arrow.up"
        case .code(10): "arrow.down"
        case .modifier(1): "shift"
        case .code(1) where symbols: "escape"
        case .code(11) where symbols: "arrow.up.to.line"
        case .code(12) where symbols: "arrow.down.to.line"
        case .code(13) where symbols: "arrow.up.left"
        case .code(14) where symbols: "arrow.down.right"
        case .modifier(2) where symbols: "option"
        case .modifier(4) where symbols: "control"
        default: nil
        }
    }

    func cap(symbols: Bool) -> String {
        switch self {
        case .modifier(4): symbols ? "⌃" : "ctrl"
        case .modifier(2): symbols ? "⌥" : "opt"
        case .modifier: "⇧"
        case .control(let letter): "^" + letter
        case .character(let text): text == " " ? "␣" : text
        case .backTab: "⇧tab"
        case .code(1) where symbols: "⎋"
        case .code(11) where symbols: "⇞"
        case .code(12) where symbols: "⇟"
        case .code(13) where symbols: "↖"
        case .code(14) where symbols: "↘"
        case .code(let code): StripKey.title(Int(code))
        }
    }
    var name: String {
        switch self {
        case .modifier(4): String(localized: "Control")
        case .modifier(2): String(localized: "Option")
        case .modifier: String(localized: "Shift")
        case .control(let letter): String(localized: "Control \(letter)")
        case .code(1): String(localized: "Escape")
        case .code(2): String(localized: "Return")
        case .code(3): String(localized: "Tab")
        case .code(4): String(localized: "Backspace")
        case .code(5): String(localized: "Insert")
        case .code(6): String(localized: "Delete")
        case .code(7): String(localized: "Left")
        case .code(8): String(localized: "Right")
        case .code(9): String(localized: "Up")
        case .code(10): String(localized: "Down")
        case .code(11): String(localized: "Page Up")
        case .code(12): String(localized: "Page Down")
        case .code(13): String(localized: "Home")
        case .code(14): String(localized: "End")
        case .character(" "): String(localized: "Space")
        case .backTab: String(localized: "Shift Tab")
        default: cap(symbols: false)
        }
    }
    var repeats: Bool {
        // What is pressed again and again: Backspace, Delete, the arrows and
        // Page Up/Down. Esc, Tab, Insert, Home and End once, as on a keyboard.
        if case .code(let code) = self { return code == 4 || (6...12).contains(code) }
        return false
    }
    /// Up, Down and the pages go at the speed of up and down; the rest along the line.
    var vertical: Bool {
        if case .code(let code) = self { return (9...12).contains(code) }
        return false
    }
}

struct KeyBarLayout: Equatable, Codable {
    static let standard = Self()
    /// What a person reaches for first: esc, tab, shift-tab, ctrl and ^C.
    /// The rest follow in the same row, by scrolling. The arrows have a key
    /// of their own beside the row, always in sight (``DirectionKey``); one
    /// that is wanted in the row can be added.
    private(set) var left =
        [StripKey.code(1), .code(3), .backTab, .modifier(4), .control("C")].map(\.id)
    private(set) var right =
        ([StripKey.code(2), .modifier(2), .modifier(1)].map(\.id) + "DZL".map { StripKey.control(String($0)).id }
            + StripKey.characters.prefix(15).map(\.id))
    /// The row as 0.18 to 0.30 came, untouched: it becomes the drawn one.
    private static let before030 = (
        left: [StripKey.code(1), .code(3), .modifier(4), .code(2), .modifier(2), .modifier(1)].map(\.id),
        right: "CDZL".map { StripKey.control(String($0)).id } + StripKey.characters.prefix(15).map(\.id)
    )
    var symbols = false
    /// Some builds turned the signs on by themselves and left this mark. It
    /// is read once: the keys go back to their names, and a choice made in
    /// settings from then on stays.
    private var symbolDefaultApplied: Bool?
    var keepKeyboard = false
    var manual = false
    var delay = 330
    var horizontal = 70
    var vertical = 70

    func keys(leftSide: Bool) -> [StripKey] {
        (leftSide ? left : right).compactMap(StripKey.named)
    }

    /// Reveal the added key on its destination side, including a move
    /// across the hinge. A settings or timing change must not scroll.
    func reveal(after previous: Self) -> String? {
        guard left != previous.left || right != previous.right else { return nil }
        if left.count == previous.left.count + 1 && left.starts(with: previous.left) { return left.last }
        if right.count == previous.right.count + 1 && right.starts(with: previous.right) { return right.last }
        if left == Self.standard.left && right == Self.standard.right { return left.first }
        return nil
    }

    /// A malformed or older layout can't manufacture keystrokes, duplicate
    /// IDs or leave either half of the keyboard permanently empty.
    func validated() -> Self {
        var copy = self
        var used = Set<String>()
        func checked(_ ids: [String]) -> [String] {
            ids.filter { StripKey.named($0) != nil && used.insert($0).inserted }
        }
        copy.left = checked(left)
        copy.right = checked(right)
        if copy.left.isEmpty || copy.right.isEmpty {
            copy.left = Self.standard.left
            copy.right = Self.standard.right
        }
        // The row as 0.17 came has the arrows that have their own key again.
        // One that somebody arranged stays as it is.
        let before = ([1, 3].map { StripKey.code($0) } + [.modifier(4)] + [9, 10, 7, 8, 2].map { .code($0) })
        if copy.left == (before + [.modifier(2), .modifier(1)]).map(\.id) {
            // Never a key in both halves: the right half keeps what it holds.
            copy.left = Self.standard.left.filter { !copy.right.contains($0) }
        }
        if copy.left == Self.before030.left && copy.right == Self.before030.right {
            copy.left = Self.standard.left
            copy.right = Self.standard.right
        }
        if symbolDefaultApplied == true { copy.symbols = false }
        copy.symbolDefaultApplied = nil
        copy.delay = min(800, max(150, delay))
        copy.horizontal = min(220, max(30, horizontal))
        copy.vertical = min(220, max(30, vertical))
        return copy
    }

    mutating func toggle(_ item: StripKey, leftSide: Bool) {
        let key = item.id
        guard StripKey.named(key) == item, left != [key], right != [key] else { return }
        let present = (leftSide ? left : right).contains(key)
        left.removeAll { $0 == key }
        right.removeAll { $0 == key }
        if !present {
            if leftSide { left.append(key) } else { right.append(key) }
        }
    }
    mutating func move(_ indices: IndexSet, to target: Int, leftSide: Bool) {
        if leftSide {
            left.move(fromOffsets: indices, toOffset: target)
        } else {
            right.move(fromOffsets: indices, toOffset: target)
        }
    }
    /// Puts the keys as they were arranged by hand. Neither half is left
    /// without one: it takes the nearest of the other.
    mutating func arrange(left: [StripKey], right: [StripKey]) {
        var (left, right) = (left.map(\.id), right.map(\.id))
        guard left.count + right.count > 1 else { return }
        if left.isEmpty { left.append(right.removeFirst()) }
        if right.isEmpty { right.append(left.removeLast()) }
        self.left = left
        self.right = right
    }
    mutating func restoreKeys() {
        left = Self.standard.left
        right = Self.standard.right
    }
}
