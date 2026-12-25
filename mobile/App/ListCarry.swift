import MoonshipBridge
import SwiftUI
import UIKit

/// A row of the list: of which computer, and what it goes by there.
struct ListPlace: Hashable {
    let host: UUID
    let row: String
}

/// What of the list a person holds, and what was let go of until its
/// computer's list shows it there.
@MainActor @Observable final class ListMoving {
    /// What is held: its computer's list shows that page.
    private(set) var hold: ListHold?
    /// The row that is in the hand, or glides to its place: the list has its
    /// room there and nothing in it.
    private(set) var away: ListPlace?
    /// How many times another place was opened for it: each is felt.
    private(set) var places = 0
    /// The row that was held last: let go of where it was, it opens its menu.
    private(set) var held: ListPlace?
    /// How many times one was held: each has a menu of its own.
    private(set) var holds = 0
    /// So long it is held over a heading before the two come together.
    static let dwell: TimeInterval = 0.5
    /// A finger is on the list.
    @ObservationIgnored var touched = false
    /// A person has a hand on it: a finger, or a row that is in the hand or
    /// glides to its place.
    var taken: Bool { touched || away != nil }

    /// What was let go of, of which computer.
    private struct Landed {
        let id = UUID()
        let host: UUID
        let thing: ListThing
        let landing: ListLanding
    }
    private var landed = [Landed]()
    /// How it is held now. The list is drawn anew only where there is
    /// something to see of it.
    @ObservationIgnored private var now: ListHold?
    /// Since when it is over the same heading.
    @ObservationIgnored private var since: TimeInterval = 0

    /// A row is in the hand, and may be let go of where it is.
    func lift(_ place: ListPlace) {
        (away, held) = (place, place)
        holds += 1
    }

    /// The finger goes on with a thing; with nothing, where a row is only
    /// carried about.
    func take(_ hold: ListHold?) {
        now = hold
        withAnimation(.snappy) { self.hold = hold }
    }

    /// Its middle comes to this height over the rows, at this second; to none
    /// beside the list.
    func hover(at y: CGFloat?, _ sight: ListSight, at time: TimeInterval) {
        guard var hold = now, let shown = self.hold else { return }
        let over = hold.over
        if let y { hold.hover(at: y, sight) } else { hold.leave() }
        if hold.over != over { since = time }
        if hold.over != nil, time - since >= Self.dwell { hold.join() }
        now = hold
        guard hold.landing != shown.landing else { return }
        if hold.room != shown.room { places += 1 }
        withAnimation(.snappy(duration: 0.28)) { self.hold = hold }
    }

    /// Lets go of it: what it is and where it lands. Its row stays empty until
    /// `rest()`.
    func letGo() -> (thing: ListThing, landing: ListLanding)? {
        let last = now
        now = nil
        if hold != nil { withAnimation(.snappy) { hold = nil } }
        return last.map { ($0.thing, $0.landing) }
    }

    /// Its row is in the list again.
    func rest() {
        _ = letGo()
        if away != nil { away = nil }
    }

    /// Shows a thing where it landed, until `settle(_:)`.
    func land(_ thing: ListThing, _ landing: ListLanding, on host: UUID) -> UUID {
        let one = Landed(host: host, thing: thing, landing: landing)
        withAnimation(.snappy) { landed.append(one) }
        return one.id
    }

    /// Its computer's list shows it there, or it was not done.
    func settle(_ id: UUID) { withAnimation(.snappy) { landed.removeAll { $0.id == id } } }

    /// The page of a computer as its list shows it. While something of it is
    /// held that is the page it was taken from, whatever is told meanwhile.
    func page(of host: UUID, _ told: () -> ListPage) -> ListPage {
        if let hold, away?.host == host { return hold.page }
        let landed = landed.filter { $0.host == host }
        let page = told()
        guard !landed.isEmpty, page.whole else { return page }
        return landed.reduce(page) { $0.moved($1.thing, to: $1.landing) }.settled
    }

    /// Whether what is held would go into a group.
    func enters(_ group: String, of host: UUID) -> Bool {
        guard let hold, away?.host == host else { return false }
        if hold.joins { return hold.over == .group(group) }
        return hold.page.group(over: hold.thing) == group && hold.home.group(over: hold.thing) != group
    }
}

