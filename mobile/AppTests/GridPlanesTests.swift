import Foundation
import MoonshipBridge
import Testing
import UIKit

@testable import Moonship

/// Where a Terminal's rows stand while the keyboard comes and goes: the view
/// has its new height at once, its edge goes there in a moment, and the
/// computer's screen comes somewhere in between, or later.
@MainActor @Suite(.serialized) struct GridPlanesTests {
    /// Twenty columns and twelve rows, with `lines` written on them, and the
    /// cursor in one of them.
    private func screen(_ lines: [Int], cursor: Int) -> Screen {
        let screen = Screen(20, 12)
        screen.keepHistory()
        for line in lines { screen.feed(Data("\u{1b}[\(line + 1);1Hline \(line)".utf8)) }
        screen.feed(Data("\u{1b}[\(cursor + 1);8H".utf8))
        return screen
    }

    @Test(arguments: [
        (Array(0..<12), 11, 7),  // full, and written at its end
        ([0, 1, 2, 3], 3, 0),  // the blank rows below go
        (Array(0..<9), 8, 4),  // the blank ones, and four more
        (Array(0..<9) + [11], 8, 7),  // a line at the foot, and no blank ones under it
        (Array(0..<12), 2, 2),  // the cursor's row stays
        ([], 0, 0),
    ])
    func theRowsThatLeaveAndComeBackAreThoseTheEngineTakes(lines: [Int], cursor: Int, leaving: Int) {
        let screen = screen(lines, cursor: cursor)
        #expect(screen.standing(older: 0).leaving(5) == leaving)
        let first = screen.first
        screen.resize(20, 5)
        #expect(Int(screen.first - first) == leaving)
        // Taller again, as much of the history comes back as there is.
        let back = screen.standing(older: screen.first - screen.start).leaving(12)
        let low = screen.first
        screen.resize(20, 12)
        #expect(-Int(low - screen.first) == back)
    }

    @Test func rowsOfTheHistoryComeBackAsFarAsThereAreAny() {
        func full(_ older: UInt64) -> GridRows { GridRows(rows: 20, used: 20, cursor: 19, older: older) }
        #expect(full(500).leaving(38) == -18)
        #expect(full(7).leaving(38) == -7)
        #expect(full(0).leaving(38) == 0)
        #expect(full(.max).leaving(38) == -18)
        #expect(full(500).leaving(0) == 19)
    }

    // MARK: On a window whose clock stands still

    /// A Terminal with `lines` numbered lines on a computer, in a view that is
    /// `rows` rows and a bit high.
    @MainActor private final class Stage {
        let window: UIWindow
        let previous: UIWindow?
        let host: Computer
        let terminal: Terminal
        let grid = GridView()
        let cell: CGFloat
        let columns: UInt16
        private(set) var lines: Int
        /// What is left under the last row, less than one.
        static let spare: CGFloat = 7

        init(lines: Int, rows: Int, mode: ConnectionMode = .moonship) async throws {
            var scene: UIWindowScene?
            for _ in 0..<200 where scene == nil {
                scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
                if scene == nil { try await Task.sleep(for: .milliseconds(50)) }
            }
            let found = try #require(scene)
            previous = found.keyWindow
            window = UIWindow(windowScene: found)
            window.rootViewController = UIViewController()
            window.makeKeyAndVisible()
            host = Computer(
                Profile(name: "Studio", endpoint: .init(host: "host.invalid", user: "test"), mode: mode))
            host.state = .online
            terminal = Terminal(id: 1, host: host)
            let type = TypeSettings()
            let painter = GridPainter(theme: .dark, type: type, scale: 3)
            cell = painter.cell.height
            columns = 30
            self.lines = lines
            grid.frame = CGRect(
                x: 0, y: 60, width: 16 + painter.cell.width * 30.5, height: CGFloat(rows) * cell + 8 + Self.spare)
            window.addSubview(grid)
            answer(rows)
            grid.configure(terminal: terminal, active: true, theme: .dark, type: type)
            grid.layoutIfNeeded()
            CATransaction.flush()
            window.layer.speed = 0
            window.layer.timeOffset = 100
            CATransaction.flush()
        }

        isolated deinit {
            grid.releaseInput()
            window.isHidden = true
            window.rootViewController = nil
            previous?.makeKeyAndVisible()
        }

        /// The computer's screen, `rows` high: the last lines, and the cursor at their end.
        func answer(_ rows: Int) {
            let first = max(0, lines - rows)
            let text = (first..<lines).map { "line \($0)" }.joined(separator: "\r\n")
            terminal.ingest(.attached(columns, UInt16(rows), UInt64(text.utf8.count)))
            terminal.ingest(.numbered(UInt64(first)))
            terminal.ingest(.output(Data(text.utf8)))
            grid.layoutIfNeeded()
            CATransaction.flush()
        }

