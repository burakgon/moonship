import MoonshipBridge
import SwiftUI

struct MainArea: View {
    @Bindable var host: Computer
    let titleAtLeadingEdge: Bool
    var desktop = false
    /// In a wide window's card, beside the panel.
    var wide = false
    var panel: Binding<Bool> = .constant(false)
    private var immersive: Bool { host.immersive }
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.scenePhase) private var phase
    /// Where the bars' items stand in a column at the side, as on a Duo.
    @Environment(\.toolbarVerticalEdge) private var barEdge
    @Environment(\.horizontalSizeClass) private var widthClass
    /// The software keyboard is up; a hardware keyboard's bar is not.
    @State private var keyboardShown = false
    /// What the bar took for the keyboard when the switch asked its question:
    /// the question stands at the switch, which stays where it was meanwhile.
    @State private var keyboardHeld: Bool?
    private var keyboardUp: Bool { keyboardHeld ?? keyboardShown }
    /// What the system keeps free under the work: the home bar's room, or the keyboard.
    @State private var below: CGFloat = 0
    /// The project's actions of the workspace in front, for "…".
    @State private var work = WorkspaceWork()
    /// New Tab's sheet, where a start can be asked first.
    @State private var choosing = false
    @State private var afterChoosing: (() -> Void)?

    /// The bar's items stand in a column at the side of the screen.
    private var column: Bool { barEdge != nil }
    /// A Duo's cover: the column holds the clock too, and the screen's first
    /// row is left empty; the tabs stand in it (0.33).
    private var firstRow: Bool { column && widthClass == .compact }
    /// Opening a Duo moves the session from the cover's stack into the split
    /// view's second column, whose bar shows a foot only once one is added
    /// there: the foot leaves as the screen widens and comes back after.
    @State private var footAway = false
    /// The first row is the work's own: in full screen, and with no tab to name.
    private var firstRowRests: Bool { immersive || host.selectedTerminal == nil }
    /// Someone types in the work: the keyboard is up for it, not for a
    /// question over it.
    private var typing: Bool { keyboardUp && fleet.panel == nil }
    /// The places go while the session stands alone on a narrow screen, and
    /// while a pane fills the whole screen.
    private var placesHidden: Bool {
        immersive || widthClass == .compact && fleet.compactColumn == .detail
    }
    /// The bar with the tabs. The second column of an opened Duo keeps what
    /// it was last told while it was in sight, full screen or not: once it
    /// has the session it is told anew, with a word that differs.
    private var topBar: Visibility {
        immersive ? (footAway ? .automatic : .hidden) : (footAway ? .visible : .automatic)
    }
    /// Another tab than the one in front waits for the person.
    private var othersWait: Bool {
        fleet.waitingAgents.contains { !($0.0 === host && $0.1 == host.selected) }
    }

    /// Changes: the column beside the card on a wide screen, else a page
    /// over the session.
    private func openChanges() {
        guard let terminal = host.selectedTerminal else { return }
        if wide, fleet.pagesInColumn {
            // Changes opens the column, and closes it where it shows Changes (0.31).
            if panel.wrappedValue && host.inspectorTool == .changes {
                panel.wrappedValue = false
            } else {
                host.inspectorTool = .changes
                panel.wrappedValue = true
            }
        } else {
            fleet.open(.changes, of: terminal.id, on: host)
        }
    }

    /// More than one pane is in sight.
    private var several: Bool { host.activeDocument == nil && (host.group?.ids.count ?? 0) > 1 }

    /// The room under the work's foot.
    private var footRoom: CGFloat {
        immersive && below < 50 ? edge : Measure.foot(below: below, column: fleet.sideBar)
    }

    /// In full screen the page itself reaches the screen's edge, and its
    /// corners are round: what it shows keeps as far from it as a foot does.
    private var edge: CGFloat { fleet.sideBar ? 24 : 21 }

    var body: some View {
        VStack(spacing: 0) {
            VStack(spacing: 0) {
                if let document = host.activeDocument, let terminal = host.selectedTerminal {
                    ProjectEditor(terminal: terminal, host: host, draft: document, inTab: true) {
                        terminal.files.discarded(document)
                        host.closeDocument(document, in: terminal)
                    }
                    .id(document.id)
                } else if let node = host.group, let terminal = host.selectedTerminal {
                    Workspace(node: node, host: host)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                    if let message = terminal.clipboard {
                        HStack {
                            Image(systemName: "doc.on.clipboard")
                            Text("Copy text from computer?").font(.subheadline)
                            Spacer()
                            Button("Copy") {
                                UIPasteboard.general.string = message
                                terminal.clipboard = nil
                            }
                            Button("Dismiss", systemImage: "xmark") { terminal.clipboard = nil }
                                .labelStyle(.iconOnly).buttonStyle(IconAction())
                        }
                        .padding(12).background(.bar)
                    }
                } else {
                    ComputerState(host: host)
                }
            }
            // A tab that closes says so at the foot of the work, over the keys;
            // over a chat at its top, where it covers neither field nor card.
            .overlay(alignment: host.selectedTerminal?.showsChatView == true ? .top : .bottom) { closing }
            .overlay {
                if immersive, let terminal = host.selectedTerminal {
                    ExitTerminalFullScreen(host: host, terminal: terminal)
                }
            }
            // A narrow screen keeps its clock's room at the top by itself.
            .padding(.top, immersive && widthClass == .regular ? edge : 0)
            .padding(.bottom, immersive && host.selectedTerminal.map { !$0.hasFoot && !$0.isFinding } == true ? edge : 0)
            if host.activeDocument == nil, host.group != nil, let terminal = host.selectedTerminal {
                let circle = !column && FormSwitch(host: host, terminal: terminal) != nil
                Group {
                    if terminal.isFinding {
                        // Find stands where the keys or the field were.
                        FindBar(terminal: terminal).id(terminal.id)
                    } else if terminal.hasFoot {
                        InputBar(
                            host: host, terminal: terminal, circle: circle && !immersive,
                            // The column of a Duo's cover holds it while the keyboard is down.
                            keyboardKey: !firstRow || typing
                        )
                        .id(ObjectIdentifier(terminal))
                    } else if circle && !terminal.showsChatView && !immersive {
                        // No keys now: the switch alone at the foot.
                        FormCircle(host: host, terminal: terminal).frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
                .padding(.horizontal, Measure.edge)
                // A short screen keeps no room over the row while someone
                // types: one more line of the Terminal is worth more. Several
                // panes have an edge of their own, which touches no key.
                .padding(.top, typing && fleet.short && !several ? 0 : 6)
                .padding(.bottom, footRoom)
            }
        }
        // On a Duo's cover the tabs stand in the screen's first row, and
        // leave it while the keyboard is up.
        .firstRowStrip(firstRow, rests: firstRowRests, showsStrip: !typing) { TabStrip(host: host) }
        .onGeometryChange(for: CGFloat.self) {
            $0.safeAreaInsets.bottom
        } action: {
            below = $0
        }
        .fullScreenSurface(immersive)
        // Several panes stand on one ground with the tabs over them.
        .background(several ? theme.backdrop : Color(rgb: theme.background))
        .modifier(SessionName(host: host, tabsInBar: !firstRow && !immersive))
        .toolbarBackground(.hidden, for: .navigationBar)
        .tint(.primary)
        // A pane zoomed to the whole screen hides every bar, its foot's too,
        // and the places as the session in front of a narrow window does.
        .toolbar(topBar, for: .navigationBar)
        .toolbar(immersive ? .hidden : .automatic, for: .bottomBar)
        .toolbarVisibility(placesHidden ? .hidden : .automatic, for: .tabBar)
        .toolbar { bar }
        .modifier(SessionQuestions(host: host, work: work))
        .sheet(isPresented: $choosing) {
            NewTabSheet(host: host, popover: nil) { next in
                afterChoosing = next
                choosing = false
            }
            .onDisappear {
                // What was chosen opens once the sheet is away.
                let next = afterChoosing
                afterChoosing = nil
                next?()
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillChangeFrameNotification)) { note in
            guard let end = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
            let screen = (note.object as? UIScreen)?.bounds.height ?? end.maxY
            // A hardware keyboard leaves only its bar of shortcuts.
            keyboardShown = end.minY < screen - 1 && end.height > 150
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in
            keyboardShown = false
        }
        .onChange(of: fleet.formQuestion?.computer == host.id) { _, asked in
            keyboardHeld = asked ? keyboardShown : nil
        }
        // A Duo opened: the column's foot is added anew in the second column.
        .onChange(of: widthClass) { old, new in
            if column, old == .compact, new == .regular { footAway = true }
        }
        .task(id: footAway) {
            guard footAway else { return }
            try? await Task.sleep(for: .milliseconds(350))
            footAway = false
        }
        // A project's actions, read as its workspace comes in front and again
        // once the computer is reached anew.
        .task(id: WorkReading(folder: host.selectedTerminal?.workspaceFolder ?? "", online: host.canInteract)) {
            guard let folder = host.selectedTerminal?.workspaceFolder else { return }
            await work.read(host, folder: folder)
        }
        .task(id: ShipWatch(host: host, terminal: host.selected)) {
            guard let item = host.projects.row(for: host.selected)?.workspace else { return }
            try? await Task.sleep(for: .milliseconds(400))
            // While the person looks at it, GitHub is asked too (contract).
            if !Task.isCancelled { host.projects.ship(item, on: host, refresh: true) }
        }
    }

    /// The line that says which tab closes, with Undo, while the session is in sight.
    @ViewBuilder private var closing: some View {
        if phase == .active, !fleet.locked, let close = fleet.pendingClose, close.host === host, fleet.closesInSession {
            CloseNotice(ticket: close).id(close.id).padding(.horizontal, Measure.edge).padding(.vertical, Measure.gap)
        }
    }

    /// The session's bar (0.33). The tabs in its row, or in the screen's
    /// first row on a Duo's cover; "+" and "…" at its end. Where a column at
    /// the side holds the items, the switch and Next Waiting stand at its foot.
    @ToolbarContentBuilder private var bar: some ToolbarContent {
        if let terminal = host.selectedTerminal, !immersive {
            if !firstRow {
                // Beside back on an iPhone; level with the list's head beside it.
                ToolbarItem(placement: .principal) { TabStrip(host: host) }
                    .axisBehavior(.horizontalOnly)
            }
            if firstRow && typing && FormSwitch(host: host, terminal: terminal) != nil {
                // The keyboard covers the column's foot: the switch stays above it.
                ToolbarItem(placement: .topBarPinnedTrailing) { FormKey(host: host, terminal: terminal) }
            }
            ToolbarItem(placement: .topBarTrailing) {
                NewTabMenu(host: host) {
                    terminal.keyboard = false
                    choosing = true
                }
            }
            ToolbarOverflowMenu {
                SessionMenu(host: host, terminal: terminal, work: work, changes: openChanges).equatable()
            }
            if column && !(firstRow && typing) && !footAway {
                // Only on the cover: the inner screen's column holds the
                // places too, and the list beside the session shows who waits.
                if firstRow && fleet.sideBar && othersWait {
                    ToolbarItem(placement: .bottomBar) { NextWaiting(large: type.isAccessibilitySize) }
                    ToolbarSpacer(.fixed, placement: .bottomBar)
                }
                if FormSwitch(host: host, terminal: terminal) != nil {
                    ToolbarItemGroup(placement: .bottomBar) {
                        FormToggle(host: host, terminal: terminal, side: .chat)
                        FormToggle(host: host, terminal: terminal, side: .terminal)
                    }
                }
                // Not over a file, which is typed in by a tap on its text.
                if firstRow && host.activeDocument == nil {
                    ToolbarSpacer(.fixed, placement: .bottomBar)
                    ToolbarItem(placement: .bottomBar) { keyboardKey(terminal) }
                }
            }
        }
    }

    /// The keyboard, from the foot of a Duo cover's column: the terminal's,
    /// or the field in use, the chat's or Find's.
    private func keyboardKey(_ terminal: Terminal) -> some View {
        let field = terminal.showsChatView || terminal.isFinding
        return Button("Keyboard", systemImage: "keyboard") {
            if field {
                NotificationCenter.default.post(name: .raiseChatField, object: terminal)
            } else {
                terminal.toggleKeyboard()
            }
        }
        .accessibilityIdentifier(field ? "bar-keyboard" : "keyboard")
    }
}

/// What the session asks over itself: a change of form while the agent
/// works, and whether a project's action may run by itself.
private struct SessionQuestions: ViewModifier {
    let host: Computer
    let work: WorkspaceWork

    func body(content: Content) -> some View {
        content
            .modifier(FormQuestionDialog(host: host))
            .modifier(ActionQuestion(host: host, folder: host.selectedTerminal?.workspaceFolder ?? "", work: work))
    }
}

/// Next Waiting (0.33): to the next tab that waits for the person, with how
/// many wait. Only where a column holds the bar's items.
private struct NextWaiting: View {
    /// The text is of an accessibility size: the system's badge would grow
    /// over the sign. Read outside the bar, whose items are of the usual sizes.
    let large: Bool
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let count = fleet.waitingAgents.count
        Button("Next waiting agent", systemImage: "forward") { fleet.nextWaitingAgent() }
            .badge(large ? 0 : count)
            .accessibilityValue(large ? Text(count, format: .number) : Text(verbatim: ""))
            .accessibilityIdentifier("next-waiting")
    }
}

