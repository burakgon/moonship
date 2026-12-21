import SwiftUI

/// The one main action of a page, at its foot, said by name: "Commit 3
/// Files…", "Retry", "Run Now". The page changes the words as its state
/// changes rather than showing a second button. Blue, because it is the
/// screen's one main action. While it runs, a spinner stands beside the words
/// and it does not take a second press.
struct MainAction: View {
    let title: Text
    var busy = false
    let action: () -> Void
    @Environment(\.isEnabled) private var enabled

    init(_ title: Text, busy: Bool = false, action: @escaping () -> Void) {
        self.title = title
        self.busy = busy
        self.action = action
    }

    init(_ title: LocalizedStringKey, busy: Bool = false, action: @escaping () -> Void) {
        self.init(Text(title), busy: busy, action: action)
    }

    var body: some View {
        Button(action: action) {
            HStack(spacing: Measure.gap) {
                if busy { ProgressView().controlSize(.small).tint(.white) }
                title.lineLimit(2).minimumScaleFactor(0.7).multilineTextAlignment(.center)
            }
            .frame(maxWidth: 360, minHeight: 34)
        }
        .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).tint(Brand.blue)
        .font(.subheadline.weight(.semibold))
        .disabled(busy)
        // Off, it lets through what scrolls under it: the ground stands behind it.
        .background { if busy || !enabled { Capsule().fill(Plane.ground) } }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, Measure.margin).padding(.top, 6).padding(.bottom, -9)
    }
}

extension View {
    /// Puts what belongs at a page's foot (its `MainAction`, a field) in the
    /// bar along the bottom, where what scrolls passes under the system's edge.
    func pageFoot(@ViewBuilder _ foot: () -> some View) -> some View {
        safeAreaBar(edge: .bottom) { foot() }
    }

    /// A page's one main action at its foot.
    func pageFoot(_ title: Text, busy: Bool = false, action: @escaping () -> Void) -> some View {
        pageFoot { MainAction(title, busy: busy, action: action) }
    }
}

/// The ground under a field at a page's foot: nothing of the page shows
/// between the field and the keyboard, and above the field the page fades
/// into it. Put it in the field's `.background { }`.
struct FootGround: View {
    /// How far above the field the fade begins.
    var fade: CGFloat = 18
    @Environment(\.theme) private var theme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.onSystemGround) private var system

    var body: some View {
        let ground = system ? Color(uiColor: .systemBackground) : theme.plane(.ground, contrast: contrast)
        VStack(spacing: 0) {
            LinearGradient(colors: [ground.opacity(0), ground], startPoint: .top, endPoint: .bottom)
                .frame(height: fade)
            ground
        }
        .padding(.top, -fade)
        .ignoresSafeArea(.all, edges: [.bottom, .trailing])
        .accessibilityHidden(true)
    }
}
