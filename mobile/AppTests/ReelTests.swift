import QuartzCore
import Testing
import UIKit

@testable import Moonship

/// The text that a finger moves over a program that scrolls by itself: what is
/// known of it, where it is shown, and what the wheel does for it.
@MainActor
struct ReelTests {
    private func rows(
        _ words: [String], ground: [Int: UInt64] = [:], middle: [Int: UInt64] = [:]
    ) -> [ReelText<Int>.Row] {
        words.enumerated().map { index, words in
            // The same number for the same words, 0 for none.
            let mark = words.utf8.reduce(words.isEmpty ? 0 : 7) { ($0 ^ UInt64($1)) &* 1_099_511_628_211 }
            return .init(
                row: .init(words: mark, look: mark, ground: ground[index] ?? 0, middle: middle[index] ?? 0),
                ink: index)
        }
    }

    private func words(_ words: [String]) -> [UInt64] { rows(words).map(\.row.words) }

    // MARK: Which rows moved

    @Test func scrollingAProgramLeavesThePromptAndStatusRowsInPlace() {
        let a = words(["Title", "First", "", "Second", "", "Third", "", "Fourth", "Status", "Input"])
        let b = words(["Title", "", "First", "", "Second", "", "Third", "", "Status", "Input"])
        #expect(RowTranslation.measure(a, b, direction: 1) == .init(rows: 1..<8, distance: 1, most: 1..<8))
        #expect(RowTranslation.measure(b, a, direction: -1) == .init(rows: 1..<8, distance: -1, most: 1..<8))
        // The answer to a notch from before the finger turned round.
        #expect(RowTranslation.measure(b, a, direction: 1)?.distance == -1)
        #expect(RowTranslation.measure(a, a, direction: -1) == nil)
        let menu = words(["Title", "First", "", "selected", "", "updated", "", "Fourth", "Status", "Input"])
        #expect(RowTranslation.measure(menu, a, direction: -1) == nil)
    }

    /// Lines of a change have a ground of their own, as what a program lays over
    /// its text has. That one stays while the text goes.
    @Test func aLineOfAChangeAtTheEdgeGoesWithTheTextAndWhatLiesOverItStays() throws {
        let document = (0..<40).map { "row \($0)" }
        let foot = ["", "prompt"]
        /// The rows from `top`, those of `changed` on a ground.
        func grid(_ top: Int, changed: Set<Int> = [], pill: Bool = false) -> [ReelText<Int>.Row] {
            var ground = [Int: UInt64]()
            for row in 0..<10 where changed.contains(top + row) { ground[row] = 5 }
            var text = Array(document[top..<(top + 10)])
            if pill {
                text[9] = "Jump to bottom"
                ground[9] = 9
            }
            return rows(text + foot, ground: ground)
        }
        let changed: Set = [20, 28]
        var text = ReelText(grid(21, changed: changed))
        #expect(text.take(grid(20, changed: changed), direction: 1) == .moved(1))
        #expect(text.area == 0..<10 && text.band == 0..<10)
        #expect(text.take(grid(19, changed: changed), direction: 1) == .moved(1))
        #expect(text.band == 0..<10 && text.place == 2)
        // It comes over a text that stands, and stays as that goes on.
        #expect(text.take(grid(19, changed: changed, pill: true), direction: 1) == .none)
        #expect(text.band == 0..<9)
        #expect(text.take(grid(17, changed: changed, pill: true), direction: 1) == .moved(2))
        #expect(text.band == 0..<9 && text.place == 4)
        // At the end it is gone, in the same frame as the text moves.
        #expect(text.take(grid(21, changed: changed), direction: -1) == .moved(-4))
        #expect(text.band == 0..<10 && text.place == 0)
        // Every row that was seen is known, and none of what lay over it.
        for row in -4..<10 {
            #expect(text[row]?.row.words == words([document[21 + row]])[0])
        }
        #expect(text.reach == 0...4)
    }

    /// A question can leave the text a few rows, of which one alone has words, or
    /// the line between two rows of a table stands twice.
    @Test func aFewRowsThatAreKnownToScrollAreToldByWhatTheyHave() {
        let table = words(["a", "──", "b", "──", "c", "──", "d", "──", "e"])
        func measure(_ from: Int, _ to: Int, count: Int = 4, known: Range<Int>? = 0..<4) -> Int? {
            RowTranslation.measure(
                Array(table[from..<(from + count)]), Array(table[to..<(to + count)]), direction: from > to ? 1 : -1,
                known: known)?.distance
        }
        #expect(measure(3, 2) == 1 && measure(2, 3) == -1 && measure(3, 2, known: nil) == 1)
        let one = [words(["x", "", "y", ""]), words(["", "x", "", "y"]), words(["", "", "x", ""])]
        #expect(RowTranslation.measure(one[0], one[1], direction: 1, known: 0..<4)?.distance == 1)
        #expect(RowTranslation.measure(one[1], one[2], direction: 1, known: 0..<4)?.distance == 1)
        #expect(RowTranslation.measure(one[1], one[2], direction: 1) == nil)
        // Its one word is another: nothing says that it moved.
        #expect(RowTranslation.measure(one[1], words(["", "", "z", ""]), direction: 1, known: 0..<4) == nil)
    }

    /// Twelve rows of a long text from there on, over a prompt.
    private func page(_ top: Int, _ prompt: String = "prompt") -> [ReelText<Int>.Row] {
        rows((0..<12).map { "row \($0 + top)" } + ["", prompt])
    }

