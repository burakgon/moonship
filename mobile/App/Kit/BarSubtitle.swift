import SwiftUI

extension View {
    /// What stands under a page's title in its bar; an empty one is no line.
    func barSubtitle(_ words: String?) -> some View { modifier(BarSubtitle(words: words ?? "")) }
}

/// The bar gives that place one line, and lets it alone grow with the text:
/// at the accessibility sizes it stood far larger than the title over it, and
/// a few letters were left of what it says. There the words come as large as
/// the title, smaller where they are long, and cut in the middle where even
/// that is not enough.
private struct BarSubtitle: ViewModifier {
    let words: String
    @Environment(Fleet.self) private var fleet: Fleet?
    @Environment(\.dynamicTypeSize) private var type
    @State private var width: CGFloat = 0

    func body(content: Content) -> some View {
        content
            .navigationSubtitle(Text(verbatim: type.isAccessibilitySize ? "" : words))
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

    /// The place asks its view for the smallest size it can have: this one
    /// has a single size, worked out here.
    private var line: some View {
        // Beside a Duo's column the bar has no buttons at the line's ends.
        let column = fleet?.sideBar == true
        let ends = Measure.margin + (column ? 0 : Measure.target + Measure.gap)
        let room = max(80, width - 2 * ends)
        let most: CGFloat = column ? 22 : 17
        let long = Self.length(words, most)
        let size = long > room ? max(12, (most * room / long).rounded(.down)) : most
        return Text(verbatim: words).font(.system(size: size)).lineLimit(1).truncationMode(.middle)
            .frame(width: min(room, Self.length(words, size)))
            .foregroundStyle(Ink.secondary)
    }

    private static func length(_ words: String, _ size: CGFloat) -> CGFloat {
        (words as NSString).size(withAttributes: [.font: UIFont.systemFont(ofSize: size)]).width.rounded(.up) + 1
    }
}
