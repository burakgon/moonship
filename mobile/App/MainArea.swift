import MoonshipBridge
import SwiftUI

struct MainArea: View {
    @Bindable var host: Computer
    let titleAtLeadingEdge: Bool
    var desktop = false
    /// In a wide window's card, beside the panel.
    var wide = false
    var panel: Binding<Bool> = .constant(false)
    private var immersive: Bool { host.fullScreen && host.selectedTerminal != nil }
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.horizontalSizeClass) private var size

    /// A measuring session's other way: the line in the navigation bar.

    /// Changes: the panel beside the card on a wide screen, else a sheet.
    private func openChanges() {
        guard let terminal = host.selectedTerminal else { return }
        if wide {
            // "Changes 3" opens the column, and closes it where it shows Changes (0.31).
            if panel.wrappedValue && host.inspectorTool == .changes {
                panel.wrappedValue = false
            } else {
                host.inspectorTool = .changes
                panel.wrappedValue = true
            }
        } else {
            fleet.panel = .changes(host.id, terminal.id)
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            if !desktop && !immersive && host.selectedTerminal != nil {
                // A short screen has no heading over the tabs: the line of
                // tabs is the top, the work right under it.
                TabStrip(host: host, short: fleet.short, ends: fleet.barHidden)
            }
            if !host.online, let terminal = host.selectedTerminal, !terminal.keepsControls {
                ConnectionBar(host: host)
            }
            if let document = host.activeDocument, let terminal = host.selectedTerminal {
                ProjectEditor(terminal: terminal, host: host, draft: document, inTab: true)
                    .id(document.id)
            } else if let node = host.group, let terminal = host.selectedTerminal {
                if terminal.isFinding { FindBar(terminal: terminal).id(terminal.id) }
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
                // The bar with esc, tab and ctrl belongs to the terminal, not a chat.
                if terminal.keepsControls && !terminal.isFinding
                    && !terminal.talkInView
                    && (terminal.chatForm == "terminal" || !terminal.showingChat && terminal.chatID == nil)
                    && (!host.fullScreen || terminal.keyboard || terminal.inputRejected
                        || terminal.showingHistory || terminal.needsScreenRefresh)
                {
                    InputBar(host: host, terminal: terminal).id(ObjectIdentifier(terminal))
                }
            } else {
                ComputerState(host: host)
            }
        }
        .fullScreenSurface(immersive)
        .overlay {
            if immersive, let terminal = host.selectedTerminal {
                ExitTerminalFullScreen(host: host, terminal: terminal)
            }
        }
        .background(Color(rgb: theme.background))
        .navigationTitle("").navigationBarTitleDisplayMode(.inline)
        .toolbarBackground(.hidden, for: .navigationBar)
        .tint(.primary)
        .background {
            if size == .compact {
                BackTitle(waiting: fleet.waiting(besides: host), barHidden: fleet.barHidden).frame(width: 0, height: 0)
            }
        }

        .toolbar(immersive || fleet.barHidden ? .hidden : .automatic, for: .navigationBar)
        .statusBarHidden(immersive)
        .persistentSystemOverlays(immersive ? .hidden : .automatic)
        .toolbar {
            if let terminal = host.selectedTerminal {
                if fleet.short {
                    // The place is said in the list and in the menu; Changes
                    // is a button with the count of changed files.
                    ToolbarItem(placement: fleet.barHidden ? .bottomBar : .topBarTrailing) {
                        ChangesButton(host: host, terminal: terminal, open: openChanges)
                    }
                } else {
                    ToolbarItem(placement: .principal) { WorkspaceHeading(host: host, terminal: terminal) }
                    ToolbarItem(placement: .topBarTrailing) { ChangesPill(host: host, terminal: terminal, open: openChanges) }
                }
                if wide, host.readsPulls,
                    let pull = host.projects.row(for: terminal.id)?.workspace.flatMap({ host.projects.ships[$0.id.key]?.pr })
                {
                    // "#128": the pull request beside the work (0.31).
                    ToolbarItem(placement: .topBarTrailing) {
                        Button {
                            host.inspectorTool = .pull
                            panel.wrappedValue = true
                        } label: {
                            Label {
                                Text(verbatim: "#\(pull.number)")
                            } icon: {
                                Image(systemName: "arrow.triangle.pull")
                            }
                            .labelStyle(.titleAndIcon)
                        }
                        .accessibilityLabel(Text("Pull Request #\(pull.number)"))
                        .accessibilityIdentifier("workspace-pull-column")
                    }
                }
                if wide && host.profile.mode == .moonship {
                    ToolbarItem(placement: fleet.barHidden ? .bottomBar : .topBarTrailing) {
                        Button(panel.wrappedValue ? "Hide panel" : "Show panel", systemImage: "sidebar.right") {
                            panel.wrappedValue.toggle()
                        }
                        .accessibilityIdentifier("toggle-panel")
                    }
                }
                if !fleet.barHidden {
                    ToolbarSpacer(.fixed, placement: .topBarTrailing)
                    ToolbarItem(placement: .topBarTrailing) { WorkspaceMenu(host: host, terminal: terminal, places: size != .compact) }
                }
                // Where the bars' buttons stand in a column at the side, as on
                // a Duo's cover, the ones a thumb uses most stand at its foot.
                if fleet.sideBar {
                    if fleet.waiting(besides: host) > 0 {
                        ToolbarItem(placement: .bottomBar) {
                            Button("Next waiting agent", systemImage: "forward") { fleet.nextWaitingAgent() }
                                .tint(.primary).accessibilityIdentifier("next-waiting")
                        }
                    }
                    ToolbarItem(placement: .bottomBar) { FormButton(host: host, terminal: terminal) }
                } else {
                    ToolbarItem(placement: .topBarTrailing) { FormButton(host: host, terminal: terminal) }
                }
            }
        }
        .task(id: ShipWatch(host: host)) {
            guard let item = host.projects.row(for: host.selected)?.workspace else { return }
            try? await Task.sleep(for: .milliseconds(400))
            // While the person looks at it, GitHub is asked too (contract).
            if !Task.isCancelled { host.projects.ship(item, on: host, refresh: true) }
        }
    }
}