/// The session's name for the menu that a page over it opens from its way
/// back: the tab in front, as the strip names it. Nothing shows it here: in
/// the bar the tabs stand in the title's place.
private struct SessionName: ViewModifier {
    let host: Computer
    /// On a Duo's cover they do not, and the way back there has no menu.
    let tabsInBar: Bool

    private var name: String {
        guard tabsInBar, let terminal = host.selectedTerminal else { return "" }
        return TabNames.title(terminal.facts.displayName, folder: terminal.workspaceFolder)
    }

    func body(content: Content) -> some View {
        content.navigationTitle(Text(verbatim: name)).navigationBarTitleDisplayMode(.inline)
    }
}

/// Read again what comes next when the workspace or its agents change.
struct ShipWatch: Equatable {
    let workspace: Data?
    let connection: UUID
    let states: [String]

    @MainActor init(host: Computer, terminal: TerminalID?) {
        let row = host.projects.row(for: terminal)
        workspace = row?.workspace?.id.key
        connection = host.connectionID
        states = row?.terminals.map { host.facts[$0]?.attentionStatus ?? "" } ?? []
    }
}

/// The session's "…" (0.33), one system menu: the workspace's three places,
/// its issues, what the tab in front has, then renaming and closing it.
/// Kept apart from changes around it, as `PaneOptions` is: an open submenu
/// closes when its menu is built anew.
struct SessionMenu: View, Equatable {
    let host: Computer
    let terminal: Terminal
    let work: WorkspaceWork
    let changes: () -> Void
    @Environment(Fleet.self) private var fleet

