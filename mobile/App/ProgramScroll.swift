import MoonshipBridge
import UIKit

/// A drag over a program that scrolls its text by itself. The finger moves rows
/// that the phone has seen, at once and by the pixel; notches of the wheel, always
/// at the cell that was touched, keep the program ahead of it. Once the text has
/// come to rest, the program is brought to the same place, unseen, and its own
/// screen is shown again.
@MainActor
final class ProgramScroll {
    /// What a drag has seen, kept for the next: that one does not wait to learn
    /// which rows move, nor for those that it has.
    struct Memory {
        fileprivate weak var grid: Screen?
        fileprivate let columns, lines: UInt16
        fileprivate let text: ReelText<RowInk>
        fileprivate let wheel: ReelWheel

        /// Whether that row of the grid shows its text, or can: not where it is known to stand still.
        func scrolls(_ row: Int, of screen: Screen) -> Bool { grid !== screen || text.area?.contains(row) != false }

        /// The screen `before` came anew, as `next`.
        mutating func over(_ next: Screen, in place: Screen) { if grid === place { grid = next } }
    }

    private var grid: Screen
    /// How much had come before this `grid`, where the computer sent it anew.
    private var before: UInt64 = 0
    /// Goes up with every piece of the program's output.
    private var fed: UInt64 { before &+ grid.fed }
    let columns: UInt16
    private let lines: UInt16
    private let alternate: Bool
    let painter: GridPainter
    let area: CGRect
    let height: CGFloat
    private let generation: UInt64
    private var sent: UInt64
    private var point: GridProjection.Hit
    private(set) var text: ReelText<RowInk>
    private var motion: ReelMotion
    private var wheel: ReelWheel
    /// The program scrolls for the wheel: it was seen to, or is known for it. Any
    /// other gets a notch for each row the finger has gone, and none ahead.
    private var trusted: Bool
    private var isMenu = false
    /// How far the finger went, in rows, and for how much of that a program got
    /// notches of which it is not known.
    private var hauled: CGFloat = 0
    private var given: CGFloat = 0
    private var first = true
    /// The finger's last step.
    private var hauling: CGFloat = 0
    private let origin: CGFloat
    /// A finger that went less than this, in rows, only holds the text.
    private static let least: CGFloat = 0.15
    private var answered = false
    /// Which way the text goes: less than 0 while older rows come.
    private(set) var way = -1
    /// Whether the finger has pulled, or only holds the text.
    private var pulls = false
    /// The farthest it had the text to newer rows.
    private var low: CGFloat
    private var isDirty = false
    /// The finger came down while the program drew a frame: only once that is
    /// whole it is known what the drag begins with.
    private var isHalf: Bool
    /// The grid as it was last read.
    private var taken: UInt64
    private var changed = false
    /// The screen came anew: some of what the program drew before is missing. And
    /// whether it ever did in this drag.
    private var isAnew = false
    private var misses = false
    private var unfinished: TimeInterval?
    /// When the program last sent something.
    private var heard: TimeInterval = 0
    /// When its text last went to older rows by itself.
    private var slipped = -TimeInterval.infinity
    /// What sends for longer than this without an end to its frame never ends one.
    private static let frame: TimeInterval = 1
    /// It says when a frame is whole, so that none is missed.
    private var says = false
    /// How fast the finger goes, in rows a second, over some frames.
    private var pull: CGFloat = 0
    private var travelled: CGFloat = 0
    /// Which way it went last: there the program is ahead of it.
    private var heading: CGFloat = 0
    private var landings = 0
    /// The program went on by itself, as with new output at the end of its text:
    /// how many rows since the finger pulled last.
    private var ownMoves = 0
    private let claude: Bool
    /// The program was at its end as the finger came down, as far as can be told.
    private var begins: Bool
    /// When the text last went to older rows.
    private var rose = -TimeInterval.infinity
    /// The program got notches in this drag.
    private var asks = false
    /// The finger had the text go to its end, where new output comes, and has not
    /// pulled it back since.
    private var stays = false
    /// Nothing showed yet that it was the end: only no answer came.
    private var guessed = false
    /// Since when the text goes after an end that goes on.
    private var follows: TimeInterval?
    /// When the finger let go.
    private var released: TimeInterval?
    /// Since when the program is where no row leads to those that are known, and how
    /// often that came about.
    private var lost: TimeInterval?
    private var leaps = 0
    /// Nothing was on its way that can have had it leap there: it can have gone to its
    /// end by itself, as for a new message.
    private var doubts = false
    /// What was written took it to newer rows, or it went up by itself, and no notches did:
    /// those that were seen are not far. Beyond them nothing would turn it round.
    private var isNear = false
    /// It went to its end by itself: those that were seen are above, however far.
    private var isAbove = false
    /// Whether its text went on below, by what it said last.
    private var wentOn = false
    /// How far it went to older rows since then, at least, and how far it was at most.
    private var climbed: CGFloat = 0
    private var peak: CGFloat = 0
    /// At its first row a program gives no answer, and none comes over a line that stands
    /// still. So it is asked for a few newer rows, and then for older ones again: there it
    /// goes as many back, and no further.
    private enum Sounding { case none, asked, below, top }
    private var sounding = Sounding.none
    /// Since when its place is not known, whichever way it was looked for.
    private var strayed: TimeInterval?
    /// When it was found again.
    private var met = -TimeInterval.infinity
    /// The last notches were not to take the program beyond the rows that are known.
    private var stayed = false
    /// It is looked for on the other side now.
    private var looksBack = false
    /// Over how many rows it is brought back at once.
    private var span: CGFloat = 0
    /// How much of a step is still to be asked for, where it is called back from its end one
    /// step at a time.
    private var step: CGFloat = 0
    /// Claude Code leaps some forty to a hundred and sixty rows.
    private static let leap: CGFloat = 50
    /// The text is at rest and nothing more is seen to come: a tap is the program's. An
    /// answer can be waited for all the same, where the line is silent.
    private(set) var isStill = false
    /// What the program would show on a taller screen, as long as it is not known yet which of
    /// its rows are text.
    private var tall: [DrawnRow]?
    /// Until when the program is left where it stands, as the computer was asked for that: it
    /// shows what is above it there, and from no other place.
    private var waits: TimeInterval?
    /// Its screen comes anew once more after that, and misses nothing.
    private var comesAnew: TimeInterval?
    /// Nothing is seen to move, and no finger holds it. The program can be on its way there
    /// yet.
    var stands: Bool { motion.rests(within: 0.005) }

