import MoonshipBridge
import QuartzCore
import Testing
import UIKit

@testable import Moonship

extension ProgramScroll {
    /// The finger went on by so many points from one frame to the next.
    func move(_ points: CGFloat) { move(points, speed: points * 60) }
}

/// Claude Code in full screen under a finger, as measured (2.1.358): how far a
/// notch of the wheel goes, in how many frames, where it leaps, and which words it
/// lays over the text and when. What the phone shows is read from its layers, row
/// by row.
@MainActor @Suite(.serialized)
struct ProgramScrollTests {
    struct Row: Equatable {
        var words: String
        /// The color of its ground, where it has one.
        var ground: String?
        /// Over which of its cells Claude Code lays a word of its own.
        var word: Range<Int>?
        /// That has the ground of the messages in the text.
        static let message = "50;50;50"

        init(_ words: String, ground: String? = nil) {
            self.words = words
            let own = ["  +": "20;60;30", "  -": "70;30;30", "❯ ": Self.message, "┃ ": Self.message]
            self.ground = ground ?? own.first { words.hasPrefix($0.key) }?.value
        }

        var escaped: String {
            // A ground goes on to the edge of the screen.
            let cells = Array(ground == nil ? words : words.padding(toLength: 46, withPad: " ", startingAt: 0))
            func part(_ cells: ArraySlice<Character>, _ ground: String?) -> String {
                ground.map { "\u{1B}[48;2;\($0)m\(String(cells))\u{1B}[0m" } ?? String(cells)
            }
            guard let word else { return part(cells[...], ground) }
            return part(cells[..<word.lowerBound], ground) + part(cells[word], Self.message)
                + part(cells[word.upperBound...], ground)
        }
    }

    /// The same numbers every time.
    struct Dice {
        var state: UInt64
        mutating func next() -> Double {
            state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
            return Double(state >> 33) / Double(1 << 31)
        }
        mutating func next(_ count: Int) -> Int { Int(next() * Double(count)) }
    }

    /// Messages, paragraphs, changes and tables: many rows are empty or like their
    /// neighbors.
    static func conversation(_ count: Int, seed: UInt64) -> [String] {
        var dice = Dice(state: seed)
        let words = "row word text screen finger first copy small quick window page note line part".split(
            separator: " ")
        func line(_ start: String, _ count: Int) -> String {
            start + (0..<count).map { _ in words[dice.next(words.count)] }.joined(separator: " ")
        }
        var rows = [String]()
        while rows.count < count {
            switch dice.next(6) {
            case 0, 1: for _ in 0..<(2 + dice.next(4)) { rows.append(line("  ", 5)) }
            case 4: for n in 0..<(1 + dice.next(4)) { rows.append(line(n == 0 ? "❯ " : "┃ ", 6)) }
            case 2: for _ in 0..<(4 + dice.next(30)) { rows.append(line(["  + ", "  - ", "    "][dice.next(3)], 4)) }
            case 3: for _ in 0..<(3 + dice.next(5)) { rows.append(line("  ", 1)) }
            default:
                rows.append("  ┌──────┬──────┐")
                for n in 0..<(2 + dice.next(3)) {
                    if n > 0 { rows.append("  ├──────┼──────┤") }
                    rows.append("  │ \(100 + dice.next(800))  │ \(100 + dice.next(800))  │")
                }
                rows.append("  └──────┴──────┘")
            }
            rows.append("")
        }
        return Array(rows.prefix(count))
    }

    /// A program that scrolls a long text by itself, over five rows of its own.
    class Program {
        let text: [String]
        let view: Int
        /// How much of the text there is so far.
        var count: Int
        var top: Int

        init(_ text: [String], view: Int, count: Int? = nil) {
            (self.text, self.view, self.count) = (text, view, count ?? text.count)
            top = self.count - view
        }

        func wheel(_ notches: Int, at time: Double) {}
        /// When it draws again, if at all.
        var due: Double { .infinity }
        func draw() {}
        /// It says when a frame is whole.
        var says: Bool { true }
        /// It drew its text from that row on, on a taller screen.
        func drew(from top: Int) {}

        var grid: [Row] {
            let line = String(repeating: "─", count: 46)
            return text[top..<(top + view)].map { Row($0) }
                + ["", line, "❯", line, "  ⏸ manual mode on"].map { Row($0) }
        }
    }

    final class Claude: Program {
        /// How many times as far as by itself its user has it go.
        let set: Double
        private lazy var target = top
        private var turned = 0
        private var direction = 0
        private var reach = 1.0
        private var last = -9.0
        private var next = 0.0
        /// When its words come over the text again; nil while they stand there.
        private var words: Double?
        private var laid = false
        /// The first row that it ever drew: how high the messages above are it only
        /// guesses.
        private lazy var drawn = top
        private(set) var leaps = 0
        /// It answers: every so many seconds a row more. Who reads at the end goes on
        /// with it, and nobody else does.
        private let every: Double
        private var line: Double
        /// With a long conversation, or on a busy computer, it takes about so long for
        /// a frame, now less and now more, and reads what came only between two.
        private let cost: Double
        private var takes: Double
        private var dice: Dice
        private var came = [(notches: Int, time: Double)]()
        /// How often, once its text went down, that goes some rows up by itself a moment
        /// later.
        private let slips: Double
        private var slides = false
        /// It leaps as seldom as it was seen to: 2.1.358 did not once for up to six rows that came
        /// together, for 3 of 40 packets of eight, and for 15 of 80 of more (December 2026).
        /// Otherwise it does wherever it can.
        private let asSeen: Bool

        init(
            _ text: [String], view: Int, from: Int? = nil, set: Double = 1, count: Int? = nil,
            every: Double = .infinity, cost: Double = 0, slips: Double = 0, asSeen: Bool = false, seed: UInt64 = 1
        ) {
            (self.set, self.every, line, self.asSeen) = (set, every, 1 + every, asSeen)
            (self.cost, takes, dice, self.slips) = (cost, cost, Dice(state: seed), slips)
            super.init(text, view: view, count: count)
            if let from { (top, laid) = (from, true) }
        }

        override func wheel(_ notches: Int, at time: Double) {
            if cost > 0 { came.append((notches, time)) } else { read(notches, at: time) }
        }

        private func read(_ notches: Int, at time: Double) {
            let sign = notches > 0 ? -1 : 1
            for _ in 0..<abs(notches) {
                // The first notch after a turn does nothing.
                guard sign == turned else {
                    (turned, last) = (sign, time)
                    continue
                }
                if sign != direction { target = top }
                reach = sign == direction && time - last < 0.040 ? min(6, reach + 0.3) : 1
                (last, direction) = (time, sign)
                target = max(0, min(count - view, target + sign * Int(reach * set + 1e-9)))
            }
            next = max(next, time + 0.004)
        }

        private var own: Double {
            guard !slides else { return next + 0.005 }
            guard cost > 0 else { return min(top == target ? .infinity : next, words ?? .infinity) }
            return (top != target || words != nil ? next : came.first.map { max(next, $0.time) } ?? .infinity) + takes
        }
        override var due: Double { min(own, line) }
        override func drew(from top: Int) { drawn = min(drawn, top) }

        override func draw() {
            let now = own
            if line <= now {
                line += every
                let follows = top == count - view && target == top
                count = min(text.count, count + 1)
                if follows { (top, target) = (count - view, count - view) }
                return
            }
            if cost > 0 {
                while let first = came.first, first.time <= now - takes + 1e-9 {
                    read(first.notches, at: now - takes)
                    came.removeFirst()
                }
                (next, takes) = (now, cost * (0.5 + dice.next()))
            }
            if slides {
                slides = false
                top = max(0, top - 5 - dice.next(view - 11))
                target = top
                next += 0.0045
                return
            }
            if let words, words <= next || top == target {
                next = max(next, words)
                self.words = nil
                laid = true
                return
            }
            // It glides: three quarters of the way with every frame. Where that takes
            // more than one frame up to what it never drew, it can leap far beyond.
            let left = abs(target - top)
            let most = asSeen ? 6 : 4
            if target < drawn && left > most && (!asSeen || dice.next() < (left > 8 ? 0.2 : 0.08)) {
                leaps += 1
                top = max(0, top - 38 - dice.next(119))
                target = top
            } else {
                top += (target > top ? 1 : -1) * min(left, max(4, (left * 3) >> 2))
                slides = slips > 0 && direction > 0 && top == target && dice.next() < slips
            }
            drawn = min(drawn, top)
            if top == count - view {
                (words, laid) = (nil, false)
            } else if !laid, words == nil {
                words = next + 0.015
            }
            if cost == 0 { next += 0.0045 }
        }

