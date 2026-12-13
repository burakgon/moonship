import MoonshipBridge
import SwiftUI
import Testing

@testable import Moonship

struct FloatingTests {
    @Test func fullScreenUsesTheUnobstructedSideOfTheCamera() {
        let size = CGSize(width: 466, height: 644)
        let camera = CGRect(x: 393, y: 21, width: 52, height: 52)
        let area = PresentationFrame(size: size, avoiding: [camera]).bounds
        #expect(area == CGRect(x: 0, y: 73, width: 466, height: 571))
        #expect(!area.intersects(camera))
        let phone = PresentationFrame(size: size, avoiding: [camera], source: CGSize(width: 390, height: 800))
        #expect(phone.bounds == CGRect(x: 0, y: 0, width: 393, height: 644))
        let browser = PresentationFrame(size: size, avoiding: [camera], source: CGSize(width: 1600, height: 900))
        #expect(browser.bounds == area)
        #expect(PresentationFrame(size: size, avoiding: []).bounds == CGRect(origin: .zero, size: size))
    }

    @Test func fullScreenControlsAvoidSystemGesturesAndTheFold() throws {
        let size = CGSize(width: 804, height: 520)
        let display = CGRect(origin: .zero, size: size)
        let strip = CGRect(x: 0, y: 250, width: size.width, height: 20)
        let hinge = try #require(DisplayDivision(frame: strip, in: size, minimum: .init(width: 110, height: 112)))
        for width in [CGFloat(44), 94] {
            let bar = CGSize(width: width, height: 44)
            let track = ControlTravel(view: size, measured: bar, division: hinge)
            for x in [CGFloat(-120), 220, 520, 1050] {
                for y in stride(from: CGFloat(-200), through: 750, by: 9) {
                    let anchor = track.snap(CGPoint(x: x, y: y))
                    let rect = CGRect(origin: track.origin(anchor), size: bar)
                    #expect(display.contains(rect) && !strip.intersects(rect))
                    #expect(rect.minY >= 54 && rect.minX >= 10)
                }
            }
        }
    }

    @Test func anchorsRemainInsideEachFoldAndAboveTheKeyboard() throws {
        for size in [
            CGSize(width: 951, height: 482), CGSize(width: 594, height: 324), CGSize(width: 322, height: 138),
            CGSize(width: 238, height: 40), CGSize(width: 934, height: 740),
        ] {
            let vertical = DisplayDivision(
                frame: .init(x: size.width * 0.42, y: 0, width: 4, height: size.height), in: size,
                minimum: .init(width: 1, height: 1))
            let horizontal = DisplayDivision(
                frame: .init(x: 0, y: size.height * 0.41, width: size.width, height: 5), in: size,
                minimum: .init(width: 1, height: 1))
            for fold: DisplayDivision? in [vertical, horizontal, nil] {
                for bits in 0..<8 {
                    let p = FloatingPosition(left: bits & 1 == 0, top: bits & 2 == 0)
                    let result = FloatingFrame(position: p, minimized: bits & 4 != 0, size: size, division: fold)
                    let r = result.frame
                    #expect(r.width > 0 && r.height > 0 && CGRect(origin: .zero, size: size).contains(r))
                    if bits & 4 != 0 || result.compact { #expect(r.height <= 46) }
                    if let fold {
                        if fold.horizontal {
                            #expect(p.left ? r.maxX <= fold.firstEnd : r.minX >= fold.secondStart)
                        } else {
                            #expect(p.top ? r.maxY <= fold.firstEnd : r.minY >= fold.secondStart)
                        }
                    }
                    let anchor = p.moved(
                        to: .init(x: p.left ? 0 : size.width, y: p.top ? 0 : size.height), in: size, division: fold)
                    #expect(anchor == p)
                }
            }
        }
    }

    @Test @MainActor func backgroundAndMinimizeRetireTheFloatingStream() throws {
        let host = Computer(
            Profile(name: "Workspace", endpoint: .init(host: "test.invalid", user: "tester"), mode: .moonship))
        let focused = Terminal(id: 1, host: host)
        let other = Terminal(id: 2, host: host)
        host.layout.rows = [.terminal(1), .terminal(2)]
        host.terminals = [1: focused, 2: other]
        host.selected = 1
        host.state = .online
        host.showing = true
        host.reconcile()
        #expect(host.visible == [1])
        focused.ready = true
        other.ready = true
        let initial = GridSize(columns: 100, rows: 40, cellWidth: 8, cellHeight: 16, colors: [])
        other.grid = initial
        host.floatTerminal(other)
        #expect(host.visible == [1, 2] && host.selected == 1)
        #expect(other.previewOnly && !other.inputReady && focused.inputReady)
        other.fit(.init(columns: 8, rows: 2, cellWidth: 1, cellHeight: 1, colors: []))
        #expect(other.grid == initial)
        host.minimized = true
        host.reconcile()
        #expect(host.visible == [1] && host.floatingPreview === other)
        host.minimized = false
        host.reconcile()
        #expect(other.previewOnly && host.visible == [1, 2])
        host.active(false)
        #expect(host.visible == [1] && !other.inputReady && !focused.inputReady)
        host.active(true)
        host.reconcile()
        #expect(host.floatingPreview === other && host.visible == [1, 2])
        host.terminals[2] = Terminal(id: 2, host: host)
        host.reconcile()
        #expect(host.visible == [1] && host.floating == nil)
        host.floatTerminal(other)
        #expect(host.floating == nil)
    }

    @Test @MainActor func tradingPlacesNeverReordersPanesOrSendsInput() throws {
        let host = Computer(
            Profile(name: "Workspace", endpoint: .init(host: "test.invalid", user: "tester"), mode: .tmux))
        let a = host.shells.add(.init(program: .tmux, session: "a"))
        let b = host.shells.add(.init(program: .tmux, session: "b"), beside: a, side: .right)
        host.state = .online
        host.showing = true
        host.expanded = true
        host.syncShells()
        let first = try #require(host.terminals[a])
        let second = try #require(host.terminals[b])
        let rows = host.layout.rows
        first.draft = "unsent"
        first.ready = true
        second.ready = true
        #expect(host.group?.ids == [a, b])
        host.floatTerminal(second)
        #expect(host.group?.ids == [a] && host.floatingPreview === second && second.previewOnly)
        host.exchangeFloating(second)
        #expect(host.selected == b && first.previewOnly && !second.previewOnly)
        #expect(host.layout.rows == rows && first.draft == "unsent" && !first.inputRejected)
        host.exchangeFloating(second)
        #expect(host.selected == b && host.floatingPreview === first)
        host.stopFloating()
        #expect(host.floating == nil && host.visible == [b] && host.layout.rows == rows)
        host.zoomed = false
        host.reconcile()
        #expect(host.visible == [a, b] && !first.previewOnly)
    }
}
