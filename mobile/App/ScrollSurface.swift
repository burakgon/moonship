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

/// Full-screen applications report complete terminal rows. Compare two
/// consecutive grids: by how many rows the text moved, and which rows moved.
/// Only those may glide. What the program holds still at their edges (a prompt,
/// a title, a word it lays over the last row) stays where it is: moved along, it
/// would lie over the text, once from each of the two pictures.
struct RowTranslation: Equatable {
    let rows: Range<Int>
    let distance: Int

    /// `known` are the rows that moved last; `standing` those at their edges
    /// that are known not to.
    static func measure(
        _ old: [Substring], _ new: [Substring], direction: Int, known: Range<Int>? = nil, standing: Set<Int> = []
    ) -> Self? {
        guard old.count == new.count, old.count >= 3, direction != 0 else { return nil }
        // Rows are compared many times over: once as text, then as numbers.
        var numbers: [Substring: Int] = ["": 0]
        func number(_ row: Substring) -> Int {
            if let known = numbers[row] { return known }
            defer { numbers[row] = numbers.count }
            return numbers.count
        }
        let before = old.map(number)
        let after = new.map(number)
        let window = known ?? before.indices
        guard let start = window.first(where: { before[$0] != after[$0] }),
            let last = window.last(where: { before[$0] != after[$0] }), last - start >= 2
        else { return nil }
        let sign = direction < 0 ? -1 : 1
        var best: (shift: Int, rows: ClosedRange<Int>)?
        var highest = 0
        for step in 1...(last - start - 1) {
            // A reply to a notch from before a turn still moves the other way.
            for shift in [sign * step, -sign * step] {
                var first: Int?
                var end = 0
                var hits = 0
                var misses = 0
                for index in (start + max(0, -shift))...(last - max(0, shift)) {
                    if before[index] != after[index + shift] {
                        misses += 1
                    } else if before[index] != 0 && before[index] != after[index] {
                        first = first ?? index
                        end = index
                        hits += 1
                    }
                }
                // A blinking cursor, completion popup or repeated separator
                // alone is insufficient evidence of a scrolling document.
                guard let first, hits >= 2, misses <= hits / 2 + 1, before[first] != before[end] || hits >= 4 else {
                    continue
                }
                let score = hits * 3 - misses
                if score > highest {
                    highest = score
                    best = (shift, min(first, first + shift)...max(end, end + shift))
                }
            }
        }
        guard let best else { return nil }
        // Rows without text, and rows like their neighbors, do not tell that
        // they moved. They belong to the text for as long as nothing speaks
        // against it: what stood in one stands `shift` rows further now.
        let shift = best.shift
        func moves(_ row: Int, from inside: Bool) -> Bool {
            inside ? after[row] == before[row - shift] : before[row] == after[row + shift] && !standing.contains(row)
        }
        var top = best.rows.lowerBound
        var bottom = best.rows.upperBound
        // Where rows come in, a standing one can look like the row that left it.
        if shift > 0 {
            while top < bottom, standing.contains(top) { top += 1 }
        } else {
            while bottom > top, standing.contains(bottom) { bottom -= 1 }
        }
        while top > 0, moves(top - 1, from: shift < 0) { top -= 1 }
        while bottom + 1 < before.count, moves(bottom + 1, from: shift > 0) { bottom += 1 }
        return Self(rows: top..<(bottom + 1), distance: shift)
    }