    /// How many rows the text is shown down from where it was at first.
    var place: CGFloat { motion.place }
    /// Whether anything is to be seen that the program's own screen, as it was
    /// drawn before, does not show.
    var shows: Bool { changed || text.band != nil && motion.place != origin }

    init?(
        _ terminal: Terminal, grid: Screen, hit: GridProjection.Hit, painter: GridPainter, area: CGRect,
        rowHeight: CGFloat, memory: Memory? = nil
    ) {
        guard grid === terminal.live, terminal.canType, !terminal.showingHistory,
            Int(grid.columns) * Int(grid.rows) <= 65_536, rowHeight > 0, !area.isEmpty, grid.tracksMouse
        else { return nil }
        self.grid = grid
        (columns, lines) = (grid.columns, grid.rows)
        self.painter = painter
        self.area = area
        point = hit
        height = rowHeight
        alternate = grid.alternate
        sent = terminal.inputGeneration
        generation = terminal.scrollGeneration
        let rows = painter.rows(of: grid)
        taken = grid.fed
        isHalf = grid.synchronized
        var known = memory
        if isHalf || known?.grid !== grid || known?.columns != grid.columns || known?.lines != grid.rows { known = nil }
        claude = grid.alternate && AgentName.program(terminal.facts) == "claude"
        if known?.wheel.grows != claude { known = nil }
        var text = known?.text.again(rows) ?? ReelText(rows, leaps: claude)
        if let area = text.area, !area.contains(Int(hit.cell.row)) { text = ReelText(rows, leaps: claude) }
        motion = ReelMotion(view: CGFloat(text.area?.count ?? Int(grid.rows)), at: CGFloat(text.place))
        if let known, claude || text.area != nil {
            wheel = known.wheel.again(known: text.area != nil)
        } else {
            wheel = ReelWheel(grows: claude)
        }
        begins = claude && (!text.marked || text.unsure || !text.over.last)
        trusted = claude || text.area != nil
        origin = motion.place
        low = motion.place
        self.text = text
        if let latency = terminal.host?.latency { wheel.allow(latency / 1000) }
        motion.step(0, within: reach)
    }

    /// For the next drag. What this one was given is still good if it asked for
    /// nothing, or pulled at the end of what Claude Code shows.
    var memory: Memory? {
        guard text.area != nil, answered || claude || !asks else { return nil }
        return Memory(grid: grid, columns: columns, lines: lines, text: text, wheel: wheel)
    }

    func valid(for terminal: Terminal, painter: GridPainter?, area: CGRect) -> Bool {
        grid === terminal.live && grid.rows == lines && grid.columns == columns
            && self.painter === painter && self.area == area && terminal.canType
            && terminal.inputGeneration == sent && terminal.scrollGeneration == generation
            && terminal.host?.selectedTerminal === terminal && !terminal.showingHistory && !terminal.isFinding && grid.alternate == alternate
            && grid.tracksMouse
    }

    // MARK: What is above its screen

