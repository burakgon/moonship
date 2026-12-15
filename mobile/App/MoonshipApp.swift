import AppIntents
import MoonshipBridge
import SwiftUI

@main
struct MoonshipApp: App {
    @UIApplicationDelegateAdaptor(NotificationDelegate.self) private var delegate
    var body: some Scene {
        WindowGroup(id: "workspace", for: WorkspaceTarget.self) { target in
            HostContainer(target: target.wrappedValue).ignoresSafeArea()
                .onAppIntentExecution(OpenScreen.self) { intent in
                    Incoming.shared.destination = Destination(intent.target)
                }
                .onOpenURL { url in
                    if let destination = Destination(url: url) { Incoming.shared.destination = destination }
                }
        }
    }
}

struct WindowRoot: View {
    @State private var fleet: Fleet
    @State private var availableWidth: CGFloat = 0
    @State private var opening = true
    @State private var presented: Panel.Presentation?

    /// One UIKit presentation at a time. When tools open a browser,
    /// wait for the sheet to finish dismissing before presenting the web
    /// view. Its dismissal must not clear the new destination.
    private func displaying(_ style: Panel.Presentation) -> Binding<Bool> {
        Binding(
            get: { presented == style && fleet.panel?.presentation == style },
            set: { visible in
                if !visible, fleet.panel?.presentation == style { fleet.panel = nil }
            })
    }

    private func panelDidDismiss() {
        presented = fleet.panel?.presentation
        if presented == nil { fleet.panelDismissed?() }
    }

    private var expectingWorkspace: Bool {
        guard opening, fleet.panel == nil, let host = fleet.current, host.state == .dialing else { return false }
        return host.profile.mode == .moonship && host.selected != nil && host.profile.keeper != nil
            && host.terminals.isEmpty
    }
    @State private var book = false
    @State private var hiddenForSpace = false

    init(fleet: Fleet = Fleet()) { _fleet = State(initialValue: fleet) }
    @State private var preferences = Preferences.shared
    @Environment(\.scenePhase) private var phase
    @Environment(\.colorScheme) private var system
    @Environment(\.horizontalSizeClass) private var horizontal
    private var theme: Theme { preferences.theme(for: system) }

    @Environment(\.dynamicTypeSize) private var dynamicType

    /// In book posture the sidebar shares the leading panel with a terminal.
    /// Leave a useful line of text there when reopening it to drag a tab.
    private var sidebarWidth: CGFloat {
        guard book, fleet.current?.group?.ids.count ?? 0 > 1,
            !dynamicType.isAccessibilitySize, availableWidth > 0
        else { return 260 }
        return max(194, min(260, floor(availableWidth * 0.5 - 284)))
    }

    /// A person may reopen the sidebar to drag out another pane. A
    /// successful split or a change of posture needs a fresh fit even
    /// when the previous configuration was tight too.
    private struct Space: Equatable {
        let count: Int
        let book: Bool
        let preview: Bool
    }

    private var spaceRequest: Space? {
        guard horizontal == .regular, availableWidth > 0,
            let host = fleet.current, let node = host.group
        else { return nil }
        let preview = host.browser.dockedTo != nil && host.browser.dockedTo == host.selected
        let count = node.ids.count
        guard
            host.fullScreen || (book && count > 1) || (preview && availableWidth < 1060)
                || node.needsFullWidth(availableWidth, advance: preferences.type.cellAdvance)
        else { return nil }
        return Space(count: count, book: book, preview: preview)
    }

    // On the cover display a collapsed split view can keep the sidebar
    // on screen even after preferredCompactColumn changes to detail. Give
    // narrow windows a real push/pop route, including native swipe-back.
    @ViewBuilder private var workspace: some View {
        if horizontal == .compact {
            NavigationStack {
                TerminalList()
                    .navigationDestination(
                        isPresented: Binding(
                            get: { fleet.compactColumn == .detail },
                            set: { fleet.compactColumn = $0 ? .detail : .sidebar }
                        )
                    ) {
                        detail
                    }
            }
        } else if !book, let host = fleet.current {
            ProjectDesk(host: host)
        } else {
            NavigationSplitView(columnVisibility: $fleet.visibility) {
                TerminalList(narrow: sidebarWidth < 244)
                    .navigationSplitViewColumnWidth(
                        min: min(224, sidebarWidth), ideal: sidebarWidth,
                        max: sidebarWidth < 260 ? sidebarWidth : 350)
            } detail: {
                detail
            }
            .navigationSplitViewStyle(.balanced)
        }
    }

