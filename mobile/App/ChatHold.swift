import SwiftUI
import UIKit

/// Holds what is in view still when rows above it change: the first row in
/// sight keeps its place on the screen. When it moves in the content,
/// because older items came above or a row above was measured anew, the
/// scroll view's offset moves by as much, on the UIScrollView itself while
/// the layout is made. Growth below it, such as the last turn streaming,
/// moves nothing. At the end the end is followed instead.
@MainActor final class ChatHold {
    weak var scroll: UIScrollView?
    var following = true
    /// SwiftUI is told the offset too, so that it doesn't put its own back.
    var align: ((CGFloat) -> Void)?
    /// Rows by their frame in the feed's content, and how many of each are
    /// laid out: a lazy stack may show a row's new instance before its old
    /// one says it is gone.
    private var frames: [String: CGRect] = [:]
    private var shown: [String: Int] = [:]
    private var rows: [String: CGRect] { frames.filter { (shown[$0.key] ?? 0) > 0 } }
    private(set) var anchor: String?
    /// Where the row held began when last seen; it outlasts the row being
    /// built anew around an insertion.
    private var anchorY: CGFloat = 0
    /// All the hold has moved the offset by: the meter reads it.
    private(set) var moved: CGFloat = 0
    /// What is in sight, in the content.
    private(set) var seen = CGRect.zero

    /// A row says where it is in the content.
    func report(_ id: String, _ frame: CGRect) {
        frames[id] = frame
        guard id == anchor else { return }
        let shift = frame.minY - anchorY
        anchorY = frame.minY
        guard let scroll, !following, abs(shift) > 0.01 else { return }
        scroll.contentOffset.y += shift
        align?(scroll.contentOffset.y)
        moved += shift
    }

    func appeared(_ id: String) { shown[id, default: 0] += 1 }

    /// Older items went in above. The rows below them are pushed out of
    /// the lazy layout and say nothing, so the page itself says how far:
    /// what the content grew by. The row held comes back where it was, and
    /// what measuring the new rows changes after, its own reports correct.
    func prepended(_ grew: CGFloat) {
        guard let scroll, !following, abs(grew) > 0.01 else { return }
        anchorY += grew
        scroll.contentOffset.y += grew
        align?(scroll.contentOffset.y)
        moved += grew
    }

    /// A row left the layout.
    func gone(_ id: String) {
        shown[id, default: 0] -= 1
        if shown[id, default: 0] <= 0 {
            shown[id] = nil
            if id != anchor { frames[id] = nil }
        }
    }

    /// After the feed was scrolled: the row held stays while it is laid out
    /// and anywhere in sight, so that a finger never swaps it in the middle
    /// of a page; else the first row in sight.
    func pick(_ visible: CGRect) {
        seen = visible
        func inSight(_ frame: CGRect) -> Bool { frame.maxY > visible.minY && frame.minY < visible.maxY }
        if let anchor, let frame = rows[anchor], inSight(frame) { return }
        if let first = rows.filter({ inSight($0.value) }).min(by: { $0.value.minY < $1.value.minY }) {
            anchor = first.key
            anchorY = first.value.minY
        }
    }

    var counts: String {
        let live = rows
        let lowest = live.values.map(\.minY).min() ?? -1
        let highest = live.values.map(\.maxY).max() ?? -1
        let ids = live.sorted { $0.value.minY < $1.value.minY }.prefix(3).map(\.key).joined(separator: ",")
        return
            "ids \(ids) live \(live.count) frames \(frames.count) rows \(Int(lowest))–\(Int(highest)) seen \(Int(seen.minY))–\(Int(seen.maxY))"
    }

    /// Where a row laid out begins in the content.
    func y(of id: String) -> CGFloat? { rows[id]?.minY }

    /// Where every row laid out begins: the meter keeps a page's start.
    var places: [String: CGFloat] { rows.mapValues(\.minY) }

    /// The first row in sight that was laid out at a page's start, too.
    func firstInSight(among start: [String: CGFloat]) -> (id: String, y: CGFloat)? {
        rows.filter { start[$0.key] != nil && $0.value.maxY > seen.minY && $0.value.minY < seen.maxY }
            .min { $0.value.minY < $1.value.minY }.map { ($0.key, $0.value.minY) }
    }
}

/// Finds the UIScrollView a SwiftUI ScrollView is drawn with, from inside
/// its content.
struct ChatScrollFinder: UIViewRepresentable {
    let found: (UIScrollView) -> Void

    func makeUIView(context: Context) -> Finder { Finder(found: found) }
    func updateUIView(_ view: Finder, context: Context) {}

    final class Finder: UIView {
        let found: (UIScrollView) -> Void
        init(found: @escaping (UIScrollView) -> Void) {
            self.found = found
            super.init(frame: .zero)
            isUserInteractionEnabled = false
        }
        required init?(coder: NSCoder) { nil }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            var view = superview
            while let next = view {
                if let scroll = next as? UIScrollView {
                    found(scroll)
                    return
                }
                view = next.superview
            }
        }
    }
}
