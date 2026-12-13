import UIKit

/// Full-screen applications report complete terminal rows. Measure the
/// overlap of consecutive grids so a prompt, title or pinned footer can
/// stay still while the text between them moves.
struct RowTranslation: Equatable {
    let rows: Range<Int>
    let distance: Int

    static func measure(_ before: [Substring], _ after: [Substring], direction: Int) -> Self? {
        let count = before.count
        guard count == after.count, count >= 3, direction != 0,
            let start = before.indices.first(where: { before[$0] != after[$0] }),
            let last = before.indices.last(where: { before[$0] != after[$0] }), last - start >= 2
        else { return nil }
        let sign = direction < 0 ? -1 : 1
        var best: Self?
        var highest = 0
        for step in 1...min(32, last - start - 1) {
            let shift = sign * step
            let range = (start + max(0, -shift))...(last - max(0, shift))
            var first: Int?
            var end = 0
            var hits = 0
            var misses = 0
            for index in range {
                let moved = index + shift
                if before[index] == after[moved] {
                    if !before[index].isEmpty && before[index] != after[index] {
                        first = first ?? index
                        end = index
                        hits += 1
                    }
                } else {
                    misses += 1
                }
            }
            // A blinking cursor, completion popup or repeated separator
            // alone is insufficient evidence of a scrolling document.
            guard let first, hits >= 2, misses <= max(3, hits), before[first] != before[end] || hits >= 4 else {
                continue
            }
            let score = hits * 3 - misses
            if score > highest {
                highest = score
                let lower = min(first, first + shift)
                let upper = max(end, end + shift)
                let a = lower - start <= 1 ? start : lower
                let b = last - upper <= 1 ? last : upper
                best = Self(rows: a..<(b + 1), distance: shift)
            }
        }
        return best
    }
}

/// All distances are in fractional rows, positive when text moves down.
/// Keep the wheel's integer position separate from the finger. Applying
/// a reply changes which image is visible, never the finger's position.
struct WheelTravel {
    private(set) var residual: CGFloat = 0
    private(set) var offset: CGFloat = 0
    private(set) var pending = 0
    private(set) var direction = 0
    private(set) var confirmed = false
    private(set) var stride: CGFloat = 1
    private(set) var previous = 0

    mutating func advance(_ delta: CGFloat) -> Int {
        guard delta.isFinite, delta != 0 else { return 0 }
        let sign = delta < 0 ? -1 : 1
        if direction != sign {
            // A program at its boundary may ignore every notch. Don't
            // make the user drag all of that distance back to reverse.
            if direction != 0 && (!confirmed || abs(pending) == 8) {
                residual = 0
                pending = 0
            }
            direction = sign
        }
        let signValue = CGFloat(sign)
        offset += delta
        residual = min(10 * stride, max(-10 * stride, residual + delta))
        // Request the next row a little ahead of its presentation. This
        // leaves time for the application to send real text for the edge.
        let units = residual * signValue / stride
        guard units >= 0.22 else { return 0 }
        let limit = max(0, 8 - abs(pending))
        let steps = sign * min(6, limit, Int(units + 0.78))
        residual -= CGFloat(steps) * stride
        pending += steps
        return steps
    }

    mutating func accept(_ change: Int) {
        guard change != 0 else { return }
        if abs(pending) == 1 && !confirmed && abs(change) <= 5 {
            stride = CGFloat(abs(change))
            residual -= CGFloat(change - pending)
        }
        confirmed = true
        previous = change
        offset -= CGFloat(change)
        let count = max(1, Int((CGFloat(abs(change)) / stride).rounded()))
        if change > 0 && pending > 0 { pending = max(0, pending - count) }
        if change < 0 && pending < 0 { pending = min(0, pending + count) }
    }

    mutating func constrain() {
        let minOffset = min(0, -CGFloat(previous))
        let maxOffset = max(0, -CGFloat(previous))
        // Do not scroll a blank screen into view while waiting for a
        // response or when the program is at the end of the document.
        offset = min(maxOffset + 0.35, max(minOffset - 0.35, offset))
    }

    mutating func settle(_ dt: TimeInterval) {
        offset *= exp(-dt * 35)
    }
}

@MainActor
enum ScrollPixels {
    static func make(
        _ screen: Screen, painter: GridPainter, size: CGSize, scale: CGFloat, cursor: Bool
    ) -> CGImage? {
        guard size.width > 0, size.height > 0 else { return nil }
        let format = UIGraphicsImageRendererFormat()
        format.scale = min(scale, sqrt(3_500_000 / max(1, size.width * size.height)))
        format.opaque = true
        format.preferredRange = .standard
        return UIGraphicsImageRenderer(size: size, format: format).image { target in
            _ = painter.draw(
                screen, in: CGRect(origin: .zero, size: size), using: target.cgContext,
                selection: nil, match: nil, cursor: cursor, scale: scale)
        }.cgImage
    }
}

/// Core Animation moves cached page textures. During a drag the main
/// thread only lays out the two visible pieces at device pixel boundaries.
@MainActor
final class ScrollSurface {
    private let base = CALayer()
    private let clip = CALayer()
    private let lower = CALayer()
    private let upper = CALayer()

    init() {
        base.masksToBounds = true
        clip.masksToBounds = true
        base.addSublayer(clip)
        clip.addSublayer(lower)
        clip.addSublayer(upper)
    }

    private func batch(_ work: () -> Void) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        work()
        CATransaction.commit()
    }

    func clear() {
        guard base.superlayer != nil else { return }
        batch {
            base.removeFromSuperlayer()
            base.contents = nil
            lower.contents = nil
            upper.contents = nil
        }
    }

    func show(
        on view: UIView, area: CGRect, scale: CGFloat, background: CGColor, current: CGImage,
        offset: CGFloat, previous: CGImage?, previousOffset: CGFloat, band: ClosedRange<CGFloat>? = nil
    ) {
        func pixel(_ x: CGFloat) -> CGFloat { (x * scale).rounded() / scale }
        let begin = pixel(band?.lowerBound ?? 0)
        let height = pixel(band?.upperBound ?? area.height) - begin
        guard height > 0, area.height > 0 else { return }
        let region = CGRect(x: 0, y: begin / area.height, width: 1, height: height / area.height)
        let frame = CGRect(x: 0, y: begin, width: area.width, height: height)
        func place(_ layer: CALayer, _ image: CGImage?, _ y: CGFloat) {
            layer.contents = image
            layer.contentsRect = region
            layer.frame = CGRect(x: 0, y: pixel(y), width: frame.width, height: height)
        }
        batch {
            if base.superlayer !== view.layer { view.layer.insertSublayer(base, at: 0) }
            base.frame = area
            base.contents = band == nil ? nil : current
            clip.frame = frame
            clip.backgroundColor = background
            place(lower, previous, previousOffset)
            place(upper, current, offset)
        }
    }
}
