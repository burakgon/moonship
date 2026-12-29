import CoreGraphics
import Foundation

/// One row of a grid: what it says, to tell how far it has gone, and how it
/// looks, to know its picture again.
struct ReelRow: Equatable, Sendable {
    /// 0 where nothing is written.
    var words: UInt64 = 0
    var look: UInt64 = 0
    /// Which of its cells stand on a ground of their own; 0 for none. What a
    /// program lays over its text has one.
    var ground: UInt64 = 0
    /// The color of what stands over its middle on a ground that ends before both edges, or
    /// that a “↓” stands on; 0 for none. The words that Claude Code lays over the last row
    /// have the same whatever they say, and whatever they lie over: a line of a change has a
    /// ground of its own on either side of them, and a message can have theirs.
    var middle: UInt64 = 0
    /// What stands there are those words, by themselves: they end with “) ↓”, and their ground
    /// right behind.
    var points = false
    /// Its piece of a scroll bar at the right edge; 0 for none. A bar comes and goes
    /// and has a way of its own: the row does not say it.
    var bar: UInt64 = 0
}

/// By how many rows the text of a program moved from one grid to the next, and
/// which rows show it. What the program holds still at their edges (a prompt, a
/// title, a word it lays over the last row) is no part of them.
struct RowTranslation: Equatable {
    let rows: Range<Int>
    let distance: Int
    /// With the rows beside them that look the same whether they moved or not.
    var most: Range<Int>

    /// `known` are the rows that moved last: of those it is known that they do.
    /// An answer to notches from before a turn still moves the other way.
    ///
    /// A program that `leaps` can show a page with none of its rows: a few that say the
    /// same by chance, as the lines of two tables, are no move there.
    static func measure(
        _ before: [UInt64], _ after: [UInt64], direction: Int, known: Range<Int>? = nil, leaps: Bool = false
    ) -> Self? {
        guard before.count == after.count, before.count >= 3, direction != 0 else { return nil }
        let window = known ?? before.indices
        guard var start = window.first(where: { before[$0] != after[$0] }),
            var last = window.last(where: { before[$0] != after[$0] })
        else { return nil }
        if let known {
            // The first and the last can look the same though they moved, as the
            // lines of a table do.
            (start, last) = (known.lowerBound, known.upperBound - 1)
        }
        let most = last - start - (known == nil ? 1 : 0)
        guard most > 0 else { return nil }
        let view = last - start + 1
        let sign = direction < 0 ? -1 : 1
        var best: (shift: Int, rows: ClosedRange<Int>)?
        var highest = 0
        for step in 1...most {
            for shift in [sign * step, -sign * step] {
                var first: Int?
                var end = 0
                var hits = 0
                var misses = 0
                // Up to three that differ.
                var words = [UInt64]()
                for index in (start + max(0, -shift))...(last - max(0, shift)) {
                    if before[index] != after[index + shift] {
                        misses += 1
                    } else if before[index] != 0 && before[index] != after[index] {
                        if words.count < 3, !words.contains(before[index]) { words.append(before[index]) }
                        first = first ?? index
                        end = index
                        hits += 1
                    }
                }
                // A blinking cursor, completion popup or repeated separator
                // alone is insufficient evidence of a scrolling document. Of a few
                // rows that are known to scroll, one can be all that has words.
                let rows = view - step
                let isTold =
                    leaps && view > 8
                    ? rows * 4 >= view && misses <= max(2, hits / 4) && words.count >= min(3, max(1, rows / 4))
                    : hits >= 2 && misses <= hits / 2 + 1 && (words.count > 1 || hits >= 4)
                        || known != nil && misses == 0
                guard let first, isTold else { continue }
                let score = hits * 3 - misses * (leaps && view > 8 ? 3 : 1)
                if score > highest {
                    highest = score
                    best = (shift, min(first, first + shift)...max(end, end + shift))
                }
            }
        }
        return best.map { Self(before, after, $0.rows, by: $0.shift) }
    }

    /// The few rows at the edge of these that are left where the text went so far.
    init(_ before: [UInt64], _ after: [UInt64], in rows: Range<Int>, by shift: Int) {
        let inner = rows.dropFirst().dropLast()
        self.init(before, after, inner.lowerBound...(inner.upperBound - 1), by: shift)
    }

    /// Rows that moved, and those beside them that did, too. Rows without text look the same
    /// whether they moved or not: they belong to the text where one beyond them moved.
    private init(_ before: [UInt64], _ after: [UInt64], _ moving: ClosedRange<Int>, by shift: Int) {
        func moved(_ row: Int, from inside: Bool) -> Bool {
            inside ? after[row] == before[row - shift] : before[row] == after[row + shift]
        }
        var top = moving.lowerBound
        var bottom = moving.upperBound
        var row = top
        while row > 0, moved(row - 1, from: shift < 0) {
            row -= 1
            if before[row] != 0 || after[row] != 0 { top = row }
        }
        var end = bottom
        while end + 1 < before.count, moved(end + 1, from: shift > 0) {
            end += 1
            if before[end] != 0 || after[end] != 0 { bottom = end }
        }
        (rows, distance, most) = (top..<(bottom + 1), shift, row..<(end + 1))
    }

    /// How far the upper part of the text within these rows went, where what stands below it
    /// was laid anew: a message that waited was taken up, a command ended, a list went. The
    /// text is where its first rows are; they can stand, too. A few that say the same by
    /// chance, as the lines of two tables, are no part of it.
    static func upper(_ before: [UInt64], _ after: [UInt64], in rows: Range<Int>) -> Self? {
        guard before.count == after.count, rows.count > 8, rows.lowerBound >= 0, rows.upperBound <= before.count
        else { return nil }
        /// The rows of the grid before that say so far down what the next one does.
        func told(_ shift: Int) -> (rows: ClosedRange<Int>, hits: Int)? {
            let top = rows.lowerBound + max(0, -shift)
            var (first, last, hits, misses): (Int?, Int, Int, Int) = (nil, 0, 0, 0)
            var words = Set<UInt64>()
            for row in top..<(rows.upperBound - max(0, shift)) {
                if before[row] != after[row + shift] {
                    // Something can lie over the first one, and one in between can tell the time.
                    if row > top { misses += 1 }
                    if misses * 8 > hits { break }
                } else if before[row] != 0 {
                    (first, last, hits) = (first ?? row, row, hits + 1)
                    words.insert(before[row])
                }
            }
            let enough = abs(shift) * 3 <= rows.count ? 3 : 4
            guard let first, words.count >= enough, (last + 1 - top) * 4 >= rows.count else { return nil }
            return (first...last, hits)
        }
        let still = told(0)
        var best: (rows: ClosedRange<Int>, hits: Int, shift: Int)?
        var next = still?.hits ?? 0
        for step in 1..<rows.count {
            for shift in [step, -step] {
                guard let rows = told(shift) else { continue }
                if rows.hits > best?.hits ?? 0 {
                    next = max(next, best?.hits ?? 0)
                    best = (rows.rows, rows.hits, shift)
                } else {
                    next = max(next, rows.hits)
                }
            }
        }
        if let best, best.hits * 2 > next * 3 {
            let rows = best.rows
            let first = min(rows.lowerBound, rows.lowerBound + best.shift)
            let last = max(rows.upperBound, rows.upperBound + best.shift)
            return Self(before, after, first...last, by: best.shift)
        }
        guard let still, best.map({ still.hits * 2 > $0.hits * 3 }) ?? true else { return nil }
        let lines = still.rows.lowerBound..<(still.rows.upperBound + 1)
        return Self(rows: lines, distance: 0, most: lines)
    }

    /// How far the text within these rows went that shows only a few of those that it
    /// showed: its first ones stand at its end now, or the last ones at its beginning. So
    /// many different ones say that.
    static func edge(_ before: [UInt64], _ after: [UInt64], in rows: Range<Int>) -> (distance: Int, words: Int)? {
        guard before.count == after.count, rows.count > 5, rows.lowerBound >= 0, rows.upperBound <= before.count
        else { return nil }
        // What the program lays over the first row and the last is none of the text.
        let inner = rows.dropFirst().dropLast()
        var best: (distance: Int, words: Int)?
        var isOne = true
        for left in 2...max(2, inner.count / 2) {
            for shift in [inner.count - left, left - inner.count] {
                let from = (inner.lowerBound + max(0, -shift))..<(inner.upperBound - max(0, shift))
                guard from.allSatisfy({ before[$0] == after[$0 + shift] }) else { continue }
                let words = Set(from.lazy.map { before[$0] }).subtracting([0]).count
                if words >= max(2, best?.words ?? 0) {
                    isOne = words != best?.words
                    best = (shift, words)
                }
            }
        }
        return isOne ? best : nil
    }

    init(rows: Range<Int>, distance: Int, most: Range<Int>) {
        (self.rows, self.distance, self.most) = (rows, distance, most)
    }

    /// Whether most of the text within these rows stands where it stood. A grid
    /// that changed more, and shows no translation, is another place altogether.
    static func stays(_ before: [UInt64], _ after: [UInt64], in rows: Range<Int>) -> Bool {
        guard before.count == after.count, rows.upperBound <= before.count else { return false }
        let changed = rows.count { before[$0] != after[$0] }
        let still = rows.count { before[$0] != 0 && before[$0] == after[$0] }
        return changed <= still
    }
}

/// The text of a program that scrolls it by itself, as far as it was seen: each
/// of its grids is laid where it belongs. Row `n` of the text stands in row
/// `n + place` of the grid; the first grid's rows are 0, 1, 2 and so on, older
/// ones are below 0. `Ink` is what a row is drawn with.
struct ReelText<Ink> {
    struct Row {
        var row: ReelRow
        var ink: Ink
    }

    enum Change: Equatable {
        /// The text stands where it stood.
        case none
        /// It went down by so many rows, or up.
        case moved(Int)
        /// It leapt over rows that it did not show: how many is known once it has come
        /// back to those that were seen.
        case leapt
        /// It is another page altogether.
        case torn
    }

    /// Rows that the program shows since it leapt. They are numbered by themselves,
    /// far away from the others, until they meet those.
    private struct Isle {
        let rows: ClosedRange<Int>?
        /// The way that the program leapt: 1 to older rows, -1 to newer ones.
        let way: Int
    }
    private static var far: Int { 1_000_000 }

