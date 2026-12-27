import SwiftUI

/// The one main action of a page, at its foot, said by name: "Commit 3
/// Files…", "Retry", "Run Now". The page changes the words as its state
/// changes rather than showing a second button. Blue, because it is the
/// screen's one main action. While it runs, a spinner stands beside the words
/// and it does not take a second press.
struct MainAction: View {
    let title: Text
    /// A sign before the title, where it says how it is done.
    var symbol: String?
    var busy = false
    let action: () -> Void
    @Environment(\.isEnabled) private var enabled
    @Environment(\.footMargin) private var margin
    @Environment(\.footDrop) private var drop
    @Environment(\.wordsGround) private var ground

    init(_ title: Text, symbol: String? = nil, busy: Bool = false, action: @escaping () -> Void) {
        self.title = title
        self.symbol = symbol
        self.busy = busy
        self.action = action
    }

    init(_ title: LocalizedStringKey, symbol: String? = nil, busy: Bool = false, action: @escaping () -> Void) {
        self.init(Text(title), symbol: symbol, busy: busy, action: action)
    }

    var body: some View {
        Button(action: action) {
            HStack(spacing: Measure.gap) {
                if busy {
                    // On the gray of a button that is off, not on its blue.
                    ProgressView().controlSize(.small).tint(Ink.secondary)
                } else if let symbol {
                    Image(systemName: symbol).accessibilityHidden(true)
                }
                title.lineLimit(2).minimumScaleFactor(0.7).multilineTextAlignment(.center)
            }
            .frame(maxWidth: 360, minHeight: 34)
        }
        .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).tint(Brand.blue)
        .font(.subheadline.weight(.semibold))
        .disabled(busy)
        // Off, it lets through what scrolls under it: the ground stands behind
        // it. A list's column is lighter than a page and has none of its own.
        .background {
            if busy || !enabled {
                Capsule().fill(ground == .page ? AnyShapeStyle(Plane.ground) : AnyShapeStyle(.thickMaterial))
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, margin ?? Measure.margin).padding(.top, 6).padding(.bottom, drop)
    }
}

extension EnvironmentValues {
    /// From the edges of a page's room to what stands at its foot, where it
    /// is not the page's own margin.
    @Entry var footMargin: CGFloat?
    /// From a main action to what the system keeps free under the page: over
    /// a home indicator, until that is known.
    @Entry var footDrop = Measure.action(below: 34)
}

extension View {
    /// Puts what belongs at a page's foot (its `MainAction`, a field) in the
    /// bar along the bottom, where what scrolls passes under the system's edge.
    /// `cards`: the page is made of cards, a `Form`'s, and its foot is as wide.
    func pageFoot(cards: Bool = false, @ViewBuilder _ foot: () -> some View) -> some View {
        modifier(PageFoot(cards: cards, foot: foot()))
    }
}

private struct PageFoot<Foot: View>: ViewModifier {
    let cards: Bool
    let foot: Foot
    @Environment(Fleet.self) private var fleet
    /// What the system keeps free under the page and at its sides: at one of
    /// them for a tablet's list or a Duo's column.
    @State private var free: EdgeInsets?

    func body(content: Content) -> some View {
        // Beside a Duo's column the cards reach its room; beside a sheet on
        // the open screen there is none. Beside the list a bar at the foot
        // takes the margin before them; this gives it back, and where they
        // have it, it changes nothing.
        let column = cards && fleet.sideBar && free?.trailing != 0
        // On a tablet it takes all but a little of both margins: they are said
        // here, from the edges of what the page's list is laid out in. The
        // foot stands in the page's middle there.
        let sides = cards && !fleet.sideBar && fleet.expanded ? free : nil
        content
            .contentMargins(.leading, sides.map { $0.leading + Measure.margin }, for: .scrollContent)
            .contentMargins(.trailing, sides.map { $0.trailing + Measure.margin }, for: .scrollContent)
            .safeAreaBar(edge: .bottom) {
                foot.environment(\.footMargin, column ? 0 : nil)
                    .environment(\.footDrop, Measure.action(below: free?.bottom ?? 34))
            }
            .safeAreaPadding(.leading, column ? Measure.margin : 0)
            .onGeometryChange(for: EdgeInsets.self) {
                let free = $0.safeAreaInsets
                return EdgeInsets(top: 0, leading: free.leading, bottom: free.bottom, trailing: free.trailing)
            } action: {
                free = $0
            }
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

extension View {
    /// The way on from a page with nothing on it, where it begins something
    /// or brings the page's own thing back: blue, as every main action.
    func mainWay() -> some View {
        buttonStyle(.borderedProminent).buttonBorderShape(.capsule).tint(Brand.blue).controlSize(.large)
            .padding(.top, 10)
    }

    /// What such a page offers else: to ask again, to show all, to look
    /// somewhere else.
    func quietWay() -> some View {
        buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.large)
    }
}