    /// The text of Claude Code goes on above the screen, and the finger is about to go there: it
    /// stands at its end, and too little is known of what is above.
    var wantsAbove: Bool {
        guard claude, !isHalf, !asks, tall == nil, waits == nil, begins else { return false }
        return text.area == nil || text.place + Self.enough > text.reach.upperBound
    }
    /// So many rows are a flick or two.
    private static let enough = 100

    /// The computer is asked for it.
    func awaits(until time: TimeInterval) {
        waits = time
        comesAnew = time + 0.6
    }

    /// What the program shows on a taller screen, or nil where the computer had none for it. False
    /// where that is not what this text goes on with.
    @discardableResult
    func learn(_ rows: [DrawnRow]?) -> Bool {
        waits = nil
        guard claude, let rows else { return false }
        if text.area == nil, !isHalf, !ReelText.fits(rows, text.grid) { return false }
        tall = rows
        return learns()
    }

    private func learns() -> Bool {
        guard let tall else { return true }
        let lesson = text.learn(tall)
        if lesson != .later { self.tall = nil }
        return lesson != .nothing
    }

    // MARK: The finger

    /// The finger went on by so many points, at `speed` points a second.
    func move(_ points: CGFloat, speed: CGFloat) {
        guard points.isFinite, speed.isFinite, points != 0, motion.phase == .held else { return }
        let rows = points / height
        if pulls {
            motion.drag(rows)
        } else {
            motion.begin(rows, step: min(abs(points), abs(speed) / 60) / height)
        }
        if !trusted, !isMenu, rows * hauling < 0 {
            // Nothing has come of its notches yet: the other way it begins anew.
            (given, first) = (hauled, true)
        }
        hauling = rows
        low = min(low, motion.wanted)
        hauled += rows
        travelled += rows
        pulls = true
        ownMoves = 0
    }

    /// A finger that marks some of the text is at an edge of it: it goes on by so many
    /// rows, and no further ahead of the program than those that are on their way. A program
    /// that has no text to scroll gets no more than the notch that tells so.
    func pull(_ rows: CGFloat) {
        guard motion.phase == .held, !isMenu else { return }
        if (motion.wanted - motion.place) * (rows < 0 ? -1 : 1) < 2 {
            move(rows * height, speed: .greatestFiniteMagnitude)
        } else {
            travelled += rows
        }
    }

    func release(speed: CGFloat, reduceMotion: Bool = false, now: TimeInterval = CACurrentMediaTime()) {
        // The finger pulled at the end of the text, or flings it away from there.
        let end = CGFloat(text.reach.lowerBound)
        // An answer can go on there faster than it pulls. Then it is the end where the
        // finger came down, unless it went back up again.
        let grew =
            rose < 0 && !text.over.last && motion.wanted <= origin - Self.least && motion.wanted <= low + Self.least
        let pulls = grew || motion.wanted <= end - Self.least
        // Below this, a finger that was lifted slowly would push the text on.
        motion.release(reduceMotion ? 0 : speed / height, at: now, least: 130 / height) { [self] row, way in
            let there = CGFloat(text.place) + wheel.ahead
            let steps = (row - there) / wheel.stride
            return there + steps.rounded(way == 0 ? .toNearestOrAwayFromZero : way < 0 ? .down : .up) * wheel.stride
        }
        if speed > 0, (motion.phase == .coasting ? motion.goal : motion.meant ?? end) > end + 0.3 {
            (stays, guessed) = (false, false)
        } else if begins, pulls {
            (stays, guessed) = (true, goesOn == nil)
        }
        travelled = 0
        pull = 0
        released = now
    }

    /// A finger comes down while the text glides: it holds it.
    func hold(now: TimeInterval = CACurrentMediaTime()) {
        isStill = false
        motion.hold(at: now)
        wheel.anew()
        // What the finger went before is still to be given while the first answer
        // is on its way.
        if !wheel.waits { (hauled, given) = (0, 0) }
        landings = 0
        pulls = false
        low = motion.wanted
        guessed = false
        follows = nil
        released = nil
    }

    /// The finger drags it on. The wheel stays on the text where that one is not.
    func resume(at hit: GridProjection.Hit) {
        if motion.phase != .held { hold() }
        if text.area?.contains(Int(hit.cell.row)) != false { point = hit }
    }

    /// It was only a touch.
    func letGo(now: TimeInterval = CACurrentMediaTime()) {
        guard motion.phase == .held else { return }
        motion.release(0, at: now, least: 1)
        released = now
    }

    // MARK: What is marked in it

    /// Goes up where the text of before is no longer here: the rows of another one have its numbers.
    private(set) var texts = 0

    private func alight() {
        texts += 1
        text.alight(at: Int(motion.place.rounded()))
    }

    /// Which rows of the grid show the text now; all of them while that is not known.
    var band: Range<Int> { text.band == nil ? 0..<text.grid.count : text.face(at: place).band }
    /// Those that show it at all, once that is known.
    var rows: Range<Int>? { text.area }
    /// The scroll bar beside it is no part of it.
    var width: Int { Int(columns) - (text.hasBar ? 1 : 0) }

