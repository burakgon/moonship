import Foundation

// Lists in words that are being written, read as Markdown, as who gets them reads them: a Return goes on
// with the next item's sign, or lifts an empty item one level and leaves the list from the outermost, and the
// numbers that follow go by what became of them. In a block of code it begins a line set in as the one before.
// The window has the same (`app/multiline/lists.rs`, `code.rs`).
//
// The rules and their cases are those of T3 Code's composer, under the MIT License: see LICENSE-T3CODE.

/// A piece of a text that becomes another, and where the caret stands after that, all in UTF-16.
struct FieldEdit: Equatable {
    let cut: Range<Int>
    let words: String
    let caret: Int

    func applied(to text: String) -> String {
        var all = Array(text.utf16)
        all.replaceSubrange(cut, with: words.utf16)
        return String(decoding: all, as: UTF16.self)
    }
}

enum FieldLists {
    private typealias Letters = ArraySlice<UInt16>

    /// The most digits a number of a list has, and the highest it says.
    private static let digits = 9
    private static let highest = 999_999_999
    private static let blank = UInt16(0x20), tab = UInt16(0x09), end = UInt16(0x0a)

    /// What an item begins with: the blanks before its sign, its number where it has one, the sign, and
    /// whether a box stands behind it: "3. [ ]", "- ".
    private struct Sign {
        let setIn: [UInt16]
        let digits: [UInt16]?
        let mark: UInt16
        let boxed: Bool

        var width: Int { wide(setIn[...], 0) }
        /// What the next item begins with: a task is still to be done.
        var next: [UInt16] {
            setIn + (digits.map(after) ?? []) + [mark, blank] + (boxed ? Array("[ ] ".utf16) : [])
        }
    }

    private struct Item {
        let sign: Sign
        /// A blank stands behind the sign: "-" alone is none yet.
        let spaced: Bool
        /// Where its words begin in its line.
        let words: Int
        /// The column that what belongs to it is set in to.
        let column: Int
    }

    private static func isBlank(_ letter: UInt16) -> Bool { letter == blank || letter == tab }
    private static func isEmpty(_ line: Letters) -> Bool {
        line.allSatisfy { Unicode.Scalar($0)?.properties.isWhitespace == true }
    }
    private static func blanks(_ line: Letters) -> [UInt16] { Array(line.prefix(while: isBlank)) }

    /// How many columns the blanks at the head of a line take, from a column on: a tab goes to the next that
    /// four divides.
    private static func wide(_ line: Letters, _ from: Int) -> Int {
        var column = from
        for letter in line {
            if letter == blank { column += 1 } else if letter == tab { column += 4 - column % 4 } else { break }
        }
        return column - from
    }

    /// The line that `at` is in, without its break.
    private static func line(_ text: [UInt16], _ at: Int) -> Range<Int> {
        let start = text[..<at].lastIndex(of: end).map { $0 + 1 } ?? 0
        return start..<(text[at...].firstIndex(of: end) ?? text.count)
    }

    /// The box of a task at the head of these letters, with the blanks behind it: how long both are, and
    /// whether there are such.
    private static func box(_ words: Letters) -> (long: Int, isSpaced: Bool)? {
        guard words.count > 2, ["[ ]", "[x]", "[X]"].contains(where: { words.starts(with: $0.utf16) }) else {
            return nil
        }
        let behind = words.dropFirst(3)
        let space = blanks(behind)
        return space.isEmpty && !behind.isEmpty ? nil : (3 + space.count, !space.isEmpty)
    }

    /// Whether a line is a rule across the text, as "* * *" is.
    private static func isRule(_ line: Letters) -> Bool {
        let signs = line.filter { !isBlank($0) }
        return signs.count > 2 && "-*_".utf16.contains(signs[0]) && signs.allSatisfy { $0 == signs[0] }
    }

