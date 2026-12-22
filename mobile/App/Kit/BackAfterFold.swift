import SwiftUI

/// Back for what stands in the work's place, at the root of its stack. Closing
/// a Duo moves the work from the split view's second column into the cover's
/// stack, and now and then the column at the side has no Back there, though
/// the bar does. So Back goes as the device closes, and is added anew a
/// moment after.
struct BackAfterFold: ViewModifier {
    /// The page has a way back of its own in its place.
    var own = false
    @Environment(\.horizontalSizeClass) private var width
    /// Set where the bar's items stand in a column at the side: on a Duo.
    @Environment(\.toolbarVerticalEdge) private var column
    @State private var closing = false

    func body(content: Content) -> some View {
        content
            .navigationBarBackButtonHidden(own || closing)
            .onChange(of: width) { old, new in
                if column != nil, old == .regular, new == .compact { closing = true }
            }
            .task(id: closing) {
                guard closing else { return }
                try? await Task.sleep(for: .milliseconds(350))
                closing = false
            }
    }
}
