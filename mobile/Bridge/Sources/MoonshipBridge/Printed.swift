import Foundation

/// What a program printed, as a chat shows it: in its colours, and a line that redraws itself as the line it
/// is at last. A chat is no Terminal: what moves between rows, speaks with a screen or gives a window its
/// title is left out, and no code ever stands there as letters. It is the end of an output, of which more
/// comes in pieces that may be cut anywhere: only its last line can still change, so that what is added costs
/// no more than that line and itself.
///
/// The rules and their cases are those of T3 Code's `terminalOutput.ts`, under the MIT License: see
/// LICENSE-T3CODE.
public struct Printed: Sendable {
    /// A colour a program asked for: one of the 256 of a terminal, whose first sixteen are the theme's own, or
    /// one it mixed itself.
    public enum Tint: Hashable, Sendable {
        case named(Int)
        case mixed(UInt32)
    }

    /// How words are drawn: as the program last said.
    public struct Pen: Hashable, Sendable {
        public var bold = false, dim = false, italic = false, underline = false, strike = false
        /// Its ink and its ground change places.
        public var inverse = false
        public var ink: Tint?, ground: Tint?
        public init() {}
    }

    /// Words that have one look.
    public struct Run: Hashable, Sendable {
        public let words: String
        public let pen: Pen
        public init(_ words: String, _ pen: Pen) { (self.words, self.pen) = (words, pen) }
    }

    /// How far beyond a line's end the cursor can be moved.
    private static let farthest = 256, tab = 8
    /// A code with more than this many signs before its last is broken.
    private static let longest = 65
    /// After this many pieces the rest of a text has one look.
    public static let pieces = 2_000

    /// Its only codes are those of colours.
    private var told = [UInt8]()
    /// Where the cursor is in a last line that was written over, and a code that is not whole yet.
    private(set) var pending = [UInt8]()
    /// The pen its last line begins with.
    private var pen = Pen()
    private let most: Int
    /// How many bytes of its words were left out at its beginning.
    public private(set) var left = 0

    /// None yet; of which at most `most` bytes are kept.
    public init(most: Int = .max) { self.most = most }

    public init(_ raw: String) {
        self.init()
        add(raw)
    }

    /// Its words, with the codes of their colours and no other.
    public var text: String { String(decoding: told, as: UTF8.self) }

    /// What a program printed in letters alone, as it is copied, found and read out.
    public static func words(_ raw: String) -> String {
        guard raw.utf8.contains(where: { isControl($0) }) else { return raw }
        return String(decoding: plain(Printed(raw).told[...]), as: UTF8.self)
    }

    private static func isControl(_ c: UInt8) -> Bool { c <= 8 || (0x0b...0x1f).contains(c) || c == 0x7f }

    /// The lines of what a program printed, each in pieces with their looks: one that holds none is empty.
    /// Without the empty ones at its end.
    public static func lines(_ raw: String) -> [[Run]] {
        var bytes = Printed(raw).told[...]
        while bytes.last == 10 { bytes.removeLast() }
        var lines = [[Run]()]
        for (words, pen) in runs(bytes, most: pieces) {
            for (k, part) in words.split(separator: 10, omittingEmptySubsequences: false).enumerated() {
                if k > 0 { lines.append([]) }
                if !part.isEmpty { lines[lines.count - 1].append(Run(String(decoding: part, as: UTF8.self), pen)) }
            }
        }
        return lines
    }