    /// What row `n` of the text says, where that was seen.
    func ink(_ n: Int) -> RowInk? {
        if text.band != nil { return text[n]?.ink }
        let row = n + text.place
        return text.grid.indices.contains(row) ? text.grid[row].ink : nil
    }

    /// Nothing moves any more, and the text stays all the same, for what is marked in it: as the
    /// program has it. False where that is nowhere near the rows that were seen.
    func rests(now: TimeInterval = CACurrentMediaTime()) -> Bool {
        guard text.leapt == nil else { return false }
        if motion.place != CGFloat(text.place) {
            motion = ReelMotion(view: view, at: CGFloat(text.place))
            motion.step(0, within: reach)
            motion.release(0, at: now, least: 1)
        }
        follows = nil
        return true
    }

    // MARK: The program

    /// The program wrote something.
    func outputChanged(now: TimeInterval = CACurrentMediaTime()) {
        guard fed != taken else { return }
        isDirty = true
        heard = now
        if grid.synchronized {
            says = true
        } else if says {
            take(now)
        }
    }

    /// The computer sent the screen of the same program anew: this phone had come behind
    /// what that draws, and some of it never comes. The text goes on under the finger as
    /// over any other frame, but how far the program went tells nothing of the wheel.
    func over(_ next: Screen, in place: Screen, now: TimeInterval = CACurrentMediaTime()) {
        guard grid === place else { return }
        before = fed &+ 1 &- next.fed
        grid = next
        if let comesAnew, now < comesAnew { self.comesAnew = nil } else { isAnew = true }
        outputChanged(now: now)
    }

    /// A frame of the program is whole, and another can follow in the same output.
    func frameEnded(now: TimeInterval = CACurrentMediaTime()) {
        says = true
        heard = now
        if !grid.synchronized { take(now) }
    }

    /// While the program draws a frame (mode 2026), the grid is not read: it has new
    /// rows above old ones. The rest can be late, from a busy computer or over a line
    /// that lost a part of it, and is waited for as long as nothing comes. Only a
    /// program that goes on for so long never ends a frame.
    private var isWhole: Bool {
        guard grid.synchronized else {
            unfinished = nil
            return true
        }
        let since = unfinished ?? heard
        unfinished = since
        return heard - since >= Self.frame
    }

    /// Whether the text has more rows below: Claude Code lays its “Jump to bottom”
    /// over the last one wherever it has. nil where that does not show.
    var goesOn: Bool? { claude && text.marked && !text.unsure ? text.over.last : nil }

    /// It comes there a moment after the text has left its end.
    private func atBottom(_ now: TimeInterval) -> Bool { goesOn == false && now - rose > wheel.moment }

    /// Whether a row is another one than it was `before`: not where only the scroll bar
    /// beside it went on.
    private func changes(_ row: ReelRow, _ before: ReelRow) -> Bool {
        row.bar == before.bar ? row.look != before.look : row.words != before.words
    }

