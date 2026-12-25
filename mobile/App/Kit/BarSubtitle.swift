import SwiftUI

extension EnvironmentValues {
    /// Whether the bar over a page is its own. The column beside the work has
    /// none: what a page there gave its bar stood in the session's, under its
    /// tabs.
    @Entry var ownBar = true
}

extension View {
    /// What stands under a page's title in its bar; an empty one is no line.
    /// `beside` is how many buttons stand at the bar's end, and a sheet has
    /// its own at both: the line stays between them. A page that has no bar of
    /// its own (`ownBar`) says it itself.
    func barSubtitle(_ words: String?, beside buttons: Int = 1, sheet: Bool = false) -> some View {
        modifier(BarSubtitle(words: words ?? "", buttons: buttons, sheet: sheet))
    }
}

/// The bar gives that place one line, and lets it alone grow with the text:
/// at the accessibility sizes it stood far larger than the title over it, and
/// a few letters were left of what it says. There the words come as large as
/// the title, smaller where they are long, and cut in the middle where even
/// that is not enough.
private struct BarSubtitle: ViewModifier {
    let words: String
    let buttons: Int
    let sheet: Bool
    @Environment(Fleet.self) private var fleet: Fleet?
    @Environment(\.ownBar) private var ownBar
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.wordsGround) private var ground
    @State private var width: CGFloat = 0

    func body(content: Content) -> some View {
        // A sheet has its own, also one that a page of the column opened.
        let words = ownBar || sheet ? words : ""
        content
            .navigationSubtitle(
                Text(verbatim: type.isAccessibilitySize ? "" : words).foregroundStyle(Ink.secondary)
            )
            .toolbar {
                if type.isAccessibilitySize, !words.isEmpty, width > 0 {
                    ToolbarItem(placement: .subtitle) { line }
                }
            }
            .onGeometryChange(for: CGFloat.self) {
                $0.size.width
            } action: {
                width = $0
            }
    }

    /// The place asks its view for the smallest size it can have, and lets it
    /// stand over the buttons if that is too much: this one has a single size,
    /// worked out here.
    private var line: some View {
        let room = max(60, width - ends)
        var size: CGFloat = aside ? 22 : 17
        while size > 12, Self.length(words, size) > room { size -= 1 }
        return Text(verbatim: words).font(.system(size: size)).lineLimit(1).truncationMode(.middle)
            .frame(width: min(room, Self.length(words, size)))
            .foregroundStyle(Ink.secondary)
    }

    /// A Duo has the buttons of a page in a column at the screen's side.
    private var aside: Bool { fleet?.sideBar == true }

    /// What the line leaves free at its two ends together. A list beside its
    /// page keeps its buttons on the title's own line, with the one that puts
    /// it away after them, and has no way back before it. Words that come
    /// nearer to those buttons have the system fold them into one.
    private var ends: CGFloat {
        let listed = ground == .column
        guard !aside || listed || sheet else { return 2 * Measure.margin }
        // A Duo's are larger; several stand in one capsule, where each has
        // more room than alone.
        let one: CGFloat = aside ? 48 : Measure.target
        let signs = buttons > 1 ? CGFloat(buttons) * (aside ? 52 : 57) : one
        return 2 * (Measure.margin + Measure.gap) + signs + one + (listed ? 4 * Measure.gap : 0)
    }

    private static func length(_ words: String, _ size: CGFloat) -> CGFloat {
        (words as NSString).size(withAttributes: [.font: UIFont.systemFont(ofSize: size)]).width.rounded(.up) + 1
    }
}
