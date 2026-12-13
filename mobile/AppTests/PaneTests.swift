import MoonshipBridge
import SwiftUI
import Testing

@testable import Moonship

struct PaneTests {
    @Test func switchingFocusNeverReordersSidebarCardsOrMovesHelpersToTheEnd() {
        var sidebar = Sidebar()
        sidebar.rows = [
            .terminal(9), .split(horizontal: false, children: [.terminal(6), .terminal(8)], weights: [1, 2]),
            .terminal(1), .terminal(5),
        ]
        sidebar.parents = [3: 6, 4: 3, 7: 8, 12: 1]
        sidebar.pins = [9]
        for focus in sidebar.ordered {
            sidebar.focus = focus
            let cards = TerminalTab.tabs(sidebar)
            #expect(cards.map(\.members) == [[9], [6, 8], [3], [4], [7], [1], [12], [5]])
            #expect(cards.map(\.id) == sidebar.ordered.filter { $0 != 8 })
        }
    }

    @Test func subpixelVariationAtTouchDownCannotReverseTheZoom() {
        #expect(!TerminalMagnification.hasDirection(1.000043))
        #expect(!TerminalMagnification.hasDirection(0.99995))
        #expect(TerminalMagnification.hasDirection(0.998))
        #expect(TerminalMagnification.hasDirection(1.002))
    }

    @Test func dividerGripFavorsSelectionAndSkipsTheScrolledOutTiles() {
        let left = CGRect(x: 0, y: 0, width: 77, height: 90)
        let right = left.offsetBy(dx: 82, dy: 0)
        let card = left.union(right)
        let boxes: [TerminalID: CGRect] = [1: left, 2: right, 3: right.offsetBy(dx: 82, dy: 0)]
        let clips: [TerminalID: CGRect] = [1: card, 2: card, 3: card]
        func pick(_ x: CGFloat, _ id: TerminalID = 2) -> (id: TerminalID, divider: Bool)? {
            TabPanes.target(at: CGPoint(x: x, y: 42), frames: boxes, clips: clips, selected: id)
        }
        #expect(pick(64)?.id == 1)
        #expect(pick(76)?.id == 2)
        #expect(pick(79)?.id == 2)
        #expect(pick(79)?.divider == true)
        #expect(pick(79, 1)?.id == 1)
        #expect(pick(79, 3)?.id == 1)
        #expect(pick(83, 1)?.id == 1)
        #expect(pick(97, 1)?.id == 2)
        #expect(pick(97)?.divider == false)
        #expect(pick(163)?.divider == false)
        #expect(pick(175) == nil)
    }