    private func take(_ now: TimeInterval) {
        isDirty = false
        taken = fed
        // The next frame has its own time to become whole. One that never does is read on.
        if !grid.synchronized { unfinished = nil }
        let rows = painter.rows(of: grid)
        let skips = isAnew
        isAnew = false
        if isHalf {
            (isHalf, changed, text) = (false, true, ReelText(rows, leaps: claude))
            return
        }
        misses = misses || skips
        let differs = !(changed && trusted) && zip(rows, text.grid).contains { $0.row.look != $1.row.look }
        changed = changed || differs
        let way = (wheel.ahead != 0 ? wheel.ahead : CGFloat(wheel.turned)) < 0 ? -1 : 1
        let atBottom = atBottom(now)
        // New output has text go to newer rows where it ends: not where Claude Code
        // shows that there are more.
        let was = text.grid
        // What left since the text went on last is not answered yet, however long that is
        // ago: the line can have stood still. An answer can come still later, where much was
        // on its way before it.
        let asked = wheel.heeded(at: now, long: min(ReelWheel.long, now - wheel.moved))
        let late = asked ?? (claude ? wheel.heeded(at: now, long: ReelWheel.long) : nil)
        // Down it goes no further than it was asked to: where that leaves rows in sight that
        // were seen, and none of them is there, it went up by itself, and goes on that way.
        // Just after its place was found it is not known how much is on its way still.
        let below = CGFloat(text.place - text.reach.lowerBound) + view
        let isFresh = now - met < max(0.4, wheel.patience * 2.5)
        let slips = now - slipped < 0.3 || claude && late == -1 && !isFresh && -wheel.ahead < below * 0.5
        let leapt = slips ? 1 : late
        let ahead = abs(wheel.ahead)
        if let goesOn { wentOn = goesOn }
        let change = text.take(rows, direction: way, turned: wheel.asks(-way), asked: asks, leapt: leapt)
        switch change {
        case .none:
            // Its mark went on, and the text did not. A scroll bar that comes is no mark.
            if differs, asks, !trusted, !answered, zip(rows, was).contains(where: { changes($0.row, $1.row) }) {
                isMenu = true
            }
        case .moved(let rows):
            if rows > 0 {
                if rose < 0, begins || guessed, let last = text.area?.upperBound, was[last - 1].row.ground != 0 {
                    // “Jump to bottom” can have been there already: then it was not its end.
                    begins = false
                    if guessed { stays = false }
                }
                guessed = false
                rose = now
            }
            // New output where the text ends is no answer.
            let shows = goesOn != nil
            let bounced = motion.phase == .bouncing
            let grows = wheel.ended < 0 && (bounced || rows >= -2 && wheel.since(-1, now) > 0.3)
            if rows < 0, shows ? atBottom : grows {
                ownMoves += rows
            } else {
                if !answered, !claude || wheel.heeds(rows, at: now), let asked = wheel.asked {
                    wheel.allow(now - asked)
                }
                let can = wheel.since(rows < 0 ? -1 : 1, now) < ReelWheel.long
                let answers =
                    skips ? wheel.jumped(rows, at: now) || can : wheel.went(rows, at: now, known: shows)
                // The text of Claude Code goes some rows up by itself now and then. It is
                // not to be seen there.
                if claude, !answers, rows > 0 { slipped = now } else if rows < 0, isFresh { slipped = -.infinity }
                ownMoves = answers || claude && rows > 0 ? 0 : ownMoves + rows
                // It shows that the text had not ended there. Claude Code says so
                // itself, but as long as it never did, new output looks the same.
                if answers, !claude || text.marked || rows < -2 {
                    if rows < 0, text.place == text.reach.lowerBound { begins = false }
                    if guessed { (stays, guessed) = (false, false) }
                }
            }
            answered = true
            trusted = true
        case .leapt:
            // Its rows can tell that it went up by itself as it was called down.
            if leapt == -1, text.leapt == 1 { slipped = now }
            if rose < 0 || leapt == 1 || text.leapt == 1 { rose = now }
            // Where it went another way than it was asked to, that tells nothing of the wheel.
            wheel.leapt(at: now, known: late != nil && text.leapt == late && stayed)
            leaps += 1
            (answered, trusted, ownMoves) = (true, true, 0)
            // Not for the finger: it is what the program shows now. Claude Code goes nowhere so
            // far by itself but to its end.
            doubts = asked == nil
            if leapt == nil { alight() } else { begins = false }
        case .torn:
            wheel.forget()
            answered = true
            alight()
        }
        if text.isAnew, let band = text.band {
            // What is in sight stays.
            text.forget(below: Int((CGFloat(band.upperBound) - motion.place).rounded(.up)) - 1)
        }
        // It stood further up and is at its end now, as for a message from elsewhere: it went
        // all of the way there, whatever it was asked. Not where it was called there.
        let went = claude && wentOn && goesOn == false && !looksBack
        if went, text.leapt == 1 { text.turnRound() }
        if text.leapt == nil {
            if lost != nil { (met, ownMoves) = (now, 0) }
            (lost, strayed, looksBack) = (nil, nil, false)
        } else if lost == nil {
            // Notches that came together can have taken another program no further than they go.
            (lost, span) = (now, claude ? Self.leap : ahead + view)
            (climbed, peak, sounding) = (0, 0, .none)
            strayed = strayed ?? now
            (isAbove, step) = (false, 0)
            isNear = claude && (text.leapt == 1 ? late != 1 : wheel.since(-1, now) > max(0.5, wheel.patience * 2))
        } else {
            span = min(span * 1.5, CGFloat(lines) * 3)
            if case .moved(let rows) = change {
                climbed += CGFloat(rows)
                switch sounding {
                case .asked: sounding = rows < 0 ? .below : .none
                case .below where climbed >= peak: sounding = climbed == peak ? .top : .none
                default: break
                }
            } else if change == .leapt {
                (climbed, sounding) = (climbed + view, .none)
            }
            peak = max(peak, climbed)
        }
        if tall != nil { _ = learns() }
        if went { (isNear, isAbove, span) = (false, true, CGFloat(lines) * 3) }
        if text.leapt != nil, misses || looksBack { span = min(span, sight) }
    }

