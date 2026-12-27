import MoonshipBridge
import SwiftUI
import UIKit

/// One of the messages that wait, in a person's hand. The others stay as they
/// stood when it was taken, and make room where it would stand.
struct HeldMessage: Equatable {
    let id: String
    /// All that waited then, from the first on, and how tall each is.
    let ids: [String]
    private let tall: [CGFloat]
    /// What is between two of them.
    private let gap: CGFloat
    /// A line of this height stands before the one of that place, or after all
    /// of them.
    private let line: Line?
    struct Line: Equatable {
        let place: Int
        let tall: CGFloat
    }
    /// Which of them it would be if it were let go of.
    private(set) var place: Int
    /// How far it is from where it stood.
    private(set) var way: CGFloat = 0
    /// It was let go of: while it glides to its place no finger has it.
    private(set) var rests = false

    init?(_ id: String, of ids: [String], tall: [CGFloat], gap: CGFloat, line: Line? = nil) {
        guard let at = ids.firstIndex(of: id), ids.count > 1, tall.count == ids.count else { return nil }
        (self.id, self.ids, self.tall, self.gap, self.line, place) = (id, ids, tall, gap, line, at)
    }

    /// All of them, in the order they would have.
    var order: [String] {
        var order = ids.filter { $0 != id }
        order.insert(id, at: place)
        return order
    }
    /// From the top of the first to the foot of the last.
    var reach: CGFloat { stand(ids).foot }

    /// What waits `now`, with it right behind the one it was put behind. Others
    /// came, went or were moved while it was held, and stay as they are.
    func order(of now: [String]) -> [String]? {
        guard now.contains(id) else { return nil }
        var others = now.filter { $0 != id }
        let before = order.prefix(place).last(where: others.contains)
        others.insert(id, at: before.flatMap(others.firstIndex).map { $0 + 1 } ?? 0)
        return others
    }

    /// The top of each in an order, and the foot of the last.
    private func stand(_ order: [String]) -> (tops: [String: CGFloat], line: CGFloat, foot: CGFloat) {
        var (tops, mark, y) = ([String: CGFloat](), CGFloat(0), CGFloat(0))
        func pass() {
            mark = y
            y += (line?.tall ?? 0) + gap
        }
        for (at, one) in order.enumerated() {
            if at == line?.place { pass() }
            tops[one] = y
            y += tall[ids.firstIndex(of: one) ?? 0] + gap
        }
        if let line, line.place >= order.count { pass() }
        return (tops, mark, y - gap)
    }

    /// The finger took it so far. Each other one makes way as the near edge of
    /// what is held goes past its middle. Beyond the first and the last there
    /// is no place: it goes along a little, and less and less.
    mutating func move(by far: CGFloat) {
        guard !rests, let own = ids.firstIndex(of: id) else { return }
        let home = stand(ids)
        let top = (home.tops[id] ?? 0) + far
        let foot = top + tall[own]
        place = ids.indices.count { at in
            let middle = (home.tops[ids[at]] ?? 0) + tall[at] / 2
            return at < own && top >= middle || at > own && foot > middle
        }
        let over = min(0, top) + max(0, foot - home.foot)
        way = far - over + over / (1 + abs(over) / 24)
    }

    /// It is let go of where it is, or `home`: it goes to its place.
    mutating func rest(home: Bool = false) {
        rests = true
        if home { place = ids.firstIndex(of: id) ?? place }
        way = (stand(order).tops[id] ?? 0) - (stand(ids).tops[id] ?? 0)
    }

    /// How far one of them is from where it stood; nil, the line.
    func way(of one: String?) -> CGFloat {
        if one == id { return way }
        let (now, home) = (stand(order), stand(ids))
        guard let one else { return now.line - home.line }
        return (now.tops[one] ?? 0) - (home.tops[one] ?? 0)
    }
}

/// Moves the messages that wait among each other with the finger. While one is
/// held they stay as they stood when it was taken, whatever the chat tells.
@MainActor @Observable final class QueueCarry {
    /// The message that is held, or glides to its place.
    private(set) var held: HeldMessage?
    /// What waited as it was taken: that is shown until it stands again.
    private var frozen = [ChatItem]()
    /// The order it was let go of in, until the chat tells one.
    private var landed: [String]?
    /// The finger on one of them: where it took that, and whether it went on
    /// from there. Until it does, the message is only held for its menu.
    @ObservationIgnored private var finger: (id: String, y: CGFloat, went: Bool)?
    private static let slop: CGFloat = 10

