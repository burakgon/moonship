import QuartzCore
import Testing
import UIKit

@testable import Moonship

/// Claude Code in full screen under a finger, as measured (2.1.357): how far a
/// notch of the wheel goes, in how many frames, and which words it lays over the
/// text and when. What the phone shows is read from its layers, line by line.
@MainActor @Suite(.serialized)
struct ProgramScrollTests {
    enum Row: Equatable {
        /// A row of the conversation.
        case text(Int)
        /// The last message, over the first row, and "Jump to bottom", over the last.
        case message, pill
        /// The prompt and what stands under it.
        case own(Int)

        var glides: Bool { if case .text = self { true } else { false } }
    }

    struct Grid: Equatable {
        var rows: [(row: Row, words: String)]
        static func == (a: Self, b: Self) -> Bool { a.rows.elementsEqual(b.rows, by: ==) }
    }

    /// The same numbers every time.
    struct Dice {
        var state: UInt64
        mutating func next() -> Double {
            state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
            return Double(state >> 33) / Double(1 << 31)
        }
    }

    /// Paragraphs, lists and tables: many rows are empty or like their neighbors.
    static func conversation(_ count: Int, seed: UInt64) -> [String] {
        var dice = Dice(state: seed)
        let words = "row word text screen finger first copy small quick window page note line part".split(
            separator: " ")
        func line(_ start: String, _ count: Int) -> String {
            start + (0..<count).map { _ in words[Int(dice.next() * Double(words.count))] }.joined(separator: " ")
        }
        var rows = [String]()
        while rows.count < count {
            switch Int(dice.next() * 5) {
            case 0, 1: for _ in 0..<Int(2 + dice.next() * 4) { rows.append(line("  ", 5)) }
            case 2: for _ in 0..<Int(2 + dice.next() * 4) { rows.append(line("  - ", 4)) }
            case 3: for _ in 0..<Int(3 + dice.next() * 5) { rows.append(line("  ", 1)) }
            default:
                rows.append("  ┌──────┬──────┐")
                for n in 0..<Int(2 + dice.next() * 3) {
                    if n > 0 { rows.append("  ├──────┼──────┤") }
                    rows.append("  │ \(100 + Int(dice.next() * 800))  │ \(100 + Int(dice.next() * 800))  │")
                }
                rows.append("  └──────┴──────┘")
            }
            rows.append("")
        }
        return Array(rows.prefix(count))
    }

    final class Claude {
        let text: [String]
        let view: Int
        private(set) var top: Int
        private var target: Int
        private var turned = 0
        private var direction = 0
        private var reach = 1.0
        private var last = -9.0
        private var next = 0.0
        /// When its words come over the text again; nil while they stand there.
        private var words: Double? = nil
        private var laid = false

        init(_ text: [String], view: Int) {
            self.text = text
            self.view = view
            top = text.count - view
            target = top
        }

        func wheel(_ notches: Int, at time: Double) {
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
                target = max(0, min(text.count - view, target + sign * Int(reach + 1e-9)))
            }
            next = max(next, time + 0.004)
        }

        /// When it draws again, if at all.
        var due: Double { min(top == target ? .infinity : next, words ?? .infinity) }

        func draw() -> Grid {
            if let words, words <= next || top == target {
                next = max(next, words)
                self.words = nil
                laid = true
                return grid
            }
            // It glides: three quarters of the way with every frame.
            let left = abs(target - top)
            top += (target > top ? 1 : -1) * min(left, max(4, left * 3 >> 2))
            if top == text.count - view {
                (words, laid) = (nil, false)
            } else if !laid, words == nil {
                words = next + 0.015
            }
            next += 0.0045
            return grid
        }

