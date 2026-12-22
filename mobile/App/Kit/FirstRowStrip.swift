import SwiftUI

/// The tight top of a session on a Duo's cover: the tabs stand in the
/// screen's first row, which the system leaves empty there because the
/// clock and the bar's items are in the vertical column. What scrolls runs
/// to the top under them and fades in just below the tabs.
///
/// This is the one hand-placed piece of the design. Turn it on only where
/// that row is empty: `toolbarVerticalEdge != nil` and a compact width.
/// Elsewhere the strip belongs in the bar (`ToolbarItem(.principal)`).
/// Turning it on or off makes the page anew: where a page has its row for
/// itself only for a while, as in full screen, `rests` leaves it alone.
struct FirstRowStrip<Strip: View>: ViewModifier {
    let isOn: Bool
    /// The page has the row for itself, and stands as without this.
    let rests: Bool
    /// Whether the strip shows; without it (the keyboard is up) what scrolls runs to the screen's top.
    let showsStrip: Bool
    /// The middle of the first row, from the screen's top.
    var rowMiddle: CGFloat = 20
    @ViewBuilder let strip: Strip

    /// Where the words beneath become whole: under the strip, or near the top.
    private var clear: CGFloat { rests ? 0 : showsStrip ? rowMiddle + 26 : 14 }
    /// Where they begin to show: just under the strip's tabs.
    private var from: CGFloat { showsStrip && !rests ? (rowMiddle + 15) / clear : 0 }

    func body(content: Content) -> some View {
        if isOn {
            content
                // The tabs take the top as a bar would: what scrolls from the
                // top runs under them, what does not (a Terminal's screen)
                // starts below, and a row that scrolls sideways lower down (the
                // keys, a field's attachments) keeps its own top.
                .safeAreaPadding(.top, clear)
                .scrollEdgeEffectHidden(!rests, for: .top)
                .mask {
                    VStack(spacing: 0) {
                        LinearGradient(
                            stops: [.init(color: .clear, location: from), .init(color: .black, location: 1)],
                            startPoint: .top, endPoint: .bottom
                        )
                        .frame(height: clear)
                        // A page's foot stands lower than the page, in the
                        // room the system keeps at the screen's edge.
                        Rectangle().padding(.bottom, -60).padding(.top, rests ? -60 : 0)
                    }
                }
                .ignoresSafeArea(.container, edges: rests ? [] : .top)
                .overlay(alignment: .top) {
                    if showsStrip && !rests {
                        // The first tab's sign stands on the margin the words beneath keep.
                        strip
                            .padding(.leading, Measure.edge - 10)
                            .frame(height: 36).offset(y: rowMiddle - 18)
                            .ignoresSafeArea(.container, edges: .top)
                    }
                }
        } else {
            content
        }
    }
}

extension View {
    /// Puts `strip` in the screen's first row (see `FirstRowStrip`).
    func firstRowStrip(
        _ isOn: Bool, rests: Bool = false, showsStrip: Bool = true, rowMiddle: CGFloat = 20,
        @ViewBuilder strip: () -> some View
    ) -> some View {
        modifier(FirstRowStrip(isOn: isOn, rests: rests, showsStrip: showsStrip, rowMiddle: rowMiddle, strip: strip))
    }
}
