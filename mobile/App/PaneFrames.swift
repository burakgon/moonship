import SwiftUI

/// Frames are local to the current split. Keep the same children, order
/// and SwiftUI identities across a fold, including splits with 3+ siblings.
struct PaneFrames {
    let frames: [CGRect]
    let handles: [CGFloat]
    static let minimum = CGSize(width: 145, height: 116)

    init(horizontal: Bool, weights: [UInt64], in size: CGSize, division: DisplayDivision?, advance: CGFloat = 0) {
        guard !weights.isEmpty else {
            frames = []
            handles = []
            return
        }
        let values = weights.map { CGFloat(max(1, $0)) }
        let total = values.reduce(0, +)
        if let division, values.count >= 2 {
            // Split at the existing boundary nearest the physical division.
            let first = division.length(first: true)
            let second = division.length(first: false)
            let target = total * first / (first + second)
            var running: CGFloat = 0
            var best = CGFloat.infinity
            var cut = 1
            for index in 0..<(values.count - 1) {
                running += values[index]
                let error = abs(running - target)
                if error < best {
                    best = error
                    cut = index + 1
                }
            }
            frames =
                Self.stack(values.prefix(cut), first: true, division: division, size: size)
                + Self.stack(values.dropFirst(cut), first: false, division: division, size: size)
            handles = []
        } else {
            let length = horizontal ? size.width : size.height
            // The desktop often splits once more inside a half-width
            // pane. Protect all three titles and a useful line of text
            // locally without editing the shared weights.
            let cap = 0.90 * length / CGFloat(weights.count)
            let readable = weights.count > 2 ? min(cap, 29 * advance + 16) : 0
            let limit = horizontal ? max(Self.minimum.width, readable) : Self.minimum.height
            let spans = Self.distribute(values[...], space: length, minimum: limit + 5)
            var edge: CGFloat = 0
            var bounds = [CGFloat]()
            frames = spans.map { span in
                let gap = min(5, span / 2)
                let origin = edge + gap / 2
                edge += span
                bounds.append(edge)
                return Self.rect(
                    horizontal, start: origin, length: span - gap, offset: 0,
                    breadth: horizontal ? size.height : size.width)
            }
            handles = Array(bounds.dropLast())
        }
    }

    private static func stack(
        _ weights: ArraySlice<CGFloat>, first: Bool, division: DisplayDivision, size: CGSize
    ) -> [CGRect] {
        let horizontal = !division.horizontal
        let length = horizontal ? size.width : size.height
        let gap = min(5, length / CGFloat(weights.count * 2))
        let space = length - CGFloat(weights.count - 1) * gap
        let lengths = distribute(weights, space: space, minimum: horizontal ? minimum.width : minimum.height)
        var start: CGFloat = 0
        return lengths.map { length in
            defer { start += length + gap }
            return Self.rect(
                horizontal, start: start, length: length, offset: division.start(first: first),
                breadth: division.length(first: first))
        }
    }

    private static func distribute(_ weights: ArraySlice<CGFloat>, space: CGFloat, minimum: CGFloat) -> [CGFloat] {
        let floor = min(minimum, space / CGFloat(weights.count))
        // Reserve each pane's minimum. When a small sibling reaches it,
        // divide the rest proportionally among the other siblings.
        var remaining = space
        var total = weights.reduce(0, +)
        var lengths = Array(repeating: CGFloat.zero, count: weights.count)
        for i in weights.indices.sorted(by: { weights[$0] < weights[$1] }) {
            let span = max(floor, remaining * weights[i] / total)
            lengths[i - weights.startIndex] = span
            remaining -= span
            total -= weights[i]
        }
        return lengths
    }

    private static func rect(
        _ horizontal: Bool, start: CGFloat, length: CGFloat, offset: CGFloat, breadth: CGFloat
    ) -> CGRect {
        horizontal
            ? CGRect(x: start, y: offset, width: length, height: breadth)
            : CGRect(x: offset, y: start, width: breadth, height: length)
    }
}
