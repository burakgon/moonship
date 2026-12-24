import SwiftUI

/// The four places of the window (0.32), each said in a word: the agents'
/// list, notifications, scheduled tasks, and the rest. The system draws
/// them: in a Duo's side column, along an iPhone's foot.
enum HomeTab: String, CaseIterable, Identifiable {
    case agents, inbox, tasks, more
    var id: Self { self }

    var title: LocalizedStringKey {
        switch self {
        case .agents: "Agents"
        case .inbox: "Notifications"
        case .tasks: "Tasks"
        case .more: "More"
        }
    }

    var symbol: String {
        switch self {
        case .agents: "sparkle"
        case .inbox: "bell"
        case .tasks: "clock"
        case .more: "square.grid.2x2"
        }
    }

    /// The places whose rows open the work: it stands beside their list, or
    /// over it on a narrow screen.
    var holdsWork: Bool { self == .agents || self == .inbox }
}

extension Fleet {
    /// The place of issues is gone: nothing it kept on the phone stays.
    func forgetIssues() {
        for key in ["issue-words", "issues-project"] { UserDefaults.standard.removeObject(forKey: key) }
    }
}

/// A place (0.32): its list, and what a row opens. Where the window is
/// regular the two stand side by side, the list about 340 points wide, or up
/// to the hinge of a book; where it is compact the list pushes what it opens.
struct PlaceSplit<List: View, Detail: View>: View {
    @Binding var visibility: NavigationSplitViewVisibility
    @Binding var column: NavigationSplitViewColumn
    /// The list's width in book posture: up to the hinge.
    var hinge: CGFloat?
    /// The person put the list away.
    var away = false
    @ViewBuilder var list: List
    @ViewBuilder var detail: Detail
    @Environment(\.horizontalSizeClass) private var size

    var body: some View {
        NavigationSplitView(columnVisibility: $visibility, preferredCompactColumn: $column) {
            // Beside what a row opens, every place's name stands at the left:
            // the system would centre the short ones alone.
            list.toolbarRole(size == .regular ? .browser : .automatic)
                .environment(\.wordsGround, size == .regular ? .column : .page)
                .navigationSplitViewColumnWidth(min: hinge ?? 300, ideal: hinge ?? 340, max: hinge ?? 380)
        } detail: {
            // What a row opens keeps a phone's width at least: then the list
            // stays beside it on a screen held upright, as a Duo's inner
            // screen (669 points), where the system would lay the list over it.
            detail.navigationSplitViewColumnWidth(min: 320, ideal: 640)
        }
        .navigationSplitViewStyle(.balanced)
        .ignoresSafeArea(.container, edges: size == .regular ? .top : [])
        .background { RoomUnderPlaces() }
        .tint(.primary)
        // A window that folds has its list as it was left when it opens. The
        // system sees to that, but not under a cover or a question: there it
        // puts the list away as the width goes, before the window is narrow,
        // and leaves it so.
        .onChange(of: size) { if $1 == .compact { visibility = away ? .detailOnly : .all } }
    }
}

/// The places along a tablet's top stand over the ground of the list and of
/// the page, which reach up under them. The system counts that room before
/// what the place shows is there, and got it right for the place shown first
/// alone: every other began lower, below a band of the window's ground, until
/// one came back to it. As the places go and come within one pass, unseen, it
/// counts again. A view, for the system looks at the first controller of a
/// place: with one of its own here it would not find the split view.
private struct RoomUnderPlaces: UIViewRepresentable {
    func makeUIView(context: Context) -> Asker { Asker() }
    func updateUIView(_ view: Asker, context: Context) {}

    final class Asker: UIView {
        /// The size it asked at: once for each, or it would ask without end
        /// where the system counts no other way.
        private var asked: CGSize?

        init() {
            super.init(frame: .zero)
            isUserInteractionEnabled = false
        }
        @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            asked = nil
            setNeedsLayout()
        }

        override func layoutSubviews() {
            super.layoutSubviews()
            guard window != nil, asked != bounds.size else { return }
            asked = bounds.size
            let above = sequence(first: self as UIResponder, next: \.next)
            guard let places = above.lazy.compactMap({ $0 as? UITabBarController }).first, !places.isTabBarHidden,
                let shown = places.selectedViewController?.viewIfLoaded,
                shown.safeAreaInsets.top > places.view.safeAreaInsets.top
            else { return }
            places.setTabBarHidden(true, animated: false)
            places.setTabBarHidden(false, animated: false)
        }
    }
}

/// Puts the list away from beside the work, or brings it back: the first sign
/// of the work's head, where the list is beside it or was.
struct ListToggle: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let away = fleet.visibility == .detailOnly
        Button(away ? "Show List" : "Hide List", systemImage: "sidebar.leading") { fleet.putList(away: !away) }
            .accessibilityIdentifier("list-toggle")
    }
}

extension View {
    /// The session, or a page with its main action at its foot, stands alone
    /// on a narrow screen: the places go while it is in front (0.32). What
    /// a split view keeps behind its list says so with `inFront`.
    func hidesPlaces(inFront: Bool = true) -> some View { modifier(HidesPlaces(inFront: inFront)) }
}

private struct HidesPlaces: ViewModifier {
    let inFront: Bool
    @Environment(\.horizontalSizeClass) private var size
    func body(content: Content) -> some View {
        content.toolbarVisibility(inFront && size == .compact ? .hidden : .automatic, for: .tabBar)
    }
}
