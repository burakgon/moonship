import UIKit

/// A finger that marks text and comes near the edge of what is in sight takes
/// the text on with it, the faster the further out it is, for as long as it
/// stays there.
@MainActor final class EdgePull {
    /// So far into what is in sight an edge begins.
    static let edge: CGFloat = 36
    /// A finger that only rests where it came down pulls nothing.
    static let least: CGFloat = 8

    private var link: CADisplayLink?
    private var last: TimeInterval = 0
    private var began: CGFloat?
    private(set) var depth: CGFloat = 0
    /// So deep in the edge, and so long since the last time.
    private let goes: (_ depth: CGFloat, _ seconds: TimeInterval) -> Void

    init(_ goes: @escaping (_ depth: CGFloat, _ seconds: TimeInterval) -> Void) { self.goes = goes }

    var isPulling: Bool { link != nil }

    /// How deep in an edge something is: 1 at the edge itself, more beyond it,
    /// and less than 0 at the top.
    static func depth(_ y: CGFloat, from top: CGFloat, to bottom: CGFloat) -> CGFloat {
        let edge = min(edge, max(1, (bottom - top) / 5))
        if y < top + edge { return (y - top - edge) / edge }
        if y > bottom - edge { return (y - bottom + edge) / edge }
        return 0
    }

    /// How fast it goes so deep in, with its sign: what it goes at first, and
    /// how much more at the edge itself.
    static func pace(_ depth: CGFloat, least: CGFloat, more: CGFloat, most: CGFloat) -> CGFloat {
        depth == 0 ? 0 : copysign(min(most, least + more * depth * depth), depth)
    }

    /// The finger is here now.
    func moved(_ y: CGFloat, from top: CGFloat, to bottom: CGFloat, on view: UIView) {
        let start = began ?? y
        began = start
        depth = Self.depth(y, from: top, to: bottom)
        guard depth != 0, isPulling || (y - start) * depth > 0 && abs(y - start) >= Self.least else { return stop() }
        guard link == nil else { return }
        last = 0
        let link = CADisplayLink(target: Clock(self), selector: #selector(Clock.frame(_:)))
        let rate = Float(view.window?.windowScene?.screen.maximumFramesPerSecond ?? 60)
        link.preferredFrameRateRange = CAFrameRateRange(minimum: min(60, rate), maximum: rate, preferred: rate)
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    /// The finger is gone.
    func ended() {
        began = nil
        stop()
    }

    private func stop() {
        depth = 0
        link?.invalidate()
        link = nil
    }

    private func frame(_ link: CADisplayLink) {
        let seconds = last == 0 ? link.targetTimestamp - link.timestamp : link.targetTimestamp - last
        last = link.targetTimestamp
        goes(depth, min(1.0 / 20, max(0, seconds)))
    }

    /// A display link holds what it calls.
    private final class Clock {
        weak var pull: EdgePull?
        init(_ pull: EdgePull) { self.pull = pull }
        @MainActor @objc func frame(_ link: CADisplayLink) {
            guard let pull else { return link.invalidate() }
            pull.frame(link)
        }
    }
}