        override var grid: [Row] {
            var rows = super.grid
            guard laid else { return rows }
            // The message that the text belongs to, unless that one is in sight.
            if let asked = text[...top].lastIndex(where: { $0.hasPrefix("❯ ") }) { rows[0] = Row(text[asked]) }
            let under = Array(rows[view - 1].words.padding(toLength: 46, withPad: " ", startingAt: 0))
            rows[view - 1].words = String(under[..<8]) + " Jump to bottom (ctrl+end) ↓ " + String(under[37...])
            rows[view - 1].word = 8..<37
            return rows
        }
    }

    /// Any other: a row for each notch, drawn at once. Codex says when that is done,
    /// most others do not.
    final class Pager: Program {
        var tells = false
        /// On a busy computer: how long it takes for a frame, and how many rows it goes
        /// with one at most.
        var slow: (pause: Double, rows: Int)?
        /// It stops for good once it has gone so many rows more.
        var stops = Int.max
        private var target: Int?
        private var next = 0.0
        override var says: Bool { tells }
        override func wheel(_ notches: Int, at time: Double) {
            let rests = due == .infinity
            target = max(0, min(text.count - view, (target ?? top) - notches))
            if let slow { next = rests ? time + slow.pause : next } else { next = max(next, time + 0.005) }
        }
        override var due: Double { target.map { $0 == top || stops == 0 ? .infinity : next } ?? .infinity }
        override func draw() {
            let left = (target ?? top) - top
            let most = min(slow?.rows ?? .max, stops)
            let goes = max(-most, min(most, left))
            top += goes
            stops -= abs(goes)
            next += slow?.pause ?? 0
        }
    }

    /// Three rows for each notch, as Pi: a scroll bar stands beside its text while the
    /// wheel is turned, and half a second longer.
    final class Barred: Program {
        private lazy var target = top
        private var asked = Double.infinity
        private var bare = Double.infinity
        override func wheel(_ notches: Int, at time: Double) {
            target = max(0, min(count - view, target - notches * 3))
            asked = min(asked, time + 0.006)
        }
        override var due: Double { min(asked, bare) }
        override func draw() {
            bare = asked <= bare ? asked + 0.5 : .infinity
            asked = .infinity
            top = target
        }
        override var grid: [Row] {
            var rows = super.grid
            guard bare < .infinity else { return rows }
            let thumb = top * view / count
            for row in 0..<view {
                rows[row].words = rows[row].words.padding(toLength: 45, withPad: " ", startingAt: 0)
                rows[row].words += (thumb...thumb + 2).contains(row) ? "┃" : "│"
            }
            return rows
        }
    }

    /// Each notch moves its mark, and its rows stay.
    final class Menu: Program {
        private var mark = 5
        private var drawn = 5
        private var next = 0.0
        private(set) var asked = 0
        override var says: Bool { false }
        override func wheel(_ notches: Int, at time: Double) {
            asked += abs(notches)
            mark = max(0, min(view - 1, mark - notches))
            next = max(next, time + 0.005)
        }
        override var due: Double { mark == drawn ? .infinity : next }
        override func draw() { drawn = mark }
        override var grid: [Row] {
            var rows = super.grid
            rows[drawn] = Row("▌" + rows[drawn].words.dropFirst(), ground: "80;80;80")
            return rows
        }
    }

    struct Finger: CustomTestStringConvertible {
        var name: String
        /// Rows a second, and for how long.
        var speed: Double
        var seconds: Double
        var lets = false
        var turns: Double?
        /// Its speed from there, where that is another.
        var returns: Double?
        /// How long it stays where it stopped, before it is lifted.
        var rests = 0.0
        /// How long after the last one was lifted it comes down.
        var after = 0.0
        var testDescription: String { name }

        static let all: [Self] = [
            .init(name: "slowly", speed: 8, seconds: 1),
            .init(name: "steadily", speed: 25, seconds: 0.8),
            .init(name: "quickly", speed: 60, seconds: 0.5),
            .init(name: "flung", speed: 120, seconds: 0.15, lets: true),
            .init(name: "there and back", speed: 25, seconds: 1.1, turns: 0.55),
        ]
    }

    /// What was seen of a drag.
    struct Seen {
        var frames = 0
        /// Frames in which a row was not where it belongs, or another stood there.
        var wrong = 0
        var first = ""
        /// The most rows that were missing at the edge of the text.
        var late = 0.0
        /// The farthest that the text was from the finger, and that it went in a
        /// frame, in rows.
        var astray = 0.0
        var step = 0.0
        /// The most rows that it went back by itself, under a finger that goes on the
        /// other way or after the last one was lifted.
        var back = 0.0
        var packets = [(time: Double, notches: Int)]()
        /// When the finger came down, and how far it went, in rows.
        var began = 0.0
        var pulled = 0.0
        /// How many whole screens came.
        var anew = 0
        /// How far the text went in all, and as the finger let it go.
        var way = 0.0
        var left = 0.0
        var seconds = 0.0
        /// How long the text stood at most, in seconds, before it went on by itself or under a
        /// finger that pulled all along.
        var stood = 0.0
        /// Whether it went at all yet.
        var goes = false
        var memory: ProgramScroll.Memory?
    }

    @MainActor final class Stage {
        static let row: CGFloat = 18
        private static let modes = "\u{1B}[?1049h\u{1B}[?1002h\u{1B}[?1006h"
        private(set) var session: EngineTests.WheelSession
        let program: Program
        /// When the last drag was over.
        var time = 1.0
        /// What each picture says.
        private var said = [ObjectIdentifier: (image: CGImage, words: String)]()

        init(_ program: Program, app: String = "claude-code") throws {
            self.program = program
            let rows = program.view + 5
            session = try .init(columns: 46, rows: UInt16(rows), width: 480, height: CGFloat(rows) * Self.row)
            var facts = Facts(id: session.terminal.id)
            facts.app = app
            session.terminal.host?.facts[session.terminal.id] = facts
            feed(Self.modes)
            for piece in pieces(program.grid) { feed(piece) }
        }

        /// The computer sends the same screen anew, as the program has it by then: some
        /// of what that drew never comes. Who has the one before is `told`.
        func anew(_ grid: [Row], _ told: (_ next: Screen, _ place: Screen) -> Void) {
            let place = session.screen
            session.screen = Screen(place.columns, place.rows)
            feed(Self.modes)
            for piece in pieces(grid) { feed(piece) }
            session.terminal.live = session.screen
            told(session.screen, place)
        }

        /// What the program shows on a screen of so many rows: the end of its text, and over the
        /// first of them the message that it belongs to.
        func tall(_ rows: Int) -> [DrawnRow] {
            let view = rows - 5
            let top = max(0, program.count - view)
            var grid = program.text[top..<program.count].map { Row($0) }
            if top > 0, let asked = program.text[...top].lastIndex(where: { $0.hasPrefix("❯ ") }) {
                grid[0] = Row(program.text[asked])
            }
            grid += Array(repeating: Row(""), count: view - grid.count) + program.grid.suffix(5)
            program.drew(from: top)
            let screen = Screen(46, UInt16(rows))
            for piece in pieces(grid) { screen.feed(Data(piece.utf8)) }
            return session.painter.rows(of: screen)
        }

        /// Every notch is a report of its own: 64 is up, 65 down.
        static func notches(_ packet: Data) -> Int {
            let text = String(decoding: packet, as: UTF8.self)
            return text.count { $0 == "M" } * (text.contains("<64;") ? 1 : -1)
        }

        /// What the program writes for a frame: in two pieces where it is `cut`.
        func pieces(_ grid: [Row], cut: Int? = nil) -> [String] {
            let rows = grid.enumerated().map { "\u{1B}[\($0 + 1);1H\($1.escaped)\u{1B}[K" }
            let (start, end) = program.says ? ("\u{1B}[?2026h", "\u{1B}[?2026l") : ("", "")
            guard let cut else { return [start + rows.joined() + end] }
            return [start + rows[..<cut].joined(), rows[cut...].joined() + end]
        }

        func feed(_ piece: String) { session.screen.feed(Data(piece.utf8)) }

