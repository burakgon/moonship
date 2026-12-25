import Foundation

/// Where everything of the map of computers stands: this phone at its foot, the
/// computers over it in rows, the last row in the middle, and a line from each
/// of them to the phone. A computer's words stand over its tile and
/// the phone's under its own. A line from a row farther up goes by between
/// what stands in the lower ones, and none crosses another.
struct MapPlan: Equatable {
    struct Place: Equatable {
        let tile, words: CGRect
    }

    /// How many stand side by side: two where the words are as large as can be.
    static func across(large: Bool) -> Int { large ? 2 : 3 }
    /// Of one line; every line has as many, so that one can turn into another.
    static let points = 96
    private static let (edge, foot): (CGFloat, CGFloat) = (14, 14)
    /// Between a tile and its words, a row and the words of the next one, and
    /// the last row and the phone.
    private static let (near, between, fan): (CGFloat, CGFloat, CGFloat) = (6, 30, 68)

    let size: CGSize
    let phone: Place
    let computers: [Place]
    /// For each computer, from it down to the phone.
    let lines: [[CGPoint]]

    /// A tile's side: smaller from seven computers on.
    static func side(_ count: Int) -> CGFloat { count < 7 ? 64 : 52 }

    /// The widest that words may be, `count` computers in this width.
    static func widest(_ count: Int, in width: CGFloat, across: Int = 3) -> CGFloat {
        guard count > 1 else { return max(0, width - 2 * edge) }
        // Beside them the lines go by that come from farther up.
        let rows = (count + across - 1) / across
        return max(0, column(width, across) - CGFloat(max(18, 10 + 4 * rows)))
    }

    /// As tall as it is with words of this height, whatever its width.
    static func height(_ count: Int, words: CGFloat, across: Int = 3) -> CGFloat {
        let rows = CGFloat((count + across - 1) / across)
        let row = words + near + side(count)
        return edge + rows * row + max(0, rows - 1) * between + fan + side(count) + near + words + foot
    }

    private static func column(_ width: CGFloat, _ across: Int) -> CGFloat {
        (width - 2 * (edge - 2)) / CGFloat(across)
    }

    /// `names`: how wide each computer's words are, and `own` this phone's.
    init(width: CGFloat, names: [CGFloat], own: CGFloat, words: CGFloat, across: Int = 3) {
        let count = names.count
        let side = Self.side(count)
        let widest = Self.widest(count, in: width, across: across)
        let widths = names.map { min($0, widest) }
        let middle = width / 2
        size = CGSize(width: width, height: Self.height(count, words: words, across: across))

        func place(at x: CGFloat, _ top: CGFloat, words wide: CGFloat, over: Bool) -> Place {
            let tile = CGRect(x: x - side / 2, y: over ? top + words + Self.near : top, width: side, height: side)
            return Place(
                tile: tile,
                words: CGRect(
                    x: x - wide / 2, y: over ? top : tile.maxY + Self.near, width: wide, height: words))
        }

        let top = size.height - Self.foot - words - Self.near - side
        phone = place(at: middle, top, words: min(own, max(0, width - 2 * Self.edge)), over: false)

        var computers = [Place]()
        // From left to right, each with where it is now, and what it passed.
        var coming = [Line]()
        var lines = [Line]()
        for first in stride(from: 0, to: count, by: across) {
            let row = first..<min(count, first + across)
            let y = Self.edge + CGFloat(first / across) * (words + Self.near + side + Self.between)
            let places = row.map { index in
                place(
                    at: middle + (CGFloat(index - first) - CGFloat(row.count - 1) / 2) * Self.column(width, across),
                    y, words: widths[index], over: true)
            }
            let passed = Self.pass(coming, by: places, in: width, to: CGPoint(x: middle, y: top))
            coming = zip(passed, zip(row, places).map { [Line(of: $0, at: $1)] } + [[]]).flatMap { $0 + $1 }
            computers += places
        }
        // Each has a place of its own at the phone's edge.
        let apart = coming.count > 1 ? min(10, (side - 18) / CGFloat(coming.count - 1)) : 0
        for (index, var line) in coming.enumerated() {
            line.go(to: middle + (CGFloat(index) - CGFloat(coming.count - 1) / 2) * apart, y: top)
            lines.append(line)
        }
        self.computers = computers
        self.lines = lines.sorted { $0.of < $1.of }.map(\.drawn)
    }

    /// A line on its way down: upright beside what it passes, in curves
    /// between that.
    private struct Line {
        let of: Int
        var turns: [CGPoint]
        var x: CGFloat { turns.last?.x ?? 0 }
        var y: CGFloat { turns.last?.y ?? 0 }