/// What a person takes hold of with a row of the list.
struct ListLift {
    /// None of what has no other place to go to: it is carried about, and goes
    /// home as it is let go of.
    let hold: ListHold?
    /// Why its computer would not move it: it is let go home, and that is said.
    let refused: ArrangeIssue?
    /// A picture of the row, with all in it that stands under it.
    let picture: (RowGrip.Face) -> UIImage?
    /// Rows of others stand over those of its computer, and under them.
    let above, below: Bool
}

/// Stands behind the face of a row of the list: where that is while something
/// is moved over it, and what a person takes hold of with it.
struct RowGrip: UIViewRepresentable {
    /// Where a row's face is in its cell, and how large that is.
    struct Face {
        let rect: CGRect
        let cell: CGSize
    }

    let place: ListPlace
    let carrier: ListCarrier
    /// Nothing for a row that stays where it is.
    let lift: () -> ListLift?

    func makeUIView(context: Context) -> Mark { Mark(carrier) }

    func updateUIView(_ mark: Mark, context: Context) {
        (mark.place, mark.lift) = (place, lift)
    }

    final class Mark: UIView {
        fileprivate var place: ListPlace?
        fileprivate var lift: (() -> ListLift?)?
        private weak var carrier: ListCarrier?

        fileprivate init(_ carrier: ListCarrier) {
            self.carrier = carrier
            super.init(frame: .zero)
            isUserInteractionEnabled = false
        }

        @available(*, unavailable) required init?(coder: NSCoder) { nil }

        fileprivate var cell: UICollectionViewCell? { above(UICollectionViewCell.self) }
        fileprivate var list: UICollectionView? { above(UICollectionView.self) }

        private func above<View: UIView>(_ kind: View.Type) -> View? {
            sequence(first: self as UIView, next: \.superview).lazy.compactMap { $0 as? View }.first
        }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            carrier?.seen(self)
        }
    }
}

/// Takes things of the list along with the finger. A hold lifts the row: who
/// goes on has it follow the finger, while the list makes room for it where it
/// would stand, and who lets go of it where it was has its menu.
@MainActor final class ListCarrier: NSObject {
    weak var moving: ListMoving?
    /// What tells a computer where something of its list was let go of.
    var arranger: ((UUID) -> ListArranger?)?

    private let marks = NSHashTable<RowGrip.Mark>.weakObjects()
    /// The list whose rows these are.
    private weak var list: UICollectionView?
    private lazy var watch = HoldWatch(self)

    /// What a person holds.
    private struct Held {
        let lift: ListLift
        let place: ListPlace
        /// Its face in the list and in the window as it was taken, and where in
        /// the window the finger was.
        let home, start: CGRect
        let finger: CGPoint
        /// The finger went on with it.
        var went = false
        /// What goes to another place with it, if anything may.
        var hold: ListHold? { lift.refused == nil ? lift.hold : nil }
    }
    /// From the hold on until it lies at its place.
    private var held: Held?
    /// The row in the hand.
    private var hand: HeldRow?
    /// What is left to do once it lies at its place.
    private var lies: (() -> Void)?
    private var clock: CADisplayLink?
    private let ring = JoinRing()

    /// So far the finger goes before the list makes room: a row let go of short
    /// of that has its menu.
    private static let slop: CGFloat = 10
    /// So near to an end of what is seen of the list it scrolls by itself, and
    /// at most so fast: in points, and in points a second.
    private static let edge: CGFloat = 56
    private static let speed: CGFloat = 900
    /// So far from the list it is beside it.
    private static let beside: CGFloat = 44

    /// A row stands in the list.
    fileprivate func seen(_ mark: RowGrip.Mark) {
        guard let window = mark.window, let found = mark.list else { return }
        marks.add(mark)
        if watch.view !== window { window.addGestureRecognizer(watch) }
        guard found !== list else { return }
        // Another list took its place, as where the window folds.
        end()
        list = found
    }

    /// The rows that are in the list now, and where the face of each is.
    private func faces() -> [(mark: RowGrip.Mark, face: CGRect)] {
        guard let list else { return [] }
        return marks.allObjects.compactMap { mark in
            guard let cell = mark.cell, !cell.isHidden, list.indexPath(for: cell) != nil else { return nil }
            return (mark, mark.convert(mark.bounds, to: list))
        }
    }

    private func face(of place: ListPlace) -> CGRect? { faces().first { $0.mark.place == place }?.face }