    /// The program can leap over rows, as Claude Code does. That one lays its words
    /// over both ends of the text, or over none.
    private let leaps: Bool
    private(set) var grid: [Row]
    /// How many rows the text has gone down since the first grid.
    private(set) var place = 0
    /// Where in the grid the text is, with the rows that something is laid over.
    private(set) var area: Range<Int>?
    /// Which rows of the grid show the text now. The others stay where they are.
    private(set) var band: Range<Int>?
    /// It was seen to move here, not only in an earlier drag.
    private(set) var moves = false
    private var rows = [Int: Row]()
    /// Those of them that follow each other without a gap: only they are shown.
    private var seen: ClosedRange<Int>?
    /// Between which places the program stood: there it showed the text itself, but
    /// for the rows that it lays its words over.
    private var been = 0...0
    private var isle: Isle?
    /// The oldest row that the program ever showed of this text. Claude Code only
    /// guesses how high what is above it is, and can leap there.
    private var oldest: Int?
    /// Which way the program leapt, while it is not known by how many rows.
    var leapt: Int? { isle?.way }
    /// Whether the program lays something over the first row of the text, and over
    /// the last (Claude Code the message that the text belongs to, and its “Jump
    /// to bottom”). That has a ground, but so have the lines of a change, and a
    /// message in the text has the very same one: what is known of the row tells.
    private(set) var over = (first: false, last: false)
    /// What Claude Code laid over the first row last, and over the last one.
    private var lid: Row?
    private var foot: Row?
    /// Something was seen to lie over the last row.
    private(set) var marked = false
    /// Whether something lies there now cannot be told: it could be a row of the
    /// text as well.
    private(set) var unsure = false
    /// The ground of what lies there by itself, over a row that has none.
    private var word: UInt64 = 0
    /// The color of that word over the middle of whatever row it lies over, once it was seen.
    private var mark: UInt64 = 0
    /// It was seen by itself. From then on it alone tells where the text ends, and nothing
    /// else is taken for it: a line of a change has a ground as well, and comes where a list
    /// went or the end was laid anew.
    private var isSure = false
    /// What stood below the rows shown now is not known any more: the text was laid anew
    /// there, and what comes instead can have more rows, or fewer.
    private(set) var isAnew = false
    /// The text only went to newer rows since its area is known, as what is written has it
    /// go: where that ends shows once something lies over it, and nothing did yet.
    private var isRough = false
    /// The program has a scroll bar beside its text, or had one: it is no part of
    /// that, and stands still while that goes.
    private(set) var hasBar = false

    /// `area` is where the text was in an earlier drag, if that can be told. What
    /// lies over it now is not known: a row that has a ground of its own is not
    /// taken for one of the text.
    init(_ grid: [Row], area: Range<Int>? = nil, leaps: Bool = false) {
        self.grid = grid
        self.leaps = leaps
        look(grid)
        if let area, area.count > 3, area.upperBound <= grid.count {
            self.area = area
            covers(area)
            unsure = over.last && !isSure
            seek()
            lay()
        }
    }

    /// Whether a row has a ground: something can lie over it.
    private static func stands(_ grid: [Row], _ row: Int) -> Bool {
        grid.indices.contains(row) && grid[row].row.ground != 0
    }

    /// What can lie over the ends of the text in `area`, where nothing was seen of it yet.
    private mutating func covers(_ area: Range<Int>) {
        let first = Self.stands(grid, area.lowerBound)
        let last = isSure ? isMarked(grid[area.upperBound - 1]) : Self.stands(grid, area.upperBound - 1)
        over = (first && (last || !leaps), last && (first || !leaps))
    }

    /// Whether something lies over that row of the grid. Where the row of the text
    /// was seen, it tells; otherwise what lay there before does.
    private func lies(_ row: Int, before: @autoclosure () -> Bool) -> Bool {
        guard Self.stands(grid, row) else { return false }
        return rows[row - place].map { $0.row.words != grid[row].row.words } ?? before()
    }

    /// Whether something lies over that one, the last of the text.
    private func ends(at row: Int, before: @autoclosure () -> Bool) -> Bool {
        isSure ? isMarked(grid[row]) : lies(row, before: before())
    }

    /// Row `n` of the text, if it was seen.
    subscript(_ n: Int) -> Row? { rows[n] }

    /// What stands on the display where the text is shown at `shown`: the rows of the
    /// grid, and which of them show the text in their place.
    ///
    /// What cannot be told from a row of the text does not stand still where that one is
    /// known. The program is at its end before its text is there: what it laid over a
    /// row stays as long as the one under that was never seen.
    func face(at shown: CGFloat) -> (grid: [Row], band: Range<Int>) {
        guard let area, var band else { return (grid, 0..<0) }
        let last = area.upperBound - 1
        let above = rows[Int((CGFloat(area.lowerBound) - shown + 0.001).rounded(.down))]
        let below = rows[Int((CGFloat(last) - shown - 0.001).rounded(.up))]
        if unsure {
            let low = above != nil && rows[area.lowerBound - place] == nil ? area.lowerBound : band.lowerBound
            band = low..<(below != nil ? area.upperBound : band.upperBound)
        }
        let top = band.lowerBound == area.lowerBound && above == nil ? lid : nil
        let bottom = band.upperBound == area.upperBound && below == nil ? foot : nil
        guard top != nil || bottom != nil else { return (grid, band) }
        var face = grid
        if let top { face[area.lowerBound] = top }
        if let bottom { face[last] = bottom }
        return (face, (band.lowerBound + (top == nil ? 0 : 1))..<(band.upperBound - (bottom == nil ? 0 : 1)))
    }

    /// The same text once more, at the next drag. What was seen of it counts as
    /// long as the grid says what it said.
    func again(_ now: [Row]) -> Self {
        guard let area, now.count == grid.count else { return Self(now, leaps: leaps) }
        // What the program lays over the text comes a moment after that stands: it
        // can have been too late for the drag before.
        let inner = area.count > 3 ? area.dropFirst().dropLast() : area
        guard inner.allSatisfy({ now[$0].row.words == grid[$0].row.words }) else {
            let under = area.upperBound < now.count
            let same = !under || now[area.upperBound].row.words == grid[area.upperBound].row.words
            var text = Self(now, area: same ? area : nil, leaps: leaps)
            text.marked = marked
            text.word = word
            if !text.isSure { (text.mark, text.isSure) = (mark, isSure) }
            text.hasBar = hasBar
            text.isRough = isRough
            text.unsure = text.over.last && !text.isWord(now[(text.area ?? area).upperBound - 1])
            return text
        }
        var text = self
        if text.isle != nil { text.alight(at: 0) }
        text.stay(now)
        return text
    }

    /// How far the text can be shown up, and down, without a row that is not
    /// known: as `place`.
    var reach: ClosedRange<Int> {
        guard band != nil, let area, let seen else { return place...place }
        // What lies over the first and the last row goes where the text ends: there is no
        // place that shows it all only with those.
        let newer = min(been.lowerBound, area.upperBound - 1 - seen.upperBound)
        return newer...max(been.upperBound, area.lowerBound - seen.lowerBound)
    }

    /// Up to which place Claude Code knows how high its text is.
    var measured: Int { band.flatMap { band in oldest.map { band.lowerBound - $0 } } ?? place }

    /// The program shows `next`. It was asked to go in that direction, and where the
    /// finger has `turned`, in the other one, too. A finger that `asked` for rows holds
    /// the text: one that only rests on it lets that go on.
    ///
    /// Where it shows none of the rows that it showed, it `leapt` that way.
    mutating func take(
        _ next: [Row], direction: Int, turned: Bool = false, asked: Bool = false, leapt: Int? = nil
    ) -> Change {
        guard next.count == grid.count else { return .torn }
        let before = grid.map(\.row.words)
        let after = next.map(\.row.words)
        let old = area
        look(next)
        isAnew = false
        var found =
            before == after
            ? nil : RowTranslation.measure(before, after, direction: direction, known: moves ? band : nil, leaps: leaps)
        let edge =
            leaps && found == nil && before != after
            ? old.flatMap { RowTranslation.edge(before, after, in: $0) } : nil
        if let edge, edge.words >= 4, let old { found = RowTranslation(before, after, in: old, by: edge.distance) }
        if let upper = upper(than: found, before, after) {
            if upper.distance == 0 {
                isAnew = ended(before, after)
                stay(next)
                return .none
            }
            isAnew = true
            found = upper
        }
        // Where it shows none of them, a few can tell on which side they are.
        let side = edge.map { $0.distance < 0 ? -1 : 1 } ?? leapt ?? direction
        if leaps, moves, let found, let old, abs(found.distance) * 2 > old.count {
            // Few rows tell of so long a way. Where all of them were seen before, that tells
            // more, and so it does if they should have been.
            let to = place + found.distance
            let there = self.found(in: next)
            if there == nil ? knows(to) : there != to { return lose(next, side) }
        }
        // The first answer goes the finger's way. Text that moves the other way
        // before it is the program's own: new output at its end. Claude Code is known
        // to scroll, and where most of the grid goes that is its text: what the finger
        // took hold of stays under it.
        let written =
            found.map { leaps && asked && ($0.rows.count * 2 > next.count || isAnew && old != nil) } ?? false
        if let found, moves || turned || written || found.distance * direction > 0 {
            // A part of the text that made room for something is no scroll of all of it: but
            // where its upper part goes, that is where the text is.
            if moves, !isAnew, let old, found.most.count * 2 < old.count { return lose(next, side) }
            let was = grid
            let new = ending(spread(found, before, after, next), in: next)
            area = new
            isRough = found.distance < 0 && (old == nil || isRough)
            if old == nil {
                // Of the grid before it cannot be told yet what lay over its text.
                let own = ending(new, in: was)
                area = own
                covers(own)
                lay()
                area = new
            }
            grid = next
            if let old, isle == nil { grew(from: old, to: ending(new, in: was), was) }
            place += found.distance
            if isle == nil { been = min(been.lowerBound, place)...max(been.upperBound, place) }
            func covered(_ row: Int, newest: Bool) -> Bool {
                // Where new rows come in, the one that was there went on with
                // the text. At the other end, one from the text came there.
                let (from, to) = newest ? (row, row + found.distance) : (row - found.distance, row)
                return new.contains(from) && new.contains(to) && before[from] != after[to]
            }
            let (first, last) = (new.lowerBound, new.upperBound - 1)
            let lidded = old != nil && over.first
            over.last = ends(at: last, before: covered(last, newest: found.distance < 0))
            // Both words are there, or none.
            over.first = lies(first, before: over.last || covered(first, newest: found.distance > 0))
            if leaps, found.distance < 0 {
                // The one above went as the text came to its end: so did the one below, and
                // what stands there is the last row of the text. It goes as well where the
                // message that it tells of comes to the first row itself.
                if lidded, !over.first, over.last, rows[last - place] == nil, !isWord(next[last]),
                    next[first].row.ground != lid?.row.ground
                {
                    over.last = false
                }
                // Its last row went on with the text: no word lay there, and so none lay over
                // the first. Or the word below is there and the one above is not: here it
                // has none.
                if old == nil, !over.first,
                    !covered(last, newest: true) || over.last && was[first].row.ground != next[first].row.ground
                {
                    let start = first - place + found.distance
                    rows[start] = was[first]
                    seen = seen.map { min($0.lowerBound, start)...$0.upperBound }
                }
            }
            if old == nil, found.distance > 0, !over.last, !isMarked(was[last]) {
                // The word below does not go while the text leaves its end: none was there.
                let end = last - place + found.distance
                rows[end] = was[last]
                seen = seen.map { $0.lowerBound...max($0.upperBound, end) }
            }
            let there = last + found.distance
            if new.contains(there), before[last] != after[there], next[there].row.ground == 0, Self.stands(was, last) {
                learn(was[last])
            }
            tells(new)
            moves = true
            widen(was)
            seek()
            lay()
            // Its last rows went another way than the others.
            isAnew = isAnew || leaps && band.map { found.most.upperBound < $0.upperBound } ?? false
            meet()
            return .moved(found.distance)
        }
        if leaps, old == nil, found == nil, let low = before.indices.first(where: { before[$0] != after[$0] }),
            let high = before.indices.last(where: { before[$0] != after[$0] }), high - low >= 8,
            !RowTranslation.stays(before, after, in: low..<high + 1)
        {
            // It leapt with its very first answer: what changed is its text.
            let own = ending(low..<high + 1, in: grid)
            area = own
            covers(own)
            lay()
            return lose(next, side)
        }
        if before != after, let old, !RowTranslation.stays(before, after, in: old) {
            if moves || isSame(next, but: old) { return lose(next, side) }
            // Not the page that the earlier drag was on.
            (area, band, rows, seen, isle, oldest) = (nil, nil, [:], nil, nil, nil)
            been = place...place
        }
        isAnew = ended(before, after)
        stay(next)
        return .none
    }