    /// What Claude Code writes before the finger's first answer is there has its text go
    /// to newer rows. What the finger took hold of stays under it all the same.
    @Test func whatIsWrittenBeforeTheFirstAnswerIsKnownToBeText() {
        // A finger that only rests there asked for nothing: the text goes on.
        var rests = ReelText(page(20), leaps: true)
        #expect(rests.take(page(26), direction: 1) == .none && rests.band == nil)
        var text = ReelText(page(20), leaps: true)
        #expect(text.take(page(26), direction: 1, asked: true) == .moved(-6))
        #expect(text.place == -6 && text.band == 0..<12 && text.reach == -6...0)
        for row in 0..<12 { #expect(text[row]?.row.words == words(["row \(row + 20)"])[0]) }
        #expect(text.take(page(25), direction: 1) == .moved(1) && text.place == -5)
        // Of another program it is not known yet that it scrolls.
        var other = ReelText(page(20))
        #expect(other.take(page(26), direction: 1, asked: true) == .none && other.band == nil)
        // Some rows of a list below it are not the text.
        func list(_ first: Int) -> [ReelText<Int>.Row] {
            rows((0..<9).map { "row \($0)" } + (first..<(first + 4)).map { "to do \($0)" } + ["", "prompt"])
        }
        var few = ReelText(list(1), leaps: true)
        #expect(few.take(list(2), direction: 1, asked: true) == .none && few.band == nil)
    }

    /// The end of the text of Claude Code, whose last row tells how long it works: `up` rows
    /// from its end, where it lays its words over the first row and over the last. Below it
    /// stands what waits, if anything does.
    private func working(_ newest: Int, up: Int = 0, waits: Int = 0) -> [ReelText<Int>.Row] {
        let all = (0...newest).map { "row \($0)" } + ["", "works for \(newest)"]
        let view = 12 - waits
        var text = Array(all[(all.count - up - view)..<(all.count - up)])
        // A row of a change is under its words now and then.
        let under = up % 2 == 0 ? 3 : 0 as UInt64
        if up > 0 { (text[0], text[view - 1]) = ("a message", "Jump to bottom") }
        return rows(
            text + (0..<waits).map { "waits \($0)" } + ["", "prompt"],
            ground: up > 0 ? [0: 5, view - 1: 9 + under] : [:], middle: up > 0 ? [view - 1: 9] : [:])
    }

    /// Text that was written tells where most of it is, and not that its last rows are some
    /// of it. Taken for one that ends before them, it was at its end wherever it stood, and
    /// went back up as the finger let go.
    @Test func whereAWrittenTextEndsIsSeenOnceItGoesUp() {
        for rows in 1...3 {
            var text = ReelText(working(30), leaps: true)
            #expect(text.take(working(30 + rows), direction: 1, asked: true) == .moved(-rows))
            #expect(text.take(working(30 + rows, up: 3), direction: 1, asked: true) == .moved(3))
            #expect(text.area == 0..<12 && text.band == 1..<11 && text.over.last && text.marked && !text.unsure)
            #expect(text.reach == -rows...(3 - rows))
            // Its own drag, or the next one: it is known.
            text = text.again(working(30 + rows, up: 3))
            #expect(text.take(working(30 + rows, up: 7), direction: 1, asked: true) == .moved(4))
            #expect(text.area == 0..<12 && text.over.last)
            #expect(text.take(working(30 + rows), direction: -1, asked: true) == .moved(-7))
            #expect(text.area == 0..<12 && !text.over.last && text.place == -rows)
        }
    }

    /// A message that waits comes below the text while that is scrolled, and goes again. The
    /// text has fewer rows then, and more, and the word over its last one goes with that.
    @Test func theWordOverTheTextGoesWithItsLastRow() {
        var text = ReelText(working(30), leaps: true)
        #expect(text.take(working(30, up: 6), direction: 1, asked: true) == .moved(6) && text.marked)
        func stands(_ grid: [ReelText<Int>.Row], _ end: Int) {
            // The first row of the text stays where it is.
            #expect(text.take(grid, direction: 1, asked: true) == .none)
            #expect(text.area == 0..<end && text.over.last && !text.unsure && text.place == 6)
        }
        stands(working(30, up: 8, waits: 2), 10)
        #expect(text.take(working(30, up: 11, waits: 2), direction: 1, asked: true) == .moved(3))
        #expect(text.area == 0..<10 && text.over.last)
        #expect(text.take(working(30, up: 8, waits: 2), direction: -1, asked: true) == .moved(-3))
        stands(working(30, up: 6), 12)
        #expect(text.take(working(30, up: 9), direction: 1, asked: true) == .moved(3))
        #expect(text.area == 0..<12 && text.band == 1..<11 && text.over.last)
        for row in 21..<31 { #expect(text[row - 21]?.row.words == words(["row \(row)"])[0]) }
    }

    /// Claude Code leaps over what it had only guessed the height of. The rows seen
    /// before stay where they are until those of the program meet them again.
    @Test func aTextThatLeaptIsPutTogetherOnTheWayBack() {
        for way in [1, -1] {
            var text = ReelText(page(500))
            #expect(text.take(page(500 - 2 * way), direction: way) == .moved(2 * way))
            let (place, reach) = (text.place, text.reach)
            // None of the rows is one of those seen: how far it went cannot be told.
            #expect(text.take(page(500 - 80 * way), direction: way, leapt: way) == .leapt)
            #expect(text.leapt == way && text.band == 0..<12)
            // It goes on, and comes back a part of the way. Meanwhile it can leap again.
            #expect(text.take(page(500 - 83 * way), direction: way) == .moved(3 * way))
            #expect(text.take(page(500 - 70 * way), direction: -way, leapt: -way) == .leapt)
            #expect(text.leapt == way)
            var at = 70
            while text.leapt != nil, at > 0 {
                at -= 5
                #expect(text.take(page(500 - at * way), direction: -way) == .moved(-5 * way))
            }
            // As soon as enough of them are seen both are one text.
            #expect(at == 5, "\(at)")
            #expect(text.place == place + (at - 2) * way)
            #expect(text.reach.contains(reach.lowerBound) && text.reach.contains(reach.upperBound))
            for row in (500 - 70)...(500 + 70) where text[row - 500] != nil {
                #expect(text[row - 500]?.row.words == words(["row \(row)"])[0], "\(row)")
            }
        }
        // It lands among the rows that were seen: nothing is to be looked for.
        var text = ReelText(page(500))
        for top in stride(from: 495, through: 450, by: -5) { _ = text.take(page(top), direction: 1) }
        #expect(text.take(page(490), direction: -1, leapt: -1) == .moved(-40))
        #expect(text.leapt == nil && text.place == 10 && text.reach == 0...50)
        // Where it does not get back, the text goes on from what is there.
        #expect(text.take(page(100), direction: 1, leapt: 1) == .leapt)
        text.alight(at: 7)
        #expect(text.leapt == nil && text.place == 7 && text.reach == 7...7)
        #expect(text.take(page(98), direction: 1) == .moved(2))
        #expect(text.reach == 7...9)
    }

    /// Claude Code shows more of its text where its screen has more rows: with them it is known as
    /// if a finger had gone over it, and the program has measured it.
    @Test func aTallerScreenTellsTheRowsAbove() {
        /// Its screen at the end of the text, from that row on; the message that it belongs to
        /// lies over the first one.
        func tall(_ first: Int, blank: Int = 0) -> [ReelText<Int>.Row] {
            var words = (first..<512).map { "row \($0)" } + ["", "prompt"]
            words[0] = "the message"
            for row in 0..<blank { words[row] = "" }
            return rows(words, ground: blank > 0 ? [:] : [0: 5])
        }
        #expect(ReelText.fits(tall(100), page(500)))
        #expect(!ReelText.fits(tall(100), page(40)) && !ReelText.fits(page(500), page(500)))
        var text = ReelText(page(500), leaps: true)
        // Which rows are text is only known once they went.
        #expect(text.learn(tall(100)) == .later)
        #expect(text.take(page(498), direction: 1, asked: true) == .moved(2))
        #expect(text.reach == 0...2)
        #expect(text.learn(tall(100)) == .above(498 - 101))
        #expect(text.reach == 0...(500 - 101) && text.measured == 500 - 101)
        for row in 101..<512 { #expect(text[row - 500]?.row.words == words(["row \(row)"])[0], "\(row)") }
        #expect(text[100 - 500] == nil)
        // It is found among them wherever it goes, and all of them stay.
        text.keep(-700, 700)
        #expect(text.take(page(300), direction: 1, asked: true) == .moved(198))
        #expect(text.place == 200 && text.reach == 0...(500 - 101))
        // One that is still at it has drawn the last rows alone.
        text = ReelText(page(500), leaps: true)
        _ = text.take(page(498), direction: 1, asked: true)
        #expect(text.learn(tall(100, blank: 300)) == .above(498 - 400))
        // The text has gone on since, and its last rows say something else.
        text = ReelText(page(503), leaps: true)
        _ = text.take(page(501), direction: 1, asked: true)
        #expect(text.learn(tall(100)) == .above(501 - 101))
        // Another text, or another part of it.
        text = ReelText(page(700), leaps: true)
        _ = text.take(page(698), direction: 1, asked: true)
        #expect(text.learn(tall(100)) == .nothing && text.reach == 0...2)
        // A short one begins there: blank rows stand between its end and the foot.
        let short = rows((0..<30).map { "row \($0)" } + Array(repeating: "", count: 80) + ["", "prompt"])
        text = ReelText(page(18), leaps: true)
        _ = text.take(page(17), direction: 1, asked: true)
        #expect(text.learn(short) == .above(17) && text.reach == 0...18)
    }

    /// Rows that come again and again are no place that was seen.
    @Test func aTextIsOnlyFoundAgainWhereItsRowsTellOnePlace() {
        func table(_ top: Int) -> [ReelText<Int>.Row] {
            rows((0..<12).map { ["──", "a", "──", "b"][($0 + top) % 4] } + ["", "prompt"])
        }
        var text = ReelText(page(500))
        _ = text.take(page(498), direction: 1)
        #expect(text.take(table(0), direction: 1, leapt: 1) == .leapt)
        #expect(text.take(table(1), direction: 1) == .moved(-1) || text.leapt == 1)
        #expect(text.leapt == 1)
        // From there on its rows are looked for, and found by what they say.
        #expect(text.take(page(490), direction: -1, leapt: -1) == .leapt)
        #expect(text.take(page(493), direction: -1) == .moved(-3))
        #expect(text.leapt == nil && text.place == 7)
    }

    @Test func aTextThatTheRowsSeenDoNotLeadToBeginsAnew() {
        var text = ReelText(page(20))
        #expect(text.take(page(18), direction: 1) == .moved(2))
        // Another page, with another prompt.
        #expect(text.take(rows((0..<12).map { "other \($0)" } + ["", "question"]), direction: 1) == .torn)
        #expect(text.band == 0..<12 && text.leapt == nil)
        // The next drag knows the rows of this one as long as the grid says the same.
        let same = text.again(text.grid)
        #expect(same.place == text.place && same.reach == same.place...same.place)
        let other = text.again(rows((0..<12).map { "else \($0)" } + ["", "prompt"]))
        #expect(other.area == 0..<12 && other.reach == 0...0)
        #expect(text.again(rows((0..<12).map { "else \($0)" } + ["question", "yes"])).area == nil)
    }

    // MARK: Where it is shown

    private let known = ReelMotion.Ends(older: 90, newer: -90, view: 30)

    @Test func theTextIsWhereTheFingerHasItAndComesToRestOnARow() {
        for rate in [60.0, 120.0] {
            var motion = ReelMotion(view: 30)
            motion.step(1 / rate, within: known)
            for step in 1...40 {
                motion.drag(0.3)
                motion.step(1 / rate, within: known)
                #expect(abs(motion.place - 0.3 * CGFloat(step)) < 0.0001)
            }
            motion.drag(-0.4)
            motion.step(1 / rate, within: known)
            #expect(abs(motion.place - 11.6) < 0.0001)
            motion.release(0, at: 1, least: 7)
            #expect(motion.goal == 12)
            var ticks = 0
            while !motion.rests(within: 0.005), ticks < 100 {
                let before = motion.place
                motion.step(1 / rate, within: known)
                #expect(motion.place >= before)
                ticks += 1
            }
            #expect(Double(ticks) / rate < 0.4)
        }
    }

    @Test func aFlickRunsAsFarAtEitherRefreshRateAndASecondOneAddsUp() {
        func flick(_ speed: CGFloat, view: CGFloat = 30, rate: Double, then second: CGFloat? = nil) -> (CGFloat, Double)
        {
            var motion = ReelMotion(view: view)
            let ends = ReelMotion.Ends(older: 9000, newer: -9000, view: view)
            var time = 1.0
            motion.release(speed, at: time, least: 7)
            if let second {
                for _ in 0..<Int(0.2 * rate) { motion.step(1 / rate, within: ends) }
                time += 0.2
                motion.hold(at: time)
                motion.release(second, at: time + 0.05, least: 7)
            }
            while !motion.rests(within: 0.005), time < 20 {
                motion.step(1 / rate, within: ends)
                time += 1 / rate
            }
            return (motion.place, time - 1)
        }
        let (slow, fast) = (flick(100, rate: 60), flick(100, rate: 120))
        #expect(abs(slow.0 - 50) < 0.01 && abs(fast.0 - 50) < 0.01)
        #expect(abs(slow.1 - fast.1) < 0.1 && fast.1 < 3)
        #expect(abs(flick(-100, rate: 60).0 + 50) < 0.01)
        // It has less than half of its speed left as the second one comes.
        #expect(flick(100, rate: 60, then: 100).0 > 80)
        #expect(flick(100, rate: 60, then: -100).0 < 0)
        #expect(flick(3, rate: 60).0 == 0)
        // A question left five rows of the text: a short flick does not run to its
        // top, also where that is known only after it.
        #expect(abs(flick(500, view: 5, rate: 60).0 - 25) < 0.01)
        var motion = ReelMotion(view: 40)
        motion.release(500, at: 1, least: 7)
        #expect(motion.goal == 200)
        motion.step(1.0 / 60, within: .init(older: 9000, newer: -9000, view: 5))
        #expect(motion.goal == 25)
        #expect(flick(.infinity, rate: 60).0 == 0)
    }

    @Test func rowsThatComeLateAreMadeGoodWithoutALeap() {
        for sign: CGFloat in [1, -1] {
            for rate in [60.0, 120.0] {
                var motion = ReelMotion(view: 30)
                var (place, speed) = (CGFloat(0), CGFloat(0))
                for tick in 0..<Int(rate) {
                    let time = Double(tick) / rate
                    // The finger goes on; 12 rows come after a third of a second.
                    if time < 0.5 { motion.drag(sign * 20 / rate) }
                    let far: CGFloat = time < 0.33 ? 0 : 12
                    motion.step(
                        1 / rate, within: .init(older: sign > 0 ? far : 0, newer: sign > 0 ? 0 : -far, view: 30))
                    let now = (motion.place - place) * rate
                    // It never runs past the rows, nor back, and no frame leaps
                    // ahead of the one before.
                    #expect(now * sign >= -0.001)
                    #expect(abs(now - speed) / rate < 1)
                    #expect(motion.place * sign <= far + 0.001)
                    (place, speed) = (motion.place, now)
                }
                #expect(abs(place * sign - 10) < 0.05)
            }
        }
    }

    /// A finger has gone some way before that is a drag. The text does not leap.
    @Test func theFirstMoveOfADragIsMadeGoodOverAFewFrames() {
        for sign: CGFloat in [1, -1] {
            for rate in [60.0, 120.0] {
                var motion = ReelMotion(view: 30)
                motion.step(1 / rate, within: known)
                motion.begin(sign * 0.8, step: 0.2)
                var (place, most) = (CGFloat(0), CGFloat(0))
                for tick in 1...Int(rate / 4) {
                    motion.step(1 / rate, within: known)
                    #expect((motion.place - place) * sign >= 0)
                    most = max(most, abs(motion.place - place))
                    place = motion.place
                    if tick > 1 { motion.drag(sign * 0.2 * 60 / rate) }
                }
                #expect(most < 0.45, "\(most)")
                // By then it is under the finger.
                motion.step(1 / rate, within: known)
                #expect(abs(motion.place - motion.wanted) < 0.02, "\(motion.place), \(motion.wanted)")
            }
        }
        var owed = Owed()
        owed.add(9)
        var paid: CGFloat = 0
        for _ in 0..<40 { paid += owed.pay(1.0 / 60, least: 0.3) }
        #expect(owed.way == 0 && abs(paid - 9) < 0.001)
    }

    /// It gives no way beyond its end, from where it would come back by itself. That is
    /// what a program shows whose text goes on: rows that were seen, and gone again.
    @Test func theTextStandsAtItsEnd() {
        for isKnown in [true, false] {
            var motion = ReelMotion(view: 30)
            let ends = ReelMotion.Ends(older: 4, newer: 0, view: 30, first: isKnown)
            var place: CGFloat = 0
            func goes() {
                motion.step(1.0 / 60, within: ends)
                #expect(motion.place >= place && motion.place <= 4)
                place = motion.place
            }
            for _ in 0..<60 {
                motion.drag(0.5)
                goes()
            }
            #expect(place > 3.9)
            // A finger that turns round there takes it along at once.
            motion.drag(-0.5)
            motion.step(1.0 / 60, within: ends)
            #expect(abs(motion.place - place + 0.5) < 0.1)
            place = motion.place
            motion.release(40, at: 1, least: 7)
            for _ in 0..<90 { goes() }
            #expect(place == 4)
            #expect(motion.rests(within: 0.001) == isKnown)
        }
    }

    /// A flick that ran into what looked as the end goes on once there are more rows,
    /// and does not turn round there. So does one that has come to rest there.
    @Test(arguments: [30, 240]) func aFlickGoesOnWhereTheEndWasNone(frames: Int) {
        for sign: CGFloat in [1, -1] {
            func ends(_ far: CGFloat, _ last: Bool) -> ReelMotion.Ends {
                sign > 0
                    ? .init(older: far, newer: -90, view: 30, first: last)
                    : .init(older: 90, newer: -far, view: 30, last: last)
            }
            var motion = ReelMotion(view: 30)
            motion.release(sign * 80, at: 1, least: 7)
            #expect(motion.goal == sign * 40)
            for _ in 0..<frames {
                motion.step(1.0 / 60, within: ends(9, true))
                #expect(motion.place * sign <= 9)
            }
            #expect([.landing, .bouncing].contains(motion.phase) && motion.goal == sign * 9)
            var place = motion.place * sign
            for _ in 0..<240 {
                motion.step(1.0 / 60, within: ends(200, false))
                #expect(motion.place * sign >= place - 0.001)
                place = motion.place * sign
            }
            #expect(motion.place == sign * 40)
        }
    }

    /// A finger far beyond an end that is known flings the text away from there. One
    /// whose flick does not reach back to that end only lets go.
    @Test(arguments: [1, -1] as [CGFloat]) func aFlickLeadsAwayFromFarBeyondAKnownEnd(sign: CGFloat) {
        let ends =
            sign > 0
            ? ReelMotion.Ends(older: 90, newer: 0, view: 30, last: true)
            : ReelMotion.Ends(older: 0, newer: -90, view: 30, first: true)
        for (speed, goal) in [(100, 30), (60, 10), (30, 0)] as [(CGFloat, CGFloat)] {
            var motion = ReelMotion(view: 30)
            motion.step(0, within: ends)
            for _ in 0..<20 {
                motion.drag(-sign)
                motion.step(1.0 / 60, within: ends)
            }
            var place = motion.place * sign
            #expect(place == 0)
            motion.release(sign * speed, at: 1, least: 7)
            for _ in 0..<240 {
                motion.step(1.0 / 60, within: ends)
                #expect(motion.place * sign >= place - 0.001)
                place = motion.place * sign
            }
            #expect(motion.place == sign * goal, "\(speed) rows a second")
        }
    }

    /// The text goes on the way that it was flung, also where the program cannot go
    /// to every row.
    @Test func aFlickNeverRoundsBack() {
        for sign: CGFloat in [1, -1] {
            var motion = ReelMotion(view: 30)
            motion.step(1.0 / 60, within: known)
            motion.drag(sign * 7.4)
            motion.step(1.0 / 60, within: known)
            motion.release(sign * 8, at: 1, least: 7) { row, way in
                // Every tenth row only.
                (row / 10).rounded(way == 0 ? .toNearestOrAwayFromZero : way < 0 ? .down : .up) * 10
            }
            #expect(motion.goal == sign * 10)
        }
        var motion = ReelMotion(view: 30)
        motion.step(1.0 / 60, within: known)
        motion.drag(12)
        motion.step(1.0 / 60, within: known)
        motion.release(8, at: 1, least: 7) { row, way in
            (row / 10).rounded(way > 0 ? .up : .toNearestOrAwayFromZero) * 10
        }
        #expect(motion.goal == 20)
    }

    // MARK: The wheel

    /// Above what it ever drew Claude Code leaps where it is to go further than with one
    /// frame. Where all is known, or nothing has to be, it goes as fast as it can.
    @Test func claudeCodeGoesGentlyWhereItNeverWas() {
        func sent(_ pace: ReelWheel.Pace) -> (rows: CGFloat, packets: Int) {
            var wheel = ReelWheel(grows: true)
            _ = wheel.notches(for: 1, view: 30, at: 1, exactly: false)
            let heard = wheel.went(1, at: 1.02, known: true)
            #expect(heard)
            var (rows, packets) = (CGFloat(0), 0)
            for tick in 0..<30 {
                let time = 1.1 + Double(tick) / 60
                let before = wheel.ahead
                guard wheel.notches(for: 200, view: 30, at: time, exactly: false, pace: pace) > 0
                else { continue }
                (rows, packets) = (max(rows, wheel.ahead - before), packets + 1)
            }
            return (rows, packets)
        }
        #expect(sent(.gentle).rows <= ReelWheel.step)
        // It does not wait for an answer to go on: over a long way none would come in time.
        #expect(sent(.gentle).packets >= 9)
        #expect(sent(.full).rows > 30 && sent(.full).packets >= 9)
    }

    /// Notches that left a moment ago are no reason for what the program shows now.
    @Test func aLeapBelongsToTheNotchesThatCanBeAnswered() {
        var wheel = ReelWheel(grows: true)
        wheel.allow(0.2)
        #expect(wheel.heeded(at: 1) == nil)
        #expect(wheel.notches(for: 4, view: 30, at: 1, exactly: false, pace: .gentle) > 0)
        #expect(wheel.heeded(at: 1.1) == nil && wheel.heeded(at: 1.21) == 1)
        #expect(wheel.notches(for: -9, view: 30, at: 1.3, exactly: false) < 0)
        #expect(wheel.heeded(at: 1.35) == 1)
        // The last one up can come late, too. Once it cannot, it went down.
        #expect(wheel.heeded(at: 1.6) == 1 && wheel.heeded(at: 1.99) == -1)
        #expect(wheel.heeded(at: 9) == nil)
    }

    @Test func claudeCodeGetsItsNotchesApartAndOneMoreAfterATurn() {
        var wheel = ReelWheel(grows: true)
        #expect(wheel.notches(for: 0.6, view: 30, at: 1, exactly: false) == 2)
        #expect(wheel.ahead == 1)
        #expect(wheel.notches(for: 3, view: 30, at: 1.03, exactly: false) == 0)
        #expect(wheel.notches(for: 1, view: 30, at: 1.05, exactly: true) == 1)
        #expect(wheel.went(1, at: 1.06, known: true) == true)
        #expect(wheel.ahead == 1)
        #expect(wheel.went(1, at: 1.11, known: true) == true)
        #expect(!wheel.waits)
        // Closer notches go further: 1, 1, 1, 1, 2 and 2 rows.
        #expect(wheel.notches(for: 8, view: 30, at: 1.2, exactly: true) == 6)
        #expect(wheel.ahead == 8)
        // It goes there in two frames, and is still to go what the first left.
        #expect(wheel.went(6, at: 1.26, known: true) == true)
        #expect(wheel.waits && wheel.ahead == 2)
        #expect(wheel.went(2, at: 1.28, known: true) == true)
        #expect(!wheel.waits)
        #expect(wheel.notches(for: -1, view: 30, at: 1.4, exactly: true) == -2)
        // Without an answer it has no more rows that way, but it has on the other.
        wheel.expire(at: 2, after: 1)
        #expect(wheel.ended == -1 && !wheel.waits)
        #expect(wheel.notches(for: -1, view: 30, at: 2.1, exactly: true) == 0)
        #expect(wheel.notches(for: 1, view: 30, at: 2.2, exactly: true) == 2)
    }

    /// The way to the computer can hold notches up and bring them together: Claude
    /// Code then goes further for each, and its rows have to tell how far.
    @Test func noMoreNotchesAreOnTheirWayThanTheRowsInSightCanTell() {
        var wheel = ReelWheel(grows: true, stride: 1)
        var sent = 0
        for tick in 0..<40 { sent += wheel.notches(for: 90, view: 31, at: 1 + Double(tick) * 0.05, exactly: false) }
        #expect(sent > 7 && sent < 40)
        // A question leaves four rows of the text: they go one by one.
        var few = ReelWheel(grows: true, stride: 1)
        few.allow(0.01)
        #expect(few.notches(for: 9, view: 4, at: 1, exactly: false) == 2)
        #expect(few.notches(for: 8, view: 4, at: 1.05, exactly: false) == 0)
        #expect(few.went(1, at: 1.06, known: true) == true)
        // That one was held up: what is sent now would come close after it.
        #expect(few.notches(for: 8, view: 4, at: 1.07, exactly: false) == 0)
        #expect(few.notches(for: 8, view: 4, at: 1.11, exactly: false) == 1)
    }

    @Test func theWheelLearnsHowFarANotchGoes() {
        // Claude Code set to three times its own speed.
        var claude = ReelWheel(grows: true)
        #expect(claude.notches(for: 9, view: 30, at: 1, exactly: false) == 3)
        #expect(claude.went(4, at: 1.02, known: true) == true)
        #expect(claude.went(2, at: 1.03, known: true) == true)
        // All three of them close together could have gone as far at twice its speed.
        #expect(claude.stride == 2)
        claude.expire(at: 2, after: 1)
        #expect(claude.notches(for: 6, view: 30, at: 2.1, exactly: true) == 2)
        #expect(claude.went(4, at: 2.12, known: true) == true)
        #expect(claude.went(2, at: 2.13, known: true) == true)
        #expect(claude.stride == 3)
        claude.expire(at: 3, after: 1)
        #expect(claude.notches(for: 6, view: 30, at: 3.1, exactly: true) == 2)
        #expect(claude.ahead == 6)
        // Any other: three rows for each.
        var other = ReelWheel(grows: false)
        #expect(other.notches(for: 1, view: 30, at: 1, exactly: false) == 1)
        #expect(other.went(3, at: 1.02, known: false) == true)
        #expect(other.stride == 3)
        #expect(other.notches(for: 7, view: 30, at: 1.1, exactly: true) == 2)
    }

    /// Whether a program goes as far for each of many notches is learned, too, and
    /// that it goes less far only once it went on, and again no further: its text may
    /// have ended.
    @Test func theWheelLearnsWhetherManyNotchesGoFurther() {
        /// Four packets after each other, and so many rows for each of their notches.
        func scroll(_ wheel: inout ReelWheel, from start: Double, _ rows: Int) -> Double {
            var time = start
            for _ in 0..<4 {
                let sent = wheel.notches(for: 12, view: 30, at: time, exactly: false)
                if rows > 0 { _ = wheel.went(rows * sent, at: time + 0.02, known: false) }
                time += 0.05
            }
            wheel.expire(at: time + 1, after: nil)
            return time + 2
        }
        var pager = ReelWheel(grows: false)
        var time = scroll(&pager, from: 1, 1)
        #expect(pager.stride == 1 && pager.gain == .unknown)
        _ = scroll(&pager, from: time, 1)
        #expect(pager.stride == 1 && pager.gain == .even)
        // Three rows for each are known at once, and less than that the second time.
        var far = ReelWheel(grows: false)
        time = scroll(&far, from: 1, 3)
        #expect(far.stride == 3)
        time = scroll(&far, from: time, 1)
        #expect(far.stride == 3)
        _ = scroll(&far, from: time, 1)
        #expect(far.stride == 1)
        // It ran into the end of its text, stood there, and after a turn did so again.
        var ending = ReelWheel(grows: false)
        time = scroll(&ending, from: 1, 3)
        time = scroll(&ending, from: time, 1)
        time = scroll(&ending, from: time, 0)
        time = scroll(&ending, from: time, 1)
        #expect(ending.stride == 3)
        #expect(ending.notches(for: -3, view: 30, at: time, exactly: true) == -1)
        #expect(ending.went(-3, at: time + 0.02, known: false) == true)
        _ = scroll(&ending, from: time + 0.05, 1)
        #expect(ending.stride == 3)
        // Closer notches that go further and further, as Claude Code's do.
        var other = ReelWheel(grows: false)
        #expect(other.notches(for: 1, view: 30, at: 1, exactly: false) == 1)
        #expect(other.went(1, at: 1.02, known: false) == true)
        var sent = 0
        for tick in 1...4 { sent += other.notches(for: 12, view: 30, at: 1 + Double(tick) * 0.05, exactly: false) }
        #expect(sent > 4)
        #expect(other.went(sent * 3, at: 1.3, known: false) == true)
        #expect(other.gain == .grows)
    }

    /// The first notch after a turn only turns Claude Code round. Once the others are
    /// answered nothing is waited for, over a slow line either.
    @Test func aTurnThatIsAnsweredLeavesNothingToCome() {
        var wheel = ReelWheel(grows: true, stride: 1)
        wheel.allow(0.02)
        wheel.allow(0.3)
        #expect(wheel.isSlow)
        #expect(wheel.notches(for: 3, view: 31, at: 1, exactly: true) > 0)
        #expect(wheel.went(3, at: 1.3, known: true) == true)
        #expect(wheel.notches(for: -4, view: 31, at: 1.4, exactly: true) == -5)
        #expect(wheel.went(-4, at: 1.7, known: true) == true)
        #expect(wheel.ahead == 0)
        // Without a turn as many can go further, and the rest of it comes with the next
        // frame.
        #expect(wheel.notches(for: -6, view: 31, at: 1.8, exactly: true) == -5)
        #expect(wheel.went(-4, at: 2.1, known: true) == true)
        #expect(wheel.ahead == -2)
    }

    /// What the way to the computer held up is an answer all the same. Text that
    /// goes on long after the last notches is new output.
    @Test func aLateAnswerIsOneAndNewOutputIsNone() {
        var wheel = ReelWheel(grows: false, stride: 1)
        #expect(wheel.notches(for: -3, view: 30, at: 1, exactly: true) < 0)
        wheel.expire(at: 1.3, after: nil)
        #expect(!wheel.waits && !wheel.settled(at: 1.3) && wheel.ended == 0)
        #expect(wheel.went(-3, at: 1.35, known: false) == true)
        // It can still glide in the frame that comes next.
        #expect(!wheel.settled(at: 1.35) && wheel.settled(at: 1.4))
        #expect(wheel.went(-1, at: 3, known: false) == false)
        // Claude Code shows that it has more: then nothing else can move it.
        #expect(wheel.went(-1, at: 3, known: true) == true)
        // On a busy computer an answer can take seconds: it is one as long as notches
        // that way wait for theirs.
        var slow = ReelWheel(grows: false, stride: 1)
        #expect(slow.notches(for: -3, view: 30, at: 1, exactly: true) < 0)
        slow.expire(at: 1.3, after: nil)
        #expect(slow.went(-1, at: 2.9, known: false) == true)
        // An answer cannot come before the way there and back is gone.
        var far = ReelWheel(grows: true, stride: 1)
        far.allow(0.1)
        let first = far.notches(for: 9, view: 31, at: 1, exactly: false)
        #expect(first > 1 && far.notches(for: 9, view: 31, at: 1.05, exactly: false) > 0)
        let second = far.ahead
        #expect(far.went(20, at: 1.1, known: true) == true)
        #expect(far.waits && far.ahead < second)
    }

    /// A finger goes up, and down again before there is an answer. The program reads
    /// its notches in turn: what comes first is for the way up.
    @Test func answersBelongToTheNotchesInTheirTurn() {
        var wheel = ReelWheel(grows: true, stride: 1)
        wheel.allow(0.15)
        #expect(wheel.notches(for: 4, view: 30, at: 1, exactly: true) == 5)
        #expect(wheel.waits(against: -1) && !wheel.waits(against: 1))
        #expect(wheel.notches(for: -6, view: 30, at: 1.1, exactly: true) == -6)
        #expect(wheel.ahead == -2)
        // What it still has to go for the way up is no less for the way down.
        #expect(wheel.went(4, at: 1.16, known: true) == true)
        #expect(wheel.ahead == -6 && !wheel.waits(against: -1))
        #expect(wheel.went(-4, at: 1.26, known: true) == true)
        #expect(wheel.ahead == -2)
        #expect(wheel.went(-2, at: 1.27, known: true) == true)
        #expect(!wheel.waits && wheel.settled(at: 1.4))
    }

    /// A program that draws slowly still goes for many notches as the next one
    /// leaves. The rows for those do not tell how far it goes for this one.
    @Test func rowsForOthersDoNotTellHowFarANotchGoes() {
        var wheel = ReelWheel(grows: true, stride: 1)
        wheel.allow(0.15)
        #expect(wheel.notches(for: 16, view: 34, at: 1, exactly: true) == 9)
        wheel.expire(at: 1.5, after: 1)
        #expect(wheel.went(12, at: 1.53, known: true) == true)
        #expect(wheel.ahead == 4)
        #expect(wheel.notches(for: 1, view: 34, at: 1.54, exactly: true) == 1)
        #expect(wheel.went(4, at: 1.73, known: true) == true)
        #expect(wheel.went(1, at: 1.87, known: true) == true)
        #expect(wheel.stride == 1 && !wheel.waits)
    }

    /// It leapt, and is found again: what is left of that way comes with its next frames,
    /// and tells nothing of the notch that left meanwhile.
    @Test func whatIsLeftOfALeapTellsNothingOfTheNotchesAfterIt() {
        var wheel = ReelWheel(grows: true, stride: 1)
        wheel.allow(0.1)
        #expect(wheel.notches(for: -60, view: 34, at: 1, exactly: false, pace: .full) < -9)
        for frame in 1...13 { wheel.expire(at: 1 + Double(frame) / 60, after: nil) }
        #expect(wheel.jumped(-33, at: 1.22) == true)
        wheel.expire(at: 1.23, after: nil)
        #expect(!wheel.knows)
        #expect(wheel.notches(for: 1, view: 34, at: 1.25, exactly: true) == 2)
        #expect(wheel.went(-9, at: 1.27, known: true) && wheel.went(-3, at: 1.33, known: true))
        #expect(wheel.stride == 1)
        #expect(wheel.went(1, at: 1.36, known: true) && wheel.stride == 1)
        for frame in 0...30 { wheel.expire(at: 1.38 + Double(frame) / 60, after: nil) }
        #expect(wheel.knows && wheel.settled(at: 1.9))
    }

    /// Notches that got lost do not take the answers to later ones, and leave the
    /// room to those. A few that would only take the last of it wait for an answer.
    @Test func notchesThatWereNeverAnsweredHoldNothingUp() {
        var wheel = ReelWheel(grows: true, stride: 1)
        wheel.allow(0.05)
        #expect(wheel.notches(for: 3, view: 30, at: 1, exactly: true) == 4)
        #expect(wheel.went(3, at: 1.06, known: true) == true)
        #expect(wheel.notches(for: 3, view: 30, at: 1.2, exactly: true) == 3)
        wheel.expire(at: 1.7, after: nil)
        #expect(wheel.notches(for: 3, view: 30, at: 1.7, exactly: true) == 3)
        #expect(wheel.went(3, at: 1.76, known: true) == true)
        #expect(!wheel.waits && wheel.ahead == 0)
        var low = ReelWheel(grows: true, stride: 1)
        low.allow(0.05)
        #expect(low.notches(for: 20, view: 12, at: 1, exactly: false) == 5)
        low.expire(at: 1.5, after: nil)
        #expect(low.notches(for: 20, view: 12, at: 1.5, exactly: false) == 4)
        var far = ReelWheel(grows: true, stride: 1)
        far.allow(0.2)
        #expect(far.notches(for: 60, view: 20, at: 1, exactly: false) == 7)
        #expect(far.notches(for: 60, view: 20, at: 1.05, exactly: false) == 0)
    }

    /// A program that is behind goes a part of its way with each frame. What waits
    /// behind that is not lost: taken for that it would be sent again, and the program
    /// go too far.
    @Test func whatASlowProgramDidNotComeToYetIsNotLost() {
        var wheel = ReelWheel(grows: false)
        let first = wheel.notches(for: 3, view: 33, at: 1, exactly: true)
        #expect(wheel.went(first, at: 1.012, known: true) == true && !wheel.waits)
        var asked = 0
        for tenth in 0..<9 { asked += wheel.notches(for: 2, view: 33, at: 2 + Double(tenth) * 0.1, exactly: true) }
        #expect(asked == 12)
        var time = 2.6
        for frame in 1...asked {
            #expect(wheel.went(1, at: time, known: true) == true)
            #expect(wheel.ahead == CGFloat(asked - frame), "after \(frame) frames")
            // It stands for as long before it draws the next.
            for _ in 1...5 {
                time += 0.1
                wheel.expire(at: time, after: 2) { _ in true }
            }
            time += 0.1
        }
    }

    /// Sent again too soon, notches have a slow program go too far. Text that stands
    /// where it ends gives them more time than one that goes.
    @Test func textThatStandsGivesItsNotchesTime() {
        var stands = ReelWheel(grows: true, stride: 1)
        stands.allow(0.05)
        #expect(stands.notches(for: 3, view: 30, at: 1, exactly: true) == 4)
        #expect(stands.went(3, at: 1.06, known: true) == true)
        #expect(stands.notches(for: 3, view: 30, at: 1.2, exactly: true) == 3)
        var goes = stands
        stands.expire(at: 2.6, after: nil) { _ in true }
        #expect(stands.ahead == 3)
        stands.expire(at: 2.8, after: nil) { _ in true }
        #expect(stands.ahead == 0)
        goes.expire(at: 1.9, after: 2) { _ in true }
        #expect(goes.ahead == 3)
        goes.expire(at: 2.1, after: 2) { _ in true }
        #expect(goes.ahead == 0)
    }

    /// A program that draws slowly answers late. Where rows were seen before, an end
    /// is not taken for granted because of that, and no more notches go there.
    @Test func aSlowProgramHasNoEndWhereRowsWereSeen() {
        var wheel = ReelWheel(grows: true, stride: 1)
        wheel.allow(0.02)
        #expect(wheel.notches(for: -3, view: 30, at: 1, exactly: true) == -4)
        wheel.expire(at: 1.3, after: 1) { _ in true }
        #expect(wheel.waits && wheel.ended == 0 && wheel.ahead == -3)
        wheel.expire(at: 1.9, after: 1) { _ in true }
        #expect(!wheel.waits && wheel.ended == 0)
        // Its answer comes yet, and is one.
        #expect(!wheel.settled(at: 1.35))
        #expect(wheel.went(-3, at: 2, known: true) == true)
        #expect(!wheel.waits && wheel.patience > 1)
        // Nobody asks a program for ever that does not go there.
        var last = ReelWheel(grows: true, stride: 1)
        var (time, asked) = (1.0, 0)
        while last.ended == 0, time < 9 {
            asked += last.notches(for: -3, view: 30, at: time, exactly: true) == 0 ? 0 : 1
            time += 0.05
            last.expire(at: time, after: 1) { _ in true }
        }
        #expect(last.ended == -1 && asked < 8 && time < 2.1, "\(asked), \(time)")
    }

    /// Claude Code lays its words over the text a moment after that stands, which
    /// can be too late for the drag before.
    @Test func whatIsLaidOverTheTextBetweenTwoDragsIsNoneOfIt() {
        let document = (0..<40).map { "row \($0)" }
        func grid(_ top: Int, laid: Bool) -> [ReelText<Int>.Row] {
            var text = Array(document[top..<(top + 10)])
            guard laid else { return rows(text + ["", "prompt"]) }
            (text[0], text[9]) = ("my message", "Jump to bottom")
            return rows(text + ["", "prompt"], ground: [0: 7, 9: 9])
        }
        var text = ReelText(grid(20, laid: false))
        #expect(text.take(grid(18, laid: false), direction: 1) == .moved(2))
        #expect(!text.marked)
        var next = text.again(grid(18, laid: true))
        #expect(next.band == 1..<9 && next.marked && next.over.last)
        // The two that lie over it have nowhere else to go.
        #expect(text.reach == 0...2 && next.reach == 0...2)
        #expect(next.take(grid(15, laid: true), direction: 1) == .moved(3))
        for row in -4..<10 { #expect(next[row]?.row.words == words([document[20 + row]])[0]) }
    }

    /// A line of a change has a ground, too: at the foot of the text it is no word
    /// that Claude Code lays there.
    @Test func aLineOfAChangeAtTheFootOfTheTextIsNotTakenForAWordOverIt() {
        let document = (0..<40).map { "row \($0)" }
        func grid(_ top: Int) -> [ReelText<Int>.Row] {
            var ground = [Int: UInt64]()
            for row in 0..<10 where (28...33).contains(top + row) { ground[row] = 5 }
            return rows(Array(document[top..<(top + 10)]) + ["", "prompt"], ground: ground)
        }
        for way in [1, -1] {
            var text = ReelText(grid(20))
            for step in 1...6 {
                #expect(text.take(grid(20 - way * step), direction: way) == .moved(way))
                #expect(!text.marked && text.band == 0..<10)
            }
        }
    }

    /// A text of Claude Code over its input, `up` rows from its end. What it lays over the
    /// last row by itself is known by its own words, which end with an arrow.
    private func shown(
        _ text: [String], view: Int = 35, up: Int = 0, over list: [String] = []
    ) -> [ReelText<Int>.Row] {
        let top = text.count - view - up
        var part = Array(text[top..<(top + view)])
        var ground = [Int: UInt64]()
        for (row, words) in part.enumerated() {
            ground[row] = words.hasPrefix("❯") ? 5 : words.hasPrefix("+") ? 6 : words.hasPrefix("-") ? 7 : nil
        }
        if up > 0 {
            part[view - 1] = part[view - 1].prefix(5) + " Jump to bottom (ctrl+end) ↓ "
            ground[view - 1] = ground[view - 1] ?? 9
        }
        let input = ["", "────", "❯", "────", "manual mode"]
        var grid = rows(part + list + input, ground: ground, middle: up > 0 ? [view - 1: 5] : [:])
        grid[view - 1].row.points = up > 0
        return grid
    }

    /// As a command ends or a message is taken up, Claude Code lays the last rows of its text
    /// anew, also in the frame that goes on for a notch: the text above goes, and what comes
    /// after it stands. That was taken for no text at all, and nothing moved for half a minute.
    @Test func theTextGoesOnWhereItsLastRowsAreLaidAnew() {
        let answer = (0..<60).map { $0 % 6 == 5 ? "" : "row \($0)" }
        let list = ["", "* Puzzling…", "  ◻ one", "  ◻ two"]
        let runs = answer + ["Counting", "  ⎿  $ seq", "", "❯ more", "  ⎿  Queued"] + list
        let ran = answer + ["Ran 1 shell command", "", "❯ more"] + list
        var text = ReelText(shown(runs), leaps: true)
        #expect(text.take(shown(ran), direction: 1) == .moved(2))
        #expect(text.leapt == nil && text.band?.lowerBound == 0)
        #expect(text.take(shown(ran, up: 3), direction: 1) == .moved(3))
        #expect(text.place == 5 && text.band == 0..<34)
        #expect(text.take(shown(ran, up: 12), direction: 1) == .moved(9))
        #expect(text.take(shown(ran, up: 1), direction: -1) == .moved(-11))
        // Its end is known by the words that are gone.
        #expect(text.over.last && text.band == 0..<34)
        #expect(text.take(shown(ran), direction: -1) == .moved(-1))
        #expect(!text.over.last && text.band == 0..<35 && text.place == 2)
        for row in 0..<35 { #expect(text[row - 2]?.row.words == shown(ran)[row].row.words, "\(row)") }
    }

    /// A list of steps under the text goes, and the text gets its rows: the words over the
    /// last one stand further down then, over a line of a change, too. Of the text no more
    /// than a few rows were shown there.
    @Test func theTextGetsTheRowsOfAListThatGoes() {
        let change = (0..<14).map { ($0 % 3 == 2 ? "+ line " : "- line ") + "\($0)" }
        let text = (0..<80).map { $0 % 6 == 5 ? "" : "row \($0)" } + change + (80..<99).map { "row \($0)" }
        let list = ["", "2/2 tasks done", "  ✔ one", "  ✔ two"]
        // The words lie over a line that was taken out.
        let with = shown(text, view: 31, up: 20, over: list)
        var reel = ReelText(shown(text, view: 31, up: 18, over: list), leaps: true)
        #expect(reel.take(with, direction: 1) == .moved(2))
        #expect(reel.band == 0..<30)
        let without = shown(text, up: 16)
        #expect(without.count == with.count && reel.take(without, direction: 1) == .none)
        #expect(reel.band == 0..<34 && reel.place == 2)
        #expect(reel.take(shown(text, up: 25), direction: 1) == .moved(9))
        #expect(reel.take(shown(text, up: 29), direction: 1) == .moved(4))
        #expect(reel.band == 0..<34 && reel.place == 15)
        // It comes back, and takes them again.
        #expect(reel.take(shown(text, view: 31, up: 33, over: list), direction: 1) == .none)
        #expect(reel.band == 0..<30 && reel.leapt == nil)
        #expect(reel.take(shown(text, view: 31, up: 38, over: list), direction: 1) == .moved(5))
        #expect(reel.place == 20)
    }

    /// The program went almost as far as it shows rows. The few that are left at an edge tell
    /// how far, or at least which way, whatever it was asked for.
    @Test func theFewRowsLeftAtAnEdgeTellWhichWayTheTextWent() {
        let text = (0..<200).map { $0 % 6 == 5 ? "" : "row \($0)" }
        for way in [1, -1] {
            var far = ReelText(shown(text, up: 60), leaps: true)
            #expect(far.take(shown(text, up: 60 + 2 * way), direction: way) == .moved(2 * way))
            var near = far
            #expect(near.take(shown(text, up: 60 + 28 * way), direction: -way, leapt: -way) == .moved(26 * way))
            #expect(near.leapt == nil && near.place == 28 * way)
            #expect(far.take(shown(text, up: 60 + 32 * way), direction: -way, leapt: -way) == .leapt)
            #expect(far.leapt == way)
        }
    }

    /// A message in the text has the very ground of the words that Claude Code lays
    /// over it. What is known of the row tells the one from the other.
    @Test func theWordOverTheTextIsToldFromAMessageUnderIt() {
        let document = (0..<60).map { [20, 21, 40, 41].contains($0) ? "message \($0)" : "row \($0)" }
        func grid(_ top: Int, laid: Bool = true) -> [ReelText<Int>.Row] {
            var text = Array(document[top..<(top + 10)])
            var ground = [Int: UInt64]()
            for row in 0..<10 where text[row].hasPrefix("message") { ground[row] = 5 }
            if laid {
                if let asked = [40, 20].first(where: { $0 < top }) { (text[0], ground[0]) = ("message \(asked)", 5) }
                text[9] = text[9].prefix(2) + " Jump to bottom"
                ground[9] = ground[9] ?? 9
            }
            return rows(text + ["", "prompt"], ground: ground)
        }
        var text = ReelText(grid(50, laid: false))
        #expect(text.take(grid(49, laid: false), direction: 1) == .moved(1))
        #expect(!text.marked && text.band == 0..<10)
        #expect(text.take(grid(49), direction: 1) == .none)
        for (top, way) in (5..<49).reversed().map({ ($0, 1) }) + (6..<50).map({ ($0, -1) }) {
            #expect(text.take(grid(top), direction: way) == .moved(way))
            #expect(text.marked && text.over.last && !text.unsure && text.band?.upperBound == 9, "\(top)")
        }
        // At the end it is gone.
        #expect(text.take(grid(50, laid: false), direction: -1) == .moved(-1))
        #expect(text.band == 0..<10 && !text.over.last && !text.unsure)
        for row in -45..<10 { #expect(text[row]?.row.words == words([document[50 + row]])[0]) }

        // Rows that were never seen come from below: of a message it cannot be told
        // whether the word still lies over it.
        text = ReelText(grid(25))
        for top in 26..<40 {
            #expect(text.take(grid(top), direction: -1) == .moved(-1))
            #expect(text.over.last && text.marked && text.unsure == (31...32).contains(top), "\(top)")
        }
    }

    /// The line between the rows of a table can stand where it stood though the
    /// text went on: it goes with it all the same.
    @Test func theLinesOfATableAreRowsOfTheText() {
        let table = ["a", "──", "b", "──", "c", "──", "d", "──", "e", "──", "f"]
        let before = words(["title"] + table[2..<9] + ["", "prompt"])
        let after = words(["title"] + table[0..<7] + ["", "prompt"])
        let moved = RowTranslation.measure(before, after, direction: 1)
        #expect(moved?.distance == 2 && moved?.rows == 1..<8)
        // An answer from before the finger turned goes the other way.
        #expect(RowTranslation.measure(after, before, direction: 1)?.distance == -2)
    }

    // MARK: The surface

    /// Every pixel of the layers, as the display gets them.
    private func pixels(_ size: CGSize, _ scale: CGFloat, _ draw: (CGContext) -> Void) throws -> [UInt8] {
        let (width, height) = (Int(size.width * scale), Int(size.height * scale))
        var bytes = [UInt8](repeating: 0, count: width * height * 4)
        let space = try #require(CGColorSpace(name: CGColorSpace.sRGB))
        try bytes.withUnsafeMutableBytes { buffer in
            let context = try #require(
                CGContext(
                    data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                    space: space,
                    bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue))
            context.translateBy(x: 0, y: CGFloat(height))
            context.scaleBy(x: scale, y: -scale)
            draw(context)
        }
        return bytes
    }

    private static func written(_ lines: Range<Int>) -> Data {
        let rows = lines.map { n in
            "\u{1B}[\(n - lines.lowerBound + 1);1H"
                + [
                    "\u{1B}[1mTitle \(n)\u{1B}[0m and \u{1B}[4munderlined\u{1B}[0m ğüşıöç",
                    "\u{1B}[48;2;20;60;30m+ let added = \(n)      \u{1B}[0m",
                    "┌──────┬─────┐ \u{1B}[7mreversed\u{1B}[0m",
                    "│ \u{1B}[31mred\u{1B}[0m  │ \u{1B}[3m\(n)\u{1B}[0m",
                    "",
                    "日本語 🙂 \u{1B}[9mgone\u{1B}[0m \(n)",
                ][n % 6] + "\u{1B}[K"
        }
        return Data(("\u{1B}[0m" + rows.joined()).utf8)
    }

    /// What glides is what the program's own screen shows, and at rest, when that
    /// comes back in its place, no pixel of it changes.
    @Test(arguments: [2.0, 3.0] as [CGFloat])
    func theRowsLookAsTheWholeScreenDoes(scale: CGFloat) throws {
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: scale)
        let (columns, count) = (30, 12)
        let size = CGSize(width: CGFloat(columns) * painter.cell.width, height: CGFloat(count) * painter.cell.height)
        let area = CGRect(x: 8, y: 4, width: size.width.rounded(.up), height: size.height)
        let all = Screen(UInt16(columns), UInt16(count + 1))
        all.feed(Self.written(100..<(101 + count)))
        let lines = painter.rows(of: all)
        let (surface, pictures) = (ReelSurface(), RowPictures())
        let view = UIView(frame: CGRect(x: 0, y: 0, width: area.maxX + 8, height: area.maxY + 4))
        view.backgroundColor = .black
        func shown(_ shift: CGFloat, band: Range<Int>, bar: CGFloat? = nil) throws -> [UInt8] {
            pictures.begin(painter, scale: scale, ratio: 1)
            surface.show(
                on: view, area: area, scale: scale, row: painter.cell.height,
                background: painter.ground(reversed: false),
                rows: count, band: band, shift: shift, bar: bar, grid: { pictures.picture(lines[$0]) },
                text: { lines.indices.contains($0) ? pictures.picture(lines[$0]) : nil })
            return try pixels(area.size, scale) { context in
                context.translateBy(x: -area.minX, y: -area.minY)
                view.layer.render(in: context)
            }
        }
        /// The program's own screen, its rows from the first or the second.
        func own(_ first: Int) throws -> [UInt8] {
            let screen = Screen(UInt16(columns), UInt16(count))
            screen.feed(Self.written((100 + first)..<(100 + first + count)))
            return try pixels(area.size, scale) { context in
                UIGraphicsPushContext(context)
                _ = painter.draw(
                    screen, in: CGRect(origin: .zero, size: area.size), using: context, match: nil,
                    cursor: false, scale: scale)
                UIGraphicsPopContext()
            }
        }
        let still = try own(0)
        #expect(try shown(0, band: 0..<count) == still)
        #expect(try shown(0, band: 2..<9) == still)
        #expect(try shown(0, band: 0..<0) == still)
        // A row further, all of it moved.
        #expect(try shown(-painter.cell.height, band: 0..<count) == own(1))
        // Part of a row: the same lines of it, by whole pixels.
        let part = CGFloat(5) / scale
        let moved = try shown(-part, band: 0..<count)
        let line = Int(area.width * scale) * 4
        let height = Int(area.height * scale)
        #expect(moved[..<(line * (height - 5))].elementsEqual(still[(line * 5)...]))
        // What stands beside the text stays where it is.
        let beside = try shown(-part, band: 3..<9)
        let tall = Int(painter.cell.height * scale)
        #expect(beside[..<(line * tall * 3)].elementsEqual(still[..<(line * tall * 3)]))
        #expect(beside[(line * tall * 9)...].elementsEqual(still[(line * tall * 9)...]))
        // A scroll bar in the last column, too, and comes back with the rest of its row.
        let last = CGFloat(columns - 1) * painter.cell.width
        let split = Int((last * scale).rounded()) * 4
        let barred = try shown(-part, band: 3..<9, bar: last)
        for start in stride(from: 0, to: line * height, by: line) {
            let text = start..<(start + split)
            let bar = (start + split)..<(start + line)
            #expect(barred[text].elementsEqual(beside[text]) && barred[bar].elementsEqual(still[bar]))
        }
        #expect(barred != beside)
        #expect(try shown(-part, band: 3..<9) == beside)
        surface.clear()
        #expect(!surface.shows && view.layer.sublayers?.isEmpty != false)
    }

    /// A scroll bar at the right edge comes and goes, and has a way of its own: what a
    /// row says does not tell of it, and how it looks does.
    @Test func aScrollBarIsNoWordOfItsRow() {
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: 2)
        func rows(_ bars: [String], at column: Int = 30) -> [ReelRow] {
            let screen = Screen(30, UInt16(bars.count))
            for (row, bar) in bars.enumerated() {
                let words = row % 2 == 0 ? "  some words" : ""
                screen.feed(Data("\u{1B}[\(row + 1);1H\(words)\u{1B}[\(column)G\(bar)".utf8))
            }
            return painter.rows(of: screen).map(\.row)
        }
        let bars = ["│", "┃", "\u{1B}[90m│\u{1B}[0m", "█", "▐", "|", "░", "▲", "▼"]
        for bar in bars {
            let (bare, barred) = (rows(["", ""]), rows([bar, bar]))
            for (bare, barred) in zip(bare, barred) {
                #expect(bare.bar == 0 && barred.bar != 0, "\(bar)")
                #expect(bare.words == barred.words && bare.look != barred.look, "\(bar)")
            }
        }
        #expect(Set(rows(["│", "", "┃"]).map(\.bar)).count == 3)
        // Words are words there, and a line further to the left is one of them.
        for (word, column) in [("s", 30), ("─", 30), ("│", 29), ("┃", 12)] {
            let row = rows([word], at: column)[0]
            #expect(row.bar == 0 && row.words != rows([""])[0].words, "\(word) at \(column)")
        }
    }

    @Test func wordsOverTheMiddleOfARowAreKnownByTheirColorWhateverIsUnderThem() {
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: 2)
        func middle(_ row: String) -> UInt64 {
            let screen = Screen(40, 2)
            screen.feed(Data("\(row)\u{1B}[0m\u{1B}[2;1Hthe next".utf8))
            return painter.rows(of: screen)[0].row.middle
        }
        func color(_ red: Int) -> String { "\u{1B}[48;2;\(red);50;50m" }
        let word = middle("some words \(color(50)) Jump to bottom ↓ ")
        #expect(word != 0)
        // It says something else, and lies over a row of a change, over a message, over nothing.
        #expect(middle("\u{1B}[7G\(color(50)) 12 new messages (click) ↓ ") == word)
        #expect(middle("\(color(9)) 12 + was \(color(50)) Jump to bottom ↓ \(color(9))  bytes") == word)
        #expect(middle("\(color(55))❯ a message\(color(50)) Jump to bottom ↓ \(color(55))\u{1B}[K") == word)
        #expect(middle("\(color(51))❯ a message\(color(52)) Jump to bottom ↓ \(color(51))\u{1B}[K") != word)
        // The message has their color: there the arrow tells.
        #expect(middle("\(color(50))❯ a message Jump to bottom ↓ of more\u{1B}[K") == word)
        // Words of the text have none.
        #expect(middle("some words, ↓ 112 tokens and more of them") == 0)
        #expect(middle("\(color(50))❯ a message of so many words\u{1B}[K") == 0)
        #expect(middle("\(color(50)) tag \u{1B}[0m some words of the text") == 0)
        #expect(middle("") == 0)
    }

    /// Claude Code’s own words over its last row end with an arrow, and their ground ends right
    /// behind it. By that they are known whatever lies under them, a message of the same ground
    /// aside: there it goes on.
    @Test func theWordsThatClaudeCodeLaysOverARowAreKnownByThemselves() {
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: 2)
        func points(_ row: String) -> Bool {
            let screen = Screen(40, 2)
            screen.feed(Data("\(row)\u{1B}[0m\u{1B}[2;1Hthe next".utf8))
            return painter.rows(of: screen)[0].row.points
        }
        func color(_ red: Int) -> String { "\u{1B}[48;2;\(red);50;50m" }
        #expect(points("some words \(color(50)) Jump to bottom (ctrl+end) ↓ "))
        #expect(points("\u{1B}[7G\(color(50)) 12 new messages (click) ↓ "))
        #expect(points("\(color(9)) - was \(color(50)) 1 new message (ctrl+end) ↓ \(color(9)) it"))
        #expect(points("\(color(51))❯ said\(color(50)) Jump to bottom (click) ↓ \(color(51))\u{1B}[K"))
        #expect(!points("\(color(50))❯ said Jump to bottom (click) ↓ of it\u{1B}[K"))
        #expect(!points("\(color(50))❯ said Jump to bottom (click) ↓ \u{1B}[K"))
        #expect(!points("some words Jump to bottom (ctrl+end) ↓ "))
        #expect(!points("\(color(9)) - some words Jump to bottom \u{1B}[K"))
        #expect(!points("\u{1B}[7G\(color(50)) ↓ 112 tokens (thinking) "))
        #expect(!points(""))
    }

    @Test func aRowIsDrawnOnceHoweverOftenItIsShown() throws {
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: 2)
        let pictures = RowPictures()
        func rows(_ first: Int) -> [DrawnRow] {
            let screen = Screen(30, 12)
            screen.feed(Self.written(first..<(first + 12)))
            return painter.rows(of: screen)
        }
        pictures.begin(painter, scale: 2, ratio: 1)
        let first = rows(100).map { pictures.picture($0) }
        // Two of the twelve are empty, and two others look the same.
        #expect(first.count { $0 == nil } == 2 && pictures.count == 9)
        // The same rows in another grid, two rows further up.
        pictures.begin(painter, scale: 2, ratio: 1)
        for (row, picture) in zip(rows(102), first.dropFirst(2)) { #expect(pictures.picture(row) === picture) }
        #expect(pictures.count == 9)
        pictures.begin(painter, scale: 3, ratio: 1)
        #expect(pictures.count == 0)
    }

    /// One piece of output can hold several frames of a program.
    @Test func eachFrameOfAProgramIsToldOfAsItEnds() {
        let host = Computer(Profile(name: "Test", endpoint: .init(host: "host.invalid", user: "test"), mode: .shell))
        let terminal = Terminal(id: 1, host: host)
        let screen = Screen(20, 4)
        terminal.ready = true
        terminal.live = screen
        var seen = [String]()
        terminal.onFrame = { seen.append(screen.text.trimmingCharacters(in: .whitespacesAndNewlines)) }
        let frames = (1...3).map { "\u{1B}[?2026h\u{1B}[H\u{1B}[2Jframe \($0)\u{1B}[?2026l" }
        terminal.ingest(.output(Data((frames.joined() + "\u{1B}[?2026h\u{1B}[H\u{1B}[2Jhalf").utf8)))
        #expect(seen == ["frame 1", "frame 2", "frame 3"])
        #expect(screen.synchronized)
        terminal.onFrame = nil
        terminal.ingest(.output(Data((" of it\u{1B}[?2026l").utf8)))
        #expect(seen.count == 3 && screen.text.contains("half of it"))
    }
}