    /// The next frame of the display, `dt` after the last. False once the
    /// program's own screen can be shown in place of it.
    func frame(terminal: Terminal, dt: TimeInterval, now: TimeInterval = CACurrentMediaTime()) -> Bool {
        if isDirty, isWhole { take(now) }
        guard grid.tracksMouse else { return false }
        // A coast is not cut short by a program that is late once. Text that stands
        // where all of its rows are known can wait for it.
        let known = text.reach
        let stands =
            motion.phase == .landing && CGFloat(known.lowerBound) <= motion.goal
            && motion.goal <= CGFloat(known.upperBound)
        let shown = text.place
        let isSilent = isSilent(now)
        wheel.expire(
            at: now, after: motion.phase == .held ? 1 : stands ? nil : 2, silent: isSilent && heard < now - 0.3
        ) { way in
            way > 0 ? known.upperBound > shown + 1 : known.lowerBound < shown - 1
        }
        if let goesOn, goesOn || atBottom(now) { wheel.arrive(-1, !goesOn) }
        let before = motion.place
        motion.step(dt, within: reach)
        if motion.place != before { way = motion.place > before ? -1 : 1 }
        // Not every frame has a touch of its own.
        pull = pull + (CGFloat(dt > 0 ? travelled / dt : 0) - pull) * CGFloat(-expm1(-dt * 30))
        travelled = 0
        let end = CGFloat(text.place)
        if guessed, goesOn == true { (stays, guessed) = (false, false) }
        let isSeen = atBottom(now)
        let isThere = text.leapt == nil && (ends(-1) || isSeen)
        if isThere, motion.wanted < end - 0.3 {
            (stays, guessed) = (true, !isSeen && (guessed || !stays))
        } else if motion.phase == .held, pull > 0.5, !isThere || motion.wanted > end + 0.3 {
            stays = false
        }
        if let waits, now < waits {
            isStill = false
            return true
        }
        waits = nil
        guard drive(terminal, now) else { return false }
        // A late answer moves nothing that is shown where the program never gave one. Where
        // nothing at all was heard since it was asked, it can be on its way yet: a finger that
        // comes down meanwhile has this text to hold.
        isStill =
            motion.rests(within: 0.005) && (motion.goal == CGFloat(text.place) || text.band == nil)
            && (answered || trusted ? wheel.settled(at: now) && wheel.quiet(at: now) : !wheel.waits)
        // Its own screen is not shown in the middle of a frame: that has new rows above
        // old ones. The rest of one may never come.
        let isDrawn = isWhole || now - heard >= Self.frame
        if isStill, isDrawn, !(answered || trusted) || !self.isSilent(now) || sinceAsked(now) >= 2.5 { return false }
        if let band = text.band {
            // Some screens of rows on either side, and all that a taller one had: they are come
            // back over, and what a program shows after it leapt is found among them.
            let top = CGFloat(band.lowerBound) - motion.place
            let more = max(CGFloat(band.count) * 20, 600)
            text.keep(Int((top - more).rounded(.down)), Int((top + CGFloat(band.count) + more).rounded(.up)))
        }
        return true
    }

    /// Between which places its rows are known now.
    private var reach: ReelMotion.Ends {
        let known = text.reach
        return .init(
            older: CGFloat(known.upperBound), newer: CGFloat(known.lowerBound),
            view: CGFloat(text.band?.count ?? Int(lines)), first: ends(1), last: ends(-1))
    }

    /// Whether the text has no more rows that way. A program that did not scroll
    /// at all, as far as is known, has none on either side.
    private func ends(_ way: Int) -> Bool { wheel.ended == way || wheel.ended != 0 && !answered && !trusted }