    @ViewBuilder private var detail: some View {
        if let host = fleet.current {
            MainArea(host: host, titleAtLeadingEdge: horizontal == .regular && book && fleet.visibility == .detailOnly)
                .id(host.id)
        } else {
            ContentUnavailableView("Choose a computer", systemImage: "laptopcomputer")
        }
    }

    var body: some View {
        ZStack {
            theme.backdrop.ignoresSafeArea()
            if fleet.locked {
                ZStack {
                    Horizon()
                    VStack(spacing: 16) {
                        MoonMark().frame(width: 140)
                        Button("Unlock Moonship", systemImage: "lock.open", action: fleet.unlock)
                            .prominentAction().controlSize(.large)
                    }
                }
            } else if !fleet.started || expectingWorkspace {
                Horizon()
                if fleet.loadFailure != nil {
                    RetryNotice(error: fleet.loadFailure ?? "") { fleet.start() }
                } else {
                    MoonMark().frame(width: 116)
                }
            } else if fleet.computers.isEmpty {
                Welcome()
            } else if fleet.computers.count == 1, let current = fleet.current,
                current.state == .login, current.layout.rows.isEmpty
            {
                Welcome(computer: current)
            } else {
                workspace.background(theme.backdrop)
            }
            if phase != .active && preferences.lock {
                ZStack {
                    theme.backdrop.ignoresSafeArea()
                    MoonMark().frame(width: 116)
                }
                .accessibilityHidden(true)
            }
        }
        .overlay(alignment: .top) {
            if phase == .active, !fleet.locked, let close = fleet.pendingClose {
                CloseNotice(ticket: close).id(close.id)
            }
        }
        .onChange(of: fleet.panel?.presentation, initial: true) { _, next in
            if presented == nil { presented = next }
        }
        .sheet(isPresented: displaying(.sheet), onDismiss: panelDidDismiss) {
            WorkspaceSheet(style: .sheet)
        }
        .fullScreenCover(isPresented: displaying(.fullScreen), onDismiss: panelDidDismiss) {
            WorkspaceSheet(style: .fullScreen)
        }
        .alert(
            "Moonship",
            isPresented: Binding(
                get: { fleet.notice != nil || fleet.current?.notice != nil },
                set: {
                    if !$0 {
                        fleet.notice = nil
                        fleet.current?.notice = nil
                    }
                })
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: fleet.notice ?? fleet.current?.notice ?? "")
        }
        .environment(fleet)
        .environment(preferences)
        .environment(\.theme, theme)
        .preferredColorScheme(preferences.choice == "System" ? nil : theme.isDark ? .dark : .light)
        .tint(theme.interfaceTint)
        .task {
            if phase != .background && UIApplication.shared.isProtectedDataAvailable { fleet.start() }
            // Avoid building and immediately discarding an empty split view
            // for a fast saved session. Slow routes still get all controls.
            if expectingWorkspace { try? await Task.sleep(for: .milliseconds(110)) }
            opening = false
        }
        .onChange(of: phase, initial: true) { _, newPhase in fleet.scene(newPhase) }
        .onChange(of: phase == .active && !fleet.locked && preferences.watch, initial: true) { _, enabled in
            if enabled { PhoneWatch.shared.activateIfEnabled() }
        }
        .onChange(of: horizontal, initial: true) { _, size in fleet.resize(size == .regular) }
        .onGeometryChange(for: CGFloat.self) { proxy in
            proxy.size.width
        } action: { width in
            availableWidth = width
        }
        .onGeometryChange(for: Bool.self) { proxy in
            proxy.reservedRegions(kind: .division).contains { $0.isActive && $0.frame.height > $0.frame.width }
        } action: {
            book = $0
        }
        .onChange(of: spaceRequest, initial: true) { _, request in
            if request != nil {
                if fleet.visibility != .detailOnly {
                    hiddenForSpace = true
                    fleet.visibility = .detailOnly
                }
            } else if hiddenForSpace {
                if fleet.visibility == .detailOnly { fleet.visibility = horizontal == .regular ? .all : .automatic }
                hiddenForSpace = false
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didReceiveMemoryWarningNotification)) { _ in
            for host in fleet.computers { host.trimCache(aggressive: true) }
        }
        .background {
            Color.clear
                .onGeometryChange(for: Bool.self) { proxy in
                    PaneSpace.permitsSplit(proxy.size)
                } action: {
                    fleet.roomForPanes = $0
                }
                .ignoresSafeArea(.keyboard)
            LiveStatusUpdates(fleet: fleet)
            ConversationUpdates(fleet: fleet)
            NavigationEvents(fleet: fleet)
        }
    }

}