    /// What a line that is an item of a list begins with.
    private static func item(_ line: Letters) -> Item? {
        let setIn = blanks(line)
        let rest = line.dropFirst(setIn.count)
        let count = rest.prefix { (48...57).contains($0) }.count
        let isNumber = (1...digits).contains(count)
        let sign = isNumber ? count + 1 : 1
        guard rest.count >= sign, let last = rest.prefix(sign).last,
            (isNumber ? ".)" : "-*+").utf16.contains(last), !isRule(line)
        else { return nil }
        let behind = rest.dropFirst(sign)
        let space = blanks(behind)
        guard !space.isEmpty || behind.isEmpty else { return nil }
        // Up to four columns are the room before its words. More are words set in as code is, and a box in
        // them is no task's.
        let at = wide(setIn[...], 0) + sign
        let room = wide(space[...], at)
        let task = space.isEmpty || sign == 1 && room > 4 ? nil : box(behind.dropFirst(space.count))
        return Item(
            sign: Sign(
                setIn: setIn, digits: isNumber ? Array(rest.prefix(count)) : nil, mark: last, boxed: task != nil),
            spaced: task?.isSpaced ?? !space.isEmpty, words: setIn.count + sign + space.count + (task?.long ?? 0),
            column: at + ((1...4).contains(room) ? room : 1))
    }

    private static func number(_ digits: [UInt16]) -> Int { Int(String(decoding: digits, as: UTF16.self)) ?? 0 }
    private static func said(_ number: Int, as digits: [UInt16]) -> [UInt16] {
        let said = Array(String(number).utf16)
        return [UInt16](repeating: 48, count: max(0, digits.count - said.count)) + said
    }

    /// The number after this one, with as many digits at least: "10" follows "09". After the highest there is
    /// none.
    private static func after(_ digits: [UInt16]) -> [UInt16] {
        let next = said(number(digits) + 1, as: digits)
        return next.count > Self.digits ? digits : next
    }

    /// The sign of the item that one set in as `sign` belongs to, looked for over the line that begins at
    /// `start`, as far as its list goes: a line of more words, set in under its item, is the item's.
    private static func parent(_ text: [UInt16], _ start: Int, _ sign: Sign) -> Sign? {
        var from = start
        while from > 0 {
            let place = line(text, from - 1)
            from = place.lowerBound
            let line = text[place]
            if let over = item(line) {
                if over.sign.width < sign.width { return over.sign }
            } else if isEmpty(line) || !isBlank(line[from]) {
                return nil
            }
        }
        return nil
    }

    /// An item whose number or place changed, and with it the column of what is under it: how far that moves,
    /// and the blanks it had and has.
    private struct Over {
        let column: Int
        let by: Int
        let from, to: [UInt16]
    }