    /// The program leapt over rows, as Claude Code does where a long message comes in
    /// sight. It comes back over them until those that it shows follow the known ones:
    /// so no row of the text is missing, and each stands where it belongs. One that
    /// turns whole pages does not get there.
    ///
    /// Where the text stays at its end, the program goes there from wherever it leapt.
    /// Until then nothing of what it shows on its way is seen.
    private func bringBack(_ terminal: Terminal, _ way: Int, _ now: TimeInterval) -> Bool {
        let back = stays ? -1 : -way
        // Those that were seen are above, and not found as far as they can be: then they are on
        // the other side.
        let climbs = back > 0 && !looksBack
        let farthest = isNear ? max(60, view * 2.5) : climbs && !isAbove ? 300 : .infinity
        let isFar = !stays && !looksBack && climbed * CGFloat(back) > farthest
        // As long as it goes, it is on its way: over a slow line that takes its time. Where
        // nothing came at all since it was asked, that can be the line, which stands still:
        // then it is no end, and more would only come together with the rest.
        let since = lost ?? now
        let stood = now - max(since, wheel.moved)
        let silent = isSilent(now) && stood < 6
        let isLong = now - (strayed ?? now) > 10
        let isOver = stood > max(1.5, wheel.latency * 6) && !silent || isLong
        if goesOn == true { doubts = false }
        if silent, heard < now - 1, !isOver { return true }
        if doubts, atBottom(now) {
            wheel.forget()
            alight()
            (lost, strayed) = (nil, nil)
            return true
        }
        let isEnd = back > 0 ? sounding == .top : atBottom(now)
        if isOver || isFar || isEnd || ends(back) && !silent || !claude && leaps > 2 {
            if claude, !looksBack, !stays, !isLong {
                // It is not on that side: then it is on the other one.
                text.turnRound()
                (lost, heard, looksBack, isAbove, sounding) = (now, now, true, false, .none)
                wheel.anew()
            } else {
                wheel.forget()
                alight()
                (lost, strayed, looksBack) = (nil, nil, false)
            }
            return true
        }
        if back > 0, silent, sounding == .none, stood > max(0.4, wheel.patience * 1.5) {
            sounding = .asked
            wheel.turn(-3, at: now)
            return send(-3, terminal)
        }
        // It can go too far: there its rows are known. Too little would take as long again.
        let need = CGFloat(back) * span - (now - heard > wheel.patience ? wheel.owed : wheel.ahead)
        guard need * CGFloat(back) > 0 else { return true }
        // Over an even line it passes them at worst once, and is found on its way back. Over
        // any other it goes one step at a time. From its end it only goes up: there it never
        // passes them, and a step is as long as they allow, in as many packets as that takes.
        let isEven = !isCareful && !looksBack
        if wheel.settled(at: now) {
            step = sight
        } else if !isEven, !isAbove || step < 1 {
            return true
        }
        let isGentle = climbs && isNear
        let sent = wheel.ahead
        let notches = wheel.notches(
            for: isAbove && !isEven ? CGFloat(back) * min(abs(need), step) : need, view: view, at: now,
            exactly: false, pace: isGentle ? .gentle : .full,
            sight: isEven && !isGentle && !isAbove ? .infinity : sight)
        step -= abs(wheel.ahead - sent)
        return notches == 0 || send(notches, terminal)
    }

    /// How far it can go at once without passing all of the known rows.
    private var sight: CGFloat { max(6, CGFloat(isAbove ? text.climb : text.sight) - 1) }

    /// Answers come late, and not all of them: what the program was asked for is only
    /// known to be done once it stands.
    private var isCareful: Bool { claude && (wheel.isSlow || misses) }

    private func sinceAsked(_ now: TimeInterval) -> TimeInterval { min(wheel.since(1, now), wheel.since(-1, now)) }

    /// Claude Code was asked for something since it was last heard.
    private func isSilent(_ now: TimeInterval) -> Bool { claude && sinceAsked(now) < now - heard }

    /// How many rows show the text at least. What Claude Code lays over the first and
    /// the last of them can come at any moment, and takes them away.
    private var view: CGFloat { CGFloat(text.area.map { $0.count - (wheel.grows ? 2 : 0) } ?? Int(lines)) }