    /// Which way the text went by its upper part, where not all of it did as one: nil where
    /// that tells nothing, or nothing more than what was `found`.
    private func upper(than found: RowTranslation?, _ before: [UInt64], _ after: [UInt64]) -> RowTranslation? {
        guard leaps, let last = before.indices.last(where: { before[$0] != after[$0] }) else { return nil }
        let rows = area ?? 0..<last + 1
        let isPart: Bool
        if let found {
            let few = moves && area.map { found.most.count * 2 < $0.count } ?? false
            isPart = few || found.rows.lowerBound > rows.lowerBound + 4
        } else {
            isPart = !RowTranslation.stays(before, after, in: rows)
        }
        return isPart ? RowTranslation.upper(before, after, in: rows) : nil
    }

    /// Whether the last rows of the text say something else, while those above them stand: it
    /// was laid anew there, and can have more rows now, or fewer.
    private func ended(_ before: [UInt64], _ after: [UInt64]) -> Bool {
        guard leaps, let band, band.count > 3 else { return false }
        let last = band.suffix(4).filter { before[$0] != 0 || after[$0] != 0 }
        return !last.isEmpty && last.allSatisfy { before[$0] != after[$0] }
    }

    /// More of the grid than was thought is text: those rows showed it until now, too.
    private mutating func grew(from old: Range<Int>, to new: Range<Int>, _ was: [Row]) {
        let below = old.upperBound..<max(old.upperBound, new.upperBound)
        let above = min(old.lowerBound, new.lowerBound)..<old.lowerBound
        for row in Array(below) + above.reversed() where was[row].row.ground == 0 {
            for n in [been.lowerBound, been.upperBound, place].map({ row - $0 }) where rows[n] == nil {
                rows[n] = was[row]
                if let known = seen, n == known.lowerBound - 1 { seen = n...known.upperBound }
                if let known = seen, n == known.upperBound + 1 { seen = known.lowerBound...n }
            }
        }
    }

    /// The text stands, and something can have come over it.
    private mutating func stay(_ next: [Row]) {
        let was = grid
        grid = next
        look(next)
        if let area {
            let (first, last) = (area.lowerBound, area.upperBound - 1)
            if was[first].row.words != next[first].row.words { over.first = lies(first, before: true) }
            if was[last].row.words != next[last].row.words {
                over.last = ends(at: last, before: true)
                tells(area)
            }
        }
        widen(was)
        seek()
        lay()
    }

    /// What can be told of the last row, after it was looked at.
    private mutating func tells(_ area: Range<Int>) {
        let last = area.upperBound - 1
        let known = rows[last - place]
        if over.last, let known { learn(grid[last], bare: known.row.ground == 0) }
        unsure = over.last && known == nil && !isWord(grid[last])
        marked = marked || over.last && !unsure && area.count > 3
    }

    /// It comes over an empty row beside the others, too: nothing had told that
    /// this is one of the text.
    private mutating func widen(_ was: [Row]) {
        guard let area else { return }
        func comes(_ row: Int) -> Bool {
            was.indices.contains(row) && was[row].row.words == 0 && Self.stands(grid, row)
        }
        let first = comes(area.lowerBound - 1)
        let last = comes(area.upperBound) && (!isSure || isMarked(grid[area.upperBound]))
        if first { over.first = true }
        if last {
            (over.last, marked, unsure) = (true, true, false)
            learn(grid[area.upperBound])
        }
        self.area = (area.lowerBound - (first ? 1 : 0))..<(area.upperBound + (last ? 1 : 0))
    }

    /// That row is under the word over the last one, and was `bare` of any ground.
    private mutating func learn(_ row: Row, bare: Bool = true) {
        guard !isSure else { return }
        if bare { word = row.row.ground }
        if row.row.middle != 0 { mark = row.row.middle }
    }

    /// Where the word stands by itself, its color needs no guess.
    private mutating func look(_ grid: [Row]) {
        guard leaps, let row = grid.last(where: { $0.row.points }) else { return }
        (mark, isSure) = (row.row.middle, true)
    }

    private func isWord(_ row: Row) -> Bool { isMarked(row) || !isSure && row.row.ground == word }
    private func isMarked(_ row: Row) -> Bool { mark != 0 && row.row.middle == mark }

    /// What of that area is text in a grid that shows the word: it lies over the last row.
    private func ending(_ area: Range<Int>, in grid: [Row]) -> Range<Int> {
        guard isSure, area.count > 3, let there = grid.indices.last(where: { isMarked(grid[$0]) }),
            there > area.lowerBound + 3
        else { return area }
        return area.lowerBound..<there + 1
    }

    /// The word over the last row goes with the end of the text where that has more rows than
    /// it had, or fewer: a message that waited below it is gone, or a list came there. Its end
    /// would be taken for reached, as the word is nowhere where it was.
    private mutating func seek() {
        guard leaps, isSure || !over.last || unsure, let area, area.count > 3 else { return }
        guard let there = grid.indices.last(where: { isMarked(grid[$0]) }), there > area.lowerBound + 3 else {
            if isSure { (over.last, unsure) = (false, false) }
            return
        }
        self.area = area.lowerBound..<there + 1
        (over.last, unsure) = (true, false)
        marked = marked || isSure
    }

    /// Whether the rows beside the text say what they said: it is the same page.
    private func isSame(_ next: [Row], but area: Range<Int>) -> Bool {
        let beside = grid.indices.filter { !area.contains($0) && grid[$0].row.words != 0 }
        return !beside.isEmpty && beside.count { next[$0].row.words == grid[$0].row.words } * 2 > beside.count
    }

    /// The grid shows none of the rows that it showed. They can be among those that
    /// were seen; otherwise the program leapt over some, or this is another page.
    private mutating func lose(_ next: [Row], _ direction: Int) -> Change {
        guard let old = area else { return .torn }
        let (stood, was, isSame) = (place, isle, isSame(next, but: old))
        grid = next
        let area = ending(old, in: next)
        self.area = area
        // Where it leapt to is not its end: its words are there, a moment later. Both
        // are, or none.
        let last = grid[area.upperBound - 1]
        over.last = isSure ? isMarked(last) : (over.last || leaps) && last.row.ground != 0
        over.first = (over.first || leaps) && Self.stands(grid, area.lowerBound) && (over.last || !leaps)
        unsure = over.last && !isWord(last)
        moves = true
        if let far = was?.rows { rows = rows.filter { !far.contains($0.key) } }
        isle = nil
        if let there = found(in: grid) {
            place = there
            covers(again: area)
            seek()
            lay()
            return was == nil ? .moved(there - stood) : .leapt
        }
        guard isSame else {
            (rows, seen, oldest, lid, foot) = ([:], nil, nil, nil, nil)
            been = place...place
            lay()
            return .torn
        }
        // What it leaps over on its way back lies on the same side. A few of its rows can tell
        // on which that is: it goes up by itself, too, as it is called down.
        let way = was?.way ?? beside(next) ?? (direction < 0 ? -1 : 1)
        if was == nil { place += way * Self.far }
        isle = Isle(rows: nil, way: way)
        seek()
        lay()
        return .leapt
    }