    nonisolated static func == (a: Self, b: Self) -> Bool {
        a.host === b.host && a.terminal === b.terminal && a.work === b.work
    }

    var body: some View {
        let item = host.projects.row(for: terminal.id)?.workspace
        let pull = item.flatMap { host.projects.ships[$0.id.key]?.pr }
        ControlGroup {
            Button("Changes", systemImage: "plusminus", action: changes)
                .accessibilityIdentifier("workspace-changes")
            Button("Files", systemImage: "folder") { fleet.openFiles(of: terminal.id, on: host) }
                .accessibilityIdentifier("workspace-files")
            if pull != nil, host.readsPulls {
                Button("Pull Request", systemImage: "arrow.triangle.pull") {
                    fleet.open(.pull, of: terminal.id, on: host)
                }
                    .accessibilityIdentifier("workspace-pull")
            }
        }
        if let root = item?.root, host.doesWork {
            Section {
                Button("Issues", systemImage: "smallcircle.filled.circle") { fleet.openIssues(of: root, on: host) }
                    .accessibilityIdentifier("workspace-issues")
            }
        }
        Section {
            Button("Find", systemImage: "magnifyingglass") {
                fleet.select(host, terminal.id)
                terminal.isFinding = true
            }
            if terminal.showsChatView {
                let feed = terminal.chatFeed()
                // The chat's own actions, then the project's.
                Menu {
                    ChatMenuItems(host: host, terminal: terminal, feed: feed, about: false)
                    ProjectActionItems(host: host, terminal: terminal, work: work)
                } label: {
                    Label("Actions", systemImage: "bolt")
                }
                .accessibilityIdentifier("workspace-actions")
                Button("About", systemImage: "info.circle") { feed.sheet = .about }
                    .accessibilityIdentifier("chat-menu-about")
            } else {
                Button("Browser", systemImage: "globe") { fleet.panel = .browser(host.id) }
                Button("Screens", systemImage: "rectangle.on.rectangle") { fleet.panel = .live(host.id, nil) }
                Button("Full screen", systemImage: "arrow.up.left.and.arrow.down.right") {
                    host.toggleFullScreen(terminal.id)
                }
                if work.offers(host) {
                    Menu {
                        ProjectActionItems(host: host, terminal: terminal, work: work)
                    } label: {
                        Label("Actions", systemImage: "bolt")
                    }
                    .accessibilityIdentifier("workspace-actions")
                }
            }
        }
        Section {
            Button("Rename tab…", systemImage: "pencil") { fleet.panel = .rename(host.id, terminal.id) }
            Button("Close tab", systemImage: "xmark", role: .destructive) { fleet.closeTab(host, id: terminal.id) }
        }
    }
}

