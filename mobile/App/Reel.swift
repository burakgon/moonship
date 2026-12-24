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
    static func measure(
        _ before: [UInt64], _ after: [UInt64], direction: Int, known: Range<Int>? = nil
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
        let sign = direction < 0 ? -1 : 1
        var best: (shift: Int, rows: ClosedRange<Int>)?
        var highest = 0
        for step in 1...most {
            for shift in [sign * step, -sign * step] {
                var first: Int?
                var end = 0
                var hits = 0
                var misses = 0
                var varied = false
                for index in (start + max(0, -shift))...(last - max(0, shift)) {
                    if before[index] != after[index + shift] {
                        misses += 1
                    } else if before[index] != 0 && before[index] != after[index] {
                        varied = varied || first.map { before[$0] != before[index] } == true
                        first = first ?? index
                        end = index
                        hits += 1
                    }
                }
                // A blinking cursor, completion popup or repeated separator
                // alone is insufficient evidence of a scrolling document. Of a few
                // rows that are known to scroll, one can be all that has words.
                guard let first,
                    hits >= 2 && misses <= hits / 2 + 1 && (varied || hits >= 4) || known != nil && misses == 0
                else { continue }
                let score = hits * 3 - misses
                if score > highest {
                    highest = score
                    best = (shift, min(first, first + shift)...max(end, end + shift))
                }
            }
        }
        guard let best else { return nil }
        // Rows without text look the same whether they moved or not. They belong
        // to the text where one beyond them did.
        let shift = best.shift
        func moved(_ row: Int, from inside: Bool) -> Bool {
            inside ? after[row] == before[row - shift] : before[row] == after[row + shift]
        }
        var top = best.rows.lowerBound
        var bottom = best.rows.upperBound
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
        return Self(rows: top..<(bottom + 1), distance: shift, most: row..<(end + 1))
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
        /// It is a place that the rows seen do not lead to.
        case torn
    }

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
    private var seen: ClosedRange<Int>?
    /// Those of them that were seen since the program went further than its rows
    /// could tell. The others are not where they belong.
    private var sure: ClosedRange<Int>?
    /// Whether the program lays something over the first row of the text, and over
    /// the last (Claude Code the message that the text belongs to, and its “Jump
    /// to bottom”). That has a ground, but so have the lines of a change, and a
    /// message in the text has the very same one: what is known of the row tells.
    private(set) var over = (first: false, last: false)
    /// Something was seen to lie over the last row.
    private(set) var marked = false
    /// Whether something lies there now cannot be told: it could be a row of the
    /// text as well.
    private(set) var unsure = false
    /// The ground of what lies there by itself, over a row that has none.
    private var word: UInt64 = 0

    /// `area` is where the text was in an earlier drag, if that can be told. What
    /// lies over it now is not known: a row that has a ground of its own is not
    /// taken for one of the text.
    init(_ grid: [Row], area: Range<Int>? = nil) {
        self.grid = grid
        if let area, area.count > 3, area.upperBound <= grid.count {
            self.area = area
            over = (Self.stands(grid, area.lowerBound), Self.stands(grid, area.upperBound - 1))
            unsure = over.last
            lay()
        }
    }

    /// Whether a row has a ground: something can lie over it.
    private static func stands(_ grid: [Row], _ row: Int) -> Bool {
        grid.indices.contains(row) && grid[row].row.ground != 0
    }

    /// Whether something lies over that row of the grid. Where the row of the text
    /// was seen, it tells; otherwise what lay there before does.
    private func lies(_ row: Int, before: @autoclosure () -> Bool) -> Bool {
        guard Self.stands(grid, row) else { return false }
        return rows[row - place].map { $0.row.words != grid[row].row.words } ?? before()
    }

    /// Row `n` of the text, if it was seen.
    subscript(_ n: Int) -> Row? { rows[n] }

    /// The same text once more, at the next drag. What was seen of it counts as
    /// long as the grid says what it said.
    func again(_ now: [Row]) -> Self {
        guard let area, now.count == grid.count else { return Self(now) }
        // What the program lays over the text comes a moment after that stands: it
        // can have been too late for the drag before.
        let inner = area.count > 3 ? area.dropFirst().dropLast() : area
        guard inner.allSatisfy({ now[$0].row.words == grid[$0].row.words }) else {
            let under = area.upperBound < now.count
            let same = !under || now[area.upperBound].row.words == grid[area.upperBound].row.words
            var text = Self(now, area: same ? area : nil)
            text.marked = marked
            text.word = word
            text.unsure = text.over.last && now[area.upperBound - 1].row.ground != word
            return text
        }
        var text = self
        if let sure {
            text.rows = rows.filter { sure.contains($0.key) }
            text.seen = sure
        }
        text.stay(now)
        return text
    }

    /// How far the text can be shown up, and down, without a row that is not
    /// known: as `place`.
    var reach: ClosedRange<Int> {
        guard let band, let seen else { return place...place }
        let older = band.lowerBound - seen.lowerBound
        let newer = band.upperBound - 1 - seen.upperBound
        return min(newer, older)...max(newer, older)
    }

    /// The program shows `next`. It was asked to go in that direction, and where the
    /// finger has `turned`, in the other one, too.
    mutating func take(_ next: [Row], direction: Int, turned: Bool = false) -> Change {
        guard next.count == grid.count else { return .torn }
        let before = grid.map(\.row.words)
        let after = next.map(\.row.words)
        let found =
            before == after
            ? nil : RowTranslation.measure(before, after, direction: direction, known: moves ? band : nil)
        // The first answer goes the finger's way. Text that moves the other way
        // before it is the program's own: new output at its end.
        if let found, moves || turned || found.distance * direction > 0 {
            // A part of the text that made room for something is no scroll of all of it.
            if moves, let area, found.most.count * 2 < area.count { return tear(next, direction) }
            let (was, isFirst) = (grid, area == nil)
            let new = spread(found, before, after, next)
            area = new
            if isFirst {
                // Of the grid before it cannot be told yet what lay over its text.
                over = (Self.stands(was, new.lowerBound), Self.stands(was, new.upperBound - 1))
                lay()
            }
            grid = next
            place += found.distance
            func covered(_ row: Int, newest: Bool) -> Bool {
                // Where new rows come in, the one that was there went on with
                // the text. At the other end, one from the text came there.
                let (from, to) = newest ? (row, row + found.distance) : (row - found.distance, row)
                return new.contains(from) && new.contains(to) && before[from] != after[to]
            }
            let (first, last) = (new.lowerBound, new.upperBound - 1)
            over.last = lies(last, before: covered(last, newest: found.distance < 0))
            // Both words are there, or none.
            over.first = lies(first, before: over.last || covered(first, newest: found.distance > 0))
            if isFirst, found.distance > 0, !over.last {
                // The word below does not go while the text leaves its end: none was there.
                let end = last - place + found.distance
                rows[end] = was[last]
                seen = seen.map { $0.lowerBound...max($0.upperBound, end) }
            }
            let there = last + found.distance
            if new.contains(there), before[last] != after[there], next[there].row.ground == 0, Self.stands(was, last) {
                word = was[last].row.ground
            }
            tells(new)
            moves = true
            widen(was)
            lay()
            return .moved(found.distance)
        }
        if before != after, let area, !RowTranslation.stays(before, after, in: area) {
            if moves { return tear(next, direction) }
            // Not the page that the earlier drag was on.
            (self.area, band, rows, seen, sure) = (nil, nil, [:], nil, nil)
        }
        stay(next)
        return .none
    }

    /// The text stands, and something can have come over it.
    private mutating func stay(_ next: [Row]) {
        let was = grid
        grid = next
        if let area {
            let (first, last) = (area.lowerBound, area.upperBound - 1)
            if was[first].row.words != next[first].row.words { over.first = lies(first, before: true) }
            if was[last].row.words != next[last].row.words {
                over.last = lies(last, before: true)
                tells(area)
            }
        }
        widen(was)
        lay()
    }

    /// What can be told of the last row, after it was looked at.
    private mutating func tells(_ area: Range<Int>) {
        let last = area.upperBound - 1
        let known = rows[last - place]
        if over.last, known?.row.ground == 0 { word = grid[last].row.ground }
        unsure = over.last && known == nil && grid[last].row.ground != word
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
        let last = comes(area.upperBound)
        if first { over.first = true }
        if last { (over.last, marked, unsure, word) = (true, true, false, grid[area.upperBound].row.ground) }
        self.area = (area.lowerBound - (first ? 1 : 0))..<(area.upperBound + (last ? 1 : 0))
    }

    /// The program went further than its rows can tell: what it shows now is
    /// taken to follow what it showed.
    private mutating func tear(_ next: [Row], _ direction: Int) -> Change {
        place += (direction < 0 ? -1 : 1) * (area?.count ?? 0)
        grid = next
        if let area {
            over.first = over.first && Self.stands(grid, area.lowerBound)
            over.last = over.last && Self.stands(grid, area.upperBound - 1)
            unsure = over.last && grid[area.upperBound - 1].row.ground != word
        }
        sure = nil
        lay()
        sure = band.map { ($0.lowerBound - place)...($0.upperBound - 1 - place) }
        return .torn
    }

    /// Only the rows of the text from `first` to `last`, and those of the grid,
    /// are still needed.
    mutating func keep(_ first: Int, _ last: Int) {
        guard let band, let seen else { return }
        let low = max(seen.lowerBound, min(first, band.lowerBound - place))
        let high = min(seen.upperBound, max(last, band.upperBound - 1 - place))
        guard low <= high, low > seen.lowerBound || high < seen.upperBound else { return }
        rows = rows.filter { low <= $0.key && $0.key <= high }
        self.seen = low...high
        sure = sure.map { max($0.lowerBound, low)...min($0.upperBound, high) }
    }

    /// Where the text is, after it moved: wherever it was seen to, less the rows
    /// at its ends that did not though the text beside them did.
    private func spread(
        _ found: RowTranslation, _ before: [UInt64], _ after: [UInt64], _ next: [Row]
    ) -> Range<Int> {
        guard let area else {
            // What has a ground beside the text lies over a row of it, or did until now.
            let (first, last) = (found.most.lowerBound - 1, found.most.upperBound)
            func lies(_ row: Int) -> Bool { Self.stands(next, row) || Self.stands(grid, row) }
            let low = lies(first) ? first : found.rows.lowerBound
            return low..<(lies(last) ? last + 1 : found.rows.upperBound)
        }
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
        for row in band { rows[row - place] = grid[row] }
        let now = (band.lowerBound - place)...(band.upperBound - 1 - place)
        func with(_ known: ClosedRange<Int>) -> ClosedRange<Int> {
            min(known.lowerBound, now.lowerBound)...max(known.upperBound, now.upperBound)
        }
        seen = seen.map(with) ?? now
        sure = sure.map(with)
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
/// the finger, coasts after it, gives way at its ends and comes to rest on a
/// whole row, by the numbers of every other list on iOS. It never waits for the
/// program: where rows are still on their way, it runs a little past them.
struct ReelMotion {
    /// 0.998 of the speed is left after each millisecond.
    static let decay: CGFloat = 2.002
    /// How many rows the text runs past those that have arrived, at most. Of a
    /// few rows only a part of one.
    static let grace: CGFloat = 3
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
        /// It is not known yet which rows move.
        var fast = false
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
        func past(_ over: CGFloat, _ end: Bool) -> CGFloat {
            guard !ends.fast, ends.view > 0 else { return 0 }
            if end { return ends.view * (1 - 1 / (over * 0.55 / ends.view + 1)) }
            let grace = min(Self.grace, ends.view / 8)
            return grace * -expm1(-over / grace)
        }
        if at > ends.older { return ends.older + past(at - ends.older, ends.first) }
        if at < ends.newer { return ends.newer - past(ends.newer - at, ends.last) }
        return at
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
        if rows * heading < 0, wanted > ends.older && !ends.first || wanted < ends.newer && !ends.last {
            // It turns round while the text waits: what it was ahead is let go.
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
                // Only now it shows how little of it is seen.
                let most = next.view * Self.far
                goal = max(from - most, min(from + most, goal)).rounded()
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
                phase = .bouncing
            }
        } else if phase == .landing {
            let left = goal - wanted
            wanted += copysign(min(abs(left), abs(left) * -expm1(-16 * dt) + 0.5 * dt), left)
        }
        if phase == .bouncing {
            // The spring of a list that ran into its end.
            let rate: CGFloat = 11
            let off = place - goal
            let push = speed + rate * off
            place = goal + (off + push * dt) * exp(-rate * dt)
            speed = (push - rate * (off + push * dt)) * exp(-rate * dt)
            (wanted, owed) = (place, Owed())
            if abs(place - goal) < 0.004, abs(speed) < 0.2 {
                (place, wanted, speed) = (goal, goal, 0)
                phase = .landing
            }
            return
        }
        _ = owed.pay(dt, least: 0.002)
        place = shown(wanted, ends) - owed.way
        speed = (place - before) / dt
    }
}

