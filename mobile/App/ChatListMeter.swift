#if DEBUG
    import QuartzCore
    import UIKit

    /// -MoonshipTestMeasure drives a chat from its end to its beginning, 40
    /// points a frame, older items loading on the way; with
    /// -MoonshipTestMeasureFinger nothing is driven and a finger scrolls. It
    /// reads where each row in sight is in the window, every frame and around
    /// every page that goes in, and writes to Documents/chat-measure.json and
    /// into the element "chat-measure" for a UI test:
    /// - pageMoves: for each page, how far a row in sight moved on the screen
    ///   as it went in;
    /// - driven: frames where a row moved other than by the step driven;
    /// - still: frames under a finger that held still where a row moved;
    /// - late frames, and rows whose height on screen wasn't the one measured.
    /// The element tells how far it is every half second, "done" at the end:
    /// at the beginning, or after -MoonshipTestMeasureFor seconds (300).
    @MainActor final class ChatListMeter {
        static let on = ProcessInfo.processInfo.arguments.contains { $0.hasPrefix("-MoonshipTestMeasure") }
        static let finger = ProcessInfo.processInfo.arguments.contains("-MoonshipTestMeasureFinger")
        private static let limit: TimeInterval = {
            let seconds = UserDefaults.standard.integer(forKey: "MoonshipTestMeasureFor")
            return seconds > 0 ? TimeInterval(seconds) : 300
        }()
        private weak var list: ChatListView?
        private var link: CADisplayLink?
        private var last: CFTimeInterval = 0
        private var frames = 0
        private var late = 0
        private var longest: CFTimeInterval = 0
        private var previous: [String: CGFloat] = [:]
        /// What the meter scrolled by since the last frame.
        private var step: CGFloat?
        private var translation: CGPoint?
        private var pageMoves: [Double] = []
        private var driven: [Double] = []
        private var still: [Double] = []
        private var pagesUnderStillFinger = 0
        /// Where the finger was when the last page went in, and for how many
        /// frames it has been there since: a quick page comes in the frame
        /// the finger stops in.
        private var met: (at: CGPoint, frames: Int)?
        /// Pages of older items that came, as the feed holds them.
        private var feedPages = 0
        private var held = 0
        private var began = Date()
        private var first = 0
        private var done = false
        private let element = UIView(frame: CGRect(x: 0, y: 0, width: 1, height: 1))

        init(list: ChatListView) {
            self.list = list
            element.isAccessibilityElement = true
            element.accessibilityIdentifier = "chat-measure"
            element.accessibilityValue = "running"
            list.addSubview(element)
            Task { @MainActor [weak self] in
                try? await Task.sleep(for: .seconds(4))
                self?.start()
            }
        }

        private func start() {
            guard let list else { return }
            began = Date()
            first = list.feed.items.count
            if !Self.finger { list.release() }
            let link = CADisplayLink(target: self, selector: #selector(tick))
            link.add(to: .main, forMode: .common)
            self.link = link
        }

        func places() -> [String: CGFloat]? { link == nil ? nil : list?.places() }

        /// Rows went in; a page if they came above.
        func applied(before: [String: CGFloat]?, page: Bool) {
            guard let list, let before, page else { return }
            let after = list.places()
            let moves = before.compactMap { id, y in after[id].map { abs(Double($0 - y)) } }
            pageMoves.append(moves.max() ?? -1)
            guard let held = stillFinger() else { return }
            if held == translation { pagesUnderStillFinger += 1 } else { met = (held, 0) }
        }

        /// Where the finger is while one drags the list; nil when none does,
        /// at the moment it lands, and while the list glides on its own.
        private func stillFinger() -> CGPoint? {
            guard let scroll = list?.collection, scroll.isTracking, !scroll.isDecelerating,
                scroll.panGestureRecognizer.state == .changed
            else { return nil }
            return scroll.panGestureRecognizer.translation(in: scroll)
        }

        @objc private func tick(_ link: CADisplayLink) {
            guard let list, !done else { return }
            if last > 0 {
                let gap = link.timestamp - last
                frames += 1
                longest = max(longest, gap)
                // Late: a frame that took more than one and a half of its time.
                if gap > (link.targetTimestamp - link.timestamp) * 1.5 { late += 1 }
            }
            last = link.timestamp
            if list.feed.items.count > held {
                if held > 0 { feedPages += 1 }
                held = list.feed.items.count
            }
            let now = list.places()
            let scroll = list.collection
            let moved = now.compactMap { id, y in previous[id].map { Double(y - $0) } }
            if let step {
                if let worst = moved.map({ abs($0 - Double(step)) }).max() { driven.append(worst) }
            } else if Self.finger, let t = stillFinger() {
                if let translation, t == translation, let worst = moved.map(abs).max() { still.append(worst) }
                translation = t
                if let stood = met {
                    met = stood.at == t && stood.frames < 2 ? (t, stood.frames + 1) : nil
                    if stood.at == t && stood.frames == 2 { pagesUnderStillFinger += 1 }
                }
            } else {
                translation = nil
                met = nil
            }
            previous = now
            let top = -scroll.adjustedContentInset.top
            if !Self.finger {
                // About 2,400 points a second at 60 frames: a quick finger's fling.
                let move = min(40, scroll.contentOffset.y - top)
                if move > 0.5 {
                    scroll.contentOffset.y -= move
                    step = move
                } else {
                    step = nil
                }
            }
            let atTop = scroll.contentOffset.y - top < 1 && !list.feed.more && !list.feed.paging
            if atTop || Date().timeIntervalSince(began) > Self.limit {
                finish()
            } else if frames % 30 == 0, let data = result() {
                element.accessibilityValue = String(decoding: data, as: UTF8.self)
            }
        }

        private func finish() {
            done = true
            link?.invalidate()
            guard let data = result() else { return }
            if let folder = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first {
                try? data.write(to: folder.appendingPathComponent("chat-measure.json"))
            }
            element.accessibilityValue = String(decoding: data, as: UTF8.self)
        }

        private func result() -> Data? {
            guard let list else { return nil }
            func over(_ values: [Double]) -> Int { values.filter { $0 > 0.5 }.count }
            let result: [String: Any] = [
                "done": done, "finger": Self.finger, "items": list.feed.items.count, "first": first,
                "seconds": Int(Date().timeIntervalSince(began)), "frames": frames, "late": late,
                "longestMs": Int(longest * 1000),
                "feedPages": feedPages, "pages": pageMoves.count,
                "pageMoves": pageMoves.map { ($0 * 100).rounded() / 100 },
                "pageMovesOverHalfAPoint": over(pageMoves),
                "pagesWithoutARowInSight": pageMoves.filter { $0 < 0 }.count,
                "drivenFrames": driven.count, "drivenOverHalfAPoint": over(driven), "drivenLargest": driven.max() ?? 0,
                "stillFrames": still.count, "stillOverHalfAPoint": over(still), "stillLargest": still.max() ?? 0,
                "pagesUnderAStillFinger": pagesUnderStillFinger,
                "rowsUnlikeMeasured": list.unlike, "held": Double(list.held),
                // How far the list is from where older items load: 1.5 of its height from the top.
                "beforeLoading": Double(list.collection.contentOffset.y - list.collection.bounds.height * 1.5),
            ]
            return try? JSONSerialization.data(withJSONObject: result, options: [.sortedKeys])
        }
    }
#endif