    /// The text behind `end`, the end of an item's line, with the numbers of the items that follow it counted
    /// from `first` on, and what is under them set in as they are: as far as it changes, and what it is then.
    /// The list ends at an empty line, at one that is set in less, and at another kind of sign. Those that are
    /// under another item now begin their words at its `column`.
    private static func counted(
        _ text: [UInt16], _ end: Int, _ sign: Sign, _ first: Int, column: Int = 0
    ) -> (upTo: Int, words: [UInt16])? {
        guard sign.digits != nil else { return nil }
        let base = sign.width
        var room: Int?
        var out = [UInt16]()
        var touched = false
        var over = [Over]()
        // The items moved so far that the next line could be under, by the blanks each had and has.
        var open = [(from: [UInt16], to: [UInt16])]()
        var (next, at, copied) = (first, end, end)
        while at < text.count, next <= highest {
            let place = line(text, at + 1)
            let start = place.lowerBound
            at = place.upperBound
            let line = text[place]
            let width = wide(line, 0)
            if isEmpty(line) || width < base { break }
            while let last = over.last, last.column > width { over.removeLast() }
            if width > base {
                // One under the lifted item that does not reach its words would take the items after it, set
                // in to them, for its own.
                if width < column, room == nil { room = 0 }
                if over.isEmpty { continue }
                let setIn = blanks(line)
                // It is under the item whose blanks it begins with, and takes that one's new ones for them.
                let nearest = over.lastIndex { setIn.starts(with: $0.from) }
                var to = setIn
                if let nearest {
                    over.removeSubrange((nearest + 1)...)
                    let more = width + over[nearest].by - wide(over[nearest].to[...], 0)
                    to = over[nearest].to + [UInt16](repeating: blank, count: max(0, more))
                }
                // One that stood beside another by a tab stays beside it.
                while let last = open.last {
                    if setIn != last.from, setIn.starts(with: last.from) { break }
                    if to.starts(with: last.to) { to = last.to }
                    open.removeLast()
                }
                touched = true
                out += text[copied..<start] + to
                copied = start + setIn.count
                guard let child = item(line) else { continue }
                open.append((setIn, to))
                if nearest != nil, let now = item((to + line.dropFirst(setIn.count))[...]) {
                    over.append(Over(column: child.column, by: now.column - child.column, from: setIn, to: to))
                }
                continue
            }
            guard let found = item(line), let digits = found.sign.digits, found.sign.mark == sign.mark else { break }
            let setIn = found.sign.setIn
            let behind = start + setIn.count + digits.count
            let more = room ?? max(0, column - base)
            room = more
            // The room must not set it in under a line it was never under.
            let padded = setIn + [UInt16](repeating: blank, count: more)
            let to = open.contains { padded.starts(with: $0.to) } ? setIn : padded
            open.removeAll()
            let counts = digits.first == 48 ? said(next, as: digits) : Array(String(next).utf16)
            if to != setIn || counts != digits {
                touched = true
                out += text[copied..<start] + to + counts
                copied = behind
                if to != setIn { over.append(Over(column: base + 1, by: more, from: setIn, to: to)) }
                if more > 0 || counts.count != digits.count {
                    let by = item((to + counts + text[behind..<at])[...]).map { $0.column - found.column } ?? 0
                    if more > 0 || by != 0 { over.append(Over(column: found.column, by: by, from: setIn, to: to)) }
                }
            }
            next += 1
        }
        return touched ? (copied, out) : nil
    }

    /// What a Return at `at` makes of a text there, where that is in the words of an item, right behind its
    /// sign, or in a block of code.
    static func goesOn(_ words: String, at: Int) -> FieldEdit? {
        let text = Array(words.utf16)
        guard at <= text.count else { return nil }
        func edit(_ cut: Range<Int>, _ new: [UInt16], _ caret: Int) -> FieldEdit {
            FieldEdit(cut: cut, words: String(decoding: new, as: UTF16.self), caret: caret)
        }
        let line = line(text, at)
        let (from, to) = (line.lowerBound, line.upperBound)
        if inCode(text, at) {
            let setIn = blanks(text[from..<at])
            return setIn.isEmpty ? nil : edit(at..<at, [end] + setIn, at + 1 + setIn.count)
        }
        guard let found = item(text[line]), found.spaced, at >= from + found.words else { return nil }
        let begins = from + found.words
        let sign = found.sign
        if isEmpty(text[begins..<to]) {
            let parent = parent(text, from, sign)
            let becomes = parent?.next ?? []
            let end = max(at, begins)
            let later = parent.flatMap { one in one.digits.flatMap { counted(text, to, one, number($0) + 2) } }
            // Its later neighbours are under it now, and begin at one again.
            let left = item((becomes + text[end..<to])[...]).flatMap { counted(text, to, sign, 1, column: $0.column) }
            let rest =
                if let left, let later {
                    (upTo: later.upTo, words: left.words + later.words.dropFirst(left.upTo - to))
                } else {
                    left ?? later
                }
            guard let rest else { return edit(from..<end, becomes, from + becomes.count) }
            return edit(from..<rest.upTo, becomes + text[end..<to] + rest.words, from + becomes.count)
        }
        // Right before the words of a task that is done, the new item is the one above: the tick goes along
        // with the words.
        var ticks = text[from..<at]
        while let last = ticks.last, isBlank(last) { ticks.removeLast() }
        let isTicked =
            at == begins && ["[x]", "[X]"].contains { ticks.count > 2 && ticks.suffix(3).elementsEqual($0.utf16) }
        let start = isTicked ? ticks.endIndex - 3 : at
        var new = [end] + sign.next
        if isTicked {
            let box = Array(text[start..<start + 3])
            // The sign of the next one ends with an open box and a blank.
            new = Array("[ ]".utf16) + text[start + 3..<at] + [end] + sign.next.dropLast(4) + box + [blank]
        }
        let rest = sign.digits.flatMap { counted(text, to, sign, number($0) + 2) }
        guard let rest else { return edit(start..<at, new, start + new.count) }
        return edit(start..<rest.upTo, new + text[at..<to] + rest.words, start + new.count)
    }

