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
    /// The row that is under the finger, or glides to its place: the list has
    /// its room there and nothing in it.
    private(set) var away: ListPlace?
    /// How many times another place was opened for it: each is felt.
    private(set) var places = 0
    /// So long it is held over a heading before the two come together.
    static let dwell: TimeInterval = 0.5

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

    /// Takes hold of a thing; of nothing, where a row is only carried about.
    func take(_ hold: ListHold?, at place: ListPlace) {
        now = hold
        away = place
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

/// Takes things of the list along with the finger. The hold that shows the
/// menu of a row lifts it, and as the finger goes on, the system's drag has it
/// from there: the menu goes, the row is under the finger, and the list makes
/// room for it where it would stand.
@MainActor final class ListCarrier: NSObject {
    weak var moving: ListMoving?
    /// What tells a computer where something of its list was let go of.
    var arranger: ((UUID) -> ListArranger?)?

    private let marks = NSHashTable<RowGrip.Mark>.weakObjects()
    /// The list whose rows these are.
    private weak var list: UICollectionView?

    /// What is in the hand.
    private struct Carried {
        let lift: ListLift
        let place: ListPlace
        /// Its face in its cell and in the list as it was taken.
        let face: RowGrip.Face
        let home: CGRect
        /// The finger's height in the window as it was taken, until it has
        /// gone on from there: a row at the list's end is not taken along by
        /// it at once.
        var still: CGFloat?
        /// Where it was let go of: it glides there.
        var landing: ListLanding?
    }
    private var carried: Carried?
    /// While it is carried.
    private var session: (any UIDragSession)?
    private var drop: UIDropInteraction?
    private var clock: CADisplayLink?
    private let ring = JoinRing()

    /// So near to an end of what is seen of the list it scrolls by itself, and
    /// at most so fast: in points, and in points a second.
    private static let edge: CGFloat = 56
    private static let speed: CGFloat = 900
    /// So far from the list it is beside it.
    private static let beside: CGFloat = 44

    /// A row stands in the list. Its menu is the list's own, and so has its
    /// drag to be: then the system goes from the one to the other. Of a row
    /// let go of the window hears, over the list as over all else.
    fileprivate func seen(_ mark: RowGrip.Mark) {
        guard mark.window != nil, let found = mark.list else { return }
        marks.add(mark)
        // Another list took its place, as where the window folds.
        if carried != nil, found !== list { end() }
        list = found
        if found.dragDelegate !== self { found.dragDelegate = self }
        if found.dropDelegate != nil { found.dropDelegate = nil }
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
    private func sight(_ carried: Carried, _ page: ListPage) -> ListSight? {
        guard let list else { return nil }
        var rows = [String: ClosedRange<CGFloat>]()
        for (mark, face) in faces() {
            if let place = mark.place, place.host == carried.place.host { rows[place.row] = face.minY...face.maxY }
        }
        let tops = page.rows.compactMap { rows[$0.id]?.lowerBound }
        guard zip(tops, tops.dropFirst()).allSatisfy({ $0 < $1 }) else { return nil }
        let seen = list.bounds.inset(by: list.adjustedContentInset)
        return ListSight(
            rows: rows, whole: seen.minY...max(seen.minY, seen.maxY), tall: carried.home.height,
            above: carried.lift.above, below: carried.lift.below)
    }

    @objc private func tick(_ link: CADisplayLink) {
        guard let carried, let session else { return }
        // Gone from under the finger, the list is as it was.
        guard let list, list.window != nil else { return end() }
        scroll(list, to: session.location(in: list), for: link.targetTimestamp - link.timestamp)
        guard let moving, let page = moving.hold?.page, let sight = sight(carried, page) else { return ring.hide() }
        // Where it is now: the list may have gone on under the finger, which
        // the system brings the middle of the row to.
        let finger = session.location(in: list)
        moving.hover(at: isBeside(list, finger) ? nil : finger.y, sight, at: link.timestamp)
        show(ringOf: moving.hold, finger.y, carried)
    }

    private func isBeside(_ list: UICollectionView, _ finger: CGPoint) -> Bool {
        finger.x < list.bounds.minX - Self.beside || finger.x > list.bounds.maxX + Self.beside
    }

    /// Near its ends the list goes on by itself, the faster the nearer.
    private func scroll(_ list: UICollectionView, to finger: CGPoint, for time: TimeInterval) {
        if let still = carried?.still {
            guard abs(list.convert(finger, to: nil).y - still) > 24 else { return }
            carried?.still = nil
        }
        let seen = list.bounds.inset(by: list.adjustedContentInset)
        guard seen.height > 4 * Self.edge, !isBeside(list, finger) else { return }
        let over = (seen.minY + Self.edge - finger.y) / Self.edge
        let under = (finger.y - seen.maxY + Self.edge) / Self.edge
        guard over > 0 || under > 0 else { return }
        let by = (over > 0 ? -min(1, over) : min(1, under)) * Self.speed * time
        let first = -list.adjustedContentInset.top
        let last = max(first, list.contentSize.height + list.adjustedContentInset.bottom - list.bounds.height)
        list.contentOffset.y = min(last, max(first, list.contentOffset.y + by))
    }

    /// The ring around what is held and the heading it comes together with.
    private func show(ringOf hold: ListHold?, _ middle: CGFloat, _ carried: Carried) {
        guard let list, let hold, hold.joins, let over = hold.over,
            let row = hold.page.rows.first(where: { hold.page.thing(of: $0) == over }),
            let face = face(of: ListPlace(host: carried.place.host, row: row.id))
        else { return ring.hide() }
        let held = carried.home.offsetBy(dx: 0, dy: middle - carried.home.midY)
        ring.show(face.union(held).insetBy(dx: -4, dy: -6), in: list)
    }

    /// Where the row goes that was let go of.
    private func target(_ carried: Carried) -> UIDragPreviewTarget? {
        guard let list else { return nil }
        var (place, scale) = (carried.home, CGFloat(1))
        switch carried.landing ?? .home {
        // Two projects come together once that has its name.
        case .home, .into(.project), .into(.workspace), .into(.agent): break
        case .before, .after: place = face(of: carried.place) ?? place
        case .into(.group(let group)):
            (place, scale) = (face(of: ListPlace(host: carried.place.host, row: "g" + group)) ?? place, 0.6)
        }
        return UIDragPreviewTarget(
            container: list, center: CGPoint(x: place.midX, y: place.midY),
            transform: CGAffineTransform(scaleX: scale, y: scale))
    }

    /// How a row lies in the hand: on a ground of its own, as round as the
    /// face of the row in front.
    private static func look(_ face: CGRect) -> UIDragPreviewParameters {
        let look = UIDragPreviewParameters()
        look.visiblePath = UIBezierPath(roundedRect: face, cornerRadius: 12)
        look.backgroundColor = .secondarySystemGroupedBackground
        return look
    }

    private func begin(_ session: any UIDragSession) {
        guard let carried, let list, let window = list.window else { return }
        self.session = session
        self.carried?.still = session.location(in: window).y
        moving?.take(carried.lift.refused == nil ? carried.lift.hold : nil, at: carried.place)
        let clock = CADisplayLink(target: self, selector: #selector(tick))
        clock.add(to: .main, forMode: .common)
        self.clock = clock
        // It can be let go of anywhere, also over the bars above the list.
        let drop = UIDropInteraction(delegate: self)
        window.addInteraction(drop)
        self.drop = drop
    }

    private func stop() {
        clock?.invalidate()
        clock = nil
        ring.hide()
    }

    /// Whatever became of it, it is held no more.
    private func end() {
        stop()
        if let drop { drop.view?.removeInteraction(drop) }
        (drop, session, carried) = (nil, nil, nil)
        moving?.rest()
    }
}

extension ListCarrier: UICollectionViewDragDelegate {
    func collectionView(
        _ list: UICollectionView, itemsForBeginning session: any UIDragSession, at indexPath: IndexPath
    ) -> [UIDragItem] {
        guard self.session == nil, let cell = list.cellForItem(at: indexPath),
            let (mark, home) = faces().first(where: { $0.mark.cell === cell }), let place = mark.place,
            let lift = mark.lift?()
        else { return [] }
        let face = RowGrip.Face(rect: mark.convert(mark.bounds, to: cell), cell: cell.bounds.size)
        carried = Carried(lift: lift, place: place, face: face, home: home)
        // It says nothing to anything else a thing can be let go of on.
        let item = UIDragItem(itemProvider: NSItemProvider())
        item.localObject = self
        // Taken as the drag begins. Where there is none yet, the system takes
        // one a second later in place of the row, and that flickers.
        item.previewProvider = {
            guard let picture = lift.picture(face) else { return nil }
            let view = UIImageView(image: picture)
            return UIDragPreview(view: view, parameters: Self.look(view.bounds))
        }
        return [item]
    }

    func collectionView(_ list: UICollectionView, dragPreviewParametersForItemAt indexPath: IndexPath)
        -> UIDragPreviewParameters?
    {
        if session != nil, carried?.landing == nil {
            // The system took it out of the hand, and asks for it once more to
            // bring it home: the list is as it was by then.
            stop()
            _ = moving?.letGo()
        }
        return carried.map { Self.look($0.face.rect) }
    }

    func collectionView(_ list: UICollectionView, dragSessionWillBegin session: any UIDragSession) {
        begin(session)
    }

    func collectionView(
        _ list: UICollectionView, dragSessionIsRestrictedToDraggingApplication session: any UIDragSession
    ) -> Bool { true }

    func collectionView(_ list: UICollectionView, dragSessionDidEnd session: any UIDragSession) {
        // What was let go of glides to its place yet.
        if carried?.landing == nil { end() }
    }
}

extension ListCarrier: UIDropInteractionDelegate {
    func dropInteraction(_ interaction: UIDropInteraction, canHandle session: any UIDropSession) -> Bool {
        session.localDragSession?.items.first?.localObject as? ListCarrier === self
    }

    func dropInteraction(_ interaction: UIDropInteraction, sessionDidUpdate session: any UIDropSession)
        -> UIDropProposal
    {
        let proposal = UIDropProposal(operation: .move)
        proposal.prefersFullSizePreview = true
        return proposal
    }

    func dropInteraction(_ interaction: UIDropInteraction, sessionDidEnd session: any UIDropSession) {
        if carried?.landing != nil { end() }
    }

    func dropInteraction(_ interaction: UIDropInteraction, performDrop session: any UIDropSession) {
        guard let carried else { return }
        stop()
        let last = moving?.letGo()
        self.carried?.landing = last?.landing ?? .home
        let arranger = arranger?(carried.place.host)
        if let refused = carried.lift.refused {
            arranger?.say(refused)
        } else if let last {
            arranger?.land(last.thing, last.landing)
        }
    }

    func dropInteraction(
        _ interaction: UIDropInteraction, previewForDropping item: UIDragItem,
        withDefault defaultPreview: UITargetedDragPreview
    ) -> UITargetedDragPreview? {
        carried.flatMap(target).map(defaultPreview.retargetedPreview(with:)) ?? defaultPreview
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