/// The notches of the wheel that keep a program's own window ahead of what is
/// shown, so that its rows are here before they are needed, and that bring it to
/// where the text came to rest. All distances are in rows, more for older ones.
struct ReelWheel {
    /// No more notches than these go at once.
    static let most = 16

    /// Notches that left together. The program reads them in turn.
    private struct Packet {
        let time: TimeInterval
        let notches: Int
        /// How far the program is to go for it.
        var rows: CGFloat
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
    private var moved = -TimeInterval.infinity
    private var heeded = -TimeInterval.infinity
    /// When the way to the computer let go of notches that it had held up: those
    /// sent now would follow them closely.
    private var held = -TimeInterval.infinity
    /// Which way the program went last.
    private var gone = 0
    /// When the last notches for older rows left, and those for newer ones.
    private var asks = (older: -TimeInterval.infinity, newer: -TimeInterval.infinity)
    private var unanswered = 0
    /// Notches sent, how far those go by themselves, and how many rows the program
    /// went for them, since it last stood still.
    private var tally: (notches: Int, gaits: CGFloat, rows: Int) = (0, 0, 0)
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
    /// Nothing that was sent can still come, and the program stands. What the way
    /// to the computer brings together goes further than it was meant to.
    func settled(at now: TimeInterval) -> Bool {
        rest == 0 && sent.allSatisfy { $0.isLate && !isDue($0, now) } && now - heeded > min(0.3, max(0.02, pause * 1.5))
    }
    /// Whether an answer to one that had its time can still come.
    private func isDue(_ packet: Packet, _ now: TimeInterval) -> Bool {
        now - packet.time < max(0.4, patience * 2.5)
    }
    /// Notches that follow each other closely add up, on the way too, and those that
    /// the program reads in one go. What it has not read in time it would read with
    /// all that came since.
    func rests(at now: TimeInterval) -> Bool {
        if gain == .even { return now - last < 0.012 }
        return now - last < 0.045 || now - held < 0.045 - least || sent.contains { $0.isLate ? isDue($0, now) : isSlow }
    }
    /// It takes so long that what comes one after the other is read in one go.
    private var isSlow: Bool { pause > 0.03 || latency - least > 0.06 }
    /// How long after a frame that moved the text what the program lays over it can
    /// come: one that takes its time does so with its next frame.
    var moment: TimeInterval { isSlow ? patience : 0.1 }

