import UIKit

/// UIKit can report the velocity from the last move even after the
/// finger came to rest. Use touch timestamps so a stalled main thread
/// or network delay cannot turn a deliberate flick into a hold.
struct VerticalRelease {
    private var last: (y: CGFloat, time: TimeInterval)?

    mutating func sample(y: CGFloat, at time: TimeInterval) {
        guard y.isFinite && time.isFinite else { return }
        if let last, abs(y - last.y) < 1.5 || time < last.time { return }
        last = (y, time)
    }

    func held(y: CGFloat, at time: TimeInterval) -> Bool {
        guard let last else { return false }
        return abs(y - last.y) < 1.5 && time - last.time >= 0.095
    }
}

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
    static let window = 8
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
        let reversing = direction != sign
        if reversing {
            // A program at its boundary may ignore every notch. Don't
            // make the user drag all of that distance back to reverse.
            if direction != 0 && (!confirmed || abs(pending) == Self.window) {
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
        // Start the first row promptly. Once there is output in flight,
        // place subsequent boundaries half-way between the real rows.
        let threshold: CGFloat = reversing || (!confirmed && pending == 0) ? 0.22 : 0.5
        guard units >= threshold else { return 0 }
        let limit = max(0, Self.window - abs(pending))
        let steps = sign * min(6, limit, max(1, Int(units + 0.5)))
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

    /// A new touch may land while the last confirmed image is several
    /// rows ahead. Keep the outstanding notches, drop unused momentum.
    mutating func resume(at displayed: CGFloat) {
        offset = displayed
        residual = 0
    }

    mutating func constrain(overlap: Int? = nil) {
        let covered = CGFloat(overlap ?? previous)
        let minOffset = min(0, -covered)
        let maxOffset = max(0, -covered)
        // Do not scroll a blank screen into view while waiting for a
        // response or when the program is at the end of the document.
        offset = min(maxOffset + 0.35, max(minOffset - 0.35, offset))
    }

    mutating func settle(_ dt: TimeInterval) {
        offset *= exp(-dt * 35)
    }
}

/// Several real wheel replies can arrive together on a high-latency link.
/// Reuse a pair of overlapping grids to keep the leading edge filled while
/// presenting those rows over multiple ticks. Retain at most one intermediate
/// grid so replacing the older one never reveals a gap.
struct WheelFrames<Frame> {
    private var anchor: (frame: Frame, distance: Int)?
    private var middle: (frame: Frame, distance: Int)?
    private(set) var offset: CGFloat = 0
    private var reversingFromRest = false

    var previous: Frame? { anchor?.frame }
    var overlap: Int { anchor?.distance ?? 0 }
    var previousOffset: CGFloat { offset + CGFloat(anchor?.distance ?? 0) }

    mutating func accept(_ old: Frame, shift: Int, rows: Int) {
        guard shift != 0 else { return }
        let sign: CGFloat = shift < 0 ? -1 : 1
        let behind = -offset * sign
        let reversed = overlap * shift < 0
        reversingFromRest = reversed && abs(offset) < 0.001
        // On reversal the new grid can still be ahead of the visible
        // text. Keep both ends of that interval until we cross the new
        // position. The discarded grid lies strictly between them.
        if reversed && behind < -CGFloat(abs(shift)) && abs(overlap) < rows {
            anchor?.distance += shift
            middle = nil
            offset -= CGFloat(shift)
            return
        }
        if behind <= 0 || overlap * shift <= 0 {
            anchor = (old, 0)
            middle = nil
        } else if let middle, CGFloat(abs(middle.distance)) >= behind {
            anchor = middle
            self.middle = nil
        }
        let span = abs(anchor?.distance ?? 0)
        if span + abs(shift) >= rows {
            anchor = middle ?? (old, 0)
            middle = nil
            if abs(anchor?.distance ?? 0) + abs(shift) >= rows { anchor = (old, 0) }
        } else if middle == nil && span >= min(6, max(1, rows / 3)) {
            middle = (old, 0)
        }
        anchor?.distance += shift
        middle?.distance += shift
        offset -= CGFloat(shift)
    }

    mutating func position(
        finger: CGFloat, coasting: Bool, latency: TimeInterval, dt: TimeInterval, stopping: Bool = false
    ) {
        defer { reversingFromRest = false }
        guard let anchor else {
            offset = finger
            return
        }
        let seconds = max(0, min(0.05, dt))
        let delayed = latency > 0.075
        if !coasting || !delayed {
            // Keep precise movement under the finger. Large changes can
            // follow a pan's recognition threshold even on a local link.
            // Limit just those jumps to the distance of a quick flick.
            let speed: CGFloat = delayed ? max(28, min(35, CGFloat(WheelTravel.window) / latency)) : 50
            let limit = speed * seconds
            // On a fast link a partial row still belongs to the finger,
            // even when the display refreshes twice per input event.
            let precise = !delayed && abs(finger - offset) <= 0.5
            if precise || abs(finger - offset) <= limit
                || (reversingFromRest && abs(finger) <= 0.35 && abs(anchor.distance) == 1)
            {
                offset = finger
                return
            }
            let delta = copysign(limit, finger - offset)
            let covered = CGFloat(anchor.distance)
            offset = min(max(0, -covered) + 0.35, max(min(0, -covered) - 0.35, offset + delta))
            return
        }
        // Leave enough real rows for the interval before another window of
        // wheel replies arrives. An exponential tail lands on the live grid.
        let sign: CGFloat = anchor.distance < 0 ? -1 : 1
        let left = min(CGFloat(abs(anchor.distance)), max(0, -offset * sign))
        let speed = max(15, CGFloat(WheelTravel.window) * 0.96 / max(0.075, latency))
        let step = min((stopping ? 32 : speed) * seconds, -expm1(-seconds * (stopping ? 25 : 13)) * left)
        offset = -sign * (left - step)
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