/// Read again what comes next when the workspace or its agents change.
private struct ShipWatch: Equatable {
    let workspace: Data?
    let connection: UUID
    let states: [String]

    @MainActor init(host: Computer) {
        let row = host.projects.row(for: host.selected)
        workspace = row?.workspace?.id.key
        connection = host.connectionID
        states = row?.terminals.map { host.facts[$0]?.attentionStatus ?? "" } ?? []
    }
}

/// Back to the list, with how many other workspaces wait for the person,
/// as a messaging app counts unread conversations.
extension Fleet {
    /// Workspaces that wait for the person, besides the one of `host` in front.
    func waiting(besides host: Computer) -> Int {
        let here = host.projects.row(for: host.selected)?.id
        return computers.filter(\.online).reduce(0) { sum, computer in
            sum + computer.entries.filter { $0.state == .waiting && !(computer === host && $0.id == here) }.count
        }
    }
}

/// The workspace's name, and its branch under it.
struct WorkspaceHeading: View {
    let host: Computer
    let terminal: Terminal

    /// The workspace's name, and its branch or folder.
    static func place(_ host: Computer, _ terminal: Terminal) -> (name: String, under: String) {
        let row = host.projects.row(for: terminal.id)
        let entry = row.flatMap { row in host.entries.first { $0.id == row.id } }
        let name = entry?.name ?? terminal.facts.displayName
        let under = row.map { $0.branch.isEmpty ? host.abbreviate($0.folder) : $0.branch } ?? host.profile.name
        return (name, ReviewSource.visible(under))
    }