private struct WorkReading: Equatable {
    let folder: String
    let online: Bool
}

struct ComputerState: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    var body: some View {
        ZStack {
            Horizon()
            ScrollView {
                VStack(spacing: 14) {
                    MoonMark().frame(width: 116)
                    Text(verbatim: host.profile.name).font(.title2.weight(.bold))
                        .multilineTextAlignment(.center).lineLimit(2)
                    HStack(spacing: 5) {
                        StatusDot(color: host.statusColor)
                        Text(host.statusLabel).foregroundStyle(theme.muted)
                    }.font(.subheadline)
                    switch host.state {
                    case .verify(let key):
                        Verification(host: host, key: key)
                    case .dialing: ProgressView()
                    case .online:
                        if let catalog = host.projects.catalog, !fleet.expanded || fleet.visibility == .detailOnly {
                            // The list and its button are out of sight here.
                            Button("New workspace", systemImage: "plus") {
                                fleet.panel = .newWorkspace(host.id, host.projects.start())
                            }
                            .prominentAction()
                            .accessibilityIdentifier("first-workspace")
                            Button("New terminal", systemImage: "terminal") { host.openDefault() }
                                .buttonStyle(.glass)
                                .accessibilityIdentifier("first-terminal")
                            if !catalog.workspaces.isEmpty {
                                Button("Projects", systemImage: "folder") {
                                    if fleet.expanded {
                                        fleet.visibility = .all
                                    } else {
                                        fleet.compactColumn = .sidebar
                                    }
                                }
                                .accessibilityIdentifier("empty-projects")
                                .accessibilityValue(Text(verbatim: host.profile.name))
                            }
                        } else {
                            Button("New terminal", systemImage: "terminal") { host.openDefault() }
                                .prominentAction()
                                .accessibilityIdentifier("first-terminal")
                        }
                        if host.profile.mode == .moonship {
                            Button("Restore saved layout") { host.perform(.restore) }
                        } else {
                            Button("Sessions and tabs") { fleet.panel = .sessions(host.id, nil, nil) }
                        }
                    case .login:
                        Button("Sign in with SSH") { fleet.panel = .login(host.id) }.prominentAction()
                    case .replaced:
                        Text("The computer restarted. Select its new terminals before typing.").foregroundStyle(
                            theme.muted)
                        Button("Review new terminals") { host.resumeNewKeeper() }.prominentAction()
                    case .idle, .suspended, .stopped:
                        if case .stopped(let error) = host.state {
                            Text(verbatim: error).font(.footnote).foregroundStyle(theme.muted).textSelection(.enabled)
                        }
                        Button("Connect") { fleet.connect(host) }.prominentAction()
                        Button("Edit computer") { fleet.panel = .computer(host.id) }
                    }
                }
                .controlSize(.large).multilineTextAlignment(.center).padding(28)
                .frame(maxWidth: 386).frame(maxWidth: .infinity)
            }.defaultScrollAnchor(.center, for: .alignment).scrollBounceBehavior(.basedOnSize)
        }
    }
}

