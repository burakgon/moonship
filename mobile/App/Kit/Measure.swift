import SwiftUI

/// The one scale of the rebuilt screens: the touch target, the gaps, the
/// margins and the corner a plane has. Every kit piece measures from it,
/// so a screen never needs a literal of its own for these.
enum Measure {
    /// The smallest thing a finger presses: a round control, a line of the foot.
    static let target: CGFloat = 44
    /// Between two controls side by side.
    static let gap: CGFloat = 8
    /// From the screen's edge to the words of a page.
    static let margin: CGFloat = 16
    /// The corner of a plane (`AskPlane`, `StepLine`, `NetLine`).
    static let corner: CGFloat = 14
    /// The height of a line on the plane above the field, at the standard text size.
    static let line: CGFloat = 40
    /// From a plane's edge to what it holds.
    static let inset: CGFloat = 14
}
