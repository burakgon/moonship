import SwiftUI

/// The few grounds the rebuilt screens draw that the system does not: the
/// screen's own ground, a card raised on it, a field, and a hairline.
///
/// Each is the theme's text colour mixed into its own ground
/// (`Theme.background`), on which a conversation and a Terminal stand, so it
/// follows the colours the person chose: on OLED black the shares give whites
/// of 0.085, 0.115 and 0.19, on Midnight and an imported theme the same step
/// from their own ground. A light ground takes a smaller share, as the
/// system's greys do on white. With Increase Contrast the step is larger.
/// The theme comes from `\.theme`, which the window sets from `Preferences`.
/// On a page of rows, which stands on the system's black or white, they are
/// mixed into that (`onSystemGround`).
enum Plane: ShapeStyle {
    /// The screen's ground: what a foot fades into (`FootGround`).
    case ground
    /// A card on the ground: the plane above the field, a line of state.
    case raised
    /// A field, and the chosen chip of a strip.
    case field
    /// A hairline between two things.
    case line

    /// How much of the text colour goes into the ground.
    fileprivate func share(dark: Bool) -> Double {
        switch self {
        case .ground: 0
        case .raised: dark ? 0.094 : 0.055
        case .field: dark ? 0.127 : 0.1
        case .line: dark ? 0.21 : 0.16
        }
    }

    /// As much of the text's colour laid over whatever is there: for what
    /// stands in the system's own column too, whose ground is no theme's.
    var laid: some ShapeStyle { Laid(plane: self) }

    private struct Laid: ShapeStyle {
        let plane: Plane

        func resolve(in environment: EnvironmentValues) -> some ShapeStyle {
            let share = plane.share(dark: environment.colorScheme == .dark)
            return Color.primary.opacity(environment.colorSchemeContrast == .increased ? share * 1.5 : share)
        }
    }

    func resolve(in environment: EnvironmentValues) -> Color.Resolved {
        environment.theme.planeResolved(
            self, contrast: environment.colorSchemeContrast,
            ground: environment.onSystemGround ? (environment.colorScheme == .dark ? 0 : 0xffffff) : nil)
    }
}

extension EnvironmentValues {
    /// The page stands on the system's own ground, not on the theme's.
    @Entry var onSystemGround = false
    /// It stands over a picture, which may be of any brightness.
    @Entry var overPicture = false
}

extension Theme {
    /// A plane of this theme as a colour, for the places that need a `Color`
    /// rather than a style (a gradient's stop, a UIKit view).
    func plane(_ plane: Plane, contrast: ColorSchemeContrast = .standard) -> Color {
        Color(planeResolved(plane, contrast: contrast))
    }

    /// The same as a number, for what is drawn on it.
    func planeRGB(_ plane: Plane, contrast: ColorSchemeContrast) -> UInt32 {
        let color = planeResolved(plane, contrast: contrast)
        return [color.red, color.green, color.blue].reduce(0) { $0 << 8 | UInt32(($1 * 255).rounded()) }
    }

    fileprivate func planeResolved(
        _ plane: Plane, contrast: ColorSchemeContrast, ground: UInt32? = nil
    ) -> Color.Resolved {
        let ground = ground ?? background
        let share = Float(min(1, plane.share(dark: isDark) * (contrast == .increased ? 1.5 : 1)))
        func channel(_ shift: UInt32) -> Float {
            let from = Float((ground >> shift) & 255) / 255
            let ink = Float((foreground >> shift) & 255) / 255
            return from + (ink - from) * share
        }
        return Color.Resolved(colorSpace: .sRGB, red: channel(16), green: channel(8), blue: channel(0))
    }
}

/// The brand's blue: only for the thing selected, a link, and a screen's one
/// main action. It is the product's working blue (`Ink.working`), #4F7DFF in
/// the dark and a deeper blue in the light, so the two never differ.
enum Brand {
    static let blue = Ink.working
}
