import SwiftUI

/// The top of a list with a search field over it. The field is of glass, and
/// the rows that have gone up would be read through it, its own words over
/// theirs: they fade out just below it instead, under a bar across the top as
/// on a Duo's cover, where the field stands alone.
private struct ClearTop: ViewModifier {
    /// How high the bar and the field stand over the list.
    @State private var top: CGFloat = 0
    private let fade: CGFloat = 10

    func body(content: Content) -> some View {
        content
            .scrollEdgeEffectHidden(true, for: .top)
            .mask {
                VStack(spacing: 0) {
                    Color.clear.frame(height: max(top - fade, 0))
                    LinearGradient(colors: [.clear, .black], startPoint: .top, endPoint: .bottom)
                        .frame(height: fade)
                    Rectangle()
                }
                .ignoresSafeArea()
            }
            .onGeometryChange(for: CGFloat.self) {
                $0.safeAreaInsets.top
            } action: {
                top = $0
            }
    }
}

extension View {
    /// Keeps the rows that have gone up from being read through the search
    /// field over them.
    func clearTop() -> some View { modifier(ClearTop()) }
}
