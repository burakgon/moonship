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

/// Takes hold of what it is on after a moment, and goes along with the finger:
/// a list that scrolls does not, once it has.
struct HoldToMove: UIGestureRecognizerRepresentable {
    enum Step {
        case began, moved, ended, cancelled
    }

    /// The coordinate space of all it is moved among, which stays where it is:
    /// the finger's height is told in that.
    let among: String
    let moves: Bool
    let step: (Step, CGFloat) -> Void

    func makeUIGestureRecognizer(context: Context) -> UILongPressGestureRecognizer {
        let hold = UILongPressGestureRecognizer()
        hold.minimumPressDuration = 0.4
        hold.isEnabled = moves
        return hold
    }

    func updateUIGestureRecognizer(_ hold: UILongPressGestureRecognizer, context: Context) {
        if hold.isEnabled != moves { hold.isEnabled = moves }
    }

    func handleUIGestureRecognizerAction(_ hold: UILongPressGestureRecognizer, context: Context) {
        let y = context.converter.location(in: .named(among)).y
        switch hold.state {
        case .began: step(.began, y)
        case .changed: step(.moved, y)
        case .ended: step(.ended, y)
        default: step(.cancelled, y)
        }
    }
}