    /// So far the list goes under the finger: to the first and to the last.
    var reach: CGFloat? { finger?.went == true ? held?.reach : nil }

    /// The messages in the order they are shown.
    func shown(_ feed: ChatFeed) -> [ChatItem] {
        if held != nil { return frozen }
        let queued = feed.queued
        guard let landed, Set(landed) == Set(queued.map(\.id)) else { return queued }
        return landed.compactMap { id in queued.first { $0.id == id } }
    }

    /// The chat told another order, or another message.
    func told() { landed = nil }

    /// A message is taken hold of, goes along with the finger, and is let go of.
    /// True: it was only held, and its menu is asked for. One that cannot be
    /// moved is not `taken`, and has its menu all the same.
    func hold(
        _ step: HoldToMove.Step, _ y: CGFloat, _ id: String, of feed: ChatFeed, taken: () -> HeldMessage?
    ) -> Bool {
        switch step {
        case .began:
            finger = (id, y, false)
            guard held == nil, let taken = taken() else { return false }
            frozen = shown(feed)
            withAnimation(.snappy) { held = taken }
        case .moved:
            guard let from = finger, from.id == id else { return false }
            if abs(y - from.y) >= Self.slop { finger?.went = true }
            guard var next = held, next.id == id, !next.rests else { return false }
            let place = next.place
            next.move(by: y - from.y)
            if next.place == place { held = next } else { withAnimation(.snappy) { held = next } }
        case .ended, .cancelled:
            guard let from = finger, from.id == id else { return false }
            finger = nil
            // A call or another screen takes it out of the hand: nobody put it anywhere.
            let went = step == .ended && from.went
            if var last = held, last.id == id, !last.rests {
                last.rest(home: !went)
                withAnimation(.snappy) {
                    held = last
                } completion: {
                    self.held = nil
                }
                if went { put(last, in: feed) }
            }
            return step == .ended && !went
        }
        return false
    }

    /// The chat is asked once to have it where it was let go of.
    private func put(_ held: HeldMessage, in feed: ChatFeed) {
        let now = feed.queued.map(\.id)
        guard let order = held.order(of: now), order != now, let place = order.firstIndex(of: held.id) else { return }
        landed = order
        Task {
            // Taken, the chat tells the new order in a moment.
            if await feed.ask(["do": "move", "id": held.id, "place": place]).value {
                try? await Task.sleep(for: .seconds(3))
            }
            if landed == order { withAnimation(.snappy) { landed = nil } }
        }
    }
}

/// Opens the menu of a message for who tapped its words, or held them and let go
/// of them where they were: the one beside it, as a finger on that does.
@MainActor final class QueueMenus {
    private let marks = NSMapTable<NSString, UIView>.strongToWeakObjects()
    private let words = NSHashTable<UIView>.weakObjects()

    /// Stands behind the button of a message's menu, or behind its words.
    struct Mark: UIViewRepresentable {
        let menus: QueueMenus
        var id: String?

        func makeUIView(context: Context) -> UIView {
            let mark = UIView()
            mark.isUserInteractionEnabled = false
            return mark
        }

        func updateUIView(_ mark: UIView, context: Context) {
            if let id { menus.marks.setObject(mark, forKey: id as NSString) } else { menus.words.add(mark) }
        }
    }

    /// The finger is on the words of a message, and they open its menu.
    func hears(_ touch: UITouch) -> Bool {
        words.allObjects.contains { $0.window != nil && $0.bounds.contains(touch.location(in: $0)) }
    }

    func open(_ id: String) {
        guard let mark = marks.object(forKey: id as NSString), let window = mark.window else { return }
        let middle = mark.convert(CGPoint(x: mark.bounds.midX, y: mark.bounds.midY), to: nil)
        window.menuButtons.first { $0.convert($0.bounds, to: nil).contains(middle) }?.performPrimaryAction()
    }
}

/// Takes hold of what it is on after a moment, and goes along with the finger:
/// a list that scrolls does not, once it has. Near an end of what is seen of the
/// list, that goes on by itself.
struct HoldToMove: UIGestureRecognizerRepresentable {
    enum Step {
        case began, moved, ended, cancelled
    }

    /// The coordinate space of all it is moved among, which stays where it is:
    /// the finger's height is told in that.
    let among: String
    /// How tall all of that is: the list goes no further than to its ends.
    let reach: () -> CGFloat?
    let step: (Step, CGFloat) -> Void

    func makeCoordinator(converter: CoordinateSpaceConverter) -> HoldScroll { HoldScroll() }