    /// How far the notch goes that follows so many closely.
    private func furthest(_ notch: Int, _ stride: CGFloat) -> CGFloat {
        gain == .even ? stride : floor(min(6, 1 + CGFloat(notch) * 0.3) * stride)
    }

    /// How many notches bring the program `need` rows further, or not beyond that,
    /// how far they do, and how it goes on from there. Of the `view` rows that show
    /// its text some have to stay, or it cannot be told how far it went.
    private func count(
        _ need: CGFloat, view: CGFloat, at now: TimeInterval, exactly: Bool
    ) -> (notches: Int, rows: CGFloat, gait: CGFloat, gaits: CGFloat) {
        let sign = need < 0 ? -1 : 1
        // One that takes its time gets more at once: it reads them in one go anyway.
        let most = max(3, view * (isSlow ? 0.8 : 0.4))
        let way = min(abs(need), max(sure ? most : min(most, 2), stride))
        // The way to the computer can bring what was sent of late together: then
        // it is one long run, and its longest frame must leave rows to know. Claude
        // Code goes four rows in a frame, or three quarters of what is left if that
        // is more. Before the first answer it is not known how many rows the text has.
        var run = sent.reduce(0) { $1.rows * need > 0 && (!$1.isLate || isDue($1, now)) ? $0 + $1.notches : $0 }
        var worst = (0..<run).reduce(max(0, rest * CGFloat(sign))) { $0 + furthest($1, stride) }
        let room = min(sure ? .infinity : 3, max(1, view - 4) / (grows && view >= 8 ? 0.75 : 1))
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
    mutating func notches(for need: CGFloat, view: CGFloat, at now: TimeInterval, exactly: Bool) -> Int {
        guard need != 0, !rests(at: now) else { return 0 }
        let sign = need < 0 ? -1 : 1
        guard ended != sign else { return 0 }
        let (n, rows, gait, gaits) = count(need, view: view, at: now, exactly: exactly)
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

    private mutating func send(_ notches: Int, rows: CGFloat, gaits: CGFloat, at now: TimeInterval) {
        let sign = notches < 0 ? -1 : 1
        if sign != turned { (unanswered, tally) = (0, (0, 0, 0)) }
        // Those that leave while the program stands tell how long it takes.
        if !waits, began.map({ $0.way != sign || now - $0.time >= 2 }) ?? true {
            began = now - heeded > patience ? (now, sign) : nil
        }
        sent.append(.init(time: now, notches: abs(notches), rows: rows, since: now))
        tally.notches += notches
        tally.gaits += gaits
        (turned, last) = (sign, now)
        if sign > 0 { asks.older = now } else { asks.newer = now }
    }

    /// How long ago the last notches left, for older rows (1) or newer ones (-1).
    func since(_ way: Int, _ now: TimeInterval) -> TimeInterval { now - (way > 0 ? asks.older : asks.newer) }
    /// How long ago the program last went on for notches.
    func stood(_ now: TimeInterval) -> TimeInterval { now - heeded }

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
        time(rows, goesOn: before > 0 && went <= before + 1, at: now)
        // It reads them in turn: what left before those that it goes on for is done,
        // and what left after them is still on its way, as long as they took.
        var told = before > 0 ? max(before, min(most, whole.lowerBound)) : 0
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
            run += sent[next].notches
            let one = (0..<run).reduce(CGFloat(0)) { $0 + furthest($1, stride) }
            told = isSlow && gain == .grows ? max(told + abs(sent[next].rows), one) : told + abs(sent[next].rows)
            sent.removeFirst(next + 1)
        }
        if before > 0, run == 0 { odd = 0 }
        for n in sent.indices { (sent[n].isLate, sent[n].since) = (false, now) }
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
            raise(to: (went / CGFloat(run)).rounded(.down))
        }
        if tally.notches * rows > 0 { tally.rows += rows }
        if let pace { raise(to: pace) }
        if gain != .grows, abs(tally.notches) == 1 {
            // One notch alone tells how far it goes for one.
            stride = max(stride, abs(CGFloat(tally.rows)))
            rest = 0
        }
        if gain == .unknown, went - told > spare + 0.5, abs(tally.notches) > 2 { gain = .grows }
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