        /// What stands on the display, row by row, where the text is at rest.
        func shown(_ wheel: ProgramScroll) -> [String] {
            let (grid, band) = wheel.text.face(at: wheel.place)
            let place = Int(wheel.place.rounded())
            return grid.indices.map { Self.words(band.contains($0) ? wheel.text[$0 - place] ?? grid[$0] : grid[$0]) }
        }

        private static func words(_ row: DrawnRow) -> String {
            let (grid, number) = (row.ink.grid, row.ink.row)
            var line = ""
            for run in grid.runs[grid.starts[number]..<grid.starts[number + 1]] {
                line = line.padding(toLength: Int(run.col), withPad: " ", startingAt: 0)
                line += String(
                    decoding: grid.text[Int(run.offset)..<(Int(run.offset) + Int(run.length))], as: UTF8.self)
            }
            // A scroll bar in the last column is none of them.
            if line.count == grid.columns, let last = line.last, "│┃".contains(last) { line.removeLast() }
            return trimmed(line)
        }

        private static func trimmed(_ line: String) -> String {
            String(line.reversed().drop { $0 == " " }.reversed())
        }

        /// Whether each row of the program's own stands in its place, and each of
        /// the text where `place` has it.
        func look(_ wheel: ProgramScroll, from top: Int, _ seen: inout Seen) {
            let pictures = session.pictures
            guard wheel.shows else { return }
            let text = wheel.text
            // What the program lays over the first and the last row stays as it was last
            // seen until the text gets there.
            let (grid, band) = text.face(at: wheel.place)
            let first = Int((CGFloat(band.lowerBound) - wheel.place).rounded(.down))
            for row in grid + (first...(first + band.count)).compactMap({ text[$0] }) where pictures.has(row) {
                if let image = pictures.picture(row) { said[ObjectIdentifier(image)] = (image, Self.words(row)) }
            }
            func cells(_ layer: CALayer?) -> [(y: CGFloat, words: String)] {
                (layer?.sublayers ?? []).filter { !$0.isHidden && $0.contents != nil }.map {
                    ($0.frame.minY, said[ObjectIdentifier($0.contents as AnyObject)]?.words ?? "?")
                }
            }
            func fault(_ what: String) {
                seen.wrong += 1
                if seen.first.isEmpty { seen.first = what }
            }
            guard let base = session.canvas.layer.sublayers?.last, let layers = base.sublayers, layers.count == 3,
                let strip = layers[2].sublayers?.first
            else { return fault("nothing is shown") }
            let (standing, beside, window) = (layers[0], layers[1], layers[2])
            /// The rows of the program's own screen, within the band or outside of it.
            func stand(_ layer: CALayer?, inside: Bool) -> Bool {
                for (y, words) in cells(layer) {
                    let row = Int((y / Self.row).rounded())
                    if y == CGFloat(row) * Self.row, band.contains(row) == inside, words == Self.words(grid[row]) {
                        continue
                    }
                    fault("“\(words)” of the program's own at \(y)")
                    return false
                }
                return true
            }
            guard stand(standing, inside: false), !band.isEmpty else { return }
            let cell = session.painter.cell
            let wide = text.hasBar ? (45 * cell.width * Self.row / cell.height * 2).rounded() / 2 : base.frame.width
            let (above, tall) = (CGFloat(band.lowerBound) * Self.row, CGFloat(band.count) * Self.row)
            if window.frame != CGRect(x: 0, y: above, width: wide, height: tall) {
                return fault("the window is \(window.frame)")
            }
            // A scroll bar stands beside the text, as the program shows it.
            if text.hasBar {
                let rest = CGRect(x: wide, y: above, width: base.frame.width - wide, height: tall)
                let edge = beside.sublayers?.first
                if beside.isHidden || beside.frame != rest || edge?.position != CGPoint(x: -wide, y: -above) {
                    return fault("the scroll bar is at \(beside.frame)")
                }
                guard stand(edge, inside: true) else { return }
            } else if !beside.isHidden {
                return fault("there is a scroll bar")
            }
            var found = Set<Int>()
            for (y, words) in cells(strip) {
                // Which row of the conversation belongs there.
                let at = CGFloat(top) + (window.frame.minY + strip.position.y + y) / Self.row - wheel.place
                let row = Int(at.rounded())
                if abs(at - CGFloat(row)) > 0.04 { return fault("“\(words)” is between two rows: \(at)") }
                guard program.text.indices.contains(row) else { continue }
                if Self.trimmed(program.text[row]) != words { return fault("“\(words)” for “\(program.text[row])”") }
                found.insert(row)
            }
            let edge = CGFloat(top) - wheel.place
            var missing: CGFloat = 0
            for row in program.text.indices where !program.text[row].isEmpty && !found.contains(row) {
                let (low, high) = (CGFloat(row), CGFloat(row + 1))
                missing += max(
                    0, min(high, edge + CGFloat(band.upperBound)) - max(low, edge + CGFloat(band.lowerBound)))
            }
            seen.late = max(seen.late, Double(missing))
        }
    }