    public mutating func add(_ more: String) {
        let more = Array(more.utf8)
        let settled = (told.lastIndex(of: 10) ?? -1) + 1
        // Only a tab asks whether the line was written over: for all else it need not be gone through again.
        let over = pending.starts(with: Self.writtenOver) && !more.contains(9)
        let raw = told[settled...] + (over ? pending.dropFirst(Self.writtenOver.count) : pending[...]) + more
        told.removeSubrange(settled...)
        let read = Self.withoutControls(Array(raw))
        let end = Self.unfinished(read)
        let (whole, rest) = (read[..<end], read[end...])
        if Self.moves(whole) {
            let lines = whole.split(separator: 10, omittingEmptySubsequences: false)
            for (k, line) in lines.enumerated() {
                let folded = Self.fold(line, pen)
                told += folded.text
                if k < lines.count - 1 {
                    told.append(10)
                    pen = folded.pen
                } else {
                    pending = (line.last == 13 ? [13] : folded.cursor) + rest
                }
            }
        } else {
            let lines = (whole.lastIndex(of: 10) ?? -1) + 1
            pen = Self.pen(after: whole[..<lines], pen)
            pending = (over && lines == 0 ? Self.writtenOver : []) + rest
            // No return is left but those of a line's end.
            told += whole.contains(13) ? whole.filter { $0 != 13 } : Array(whole)
        }
        shorten()
    }

    /// Keeps the end, from the beginning of a line where one is near, in the colours that held there, and
    /// never from within a code.
    private mutating func shorten() {
        guard told.count > most else { return }
        var start = told.count - most
        if let line = told[max(0, start - 1)...].firstIndex(of: 10), line < start + (most + 3) / 4 {
            start = line + 1
        } else {
            if let code = told[..<start].lastIndex(of: Self.esc), let end = Self.end(of: told[...], code)?.end {
                start = max(start, end)
            }
            while start < told.count, told[start] & 0xc0 == 0x80 { start += 1 }
        }
        let gone = told[..<start]
        let pen = Self.pen(after: gone, Pen())
        left += Self.plain(gone).count
        told = (pen == Pen() ? [] : pen.code) + told[start...]
    }

    /// The pieces of what is told, each with its look. After `most` of them the rest is one, without a look.
    private static func runs(_ b: ArraySlice<UInt8>, most: Int) -> [(words: ArraySlice<UInt8>, pen: Pen)] {
        var (out, pen, from) = ([(words: ArraySlice<UInt8>, pen: Pen)](), Pen(), b.startIndex)
        while let at = b[from...].firstIndex(of: esc) {
            if at > from { out.append((b[from..<at], pen)) }
            guard let end = end(of: b, at)?.end else {
                from = b.endIndex
                break
            }
            pen = pen.then(b[(at + 2)..<(end - 1)])
            from = end
            if out.count >= most {
                let rest = plain(b[from...])
                if !rest.isEmpty { out.append((rest[...], Pen())) }
                return out
            }
        }
        if from < b.endIndex { out.append((b[from...], pen)) }
        return out
    }

    /// Without the colours: a text whose codes are all of colours.
    private static func plain(_ b: ArraySlice<UInt8>) -> [UInt8] {
        b.contains(esc) ? runs(b, most: .max).flatMap(\.words) : Array(b)
    }
}

// MARK: Its codes

extension Printed.Tint {
    /// The numbers that ask for it as the ink, 10 more as the ground.
    fileprivate func code(ground: Bool) -> [Int] {
        let more = ground ? 10 : 0
        return switch self {
        case .named(let n) where n < 8: [30 + n + more]
        case .named(let n) where n < 16: [82 + n + more]
        case .named(let n): [38 + more, 5, n]
        case .mixed(let rgb): [38 + more, 2, Int(rgb >> 16), Int(rgb >> 8 & 255), Int(rgb & 255)]
        }
    }
}

extension Printed.Pen {
    /// The one code that sets exactly this, whatever held before.
    fileprivate var code: [UInt8] {
        var codes = [0]
        for (on, n) in [(bold, 1), (dim, 2), (italic, 3), (underline, 4), (inverse, 7), (strike, 9)] where on { codes.append(n) }
        codes += (ink?.code(ground: false) ?? []) + (ground?.code(ground: true) ?? [])
        return Array("\u{1b}[\(codes.map(String.init).joined(separator: ";"))m".utf8)
    }