    /// It goes further for a notch than was thought, and so for those on their way.
    private mutating func raise(to each: CGFloat) {
        guard each > stride else { return }
        for n in sent.indices { sent[n].rows *= each / stride }
        if !eases { rest *= each / stride }
        stride = each
    }

    /// Notches that were not answered in time are not waited for any more. After
    /// so many such, if any, the program goes no further that way.
    ///
    /// Where rows beyond those that it shows were `seen` it has not ended: it takes
    /// longer than ever, and more notches would only have it go too far. Text that
    /// stands where it ends already, so that none count, has more time for that.
    mutating func expire(at now: TimeInterval, after many: Int?, seen: (Int) -> Bool = { _ in false }) {
        let long = many == nil ? 1.5 : 0.8
        // The program goes all of a way in one go. Where it stands for a while, what
        // is left of it was reckoned wrong. One that goes a part with each frame takes
        // as long for the next as for an answer; how Claude Code goes on is known.
        let still = isSlow ? max(0.5, pause * 6, eases ? 0 : patience) : max(0.1, pause * 4)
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
            guard now - moved > time else { continue }
            guard let many else { continue }
            unanswered += 1
            // The first after a turn can be one for which a program goes no row.
            if unanswered >= many + (!grows && gone == -way ? 1 : 0) + (goesOn ? 3 : 0) { ended = way }
        }
        // An answer that can still come is for these notches, and none for the next.
        if !waits, now - last > patience, tally.notches != 0, !sent.contains(where: { isDue($0, now) }) {
            if ended == 0 { learn() }
            tally = (0, 0, 0)
        }
    }

    /// The program stands still again: how far it went tells how it goes. Where it
    /// went less far than it does otherwise, the text may have ended there: that
    /// counts once it is seen twice.
    private mutating func learn() {
        let (notches, gaits) = (abs(CGFloat(tally.notches)), abs(tally.gaits))
        let rows = abs(CGFloat(tally.rows))
        guard rows > 0 else { return }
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
        guard gain == .grows, abs(tally.rows) >= 3 || abs(tally.gaits) >= 3, abs(tally.gaits) >= 1 else { return nil }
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
        tally = (0, 0, 0)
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
