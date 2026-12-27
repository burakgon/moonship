import SwiftUI

/// The one scale of the rebuilt screens: the touch target, the gaps, the
/// margins and the corner a plane has. Every kit piece measures from it,
/// so a screen never needs a literal of its own for these.
enum Measure {
    /// The smallest thing a finger presses: a round control, a line of the foot.
    static let target: CGFloat = 44
    /// Between two controls side by side.
    static let gap: CGFloat = 8
    /// From the screen's edge to the words of a page: as far in as the
    /// system's own titles and cards stand, which is 20 points on a wide
    /// phone, as either screen of a Duo, and 16 on the others.
    @MainActor static let margin: CGFloat = {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard let screen = scenes.first?.screen.bounds.size else { return edge }
        return min(screen.width, screen.height) < 414 ? edge : 20
    }()
    /// From the edge to a conversation's words and to what stands at a foot,
    /// where width is dear, and from a capsule's edge to its words.
    static let edge: CGFloat = 16
    /// The corner of a plane (`AskPlane`, `StepLine`, `NetLine`).
    static let corner: CGFloat = 14
    /// The height of a line on the plane above the field, at the standard text size.
    static let line: CGFloat = 40
    /// From a plane's edge to what it holds.
    static let inset: CGFloat = 14

    /// The room under a page's own foot, a field or a row of keys, by what the
    /// system keeps free below the page (`below`, the bottom safe area). The
    /// foot goes down into it as far as the system's own floating bars do: 21
    /// points from the screen's edge, 26 beside a Duo's column, level with the
    /// column's last button. Over a keyboard, or with nothing kept free, a gap.
    static func foot(below: CGFloat, column: Bool) -> CGFloat {
        below > 0 && below < 50 ? min(0, (column ? 26 : 21) - below) : gap
    }

    /// Under a page's main action, by the same. It goes down into the room
    /// over the home indicator, and stands clear of what is higher than that:
    /// the places along an iPhone's foot, and a keyboard. An iPhone with a
    /// Home button keeps nothing free: there it stands a gap over the edge.
    static func action(below: CGFloat) -> CGFloat { below > 0 && below < 49 ? -9 : gap }
}