extension Pane {
    private var panesAcross: Int {
        switch self {
        case .terminal: 1
        case .split(let horizontal, let parts, _):
            horizontal ? parts.reduce(0) { $0 + $1.panesAcross } : parts.map(\.panesAcross).max() ?? 1
        }
    }
    func needsFullWidth(_ width: CGFloat, advance: CGFloat) -> Bool {
        // Leave room for the pane tools and a working line of text in
        // each pane. Re-evaluate when the font or the window changes.
        panesAcross > 1 && width < 260 + CGFloat(panesAcross) * (max(238, 36 * advance) + 21)
    }
}

/// Keep the sheet mounted across tool changes. A new tool owns a fresh
/// navigation path so a pushed detail cannot obscure the new root.
/// Keyboard and scene changes leave the current tool's identity intact.
private struct WorkspaceSheet: View {
    let style: Panel.Presentation
    @Environment(Fleet.self) private var fleet
    @Environment(Preferences.self) private var preferences
    @Environment(\.theme) private var theme
    @Environment(\.scenePhase) private var phase

    var body: some View {
        Group {
            if let panel = fleet.panel, panel.presentation == style {
                if panel.ownsNavigation {
                    // The editor and live viewer keep their own header
                    // attached to the content during a display change.
                    PanelContent(panel: panel).id(panel.id)
                } else {
                    NavigationStack {
                        PanelContent(panel: panel)
                    }.id(panel.id)
                }
            }
        }
        .presentationBackground(theme.sheet)
        .tint(theme.interfaceTint)
        .preferredColorScheme(theme.isDark ? .dark : .light)
        .presentationDragIndicator(style == .sheet ? .visible : .hidden)
        .privacySensitive()
        .overlay { if phase != .active && preferences.lock { theme.backdrop.ignoresSafeArea() } }
    }
}

struct PanelContent: View {
    let panel: Panel
    @Environment(Fleet.self) private var fleet