    /// The pen after the code between `ESC[` and `m`.
    fileprivate func then(_ code: ArraySlice<UInt8>) -> Self {
        var pen = self
        let codes = Self.numbers(code)
        var at = 0
        while at < codes.count {
            let n = codes[at]
            at += 1
            switch n {
            case 0: pen = Self()
            case 1: pen.bold = true
            case 2: pen.dim = true
            case 3: pen.italic = true
            case 4: pen.underline = true
            case 7: pen.inverse = true
            case 9: pen.strike = true
            case 22: (pen.bold, pen.dim) = (false, false)
            case 23: pen.italic = false
            case 24: pen.underline = false
            case 27: pen.inverse = false
            case 29: pen.strike = false
            case 30...37: pen.ink = .named(n - 30)
            case 90...97: pen.ink = .named(n - 82)
            case 40...47: pen.ground = .named(n - 40)
            case 100...107: pen.ground = .named(n - 92)
            case 39: pen.ink = nil
            case 49: pen.ground = nil
            // 58 is the colour of an underline, which nobody sees here.
            case 38, 48, 58:
                let mixed = at < codes.count && codes[at] == 2
                let values = codes.dropFirst(at + 1).prefix(mixed ? 3 : 1).filter { (0...255).contains($0) }
                at += mixed ? 4 : 2
                guard values.count == (mixed ? 3 : 1) else { continue }
                let tint = mixed ? Printed.Tint.mixed(values.reduce(0) { $0 << 8 | UInt32($1) }) : .named(values.first ?? 0)
                if n == 38 { pen.ink = tint } else if n == 48 { pen.ground = tint }
            default: break
            }
        }
        return pen
    }

    /// The numbers of a code of colours. A colour written with colons also names the space it is of, which is
    /// left out.
    private static func numbers(_ code: ArraySlice<UInt8>) -> [Int] {
        var out = [Int]()
        for part in String(decoding: code, as: UTF8.self).split(separator: ";", omittingEmptySubsequences: false) {
            var parts = part.split(separator: ":", omittingEmptySubsequences: false)
            if parts[0] == "4", parts.count > 1 {
                // An underline of some kind, or none.
                out.append(parts[1] == "0" ? 24 : 4)
                continue
            }
            if parts.count > 5, parts[1] == "2" { parts.remove(at: 2) }
            out += parts.map { $0.isEmpty ? 0 : Int($0) ?? .max }
        }
        return out
    }
}

extension Printed {
    private static let esc: UInt8 = 0x1b
    /// What stays of a line written over whose cursor is at its end: to erase there changes nothing, and tells
    /// a tab that comes later that this line moves.
    private static let writtenOver = Array("\u{1b}[K".utf8)

    /// What begins a text for the terminal itself, as a title: OSC, DCS, SOS, PM and APC.
    private static func opens(_ c: UInt8) -> Bool { [0x5d, 0x50, 0x58, 0x5e, 0x5f].contains(c) }

    private static func isDigit(_ c: UInt8) -> Bool { (0x30...0x39).contains(c) }

    /// A sign that is no part of a line: neither a letter nor one that moves within it.
    private static func isStray(_ c: UInt8) -> Bool {
        c <= 7 || c == 0x0b || c == 0x0c || (0x0e...0x1f).contains(c) && c != esc || c == 0x7f
    }

    /// Without every code but those a line is made of: its colours, and the moves within it. A line's end or a
    /// new code ends a text for the terminal that never ends, and whatever is no part of a code ends that, so
    /// that something broken never hides what comes after it. What is not whole yet at the end stays, a text
    /// for the terminal as its first sign alone.
    private static func withoutControls(_ b: [UInt8]) -> [UInt8] {
        guard let first = b.firstIndex(where: { $0 == esc || isStray($0) }) else { return b }
        var out = [UInt8]()
        out.reserveCapacity(b.count)
        out += b[..<first]
        var (from, at) = (first, first)
        while at < b.count {
            var (end, instead) = (at + 1, [UInt8]())
            if b[at] == esc {
                guard let found = code(b, at) else {
                    at += 1
                    continue
                }
                (end, instead) = found
            } else if !isStray(b[at]) {
                at += 1
                continue
            }
            out += b[from..<at]
            out += instead
            (from, at) = (end, end)
        }
        out += b[from...]
        return out
    }