struct PaneGroup: View {
    @Environment(Preferences.self) private var preferences
    let node: Pane
    let host: Computer
    let multiple: Bool
    @Environment(\.theme) private var theme

    var body: some View {
        switch node {
        case .terminal(let id):
            if let terminal = host.terminals[id] {
                PaneView(terminal: terminal, host: host, multiple: multiple)
                    // A single slot keeps the input responder through
                    // pane changes, including a page turn with the keyboard up.
                    .id(multiple ? id : nil)
            }
        case .split(let horizontal, let parts, let weights):
            GeometryReader { geometry in
                let size = geometry.size
                let length = horizontal ? size.width : size.height
                let division = DisplayDivision.active(in: geometry, minimum: PaneFrames.minimum)
                if let compact = CompactPanes(node, in: size, division: division, advance: preferences.type.cellAdvance)
                {
                    CompactPaneGroup(plan: compact, host: host)
                } else {
                    let layout = PaneFrames(
                        horizontal: horizontal, weights: weights, in: size,
                        division: division,
                        advance: preferences.type.cellAdvance)
                    ZStack(alignment: .topLeading) {
                        ForEach(parts.indices, id: \.self) { i in
                            let rect = layout.frames[i]
                            PaneGroup(node: parts[i], host: host, multiple: true)
                                .frame(width: rect.width, height: rect.height)
                                .offset(x: rect.minX, y: rect.minY)
                            if i < layout.handles.count, let id = parts[i].ids.last {
                                let edge = layout.handles[i]
                                SplitHandle(
                                    horizontal: horizontal, host: host, id: id,
                                    share: edge / max(1, length), length: length
                                )
                                .frame(width: horizontal ? 24 : size.width, height: horizontal ? size.height : 24)
                                .offset(x: horizontal ? edge - 12 : 0, y: horizontal ? 0 : edge - 12)
                                .zIndex(1)
                            }
                        }
                    }
                    .frame(width: size.width, height: size.height, alignment: .topLeading)
                    .background(theme.backdrop)
                }
            }
        }
    }
}