        var grid: Grid {
            var rows = (0..<view).map { (row: Row.text(top + $0), words: text[top + $0]) }
            if laid {
                rows[0] = (.message, "❯ my message")
                let under = Array(rows[view - 1].words.padding(toLength: 46, withPad: " ", startingAt: 0))
                rows[view - 1] = (.pill, under[..<8] + " Jump to bottom (ctrl+end) ↓ " + under[37...])
            }
            let line = String(repeating: "─", count: 46)
            let own = ["", line, "❯", line, "  ⏸ manual mode on"]
            rows += own.enumerated().map { (row: .own($0.offset), words: $0.element) }
            return .init(rows: rows)
        }
    }

    /// A line of the display: whose it is, which line of that row, and where the
    /// row stands in its own grid.
    struct Line {
        let row: Row
        let line: Int
        let home: Int
        let empty: Bool
    }

    struct Finger: CustomTestStringConvertible {
        var name: String
        /// Rows a second, and for how long.
        var speed: Double
        var seconds: Double
        var lets = false
        var turns: Double?
        var testDescription: String { name }

        static let all: [Self] = [
            .init(name: "slowly", speed: 8, seconds: 1.2),
            .init(name: "steadily", speed: 25, seconds: 0.8),
            .init(name: "quickly", speed: 60, seconds: 0.5),
            .init(name: "flung", speed: 120, seconds: 0.15, lets: true),
            .init(name: "there and back", speed: 25, seconds: 1.1, turns: 0.55),
        ]
    }

    /// What was wrong with the frames of one drag.
    struct Seen {
        var frames = 0
        /// Frames in which a row is cut or shown twice, rows are out of order, or
        /// a row of the program's own is not in its place.
        var cut = 0
        var mixed = 0
        var moved = 0
        /// The farthest that the text was from the finger, in rows.
        var astray = 0.0
        var packets = [(time: Double, notches: Int)]()
        var first = ""
    }

    @MainActor final class Stage {
        static let row: CGFloat = 18
        static let scale: CGFloat = 2
        let session: EngineTests.WheelSession
        let claude: Claude
        private var pictures = [ObjectIdentifier: (image: AnyObject, grid: Grid)]()
        private(set) var shown: Grid

        init(rows: Int, seed: UInt64) throws {
            claude = Claude(ProgramScrollTests.conversation(500, seed: seed), view: rows - 5)
            shown = claude.grid
            session = try .init(columns: 46, rows: UInt16(rows), height: CGFloat(rows) * Self.row)
            session.screen.feed(Data("\u{1B}[?1049h\u{1B}[?1002h\u{1B}[?1006h".utf8))
            feed(claude.grid)
        }

        func feed(_ grid: Grid) {
            let rows = grid.rows.enumerated().map { "\u{1B}[\($0 + 1);1H\($1.words)\u{1B}[K" }
            session.screen.feed(Data(("\u{1B}[?2026h" + rows.joined() + "\u{1B}[?2026l").utf8))
            shown = grid
        }

        /// Lines of the display from top to bottom.
        func lines() -> [Line?] {
            guard let base = session.canvas.layer.sublayers?.last, let parts = base.sublayers else { return [] }
            let tall = Int(Self.row * Self.scale)
            func source(_ layer: CALayer, in frame: CGRect, _ y: CGFloat) -> Line? {
                guard let contents = layer.contents as AnyObject?, y >= frame.minY, y < frame.maxY else { return nil }
                let key = ObjectIdentifier(contents)
                if pictures[key] == nil { pictures[key] = (contents, shown) }
                let rect = layer.contentsRect
                let part = rect.minY + (y - frame.minY) / frame.height * rect.height
                let line = Int(part * session.area.height * Self.scale)
                guard let rows = pictures[key]?.grid.rows, line / tall < rows.count else { return nil }
                let (row, words) = rows[line / tall]
                return Line(row: row, line: line % tall, home: line / tall, empty: words.isEmpty)
            }
            let clip = parts[parts.count - 1]
            return (0..<Int(session.area.height * Self.scale)).map { n in
                let y = (CGFloat(n) + 0.5) / Self.scale
                if y >= clip.frame.minY, y < clip.frame.maxY {
                    for layer in (clip.sublayers ?? []).reversed() {
                        if let found = source(layer, in: layer.frame, y - clip.frame.minY) { return found }
                    }
                    return nil
                }
                for edge in parts.dropLast() where edge.contents != nil {
                    if let found = source(edge, in: edge.frame, y) { return found }
                }
                return source(base, in: base.bounds, y)
            }
        }
    }

    /// One drag from the end of a conversation, 60 frames a second. `trip` is how
    /// long the way to the computer and back takes.
    private func drag(_ finger: Finger, rows: Int, trip: Double, seed: UInt64) throws -> Seen {
        let stage = try Stage(rows: rows, seed: seed)
        let (claude, session) = (stage.claude, stage.session)
        defer { session.fleet.shutdown() }
        session.terminal.host?.latency = trip * 1000
        let begin = CACurrentMediaTime()
        let wheel = try #require(session.start())
        var seen = Seen()
        var out = [(time: Double, notches: Int)]()
        var back = [(time: Double, grid: Grid)]()
        var way = 0.0
        var start: Double?
        var released = false
        let tall = Int(Stage.row * Stage.scale)
        for tick in 1...Int((finger.seconds + 2) * 60) {
            let time = Double(tick) / 60
            while let at = [out.first?.time ?? .infinity, claude.due].min(), at <= time {
                if let packet = out.first, packet.time <= claude.due {
                    claude.wheel(packet.notches, at: packet.time)
                    out.removeFirst()
                } else {
                    back.append((at + trip / 2, claude.draw()))
                }
            }
            while let grid = back.first, grid.time <= time {
                stage.feed(grid.grid)
                back.removeFirst()
                wheel.outputChanged()
            }
            if time < finger.seconds {
                let step = finger.speed / 60 * (finger.turns.map { time > $0 } == true ? -1 : 1)
                way += step
                #expect(wheel.move(step * Stage.row, terminal: session.terminal, now: begin + time))
            } else if !released {
                released = true
                wheel.release(speed: finger.lets ? finger.speed * Stage.row : 0, now: begin + time)
            }
            let running = wheel.frame(
                on: session.canvas, surface: session.surface, terminal: session.terminal, dt: 1 / 60, now: begin + time)
            for packet in session.pipe.received {
                // Every notch is a report of its own: 64 is up, 65 down.
                let text = String(decoding: packet, as: UTF8.self)
                let notches = text.count { $0 == "M" } * (text.contains("<64;") ? 1 : -1)
                out.append((time + trip / 2, notches))
                seen.packets.append((time, notches))
            }
            session.pipe.received = []
            guard running else { break }
            let lines = stage.lines()
            seen.frames += 1
            var (cut, mixed, moved) = (false, false, false)
            for (n, line) in lines.enumerated() {
                guard let line else { continue }
                // The last message comes in with the text's first rows.
                if !line.row.glides, line.row != .message, !line.empty, line.home * tall + line.line != n {
                    moved = true
                }
                guard n + 1 < lines.count, let next = lines[n + 1] else { continue }
                if next.row == line.row, next.line == line.line + 1 || line.empty { continue }
                // The text goes under the program's own rows at both ends.
                let ends = line.line == tall - 1 || line.empty || !next.row.glides
                let begins = next.line == 0 || next.empty || !line.row.glides
                if !ends || !begins {
                    cut = true
                    if seen.first.isEmpty { seen.first = "\(time): \(line), then \(next) at line \(n)" }
                }
                if case .text(let a) = line.row, case .text(let b) = next.row, b != a + 1 { mixed = true }
            }
            if cut { seen.cut += 1 }
            if mixed { seen.mixed += 1 }
            if moved { seen.moved += 1 }
            // Which row of the conversation stands at the top of the display.
            if time < finger.seconds, let n = lines.firstIndex(where: { $0?.row.glides == true }),
                let line = lines[n], case .text(let row) = line.row
            {
                let place = Double(row) + Double(line.line - n) / Double(tall)
                if start == nil { start = place }
                seen.astray = max(seen.astray, abs((start ?? place) - place - way))
            }
        }
        return seen
    }

    @Test(arguments: Finger.all, [0.012, 0.18])
    func everyFrameShowsWholeRowsInOrderAndTheProgramsOwnInPlace(_ finger: Finger, trip: Double) throws {
        for (rows, seed) in [(24, 7), (24, 77), (14, 11)] as [(Int, UInt64)] {
            let seen = try drag(finger, rows: rows, trip: trip, seed: seed)
            #expect(seen.frames > 10)
            #expect(seen.cut == 0, "\(seen.cut) of \(seen.frames) frames: \(seen.first)")
            #expect(seen.mixed == 0)
            #expect(seen.moved == 0)
        }
    }

    @Test func aQuickFingerKeepsItsTextUnderIt() throws {
        let seen = try drag(Finger.all[2], rows: 24, trip: 0.012, seed: 7)
        // Claude Code goes up to six rows a notch where they come within 40 ms
        // of each other: the text was 66 rows away after half a second.
        #expect(seen.astray < 6)
        #expect(seen.packets.count > 6)
        for (a, b) in zip(seen.packets, seen.packets.dropFirst()) { #expect(b.time - a.time > 0.044) }
    }
}