    /// Where the rows of that grid were seen before, as `place`, if that can be told.
    private func found(in grid: [Row]) -> Int? {
        guard let area, let seen else { return nil }
        // What the program lays over the first row and the last is none of the text.
        let inner = area.count > 3 ? area.dropFirst().dropLast() : area
        var known = [UInt64: [Int]]()
        for n in seen { if let words = rows[n]?.row.words, words != 0 { known[words, default: []].append(n) } }
        var votes = [Int: Int]()
        for row in inner { for n in known[grid[row].row.words] ?? [] { votes[row - n, default: 0] += 1 } }
        var best: (place: Int, score: Int)?
        var isOne = true
        for (place, count) in votes where count >= 4 && count * 3 >= best?.score ?? 0 {
            var (hits, misses, both, words) = (0, 0, 0, Set<UInt64>())
            for row in inner {
                guard seen.contains(row - place), let there = rows[row - place]?.row.words else { continue }
                both += 1
                if there != grid[row].row.words {
                    misses += 1
                } else if there != 0 {
                    hits += 1
                    words.insert(there)
                }
            }
            let score = hits * 3 - misses * 6
            guard both >= enough(inner.count), words.count >= 3, misses * 4 <= hits, score >= best?.score ?? 1
            else { continue }
            isOne = score != best?.score
            best = (place, score)
        }
        return isOne ? best?.place : nil
    }

    /// What was learned of a taller screen of the program.
    enum Lesson: Equatable {
        /// Which rows of the grid are its text is not known yet, or not where that is.
        case later
        /// It shows nothing of what is known of the text.
        case nothing
        /// So many rows above those in sight are known with it.
        case above(Int)
    }

    /// The rows that the program would show if its screen were that `tall`, as it was asked for
    /// where it stood at the end of its text: those above the known ones are known now, too,
    /// and the program has measured them. What stands below its text there is what stands
    /// below it here.
    mutating func learn(_ tall: [Row]) -> Lesson {
        guard leaps, isle == nil, let area, let band, let seen else { return .later }
        let own = area.lowerBound..<(tall.count - (grid.count - area.upperBound))
        guard own.count > area.count,
            let shift = Self.shift(of: tall, in: own, to: { seen.contains($0) ? rows[$0]?.row.words : nil }, seen)
        else { return .nothing }
        // A program that is still at it draws the last rows first. Over the very first one can lie
        // the message that the text belongs to.
        guard var first = own.first(where: { tall[$0].row.words != 0 }) else { return .nothing }
        if first == own.lowerBound, tall[first].row.ground != 0 { first += 1 }
        for row in first..<max(first, seen.lowerBound + shift) { rows[row - shift] = tall[row] }
        self.seen = min(seen.lowerBound, first - shift)...seen.upperBound
        oldest = min(oldest ?? first - shift, first - shift)
        return .above(max(0, band.lowerBound - place - self.seen!.lowerBound))
    }

    /// Whether that taller screen shows the text of this grid, as far as can be told before it
    /// is known which rows that is: what a program has below it are a few at the foot.
    static func fits(_ tall: [Row], _ grid: [Row]) -> Bool {
        guard tall.count > grid.count, grid.count >= 12 else { return false }
        let rows = 1...(grid.count - max(6, grid.count / 4))
        return shift(of: tall, in: tall.indices, to: { grid[$0].row.words }, rows) != nil
    }

    /// How much further down the known rows stand in that taller screen, if enough of them do, and
    /// all in one place.
    private static func shift(
        of tall: [Row], in own: Range<Int>, to words: (Int) -> UInt64?, _ seen: ClosedRange<Int>
    ) -> Int? {
        var known = [UInt64: [Int]]()
        for n in seen { if let words = words(n), words != 0 { known[words, default: []].append(n) } }
        var votes = [Int: Int]()
        for row in own { for n in known[tall[row].row.words] ?? [] { votes[row - n, default: 0] += 1 } }
        var best: (shift: Int, score: Int)?
        var isOne = true
        for (shift, count) in votes where count >= 3 && count * 3 >= best?.score ?? 0 {
            var (hits, misses, said) = (0, 0, Set<UInt64>())
            for n in max(seen.lowerBound, own.lowerBound - shift)...min(seen.upperBound, own.upperBound - 1 - shift) {
                guard let words = words(n) else { continue }
                if words != tall[n + shift].row.words {
                    misses += 1
                } else if words != 0 {
                    hits += 1
                    said.insert(words)
                }
            }
            // The last rows can have gone on since: the time that a command takes, and what it says.
            let score = hits * 3 - misses
            guard said.count >= 3, misses * 2 <= hits, score >= best?.score ?? 1 else { continue }
            isOne = score != best?.score
            best = (shift, score)
        }
        return isOne ? best?.shift : nil
    }

    /// Whether enough rows are known of what a grid shows at that `place` to find it
    /// by them.
    private func knows(_ place: Int) -> Bool {
        guard let area, let seen, isle == nil else { return false }
        let inner = area.count > 3 ? area.dropFirst().dropLast() : area
        return inner.count { seen.contains($0 - place) } >= enough(inner.count)
    }

    /// On which side of all that was seen a grid stands that shows too few of those rows
    /// to be found by them: 1 where its last rows are the oldest of them, -1 where its
    /// first rows are the newest. Nil where neither is so, or both are.
    private func beside(_ grid: [Row]) -> Int? {
        guard let area, let seen else { return nil }
        let inner = area.count > 3 ? area.dropFirst().dropLast() : area
        /// How many different rows say so, if it is by so `many` that the two overlap there.
        func alike(_ many: Int, _ way: Int) -> Int {
            let shared = way > 0 ? inner.suffix(many) : inner.prefix(many)
            let place = way > 0 ? shared.lowerBound - seen.lowerBound : shared.upperBound - 1 - seen.upperBound
            var words = Set<UInt64>()
            for row in shared {
                guard let there = rows[row - place]?.row.words else { continue }
                if there != grid[row].row.words { return 0 }
                if there != 0 { words.insert(there) }
            }
            return words.count
        }
        func most(_ way: Int) -> Int {
            let many = min(inner.count, seen.count)
            return many < 2 ? 0 : (2...many).reduce(0) { max($0, alike($1, way)) }
        }
        let (older, newer) = (most(1), most(-1))
        return max(older, newer) < 2 || older == newer ? nil : older > newer ? 1 : -1
    }

    /// Among how many of the known rows a grid that shows so `many` of the text has to
    /// stand to be known by them: some few are alike anywhere.
    private func enough(_ many: Int) -> Int { max((many + 2) / 3, min(many, 6)) }

    /// How far the program can go at most without passing all of the known rows between
    /// two of its grids: they are what tells where it is.
    var sight: Int {
        guard let area, let seen else { return 0 }
        let many = area.count > 3 ? area.count - 2 : area.count
        return max(1, seen.count + many - 2 * enough(many))
    }

    /// How far it can go up at most, from below the known rows, and not be beyond the oldest
    /// of them: what Claude Code never drew it leaps over, and over all of them with that.
    var climb: Int {
        guard let area, let seen else { return 0 }
        return max(1, seen.count - enough(area.count > 3 ? area.count - 2 : area.count))
    }

    /// What lies over the text where its rows are known again: they tell.
    private mutating func covers(again area: Range<Int>) {
        over.last = ends(at: area.upperBound - 1, before: over.last)
        over.first = lies(area.lowerBound, before: over.first && (over.last || !leaps))
        tells(area)
    }

    /// The program came back over what it had leapt: its rows meet those that were
    /// seen, and all follow each other.
    private mutating func meet() {
        guard let far = isle?.rows, let there = found(in: grid) else { return }
        let shift = place - there
        for n in far { if let row = rows.removeValue(forKey: n) { rows[n + shift] = row } }
        isle = nil
        place = there
        seen = seen.map { min($0.lowerBound, far.lowerBound + shift)...max($0.upperBound, far.upperBound + shift) }
        if let area { covers(again: area) }
        lay()
    }

    /// The text goes on from what the program shows now, which stands at `there`:
    /// it does not come back to the rows seen before, or this is another page.
    mutating func alight(at there: Int) {
        if let far = isle?.rows {
            rows = rows.filter { far.contains($0.key) }
            (isle, seen, oldest) = (nil, far, far.lowerBound)
            been = place...place
        }
        let shift = place - there
        been = (been.lowerBound - shift)...(been.upperBound - shift)
        rows = Dictionary(uniqueKeysWithValues: rows.map { ($0.key + shift, $0.value) })
        seen = seen.map { ($0.lowerBound + shift)...($0.upperBound + shift) }
        oldest = oldest.map { $0 + shift }
        place = there
    }

    /// Only the rows of the text from `first` to `last`, and those of the grid,
    /// are still needed.
    mutating func keep(_ first: Int, _ last: Int) {
        guard isle == nil, let band, let seen else { return }
        let low = max(seen.lowerBound, min(first, band.lowerBound - place))
        let high = min(seen.upperBound, max(last, band.upperBound - 1 - place))
        // Not one by one, with every frame.
        guard low <= high, max(low - seen.lowerBound, seen.upperBound - high) > band.count else { return }
        rows = rows.filter { low <= $0.key && $0.key <= high }
        self.seen = low...high
        been = max(been.lowerBound, band.upperBound - 1 - high)...min(been.upperBound, band.lowerBound - low)
    }

    /// What stands below that row of the text is not known any more: it was laid anew. No row
    /// that is shown is forgotten, nor one that the grid has.
    mutating func forget(below row: Int) {
        guard isle == nil, let band, let seen else { return }
        let last = max(row, band.upperBound - 1 - place)
        guard last < seen.upperBound, last >= seen.lowerBound else { return }
        rows = rows.filter { $0.key <= last }
        self.seen = seen.lowerBound...last
        let end = band.upperBound - 1 - last
        been = max(been.lowerBound, end)...max(been.upperBound, end)
    }

    /// It is not on the side where it was looked for: the program leapt the other way, or
    /// over all that was seen as it came back.
    mutating func turnRound() { isle = isle.map { Isle(rows: $0.rows, way: -$0.way) } }