    /// The rows of the computer whose list something is held of, as they are
    /// seen; nothing while that is between two orders of them.
    private func sight(_ held: Held, _ page: ListPage) -> ListSight? {
        guard let list else { return nil }
        var rows = [String: ClosedRange<CGFloat>]()
        for (mark, face) in faces() {
            if let place = mark.place, place.host == held.place.host { rows[place.row] = face.minY...face.maxY }
        }
        let tops = page.rows.compactMap { rows[$0.id]?.lowerBound }
        guard zip(tops, tops.dropFirst()).allSatisfy({ $0 < $1 }) else { return nil }
        let seen = list.bounds.inset(by: list.adjustedContentInset)
        return ListSight(
            rows: rows, whole: seen.minY...max(seen.minY, seen.maxY), tall: held.home.height, above: held.lift.above,
            below: held.lift.below)
    }

    /// The first finger on the window went down on this, or left it.
    fileprivate func touches(_ view: UIView?) {
        moving?.touched = if let view, let list { view.isDescendant(of: list) } else { false }
    }

    /// Nobody has a hand on the list, nor does it run on from one, and nothing
    /// lies over it.
    private var alone: Bool {
        guard moving?.taken != true, hand == nil else { return false }
        guard let list, let window = list.window else { return true }
        guard !list.isTracking, !list.isDecelerating else { return false }
        let middle = list.convert(CGPoint(x: list.bounds.midX, y: list.bounds.midY), to: window)
        guard let there = window.hitTest(middle, with: nil) else { return true }
        return there.isDescendant(of: list) || list.isDescendant(of: there)
    }

    private var atTop: Bool { list.map { $0.contentOffset.y <= 4 - $0.adjustedContentInset.top } ?? true }

    /// Waits until nobody has a hand on the list, for what moves all that
    /// stands in it. `coming`: it comes in at its top, and has the time until
    /// that is in sight; else it is waited for no longer than ten seconds.
    /// False: it was given up.
    func rests(coming: Bool) async -> Bool {
        let end = ContinuousClock.now + .seconds(10)
        func now() -> Bool { alone && (!coming || atTop) || !coming && ContinuousClock.now > end }
        while !now() {
            repeat {
                try? await Task.sleep(for: .milliseconds(100))
                if Task.isCancelled { return false }
            } while !now()
            // A row that was let go of opens its menu a moment later.
            try? await Task.sleep(for: .milliseconds(300))
        }
        return !Task.isCancelled
    }

