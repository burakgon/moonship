import MoonshipBridge
import SwiftUI
import Testing

@testable import Moonship

struct PaneTests {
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

}