        /// The keyboard: room for `rows` rows from now on, and an edge that is there after a second.
        /// What stands over the view, `leaves` points of it, goes at once, or
        /// `along` with the edge.
        func give(_ rows: Int, leaves: CGFloat = 0, along: Bool = false) {
            if !along {
                grid.frame.origin.y -= leaves
                grid.frame.size.height += leaves
            }
            UIView.animate(withDuration: 1, delay: 0, options: .curveLinear) {
                if along { self.grid.frame.origin.y -= leaves }
                self.grid.frame.size.height = CGFloat(rows) * self.cell + 8 + Self.spare
            }
            grid.layoutIfNeeded()
            CATransaction.flush()
        }

        func at(_ time: Double) {
            window.layer.timeOffset = 100 + time
            CATransaction.flush()
        }

        /// The clock goes on, far past every motion.
        func end() async throws {
            window.layer.timeOffset = 0
            window.layer.speed = 1
            CATransaction.flush()
            for _ in 0..<40 where !planes.back.isHidden || planes.front.layer.animationKeys()?.isEmpty == false {
                try await Task.sleep(for: .milliseconds(50))
            }
        }

        /// The program goes on: this many lines more.
        func more(_ count: Int) {
            let text = (lines..<(lines + count)).map { "\r\nline \($0)" }.joined()
            lines += count
            terminal.ingest(.output(Data(text.utf8)))
            grid.layoutIfNeeded()
            CATransaction.flush()
        }

        var planes: (front: GridPlane, back: GridPlane) {
            let all = grid.subviews.compactMap { $0 as? GridPlane }
            return (all[1], all[0])
        }
        var edge: CGFloat { grid.layer.presentation()?.bounds.height ?? .nan }
        /// Where the line with this number is seen, by what is in front.
        func place(of line: Int) -> CGFloat {
            guard let live = terminal.live else { return .nan }
            return planes.front.top + CGFloat(line - Int(live.first)) * cell
        }
        var foot: CGFloat { place(of: lines) }
        /// Where the view's top is seen in the window.
        var brow: CGFloat { grid.layer.presentation()?.frame.minY ?? .nan }
    }

    @Test func theLastLineGoesUpWithTheEdgeAndNothingJumpsAsTheAnswerComes() async throws {
        let stage = try await Stage(lines: 100, rows: 30)
        #expect(stage.planes.front.top == 4 && stage.planes.back.isHidden)
        stage.give(16)
        for time in stride(from: 0.0, through: 0.4, by: 0.1) {
            stage.at(time)
            #expect(stage.foot <= stage.edge && stage.foot > stage.edge - stage.cell - 4, "at \(time)")
        }
        let before = stage.place(of: 95)
        let old = stage.planes.front
        stage.answer(16)
        #expect(stage.terminal.live?.first == 84)
        #expect(abs(stage.place(of: 95) - before) < 0.02)
        // The rows that the new screen has no more are still over it.
        #expect(stage.planes.back === old && !old.isHidden)
        #expect(abs(old.top + 14 * stage.cell - stage.planes.front.top) < 0.02)
        for time in stride(from: 0.5, through: 0.9, by: 0.1) {
            stage.at(time)
            #expect(stage.foot <= stage.edge && stage.foot > stage.edge - stage.cell - 4, "at \(time)")
            #expect(old.top <= 0)
        }
        try await stage.end()
        #expect(stage.planes.back.isHidden && stage.planes.front.top == 4)
        #expect(stage.planes.front.frame.height == stage.grid.bounds.height - 8)
    }

    @Test func theLastLineGoesDownWithTheEdgeAndTheHistoryIsOverItAlready() async throws {
        let stage = try await Stage(lines: 60, rows: 16)
        stage.more(40)
        stage.give(30)
        // Rows of the history that are here by now stand over the first one.
        #expect(stage.planes.back.screen?.first == 68 && !stage.planes.back.isHidden)
        for time in stride(from: 0.0, through: 0.4, by: 0.1) {
            stage.at(time)
            #expect(stage.foot <= stage.edge && stage.foot > stage.edge - stage.cell - 4, "at \(time)")
            #expect(abs(stage.planes.back.top + 16 * stage.cell - stage.planes.front.top) < 0.02)
        }
        let before = stage.place(of: 95)
        stage.answer(30)
        #expect(stage.terminal.live?.first == 70 && abs(stage.place(of: 95) - before) < 0.02)
        stage.at(0.9)
        #expect(stage.foot <= stage.edge && stage.foot > stage.edge - stage.cell - 4)
        try await stage.end()
        #expect(stage.planes.back.isHidden && stage.planes.front.top == 4)
    }