    /// Where the text is, after it moved: wherever it was seen to, less the rows
    /// at its ends that did not though the text beside them did.
    private func spread(
        _ found: RowTranslation, _ before: [UInt64], _ after: [UInt64], _ next: [Row]
    ) -> Range<Int> {
        // What has a ground beside the text lies over a row of it, or did until now.
        let (first, last) = (found.most.lowerBound - 1, found.most.upperBound)
        func lies(_ row: Int) -> Bool { Self.stands(next, row) || Self.stands(grid, row) }
        let start = lies(first) ? first : found.rows.lowerBound
        let end = lies(last) ? last + 1 : found.rows.upperBound
        guard let area else { return start..<end }
        if leaps, isRough, found.distance > 0 { return min(area.lowerBound, start)..<max(area.upperBound, end) }
        var low = min(area.lowerBound, found.rows.lowerBound)
        var high = max(area.upperBound, found.rows.upperBound)
        func stands(_ row: Int) -> Bool {
            guard before[row] == after[row], grid[row].row.ground == 0 else { return false }
            let from = row - found.distance
            // A row that is new there can be like the one before it.
            return area.contains(from) && before[from] != after[row]
        }
        while low < found.rows.lowerBound, stands(low) { low += 1 }
        while high > found.rows.upperBound, stands(high - 1) { high -= 1 }
        return low..<high
    }

    /// Lays the grid's rows where they belong in the text, all but what lies over it.
    private mutating func lay() {
        guard let area else { return }
        let covered = area.count > 3
        band = (area.lowerBound + (covered && over.first ? 1 : 0))..<(area.upperBound - (covered && over.last ? 1 : 0))
        guard let band else { return }
        if leaps, over.first, over.last, !unsure { (lid, foot) = (grid[area.lowerBound], grid[area.upperBound - 1]) }
        for row in band { rows[row - place] = grid[row] }
        if band.count > 3, band.count(where: { grid[$0].row.bar != 0 }) * 5 >= band.count * 4 { hasBar = true }
        let now = (band.lowerBound - place)...(band.upperBound - 1 - place)
        func with(_ known: ClosedRange<Int>?) -> ClosedRange<Int> {
            guard let known else { return now }
            return min(known.lowerBound, now.lowerBound)...max(known.upperBound, now.upperBound)
        }
        if let isle {
            self.isle = Isle(rows: with(isle.rows), way: isle.way)
        } else {
            seen = with(seen)
            oldest = min(oldest ?? now.lowerBound, now.lowerBound)
        }
    }
}

/// A way that is made good without a leap: it is damped to nothing, and so is
/// how fast it goes.
struct Owed {
    private(set) var way: CGFloat = 0
    private var speed: CGFloat = 0

    mutating func add(_ more: CGFloat) { way += more }

    /// How much of it is made good in `seconds`. What is less than `least` goes at once.
    mutating func pay(_ seconds: CGFloat, least: CGFloat) -> CGFloat {
        let rate: CGFloat = 25
        let push = speed + rate * way
        var rest = (way + push * seconds) * exp(-rate * seconds)
        speed = (push - rate * (way + push * seconds)) * exp(-rate * seconds)
        // More that came while the last was made good does not have it go beyond.
        if rest * way < 0 || abs(rest) < least && abs(speed) < least * 50 { (rest, speed) = (0, 0) }
        defer { way = rest }
        return way - rest
    }
}

/// Where the text is shown, in rows: more where it has gone down. It is under
/// the finger, coasts after it by the numbers of every other list on iOS, and
/// comes to rest on a whole row. It shows no place that it does not know: where
/// rows are still on their way it stands and goes after them as they come, and
/// where the text ends it stands. So it never goes back by itself.
struct ReelMotion {
    /// 0.998 of the speed is left after each millisecond.
    static let decay: CGFloat = 2.002
    /// A flick takes it no further than so many times what is seen of it: where a
    /// question leaves a few rows, a short one would run to the very top.
    static let far: CGFloat = 5

    /// Between which places the rows are known, and whether the text ends there.
    struct Ends: Equatable {
        var older: CGFloat
        var newer: CGFloat
        /// How many rows show the text.
        var view: CGFloat
        var first = false
        var last = false
    }

    enum Phase: Equatable { case held, coasting, landing, bouncing }

    private(set) var place: CGFloat
    private(set) var phase = Phase.held
    /// Where it comes to rest, once the finger has let go.
    private(set) var goal: CGFloat
    /// Rows a second, as shown.
    private(set) var speed: CGFloat = 0
    /// Where the finger, or what it set going, has the text.
    private(set) var wanted: CGFloat
    /// Where rows came late, and where a finger had gone some way before that
    /// counted as a drag.
    private var owed = Owed()
    private var ends: Ends
    private var heading: CGFloat = 0
    /// Where the text was when the finger let go.
    private var from: CGFloat = 0
    private var caught: (speed: CGFloat, time: TimeInterval)?
    /// Where it was to come to rest before it ran into an end.
    private(set) var meant: CGFloat?

    init(view: CGFloat, at place: CGFloat = 0) {
        (self.place, goal, wanted) = (place, place, place)
        ends = Ends(older: place, newer: place, view: view)
    }

    /// Whether the text stands where it comes to rest.
    func rests(within rows: CGFloat) -> Bool { phase != .held && abs(goal - place) <= rows }

    private func shown(_ at: CGFloat, _ ends: Ends) -> CGFloat {
        max(ends.newer, min(ends.older, at))
    }

    /// Goes on from where the text is shown.
    private mutating func start(at row: CGFloat) {
        wanted = row
        owed = Owed()
        owed.add(shown(row, ends) - place)
    }

    /// The finger went on by so many rows.
    mutating func drag(_ rows: CGFloat) {
        guard rows != 0, rows.isFinite else { return }
        if rows * heading < 0, wanted > ends.older || wanted < ends.newer {
            // It turns round while the text stands: what it was ahead is let go.
            start(at: place)
        }
        heading = rows < 0 ? -1 : 1
        wanted += rows
    }

    /// The finger drags. What it went before that was known is more than `step`,
    /// the way it goes from one frame to the next.
    mutating func begin(_ rows: CGFloat, step: CGFloat) {
        drag(rows)
        guard abs(rows) > abs(step) else { return }
        owed.add(shown(wanted, ends) - shown(wanted - rows + copysign(step, rows), ends))
    }

    /// The finger lets go at `speed` rows a second. One flick after another adds
    /// up. The program can go to every row that `near` gives: the nearest one, or
    /// for text that goes on that way (1 or -1) none before it.
    mutating func release(
        _ speed: CGFloat, at now: TimeInterval, least: CGFloat,
        near: (CGFloat, CGFloat) -> CGFloat = { row, _ in row.rounded() }
    ) {
        var speed = speed.isFinite ? speed : 0
        if let caught, now - caught.time < 0.4, caught.speed * speed > 0, abs(speed) > least {
            speed += caught.speed * 0.8
        }
        caught = nil
        let most = ends.view * Self.far
        let far = max(place - most, min(place + most, wanted + (abs(speed) > least ? speed / Self.decay : 0)))
        from = place
        if wanted > ends.older && ends.first || wanted < ends.newer && ends.last {
            goal = wanted > ends.older ? ends.older : ends.newer
            self.speed = 0
            phase = .bouncing
            meant = near(far, 0)
            goOnToMeant()
        } else if abs(speed) > least {
            goal = near(far, 0)
            if (goal - place) * speed < 0 { goal = near(far, speed < 0 ? -1 : 1) }
            phase = .coasting
        } else {
            land(on: near(place, 0))
        }
    }

    /// Where it was to come to rest lies away from the end that it is at: that
    /// was none and only the rows were late, or it was flung back from beyond it.
    /// It goes there once rows that way are known.
    private mutating func goOnToMeant() {
        guard phase == .bouncing || phase == .landing, let on = meant,
            on > goal ? !ends.first && ends.older > goal : !ends.last && ends.newer < goal
        else { return }
        // From that end: beyond it, it would run into it again.
        start(at: on > goal ? max(place, ends.newer) : min(place, ends.older))
        goal = on
        phase = .coasting
        meant = nil
    }

    /// Comes to rest there instead: the program has no row nearer, or no more.
    mutating func land(on row: CGFloat) {
        meant = nil
        switch phase {
        case .coasting: goal = row
        case .bouncing where goal != row: goal = row
        case .bouncing: break
        case .held, .landing:
            goal = row
            if phase == .held { start(at: place) }
            phase = .landing
        }
    }

    /// The program goes on by itself at the end of its text, which is at `row`
    /// now: the text goes after it, as fast as it went.
    mutating func follow(_ row: CGFloat) {
        meant = nil
        switch phase {
        case .held: break
        // It runs into the end without that.
        case .coasting where (goal - row) * (goal - place) > 0: break
        case .coasting, .bouncing: (goal, phase) = (row, .bouncing)
        case .landing: goal = row
        }
    }

    /// A finger comes down on the text.
    mutating func hold(at now: TimeInterval) {
        caught = phase == .coasting ? (speed, now) : nil
        meant = nil
        phase = .held
        heading = 0
        start(at: place)
    }

    mutating func step(_ seconds: TimeInterval, within next: Ends) {
        let dt = CGFloat(max(0, min(0.05, seconds)))
        let before = place
        if next != ends {
            owed.add(shown(wanted, next) - shown(wanted, ends))
            if phase == .coasting, next.view < ends.view {
                // Only now it shows how little of it is seen. What it went already it keeps.
                let most = next.view * Self.far
                let nearer = max(from - most, min(from + most, goal)).rounded()
                goal =
                    goal > place
                    ? max(nearer, min(goal, place.rounded(.up))) : min(nearer, max(goal, place.rounded(.down)))
            }
            ends = next
            goOnToMeant()
        }
        guard dt > 0 else { return }
        if phase == .coasting {
            let left = goal - wanted
            // The last of the way is not drawn out.
            wanted += copysign(min(abs(left), abs(left) * -expm1(-Self.decay * dt) + 1.2 * dt), left)
            if wanted == goal { phase = .landing }
            if wanted > ends.older && ends.first || wanted < ends.newer && ends.last {
                meant = goal
                goal = wanted > ends.older ? ends.older : ends.newer
                // A finger that turned round as it let go had taken it the other way.
                if speed * (goal - place) < 0 { speed = 0 }
                phase = .bouncing
            }
        } else if phase == .landing {
            let left = goal - wanted
            wanted += copysign(min(abs(left), abs(left) * -expm1(-16 * dt) + 0.5 * dt), left)
        }
        if phase == .bouncing {
            // It goes after an end that goes on, and never past it.
            let rate: CGFloat = 11
            let off = place - goal
            let push = speed + rate * off
            let next = goal + (off + push * dt) * exp(-rate * dt)
            speed = (push - rate * (off + push * dt)) * exp(-rate * dt)
            place = (next - goal) * off > 0 ? next : goal
            if place == goal { speed = 0 }
            (wanted, owed) = (place, Owed())
            if abs(place - goal) < 0.004, abs(speed) < 0.2 {
                (place, wanted, speed) = (goal, goal, 0)
                phase = .landing
            }
            return
        }
        _ = owed.pay(dt, least: 0.002)
        let aim = shown(wanted, ends)
        place = aim - owed.way
        // And not to where no rows are known, as after a finger that turned round. Where
        // they are gone it comes back the same way.
        if place > ends.older && place > before || place < ends.newer && place < before {
            place = place > before ? max(before, ends.older) : min(before, ends.newer)
            owed = Owed()
            owed.add(aim - place)
        }
        speed = (place - before) / dt
    }
}

