import SwiftUI

/// A project's letters on its own colour, at the head of its rows. A sign
/// beside the project's name, so VoiceOver passes over it.
struct ProjectBadge: View {
    let letters: String
    /// The letters' colour.
    let ink: Color
    /// The ground behind them.
    let fill: Color
    var size: CGFloat = 28

    init(letters: String, ink: Color, fill: Color, size: CGFloat = 28) {
        self.letters = letters
        self.ink = ink
        self.fill = fill
        self.size = size
    }

    /// One colour for both: the letters in it, the ground a faint wash of it.
    init(letters: String, tint: Color, size: CGFloat = 28) {
        self.init(letters: letters, ink: tint, fill: tint.opacity(0.16), size: size)
    }

    /// A project of the product's hues (`ProjectHue`); a closed one is grey.
    init(letters: String, hue: Int, dark: Bool, closed: Bool = false, size: CGFloat = 28) {
        if closed {
            self.init(letters: letters, ink: Ink.secondary, fill: Ink.hover, size: size)
        } else {
            self.init(
                letters: letters, ink: ProjectHue.ink(hue, dark: dark), fill: ProjectHue.fill(hue, dark: dark),
                size: size)
        }
    }

    var body: some View {
        Text(verbatim: letters)
            .font(.system(size: size * 0.42, weight: .semibold, design: .rounded))
            .minimumScaleFactor(0.6).lineLimit(1)
            .foregroundStyle(ink)
            .frame(width: size, height: size)
            .background(fill, in: .rect(cornerRadius: size * 0.28))
            .accessibilityHidden(true)
    }
}