/// A drag can start on the narrow divider while the second finger rests
/// on a neighboring grid. The pan sees one touch in its own view, so check
/// the event as well before moving or committing a desktop divider.
struct DividerDrag: UIGestureRecognizerRepresentable {
    let horizontal: Bool
    @Binding var movement: CGFloat
    let commit: (CGFloat) -> Void

    final class Pan: UIPanGestureRecognizer {
        override func canPrevent(_ other: UIGestureRecognizer) -> Bool {
            !(other is UIPinchGestureRecognizer) && super.canPrevent(other)
        }

        private func owns(_ event: UIEvent) -> Bool {
            guard let touches = event.allTouches, touches.count > 1 else { return true }
            state = state == .possible ? .failed : .cancelled
            return false
        }

        override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
            if owns(event) { super.touchesBegan(touches, with: event) }
        }
        override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
            if owns(event) { super.touchesMoved(touches, with: event) }
        }
        override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
            if owns(event) { super.touchesEnded(touches, with: event) }
        }
    }

    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
        let pan = Pan()
        pan.maximumNumberOfTouches = 1
        return pan
    }

    func handleUIGestureRecognizerAction(_ pan: UIPanGestureRecognizer, context: Context) {
        let delta = pan.translation(in: pan.view?.window)
        let distance = horizontal ? delta.x : delta.y
        switch pan.state {
        case .began, .changed: movement = distance
        case .ended:
            movement = 0
            if abs(distance) >= 3 { commit(distance) }
        default: movement = 0
        }
    }
}