/// The notches of the wheel that keep a program's own window ahead of what is
/// shown, so that its rows are here before they are needed, and that bring it to
/// where the text came to rest. All distances are in rows, more for older ones.
struct ReelWheel {
    /// No more notches than these go at once.
    static let most = 16

    /// Claude Code goes so many rows with one frame. Where it takes two for a way, it can
    /// leap over a message above that it had only guessed the height of (2.1.358): of six
    /// rows that came together it never did, of eight seldom, of more once in five times.
    /// More than one frame's go no faster to the eye: the text comes in jerks then.
    static let step: CGFloat = 4

    /// For so many seconds an answer can come at most: over a line that stood still.
    static let long: TimeInterval = 5

    /// How much goes at once.
    enum Pace {
        /// So few that they tell how far it goes for one.
        case few
        /// No more than what Claude Code goes with one frame.
        case gentle
        case even
        /// As much as leaves rows to know.
        case full
    }

    /// Notches that left together. The program reads them in turn.
    private struct Packet {
        let time: TimeInterval
        let notches: Int
        /// So many of them only turn it round: Claude Code goes no row for the first.
        let idle: Int
        /// How far the program is to go for it, and by how many gaits.
        var rows: CGFloat
        let gaits: CGFloat
        /// It left so long after the last that it cannot follow that closely.
        let apart: Bool
        /// Since when it is waited for: the program had others to read before.
        var since: TimeInterval
        /// It had its time. An answer can come yet.
        var isLate = false
    }

    /// How far a program goes for notches that follow each other closely.
    enum Gain: Equatable {
        /// It is not known yet: they are few enough for it to go further and further.
        case unknown
        /// As far for each.
        case even
        /// Further and further, as Claude Code.
        case grows
    }

    /// Claude Code goes further the closer its notches follow each other: one
    /// row each where 40 ms lie between them, up to six where they do not, and
    /// none for the first after a turn.
    let grows: Bool
    private(set) var gain: Gain
    /// How many rows the program goes for one notch alone. Claude Code goes as
    /// many as its user has set it to.
    private(set) var stride: CGFloat
    /// Which way the program goes no further.
    private(set) var ended = 0
    /// Which way the last notches went.
    private(set) var turned = 0
    /// How long an answer takes, as far as it was seen, and how long it does at least.
    private(set) var latency: TimeInterval = 0
    private var least: TimeInterval = 0
    /// How long one can take: longer than any that was seen, as a program that
    /// has much to draw, or a computer with much to do, takes its time.
    private(set) var patience: TimeInterval = 0.15
    /// How long the program takes from one frame to the next as it goes. It reads
    /// what came only between two of them.
    private var pause: TimeInterval = 0
    /// How much longer than the way there the last few answers took: each is for the first
    /// notches that still waited, or for more than those.
    private var takes = [TimeInterval]()
    /// Since when notches wait for the first answer, and which way they went.
    private var began: (time: TimeInterval, way: Int)?
    /// What was sent and not answered yet, in turn.
    private var sent = [Packet]()
    /// How far the program is still to go for those that it has read, and how far
    /// it can be at most.
    private var rest: CGFloat = 0
    private var most: CGFloat = 0
    /// Claude Code goes three quarters of the way that is left with each frame, or
    /// four rows if that is more: what it went tells what is left. Not for good:
    /// `odd` counts how often it did not hold.
    private var eases: Bool { grows && odd < 3 }
    private var odd = 0
    /// Since when answers find one that is older than they take.
    private var stale: TimeInterval?
    private var gait: CGFloat = 1
    private var last = -TimeInterval.infinity
    /// When the text last went on, and when it did for notches.
    private(set) var moved = -TimeInterval.infinity
    private var heeded = -TimeInterval.infinity
    /// How many rows it went for them then.
    private var stepped = 0
    /// Since when it is asked to go on and does not, and how many times it was, each once
    /// the one before had its time.
    private var called: (since: TimeInterval, times: Int) = (0, 0)
    /// When the way to the computer let go of notches that it had held up: those
    /// sent now would follow them closely.
    private var held = -TimeInterval.infinity
    /// Which way the program went last.
    private var gone = 0
    /// When the last notches for older rows left, and those for newer ones.
    private var asks = (older: -TimeInterval.infinity, newer: -TimeInterval.infinity)
    /// When each packet of the last few seconds left that can be read yet, and which way
    /// it went.
    private var left = [(time: TimeInterval, way: Int)]()
    private var unanswered = 0
    /// Notches sent, how far those go by themselves, and how many rows the program
    /// went for them, since it last stood still.
    private var tally: (notches: Int, gaits: CGFloat, rows: Int) = (0, 0, 0)
    /// When the first of those left.
    private var counted: TimeInterval = 0
    /// Whether that tells how far it goes for one: not from where it leapt or began anew
    /// until it stands still, as some of what it goes is for notches from before.
    private var tells = true
    var knows: Bool { tells }
    /// Whether it was seen at all how far it goes for one.
    private(set) var isProven = false
    /// Whether a few notches alone told that, or one was asked to.
    private var isExact = false
    /// How often in a row it went further than that all the same.
    private var beyond = 0
    /// How often it went further than it was meant to.
    private(set) var misled = 0
    /// What the last time that it stood still told, if that was less.
    private var less: (stride: CGFloat, even: Bool) = (0, false)
    /// Whether an answer was seen. Before one, a few notches could go a whole screen.
    private var sure: Bool

    init(grows: Bool, stride: CGFloat? = nil) {
        self.grows = grows
        gain = grows ? .grows : .unknown
        self.stride = stride ?? 1
        sure = stride != nil
    }

    /// The same program at the next drag, where the rows that move are `known` or not.
    func again(known: Bool) -> Self {
        var wheel = self
        wheel.forget()
        wheel.anew()
        wheel.stale = nil
        (wheel.called, wheel.stepped) = ((0, 0), 0)
        wheel.sure = sure && known
        return wheel
    }

    /// An answer took so long, or takes at least that.
    mutating func allow(_ seconds: TimeInterval) {
        guard seconds.isFinite else { return }
        let seconds = min(1.2, max(0, seconds))
        latency = seconds > latency ? seconds : latency + (seconds - latency) * 0.2
        least = least > 0 ? min(least, seconds) : seconds
        patience = max(0.15, latency * 1.3 + 0.07)
    }

    /// The way that the program is still to go for notches on their way.
    var ahead: CGFloat { sent.reduce(rest) { $1.isLate ? $0 : $0 + $1.rows } }
    /// With those that had their time: they can all come at once yet, where the line
    /// stood still.
    var owed: CGFloat { sent.reduce(rest) { $0 + $1.rows } }
    /// When the first of those left.
    var asked: TimeInterval? { sent.first { !$0.isLate }?.time }
    var waits: Bool { rest != 0 || sent.contains { !$0.isLate } }
    /// Notches the other way are still to be answered: together with those they
    /// can leave the program where it is, and no answer would come.
    func waits(against need: CGFloat) -> Bool {
        rest * need < 0 || sent.contains { !$0.isLate && $0.rows * need < 0 }
    }
    /// Whether an answer to notches that way can still come, late or not.
    func asks(_ way: Int) -> Bool {
        rest * CGFloat(way) > 0 || sent.contains { $0.rows * CGFloat(way) > 0 }
    }
    /// Which way the program went where it shows now what nobody saw yet, as far as
    /// notches can tell: those that left a moment ago are still on their way. It can be
    /// both after a turn: then it is to older rows (1), as those below were shown
    /// before. nil if it went by itself: none left in the time that an answer takes, or
    /// in so `long`.
    func heeded(at now: TimeInterval, long: TimeInterval = 0) -> Int? {
        let can = left.filter { now - $0.time >= least * 0.8 && now - $0.time < max(span, long) }
        return can.contains { $0.way > 0 } ? 1 : can.isEmpty ? nil : -1
    }
    /// Nothing that was sent can still come, and the program stands. What the way
    /// to the computer brings together goes further than it was meant to.
    func settled(at now: TimeInterval) -> Bool {
        rest == 0 && sent.allSatisfy { $0.isLate && !isDue($0, now) } && now - heeded > min(0.3, max(0.02, pause * 1.5))
    }
    /// Whether an answer to one that had its time can still come.
    private func isDue(_ packet: Packet, _ now: TimeInterval) -> Bool { now - packet.time < span }
    private var span: TimeInterval { max(0.4, patience * 2.5) }
    /// Notches that follow each other closely add up, on the way too, and those that
    /// the program reads in one go. What it has not read in time it would read with
    /// all that came since.
    ///
    /// Claude Code is not waited for where it draws what it never showed: there it goes
    /// a few rows at a time, however long the way to it is, and what it leaps over
    /// because some came together is come back for. But no more is on its way than such
    /// a way takes: a narrow line would only bring all of it later and later. And one that
    /// works long at a frame reads with the next all that came by then: it gets them as far
    /// apart as its frames are, or it would leap each time.
    func rests(at now: TimeInterval, pace: Pace = .even) -> Bool {
        if gain == .even { return now - last < 0.012 }
        return now - last < 0.045 || now - held < 0.045 - least
            || isSlow && Double(sent.count { !$0.isLate }) >= least / 0.045 + 3
            || pace == .gentle && works > 0.04
                && (now - last < works || sent.count { !$0.isLate } >= 2 + Int(least / works))
            || sent.contains { $0.isLate ? isDue($0, now) : isSlow && pace == .even }
    }
    /// It takes so long that what comes one after the other is read in one go.
    var isSlow: Bool { pause > 0.03 || latency - least > 0.06 }
    /// How long the program itself works at a frame, and not the way to it is: an uneven
    /// line brings some of its answers at once.
    private var works: TimeInterval { takes.min() ?? 0 }
    /// How long after a frame that moved the text what the program lays over it can
    /// come: one that takes its time does so with its next frame.
    var moment: TimeInterval { max(0.25, isSlow ? patience : 0) }