        init(of index: Int, at place: Place) {
            of = index
            turns = [CGPoint(x: place.tile.midX, y: place.tile.maxY)]
        }

        mutating func go(to x: CGFloat, y: CGFloat) { turns.append(CGPoint(x: x, y: y)) }

        /// Its points: as many to each of its curves, however short, and to
        /// what is upright only its ends.
        var drawn: [CGPoint] {
            guard let first = turns.first, let last = turns.last else { return [] }
            let bends = zip(turns, turns.dropFirst()).filter { $0.x != $1.x }
            guard !bends.isEmpty else {
                return (0..<MapPlan.points).map { step in
                    let part = CGFloat(step) / CGFloat(MapPlan.points - 1)
                    return CGPoint(x: first.x, y: first.y + (last.y - first.y) * part)
                }
            }
            var points = [CGPoint]()
            for (index, (from, to)) in bends.enumerated() {
                let end = (MapPlan.points - 2) * (index + 1) / bends.count
                let count = end - points.count
                // It leaves and arrives upright. All that bend at one height
                // do it alike: so they stay in their order, and never meet.
                let pull: CGFloat = to == last ? 0.5 : 0.7
                for step in 0..<count {
                    let part = CGFloat(step) / CGFloat(max(1, count - 1))
                    let left = 1 - part
                    let (near, far) = (3 * left * left * part, 3 * left * part * part)
                    let down = near * pull + far * (1 - pull) + part * part * part
                    points.append(
                        CGPoint(
                            x: from.x + (to.x - from.x) * (far + part * part * part),
                            y: from.y + (to.y - from.y) * down))
                }
            }
            return [first] + points + [last]
        }
    }

    /// The lines that come from farther up go by the tiles of a row, in the
    /// order they are in: said for each gap from left to right.
    private static func pass(_ lines: [Line], by row: [Place], in width: CGFloat, to phone: CGPoint) -> [[Line]] {
        guard let first = row.first else { return [lines] }
        let (above, below) = (first.words.minY, first.tile.maxY)
        // Words may stand a little nearer to a line than a tile does.
        let blocks = row.map { place in
            let half = max(place.tile.width / 2 + 8, place.words.width / 2 + 4)
            return (place.tile.midX - half, place.tile.midX + half)
        }
        let gaps = zip([CGFloat(6)] + blocks.map(\.1), blocks.map(\.0) + [width - 6]).map { ($0, max($0, $1)) }
        // Where each would be on a straight way.
        let wanted = lines.map { line in
            line.x + (phone.x - line.x) * ((above + below) / 2 - line.y) / (phone.y - line.y)
        }
        var next = 0
        return zip(shared(wanted, among: gaps), gaps).map { count, gap in
            let run = next..<next + count
            next += count
            let apart = count > 1 ? min(7, (gap.1 - gap.0) / CGFloat(count - 1)) : 0
            var at = run.map { min(max(wanted[$0], gap.0), gap.1) }
            for index in at.indices.dropFirst() { at[index] = max(at[index], at[index - 1] + apart) }
            for index in at.indices.reversed() {
                at[index] = min(at[index], index + 1 < at.count ? at[index + 1] - apart : gap.1)
            }
            return zip(run, at).map { index, x in
                var line = lines[index]
                line.go(to: x, y: above)
                line.go(to: x, y: below)
                return line
            }
        }
    }

    /// How many of the lines each gap takes, the first ones the first: with
    /// the shortest ways round, and no gap fuller than it has room for as long
    /// as another has some.
    private static func shared(_ wanted: [CGFloat], among gaps: [(CGFloat, CGFloat)]) -> [Int] {
        // For the gaps so far, and as many lines: the least cost, and the shares.
        var best: [(cost: CGFloat, shares: [Int])?] = [(0, [])] + wanted.map { _ in nil }
        for gap in gaps {
            var after = [(cost: CGFloat, shares: [Int])?](repeating: nil, count: best.count)
            for (from, before) in best.enumerated() {
                guard let before else { continue }
                var round: CGFloat = 0
                for to in from..<best.count {
                    if to > from { round += max(gap.0 - wanted[to - 1], wanted[to - 1] - gap.1, 0) }
                    let tight = max(0, CGFloat(to - from - 1) * 6 - (gap.1 - gap.0))
                    let cost = before.cost + round + tight * tight
                    if after[to].map({ cost < $0.cost }) ?? true { after[to] = (cost, before.shares + [to - from]) }
                }
            }
            best = after
        }
        return best.last??.shares ?? gaps.map { _ in 0 }
    }
}