    func makeUIGestureRecognizer(context: Context) -> UILongPressGestureRecognizer {
        let hold = UILongPressGestureRecognizer()
        hold.minimumPressDuration = 0.4
        return hold
    }

    func handleUIGestureRecognizerAction(_ hold: UILongPressGestureRecognizer, context: Context) {
        let (y, scroll) = (context.converter.location(in: .named(among)).y, context.coordinator)
        switch hold.state {
        case .began:
            step(.began, y)
            scroll.begins(hold, y, self)
        case .changed:
            scroll.hears(y)
            step(.moved, y)
        default:
            scroll.ends()
            step(hold.state == .ended ? .ended : .cancelled, y)
        }
    }
}

/// Scrolls the list around what is held while the finger is near an end of what
/// is seen of it, as far as there is more of what that is moved among.
@MainActor final class HoldScroll: NSObject {
    /// The finger's height among them, and by how much it is another in the view
    /// that hears it.
    private var (y, gap) = (CGFloat(0), CGFloat(0))
    /// Where in the window it came down. Asked in no view, a recognizer tells the place on
    /// the display as that is held upright: across it, where the display lies on its side.
    private var from: CGFloat = 0
    private var one: HoldToMove?
    private weak var hold: UIGestureRecognizer?
    private weak var list: UIScrollView?
    private var link: CADisplayLink?

    func begins(_ hold: UIGestureRecognizer, _ y: CGFloat, _ one: HoldToMove) {
        ends()
        (self.hold, self.one, from) = (hold, one, hold.location(in: hold.view?.window).y)
        hears(y)
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.hastens(in: hold.view?.window)
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    func hears(_ y: CGFloat) { (self.y, gap) = (y, y - (hold?.location(in: hold?.view).y ?? 0)) }

    func ends() {
        link?.invalidate()
        (list as? ChatCollectionView)?.carried = false
        (link, one, list) = (nil, nil, nil)
    }

    @objc private func tick(_ link: CADisplayLink) { goes(for: link.targetTimestamp - link.timestamp) }

    /// So near to an end of what is seen of the list it scrolls by itself, and
    /// at most so fast: in points, and in points a second.
    private static let edge: CGFloat = 56
    private static let speed: CGFloat = 900

    /// How far a list goes on by itself in `time` under a finger that is near
    /// an end of what is `seen` of it: the nearer, the faster. One that came
    /// down `from` there does not take it along before it moves that way.
    static func pull(_ finger: CGFloat, from: CGFloat, in seen: CGRect, for time: TimeInterval) -> CGFloat {
        guard seen.height > 4 * edge else { return 0 }
        let over = finger < from ? (seen.minY + edge - finger) / edge : 0
        let under = finger > from ? (finger - seen.maxY + edge) / edge : 0
        return (over > 0 ? -min(1, over) : max(0, min(1, under))) * speed * time
    }

    func goes(for time: TimeInterval) {
        // Gone from under the finger, nothing is held any more.
        guard let hold, let one, let view = hold.view, let window = view.window,
            let list = sequence(first: view, next: \.superview).first(where: { $0 is UIScrollView }) as? UIScrollView
        else { return ends() }
        guard let reach = one.reach() else { return }
        let finger = hold.location(in: window).y
        let seen = list.convert(list.bounds.inset(by: list.adjustedContentInset), to: window)
        // So much of them lies over what is seen, and under it.
        let (over, under) = (max(0, seen.minY - finger + y), max(0, finger - y + reach - seen.maxY))
        let by = min(under, max(-over, Self.pull(finger, from: from, in: seen, for: time)))
        if by != 0 {
            self.list = list
            (list as? ChatCollectionView)?.carried = true
            list.contentOffset.y += by
        }
        // Whatever took the list along, what is held stays under the finger.
        let now = hold.location(in: view).y + gap
        guard now != y else { return }
        y = now
        one.step(.moved, y)
    }
}

extension CADisplayLink {
    /// As often as the display can.
    @MainActor func hastens(in window: UIWindow?) {
        let rate = Float(window?.windowScene?.screen.maximumFramesPerSecond ?? 60)
        preferredFrameRateRange = CAFrameRateRange(minimum: min(60, rate), maximum: rate, preferred: rate)
    }
}

extension UIView {
    /// What in it opens a menu at a touch.
    var menuButtons: [UIControl] {
        let own = (self as? UIControl).flatMap { $0.showsMenuAsPrimaryAction ? $0 : nil }
        return subviews.flatMap(\.menuButtons) + (own.map { [$0] } ?? [])
    }
}