    private func host(_ id: UUID) -> Computer? { fleet.computers.first { $0.id == id } }
    var body: some View {
        switch panel {
        case .servers(let ids):
            DevelopmentServers(hosts: ids.compactMap(host)) { computer, address in
                fleet.show(computer)
                computer.browser.visit(address)
                fleet.panel = .browser(computer.id)
            }
        case .desktop(let id): RemoteDesktop(host: id.flatMap(host))
        case .discover: ComputerEditor(nil, find: true)
        case .pairing: PairingFlow()
        case .computer(let id): ComputerEditor(id.flatMap(host))
        case .login(let id): if let host = host(id) { SignIn(computer: host) } else { unavailable }
        case .connections: Connections()
        case .sessions(let h, let id, let side):
            if let c = host(h) { SessionsView(host: c, beside: id, side: side) } else { unavailable }
        case .forwards(let h): if let c = host(h) { ForwardsView(host: c) } else { unavailable }
        case .forwardedPorts: ForwardedPorts()
        case .settings: PreferencesView()
        case .diagnostics: DiagnosticsView().sheetTitle("Diagnostics")
        case .commands: Commands()
        case .floating(let h): if let c = host(h) { FloatingPicker(host: c) } else { unavailable }
        case .tools(let h, let id):
            if let c = host(h), let terminal = c.terminals[id] {
                WorkspaceTools(host: c, terminal: terminal)
            } else {
                unavailable
            }
        case .overview: Overview()
        case .activity: ActivityList()
        case .agentInbox: AgentInboxView()
        case .usage(let h): if let c = host(h) { UsageView(host: c) } else { unavailable }
        case .savedChats(let h): if let c = host(h) { SavedChats(host: c) } else { unavailable }
        case .rename(let h, let id): if let c = host(h) { Rename(host: c, id: id) } else { unavailable }
        case .close(let h, let id): if let c = host(h) { Close(host: c, id: id) } else { unavailable }
        case .compose(let h, let id): if let t = host(h)?.terminals[id] { Composer(terminal: t) } else { unavailable }
        case .history(let h, let id): if let t = host(h)?.terminals[id] { History(terminal: t) } else { unavailable }
        case .keyBar: KeyBarSettings()
        case .shortcuts: Shortcuts()
        case .reviewShortcut(let h, let id, let shortcut):
            if let t = host(h)?.terminals[id],
                let value = Preferences.shared.shortcuts.first(where: { $0.id == shortcut })
            {
                ShortcutReview(terminal: t, value: value)
            } else {
                unavailable
            }
        case .open(let h): if let c = host(h) { OpenProgram(host: c) } else { unavailable }
        case .droppedFile(let h, let id, let document):
            if let c = host(h), let t = c.terminals[id] {
                FilesView(host: c, terminal: t, incoming: document)
            } else {
                unavailable
            }
        case .project(let h, let id):
            if let c = host(h), let t = c.terminals[id] {
                ProjectPicker(host: c, terminal: t, standalone: true)
            } else {
                unavailable
            }
        case .patch(let h, let id, let target):
            if let c = host(h), let t = c.terminals[id], c.connectionID == target.connection {
                PatchView(
                    host: c, terminal: t, repo: target.repo, file: target.file, staged: target.staged,
                    folder: target.folder, version: nil, refresh: {}
                )
                .toolbar { closeInspectorDetail }
            } else {
                unavailable
            }
        case .files(let h, let id):
            if let c = host(h), let t = c.terminals[id] { FilesView(host: c, terminal: t) } else { unavailable }
        case .workspaces(let h, let id):
            if let c = host(h), let t = c.terminals[id] { WorkspacesView(host: c, terminal: t) } else { unavailable }
        case .newWorkspace(let h, let item):
            if let c = host(h) {
                NewWorkspace(host: c, workspace: item).sheetTitle("New workspace")
            } else {
                unavailable
            }
        case .addProject(let h):
            if let c = host(h) { AddProject(host: c) } else { unavailable }
        case .board(let h):
            if let c = host(h) { WorkspaceBoard(host: c) } else { unavailable }
        case .githubTasks(let h):
            if let c = host(h) { GitHubTasks(host: c) } else { unavailable }
        case .bots(let h):
            if let c = host(h) { Bots(host: c) } else { unavailable }
        case .changes(let h, let id):
            if let c = host(h), let t = c.terminals[id] { ChangesView(host: c, terminal: t) } else { unavailable }
        case .live(let h, let kind): if let c = host(h) { LiveScreens(host: c, preferred: kind) } else { unavailable }
        case .simulators(let h): if let c = host(h) { SimulatorView(host: c) } else { unavailable }
        case .desktopTabs(let h, let id):
            if let c = host(h), let t = c.terminals[id] { DesktopTabsView(host: c, terminal: t) } else { unavailable }
        case .agentSetup(let h): if let c = host(h) { AgentSetupView(host: c) } else { unavailable }
        case .browser(let h):
            if let c = host(h) { BrowserView(host: c).id(ObjectIdentifier(c.browser)) } else { unavailable }
        case .agentTab(let h, let id):
            if let c = host(h), let t = c.terminals[id] {
                NewAgentTab(host: c, terminal: t, pushed: false)
            } else {
                unavailable
            }
        case .agents(let h, let id):
            if let c = host(h), let t = c.terminals[id] { AgentsView(host: c, terminal: t) } else { unavailable }
        case .newConversation(let h, let id):
            if let c = host(h), let t = c.terminals[id] {
                AgentsView(host: c, terminal: t, mode: .newTab)
            } else {
                unavailable
            }
        case .copyMode(let h, let id):
            if let t = host(h)?.terminals[id] { CopyModeView(terminal: t) } else { unavailable }
        }
    }

    private var closeInspectorDetail: some ToolbarContent {
        ToolbarItem(placement: .cancellationAction) {
            Button("Close", systemImage: "xmark") { fleet.panel = nil }.keyboardShortcut(.cancelAction)
        }
    }

    private var unavailable: some View {
        ContentUnavailableView("This session is no longer available", systemImage: "terminal")
            .sheetTitle("Moonship")
    }
}