    /// The code that begins at `at`: where it ends, and what stands in its place. None where the rest of it
    /// may still come.
    private static func code(_ b: [UInt8], _ at: Int) -> (end: Int, instead: [UInt8])? {
        func run(_ from: Int, _ of: ClosedRange<UInt8>) -> Int {
            var end = from
            while end < b.count, of.contains(b[end]) { end += 1 }
            return end
        }
        guard at + 1 < b.count else { return nil }
        let kind = b[at + 1]
        if opens(kind) {
            // A whole picture may span lines.
            if kind == 0x50, let end = b[(at + 2)...].firstIndex(of: esc), end + 1 < b.count, b[end + 1] == 0x5c {
                return (end + 2, [])
            }
            var end = at + 2
            while end < b.count, b[end] != 7, b[end] != esc, b[end] != 10 { end += 1 }
            guard end < b.count else { return (b.count, [esc, kind]) }
            if b[end] == 7 { return (end + 1, []) }
            guard b[end] == esc else { return (end, []) }
            guard end + 1 < b.count else { return (b.count, [esc, kind, esc]) }
            return (b[end + 1] == 0x5c ? end + 2 : end, [])
        }
        if kind == 0x5b {
            let end = run(at + 2, 0x20...0x3f)
            guard end < b.count else { return end - (at + 2) >= longest ? (end, []) : nil }
            let (last, says) = (b[end], b[(at + 2)..<end])
            guard (0x40...0x7e).contains(last) else { return (end, []) }
            let kept =
                switch UnicodeScalar(last) {
                case "m": says.allSatisfy { isDigit($0) || $0 == 0x3b || $0 == 0x3a }
                case "C", "D", "G", "K": says.allSatisfy(isDigit)
                default: false
                }
            if kept { return (end + 1, [esc, 0x5b] + says + [last]) }
            // All below is erased: of that a line knows its own end.
            return (end + 1, last == 0x4a && (says.isEmpty || Array(says) == [0x30]) ? writtenOver : [])
        }
        let end = run(at + 1, 0x20...0x2f)
        guard end < b.count else { return run(at + 1, 0x20...0x3f) - (at + 1) >= longest ? (end, []) : nil }
        if (0x30...0x7e).contains(b[end]), end > at + 1 { return (end + 1, []) }
        return ((0x20...0x7e).contains(b[end]) ? at + 2 : end, [])
    }

    /// Where a code that is not whole yet begins at the end of a text; the text's end where none does.
    private static func unfinished(_ b: [UInt8]) -> Int {
        guard let last = b.lastIndex(of: esc) else { return b.count }
        if last + 1 == b.count, last >= 2, b[last - 2] == esc, opens(b[last - 1]) { return last - 2 }
        let rest = b[(last + 1)...]
        let open: Bool =
            switch rest.first {
            case 0x5b: rest.dropFirst().allSatisfy { (0x20...0x3f).contains($0) }
            case let kind? where opens(kind): rest.count == 1
            default: rest.allSatisfy { (0x20...0x2f).contains($0) }
            }
        return open ? last : b.count
    }

    /// Whether a line of it is written over: a return that ends no line, a step back, or a move or an erasure
    /// within the line.
    private static func moves(_ b: ArraySlice<UInt8>) -> Bool {
        for at in b.indices {
            switch b[at] {
            case 13 where at + 1 == b.endIndex || b[at + 1] != 10: return true
            case 8: return true
            case esc where end(of: b, at)?.last != 0x6d: return true
            default: break
            }
        }
        return false
    }

