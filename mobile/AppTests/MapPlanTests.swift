import Foundation
import Testing

@testable import Moonship

/// Where the map of computers has its tiles, words and lines.
struct MapPlanTests {
    private let height: CGFloat = 30

    /// How far apart two lines are, at every height where both are, from left
    /// to right: the sign says which one is where.
    private func apart(_ one: [CGPoint], _ other: [CGPoint]) -> [CGFloat] {
        guard let from = [one, other].compactMap(\.first?.y).max(), let to = one.last?.y, to > from else { return [] }
        return stride(from: from, through: to, by: 1).compactMap { y in
            guard let a = x(of: one, at: y), let b = x(of: other, at: y) else { return nil }
            return b - a
        }
    }

    private func x(of line: [CGPoint], at y: CGFloat) -> CGFloat? {
        guard let next = line.firstIndex(where: { $0.y >= y }) else { return line.last?.x }
        guard next > 0 else { return line[0].x }
        let (a, b) = (line[next - 1], line[next])
        return b.y > a.y ? a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y) : b.x
    }

    @Test(arguments: 1...14, [2, 3]) func noLineCrossesAnotherOrAWord(count: Int, across: Int) {
        for width in stride(from: CGFloat(288), through: 480, by: 16) {
            for long in [[CGFloat(14)], [70], [400], [20, 400, 60, 90]] {
                let names = (0..<count).map { long[$0 % long.count] }
                let plan = MapPlan(width: width, names: names, own: 300, words: height, across: across)
                let bounds = CGRect(origin: .zero, size: plan.size)
                #expect(plan.size.height == MapPlan.height(count, words: height, across: across))
                #expect(plan.computers.count == count && plan.lines.count == count)

                let places = plan.computers + [plan.phone]
                #expect(places.allSatisfy { bounds.contains($0.tile) && bounds.contains($0.words) })
                let stands = places.flatMap { [$0.tile, $0.words] }
                for (index, one) in stands.enumerated() {
                    #expect(stands.dropFirst(index + 1).allSatisfy { !$0.intersects(one) }, "\(count) at \(width)")
                }

                for (index, line) in plan.lines.enumerated() {
                    let own = plan.computers[index]
                    #expect(line.count == MapPlan.points)
                    #expect(line.first == CGPoint(x: own.tile.midX, y: own.tile.maxY))
                    #expect(line.last?.y == plan.phone.tile.minY)
                    #expect(line.last.map { plan.phone.tile.insetBy(dx: 8, dy: 0).contains($0) } == true)
                    for (other, place) in plan.computers.enumerated() where other != index {
                        let (tile, words) = (place.tile.insetBy(dx: -4, dy: 0), place.words.insetBy(dx: -2, dy: 0))
                        #expect(
                            line.allSatisfy { !tile.contains($0) && !words.contains($0) },
                            "\(index) of \(count) at \(width) by \(other)")
                    }
                    for other in plan.lines.dropFirst(index + 1) {
                        let between = apart(line, other)
                        let left = (between.last ?? 0) < 0
                        #expect(
                            between.allSatisfy { left ? $0 < -2.2 : $0 > 2.2 },
                            "\(index) of \(count) at \(width): \(between.map(abs).min() ?? 0)")
                    }
                }
            }
        }
    }

    @Test func theyStandInTheOrderOfTheListInRowsOfThree() {
        let plan = MapPlan(width: 360, names: .init(repeating: 60, count: 4), own: 80, words: height)
        let tiles = plan.computers.map(\.tile)
        #expect(tiles[0].midX < tiles[1].midX && tiles[1].midX < tiles[2].midX)
        #expect(Set(tiles.prefix(3).map(\.minY)).count == 1 && tiles[3].minY > tiles[0].maxY)
        // The last row is in the middle, over the phone.
        #expect(tiles[3].midX == 180 && plan.phone.tile.midX == 180)
        // A computer's words are over it, the phone's under it.
        #expect(plan.computers.allSatisfy { $0.words.maxY < $0.tile.minY && $0.words.midX == $0.tile.midX })
        #expect(plan.phone.words.minY > plan.phone.tile.maxY)
    }

    @Test func oneComputerStandsStraightOverThePhoneAndThreeAreEven() {
        let one = MapPlan(width: 360, names: [300], own: 80, words: height)
        #expect(one.lines[0].allSatisfy { $0.x == 180 } && one.computers[0].words.width == 300)
        let three = MapPlan(width: 360, names: [60, 60, 60], own: 80, words: height)
        #expect(three.lines[1].allSatisfy { $0.x == 180 })
        #expect(zip(three.lines[0], three.lines[2]).allSatisfy { abs($0.x + $1.x - 360) < 0.001 })
    }

    @Test func manyAreDrawnSmaller() {
        #expect(MapPlan.side(6) == 64 && MapPlan.side(7) == 52)
        #expect(MapPlan.height(3, words: 30) < MapPlan.height(4, words: 30))
        #expect(MapPlan.height(4, words: 30) == MapPlan.height(6, words: 30))
    }
}
