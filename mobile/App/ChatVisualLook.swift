import SwiftUI

/// How a page that an agent drew looks here: the colours of the chat by the names it was written with, and
/// how large its letters are.
struct VisualLook: Equatable, Sendable {
    /// The text of the document's `<style id="moonship-theme">`.
    let css: String
    let isDark: Bool
    let zoom: CGFloat

    /// The colours of a chart's rows, the window's: told apart on their ground and beside each other also
    /// by who sees no red or green.
    private static let light: [UInt32] = [0x2f62f0, 0xd97706, 0x0f8f7e, 0xa33fc4, 0xc8334a, 0x6f7482]
    private static let dark: [UInt32] = [0x6b91ff, 0xf59e0b, 0x2dbfa8, 0xc78bf2, 0xf2717f, 0xc6cad4]

    /// The last ones asked for: each page in sight asks for the same with every word that comes.
    @MainActor private static var known = [(theme: Theme, contrast: ColorSchemeContrast, letters: CGFloat, look: VisualLook)]()

    @MainActor static func of(_ theme: Theme, contrast: ColorSchemeContrast, letters: CGFloat) -> VisualLook {
        if let one = known.first(where: { $0.theme == theme && $0.contrast == contrast && $0.letters == letters }) {
            return one.look
        }
        let look = VisualLook(theme, contrast: contrast, letters: letters)
        known = known.suffix(3) + [(theme, contrast, letters, look)]
        return look
    }

    /// `letters`: how much larger than usual the person has them.
    init(_ theme: Theme, contrast: ColorSchemeContrast, letters: CGFloat = 1) {
        let (isDark, ground, ink) = (theme.isDark, theme.background, theme.foreground)
        let isMore = contrast == .increased
        func color(_ rgb: UInt32) -> String { String(format: "#%06x", rgb) }
        /// As small words are, and the marks of a chart.
        func read(_ light: UInt32, _ dark: UInt32, _ least: Double = 4.5) -> String {
            color(Self.readable(isDark ? dark : light, on: ground, toward: ink, isMore ? least + 2.5 : least))
        }
        let (card, field) = (color(theme.planeRGB(.raised, contrast: contrast)), color(theme.planeRGB(.field, contrast: contrast)))
        let label = color(ink), white = "#ffffff"
        // `Ink.working`, as a number.
        let blue: UInt32 = isDark ? 0x4f7dff : 0x2f62f0
        var all: [(String, String)] = [
            ("background", color(ground)), ("foreground", label), ("card", card), ("card-foreground", label),
            ("popover", card), ("popover-foreground", label), ("primary", color(blue)), ("primary-foreground", white),
            ("secondary", field), ("secondary-foreground", label), ("muted", card),
            ("muted-foreground", read(0x646876, 0x8e8e93)), ("accent", field), ("accent-foreground", label),
            ("destructive", read(0xc82b23, 0xff453a)), ("destructive-foreground", isDark ? color(0x1c0503) : white),
            ("success", read(0x177934, 0x30d158)), ("warning", read(0xa15500, 0xff9f0a)), ("info", read(0x2f62f0, 0x4f7dff)),
            ("border", color(theme.planeRGB(.line, contrast: contrast))),
            ("input", color(Self.mixed(ground, ink, isMore ? 0.5 : 0.3))), ("ring", color(blue)), ("code-background", card),
            ("radius", "10px"),
            ("font-sans", #"-apple-system,BlinkMacSystemFont,"SF Pro Text",system-ui,sans-serif"#),
            ("font-mono", #"ui-monospace,"SF Mono",SFMono-Regular,Menlo,monospace"#),
        ]
        for (at, one) in zip(Self.light, Self.dark).enumerated() { all.append(("chart-\(at + 1)", read(one.0, one.1, 3))) }
        css = ":root{color-scheme:\(isDark ? "dark" : "light")" + all.map { ";--\($0):\($1)" }.joined() + "}"
        self.isDark = isDark
        zoom = (min(max(letters, 0.9), 1.6) * 100).rounded() / 100
    }

    /// So much of `other` laid over `one`.
    static func mixed(_ one: UInt32, _ other: UInt32, _ share: Double) -> UInt32 {
        [16, 8, 0].reduce(0) { all, shift in
            let (from, to) = (Double((one >> UInt32(shift)) & 255), Double((other >> UInt32(shift)) & 255))
            return all << 8 | UInt32((from + (to - from) * share).rounded())
        }
    }

    /// The colour, or one as near to it as can be read on this ground.
    static func readable(_ color: UInt32, on ground: UInt32, toward ink: UInt32, _ least: Double) -> UInt32 {
        for step in 0...20 {
            let one = mixed(color, ink, Double(step) / 20)
            if Theme.contrast(one, ground) >= least { return one }
        }
        return ink
    }

    /// The document in these colours from its first moment on: its own first style has those of the light or
    /// the dark that the system says.
    func applied(to html: String, large: Bool) -> String {
        guard let from = html.range(of: "<style id=\"moonship-theme\">"),
            let to = html.range(of: "</style>", range: from.upperBound..<html.endIndex)
        else { return html }
        return html.replacingCharacters(in: from.upperBound..<to.lowerBound, with: style(large: large))
    }

    /// Large it has some room around it, which in an answer the answer has. In that two fingers and two taps
    /// are for nobody: closer it is seen large.
    func style(large: Bool) -> String { css + (large ? "body{padding:16px 16px 48px}" : "html{touch-action:pan-x pan-y}") }
}