    /// One drag, 60 frames a second, and `others` while its text still goes. `trip`
    /// is how long the way to the computer and back takes, and `cut` how often a frame
    /// of the program comes in two pieces, so many seconds `apart`. So often as `behind`
    /// says the phone does not come after one: nothing is sent to it for a while then,
    /// and after that the whole screen. It is over soon after the last finger was
    /// `lifted`. Where the computer tells what is `above` the screen it takes so long for that.
    private func drag(
        _ finger: Finger, then others: [Finger] = [], _ stage: Stage, trip: Double, cut: Double = 0,
        apart: ClosedRange<Double> = 0...0.012, behind: Double = 0, memory: ProgramScroll.Memory? = nil,
        lifted: Double = 4.8, above: Double? = nil
    ) throws -> Seen {
        let (program, session) = (stage.program, stage.session)
        session.terminal.host?.latency = trip * 1000
        let wheel = try #require(session.start(memory))
        var seen = Seen()
        var out = [(time: Double, notches: Int)]()
        // What is on its way back: pieces of its output, and whole screens.
        var back = [(time: Double, piece: String, whole: [Row]?)]()
        var dice = Dice(state: 11)
        // Until when the phone is behind.
        var deaf = Double.infinity
        var way = 0.0
        var place = wheel.place
        let begin = place
        let top = program.top + Int(begin)
        let start = stage.time
        seen.began = start
        defer { stage.time = start + seen.seconds + 0.3 }
        var (finger, others) = (finger, others)
        // When the finger came down, and when it was lifted.
        var (down, up) = (0.0, Double?.none)
        var (most, heads) = (-Double.infinity, 0.0)
        var waited = 0.0
        var told: (time: Double, rows: [DrawnRow])?
        if let above, wheel.wantsAbove {
            // The program stands meanwhile, and its own screen comes anew after it.
            wheel.awaits(until: start + trip * 2 + 0.25)
            told = (start + trip + above, stage.tall(400))
            back.append((start + trip + above + 0.01, "", program.grid))
        }
        while seen.seconds < (up ?? down + 5) + lifted + 0.2 {
            seen.seconds += 1.0 / 60
            let time = start + seen.seconds
            if let up, let next = others.first, seen.seconds > up + next.after {
                wheel.hold(now: time)
                wheel.resume(at: GridProjection.Hit(cell: .init(row: 2, col: 4), x: 80, y: 50))
                others.removeFirst()
                (finger, down) = (next, seen.seconds)
            }
            if finger.seconds + down > seen.seconds { up = nil }
            let gone = seen.seconds - down
            while let at = [out.first?.time ?? .infinity, program.due, deaf].min(), at <= time {
                var comes = max(at + trip / 2, back.last?.time ?? 0)
                if at == deaf {
                    deaf = .infinity
                    seen.anew += 1
                    back.append((comes, "", program.grid))
                } else if let packet = out.first, packet.time <= program.due {
                    program.wheel(packet.notches, at: packet.time)
                    out.removeFirst()
                } else {
                    program.draw()
                    if deaf == .infinity, behind > 0, dice.next() < behind { deaf = at + 0.05 + dice.next() * 0.4 }
                    guard deaf == .infinity else { continue }
                    let grid = program.grid
                    for piece in stage.pieces(grid, cut: dice.next() < cut ? 1 + dice.next(grid.count - 1) : nil) {
                        back.append((comes, piece, nil))
                        comes += apart.lowerBound + dice.next() * (apart.upperBound - apart.lowerBound)
                    }
                }
            }
            if let ready = told, ready.time <= time {
                wheel.learn(ready.rows)
                told = nil
            }
            while let next = back.first, next.time <= time {
                back.removeFirst()
                if let whole = next.whole {
                    stage.anew(whole) { wheel.over($0, in: $1, now: time) }
                    continue
                }
                stage.feed(next.piece)
                if program.says, !stage.session.screen.synchronized { wheel.frameEnded(now: time) }
                wheel.outputChanged(now: time)
            }
            let sign: Double = finger.turns.map { gone > $0 } == true ? -1 : 1
            let speed = sign < 0 ? finger.returns ?? -finger.speed : finger.speed
            if gone < finger.seconds {
                let step = speed / 60
                way += step
                wheel.move(step * Stage.row)
            } else if up == nil, gone >= finger.seconds + finger.rests {
                up = seen.seconds
                seen.left = Double(wheel.place - begin)
                wheel.release(speed: finger.lets ? speed * Stage.row : 0, now: time)
            }
            let running = session.display(wheel, at: time)
            for packet in session.pipe.received {
                let notches = Stage.notches(packet)
                out.append((time + trip / 2, notches))
                seen.packets.append((time, notches))
            }
            session.pipe.received = []
            guard running else {
                seen.memory = wheel.memory
                #expect(!session.screen.synchronized, "its own screen came in the middle of a frame")
                // Its own screen comes back, and shows the same. At an end that goes
                // on it shows a row more.
                let ends = program.count < program.text.count && program.top == program.count - program.view
                if !ends {
                    #expect(
                        out.isEmpty && program.top == top - Int(wheel.place.rounded()),
                        "\(program.top), \(top), \(wheel.place)")
                    #expect(abs(wheel.place - wheel.place.rounded()) < 0.006)
                }
                // What is on its way yet comes to the program's own screen.
                if deaf < .infinity { back.append((deaf, "", program.grid)) }
                for next in back {
                    if let whole = next.whole {
                        stage.anew(whole) { seen.memory?.over($0, in: $1) }
                    } else {
                        stage.feed(next.piece)
                    }
                }
                break
            }
            seen.frames += 1
            stage.look(wheel, from: top, &seen)
            seen.step = max(seen.step, Double(abs(wheel.place - place)))
            // A finger that rests holds it, and what has come to rest is no hold-up.
            let pulls = up != nil || gone < finger.seconds
            if abs(wheel.place - place) > 0.02 {
                if waited > 0.05 { seen.stood = max(seen.stood, waited) }
                waited = 0
            } else if pulls, seen.goes {
                waited += 1.0 / 60
            } else {
                waited = 0
            }
            if abs(wheel.place - begin) > 0.02 { seen.goes = true }
            place = wheel.place
            let goes = finger.speed < 0 ? -sign : sign
            if goes != heads { (heads, most) = (goes, -.infinity) }
            if up == nil || others.isEmpty {
                most = max(most, Double(place) * goes)
                seen.back = max(seen.back, most - Double(place) * goes)
            } else {
                most = -.infinity
            }
            if up == nil, down == 0 { seen.astray = max(seen.astray, abs(Double(place - begin) - way)) }
        }
        (seen.way, seen.pulled) = (Double(place - begin), way)
        let end = try #require(up)
        #expect(seen.seconds < end + lifted)
        return seen
    }

    @Test(arguments: Finger.all, [0.012, 0.09])
    func everyFrameShowsEachRowWhereItBelongs(_ finger: Finger, trip: Double) throws {
        for (rows, seed) in [(33, 7), (15, 77)] as [(Int, UInt64)] {
            let stage = try Stage(Claude(Self.conversation(500, seed: seed), view: rows))
            defer { stage.session.fleet.shutdown() }
            let first = try drag(finger, stage, trip: trip)
            #expect(first.frames > 10)
            #expect(first.wrong == 0, "\(first.wrong) of \(first.frames) frames: \(first.first)")
            #expect(first.late <= 3.01, "\(first.late)")
            // Another one goes on from there.
            let second = try drag(finger, stage, trip: trip, memory: first.memory)
            #expect(second.wrong == 0, "\(second.wrong) of \(second.frames) frames: \(second.first)")
            #expect(second.late <= 3.01, "\(second.late)")
            for (a, b) in zip(first.packets, first.packets.dropFirst()) { #expect(b.time - a.time > 0.044) }
        }
    }

    /// The computer tells what is above the screen all at once: however long the way to it is, the
    /// text goes as far as a finger throws it, and waits for nothing after its first answers.
    @Test(arguments: [0.012, 0.09, 0.3]) func whatIsAboveTheScreenWaitsForNoLine(trip: Double) throws {
        let finger = Finger(name: "flung", speed: 160, seconds: 0.15, lets: true)
        var next = finger
        next.after = 0.25
        for view in [19, 33] {
            let stage = try Stage(Claude(Self.conversation(900, seed: 7), view: view))
            defer { stage.session.fleet.shutdown() }
            let first = try drag(finger, then: [next, next], stage, trip: trip, above: 0.05)
            #expect(first.wrong == 0, "\(first.wrong) of \(first.frames) frames: \(first.first)")
            #expect(first.anew == 0 && first.stood < 0.06, "\(first.stood)")
            // Over the longest way the second one comes down before the first has any answer.
            #expect(first.way > 150, "\(first.way)")
            // Another finger finds them all, down to the end and up again.
            var back = finger
            (back.speed, back.after) = (-160, 0.25)
            let second = try drag(back, then: [back, next, next], stage, trip: trip, memory: first.memory, above: 0.05)
            #expect(second.wrong == 0, "\(second.wrong) of \(second.frames) frames: \(second.first)")
            #expect(second.late < 0.05 && second.stood < 0.06, "\(second.late), \(second.stood)")
        }
    }

    @Test func theTextStaysUnderAQuickFinger() throws {
        let stage = try Stage(Claude(Self.conversation(500, seed: 7), view: 33))
        defer { stage.session.fleet.shutdown() }
        let first = try drag(Finger.all[2], stage, trip: 0.012)
        // Until its first answer it cannot be known what moves, and what Claude Code never
        // showed comes four rows at a time.
        #expect(first.astray < 4, "\(first.astray)")
        let second = try drag(Finger.all[2], stage, trip: 0.012, memory: first.memory)
        #expect(second.astray < 0.25, "\(second.astray)")
        // No frame leaps: a finger of 60 rows a second has gone one in each.
        #expect(second.step < 1.1, "\(second.step)")
        #expect(second.way == second.pulled.rounded(), "\(second.way), \(second.pulled)")
        #expect(second.seconds < 0.8, "\(second.seconds)")
    }

    @Test func aFlickRunsOnAsAnyOtherListDoes() throws {
        let stage = try Stage(Claude(Self.conversation(900, seed: 11), view: 33))
        defer { stage.session.fleet.shutdown() }
        let first = try drag(Finger.all[3], stage, trip: 0.04)
        #expect(first.way > 60 && first.way < 90, "\(first.way)")
        #expect(first.wrong == 0, "\(first.first)")
        // Where a question left few rows of the text, not as far.
        let low = try Stage(Claude(Self.conversation(900, seed: 11), view: 6))
        defer { low.session.fleet.shutdown() }
        let short = try drag(.init(name: "", speed: 400, seconds: 0.05, lets: true), low, trip: 0.04)
        #expect(short.way > 5 && short.way < 45, "\(short.way)")
        #expect(short.wrong == 0, "\(short.wrong) of \(short.frames) frames: \(short.first)")
    }

    @Test func aUserWhoSetClaudeCodeToGoFartherScrollsAsWell() throws {
        let stage = try Stage(Claude(Self.conversation(500, seed: 7), view: 33, set: 3))
        defer { stage.session.fleet.shutdown() }
        var memory: ProgramScroll.Memory?
        for finger in [Finger.all[1], Finger.all[2], Finger.all[4]] {
            let seen = try drag(finger, stage, trip: 0.03, memory: memory)
            #expect(seen.wrong == 0, "\(finger.name): \(seen.first)")
            memory = seen.memory
        }
    }

    /// Fingers as they come: quick and slow ones, there and back, one after another
    /// while the text still glides, over many and few rows.
    @Test(arguments: 1...16) func noFingerBreaksTheText(_ seed: Int) throws {
        var dice = Dice(state: UInt64(seed) &* 9_176 &+ 5)
        func finger() -> Finger {
            let speed = [6.0, 18, 45, 90, 200][dice.next(5)] * (dice.next(10) < 6 ? 1 : -1)
            let seconds = 0.05 + dice.next() * 0.9
            return Finger(
                name: "", speed: speed, seconds: seconds, lets: dice.next(2) == 0,
                turns: dice.next(3) == 0 ? seconds * (0.2 + dice.next() * 0.7) : nil, after: 0.03 + dice.next() * 0.4)
        }
        let text = Self.conversation(700, seed: UInt64(seed))
        let view = [33, 20, 10, 6][dice.next(4)]
        let program: Program =
            switch dice.next(5) {
            case 0: Pager(text, view: view)
            case 1: Claude(text, view: view, count: 400, every: 0.2)
            default: Claude(text, view: view)
            }
        let stage = try Stage(program, app: program is Pager ? "less" : "claude-code")
        defer { stage.session.fleet.shutdown() }
        let trip = [0.012, 0.04, 0.09][dice.next(3)]
        var memory: ProgramScroll.Memory?
        for _ in 0..<3 {
            let seen = try drag(
                finger(), then: (0..<dice.next(3)).map { _ in finger() }, stage, trip: trip, memory: memory)
            #expect(seen.wrong == 0, "\(seen.wrong) of \(seen.frames) frames: \(seen.first)")
            memory = seen.memory
        }
    }

    /// A text that is thrown again and again goes on by itself: where Claude Code leaps as
    /// seldom as it was seen to, nobody waits for long, and never sees a wrong row.
    @Test(arguments: [(0.012, 0.0), (0.09, 0.02), (0.04, 0.05)], [1.0, -1.0])
    func aTextThatIsThrownAgainAndAgainGoesOn(line: (trip: Double, cost: Double), way: Double) throws {
        for seed in 1...2 as ClosedRange<UInt64> {
            let claude = Claude(
                Self.conversation(1600, seed: seed), view: 28, from: way < 0 ? 300 : 1200, cost: line.cost, slips: 0.05,
                asSeen: true, seed: seed)
            let stage = try Stage(claude)
            defer { stage.session.fleet.shutdown() }
            let one = Finger(name: "", speed: 130 * way, seconds: 0.13, lets: true, after: 0.25)
            let seen = try drag(one, then: Array(repeating: one, count: 5), stage, trip: line.trip, lifted: 9)
            #expect(seen.wrong == 0 && seen.stood < 1.2, "\(line), text \(seed): it stood for \(seen.stood) s")
            // The finger itself goes a hundred.
            #expect(abs(seen.way) > 130, "\(line), text \(seed): it went \(seen.way) rows")
        }
    }

    @Test(arguments: [0.012, 0.04, 0.09]) func theTextStaysWhereAFingerLeavesIt(trip: Double) throws {
        for app in ["claude-code", "less"] {
            let text = Self.conversation(500, seed: 7)
            let stage = try Stage(app == "less" ? Pager(text, view: 33) : Claude(text, view: 33), app: app)
            defer { stage.session.fleet.shutdown() }
            var memory: ProgramScroll.Memory?
            for finger in [Finger.all[1], Finger.all[2], Finger.all[4]] {
                var finger = finger
                finger.rests = 0.6
                let seen = try drag(finger, stage, trip: trip, memory: memory)
                #expect(seen.wrong == 0, "\(finger.name): \(seen.first)")
                // It only goes on to a whole row, and nothing is asked for while it rests.
                #expect(abs(seen.way - seen.left) < 0.51, "\(finger.name): \(seen.left), \(seen.way)")
                let lifted = seen.began + finger.seconds + finger.rests
                #expect(!seen.packets.contains { $0.time > lifted - 0.2 && $0.time < lifted }, "\(finger.name)")
                memory = seen.memory
            }
        }
    }

    /// Who looks something up goes up and down again. What was still to come for the
    /// way up, from a program that draws slowly or over a slow way to it, does not
    /// have the text go up by itself, nor take it to where the program stood.
    @Test(arguments: [0, 0.08, 0.2], [0.012, 0.15])
    func theTextNeverGoesBackByItself(cost: Double, trip: Double) throws {
        let up = Finger(name: "", speed: 60, seconds: 0.1, lets: true)
        let pulls: [(first: Finger, then: [Finger])] = [
            (up, [.init(name: "a flick down", speed: -60, seconds: 0.1, lets: true, after: 0.8)]),
            (up, [.init(name: "slowly down", speed: -10, seconds: 0.8, after: 1.5)]),
            (
                .init(name: "", speed: 30, seconds: 0.4),
                [.init(name: "as far down", speed: -30, seconds: 0.4, after: 0.4)]
            ),
            (
                .init(name: "", speed: 120, seconds: 0.2, lets: true),
                [
                    .init(name: "", speed: -60, seconds: 0.1, lets: true, after: 0.8),
                    .init(name: "down twice", speed: -60, seconds: 0.1, lets: true, after: 0.3),
                ]
            ),
        ]
        for seed in 1...6 {
            let claude = Claude(Self.conversation(600, seed: UInt64(seed)), view: 33, cost: cost, seed: UInt64(seed))
            let stage = try Stage(claude)
            defer { stage.session.fleet.shutdown() }
            var memory: ProgramScroll.Memory?
            for (first, then) in pulls {
                let seen = try drag(first, then: then, stage, trip: trip, memory: memory)
                let name = "\(then.last?.name ?? ""), conversation \(seed)"
                #expect(seen.wrong == 0, "\(name): \(seen.first)")
                #expect(seen.back < 1.1, "\(name): \(seen.back) rows back")
                memory = seen.memory
            }
        }
    }

    /// As the text of Claude Code came to rest further down, it can go some rows up by
    /// itself. No notch did that, and none goes further for it: where that was believed,
    /// the program was asked for too little ever after, and the text went to where it
    /// stood, against the finger.
    @Test(arguments: 1...12, [0.012, 0.09, 0.18])
    func aTextThatWentUpByItselfTellsNothingOfTheWheel(_ seed: Int, trip: Double) throws {
        var dice = Dice(state: UInt64(seed) &* 9_176 &+ 3)
        func finger() -> Finger {
            Finger(
                name: "", speed: [18.0, 60, 120][dice.next(3)] * (dice.next(10) < 6 ? -1 : 1),
                seconds: 0.1 + dice.next() * 0.5, lets: dice.next(2) == 0, after: 0.05 + dice.next() * 0.9)
        }
        let claude = Claude(
            Self.conversation(700, seed: UInt64(seed)), view: 33, from: 300, slips: 0.3, seed: UInt64(seed))
        let stage = try Stage(claude)
        defer { stage.session.fleet.shutdown() }
        var memory: ProgramScroll.Memory?
        for _ in 0..<3 {
            let seen = try drag(finger(), then: [finger(), finger()], stage, trip: trip, memory: memory)
            #expect(seen.wrong == 0, "\(seen.first)")
            #expect(seen.back < 1.1, "\(seen.back) rows back")
            memory = seen.memory
        }
    }

    /// It can leap over the rows that are known on its way back to them, and stand at the
    /// first row of its text or at the last then. There it gives no answer: it is looked for
    /// on the other side at once, and not once the line had its time.
    @Test(arguments: 1...12, [0.012, 0.09, 0.18])
    func aTextThatLeaptToItsEndIsSoonFoundAgain(_ seed: Int, trip: Double) throws {
        var dice = Dice(state: UInt64(seed) &* 5_381 &+ 7)
        func finger(_ way: Double) -> Finger {
            Finger(
                name: "", speed: [40.0, 90, 160][dice.next(3)] * way, seconds: 0.1 + dice.next() * 0.3,
                lets: dice.next(2) == 0, after: 0.05 + dice.next() * 0.5)
        }
        let claude = Claude(
            Self.conversation(230, seed: UInt64(seed)), view: 33, from: 110, slips: 0.4, seed: UInt64(seed))
        let stage = try Stage(claude)
        defer { stage.session.fleet.shutdown() }
        var memory: ProgramScroll.Memory?
        for _ in 0..<4 {
            let seen = try drag(
                finger(1), then: [finger(-1), finger(1)], stage, trip: trip, memory: memory, lifted: 6)
            #expect(seen.wrong == 0, "\(seen.first)")
            memory = seen.memory
        }
    }

    /// A program that draws slowly says only with its next frame that there is more
    /// below. Until then whoever went up from the end is not called back to it: a
    /// fling goes all of its way, and where a finger left the text it stays.
    @Test(arguments: [0.012, 0.15]) func noSlowProgramCallsTheTextBackToItsEnd(trip: Double) throws {
        let fingers: [(Finger, least: Int)] = [
            (.init(name: "flung up", speed: 60, seconds: 0.1, lets: true), 20),
            // Of what it is asked for its first frame brings two rows, and the others come
            // four at a time.
            (.init(name: "slowly up", speed: 10, seconds: 1.2), 2),
            (.init(name: "quickly up", speed: 40, seconds: 0.8), 2),
        ]
        for (seed, (finger, least)) in (1...4).flatMap({ seed in fingers.map { (UInt64(seed), $0) } }) {
            let claude = Claude(Self.conversation(600, seed: seed), view: 33, cost: 0.35, seed: seed)
            let stage = try Stage(claude)
            defer { stage.session.fleet.shutdown() }
            let seen = try drag(finger, stage, trip: trip, lifted: 12)
            #expect(seen.wrong == 0, "\(finger.name), \(seed): \(seen.first)")
            #expect(seen.back < 1.5, "\(finger.name), \(seed): \(seen.back) rows back")
            #expect(claude.top <= claude.count - claude.view - least, "\(finger.name), \(seed): \(claude.top)")
        }
    }

    /// Claude Code reads with its next frame all that came while it worked at the last one,
    /// and leaps where that is more than four rows: a slow one is asked no more often than it
    /// draws. A short drag is over before it is asked again, and its text stays all the same.
    @Test(arguments: [0.012, 0.09]) func aSlowProgramIsAskedAsOftenAsItDraws(trip: Double) throws {
        var leaps = 0
        for seed in 1...8 as ClosedRange<UInt64> {
            let claude = Claude(Self.conversation(900, seed: seed), view: 33, cost: 0.14, seed: seed)
            let stage = try Stage(claude)
            defer { stage.session.fleet.shutdown() }
            var memory: ProgramScroll.Memory?
            for (speed, seconds) in [(10, 1.2), (25, 0.6), (15, 1), (18, 0.1)] as [(Double, Double)] {
                let finger = Finger(name: "", speed: speed, seconds: seconds)
                let seen = try drag(finger, stage, trip: trip, memory: memory, lifted: 8)
                #expect(seen.wrong == 0, "\(speed), \(seed): \(seen.first)")
                #expect(seen.back < 1.1, "\(speed), \(seed): \(seen.back) rows back")
                if seconds == 0.1 { #expect(seen.way >= 1, "\(seed): \(seen.way) of \(seen.pulled)") }
                memory = seen.memory
            }
            leaps += claude.leaps
        }
        #expect(leaps < 5, "\(leaps)")
    }

    /// Up and down again over a program that goes a row for each notch, and up once
    /// more over the rows that are known by now: the text stands where that ends long
    /// before the program, which is as `busy` as that from there on. How many rows up
    /// the program is in the end.
    private func known(
        _ app: String, speed: Double = 100, _ busy: (Pager) -> Void = { _ in }
    ) throws -> (seen: Seen, gone: Int) {
        let pager = Pager(Self.conversation(600, seed: 5), view: 33)
        pager.tells = app == "codex"
        pager.top -= 300
        let home = pager.top
        let stage = try Stage(pager, app: app)
        defer { stage.session.fleet.shutdown() }
        let up = Finger(name: "", speed: speed, seconds: 0.16, lets: true)
        let down = Finger(name: "", speed: -speed, seconds: 0.16, lets: true)
        var seen = try drag(up, stage, trip: 0.012)
        seen = try drag(down, stage, trip: 0.012, memory: seen.memory)
        #expect(pager.top == home)
        busy(pager)
        seen = try drag(up, stage, trip: 0.012, memory: seen.memory, lifted: 25)
        #expect(seen.wrong == 0, "\(seen.first)")
        return (seen, home - pager.top)
    }

    /// On a busy computer the program comes there seconds later. As long as it still
    /// comes the text does not go back to it.
    @Test(arguments: ["codex", "less"]) func theTextWaitsForASlowProgramThatStillComes(app: String) throws {
        let far = try known(app).gone
        #expect(far > 60)
        for (rows, pause, least) in [(8, 0.8, 6.0), (6, 0.8, 8.0), (4, 0.6, 9.0)] {
            let (seen, gone) = try known(app) { $0.slow = (pause, rows) }
            let name = "\(rows) rows every \(pause) s"
            #expect(seen.seconds > least, "\(name): \(seen.seconds) s")
            #expect(seen.back < 1.1, "\(name): \(seen.back) rows back")
            #expect(gone == far, "\(name)")
        }
    }

    /// One that stops on its way is not waited for, and after twelve seconds none is:
    /// the text goes to where the program stands.
    @Test func theTextGoesToASlowProgramThatDoesNotCome() throws {
        for left in [0, 6, 12, 24] {
            let (seen, gone) = try known("codex") { ($0.slow, $0.stops) = ((0.3, 3), left) }
            #expect(seen.seconds < 6.2 && gone == left, "after \(left) rows: \(gone), \(seen.seconds) s")
        }
        let far = try known("codex", speed: 60).gone
        let (seen, gone) = try known("codex", speed: 60) { $0.slow = (0.8, 2) }
        #expect((12.0...16).contains(seen.seconds) && gone < far, "\(gone) of \(far), \(seen.seconds) s")
    }

    /// The rest of a frame can be late, from a program that gets little of a busy
    /// computer, or where a part of it was lost on its way and is sent again. The rows
    /// that are there by then are no answer, however long it takes.
    @Test(arguments: ["claude-code", "codex"], [0.2...0.5, 1.5...3.0])
    func aFrameIsWaitedForHoweverLateItsRestIs(app: String, apart: ClosedRange<Double>) throws {
        let fingers = [
            Finger(name: "up and down", speed: 10, seconds: 2, turns: 1),
            Finger(name: "quickly", speed: 47, seconds: 0.6, lets: true, turns: 0.3, after: 0.3),
            Finger(name: "flung up", speed: 117, seconds: 0.12, lets: true, after: 0.3),
            Finger(name: "flung down", speed: -117, seconds: 0.12, lets: true, after: 0.06),
        ]
        for seed in 1...6 as ClosedRange<UInt64> {
            let trip = seed > 3 ? 0.09 : 0.012
            let text = Self.conversation(900, seed: seed)
            let pager = Pager(text, view: 33)
            pager.tells = true
            let stage = try Stage(app == "codex" ? pager : Claude(text, view: 33), app: app)
            defer { stage.session.fleet.shutdown() }
            let seen = try drag(
                fingers[0], then: Array(fingers[1...]), stage, trip: trip, cut: 0.05, apart: apart, lifted: 40)
            #expect(seen.wrong == 0, "text \(seed): \(seen.wrong) of \(seen.frames) frames: \(seen.first)")
        }
    }

    /// A program whose frames never end while the finger is down. `draws` writes what
    /// it shows once it has moved. Until the drag is over, at most 4 seconds after the
    /// finger was lifted: when that was.
    private func over(
        _ stage: Stage, _ pager: Pager, frames: Int, step: CGFloat, speed: Double, draws: @escaping () -> Void
    ) throws -> (wheel: ProgramScroll, after: Double) {
        let session = stage.session
        let wheel = try #require(session.start(nil))
        var time = 1.0
        func goesOn() -> Bool {
            time += 1.0 / 60
            if pager.due <= time { pager.draw() }
            let fed = session.screen.fed
            draws()
            if session.screen.fed != fed {
                if !session.screen.synchronized { wheel.frameEnded(now: time) }
                wheel.outputChanged(now: time)
            }
            let runs = session.display(wheel, at: time)
            for packet in session.pipe.received {
                pager.wheel(String(decoding: packet, as: UTF8.self).count { $0 == "M" }, at: time)
            }
            session.pipe.received = []
            return runs
        }
        for _ in 1...frames {
            wheel.move(step * Stage.row)
            #expect(goesOn())
        }
        wheel.release(speed: speed * Stage.row, now: time)
        let lifted = time
        while goesOn(), time < lifted + 4 {}
        return (wheel, time - lifted)
    }

    /// What goes on without an end to its frame never ends one. After a second it is
    /// read as it goes.
    @Test func aProgramThatNeverEndsAFrameIsReadOn() throws {
        let pager = Pager(Self.conversation(600, seed: 5), view: 33)
        let stage = try Stage(pager, app: "less")
        defer { stage.session.fleet.shutdown() }
        let top = pager.top
        let seen = try over(stage, pager, frames: 180, step: 0.1, speed: 0) {
            stage.feed("\u{1B}[?2026h" + stage.pieces(pager.grid)[0])
        }
        let place = Int(seen.wheel.place.rounded())
        #expect(place > 10 && pager.top == top - place, "\(place) rows, \(top - pager.top) of the program's")
        #expect(seen.after < 3, "\(seen.after) s")
    }

    /// The rest of a frame can stay away for good, as where its program has died. The
    /// drag is over in its time all the same.
    @Test(arguments: [0, 60.0]) func aFrameWhoseRestNeverComesHoldsNoDragUp(speed: Double) throws {
        let pager = Pager(Self.conversation(600, seed: 5), view: 33)
        pager.tells = true
        let stage = try Stage(pager, app: "codex")
        defer { stage.session.fleet.shutdown() }
        var (shown, died) = (pager.top, false)
        let seen = try over(stage, pager, frames: 100, step: 0.2, speed: speed) {
            guard !died, pager.top != shown else { return }
            shown = pager.top
            // Its last one: the upper rows are new, and the others will never be.
            died = pager.top < pager.count - 33 - 12
            stage.feed(stage.pieces(pager.grid, cut: died ? 12 : nil)[0])
        }
        #expect(died && seen.after < 3, "\(seen.after) s")
    }

    /// A program can be so late with its first answer that its text is taken to end
    /// there. The fling goes on once the rows come.
    @Test func aFlingGoesOnWithAVeryLateFirstAnswer() throws {
        let claude = Claude(Self.conversation(600, seed: 1), view: 33, cost: 0.7)
        let stage = try Stage(claude)
        defer { stage.session.fleet.shutdown() }
        let fling = Finger(name: "", speed: 60, seconds: 0.1, lets: true)
        let seen = try drag(fling, stage, trip: 0.012, lifted: 15)
        #expect(seen.wrong == 0, "\(seen.first)")
        #expect(claude.top <= claude.count - claude.view - 12, "\(claude.top)")
    }

    /// Claude Code writes on while the finger's first answer is on its way: what that took
    /// hold of stays under it.
    @Test func whatIsWrittenBeforeTheFirstAnswerStaysUnderTheFinger() throws {
        let claude = Claude(Self.conversation(900, seed: 7), view: 33, count: 700)
        let stage = try Stage(claude)
        defer { stage.session.fleet.shutdown() }
        let wheel = try #require(stage.session.start(nil))
        let before = stage.shown(wheel)
        wheel.move(2 * Stage.row)
        #expect(stage.session.display(wheel, at: 1.02))
        for time in [1.06, 1.1] {
            claude.count += 3
            claude.top += 3
            stage.feed(stage.pieces(claude.grid)[0])
            wheel.frameEnded(now: time)
            wheel.outputChanged(now: time)
            #expect(stage.session.display(wheel, at: time + 0.01))
            #expect(stage.shown(wheel) == before)
        }
    }

    /// Its own screen comes back between two of its frames, and not in the middle of one:
    /// that has new rows above old ones.
    @Test(arguments: 1...6 as ClosedRange<UInt64>) func itsOwnScreenComesBackWhole(seed: UInt64) throws {
        let claude = Claude(Self.conversation(900, seed: seed), view: 33, count: 600, every: 0.05)
        let stage = try Stage(claude)
        defer { stage.session.fleet.shutdown() }
        let up = Finger(name: "", speed: 25, seconds: 0.3 + Double(seed) * 0.011)
        let seen = try drag(up, stage, trip: 0.04, cut: 1, apart: 0.02...0.045)
        #expect(seen.wrong == 0, "\(seen.first)")
    }

    /// The first answer can come once the finger has turned: it is one all the same.
    @Test(arguments: [0.18, 0.3]) func aFingerThatTurnsBeforeTheFirstAnswerHoldsTheText(trip: Double) throws {
        let fingers: [Finger] = [
            .init(name: "up and down", speed: 25, seconds: 0.4, turns: 0.1),
            .init(name: "up and flung down", speed: 60, seconds: 0.23, lets: true, turns: 0.12),
            .init(name: "down and flung up", speed: -40, seconds: 0.25, lets: true, turns: 0.1),
        ]
        for finger in fingers {
            // Not at its end, where it could not go down.
            let stage = try Stage(Claude(Self.conversation(600, seed: 9), view: 20, from: 380))
            defer { stage.session.fleet.shutdown() }
            let seen = try drag(finger, stage, trip: trip)
            #expect(seen.wrong == 0, "\(finger.name): \(seen.wrong), \(seen.first)")
            #expect(seen.back < 1.1, "\(finger.name): \(seen.back) rows back")
            #expect(seen.step < 3.1, "\(finger.name): \(seen.step) rows in a frame")
        }
    }

    /// Whoever flings the text up while it still gives way beyond its end wants to
    /// go up, and does not stay with an answer that goes on there.
    @Test func aFlickAwayFromBeyondTheEndLeavesIt() throws {
        let claude = Claude(Self.conversation(900, seed: 7), view: 33, count: 300, every: 0.2)
        let stage = try Stage(claude)
        defer { stage.session.fleet.shutdown() }
        let pull = Finger(name: "", speed: -6, seconds: 1, lets: true, turns: 0.97, returns: 100)
        let seen = try drag(pull, stage, trip: 0.04)
        #expect(seen.wrong == 0 && seen.back < 1.1, "\(seen.first), \(seen.back) rows back")
        #expect(claude.top < claude.count - claude.view - 30, "\(claude.top) of \(claude.count)")
    }

    /// So it is where that end is known from an earlier drag, and nothing new comes to
    /// tell of it.
    @Test(arguments: ["claude-code", "less"]) func aFlickAwayFromFarBeyondAKnownEndLeavesIt(app: String) throws {
        let text = Self.conversation(900, seed: 7)
        let program: Program = app == "less" ? Pager(text, view: 33) : Claude(text, view: 33)
        let stage = try Stage(program, app: app)
        defer { stage.session.fleet.shutdown() }
        var seen = try drag(.init(name: "", speed: 25, seconds: 0.3), stage, trip: 0.04)
        seen = try drag(.init(name: "", speed: -60, seconds: 0.4), stage, trip: 0.04, memory: seen.memory)
        #expect(program.top == program.count - program.view)
        // Twenty rows beyond it, and up.
        let pull = Finger(name: "", speed: -100, seconds: 0.3, lets: true, turns: 0.25)
        seen = try drag(pull, stage, trip: 0.04, memory: seen.memory)
        #expect(seen.wrong == 0 && seen.back < 1.1, "\(seen.first), \(seen.back) rows back")
        #expect(program.top < program.count - program.view - 10, "\(program.top) of \(program.count)")
    }

    /// While Claude Code answers, its end goes on. Who comes back there stays with it.
    @Test(arguments: [0.2, 0.05]) func anAnswerGoesOnWhereTheFingerComesBackToItsEnd(every: Double) throws {
        let claude = Claude(Self.conversation(900, seed: 7), view: 33, count: 300, every: every)
        let stage = try Stage(claude)
        defer { stage.session.fleet.shutdown() }
        // A finger that pulls at the end does not take it away from there.
        var seen = try drag(.init(name: "", speed: -12, seconds: 0.5), stage, trip: 0.04)
        #expect(seen.wrong == 0 && claude.top == claude.count - claude.view, "\(seen.first)")
        seen = try drag(Finger.all[1], stage, trip: 0.04, memory: seen.memory)
        #expect(seen.wrong == 0 && claude.top < claude.count - claude.view, "\(seen.wrong): \(seen.first)")
        for _ in 0..<4 {
            seen = try drag(
                .init(name: "", speed: -200, seconds: 0.2, lets: true), stage, trip: 0.04, memory: seen.memory)
            #expect(seen.wrong == 0, "\(seen.first)")
        }
        #expect(claude.top == claude.count - claude.view)
        #expect(seen.seconds < 1.5, "\(seen.seconds)")
    }

    /// A finger that rests there, and trembles, leaves it to go on, and so does one
    /// that pulls a little toward where the new rows come.
    @Test(arguments: [0.1, -0.1, -0.3]) func anAnswerGoesOnUnderAFingerThatRestsAtItsEnd(_ way: Double) throws {
        let claude = Claude(Self.conversation(900, seed: 7), view: 33, count: 300, every: 0.05)
        let stage = try Stage(claude)
        defer { stage.session.fleet.shutdown() }
        let seen = try drag(.init(name: "", speed: way, seconds: 1), stage, trip: 0.04)
        #expect(claude.top == claude.count - claude.view, "\(claude.top) of \(claude.count)")
        #expect(way < -0.15 ? seen.packets.allSatisfy { $0.notches < 0 } : seen.packets.isEmpty)
    }

    @Test func aFingerThatComesDownInTheMiddleOfAFrameGoesByTheWholeOne() throws {
        let claude = Claude(Self.conversation(400, seed: 3), view: 33)
        let stage = try Stage(claude)
        defer { stage.session.fleet.shutdown() }
        claude.top -= 6
        let rows = claude.grid.enumerated().map { "\u{1B}[\($0 + 1);1H\($1.escaped)\u{1B}[K" }
        stage.session.screen.feed(Data(("\u{1B}[?2026h" + rows[..<16].joined()).utf8))
        let wheel = try #require(stage.session.start(nil))
        stage.session.screen.feed(Data((rows[16...].joined() + "\u{1B}[?2026l").utf8))
        wheel.frameEnded(now: 1)
        #expect(wheel.text.band == nil && wheel.text.place == 0)
        #expect(wheel.shows)
        let whole = wheel.painter.rows(of: stage.session.screen)
        #expect(zip(wheel.text.grid, whole).allSatisfy { $0.row == $1.row })
    }

    /// A frame comes in as many pieces as the program writes it in, and the display
    /// can fall between two of them: new rows stand above old ones then. That is no
    /// answer yet, in the first such frame of a drag and in any later one.
    @Test(arguments: ["claude-code", "codex"], [0.012, 0.09])
    func aFrameThatComesInPiecesIsReadOnceItIsWhole(app: String, trip: Double) throws {
        for seed in 1...4 as ClosedRange<UInt64> {
            let text = Self.conversation(700, seed: seed)
            let pager = Pager(text, view: 33)
            pager.tells = true
            let stage = try Stage(app == "codex" ? pager : Claude(text, view: 33), app: app)
            defer { stage.session.fleet.shutdown() }
            var memory: ProgramScroll.Memory?
            for finger in Finger.all {
                let seen = try drag(finger, stage, trip: trip, cut: 0.7, memory: memory)
                #expect(seen.wrong == 0, "\(finger.name): \(seen.wrong) of \(seen.frames) frames: \(seen.first)")
                memory = seen.memory
            }
        }
    }

    /// Over a line that is too narrow for all that the program draws the computer lets
    /// go of some of it, and sends its screen anew. The text goes on under the finger,
    /// and never goes back by itself.
    @Test(arguments: 1...12, [0.012, 0.09, 0.18])
    func aScreenThatComesAnewTakesNoTextAway(_ seed: Int, trip: Double) throws {
        var dice = Dice(state: UInt64(seed) &* 9_176 &+ 9)
        func finger() -> Finger {
            let seconds = 0.1 + dice.next() * 0.7
            let speed = [8.0, 25, 60, 120][dice.next(4)] * (dice.next(10) < 6 ? 1 : -1)
            return Finger(
                name: "", speed: speed, seconds: seconds, lets: dice.next(2) == 0,
                turns: dice.next(3) == 0 ? seconds * 0.6 : nil, after: 0.05 + dice.next() * 0.6)
        }
        let claude = Claude(Self.conversation(700, seed: UInt64(seed)), view: 33, from: 300, seed: UInt64(seed))
        let stage = try Stage(claude)
        defer { stage.session.fleet.shutdown() }
        var memory: ProgramScroll.Memory?
        var anew = 0
        for _ in 0..<3 {
            let seen = try drag(
                finger(), then: [finger(), finger()], stage, trip: trip, behind: 0.08, memory: memory, lifted: 9)
            #expect(seen.wrong == 0, "\(seen.wrong) of \(seen.frames) frames: \(seen.first)")
            #expect(seen.back < 1.1, "\(seen.back) rows back")
            (memory, anew) = (seen.memory, anew + seen.anew)
        }
        #expect(anew > 0)
        // One between two drags: the next knows at once what of it is text all the same.
        stage.anew(claude.grid) { memory?.over($0, in: $1) }
        let session = stage.session
        #expect(session.start(memory)?.text.band != nil && session.start()?.text.band == nil)
    }

    /// Pi has a scroll bar beside its text while that goes, and a moment longer. Its rows
    /// say the same with it and without, and it stands still.
    @Test(arguments: Finger.all, [0.012, 0.09])
    func aScrollBarIsNoPartOfTheText(_ finger: Finger, trip: Double) throws {
        let pi = Barred(Self.conversation(700, seed: 5), view: 33)
        pi.top -= 200
        let stage = try Stage(pi, app: "pi")
        defer { stage.session.fleet.shutdown() }
        var back = finger
        back.speed = -finger.speed
        var memory: ProgramScroll.Memory?
        for finger in [finger, back, finger] {
            let seen = try drag(finger, stage, trip: trip, memory: memory)
            #expect(seen.wrong == 0, "\(seen.wrong) of \(seen.frames) frames: \(seen.first)")
            // It comes to rest on a row that the program can show, which goes three with
            // each notch.
            #expect(seen.back < 1.6, "\(seen.back) rows back")
            memory = seen.memory
        }
    }

    /// Claude Code can be asked for rows and be silent for a while: the line stands
    /// still, or it has no more that way. The next finger finds the text held for so
    /// long, but a tap is the program's as soon as the text is at rest.
    @Test func aLineThatIsSilentHoldsNoTapBack() throws {
        let claude = Claude(Self.conversation(600, seed: 5), view: 33, from: 400)
        let stage = try Stage(claude)
        let session = stage.session
        defer { session.fleet.shutdown() }
        session.terminal.host?.latency = 20
        let wheel = try #require(session.start(nil))
        var (time, hears) = (1.0, true)
        func goesOn() -> Bool {
            time += 1.0 / 60
            while hears, claude.due <= time {
                claude.draw()
                stage.feed(stage.pieces(claude.grid)[0])
                wheel.frameEnded(now: time)
                wheel.outputChanged(now: time)
            }
            let runs = session.display(wheel, at: time)
            for packet in session.pipe.received { claude.wheel(Stage.notches(packet), at: time) }
            session.pipe.received = []
            return runs
        }
        for frame in 1...90 {
            if frame == 60 { hears = false }
            wheel.move(0.2 * Stage.row)
            #expect(goesOn() && !wheel.isStill)
        }
        wheel.release(speed: 0, now: time)
        let lifted = time
        var (stands, still) = (Double.infinity, Double.infinity)
        while goesOn(), time < lifted + 4 {
            if wheel.stands { stands = min(stands, time - lifted) }
            if wheel.isStill { still = min(still, time - lifted) }
        }
        // It stands before that: a finger that comes down then stops nothing.
        #expect(stands < 0.7 && stands < still, "\(stands) s")
        #expect(still < 1.2, "\(still) s")
        #expect((2.0...3.0).contains(time - lifted), "\(time - lifted) s")
    }

    @Test(arguments: Finger.all) func anyOtherProgramScrollsTheSameWay(_ finger: Finger) throws {
        let stage = try Stage(Pager(Self.conversation(500, seed: 5), view: 33), app: "less")
        defer { stage.session.fleet.shutdown() }
        let seen = try drag(finger, stage, trip: 0.04)
        #expect(seen.wrong == 0, "\(seen.wrong) of \(seen.frames) frames: \(seen.first)")
        #expect(seen.late <= 3.01 && abs(seen.way - seen.pulled) < (finger.lets ? 200 : 0.51), "\(seen.way)")
    }

    @Test func aMenuGetsANotchForEachRowOfTheFingerAndItsRowsStay() throws {
        for finger in [Finger.all[0], Finger.all[1]] {
            let menu = Menu(Self.conversation(200, seed: 5), view: 33)
            let stage = try Stage(menu, app: "fzf")
            defer { stage.session.fleet.shutdown() }
            let seen = try drag(finger, stage, trip: 0.04)
            #expect(seen.way == 0 && seen.wrong == 0)
            let rows = Int(finger.speed * finger.seconds)
            #expect((rows - 2...rows + 1).contains(menu.asked), "\(menu.asked) for \(rows)")
        }
    }
}