    /// Whether most of the text within these rows stands where it stood. A grid
    /// that changed more, and shows no translation, is another place altogether.
    static func stays(_ before: [Substring], _ after: [Substring], in rows: Range<Int>) -> Bool {
        guard before.count == after.count, rows.upperBound <= before.count else { return false }
        let changed = rows.count { before[$0] != after[$0] }
        let still = rows.count { !before[$0].isEmpty && before[$0] == after[$0] }
        return changed <= still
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

    /// The notches to send now. `soon` holds them back: what the finger has
    /// gone meanwhile is sent by `due` once it is time.
    mutating func advance(_ delta: CGFloat, soon: Bool = false) -> Int {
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
        offset += delta
        residual = min(10 * stride, max(-10 * stride, residual + delta))
        // Start the first row promptly. Once there is output in flight,
        // place subsequent boundaries half-way between the real rows.
        return soon && !reversing ? 0 : due(reversing || (!confirmed && pending == 0) ? 0.22 : 0.5)
    }

    mutating func due(_ threshold: CGFloat = 0.5) -> Int {
        let sign = direction
        // Request the next row a little ahead of its presentation. This
        // leaves time for the application to send real text for the edge.
        let units = residual * CGFloat(sign) / stride
        guard sign != 0, units >= threshold else { return 0 }
        let limit = max(0, Self.window - abs(pending))
        let steps = sign * min(6, limit, max(1, Int(units + 0.5)))
        residual -= CGFloat(steps) * stride
        pending += steps
        return steps
    }

    mutating func accept(_ change: Int) {
        guard change != 0 else { return }
        let answers = change * pending > 0
        if answers && abs(pending) == 1 && !confirmed && abs(change) <= 5 {
            stride = CGFloat(abs(change))
            residual -= CGFloat(change - pending)
        }
        confirmed = true
        previous = change
        offset -= CGFloat(change)
        // A program may move further for the same notches. Rows that no notch
        // on its way accounts for were not asked for: the finger comes to them
        // before the next one is sent.
        let surplus = CGFloat(abs(change)) - (answers ? CGFloat(abs(pending)) * stride : 0)
        if surplus > 0 { residual -= copysign(surplus, CGFloat(change)) }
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

    /// The program is somewhere the rows on the screen do not lead to.
    mutating func land() {
        offset = 0
        residual = 0
        pending = 0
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

    /// `pull` is how fast the finger, or what it set going, moves: in rows a
    /// second. Rows that have arrived pass at least that fast. Shown slower,
    /// they fall so far behind the program that they are no longer kept, and jump.
    mutating func position(
        finger: CGFloat, coasting: Bool, latency: TimeInterval, dt: TimeInterval, stopping: Bool = false,
        pull: CGFloat = 0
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
            let limit = max(speed, pull * 1.25) * seconds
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
        let speed = max(15, CGFloat(WheelTravel.window) * 0.96 / max(0.075, latency), pull)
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

/// A grid as it was drawn, and which of its rows were text that moves.
struct ScrollPicture {
    let image: CGImage
    let rows: Range<Int>?
}

/// What of two grids is shown while the text is on its way from one to the
/// other: the rows that glide, and the rows beside them that still come from
/// the grid before. A word that a program lays over a row of the text (Claude
/// Code's "Jump to bottom") stays there until the text has arrived, also where
/// the program has taken it away already, and never glides with the text.
struct ScrollRows: Equatable {
    let gliding: Range<Int>
    var held = [Range<Int>]()

    init(now: Range<Int>, before: Range<Int>?, count: Int, arrived: Bool) {
        guard let before, !arrived, now.overlaps(before) else {
            gliding = now
            return
        }
        gliding = now.clamped(to: before)
        let above = max(0, min(now.lowerBound, gliding.lowerBound - 1))..<gliding.lowerBound
        let below = gliding.upperBound..<min(count, max(now.upperBound, gliding.upperBound + 1))
        held = [above, below].filter { !$0.isEmpty && !$0.overlaps(before) }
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
    private let edges = [CALayer(), CALayer()]

    init() {
        base.masksToBounds = true
        clip.masksToBounds = true
        for edge in edges { base.addSublayer(edge) }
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
            for edge in edges { edge.contents = nil }
        }
    }

    func show(
        on view: UIView, area: CGRect, scale: CGFloat, background: CGColor, current: CGImage,
        offset: CGFloat, previous: CGImage?, previousOffset: CGFloat, band: ClosedRange<CGFloat>? = nil,
        held: [ClosedRange<CGFloat>] = []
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
            if base.superlayer !== view.layer { view.layer.addSublayer(base) }
            base.frame = area
            base.contents = band == nil ? nil : current
            for (n, edge) in edges.enumerated() {
                edge.contents = n < held.count ? previous : nil
                guard n < held.count else { continue }
                let (first, last) = (pixel(held[n].lowerBound), pixel(held[n].upperBound))
                edge.frame = CGRect(x: 0, y: first, width: area.width, height: last - first)
                edge.contentsRect = CGRect(
                    x: 0, y: first / area.height, width: 1, height: (last - first) / area.height)
            }
            clip.frame = frame
            clip.backgroundColor = background
            place(lower, previous, previousOffset)
            place(upper, current, offset)
        }
    }
}