    /// A few lines stand at the top, and stay there.
    @Test func linesThatHaveRoomDoNotMove() async throws {
        let stage = try await Stage(lines: 5, rows: 30)
        stage.give(16)
        stage.at(0.5)
        #expect(stage.planes.front.top == 4 && stage.planes.back.isHidden)
        stage.answer(16)
        #expect(stage.planes.front.top == 4)
        stage.give(30)
        stage.at(0.8)
        #expect(stage.planes.front.top == 4)
    }

    /// The keyboard turns round on its way, before and after the answer.
    @Test func aKeyboardThatTurnsRoundOnItsWayMovesNothingByLeaps() async throws {
        let stage = try await Stage(lines: 100, rows: 30)
        stage.give(16)
        stage.at(0.4)
        var before = stage.place(of: 95)
        stage.give(30)
        #expect(abs(stage.place(of: 95) - before) < 0.02)
        stage.at(0.6)
        before = stage.place(of: 95)
        stage.give(16)
        #expect(abs(stage.place(of: 95) - before) < 0.02)
        stage.answer(16)
        #expect(abs(stage.place(of: 95) - before) < 0.02)
        stage.at(0.7)
        before = stage.place(of: 95)
        stage.give(30)
        #expect(abs(stage.place(of: 95) - before) < 0.02)
        #expect(stage.foot <= stage.edge)
        stage.answer(30)
        #expect(abs(stage.place(of: 95) - before) < 0.02)
        try await stage.end()
        #expect(stage.planes.front.top == 4 && stage.planes.back.isHidden)
    }

    /// The computer is slow, or away: the last rows are seen meanwhile, at
    /// their size, and a finger is on the row that is seen under it.
    @Test func whileTheComputerIsSilentTheLastRowsAreSeen() async throws {
        let stage = try await Stage(lines: 100, rows: 30)
        stage.give(16)
        try await stage.end()
        #expect(stage.terminal.live?.rows == 30 && stage.planes.front.top == 4 - 14 * stage.cell)
        #expect(abs(stage.foot - (stage.edge - 4 - Stage.spare)) < 0.02)
        // More lines come before the answer: they are written where they are seen.
        stage.more(1)
        #expect(stage.terminal.live?.first == 71)
        #expect(stage.planes.front.top == 4 - 14 * stage.cell)
        #expect(abs(stage.foot - (stage.edge - 4 - Stage.spare)) < 0.02)
        stage.answer(16)
        #expect(stage.planes.front.top == 4 && stage.planes.back.isHidden)
    }

    /// A plain shell has no computer to hear from: its screen is made lower
    /// and higher as it is, and its history is here.
    @Test func aPlainShellsRowsGoWithTheEdgeToo() async throws {
        let stage = try await Stage(lines: 60, rows: 30, mode: .shell)
        stage.terminal.live?.keepHistory()
        stage.more(40)
        func resized(_ rows: Int) async throws {
            for _ in 0..<100 where Int(stage.terminal.live?.rows ?? 0) != rows {
                try await Task.sleep(for: .milliseconds(20))
            }
            stage.grid.layoutIfNeeded()
            CATransaction.flush()
        }
        for (rows, first) in [(16, 84), (30, 70)] {
            stage.give(rows)
            stage.at(rows == 16 ? 0.3 : 0.5)
            let before = stage.place(of: 95)
            try await resized(rows)
            #expect(stage.terminal.live?.first == UInt64(first))
            #expect(abs(stage.place(of: 95) - before) < 0.02 && stage.foot <= stage.edge)
            // Over it are the rows of the history that come next.
            let (front, back) = stage.planes
            let page = try #require(back.screen)
            #expect(!back.isHidden && page !== stage.terminal.live)
            #expect(abs(back.top + CGFloat(UInt64(first) - page.first) * stage.cell - front.top) < 0.02)
        }
        try await stage.end()
        #expect(stage.planes.front.top == 4 && stage.planes.back.isHidden)
    }