struct SplitHandle: View {
    let horizontal: Bool
    let host: Computer
    let id: TerminalID
    let share: Double
    let length: CGFloat
    @State private var movement = CGFloat.zero
    @Environment(\.theme) private var theme

    var body: some View {
        ZStack {
            Color.clear
            Capsule().fill(movement == 0 ? theme.muted.opacity(0.7) : theme.tint)
                .frame(width: horizontal ? 3 : 36, height: horizontal ? 36 : 3)
                .offset(x: horizontal ? movement : 0, y: horizontal ? 0 : movement)
        }
        .contentShape(.rect)
        .gesture(
            DividerDrag(horizontal: horizontal, movement: $movement) { delta in
                divide(at: share + delta / max(1, length))
            }
        )
        .onDisappear { movement = 0 }
        .onTapGesture(count: 2) { host.perform(.balance(id)) }
        .accessibilityElement().accessibilityLabel("Resize split")
        .accessibilityAdjustableAction { direction in divide(at: share + (direction == .increment ? 0.05 : -0.05)) }
    }

    private func divide(at ratio: Double) {
        host.perform(.divide(id, horizontal ? .right : .down, UInt32(max(0.05, min(0.95, ratio)) * 1_000_000)))
    }
}

struct PaneView: View {
    private struct Measured: Equatable {
        let identity: ObjectIdentifier
        let frame: CGRect
    }
    let terminal: Terminal
    let host: Computer
    let multiple: Bool
    @State private var webLink: WebInvitation?
    @Environment(Fleet.self) private var fleet
    @Environment(Preferences.self) private var preferences
    @Environment(\.theme) private var theme
    var active: Bool { host.selected == terminal.id }

    var body: some View {
        VStack(spacing: 0) {
            if multiple {
                head
            }
            if terminal.raw, host.online, let message = terminal.shellIssue {
                HStack {
                    Text(verbatim: message).font(.caption).foregroundStyle(theme.muted)
                    Spacer()
                    if host.shells.targets[terminal.id]?.program == nil {
                        Button("New shell") { host.startShell(terminal.id, create: true) }
                    } else {
                        Button("Attach") { host.startShell(terminal.id, create: false) }
                    }
                }.font(.subheadline).padding(.horizontal, 12).frame(minHeight: 44).background(.bar)
            }
            // While it is searched, a chat shows its terminal, where the matches light up.
            if terminal.showsChatView && !terminal.isFinding {
                ChatView(host: host, terminal: terminal, feed: terminal.chatFeed(), alone: !multiple)
                    .id(ObjectIdentifier(terminal))
            } else if terminal.showingChat && terminal.chatID == nil {
                ConversationTab(host: host, terminal: terminal)
                    .id(ObjectIdentifier(terminal))
            } else {
                grid
            }
        }
        .background(theme.sheet)
        .modifier(PaneDestination(terminal: terminal, host: host))
        .webDestinations($webLink)
        .clipShape(PaneEdge(corner: multiple ? 16 : 0, open: !multiple))
        .onGeometryChange(for: Measured.self) {
            Measured(identity: ObjectIdentifier(terminal), frame: $0.frame(in: .global))
        } action: {
            terminal.outerFrame = $0.frame
        }
        .onChange(of: ObjectIdentifier(terminal)) {
            webLink = nil
        }
        // The pane in front has the ring; the others an edge, for on black
        // their ground and the one between them are the same.
        .overlay {
            if multiple {
                RoundedRectangle(cornerRadius: 16)
                    .strokeBorder(
                        active ? AnyShapeStyle(theme.tint.opacity(0.65)) : AnyShapeStyle(Plane.line),
                        lineWidth: active ? 1.3 : 0.7
                    )
                    .allowsHitTesting(false)
            }
        }
    }