    /// Where the code at `at` ends in a text that holds only whole ones, and its last sign.
    private static func end(of b: ArraySlice<UInt8>, _ at: Int) -> (end: Int, last: UInt8)? {
        var end = at + 2
        while end < b.endIndex, !(0x40...0x7e).contains(b[end]) { end += 1 }
        return end < b.endIndex ? (end + 1, b[end]) : nil
    }

    /// The pen after all the colours of a text that begins with `pen`.
    private static func pen(after b: ArraySlice<UInt8>, _ pen: Pen) -> Pen {
        var (pen, at) = (pen, b.startIndex)
        while let code = b[at...].firstIndex(of: esc), let (end, last) = end(of: b, code) {
            if last == 0x6d { pen = pen.then(b[(code + 2)..<(end - 1)]) }
            at = end
        }
        return pen
    }

    /// Carries out what moves and erases within one line, so that what was written later stands over what was
    /// there. It begins with `begins`; `cursor` are the moves that bring its cursor from its end to where it is.
    private static func fold(_ raw: ArraySlice<UInt8>, _ begins: Pen) -> (text: [UInt8], cursor: [UInt8], pen: Pen) {
        // Returns at its end may be the first half of a line's end: only what is written after them makes it one
        // that is written over.
        var line = raw
        while line.last == 13 { line.removeLast() }
        guard moves(line) else { return (Array(line), [], pen(after: line, begins)) }
        var (pen, column, at) = (begins, 0, line.startIndex)
        var cells = [(sign: Unicode.Scalar, pen: Pen)]()
        func reach() { while cells.count < column { cells.append((" ", Pen())) } }
        while at < line.endIndex {
            switch line[at] {
            case 13: (column, at) = (0, at + 1)
            case 8: (column, at) = (max(0, column - 1), at + 1)
            case 9:
                column += tab - column % tab
                // Blanks beyond the line's end keep the cursor on it.
                reach()
                at += 1
            case esc:
                guard let (end, last) = end(of: line, at) else {
                    at = line.endIndex
                    break
                }
                let says = line[(at + 2)..<(end - 1)]
                at = end
                let n = says.isEmpty ? 0 : min(Int(String(decoding: says, as: UTF8.self)) ?? .max, 1 << 30)
                switch UnicodeScalar(last) {
                case "m": pen = pen.then(says)
                case "K" where Array(says) == [0x31]:
                    for k in 0..<min(cells.count, column + 1) { cells[k] = (" ", Pen()) }
                case "K": if cells.count > (n == 0 ? column : 0) { cells.removeSubrange((n == 0 ? column : 0)...) }
                default:
                    let to = last == 0x47 ? max(1, n) - 1 : last == 0x43 ? column + max(1, n) : max(0, column - max(1, n))
                    column = min(to, max(cells.count, farthest))
                }
            default:
                let end = line[at...].firstIndex { $0 == 13 || $0 == 8 || $0 == 9 || $0 == esc } ?? line.endIndex
                reach()
                for sign in String(decoding: line[at..<end], as: UTF8.self).unicodeScalars {
                    if column < cells.count { cells[column] = (sign, pen) } else { cells.append((sign, pen)) }
                    column += 1
                }
                at = end
            }
        }
        var (text, written) = ([UInt8](), begins)
        for cell in cells {
            if cell.pen != written {
                written = cell.pen
                text += written.code
            }
            text += UTF8.encode(cell.sign) ?? UTF8.EncodedScalar()
        }
        if pen != written { text += pen.code }
        let cursor: [UInt8] =
            switch column - cells.count {
            case 0: writtenOver
            case _ where column == 0: [13]
            case let beyond: Array("\u{1b}[\(abs(beyond))\(beyond < 0 ? "D" : "C")".utf8)
            }
        return (text, cursor, pen)
    }
}
