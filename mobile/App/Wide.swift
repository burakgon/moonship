import MoonshipBridge
import SwiftUI

/// A wide screen: the tabs and the terminal in one card, and the panel
/// Changes | Files beside it, which can be put away.
struct WideWorkspace: View {
    @Bindable var host: Computer
    /// The halves of an open foldable: no panel across the hinge.
    let book: Bool
    /// The width of the fold the card must start after.
    var fold: CGFloat = 0
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @AppStorage("wide-panel") private var panel = true
    @Environment(Preferences.self) private var preferences
    @State private var width: CGFloat = 0

    /// The column stands beside the work wherever the work keeps a chat's
    /// measure or sixty columns of a terminal (0.31: the inner screen of a
    /// folding phone too); never across a hinge.
    private var room: Bool { !book && width - 336 >= min(380, 60 * preferences.type.cellAdvance + 32) }

    var body: some View {
        // The form has the work's whole width on an inner screen: the work
        // waits under it, kept as it was.
        let formWhole = fleet.taskDraft.open && !book && width < 1000
        HStack(spacing: formWhole ? 0 : 8) {
            MainArea(host: host, titleAtLeadingEdge: false, wide: room, panel: $panel)
                .clipShape(.rect(cornerRadius: 12))
                .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(Ink.edge.opacity(0.6)) }
                .frame(maxWidth: formWhole ? 0 : .infinity).opacity(formWhole ? 0 : 1)
                // Under the form, out of reach of a touch too.
                .accessibilityHidden(formWhole).allowsHitTesting(!formWhole)
            if fleet.taskDraft.open && !book {
                // A task's form in the third column, as drawn (0.31).
                // The inner screen of a folding phone gives the form the work's
                // whole width, in two columns; a larger screen keeps the work beside it.
                TaskFormSheet()
                    .frame(width: width < 1000 ? max(320, width - 16) : min(420, max(320, width * 0.4)))
                    .clipShape(.rect(cornerRadius: 12))
                    .transition(.move(edge: .trailing))
            } else if !book, case .newWorkspace(let id, let item)? = fleet.panel,
                let computer = fleet.computers.first(where: { $0.id == id })
            {
                // New Workspace beside the work, as drawn (0.31).
                NavigationStack { NewWorkspaceSheet(host: computer, workspace: item) }
                    .frame(width: min(420, max(320, width * 0.4)))
                    .background(theme.raisedSheet, in: .rect(cornerRadius: 12))
                    .clipShape(.rect(cornerRadius: 12))
                    .transition(.move(edge: .trailing))
            } else if panel && room, let terminal = host.selectedTerminal, host.profile.mode == .moonship {
                WidePanel(host: host, terminal: terminal)
                    .frame(width: min(360, max(300, width * 0.36)))
                    .transition(.move(edge: .trailing))
            }
        }
        .onGeometryChange(for: CGFloat.self) {
            $0.size.width
        } action: {
            width = $0
        }
        .padding(.leading, 8 + fold).padding(.trailing, 8).padding(.vertical, 8)
        .background(theme.backdrop)
        .animation(.snappy, value: panel)
        .animation(.snappy, value: fleet.taskDraft.open)
        .onAppear { fleet.formInColumn = !book }
        .onChange(of: book) { _, book in fleet.formInColumn = !book }
        .onChange(of: room && host.profile.mode == .moonship, initial: true) { _, column in
            fleet.pagesInColumn = column
        }
        .onDisappear {
            fleet.formInColumn = false
            fleet.pagesInColumn = false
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
                    if let pull = ship?.pr, host.readsPulls { segment("Pull Request #\(pull.number)", .pull) }
                    if terminal.showsChatView { segment("About", .about) }
                    segment("Files", .files)
                }
                .padding(.horizontal, 2)
            }
            .scrollIndicators(.hidden)
            .frame(height: 44)
            switch shown {
            case .changes: ColumnStack { ChangesView(host: host, terminal: terminal) }.id(terminal.id)
            case .pull: ColumnStack { PullRequestPage(host: host, terminal: terminal) }.id(terminal.id)
            case .about: WideAbout(host: host, terminal: terminal).id(terminal.id)
            case .files: ProjectPicker(host: host, terminal: terminal, inInspector: true).id(terminal.id)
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
            host.inspectorTool = tool
        } label: {
            Text(title).font(.subheadline).lineLimit(1).foregroundStyle(on ? .primary : Ink.secondary)
                .padding(.horizontal, 11).frame(height: 30)
                .background(on ? Ink.focus : .clear, in: .rect(cornerRadius: 8))
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
        .accessibilityIdentifier("panel-" + tool.rawValue)
    }
}

/// Changes or the pull request in the column, with a stack of its own: what
/// their rows open stays there, beside the work.
private struct ColumnStack<Page: View>: View {
    @ViewBuilder let page: Page
    @State private var open = ColumnPages()

    var body: some View {
        NavigationStack(path: $open.pages) { page.opensWorkPages() }.environment(\.columnPages, open)
    }
}

/// About in the column: the chat's panels the agent offers, one at a time.
private struct WideAbout: View {
    let host: Computer
    let terminal: Terminal
    @State private var chosen: ChatPanel?

    var body: some View {
        let feed = terminal.chatFeed()
        let offered = ChatPanel.offered(feed).filter { $0 != .todos }
        let panel = chosen.flatMap { offered.contains($0) ? $0 : nil } ?? offered.first
        VStack(spacing: 0) {
            if offered.count > 1 {
                Picker("Panel", selection: Binding(get: { panel }, set: { chosen = $0 })) {
                    ForEach(offered) { Text($0.title).tag(Optional($0)) }
                }
                .pickerStyle(.segmented).padding(.horizontal, 8).padding(.bottom, 6)
            }
            if let panel {
                ChatPanelLook(host: host, terminal: terminal, feed: feed, panel: panel).id(panel)
            } else {
                ContentUnavailableView(
                    "Nothing to show", systemImage: "info.circle",
                    description: Text("\(feed.agentName) tells nothing of itself here."))
            }
        }
    }
}
