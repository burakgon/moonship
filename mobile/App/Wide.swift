import MoonshipBridge
import SwiftUI

/// The work and, where there is room for it and a person opened it, a column
/// beside it with Changes, the pull request, About and the files.
struct WideWorkspace: View {
    @Bindable var host: Computer
    /// The tabs and the Terminal stand on the window's ground as a card.
    let card: Bool
    /// The halves of an open foldable: no column across the hinge.
    let book: Bool
    /// The width of the fold the card must start after.
    var fold: CGFloat = 0
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.horizontalSizeClass) private var size
    @Environment(Preferences.self) private var preferences
    @State private var width: CGFloat = 0

    /// The column stands beside the work wherever the work keeps a chat's
    /// measure or sixty columns of a Terminal: on a smaller screen only while
    /// the list is away. Never across a hinge.
    private var room: Bool {
        size == .regular && !book && host.profile.mode == .moonship
            && width - 336 >= min(380, 60 * preferences.type.cellAdvance + 32)
    }

    var body: some View {
        @Bindable var preferences = preferences
        HStack(spacing: card ? 8 : 0) {
            MainArea(host: host, side: room ? $preferences.column : nil)
                .modifier(WorkCard(on: card))
                .frame(maxWidth: .infinity)
            if preferences.column && room, let terminal = host.selectedTerminal {
                WidePanel(host: host, terminal: terminal)
                    .frame(width: min(360, max(300, width * 0.36)))
                    .background(theme.backdrop)
                    .overlay(alignment: .leading) {
                        if !card { Rectangle().fill(Ink.edge.opacity(0.6)).frame(width: 1) }
                    }
                    .transition(.move(edge: .trailing))
            }
        }
        .onGeometryChange(for: CGFloat.self) {
            $0.size.width
        } action: {
            width = $0
        }
        .padding(.leading, card ? 8 + fold : 0).padding(.trailing, card ? 8 : 0).padding(.vertical, card ? 8 : 0)
        .background(card ? theme.backdrop : .clear)
        .animation(.snappy, value: preferences.column)
        .onChange(of: preferences.column) { host.slides() }
        .onChange(of: room, initial: true) { _, column in fleet.pagesInColumn = column }
        .onDisappear { fleet.pagesInColumn = false }
    }
}

private struct WorkCard: ViewModifier {
    let on: Bool

    func body(content: Content) -> some View {
        if on {
            content.clipShape(.rect(cornerRadius: 12))
                .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(Ink.edge.opacity(0.6)) }
        } else {
            content
        }
    }
}

/// The third column (0.31): Changes, the pull request and About in its
/// head by their names, then the project's files.
struct WidePanel: View {
    let host: Computer
    let terminal: Terminal

    private var ship: ShipStatus? {
        host.projects.row(for: terminal.id)?.workspace.flatMap { host.projects.ships[$0.id.key] }
    }

    var body: some View {
        @Bindable var host = host
        VStack(alignment: .leading, spacing: 0) {
            ScrollView(.horizontal) {
                HStack(spacing: 2) {
                    let files = ship?.files ?? 0
                    segment(files > 0 ? "Changes \(files)" : "Changes", .changes)
                    if let pull = ship?.pr, host.readsPulls { segment("Pull Request #\(String(pull.number))", .pull) }
                    if terminal.showsChatView { segment("About", .about) }
                    segment("Files", .files)
                }
                .padding(.horizontal, 2)
            }
            // As high as its words: the largest text is higher than a finger's room.
            .scrollIndicators(.hidden).fixedSize(horizontal: false, vertical: true)
            switch shown {
            case .changes: ColumnStack { ChangesView(host: host, terminal: terminal) }.id(terminal.id)
            case .pull: ColumnStack { PullRequestPage(host: host, terminal: terminal) }.id(terminal.id)
            case .about:
                let asked = host.aboutAsked
                ColumnStack(open: asked.over(terminal.id).map { [WorkRoute($0, terminal, on: host)] } ?? []) {
                    ChatAboutPage(
                        host: host, terminal: terminal, feed: terminal.chatFeed(), at: asked.part(of: terminal.id))
                }
                .id([AnyHashable(terminal.id), AnyHashable(asked)])
            case .files: ProjectPicker(host: host, terminal: terminal).id(terminal.id)
            }
        }
    }

    /// What it shows: the tool chosen, where this workspace has it.
    private var shown: InspectorTool {
        switch host.inspectorTool {
        case .pull where ship?.pr == nil || !host.readsPulls: .changes
        case .about where !terminal.showsChatView: .changes
        default: host.inspectorTool
        }
    }

    private func segment(_ title: LocalizedStringKey, _ tool: InspectorTool) -> some View {
        let on = shown == tool
        return Button {
            // Chosen here it is About itself, not what was asked for last.
            if tool == .about, !on { host.aboutAsked = AboutAsked() }
            host.inspectorTool = tool
        } label: {
            Text(title).font(.subheadline).lineLimit(1).foregroundStyle(on ? .primary : Ink.secondary)
                .padding(.horizontal, 11).frame(minHeight: 30)
                .background(on ? Ink.focus : .clear, in: .rect(cornerRadius: 8))
                // A finger has the whole height of their line.
                .frame(minHeight: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
        .accessibilityIdentifier("panel-" + tool.rawValue)
    }
}

/// Changes, the pull request or About in the column, with a stack of its own:
/// what their rows open stays there, beside the work.
private struct ColumnStack<Page: View>: View {
    private let page: Page
    @State private var open: ColumnPages

    /// `open`: the pages that stand over it as it comes into sight.
    init(open pages: [WorkRoute] = [], @ViewBuilder page: () -> Page) {
        self.page = page()
        _open = State(initialValue: ColumnPages(pages))
    }

    var body: some View {
        NavigationStack(path: $open.pages) { page.opensWorkPages() }.environment(\.columnPages, open)
    }
}