    /// The program leapt: how far it went for what it had read cannot be told. What
    /// left since then is still on its way. Where it was to stay among rows that are
    /// `known`, a notch goes further than was thought.
    mutating func leapt(at now: TimeInterval, known: Bool = false) {
        if known { (isProven, misled) = (false, misled + 1) }
        let soon = now - least * 0.8
        sent.removeAll { $0.time <= soon }
        (rest, most, tally, unanswered, ended, began) = (0, 0, (0, 0, 0), 0, 0, nil)
        tells = false
        called.times = 0
        (moved, heeded) = (now, now)
    }

    /// The text went on by so many rows, and not all of its way was seen. Whether notches
    /// can have had it go.
    mutating func jumped(_ rows: Int, at now: TimeInterval) -> Bool {
        let can = heeds(rows, at: now)
        leapt(at: now)
        return can
    }

    /// How far the notch goes that follows so many closely.
    private func furthest(_ notch: Int, _ stride: CGFloat) -> CGFloat {
        gain == .even ? stride : floor(min(6, 1 + CGFloat(notch) * 0.3) * stride)
    }

    /// How many notches bring the program `need` rows further, or not beyond that,
    /// how far they do, and how it goes on from there. Of the `view` rows that show
    /// its text some have to stay, or it cannot be told how far it went. Where none have
    /// to, no frame goes further than `sight`.
    private func count(
        _ need: CGFloat, view: CGFloat, at now: TimeInterval, exactly: Bool, pace: Pace, sight: CGFloat
    ) -> (notches: Int, rows: CGFloat, gait: CGFloat, gaits: CGFloat) {
        let sign = need < 0 ? -1 : 1
        // One that takes its time gets more at once: it reads them in one go anyway.
        let most =
            pace == .few ? 2 : pace == .gentle ? Self.step : max(3, view * (pace == .full ? 2 : isSlow ? 0.8 : 0.4))
        let way = min(abs(need), max(sure ? most : min(most, 2), stride))
        // The way to the computer can bring what was sent of late together: then
        // it is one long run, and its longest frame must leave rows to know. Claude
        // Code goes four rows in a frame, or three quarters of what is left if that
        // is more. Before the first answer it is not known how many rows the text has.
        var run = sent.reduce(0) { $1.rows * need > 0 && (!$1.isLate || isDue($1, now)) ? $0 + $1.notches : $0 }
        var worst = (0..<run).reduce(max(0, rest * CGFloat(sign))) { $0 + furthest($1, stride) }
        let leaves: CGFloat =
            switch pace {
            case .few: 3
            case .gentle where view >= 10: .infinity
            default: (pace == .full ? sight : max(1, view - 4)) / (grows && view >= 8 ? 0.75 : 1)
            }
        let room = min(sure ? .infinity : 3, leaves)
        var gait = self.gait
        var gaits: CGFloat = 0
        var rows: CGFloat = 0
        var isFull = false
        let first = grows && turned != sign ? 1 : 0
        var notches = first
        while notches < Self.most {
            let anew = notches == first && (turned != sign || now - last >= 0.040)
            let next = anew ? 1 : min(6, gait + 0.3)
            let step = gain == .grows ? floor(next * stride + 0.0001) : stride
            if rows > 0 || exactly, rows + step > way + 0.01 { break }
            worst += furthest(run, stride)
            if worst > room, rows > 0 || run > 0 {
                isFull = true
                break
            }
            run += 1
            (gait, gaits, rows, notches) = (next, gaits + next, rows + step, notches + 1)
        }
        // Where there is room for two such, a few that take the last of it only keep
        // the next ones back: an answer makes more.
        if rows == 0 || isFull && waits && rows < way / 2 && room >= way * 2 { return (0, 0, self.gait, 0) }
        return (notches, rows, gait, gaits)
    }

    /// The notches to send now to have the program `need` rows further than those
    /// on their way bring it, more than none for older rows.
    mutating func notches(
        for need: CGFloat, view: CGFloat, at now: TimeInterval, exactly: Bool, pace: Pace = .even,
        sight: CGFloat = .infinity
    ) -> Int {
        guard need != 0, !rests(at: now, pace: pace) else { return 0 }
        let sign = need < 0 ? -1 : 1
        guard ended != sign else { return 0 }
        let (n, rows, gait, gaits) = count(
            need, view: view, at: now, exactly: exactly, pace: pace, sight: sight)
        guard n > 0 else { return 0 }
        send(n * sign, rows: rows * CGFloat(sign), gaits: gaits * CGFloat(sign), at: now)
        self.gait = gait
        return n * sign
    }

    /// A menu gets a notch for each row of the finger. Should it scroll after all,
    /// that is an answer as any other.
    mutating func turn(_ notches: Int, at now: TimeInterval) {
        send(notches, rows: CGFloat(notches) * stride, gaits: CGFloat(notches), at: now)
    }

    /// The program is not where it is to go, `need` rows on, and for each notch it goes
    /// further than that, as far as was seen. One alone tells whether it does, where none
    /// did yet.
    mutating func tries(_ need: CGFloat, at now: TimeInterval) -> Int {
        let sign = need < 0 ? -1 : 1
        guard grows, !isExact, stride > 1, ended != sign else { return 0 }
        isExact = true
        let notches = (turned == sign ? 1 : 2) * sign
        send(notches, rows: stride * CGFloat(sign), gaits: CGFloat(sign), at: now)
        gait = 1
        return notches
    }

    private mutating func send(_ notches: Int, rows: CGFloat, gaits: CGFloat, at now: TimeInterval) {
        let sign = notches < 0 ? -1 : 1
        if sign != turned { (unanswered, tally, less.stride) = (0, (0, 0, 0), 0) }
        // Those that leave while the program stands tell how long it takes.
        if !waits, began.map({ $0.way != sign || now - $0.time >= 2 }) ?? true {
            began = now - heeded > patience ? (now, sign) : nil
        }
        if sent.allSatisfy(\.isLate) { called = (now, called.times + 1) }
        let apart = now - last > 0.045 + latency - least
        sent.append(
            .init(
                time: now, notches: abs(notches), idle: grows && turned == -sign ? 1 : 0, rows: rows,
                gaits: abs(gaits), apart: apart, since: now))
        if tally.notches == 0 { counted = now }
        tally.notches += notches
        tally.gaits += gaits
        (turned, last) = (sign, now)
        left.removeAll { now - $0.time > Self.long }
        left.append((now, sign))
        if sign > 0 { asks.older = now } else { asks.newer = now }
    }

    /// How long ago the last notches left, for older rows (1) or newer ones (-1).
    func since(_ way: Int, _ now: TimeInterval) -> TimeInterval { now - (way > 0 ? asks.older : asks.newer) }
    /// How long the program has not gone on. Where the text of Claude Code went elsewhere
    /// by itself, that is one it was called back from: it did not come only once it was
    /// asked again.
    func stood(_ now: TimeInterval) -> TimeInterval {
        guard grows else { return now - heeded }
        return called.times > 1 ? now - called.since : 0
    }

    /// Its text stood for a while: once it came to rest further down, Claude Code can have
    /// it go some rows up by itself.
    func quiet(at now: TimeInterval) -> Bool { !grows || now - moved > min(0.3, max(0.12, latency - least)) }

    /// Whether notches can have had it go so many rows: some that it can have read, or
    /// those before, of whose way each frame goes a part of what is left.
    func heeds(_ rows: Int, at now: TimeInterval) -> Bool {
        let way = CGFloat(rows)
        return rest * way > 0 || sent.contains { $0.rows * way > 0 && $0.time <= now - least * 0.8 }
            || stepped * rows > 0 && abs(rows) <= abs(stepped) && now - heeded <= max(0.05, pause * 3)
    }