    /// The head of one of several panes, as slim as the strip of tabs: the
    /// tab's own sign and name, Full Screen, and the tab's menu.
    private var head: some View {
        HStack(spacing: 0) {
            Button {
                host.select(terminal.id)
            } label: {
                HStack(spacing: 6) {
                    host.sign(of: terminal)
                    Text(verbatim: TabNames.title(terminal.facts.displayName, folder: terminal.workspaceFolder))
                        .font(.footnote.weight(active ? .semibold : .regular)).lineLimit(1)
                }
                .foregroundStyle(active ? .primary : .secondary)
                .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(active ? .isSelected : [])
            .draggablePane(terminal.id, on: host)
            PaneFullScreenButton(terminal: terminal, host: host).buttonStyle(PaneHeadAction())
            PaneOptions(terminal: terminal, host: host).equatable()
        }
        .font(.footnote).foregroundStyle(.secondary)
        .padding(.leading, 12).padding(.trailing, 2)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    private var grid: some View {
        ZStack(alignment: .bottom) {
            TerminalCanvas(
                terminal: terminal, active: active, type: preferences.type,
                openURL: { url in
                    webLink = WebInvitation(url, host: host, terminal: terminal)
                }, activate: { host.select(terminal.id) },
                paste: { terminal.paste($0, source: .clipboard) }
            )
            .accessibilityIdentifier("terminal-canvas-\(terminal.id)")
            .onGeometryChange(for: Measured.self) {
                Measured(identity: ObjectIdentifier(terminal), frame: $0.frame(in: .global))
            } action: {
                terminal.paneFrame = $0.frame
            }
            WorkControls(terminal: terminal, full: host.fullScreen)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// A sign at the head of a pane: a whole target wide, as tall as the head.
struct PaneHeadAction: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.frame(width: 40, height: 36).contentShape(.rect)
            .opacity(configuration.isPressed ? 0.5 : 1)
    }
}

/// What a pane is cut to: beside another one its rounded rectangle; alone its
/// sides and top only (`open`), for its foot stands in the room the system
/// keeps at the screen's edge, and the foot's glass throws a shadow there.
struct PaneEdge: Shape {
    var corner: CGFloat = 0
    let open: Bool

    func path(in rect: CGRect) -> Path {
        open
            ? Path(CGRect(x: rect.minX, y: rect.minY, width: rect.width, height: rect.height + 60))
            : Path(roundedRect: rect, cornerRadius: corner)
    }
}

/// Find in the terminal, at its foot where the keys were: the words and
/// which match of how many, Previous and Next, and Done. The matches light
/// up in the terminal; a chat shows its terminal while it is searched.
struct FindBar: View {
    @Bindable var terminal: Terminal
    @FocusState private var focused: Bool
    var body: some View {
        HStack(spacing: Measure.gap) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField("Find", text: $terminal.query)
                    .literalInput().focused($focused).onSubmit { terminal.find() }
                    .accessibilityIdentifier("find-field")
                if !terminal.query.isEmpty {
                    Text(verbatim: terminal.match.map { "\($0.index)/\($0.total)" } ?? "0/0")
                        .monospacedDigit().font(.subheadline).foregroundStyle(.secondary)
                }
            }
            .padding(.horizontal, Measure.inset).frame(height: Measure.target)
            .glassEffect(.regular, in: .capsule)
            HStack(spacing: 0) {
                Button {
                    terminal.find()
                } label: {
                    Image(systemName: "chevron.up").frame(width: 40, height: Measure.target).contentShape(.rect)
                }
                .accessibilityLabel("Previous")
                Button {
                    terminal.find(backwards: false)
                } label: {
                    Image(systemName: "chevron.down").frame(width: 40, height: Measure.target).contentShape(.rect)
                }
                .accessibilityLabel("Next")
            }
            .buttonStyle(.plain).font(.body.weight(.medium)).padding(.horizontal, 4)
            .glassEffect(.regular.interactive(), in: .capsule)
            GlassCircle("Done", systemImage: "xmark") { terminal.endFind() }
                .accessibilityIdentifier("find-done")
        }
        // One row of glass of one height, as the keys' own.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .onChange(of: terminal.query) { _, _ in terminal.find(fresh: true) }
        .onAppear { focused = true }
        // The Keyboard key of a Duo's cover: Find's field takes the keyboard.
        .onReceive(NotificationCenter.default.publisher(for: .raiseChatField)) { note in
            if (note.object as? Terminal) === terminal { focused = true }
        }
    }
}