    var body: some View {
        let (name, under) = Self.place(host, terminal)
        VStack(spacing: 0) {
            Text(verbatim: name).font(.callout.weight(.semibold)).lineLimit(1)
            Text(verbatim: under).font(.caption).foregroundStyle(Ink.secondary).lineLimit(1)
                .truncationMode(.middle)
        }
        .frame(maxWidth: 220)
        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
    }
}

/// "Changes 2": the one Changes button on every device (0.31), its count
/// the files that changed.
struct ChangesPill: View {
    let host: Computer
    let terminal: Terminal
    let open: () -> Void

    var body: some View {
        ChangesButton(host: host, terminal: terminal, open: open)
    }
}

/// The workspace's menu, headed by where the work is: the workspace and its
/// branch.
struct WorkspaceMenu: View {
    let host: Computer
    let terminal: Terminal
    /// The workspace's places too; off on a phone, where "N tabs" holds them.
    var places = true
    @State private var work = WorkspaceWork()

    var body: some View {
        Menu {
            if places { WorkMenuItems(host: host, terminal: terminal, work: work) }
            Section {
                TerminalMenu(host: host, id: terminal.id, places: places)
            } header: {
                let place = WorkspaceHeading.place(host, terminal)
                Text(verbatim: place.name + " · " + place.under)
            }
        } label: {
            Label("Workspace", systemImage: "ellipsis")
        }
        .tint(.primary).accessibilityIdentifier("workspace-menu")
        // A project's actions, read as its workspace comes in front and
        // again once the computer is reached anew.
        .task(id: WorkReading(folder: terminal.workspaceFolder, online: host.canInteract)) {
            await work.read(host, folder: terminal.workspaceFolder)
        }
        .modifier(ActionQuestion(host: host, folder: terminal.workspaceFolder, work: work))
    }
}

private struct WorkReading: Equatable {
    let folder: String
    let online: Bool
}

/// Changes on a short screen: a button of the bar, with the count of
/// changed files.
struct ChangesButton: View {
    let host: Computer
    let terminal: Terminal
    let open: () -> Void

    var body: some View {
        let ship = host.projects.row(for: terminal.id)?.workspace.flatMap { host.projects.ships[$0.id.key] }
        // "Changes 2": the word and how many files changed, no badge (0.31).
        Button(action: open) {
            HStack(spacing: 5) {
                Image(systemName: "doc.on.doc")
                if let files = ship?.files, files > 0 { Text("Changes \(files)") } else { Text("Changes") }
            }
            .fixedSize()
        }
            .tint(.primary)
            .accessibilityValue(ship.map { Text(verbatim: "+\($0.added) −\($0.removed)") } ?? Text(verbatim: ""))
            .accessibilityIdentifier("changes-pill")
    }
}

/// "+42 −7", "3 files", "#12": what the workspace has to show in Changes.
struct ChangesCount: View {
    let ship: ShipStatus

    var body: some View {
        HStack(spacing: 5) {
            if ship.files > 0 && ship.linesComplete {
                if ship.added > 0 || ship.removed == 0 {
                    Text(verbatim: "+\(ship.added)").foregroundStyle(Ink.added)
                }
                if ship.removed > 0 { Text(verbatim: "−\(ship.removed)").foregroundStyle(Ink.removed) }
            } else if ship.files > 0 {
                Text("\(ship.files) files")
            } else if let pr = ship.pr {
                Text(verbatim: "#\(pr.number)").foregroundStyle(.primary)
            } else {
                Image(systemName: "arrow.triangle.branch").foregroundStyle(.primary)
            }
        }
        .monospacedDigit()
    }
}

extension ShipStatus {
    /// Something to show: changed files, commits ahead, a pull request, a next step.
    var shown: Bool { files > 0 || ahead > 0 || pr != nil || next != .none }
}

