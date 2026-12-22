import UIKit

/// What of a screen counts for the rows that leave it, or come back, as it
/// becomes lower or taller.
struct GridRows: Equatable {
    var rows: Int
    /// Down to the last row that has anything on it, or the cursor. The blank
    /// ones under it are the first to go.
    var used: Int
    var cursor: Int
    /// How many rows of the history can come back at the top.
    var older: UInt64

    /// How many rows leave at the top of a screen that gets `room` rows; less
    /// than none where rows of the history come back.
    func leaving(_ room: Int) -> Int {
        if room < used { return min(used - max(1, room), cursor) }
        if room > rows { return -Int(min(UInt64(room - rows), older)) }
        return 0
    }
}

extension Screen {
    /// What of it counts for another height, with `older` rows over it.
    func standing(older: UInt64) -> GridRows {
        let frame = frame
        let end = Int(max(1, frame.rows)) - 1
        let written = frame.runCount == 0 ? 0 : Int(frame.runs[frame.runCount - 1].row)
        let cursor = min(Int(frame.row), end)
        return GridRows(
            rows: end + 1, used: min(end, max(cursor, written)) + 1, cursor: cursor,
            older: frame.alternate != 0 ? 0 : older)
    }
}

extension CALayer {
    /// How much lower than where it belongs its top is seen as the motions
    /// begin that have not begun yet: its own, and those of what it is in.
    var setOff: CGFloat {
        sequence(first: self, next: \.superlayer).reduce(0) { sum, layer in
            (layer.animationKeys() ?? []).reduce(sum) { sum, key in
                guard let motion = layer.animation(forKey: key) as? CABasicAnimation, motion.isAdditive,
                    motion.beginTime == 0, let from = motion.fromValue as? NSValue
                else { return sum }
                switch motion.keyPath {
                case "position": return sum + from.cgPointValue.y
                case "bounds.size": return sum - layer.anchorPoint.y * from.cgSizeValue.height
                default: return sum
                }
            }
        }
    }
}

/// One picture of a Terminal's rows, with the first of them at its top.
final class GridPlane: UIView {
    fileprivate(set) var screen: Screen?
    fileprivate var columns: UInt16 = 0
    fileprivate var rows: UInt16 = 0
    /// The rows have their own size, whether the view has room for all or not.
    fileprivate var own = false
    var paint: ((GridPlane) -> Void)?

    var area: CGRect { bounds.insetBy(dx: 8, dy: 0) }

    fileprivate static let motion = "rows-"
    fileprivate var motions: [String] { layer.animationKeys()?.filter { $0.hasPrefix(Self.motion) } ?? [] }

    /// Where its first row is seen now.
    var top: CGFloat { motions.isEmpty ? frame.minY : layer.presentation()?.frame.minY ?? frame.minY }

    init() {
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        contentMode = .topLeft
        isOpaque = true
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    override func draw(_ rect: CGRect) { paint?(self) }

    fileprivate func stop() {
        for key in motions { layer.removeAnimation(forKey: key) }
    }
}

/// The pictures of a Terminal in its view. The keyboard gives the view another
/// height at once, and its lower edge goes there in a moment. The computer
/// hears of it later: it takes rows away at the top, or brings them back from
/// the history, and the cursor's row stays. The picture in front goes there
/// beforehand, in the very motion of the edge, so that the last row is never
/// covered; and nothing is seen to change as the computer's screen comes.
@MainActor
final class GridPlanes {
    private(set) var front = GridPlane()
    /// Behind it, only while it moves or waits: the rows over its first one.
    private(set) var back = GridPlane()
    /// The screen in front is not as high as the view yet.
    private(set) var waits = false
    private var count = 0
    private lazy var end = MotionEnd(self)

    init() { back.isHidden = true }

    var moves: Bool { !front.motions.isEmpty }

