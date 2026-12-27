import SwiftUI
import UIKit

/// The person's hand on a window. While there is one the list stands still:
/// its order holds (`ListKeeper`), what moves all that stands in it waits, and
/// the menu of a row stays as it was when the finger came down.
@MainActor @Observable
final class ListHand {
    /// How often a finger came down on the list.
    private(set) var touches = 0
    @ObservationIgnored private let keeper: ListKeeper
    /// The list that is in sight, as the system draws it.
    @ObservationIgnored fileprivate weak var list: UICollectionView?
    @ObservationIgnored private var onList = false

    init(_ keeper: ListKeeper) { self.keeper = keeper }

    /// The first finger came down on `view`, or the last one was lifted.
    func finger(on view: UIView?) {
        keeper.hand(down: view != nil)
        onList = if let view, let list { view.isDescendant(of: list) } else { false }
        if onList { touches += 1 }
    }

    /// A key was pressed.
    func key() { keeper.touch() }

    /// Nobody has a finger on the list, nor does it run on from one, and
    /// nothing lies over it.
    private var rests: Bool {
        guard let list, let window = list.window else { return true }
        guard !onList, !list.isTracking, !list.isDecelerating else { return false }
        let middle = list.convert(CGPoint(x: list.bounds.midX, y: list.bounds.midY), to: window)
        guard let there = window.hitTest(middle, with: nil) else { return true }
        return there.isDescendant(of: list) || list.isDescendant(of: there)
    }

    /// Shows the list from its top, as one that was just opened.
    func toTop() {
        guard let list, !list.isTracking else { return }
        list.setContentOffset(CGPoint(x: list.contentOffset.x, y: -list.adjustedContentInset.top), animated: false)
    }

    private var atTop: Bool { list.map { $0.contentOffset.y <= 4 - $0.adjustedContentInset.top } ?? true }

    /// Waits until nobody has a hand on the list, for what moves all that
    /// stands in it. `coming`: it comes in at its top, and has the time until
    /// that is in sight; else it is waited for no longer than ten seconds.
    /// False: it was given up.
    func rests(coming: Bool) async -> Bool {
        let end = ContinuousClock.now + .seconds(10)
        func now() -> Bool { rests && (!coming || atTop) || !coming && ContinuousClock.now > end }
        while !now() {
            repeat {
                try? await Task.sleep(for: .milliseconds(100))
                if Task.isCancelled { return false }
            } while !now()
            // What was pressed there is in front a moment later.
            try? await Task.sleep(for: .milliseconds(300))
        }
        return !Task.isCancelled
    }
}

/// Stands behind the first row of the list, to know that by it.
struct ListProbe: UIViewRepresentable {
    let hand: ListHand

    func makeUIView(context: Context) -> Probe { Probe(hand) }
    func updateUIView(_ probe: Probe, context: Context) {}

    final class Probe: UIView {
        private let hand: ListHand

        init(_ hand: ListHand) {
            self.hand = hand
            super.init(frame: .zero)
            isUserInteractionEnabled = false
        }

        @available(*, unavailable) required init?(coder: NSCoder) { nil }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard window != nil else { return }
            hand.list =
                sequence(first: self as UIView, next: \.superview).lazy.compactMap { $0 as? UICollectionView }.first
        }
    }
}

/// Hears every finger on the window it is in, and what is typed into its
/// fields, and takes none of it from anything.
struct HearsTheHand: UIViewRepresentable {
    let hand: ListHand

    func makeUIView(context: Context) -> Ear { Ear(hand) }
    func updateUIView(_ ear: Ear, context: Context) {}

    final class Ear: UIView {
        private let watch: FingerWatch
        private let hand: ListHand

        init(_ hand: ListHand) {
            self.hand = hand
            watch = FingerWatch { hand.finger(on: $0) }
            super.init(frame: .zero)
            isUserInteractionEnabled = false
            for name in [UITextField.textDidChangeNotification, UITextView.textDidChangeNotification] {
                NotificationCenter.default.addObserver(self, selector: #selector(typed), name: name, object: nil)
            }
        }

        @available(*, unavailable) required init?(coder: NSCoder) { nil }

        override func willMove(toWindow next: UIWindow?) {
            super.willMove(toWindow: next)
            watch.view?.removeGestureRecognizer(watch)
            next?.addGestureRecognizer(watch)
        }

        @objc private func typed(_ note: Notification) {
            if let field = note.object as? UIView, field.window === window { hand.key() }
        }
    }
}

/// Follows the fingers on a window from the first that comes down until the
/// last is lifted. Nothing is taken from what they are on, and nothing takes
/// them from here: a recognizer on the list would hear of a finger only once
/// the buttons of its rows have given it up.
private final class FingerWatch: UIGestureRecognizer {
    /// What the first one came down on; nil once all are lifted.
    private let hears: (UIView?) -> Void
    private var fingers = Set<UITouch>()

    init(_ hears: @escaping (UIView?) -> Void) {
        self.hears = hears
        super.init(target: nil, action: nil)
        (cancelsTouchesInView, delaysTouchesEnded) = (false, false)
    }

    override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
    override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        if fingers.isEmpty, let view { hears(touches.first?.view ?? view) }
        fingers.formUnion(touches)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { lifted(touches) }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { lifted(touches) }

    private func lifted(_ touches: Set<UITouch>) {
        guard !fingers.isEmpty else { return }
        fingers.subtract(touches)
        guard fingers.isEmpty else { return }
        hears(nil)
        state = .failed
    }

    /// Also where the window went away under them, which tells nothing.
    override func reset() {
        super.reset()
        guard !fingers.isEmpty else { return }
        fingers = []
        hears(nil)
    }
}