/// Keep a stable height through a short interruption. When the computer
/// is unavailable, offer a local draft without storing keystrokes.
private struct InputBar: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @State private var showStatus = false
    @Environment(\.dynamicTypeSize) private var type

    @ViewBuilder
    private var warning: some View {
        if let issue = terminal.inputIssue {
            let title: LocalizedStringKey = issue == .unconfirmed ? "Check the last line" : "Input wasn’t sent"
            let detail: LocalizedStringKey =
                issue == .unconfirmed
                ? "Input may have arrived. Check the terminal." : "Input wasn’t sent"
            Text(title).font(.subheadline.weight(.medium))
                .foregroundStyle(StatusInk.waiting.color)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityLabel(Text(detail))
                .accessibilityIdentifier("input-status")
        }
    }

    @ViewBuilder
    private var waiting: some View {
        if terminal.pendingOpen != nil {
            Text("Opening workspace").font(.subheadline.weight(.medium))
        } else if host.online && !terminal.raw && !host.checking {
            Button {
                terminal.refreshScreen()
            } label: {
                Label(
                    terminal.needsScreenRefresh ? "Refresh terminal" : "Updating terminal…",
                    systemImage: "arrow.clockwise"
                )
                .font(.subheadline.weight(.medium))
                .lineLimit(2).minimumScaleFactor(0.8)
                .frame(minHeight: 44)
            }.accessibilityIdentifier("refresh-terminal-screen")
                .accessibilityHint("Request a fresh screen without sending keys.")
        } else {
            Button {
                fleet.panel = .connections
            } label: {
                Label(host.checking ? "Checking connection…" : "Waiting for connection", systemImage: "wifi")
                    .font(.subheadline).lineLimit(2).minimumScaleFactor(0.8).frame(minHeight: 44)
            }.accessibilityIdentifier("terminal-connection")
        }
    }

    private var status: some View {
        VStack(alignment: .leading, spacing: 4) {
            if type >= .xLarge { warning }
            HStack(spacing: 8) {
                if terminal.inputRejected {
                    if type < .xLarge { warning }
                    if terminal.inputReady {
                        Button("Resume typing", action: terminal.resumeTyping)
                            .font(.subheadline.weight(.semibold))
                            .lineLimit(1).minimumScaleFactor(0.7)
                            .buttonStyle(.bordered).frame(minHeight: 44).layoutPriority(1)
                            .accessibilityIdentifier("resume-typing")
                    } else if terminal.needsScreenRefresh {
                        Button("Refresh terminal", systemImage: "arrow.clockwise") {
                            terminal.refreshScreen()
                        }.labelStyle(.iconOnly).buttonStyle(IconAction())
                            .accessibilityIdentifier("refresh-terminal-screen")
                    }
                } else {
                    waiting
                }
                Spacer(minLength: 0)
                Button("Compose", systemImage: "square.and.pencil") {
                    terminal.inputIssue = nil
                    terminal.keyboard = false
                    fleet.panel = .compose(host.id, terminal.id)
                }.labelStyle(.iconOnly).buttonStyle(IconAction()).accessibilityIdentifier("compose")
                if terminal.keyboard {
                    Button("Hide keyboard", systemImage: "keyboard.chevron.compact.down") {
                        terminal.keyboard = false
                    }.labelStyle(.iconOnly).buttonStyle(IconAction()).accessibilityIdentifier("keyboard")
                }
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 5)
        .frame(minHeight: 54).background(.bar)
    }

    var body: some View {
        Group {
            if terminal.inputRejected || (showStatus || terminal.needsScreenRefresh) && !terminal.canType {
                status
            } else {
                KeyStrip(terminal: terminal, session: terminal.keyBarSession)
                    .disabled(!terminal.canType)
            }
        }
        .task(id: terminal.canType) {
            showStatus = false
            guard !terminal.canType else { return }
            try? await Task.sleep(for: .milliseconds(450))
            if !Task.isCancelled { showStatus = true }
        }
    }
}