    /// The text went on by so many rows. Whether notches had it go: new output has
    /// it go to newer rows, where the program is not `known` to have more of them.
    mutating func went(_ rows: Int, at now: TimeInterval, known: Bool) -> Bool {
        let left = CGFloat(rows)
        if let first = sent.first, now - first.time > least + 0.025 { held = now }
        // What had its time can be answered yet.
        let spare = sent.reduce(0) { $1.isLate && $1.rows * left > 0 ? $0 + abs($1.rows) : $0 }
        unanswered = 0
        (moved, gone) = (now, rows < 0 ? -1 : 1)
        ended = 0
        // It reads them in turn: those the other way that left before the ones that it
        // goes on for are done.
        if let first = self.left.firstIndex(where: { $0.way == gone && now - $0.time >= least * 0.8 }) {
            self.left.removeFirst(first)
        }
        // An answer can take its time, and the program go further for the last
        // notches than was thought. But not so long after them, once none is left
        // that it could still answer.
        guard rows > 0 ? asks.older > 0 : known || asks(-1) || now - asks.newer < max(0.8, patience * 2) else {
            sent.removeAll(where: \.isLate)
            return false
        }
        // Rows that come before there can be an answer belong to the notches before.
        let soon = now - least * 0.8
        func answered(_ packet: Packet) -> Bool { packet.rows * left > 0 && packet.time <= soon }
        let way: CGFloat = rows < 0 ? -1 : 1
        let went = abs(left)
        // How far it was to go before this frame: from so many rows to so many.
        let whole = eases ? Self.eased(went) : went...went
        let before = max(0, rest * way)
        if grows, !heeds(rows, at: now) {
            // No more comes of it.
            (rest, most) = (0, 0)
            return rows < 0
        }
        // What comes long after the last frame, and as late as an answer, is that answer.
        let isAnswer = now - heeded > least && sent.contains(where: answered)
        time(rows, goesOn: before > 0 && went <= before + 1 && !isAnswer, at: now)
        // It reads them in turn: what left before those that it goes on for is done,
        // and what left after them is still on its way, as long as they took.
        var told = before > 0 ? max(before, min(most, whole.lowerBound)) : 0
        let open = sent.filter { !$0.isLate || isDue($0, now) }
        let alone = open.count == 1 && open[0].apart && rest == 0 && answered(open[0]) ? open[0] : nil
        if let first = open.first(where: answered) { takes = (takes + [now - first.time - least]).suffix(3) }
        // What is long past its time never had an answer, or had one that was not
        // understood: this one is for those after it.
        while sent.count > 1, sent[0].isLate, !isDue(sent[0], now), answered(sent[1]) { sent.removeFirst() }
        // Others than Claude Code mostly go all of a way at once: what comes when the
        // next can be answered answers that.
        let over = !eases && sent.contains(where: answered) ? told : 0
        told -= over
        var run = 0
        while told + 0.5 < whole.lowerBound, let next = sent.firstIndex(where: answered) {
            if next > 0 { (told, run) = (0, 0) }
            run += sent[next].notches - sent[next].idle
            let one = (0..<run).reduce(CGFloat(0)) { $0 + furthest($1, stride) }
            told = isSlow && gain == .grows ? max(told + abs(sent[next].rows), one) : told + abs(sent[next].rows)
            sent.removeFirst(next + 1)
        }
        if before > 0, run == 0 { odd = 0 }
        for n in sent.indices { (sent[n].isLate, sent[n].since) = (false, now) }
        (called.times, stepped) = (0, rows)
        // Where answer after answer finds one that is older than they take, with
        // another behind it, that one was answered without being understood, or
        // never. The way to the computer only holds some up for a moment. A slow
        // program can go a part of its way with each frame: it only did not come to
        // that one yet.
        let loses = eases || !isSlow
        while loses, sent.count > 1, now - sent[0].time > latency * 1.3 + 0.07, now - sent[1].time >= latency {
            guard now - (stale ?? now) > 0.25 else {
                stale = stale ?? now
                break
            }
            sent.removeFirst()
        }
        if !loses || sent.isEmpty || now - sent[0].time <= latency * 1.3 + 0.07 { stale = nil }
        rest = way * (eases ? min(max(told, whole.lowerBound), whole.upperBound) - went : max(0, told + over - went))
        most = whole.upperBound - went
        if !sure, gain != .grows, run > 0 {
            // The first answer tells how far it goes for one, before it stands still.
            goes(max(stride, (went / CGFloat(run)).rounded(.down)))
        }
        if tally.notches * rows > 0, counted <= soon { tally.rows += rows }
        if grows, tells, went < Self.step, let alone, let exact = each(alone, went) {
            goes(exact)
            (isExact, isProven, beyond) = (true, true, 0)
        } else if let pace {
            beyond = pace > stride && isExact ? beyond + 1 : beyond
            if pace > stride, isExact, beyond < 2 {
                // Its text went on by itself as well.
                tells = false
            } else {
                goes(max(stride, pace))
                isProven = true
                // Answer after answer brings less than it should.
                let waiting = sent.reduce(0) { $1.rows * left > 0 ? $0 + $1.gaits : $0 }
                let due = abs(tally.gaits) - waiting - abs(rest) / stride
                if grows, due >= 4, abs(CGFloat(tally.rows)) < due * stride * 0.6 {
                    goes(min(stride, max(1, (abs(CGFloat(tally.rows)) / due).rounded())))
                }
            }
        }
        if tells, gain != .grows, abs(tally.notches) == 1 {
            // One notch alone tells how far it goes for one.
            stride = max(stride, abs(CGFloat(tally.rows)))
            rest = 0
        }
        if tells, gain == .unknown, went - told > spare + 0.5, abs(tally.notches) > 2 { gain = .grows }
        if !waits || abs(tally.rows) >= 3 { sure = true }
        return true
    }

    /// How far Claude Code was to go where it goes so many rows with a frame.
    private static func eased(_ rows: CGFloat) -> ClosedRange<CGFloat> {
        if rows < 4 { return rows...rows }
        if rows == 4 { return 4...6 }
        return (rows * 4 / 3).rounded(.up)...((rows * 4 + 3) / 3).rounded(.down)
    }

    /// How long the program took for this answer. Where it `goesOn` with the way
    /// that it was on, that is how long it takes from one frame to the next.
    private mutating func time(_ rows: Int, goesOn: Bool, at now: TimeInterval) {
        if let began, began.way * rows > 0 {
            allow(now - began.time)
            self.began = nil
        } else if goesOn {
            // Two frames that the way brought together tell nothing.
            let took = min(1.2, now - heeded)
            if took > pause { pause = took } else if took > 0.002 { pause += (took - pause) * 0.2 }
        }
        heeded = now
    }

    /// How far Claude Code goes for one notch if it `went` so few rows for that packet:
    /// they are all of its way, as they come with one frame.
    private func each(_ packet: Packet, _ went: CGFloat) -> CGFloat? {
        let notches = packet.notches - (packet.gaits < CGFloat(packet.notches) ? 1 : 0)
        return [1, 2, 3].first { each in (0..<notches).reduce(CGFloat(0)) { $0 + furthest($1, each) } == went }
    }

    /// It goes so far for a notch, other than was thought, and so for those on their way.
    private mutating func goes(_ each: CGFloat) {
        guard each != stride else { return }
        for n in sent.indices { sent[n].rows *= each / stride }
        if !eases { rest *= each / stride }
        (stride, isExact) = (each, false)
    }

    /// Notches that were not answered in time are not waited for any more. After
    /// so many such, if any, the program goes no further that way.
    ///
    /// Where rows beyond those that it shows were `seen` it has not ended: it takes
    /// longer than ever, and more notches would only have it go too far. Text that
    /// stands where it ends already, so that none count, has more time for that. None
    /// count either of Claude Code where the way to it is `silent`.
    mutating func expire(
        at now: TimeInterval, after many: Int?, silent: Bool = false, seen: (Int) -> Bool = { _ in false }
    ) {
        let long = many == nil ? 1.5 : 0.8
        // The program goes all of a way in one go. Where it stands for a while, what
        // is left of it was reckoned wrong. One that goes a part with each frame takes
        // as long for the next as for an answer; how Claude Code goes on is known.
        let still = isSlow ? min(1.5, max(0.5, pause * 6, eases ? 0 : patience)) : max(0.1, pause * 4)
        if rest != 0, now - heeded > (many == nil && seen(rest < 0 ? -1 : 1) ? max(still, long) : still) {
            rest = 0
            odd += 1
        }
        sent = sent.filter { !$0.isLate || now - $0.time < 3 }
        while let n = sent.firstIndex(where: { !$0.isLate }) {
            let way = sent[n].rows < 0 ? -1 : 1
            let goesOn = seen(way)
            let time = goesOn ? max(patience, long) : patience
            guard now - sent[n].since > time else { break }
            sent[n].isLate = true
            guard now - moved > time, let many, !(silent && grows && goesOn) else { continue }
            unanswered += 1
            // The first after a turn can be one for which a program goes no row.
            if unanswered >= many + (!grows && gone == -way ? 1 : 0) + (goesOn ? 3 : 0) { ended = way }
        }
        // An answer that can still come is for these notches, and none for the next. Where it
        // leapt, more of that way can come yet: with its next frame.
        if !waits, now - last > patience, tally.notches != 0 || !tells, !sent.contains(where: { isDue($0, now) }),
            tells || now - moved > min(0.3, max(0.05, pause * 1.5, latency - least))
        {
            if tells, ended == 0 { learn() } else if tells { less.stride = 0 }
            (tally, tells) = ((0, 0, 0), true)
        }
    }

    /// The program stands still again: how far it went tells how it goes. Where it
    /// went less far than it does otherwise, the text may have ended there: that
    /// counts once it went on the same way, and again no further.
    private mutating func learn() {
        let (notches, gaits) = (abs(CGFloat(tally.notches)), abs(tally.gaits))
        let rows = abs(CGFloat(tally.rows))
        guard rows > 0 else {
            less.stride = 0
            return
        }
        beyond = 0
        if !grows, notches >= 4, rows > notches * stride * 1.25 {
            gain = .grows
        } else if !grows, gaits >= notches * 2, rows < notches * stride * 1.1 {
            // Some eight close ones: of fewer the other kind can go as far, too.
            if less.even { gain = .even }
            less.even = true
        }
        let each =
            gain == .grows ? pace ?? min(stride, max(1, (rows / gaits).rounded())) : max(1, (rows / notches).rounded())
        if each >= stride || less.stride == each { stride = each }
        less.stride = each < stride ? each : 0
    }

    /// How many times as far as by itself such a program goes, if enough was seen of
    /// it. Notches that it read in one go went further than they were meant to: it
    /// goes no further for one than all of them in one run tell.
    private var pace: CGFloat? {
        guard tells, gain == .grows, abs(tally.rows) >= 3 || abs(tally.gaits) >= 3, abs(tally.gaits) >= 1 else {
            return nil
        }
        let rows = abs(CGFloat(tally.rows))
        if rows < abs(tally.gaits) * stride * 0.6 { return max(1, (rows / abs(tally.gaits)).rounded()) }
        func most(_ stride: CGFloat) -> CGFloat {
            (0..<min(60, abs(tally.notches))).reduce(0) { $0 + furthest($1, stride) }
        }
        var each = stride
        while each < 20, rows > most(each) + 0.5 { each += 1 }
        return each
    }

    /// The program is somewhere else: nothing on its way counts any more. It can
    /// come yet.
    mutating func forget() {
        for n in sent.indices { sent[n].isLate = true }
        rest = 0
        (tally, tells) = ((0, 0, 0), false)
    }

    /// The program is seen to stand at that end of its text: what is on its way
    /// there moves it no more. Or it is seen not to.
    mutating func arrive(_ way: Int, _ there: Bool) {
        guard there else {
            if ended == way { (ended, unanswered) = (0, 0) }
            return
        }
        ended = way
        sent.removeAll { $0.rows * CGFloat(way) > 0 }
        if rest * CGFloat(way) > 0 { rest = 0 }
    }

    /// A finger comes down: the program may go further than it did.
    mutating func anew() {
        ended = 0
        unanswered = 0
    }
}