    /// The finger was held still on something of the window. Of a row that has
    /// something to take hold of it takes the row from here on: the list does
    /// not scroll by it, no button takes it for a tap, and the system opens no
    /// menu under it. One that scrolls the list, or stopped it as it came down,
    /// only does that, however long it stays.
    fileprivate func take() {
        guard let list, let window = list.window, let finger = watch.finger, !list.isDragging,
            watch.on?.isDescendant(of: list) == true
        else { return }
        // The one before it may still be on its way to its place.
        lies?()
        let at = finger.location(in: list)
        guard let (mark, home) = faces().first(where: { $0.mark.cell?.frame.contains(at) == true }),
            let place = mark.place, let cell = mark.cell, let lift = mark.lift?()
        else { return }
        for one in finger.gestureRecognizers ?? [] where one.view !== window && one.isEnabled {
            one.isEnabled = false
            one.isEnabled = true
        }
        let start = list.convert(home, to: window)
        held = Held(
            lift: lift, place: place, home: home, start: start, finger: finger.location(in: window))
        let face = RowGrip.Face(rect: mark.convert(mark.bounds, to: cell), cell: cell.bounds.size)
        let hand = HeldRow(lift.picture(face), start)
        window.addSubview(hand)
        hand.lift()
        self.hand = hand
        if Preferences.shared.haptics { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
        moving?.lift(place)
    }

    fileprivate func goOn() {
        guard let held, let window = list?.window, let finger = watch.finger else { return }
        follow()
        let at = finger.location(in: window)
        guard !held.went, hypot(at.x - held.finger.x, at.y - held.finger.y) > Self.slop else { return }
        self.held?.went = true
        moving?.take(held.hold)
        let clock = CADisplayLink(target: self, selector: #selector(tick))
        clock.hastens(in: window)
        clock.add(to: .main, forMode: .common)
        self.clock = clock
    }

    /// Puts the row where the finger has it. It stays in sight, half of it at
    /// least; what may not go gives way a little, and less and less.
    private func follow() {
        guard let held, let hand, let list, let window = list.window, let finger = watch.finger else { return }
        let way = finger.location(in: window).y - held.finger.y
        guard held.hold != nil else {
            hand.center.y = held.start.midY + way * 0.55 / (1 + abs(way) * 0.55 / 48)
            return
        }
        let seen = list.convert(list.bounds.inset(by: list.adjustedContentInset), to: window)
        let (first, last) = (min(held.start.midY, seen.minY), max(held.start.midY, seen.maxY))
        hand.center.y = min(max(held.start.midY + way, first), last)
    }

    @objc private func tick(_ link: CADisplayLink) {
        guard let held, let hand else { return }
        // Gone from under the finger, the list is as it was.
        guard let list, let window = list.window else { return end() }
        guard let moving, let page = moving.hold?.page, let finger = watch.finger?.location(in: window) else { return }
        let seen = list.convert(list.bounds, to: window)
        let beside = finger.x < seen.minX - Self.beside || finger.x > seen.maxX + Self.beside
        if !beside { scroll(list, finger, held, for: link.targetTimestamp - link.timestamp) }
        guard let sight = sight(held, page) else { return ring.hide() }
        let middle = list.convert(hand.center, from: window).y
        moving.hover(at: beside ? nil : middle, sight, at: link.timestamp)
        show(ringOf: moving.hold, middle, held)
    }

    /// Near its ends a list goes on by itself, the faster the nearer, but only
    /// toward the one to which the finger went from where it took a row: so far
    /// in this time.
    static func pull(_ finger: CGFloat, from: CGFloat, in seen: CGRect, for time: TimeInterval) -> CGFloat {
        guard seen.height > 4 * edge else { return 0 }
        let over = finger < from ? (seen.minY + edge - finger) / edge : 0
        let under = finger > from ? (finger - seen.maxY + edge) / edge : 0
        return (over > 0 ? -min(1, over) : max(0, min(1, under))) * speed * time
    }

    private func scroll(_ list: UICollectionView, _ finger: CGPoint, _ held: Held, for time: TimeInterval) {
        let seen = list.convert(list.bounds.inset(by: list.adjustedContentInset), to: nil)
        let by = Self.pull(finger.y, from: held.finger.y, in: seen, for: time)
        guard by != 0 else { return }
        let first = -list.adjustedContentInset.top
        let last = max(first, list.contentSize.height + list.adjustedContentInset.bottom - list.bounds.height)
        list.contentOffset.y = min(last, max(first, list.contentOffset.y + by))
    }

    /// The ring around what is held and the heading it comes together with.
    private func show(ringOf hold: ListHold?, _ middle: CGFloat, _ held: Held) {
        guard let list, let hold, hold.joins, let over = hold.over,
            let row = hold.page.rows.first(where: { hold.page.thing(of: $0) == over }),
            let face = face(of: ListPlace(host: held.place.host, row: row.id))
        else { return ring.hide() }
        let own = held.home.offsetBy(dx: 0, dy: middle - held.home.midY)
        ring.show(face.union(own).insetBy(dx: -4, dy: -6), in: list)
    }

    /// The finger is up, or it was lost, as to a call: then nothing comes of it.
    fileprivate func letGo(lost: Bool = false) {
        guard let held, let hand else { return }
        guard held.went else {
            // The list has the row itself again, under the hand.
            moving?.rest()
            lie(hand, at: held.start.midY)
            if !lost { openMenu(of: held) }
            return
        }
        stop()
        let last = moving?.letGo()
        let landing = lost ? .home : last?.landing ?? .home
        let arranger = arranger?(held.place.host)
        var asks: (() -> Void)?
        if let last, landing != .home {
            // A question for a name comes once the row lies at its place.
            if case .into(.project) = landing {
                asks = { arranger?.land(last.thing, landing) }
            } else {
                arranger?.land(last.thing, landing)
            }
        } else if !lost, let refused = held.lift.refused {
            arranger?.say(refused)
        }
        // The list has it at its place from the next pass on.
        DispatchQueue.main.async { [weak self] in
            guard let self, self.hand === hand else { return }
            glide(hand, held, landing) { asks?() }
        }
    }

    /// Opens the menu of a row that was let go of where it was, from under the
    /// row, or from over it where there is more room.
    private func openMenu(of held: Held, tries: Int = 10) {
        guard let window = list?.window, moving?.held == held.place else { return }
        let doors = (faces().first { $0.mark.place == held.place }?.mark.cell?.menuButtons ?? [])
            .sorted { $0.convert($0.bounds, to: nil).minY < $1.convert($1.bounds, to: nil).minY }
        // The list puts them there as the row is held.
        guard let first = doors.first, let last = doors.last else {
            if tries > 0 {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.02) { [weak self] in
                    self?.openMenu(of: held, tries: tries - 1)
                }
            }
            return
        }
        let seen = window.bounds.inset(by: window.safeAreaInsets)
        (seen.maxY - held.start.maxY >= held.start.minY - seen.minY ? last : first).performPrimaryAction()
    }

    private func glide(_ hand: HeldRow, _ held: Held, _ landing: ListLanding, _ there: @escaping () -> Void) {
        guard let list, let window = list.window else { return end() }
        var (place, into) = (held.home, false)
        switch landing {
        // Two projects come together once that has its name.
        case .home, .into(.project), .into(.workspace), .into(.agent): break
        case .before, .after: place = face(of: held.place) ?? place
        case .into(.group(let group)):
            if let face = face(of: ListPlace(host: held.place.host, row: "g" + group)) { (place, into) = (face, true) }
        }
        lie(hand, at: list.convert(place, to: window).midY, into: into, there)
    }

    /// The row goes out of the hand and lies down.
    private func lie(_ hand: HeldRow, at middle: CGFloat, into: Bool = false, _ there: @escaping () -> Void = {}) {
        lies = { [weak self] in
            self?.end()
            there()
        }
        hand.settle(at: middle, into: into) { [weak self] in
            guard let self, self.hand === hand else { return }
            self.hand = nil
            lies?()
        }
    }

    private func stop() {
        clock?.invalidate()
        clock = nil
        ring.hide()
    }

    /// Whatever became of it, it is held no more.
    private func end() {
        stop()
        hand?.removeFromSuperview()
        (hand, held, lies) = (nil, nil, nil)
        moving?.rest()
    }
}

extension UIView {
    /// What in it opens a menu at a touch.
    var menuButtons: [UIControl] {
        let own = (self as? UIControl).flatMap { $0.showsMenuAsPrimaryAction ? $0 : nil }
        return subviews.flatMap(\.menuButtons) + (own.map { [$0] } ?? [])
    }
}

/// Hears the first finger on the window of a list, from when it was held still
/// for a moment. It never takes the finger from anything by itself, and nothing
/// takes it from here: a recognizer on the list would hear of a hold only once
/// the buttons of its rows have given up.
private final class HoldWatch: UIGestureRecognizer {
    private(set) var finger: UITouch?
    /// What it went down on. The finger itself no longer tells once a button
    /// has it.
    private(set) weak var on: UIView?
    private weak var carrier: ListCarrier?
    private var from = CGPoint.zero
    private var clock: Task<Void, Never>?
    private var holds = false