    /// On a Duo's cover the tabs over a Terminal go as the keyboard comes, at
    /// once: the rows go up from where they stood, and come down to it.
    @Test(arguments: [100, 5], [false, true])
    func theRowsDoNotLeapWithWhatLeavesOverThem(lines: Int, along: Bool) async throws {
        let stage = try await Stage(lines: lines, rows: 30)
        let line = min(lines - 1, 95)
        let stood = stage.brow + stage.place(of: line)
        stage.give(16, leaves: 32, along: along)
        stage.at(0)
        #expect(abs(stage.brow + stage.place(of: line) - stood) < 0.02)
        stage.at(0.3)
        let before = stage.brow + stage.place(of: line)
        #expect(before < stood - 5)
        stage.answer(16)
        #expect(abs(stage.brow + stage.place(of: line) - before) < 0.02)
        stage.give(30, leaves: -32, along: along)
        #expect(abs(stage.brow + stage.place(of: line) - before) < 0.02)
        try await stage.end()
        stage.answer(30)
        #expect(abs(stage.brow + stage.place(of: line) - stood) < 0.02)
    }

    /// While the history is read the computer's screen stays as it is, and a
    /// page of it as high.
    @Test func aPageOfTheHistoryIsReadOverTheKeyboard() async throws {
        let stage = try await Stage(lines: 60, rows: 30, mode: .shell)
        let terminal = stage.terminal
        terminal.live?.keepHistory()
        stage.more(40)
        terminal.scroll(lines: -20)
        stage.grid.layoutIfNeeded()
        #expect(terminal.historyTop == 50 && stage.planes.front.top == 4)
        stage.give(16)
        for time in [0, 0.2, 0.7, 1] {
            stage.at(time)
            #expect(stage.foot <= stage.edge && stage.foot > stage.edge - stage.cell - 4)
        }
        try await stage.end()
        #expect(terminal.historyTop == 50 && terminal.live?.rows == 30)
        #expect(abs(stage.planes.front.top - (4 - 14 * stage.cell)) < 0.02)
        // A match in its upper rows comes down into sight, with the row over it.
        terminal.match = Match(first: Position(55, 0), last: Position(55, 6), index: 1, total: 1)
        stage.grid.setNeedsDisplay()
        stage.grid.layoutIfNeeded()
        #expect(abs(stage.planes.front.top - (4 - 4 * stage.cell)) < 0.02)
        stage.give(30)
        try await stage.end()
        #expect(terminal.historyTop == 50 && stage.planes.front.top == 4)
    }

    @Test func theFirstRowsOfAllCanBeReadOverTheKeyboard() async throws {
        let stage = try await Stage(lines: 60, rows: 30, mode: .shell)
        let terminal = stage.terminal
        terminal.live?.keepHistory()
        stage.more(40)
        let start = try #require(terminal.live?.start)
        terminal.scroll(lines: -500)
        stage.give(16)
        try await stage.end()
        #expect(terminal.historyTop == start && abs(stage.planes.front.top - (4 - 14 * stage.cell)) < 0.02)
        #expect(terminal.beginPan())
        // There is nothing older: what is over the view comes down, no further than its first row.
        stage.grid.move(5 * stage.cell, on: terminal)
        #expect(terminal.pages.top == start && abs(stage.planes.front.top - (4 - 9 * stage.cell)) < 0.02)
        stage.grid.move(40 * stage.cell, on: terminal)
        #expect(terminal.pages.top == start && stage.planes.front.top == 4)
        // The other way the page goes up first, and newer rows come after it.
        stage.grid.move(-14 * stage.cell, on: terminal)
        #expect(terminal.pages.top == start && abs(stage.planes.front.top - (4 - 14 * stage.cell)) < 0.02)
        stage.grid.move(-3 * stage.cell, on: terminal)
        #expect(terminal.pages.top == start + 3 && abs(stage.planes.front.top - (4 - 14 * stage.cell)) < 0.02)
        terminal.finishPan()
        stage.grid.layoutIfNeeded()
        #expect(terminal.historyTop == start + 3)
        #expect(abs(stage.planes.front.top - (4 - 14 * stage.cell)) < 0.02)
    }

    /// A screen that another viewer made wider is seen whole, as it was.
    @Test func aScreenOfAnotherWidthIsSeenWhole() async throws {
        let stage = try await Stage(lines: 100, rows: 16)
        let text = "wide"
        stage.terminal.ingest(.attached(120, 40, UInt64(text.utf8.count)))
        stage.terminal.ingest(.output(Data(text.utf8)))
        stage.grid.layoutIfNeeded()
        #expect(stage.planes.front.frame.minY == 4)
        #expect(stage.planes.front.frame.height == stage.grid.bounds.height - 8)
        stage.give(10)
        stage.at(0.5)
        #expect(stage.planes.front.frame.minY == 4 && stage.planes.back.isHidden)
        #expect(stage.planes.front.frame.height == stage.grid.bounds.height - 8)
    }
}
