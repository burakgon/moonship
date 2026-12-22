import SwiftUI

/// The five places of the window (0.32), each said in a word: the agents'
/// list, the bell's list, scheduled tasks, issues, and the rest. The system
/// draws them: in a Duo's side column, along an iPhone's foot.
enum HomeTab: String, CaseIterable, Identifiable {
    case agents, inbox, tasks, issues, more
    var id: Self { self }

    var title: LocalizedStringKey {
        switch self {
        case .agents: "Agents"
        case .inbox: "Inbox"
        case .tasks: "Tasks"
        case .issues: "Issues"
        case .more: "More"
        }
    }

    var symbol: String {
        switch self {
        case .agents: "sparkle"
        case .inbox: "tray"
        case .tasks: "clock"
        case .issues: "smallcircle.filled.circle"
        case .more: "square.grid.2x2"
        }
    }

    /// The places whose rows open the work: it stands beside their list, or
    /// over it on a narrow screen.
    var holdsWork: Bool { self == .agents || self == .inbox }
}

/// A place (0.32): its list, and what a row opens. Where the window is
/// regular the two stand side by side, the list about 340 points wide, or up
/// to the hinge of a book; where it is compact the list pushes what it opens.
struct PlaceSplit<List: View, Detail: View>: View {
    @Binding var visibility: NavigationSplitViewVisibility
    @Binding var column: NavigationSplitViewColumn
    /// The list's width in book posture: up to the hinge.
    var hinge: CGFloat?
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
        .tint(.primary)
        // A window that folds has its list again as it opens. The system sees
        // to that, but not under a cover or a question: there it puts the list
        // away as the width goes, before the window is narrow, and leaves it so.
        .onChange(of: size) { if $1 == .compact { visibility = .all } }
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