    /// Before the system opens the menu of a row that is held.
    private static let delay = Duration.milliseconds(380)
    /// Who moves so far within that time does not hold it.
    private static let still: CGFloat = 10

    init(_ carrier: ListCarrier) {
        self.carrier = carrier
        super.init(target: nil, action: nil)
        (cancelsTouchesInView, delaysTouchesEnded) = (false, false)
    }

    override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
    override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        // The list is gone, and another has a watch of its own.
        guard carrier != nil else {
            view?.removeGestureRecognizer(self)
            return
        }
        guard finger == nil, let one = touches.first else { return }
        // A pointer's second button opens a menu at once.
        guard !event.buttonMask.contains(.secondary) else {
            state = .failed
            return
        }
        (finger, on, from) = (one, one.view, one.location(in: view))
        carrier?.touches(one.view)
        clock = Task { [weak self] in
            try? await Task.sleep(for: Self.delay)
            guard !Task.isCancelled, let self, finger === one else { return }
            holds = true
            carrier?.take()
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let finger, touches.contains(finger) else { return }
        if holds {
            carrier?.goOn()
        } else {
            let at = finger.location(in: view)
            if hypot(at.x - from.x, at.y - from.y) > Self.still { clock?.cancel() }
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { gone(touches) }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { gone(touches, lost: true) }

    private func gone(_ touches: Set<UITouch>, lost: Bool = false) {
        guard let finger, touches.contains(finger) else { return }
        rest(lost: lost)
        state = .failed
    }

    /// Also where the window went away under the finger, which tells nothing.
    override func reset() {
        super.reset()
        rest(lost: true)
    }

    private func rest(lost: Bool) {
        clock?.cancel()
        if holds { carrier?.letGo(lost: lost) }
        if finger != nil { carrier?.touches(nil) }
        (finger, holds) = (nil, false)
    }
}

/// A row in the hand: a picture of it on a ground of its own, a little larger
/// than in the list, with a shadow under it.
private final class HeldRow: UIView {
    private let shade = UIView()
    private let row: UIImageView
    private static let round: CGFloat = 12

    init(_ picture: UIImage?, _ place: CGRect) {
        row = UIImageView(image: picture)
        super.init(frame: place)
        isUserInteractionEnabled = false
        shade.frame = bounds
        shade.alpha = 0
        shade.layer.shadowPath = UIBezierPath(roundedRect: bounds, cornerRadius: Self.round).cgPath
        shade.layer.shadowOpacity = 0.3
        shade.layer.shadowRadius = 14
        shade.layer.shadowOffset = CGSize(width: 0, height: 6)
        row.frame = bounds
        // In the dark the sidebar of a wide window is lighter than a card, which would
        // look like a hole in it.
        row.backgroundColor = UIColor {
            let wide = $0.horizontalSizeClass == .regular && $0.userInterfaceStyle == .dark
            return (wide ? UIColor.systemGray3 : .secondarySystemGroupedBackground).resolvedColor(with: $0)
        }
        row.layer.cornerRadius = Self.round
        row.layer.cornerCurve = .continuous
        row.clipsToBounds = true
        addSubview(shade)
        addSubview(row)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { nil }

    private func move(_ change: @escaping () -> Void, then: @escaping () -> Void = {}) {
        guard !UIAccessibility.isReduceMotionEnabled else {
            change()
            return then()
        }
        UIView.animate(springDuration: 0.28, bounce: 0, options: .allowUserInteraction, animations: change) { _ in
            then()
        }
    }

    func lift() {
        move {
            self.shade.alpha = 1
            self.transform = CGAffineTransform(scaleX: 1.02, y: 1.02)
        }
    }

    /// Goes to its place, or into the row that takes it in. Once it lies there
    /// the list shows the row itself, and its ground goes.
    func settle(at middle: CGFloat, into: Bool, _ there: @escaping () -> Void) {
        move({
            self.center.y = middle
            self.shade.alpha = 0
            self.transform = into ? CGAffineTransform(scaleX: 0.6, y: 0.6) : .identity
            if into { self.alpha = 0 }
        }) {
            there()
            UIView.animate(withDuration: 0.15, animations: { self.alpha = 0 }) { _ in self.removeFromSuperview() }
        }
    }
}

/// The ring around two headings that come together as they are let go of.
private final class JoinRing: UIView {
    init() {
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        layer.borderWidth = 2.5
        layer.cornerRadius = 16
        layer.cornerCurve = .continuous
        layer.zPosition = 1
    }

    @available(*, unavailable) required init?(coder: NSCoder) { nil }

    func show(_ frame: CGRect, in list: UIView) {
        let comes = superview !== list
        if comes {
            layer.borderColor = UIColor(Brand.blue).resolvedColor(with: list.traitCollection).cgColor
            list.addSubview(self)
        }
        self.frame = frame
        guard comes, !UIAccessibility.isReduceMotionEnabled else { return }
        (alpha, transform) = (0, CGAffineTransform(scaleX: 1.04, y: 1.2))
        UIView.animate(withDuration: 0.2) { (self.alpha, self.transform) = (1, .identity) }
    }

    func hide() { removeFromSuperview() }
}

extension CADisplayLink {
    /// What a finger carries goes along at the display's full pace.
    @MainActor func hastens(in window: UIWindow?) {
        let rate = Float(window?.windowScene?.screen.maximumFramesPerSecond ?? 60)
        preferredFrameRateRange = CAFrameRateRange(minimum: min(60, rate), maximum: rate, preferred: rate)
    }
}