    @Test func compactWindowsKeepSplitPreviewsAndOnlyOneWorkingTerminal() {
        let split = Pane.split(horizontal: true, children: [.terminal(1), .terminal(2)], weights: [2, 1])
        var tree = Sidebar()
        tree.rows = [split, .terminal(3)]
        tree.parents = [4: 2]
        let cards = TerminalTab.tabs(tree)
        #expect(cards.map(\.members) == [[1, 2], [4], [3]])
        let tiles = TabPanes(cards[0].tree, size: .init(width: 280, height: 176)).tiles
        #expect(tiles[0].frame.maxX < tiles[1].frame.minX)
        #expect(
            tiles[0].frame.width == tiles[1].frame.width * 2
                || abs(tiles[0].frame.width - tiles[1].frame.width * 2) < 0.0001)
        #expect(PaneSlide.finish(progress: 160 / 872, speed: 1.096, extent: 872))
        #expect(!PaneSlide.finish(progress: 62 / 872, speed: 0, extent: 872))
        #expect(tree.rows.first == split)
        #expect(!PaneSpace.permitsSplit(.init(width: 466, height: 678)))
        #expect(!PaneSpace.permitsSplit(.init(width: 944, height: 431)))
        #expect(PaneSpace.permitsSplit(.init(width: 852, height: 656)))
    }

    @Test func oneFingerMovesPageWithTouchAndPreservesScrollAndBackEdge() {
        let rect = CGRect(x: 0, y: 51, width: 380, height: 539)
        let origin = CGPoint(x: 182, y: 222)
        func pick(_ x: CGFloat, _ y: CGFloat, scrolls: Bool = true, start: CGPoint? = nil) -> Side? {
            PaneSlide.direction(
                translation: .init(x: x, y: y), start: start ?? origin, size: rect.size, scrollable: scrolls,
                atLiveBottom: false)
        }
        #expect(pick(12, 1) == .left)
        #expect(pick(-12, -1) == .right)
        #expect(pick(12, 1, start: .init(x: 6, y: 155)) == nil)
        #expect(pick(4, 11) == nil)
        #expect(pick(4, -11) == nil)
        #expect(pick(4, -11, start: .init(x: 353, y: 145)) == .down)
        #expect(pick(-2, 10, scrolls: false) == .up)
        #expect(pick(-2, -10, scrolls: false) == .down)
        #expect(pick(6, 6, scrolls: false) == nil)
        #expect(PaneSlide.finish(progress: 0.36, speed: 0))
        #expect(!PaneSlide.finish(progress: 0.36, speed: -1.1))
        #expect(PaneSlide.finish(progress: 0.13, speed: 1.9))
        #expect(!PaneSlide.finish(progress: 0.02, speed: 5))
        for side in Side.allCases {
            let slide = PaneSlide(tree: .terminal(1), from: 1, to: 2, side: side, frame: rect)
            let d = slide.extent * slide.sign * 0.43
            let delta = CGPoint(x: slide.horizontal ? d : 0, y: slide.horizontal ? 0 : d)
            let pose = PinchPose(progress: slide.projected(delta))
            let first = PinchGeometry.frame(rect, slide.displaced(rect, entering: false), pose)
            let second = PinchGeometry.frame(slide.displaced(rect, entering: true), rect, pose)
            #expect(abs(first.minX - rect.minX - delta.x) < 0.001)
            #expect(abs(first.minY - rect.minY - delta.y) < 0.001)
            #expect(!first.intersects(second))
            #expect(first.size == rect.size && second.size == rect.size)
        }
    }

    @Test func pinchingTracksEachIntermediateDistanceAndReturnsAtTheSameRate() {
        var previous: CGFloat = -1
        for step in 0...80 {
            let scale = CGFloat(1) - CGFloat(step) / 160
            let forward = TerminalMagnification(scale: scale, velocity: 0, direction: .overview)
            let reverse = TerminalMagnification(scale: 1 / scale, velocity: 0, direction: .pane)
            #expect(forward.progress > previous)
            #expect(abs(forward.progress - reverse.progress) < 0.0001)
            #expect(forward.commit == reverse.commit)
            previous = forward.progress
        }
        #expect(!TerminalMagnification(scale: .nan, velocity: .infinity, direction: .pane).commit)
        #expect(!TerminalMagnification(scale: 0.995, velocity: -5, direction: .overview).commit)
        #expect(TerminalMagnification(scale: 0.55, velocity: 0, direction: .overview).commit)
        #expect(TerminalMagnification(scale: 1.23, velocity: 4, direction: .pane).commit)
    }

    @Test func previewsFollowNestedSplitWeightsAndIncludeIndividualHelpers() {
        var sidebar = Sidebar()
        let group = Pane.split(
            horizontal: true,
            children: [
                .terminal(1),
                .split(horizontal: false, children: [.terminal(2), .terminal(3)], weights: [1, 2]),
            ], weights: [1, 3])
        sidebar.rows = [.terminal(4), group]
        sidebar.parents[5] = 2
        let tabs = TerminalTab.tabs(sidebar)
        #expect(tabs.map(\.members) == [[4], [1, 2, 3], [5]])
        #expect(sidebar.rows.first == .terminal(4))
        let frames = TabPanes(group, size: CGSize(width: 405, height: 305)).tiles
        #expect(frames.map(\.id) == [1, 2, 3])
        #expect(
            frames.map(\.frame) == [
                CGRect(x: 0, y: 0, width: 100, height: 305),
                CGRect(x: 105, y: 0, width: 300, height: 100), CGRect(x: 105, y: 105, width: 300, height: 200),
            ])
        for width in [108, 210, 300] {
            let size = CGSize(width: width, height: 92)
            let tiles = TabPanes(group, size: size).tiles
            for tile in tiles {
                #expect(CGRect(origin: .zero, size: size).contains(tile.frame))
                #expect(!tiles.contains { $0.id != tile.id && $0.frame.intersects(tile.frame) })
            }
        }
    }

    @Test func denseSplitsRetainEverySessionAndFitTheirControls() throws {
        let tree = Pane.split(
            horizontal: true,
            children: (1...7).map { .terminal(UInt32($0)) }, weights: [2, 1, 3, 1, 1, 1, 2])
        let cover = CGSize(width: 372, height: 480)
        let small = try #require(CompactPanes(tree, in: cover, division: nil, advance: 9))
        #expect(small.sections.count == 1)
        #expect(small.sections[0].rows.height == cover.height)
        let size = CGSize(width: 830, height: 474)
        let crease = CGRect(x: 381, y: 0, width: 28, height: 474)
        let division = try #require(DisplayDivision(frame: crease, in: size, minimum: PaneFrames.minimum))
        let nested = Pane.split(horizontal: true, children: [tree, .terminal(8)], weights: [1, 1])
        let book = try #require(CompactPanes(nested, in: size, division: division, advance: 9))
        #expect(book.sections.count == 2)
        #expect(book.sections.allSatisfy { !$0.frame.intersects(crease) })
        for (layout, expected) in [(small, tree.ids), (book, nested.ids)] {
            #expect(layout.sections.flatMap { $0.rows.items.map(\.id) } == expected)
            for section in layout.sections {
                for item in section.rows.items {
                    #expect(item.frame.width >= 145 && item.frame.height >= 116)
                    #expect(!section.rows.items.contains { $0.id != item.id && $0.frame.intersects(item.frame) })
                }
            }
        }
        #expect(CompactPanes(tree, in: .init(width: 1690, height: 735), division: nil, advance: 8) == nil)
    }

    @Test func splitZoomIncludesEveryVisiblePaneAndTracksTheKeyboard() {
        let tree = Pane.split(
            horizontal: true, children: (1...7).map { .terminal(UInt32($0)) }, weights: [2, 1, 1, 1, 1, 1, 2])
        let view = CGSize(width: 370, height: 225)
        let preview = CompactPanes.preview(tree, in: view, division: nil, advance: 9, focused: 7)
        #expect(preview.last?.id == 7)
        #expect(preview.last?.frame.maxY == view.height)
        #expect(!preview.contains { $0.id == 1 })
        #expect(preview.allSatisfy { CGRect(origin: .zero, size: view).contains($0.frame) })
        let split = Pane.split(horizontal: true, children: [.terminal(1), .terminal(2)], weights: [1, 3])
        let small = TabPanes(split, size: .init(width: 31, height: 22), diagram: true)
        #expect(small.tiles[1].frame.width == 3 * small.tiles[0].frame.width)
        let visible = CGRect(x: 0, y: 80, width: 400, height: 400)
        let tile = CGRect(x: 12, y: -520, width: 376, height: 950)
        let stage = PinchGeometry(start: visible, end: tile, origin: .init(x: 50, y: 222))
        #expect(PinchGeometry.frame(visible, tile, .rest) == visible)
        #expect(PinchGeometry.frame(visible, tile, .init(progress: 1)) == tile)
        #expect(stage.relative(visible) == tile)
    }

    @Test func translatedPinchKeepsItsAnchorAndSplitSeamAtEverySample() {
        let start = CGRect(x: 0, y: 80, width: 320, height: 480)
        let end = CGRect(x: 60, y: 15, width: 128, height: 160)
        let finger = CGPoint(x: 160, y: 320)
        let geometry = PinchGeometry(start: start, end: end, origin: finger)
        let sibling = start.offsetBy(dx: start.width, dy: 0)
        for index in 0...120 {
            let p = CGFloat(index) / 120
            let moved = CGPoint(x: finger.x + 30 * p, y: finger.y - 21 * p)
            let offset = geometry.follow(moved, progress: p)
            let pose = PinchPose(progress: p, offset: offset)
            let box = PinchGeometry.frame(start, end, pose)
            let neighbor = PinchGeometry.frame(sibling, geometry.relative(sibling), pose)
            #expect(abs(box.maxX - neighbor.minX) < 0.0001)
            #expect(abs(box.midX - moved.x - (end.midX - finger.x) * p * p) < 0.0001)
            #expect(abs(box.midY - moved.y - (end.midY - finger.y) * p * p) < 0.0001)
            let reverse = PinchGeometry.frame(end, start, .init(progress: 1 - p, offset: offset))
            #expect(abs(box.minX - reverse.minX) < 0.0001)
            #expect(abs(box.height - reverse.height) < 0.0001)
        }
    }

    @Test func releaseIsContinuousOnInterruptionAndIndependentOfFrameRate() {
        let grip = PinchPose(progress: 0.47, offset: CGSize(width: 7, height: -24))
        for commit in [true, false] {
            let spring = PinchRelease(
                initial: grip, speed: commit ? 1.3 : -1.3,
                drift: .init(width: 45, height: 12), commit: commit, time: 0.35, start: 100)
            #expect(abs(spring.sample(at: 100).progress - grip.progress) < 0.0001)
            var previous = grip
            for frame in 1...24 {
                let sample = spring.sample(at: 100 + Double(frame) / 60)
                #expect(sample == spring.sample(at: 100 + Double(frame * 2) / 120))
                #expect(
                    abs(sample.progress - spring.goal) < abs(previous.progress - spring.goal) || sample == spring.end)
                let resume = TerminalMagnification(scale: 1, velocity: 0, direction: .pane, from: sample.progress)
                #expect(resume.progress == sample.progress)
                previous = sample
            }
            #expect(previous == spring.end)
        }
        #expect(!TerminalMagnification.finish(0.6, -3))
        #expect(TerminalMagnification.finish(0.26, 3))
    }

    @Test func oversizedTabsHaveBalancedReachableGroupsWithoutChangingTheOriginal() throws {
        for n in [1, 2, 7, 12, 13, 24, 25, 97] {
            let items = (1...n).map { Pane.terminal(TerminalID($0)) }
            let tree = Pane.split(horizontal: true, children: items, weights: Array(repeating: 1, count: n))
            var sidebar = Sidebar()
            sidebar.rows = [tree]
            let tabs = TerminalTab.tabs(sidebar)
            #expect(tabs.flatMap(\.members) == tree.ids)
            #expect(tabs.allSatisfy { $0.members.count <= 12 && !$0.members.isEmpty })
            for tab in tabs {
                let final = try #require(tab.members.last)
                #expect(sidebar.mobileGroup(containing: final) == tab.tree)
            }
            #expect(sidebar.rows == [tree])
        }
    }

    @Test func aDrawingAndItsGuideStayOnSeparateSurfaces() throws {
        let portrait = StrokeArea(size: .init(width: 375, height: 597), division: nil)
        #expect(portrait.guide == nil && portrait.pad == CGRect(x: 0, y: 0, width: 375, height: 597))
        let size = CGSize(width: 890, height: 576)
        for gap in [CGRect(x: 430, y: 0, width: 22, height: 576), CGRect(x: 0, y: 246, width: 890, height: 14)] {
            let division = try #require(DisplayDivision(frame: gap, in: size, minimum: StrokeArea.minimum))
            let deck = StrokeArea(size: size, division: division)
            let guide = try #require(deck.guide)
            #expect(!deck.pad.intersects(gap) && !guide.intersects(gap) && !guide.intersects(deck.pad))
            #expect(deck.pad.width >= 204 && deck.pad.height >= 166)
            #expect(deck.pad.maxX == size.width && deck.pad.maxY == size.height)
        }
        let landscape = StrokeArea(size: CGSize(width: 746, height: 310), division: nil)
        #expect(landscape.guide != nil && landscape.pad.width > 400)
    }

    @Test func threeSiblingsUseTheNearestBoundaryAndKeepTheirOrder() throws {
        let size = CGSize(width: 800, height: 500)
        let fold = try #require(
            DisplayDivision(
                frame: .init(x: 390, y: 0, width: 20, height: 500), in: size, minimum: PaneFrames.minimum))
        let weights: [UInt64] = [2, 1, 1]
        let original = PaneFrames(horizontal: true, weights: weights, in: size, division: nil)
        #expect(original.handles == [400, 600])
        let folded = PaneFrames(horizontal: true, weights: weights, in: size, division: fold)
        #expect(folded.handles.isEmpty)
        #expect(
            folded.frames == [
                .init(x: 0, y: 0, width: 386, height: 500),
                .init(x: 414, y: 0, width: 386, height: 247.5),
                .init(x: 414, y: 252.5, width: 386, height: 247.5),
            ])
        let reversed = PaneFrames(horizontal: false, weights: [1, 1, 2], in: size, division: fold)
        #expect(reversed.frames[2] == .init(x: 414, y: 0, width: 386, height: 500))
        #expect(reversed.frames[0].maxY < reversed.frames[1].minY)
    }

    @Test func unevenGroupsStayInsideBothScreensEvenInTabletopMode() throws {
        let size = CGSize(width: 700, height: 520)
        let fold = try #require(
            DisplayDivision(
                frame: .init(x: 0, y: 219, width: 700, height: 2), in: size, minimum: PaneFrames.minimum))
        for weights: [UInt64] in [[1, 1], [1, 1000, 1], [1, .max, .max, 1], Array(repeating: 1, count: 12)] {
            let layout = PaneFrames(horizontal: true, weights: weights, in: size, division: fold)
            #expect(layout.frames.count == weights.count && layout.handles.isEmpty)
            #expect(layout.frames.first?.minY == 0 && layout.frames.last?.maxY == 520)
            for (index, frame) in layout.frames.enumerated() {
                #expect(frame.width >= 1 && frame.height >= 1)
                #expect(frame.maxY <= fold.firstEnd || frame.minY >= fold.secondStart)
                #expect(frame.minX >= 0 && frame.maxX <= 700.001)
                #expect(!layout.frames.prefix(index).contains(where: { $0.intersects(frame) }))
            }
        }
    }

    @Test func repeatedSplitPreservesUsefulLinesWithoutChangingWideLayouts() {
        let weights: [UInt64] = [2, 1, 1]
        let phone = PaneFrames(
            horizontal: true, weights: weights, in: CGSize(width: 814, height: 500),
            division: nil, advance: 8)
        #expect(phone.frames.allSatisfy { $0.width >= 8 * 29 + 12 })
        #expect(phone.handles.count == 2)
        #expect(phone.frames[0].width > phone.frames[1].width)
        #expect(phone.frames[1].width == phone.frames[2].width)
        #expect(phone.frames.last?.maxX == 811.5)
        let wide = PaneFrames(
            horizontal: true, weights: weights, in: CGSize(width: 1300, height: 500),
            division: nil, advance: 8)
        #expect(wide.handles == [650, 975])
    }

    @Test func flatPaneFramesBoundExtremeSplitsInBothDirections() {
        for horizontal in [true, false] {
            for length: CGFloat in [28, 152, 378, 812, 1450] {
                for weights: [UInt64] in [
                    [1, .max], [.max, 1, 1], [1, .max, .max, 1], Array(repeating: 1, count: 12),
                ] {
                    let frames = PaneFrames(
                        horizontal: horizontal, weights: weights, in: .init(width: length, height: length),
                        division: nil, advance: 12)
                    #expect(frames.handles.count == weights.count - 1)
                    for (i, rect) in frames.frames.enumerated() {
                        #expect(rect.width > 0 && rect.height > 0)
                        #expect(
                            rect.minX >= 0 && rect.minY >= 0 && rect.maxX <= length + 0.001
                                && rect.maxY <= length + 0.001)
                        #expect(!frames.frames.prefix(i).contains(where: { $0.intersects(rect) }))
                    }
                }
            }
        }
    }

    @Test func closestVisibleNeighborAgreesWithRealHinge() {
        let pair = Pane.split(horizontal: true, children: [.terminal(1), .terminal(2)], weights: [1, 1])
        let initial = PaneNavigation(pair)
        #expect(initial.neighbor(1, toward: .right) == 2)
        #expect(initial.neighbor(2, toward: .left) == 1)
        #expect(initial.neighbor(2, toward: .down) == nil)
        let folded = PaneNavigation(
            pair,
            visible: [
                1: CGRect(x: 10, y: 60, width: 624, height: 320),
                2: CGRect(x: 10, y: 417, width: 624, height: 340),
            ])
        #expect(folded.neighbor(1, toward: .down) == 2)
        #expect(folded.neighbor(1, toward: .right) == nil)
        #expect(folded.neighbor(2, toward: .up) == 1)
    }

    @Test func nestedWeightedSplitsDoNotJumpDiagonally() {
        let row = Pane.split(
            horizontal: true,
            children: [
                .terminal(10),
                .split(horizontal: false, children: [.terminal(20), .terminal(30)], weights: [1, 3]),
                .split(
                    horizontal: false, children: [.terminal(40), .terminal(50), .terminal(60)], weights: [1, 2, 1]),
            ], weights: [2, 1, 3])
        let nav = PaneNavigation(row)
        #expect(nav.neighbor(10, toward: .right) == 30)
        #expect(nav.neighbor(30, toward: .up) == 20)
        #expect(nav.neighbor(30, toward: .right) == 50)
        #expect(nav.neighbor(20, toward: .right) == 40)
        #expect(nav.neighbor(60, toward: .left) == 30)
        #expect(nav.neighbor(40, toward: .up) == nil)
        #expect(nav.neighbor(40, toward: .right) == nil)
        #expect(nav.neighbor(99, toward: .right) == nil)
    }

    @Test @MainActor func shortcutTransfersKeyboardAndMovesOnlyTheFocusedPane() throws {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        let host = fleet.add(
            Profile(name: "Session", endpoint: .init(host: "test.invalid", user: "tester"), mode: .tmux))
        host.state = .online
        let first = host.shells.add(.init(program: .tmux, session: "a"))
        let second = host.shells.add(.init(program: .tmux, session: "b"), beside: first, side: .right)
        host.syncShells()
        fleet.show(host)
        host.selectedTerminal?.keyboard = true
        let keys = fleet.workspaceKeys()
        #expect(Set(keys.map(\.shortcut)).count == keys.count)
        try #require(keys.first { $0.shortcut == "⌥⌘→" }).action()
        #expect(host.selected == second)
        #expect(host.terminals[first]?.keyboard == false && host.terminals[second]?.keyboard == true)
        try #require(fleet.workspaceKeys().first { $0.shortcut == "⌃⌥⌘←" }).action()
        #expect(host.shells.rows.first?.ids == [second, first])
        #expect(host.selected == second)
        host.fixedDivision = true
        host.browser.visibleDock = .right
        host.browser.share = 0.4
        host.adjustDivider(.right)
        host.balance()
        #expect(host.browser.share == 0.4)
        #expect(!fleet.workspaceKeys().contains { $0.shortcut == "⌃⌘=" })
        host.fixedDivision = false
        host.state = .suspended
        #expect(!fleet.workspaceKeys().contains { $0.shortcut == "⌃⌥⌘→" })
        #expect(fleet.workspaceKeys().contains { $0.shortcut == "⌥⌘→" })
        fleet.shutdown()
    }
}