    // MARK: Code

    /// The row that opens a block of code: its ticks or tildes, how far they are set in, and how far the words
    /// are of the item of a list it is in.
    private struct Row {
        let sign: UInt16
        let long, column, item: Int
    }

    private static let tick = UInt16(0x60), tilde = UInt16(0x7e)

    private static func row(_ words: Letters) -> (sign: UInt16, long: Int)? {
        guard let sign = words.first, sign == tick || sign == tilde else { return nil }
        let long = words.prefix { $0 == sign }.count
        return long > 2 ? (sign, long) : nil
    }

    /// Whether what is written at `at` is code: its line lies between two rows of ticks, or of tildes, or
    /// after one that nothing closes yet.
    static func inCode(_ words: String, at: Int) -> Bool { inCode(Array(words.utf16), at) }

    private static func inCode(_ text: [UInt16], _ at: Int) -> Bool {
        var open: Row?
        var (item, start) = (0, 0)
        while start <= text.count {
            let end = text[start...].firstIndex(of: Self.end) ?? text.count
            let line = text[start..<end]
            let setIn = wide(line, 0)
            // One in an item of a list ends with the item.
            if let here = open, isEmpty(line) || setIn >= here.item {
                var bare = line.drop(while: isBlank)
                while let last = bare.last, isBlank(last) { bare.removeLast() }
                let closes =
                    row(bare).map {
                        $0.long == bare.count && $0.sign == here.sign && $0.long >= here.long
                            && setIn <= max(here.column, here.item + 3)
                    } ?? false
                if at <= end { return !closes }
                if closes { open = nil }
            } else {
                if at <= end { return false }
                // It may stand behind the sign of an item.
                var words = line.drop(while: isBlank)
                var column = setIn
                if let there = Self.item(line)?.column {
                    words = words.drop { !isBlank($0) }.drop(while: isBlank)
                    (item, column) = (there, there)
                } else if !isEmpty(line), setIn < item {
                    item = 0
                }
                // Ticks that end in the same line are code in the words, and what is set in by four is code
                // whatever it says.
                open = row(words).flatMap { sign, long in
                    column < item + 4 && !(sign == tick && words.dropFirst(long).contains(tick))
                        ? Row(sign: sign, long: long, column: column, item: item) : nil
                }
            }
            start = end + 1
        }
        return false
    }

    // MARK: A Return that was written

    /// A text longer than this is none that somebody writes a list in.
    private static let longest = 100_000

    /// Where a Return was written by this change, and nothing else but what the keyboard mended of the word
    /// before it, what that makes of the words as they stand now. `caret`: where it is now.
    static func written(from before: String, to now: String, caret: Int) -> FieldEdit? {
        let (old, new) = (Array(before.utf16), Array(now.utf16))
        guard caret > 0, caret <= new.count, new[caret - 1] == end, new.count <= longest else { return nil }
        let behind = new.count - caret
        guard old.count >= behind, old.suffix(behind).elementsEqual(new.suffix(behind)) else { return nil }
        let (was, head) = (old.dropLast(behind), new[..<(caret - 1)])
        let same = zip(was, head).prefix { $0 == $1 }.count
        func isWord(_ letters: Letters) -> Bool {
            letters.allSatisfy { Unicode.Scalar($0)?.properties.isWhitespace != true }
        }
        guard isWord(was.dropFirst(same)), isWord(head.dropFirst(same)) else { return nil }
        let text = String(decoding: head + new[caret...], as: UTF16.self)
        guard let edit = goesOn(text, at: caret - 1) else { return nil }
        return FieldEdit(cut: edit.cut.lowerBound..<edit.cut.upperBound + 1, words: edit.words, caret: edit.caret)
    }
}
