#if DEBUG
    import QuartzCore
    import SwiftUI

    /// -MoonshipTestMeasure: scrolls a chat from its end to its beginning at
    /// a fling's speed, older items loading on the way, and writes to
    /// Documents/chat-measure.json how many frames came late and how far what
    /// was in view moved when a page came.
    @MainActor final class ChatMeasure {
        static let on = ProcessInfo.processInfo.arguments.contains { $0.hasPrefix("-MoonshipTestMeasure") }
        /// -MoonshipTestMeasureFinger: nothing is driven; a finger scrolls.
        static let finger = ProcessInfo.processInfo.arguments.contains("-MoonshipTestMeasureFinger")
        /// The scroll offset (width) and the content's height (height).
        var geometry = CGSize.zero
        private var frames = 0
        private var late = 0
        private var longest: CFTimeInterval = 0
        private var last: CFTimeInterval = 0
        private var link: CADisplayLink?

        @objc private func tick(_ link: CADisplayLink) {
            if last > 0 {
                let gap = link.timestamp - last
                frames += 1
                longest = max(longest, gap)
                // Late: a frame that took more than one and a half of its time.
                if gap > (link.targetTimestamp - link.timestamp) * 1.5 { late += 1 }
            }
            last = link.timestamp
        }

        func run(feed: ChatFeed, hold: ChatHold, position: Binding<ScrollPosition>) async {
            try? await Task.sleep(for: .seconds(4))
            let link = CADisplayLink(target: self, selector: #selector(tick))
            link.add(to: .main, forMode: .common)
            self.link = link
            let began = Date()
            let first = feed.items.count
            let anchorAtStart = hold.anchor
            var sizes = [Int]()
            var jumps = [Double]()
            var pages = 0
            var unmeasured = 0
            var why = [String]()
            var screen = [Double]()
            var failures = [String]()
            while Date().timeIntervalSince(began) < 300 {
                if feed.paging {
                    // A page comes. The row first in sight then: how far it moved on the
                    // screen beyond what scrolling moved it, which is how far it moved in
                    // the content less what the hold moved the offset by.
                    let had = feed.items.count
                    let start = hold.places
                    let m0 = hold.moved
                    let o0 = hold.scroll?.contentOffset.y ?? 0
                    while feed.paging { try? await Task.sleep(for: .milliseconds(16)) }
                    // A finger goes on moving: look as soon as the page is laid out.
                    try? await Task.sleep(for: .milliseconds(Self.finger ? 50 : 250))
                    // The first row in sight now that was laid out when the page began: how far
                    // it moved in the content less what the hold moved the offset by.
                    let held = hold.anchor.flatMap { id in start[id].flatMap { _ in hold.y(of: id).map { (id, $0) } } }
                    if let (row, y1) = held ?? hold.firstInSight(among: start), let y0 = start[row] {
                        let jump = abs((y1 - y0) - (hold.moved - m0))
                        jumps.append(jump)
                        screen.append(abs((y1 - (hold.scroll?.contentOffset.y ?? 0)) - (y0 - o0)))
                        if jump > 0.5 {
                            let s = hold.scroll
                            failures.append(
                                "row \(row) held \(hold.anchor == row) shift \(Int(y1 - y0)) moved \(Int(hold.moved - m0)) "
                                    + "offset \(Int((hold.scroll?.contentOffset.y ?? 0) - o0)) "
                                    + "drag \(s?.isDragging == true) decel \(s?.isDecelerating == true)")
                        }
                    } else {
                        unmeasured += 1
                        let was = start.sorted { $0.value < $1.value }.prefix(3).map(\.key).joined(separator: ",")
                        why.append("start \(was) " + hold.counts)
                    }
                    sizes.append(feed.items.count - had)
                    pages += 1
                    continue
                }
                if geometry.width <= 1 && !feed.more { break }
                if !Self.finger {
                    // About 2,400 points a second, a quick finger's fling.
                    // On the UIScrollView, as a finger moves it: SwiftUI's own position, set
                    // to a point, would put the offset back after every layout.
                    if let scroll = hold.scroll {
                        scroll.contentOffset.y = max(-scroll.adjustedContentInset.top, scroll.contentOffset.y - 40)
                    }
                }
                try? await Task.sleep(for: .milliseconds(16))
            }
            link.invalidate()
            let result: [String: Any] = [
                "items": feed.items.count, "first": first, "pageSizes": Array(sizes.prefix(12)),
                "pages": pages, "frames": frames, "late": late,
                "longestMs": Int(longest * 1000), "seconds": Int(Date().timeIntervalSince(began)),
                "largestJump": jumps.max() ?? 0, "jumpsOverHalfAPoint": jumps.filter { $0 > 0.5 }.count,
                "unmeasured": unmeasured, "failures": Array(failures.prefix(6)), "largestScreenMove": screen.max() ?? 0,
                "screenMovesOverHalfAPoint": screen.filter { $0 > 0.5 }.count, "why": Array(why.prefix(6)),
                "finger": Self.finger,
                "scroll": hold.scroll != nil,
                "anchorAtStart": anchorAtStart ?? "none", "moved": Double(hold.moved),
            ]
            if let data = try? JSONSerialization.data(withJSONObject: result, options: [.sortedKeys]),
                let folder = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first
            {
                try? data.write(to: folder.appendingPathComponent("chat-measure.json"))
            }
        }
    }
#endif