    private func drive(_ terminal: Terminal, _ now: TimeInterval) -> Bool {
        if let way = text.leapt { return bringBack(terminal, way, now) }
        let there = CGFloat(text.place) + wheel.ahead
        var need: CGFloat = 0
        var exactly = false
        if !trusted, motion.phase == .held ? pulls : !answered {
            // A flick can be over before its first answer, or before a frame: it is
            // given as whole as any drag.
            let owed = hauled - given
            if isMenu {
                // It gets a notch for each row of the finger's.
                let notches = max(-ReelWheel.most, min(ReelWheel.most, Int(owed)))
                if notches != 0 {
                    wheel.turn(notches, at: now)
                    return send(notches, terminal)
                }
            } else if !wheel.waits, first && abs(owed) >= 0.22 || motion.phase == .held && abs(owed) >= 1 {
                // The first answer to a single notch tells how the program goes.
                need = owed < 0 ? -1 : 1
                wheel.anew()
            }
            if need == 0 {
                // It does not scroll, as far as is known.
                if motion.phase != .held, !wheel.waits { motion.land(on: origin) }
                return true
            }
        } else if motion.phase == .held, pulls {
            let gone = motion.wanted - origin
            guard abs(gone) >= Self.least || asks else { return true }
            // Where the finger rests, the program stays ahead that way.
            if abs(pull) > 0.5 || heading == 0 { heading = abs(pull) > 0.5 ? pull : gone }
            let sign: CGFloat = heading < 0 ? -1 : 1
            let lead = min(CGFloat(text.band?.count ?? 12) * 0.8, abs(pull) * (CGFloat(wheel.latency) + 0.08) + 2)
            need = motion.wanted + sign * lead - there
            // It is not called back for a finger that only rests.
            guard need * sign > 0 else { return true }
            // An end where only an answer was late is none.
            if wheel.ended == Int(sign), abs(pull) > 0.5, wheel.since(Int(sign), now) > 0.4 { wheel.anew() }
        } else if motion.phase == .held {
            // A finger that only holds the text finds the program where it is
            // shown, once it selects a word there.
            guard answered else { return true }
            need = motion.place.rounded() - there
            exactly = true
            if need == 0 || !wheel.settled(at: now) { return true }
        } else {
            // Where the program stood before it went on by itself.
            let short = (motion.goal - CGFloat(text.place - ownMoves)) * (ownMoves < 0 ? 1 : -1)
            // It is not given up as long as the program still comes nearer: with rows
            // that are known already the text is there long before it.
            let since = now - max(released ?? now, met)
            let tooLate = since > 4 && (since > 12 || wheel.stood(now) > max(1.5, wheel.patience * 2))
            if tooLate, goesOn == true { stays = false }
            // That the text ends here is certain only once those words had their time.
            let below = goesOn == true || atBottom(now) ? goesOn : nil
            // A coast to an end that is not in sight yet goes there as any other, but it
            // does not call the program back from rows that came there meanwhile.
            let runs = motion.phase == .coasting && (below ?? (motion.goal < there))
            let follows =
                ownMoves != 0 && short <= 3 && (goesOn != true || short >= -3) && !wheel.waits
                && !(claude && wheel.asks(1))
            if stays && !runs || follows {
                // The text goes on with it, as with new output at its end. Where
                // that is one row more, the program's own screen shows it at once,
                // and so it does if there is always another. Notches from before
                // the finger came there can still take the program away: the text
                // stays where it was seen to end.
                let end = CGFloat(below == false ? text.place : text.reach.lowerBound)
                motion.follow(end)
                if motion.phase == .coasting { return true }
                guard stays, below ?? (text.place > text.reach.lowerBound) else {
                    // It can be called back yet by what the finger did before. An
                    // end that does not go on is come back to as any other.
                    if ownMoves == 0 || wheel.since(1, now) < 0.6 { return true }
                    let since = self.follows ?? now
                    self.follows = since
                    return abs(motion.place - end) > 1.05 && now - since < 0.4
                }
                // It was called back, or its end went on faster than it came there.
                need = -CGFloat(lines)
            } else {
                // The way to the computer is too slow for all of it, or the program
                // does not come there, whatever it was asked.
                if tooLate { motion.land(on: there) }
                need = motion.goal - there
            }
            exactly = true
            // The last of the way goes one answer at a time. Where the program went too far, a
            // notch goes further than was thought: the next ones tell how far once it stood still.
            if need == 0 || wheel.waits(against: need) || abs(need) < 10 && !wheel.settled(at: now) { return true }
            if motion.phase != .coasting, need * CGFloat(wheel.turned) < 0, !wheel.knows { return true }
        }
        let lands = exactly && motion.phase != .held
        var pace = ReelWheel.Pace.even
        if claude, leaps > 0, !wheel.isProven {
            // A notch can go further than was thought: a few tell, once the program stands still.
            guard wheel.knows else { return true }
            pace = .few
        } else if claude {
            // Where the rows that lie between are known, no frame needs one of the last:
            // it is found by what it says. But once it went too far there, each has to
            // follow the last.
            let known = text.reach
            let far = need > 0 ? CGFloat(known.upperBound) - there : CGFloat(known.lowerBound) - there
            let sure = CGFloat(text.measured) - there
            if view >= 10, abs(need) >= view, far * need > 0, abs(far) >= view {
                (need, pace) = (need > 0 ? min(need, far) : max(need, far), wheel.misled > 0 ? .even : .full)
            } else if need > 0, sure >= ReelWheel.step {
                need = min(need, sure)
            } else if need > 0 {
                // Above what it ever showed it goes so little at once that it does not leap.
                pace = .gentle
            }
        }
        // Over rows that are known it goes one step at a time, where some of what it is asked
        // can come together.
        if exactly, pace == .full, isCareful, !wheel.settled(at: now) { return true }
        let notches = wheel.notches(for: need, view: view, at: now, exactly: exactly, pace: pace)
        if notches != 0 {
            let known = text.reach
            let far = (need > 0 ? CGFloat(known.upperBound) : CGFloat(known.lowerBound)) - there
            stayed = far * need > 0 && abs(far) >= abs(need)
        }
        if notches == 0 {
            // A coast runs into the end of the text by itself.
            let runs = motion.phase == .coasting && wheel.ended != 0
            if lands, !runs, wheel.settled(at: now), !wheel.rests(at: now, pace: pace) {
                let one = abs(need) >= 1 ? wheel.tries(need, at: now) : 0
                if one != 0 { return send(one, terminal) }
                motion.land(on: CGFloat(text.place))
            }
            return true
        }
        if exactly, !lands {
            landings += 1
            if landings > 6 { return true }
        }
        return send(notches, terminal)
    }

    private func send(_ notches: Int, _ terminal: Terminal) -> Bool {
        guard terminal.sendWheel(notches, on: grid, at: point) else { return false }
        if !trusted { (given, first) = (given + CGFloat(notches), false) }
        ownMoves = 0
        asks = true
        sent = terminal.inputGeneration
        return true
    }
}