    /// Puts the picture of `screen` at `place`. One that is its `own` size
    /// goes there from where it stood, which is `lift` lower if the view went
    /// up under it, as the view's `edge` does; `above` gives the page over it,
    /// and how many of its rows are, for the place that becomes free at the
    /// top. Whether the picture is to be drawn anew.
    func put(
        _ screen: Screen, at place: CGRect, lift: CGFloat, own: Bool, waits: Bool, as edge: CABasicAnimation?,
        row: CGFloat,
        above: () -> (page: Screen, rows: Int)?
    ) -> Bool {
        let stays =
            own && front.own && front.columns == screen.columns && front.frame.width == place.width && !place.isEmpty
        let same = stays && front.rows == screen.rows
        self.waits = waits
        defer {
            (front.screen, front.columns, front.rows, front.own) = (screen, screen.columns, screen.rows, own)
            if !waits && !moves { leave() }
        }
        guard same || front.frame != place || front.screen !== screen else { return false }
        UIView.performWithoutAnimation {
            if same {
                shift(to: place, lift: lift, row: row, as: edge, above: above)
            } else {
                if stays && moves { handOver() } else { settle() }
                front.frame = place
                // A plain shell's screen is made higher or lower as it is: its
                // picture of before cannot be drawn again.
                if back.screen === screen { lay(above(), row: row) }
            }
        }
        return !same
    }

    /// The same rows belong elsewhere.
    private func shift(
        to place: CGRect, lift: CGFloat, row: CGFloat, as edge: CABasicAnimation?,
        above: () -> (page: Screen, rows: Int)?
    ) {
        let step = place.minY - front.frame.minY
        if step > 0, back.isHidden { lay(above(), row: row) }
        front.frame = place
        back.frame.origin.y += step
        if let edge, lift != step { move(from: lift - step, as: edge) }
    }

    /// The page that ends where the picture in front begins.
    private func lay(_ above: (page: Screen, rows: Int)?, row: CGFloat) {
        guard let above else {
            back.isHidden = true
            return
        }
        back.screen = above.page
        back.frame = CGRect(
            x: 0, y: front.frame.minY - CGFloat(above.rows) * row, width: front.frame.width,
            height: CGFloat(above.page.rows) * row + 1)
        back.isHidden = false
        back.setNeedsDisplay()
    }

    /// The next screen goes on in the motion of the one before. That stays
    /// under it: the rows that the new one no longer has are still seen for a
    /// moment.
    private func handOver() {
        let motions = front.motions
        swap(&front, &back)
        front.stop()
        for key in motions {
            if let motion = back.layer.animation(forKey: key) { front.layer.add(motion, forKey: key) }
        }
        back.superview?.insertSubview(front, aboveSubview: back)
        front.isHidden = false
    }

    private func move(from way: CGFloat, as edge: CABasicAnimation) {
        count &+= 1
        for plane in [front, back] where !plane.isHidden {
            guard let motion = edge.copy() as? CABasicAnimation else { return }
            motion.keyPath = "position.y"
            motion.fromValue = way
            motion.toValue = 0
            motion.byValue = nil
            motion.isAdditive = true
            motion.isCumulative = false
            motion.isRemovedOnCompletion = true
            motion.delegate = end
            plane.layer.add(motion, forKey: "\(GridPlane.motion)\(count)")
        }
    }

    /// Everything stands where it belongs at once.
    func settle() {
        front.stop()
        back.stop()
        if !waits { leave() }
    }

    fileprivate func ended() {
        if !waits && !moves { leave() }
    }

    private func leave() {
        guard !back.isHidden else { return }
        back.isHidden = true
        back.stop()
        back.layer.contents = nil
        back.screen = nil
    }
}

private final class MotionEnd: NSObject, CAAnimationDelegate {
    private weak var planes: GridPlanes?
    init(_ planes: GridPlanes) { self.planes = planes }
    func animationDidStop(_ motion: CAAnimation, finished: Bool) {
        let planes = planes
        MainActor.assumeIsolated { planes?.ended() }
    }
}