struct ConnectionBar: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    var body: some View {
        Button {
            if host.state == .login { fleet.panel = .login(host.id) } else { fleet.panel = .connections }
        } label: {
            HStack {
                StatusDot(color: host.statusColor)
                Text(host.statusLabel)
                Spacer()
                Image(systemName: "chevron.right")
            }.font(.subheadline).foregroundStyle(.primary).padding(.horizontal, 12).frame(minHeight: 44).contentShape(
                .rect)
        }
        .accessibilityHint("Shows connection details")
    }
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
                HStack(spacing: 0) {
                    Button {
                        host.select(terminal.id)
                    } label: {
                        ViewThatFits(in: .horizontal) {
                            Label(terminal.facts.displayName, systemImage: host.glyph(of: terminal.id)).fixedSize()
                            Text(verbatim: terminal.facts.displayName).minimumScaleFactor(0.8)
                        }.lineLimit(1)
                            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                            .contentShape(.rect)
                    }.buttonStyle(.plain)
                        .draggablePane(terminal.id, on: host)
                    PaneFullScreenButton(terminal: terminal, host: host).buttonStyle(IconAction())
                    PaneOptions(terminal: terminal, host: host).equatable()
                }
                .font(.caption.weight(.semibold)).padding(.leading, 10)
                .foregroundStyle(active ? theme.tint : theme.muted)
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
            if terminal.showsChatView {
                ChatView(host: host, terminal: terminal, feed: terminal.chatFeed())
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
        .clipShape(.rect(cornerRadius: multiple ? 16 : 0))
        .onGeometryChange(for: Measured.self) {
            Measured(identity: ObjectIdentifier(terminal), frame: $0.frame(in: .global))
        } action: {
            terminal.outerFrame = $0.frame
        }
        .onChange(of: ObjectIdentifier(terminal)) {
            webLink = nil
        }
        .overlay {
            if multiple && active {
                RoundedRectangle(cornerRadius: 16).strokeBorder(theme.tint.opacity(0.65), lineWidth: 1.3)
                    .allowsHitTesting(false)
            }
        }
        .modifier(PasteConfirmation(terminal: terminal, source: .terminal))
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
            if terminal.selection != nil {
                HStack(spacing: 16) {
                    Button("Copy", systemImage: "doc.on.doc") {
                        if let (a, b) = terminal.selection {
                            UIPasteboard.general.string = terminal.visible?.copy(a, b)
                        }
                        terminal.selection = nil
                    }
                    if let (a, b) = terminal.selection, let text = terminal.visible?.copy(a, b), !text.isEmpty {
                        ShareLink(item: text)
                    }
                    Button("Cancel", systemImage: "xmark") { terminal.selection = nil }.labelStyle(.iconOnly)
                }
                .font(.subheadline).padding(14).glassEffect().padding(.bottom, 8)
            } else if terminal.historyPosition != nil,
                !active || !terminal.canType || terminal.inputRejected || terminal.isFinding
            {
                HStack {
                    Spacer()
                    Button("Live output", systemImage: "arrow.down.to.line") {
                        terminal.bottom()
                    }
                    .labelStyle(.iconOnly).buttonStyle(.glass).controlSize(.large)
                }.padding(8)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

struct FindBar: View {
    @Bindable var terminal: Terminal
    @FocusState private var focused: Bool
    var body: some View {
        HStack(spacing: 4) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField("Find", text: $terminal.query)
                .literalInput().focused($focused).onSubmit { terminal.find() }
            if !terminal.query.isEmpty {
                Text(verbatim: terminal.match.map { "\($0.index)/\($0.total)" } ?? "0/0")
                    .monospacedDigit().font(.caption).foregroundStyle(.secondary)
            }
            Button {
                terminal.find()
            } label: {
                ToolIcon(name: "chevron.up", label: "Older")
            }
            Button {
                terminal.find(backwards: false)
            } label: {
                ToolIcon(name: "chevron.down", label: "Newer")
            }
            Button {
                terminal.endFind()
            } label: {
                ToolIcon(name: "xmark", label: "Close find")
            }
        }
        .padding(.horizontal, 10)
        .onChange(of: terminal.query) { _, _ in terminal.find(fresh: true) }
        .onAppear { focused = true }
    }
}
