#if DEBUG
    import QuartzCore
    import SwiftUI

    /// -MoonshipTestMeasure: scrolls a chat from its end to its beginning at
    /// a fling's speed, older items loading on the way, and writes to
    /// Documents/chat-measure.json how many frames came late and how far what
    /// was in view moved when a page came.
    @MainActor final class ChatMeasure {
        static let on = ProcessInfo.processInfo.arguments.contains("-MoonshipTestMeasure")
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

        func run(feed: ChatFeed, position: Binding<ScrollPosition>) async {
            try? await Task.sleep(for: .seconds(4))
            let link = CADisplayLink(target: self, selector: #selector(tick))
            link.add(to: .main, forMode: .common)
            self.link = link
            let began = Date()
            let first = feed.items.count
            var sizes = [Int]()
            var jumps = [Double]()
            var pages = 0
            while Date().timeIntervalSince(began) < 300 {
                if feed.paging {
                    // A page comes: hold still; what is in view must stay where it is,
                    // so the offset grows by exactly what came above.
                    let before = geometry
                    let had = feed.items.count
                    while feed.paging { try? await Task.sleep(for: .milliseconds(16)) }
                    try? await Task.sleep(for: .milliseconds(250))
                    let grew = geometry.height - before.height
                    jumps.append(abs((geometry.width - before.width) - grew))
                    sizes.append(feed.items.count - had)
                    pages += 1
                    continue
                }
                if geometry.width <= 1 && !feed.more { break }
                // About 2,400 points a second, a quick finger's fling.
                position.wrappedValue.scrollTo(y: max(0, geometry.width - 40))
                try? await Task.sleep(for: .milliseconds(16))
            }
            link.invalidate()
            let result: [String: Any] = [
                "items": feed.items.count, "first": first, "pageSizes": Array(sizes.prefix(12)),
                "pages": pages, "frames": frames, "late": late,
                "longestMs": Int(longest * 1000), "seconds": Int(Date().timeIntervalSince(began)),
                "largestJump": jumps.max() ?? 0, "jumpsOverOnePoint": jumps.filter { $0 > 1 }.count,
            ]
            if let data = try? JSONSerialization.data(withJSONObject: result, options: [.sortedKeys]),
                let folder = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first
            {
                try? data.write(to: folder.appendingPathComponent("chat-measure.json"))
            }
        }
    }
#endif
