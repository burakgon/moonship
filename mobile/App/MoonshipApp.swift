import CoreSpotlight
import MoonshipBridge
import SwiftUI

@main
struct MoonshipApp: App {
    @UIApplicationDelegateAdaptor(NotificationDelegate.self) private var delegate
    var body: some Scene {
        WindowGroup(id: "workspace", for: WorkspaceTarget.self) { target in
            #if DEBUG && targetEnvironment(simulator)
                if KitGallery.asked {
                    KitGallery()
                } else {
                    HostContainer(target: target.wrappedValue).ignoresSafeArea().modifier(OpensAddresses())
                }
            #else
                HostContainer(target: target.wrappedValue).ignoresSafeArea().modifier(OpensAddresses())
            #endif

        }
    }
}

/// What the app was opened with: an address of its own, or a row of the phone's search.
private struct OpensAddresses: ViewModifier {
    func body(content: Content) -> some View {
        content
            .onOpenURL { Fleet.open($0) }
            .onContinueUserActivity(CSSearchableItemActionType) { found in
                if let token = found.userInfo?[CSSearchableItemActivityIdentifier] as? String {
                    Incoming.shared.destination = .notification(token)
                }
            }
    }
}

struct WindowRoot: View {
    @State private var fleet: Fleet
    @State private var availableWidth: CGFloat = 0
    /// The window without the keyboard.
    @State private var window = CGSize.zero
    @State private var opening = true
    @State private var presented: Panel.Presentation?

    /// One UIKit presentation at a time. When tools open a browser,
    /// wait for the sheet to finish dismissing before presenting the web
    /// view. Its dismissal must not clear the new destination.
    private func displaying(_ style: Panel.Presentation) -> Binding<Bool> {
        Binding(
            get: {
                presented == style && fleet.panel?.presentation == style
            },
            set: { visible in
                if !visible, fleet.panel?.presentation == style { fleet.panel = nil }
            })
    }

    private func panelDidDismiss() {
        presented = fleet.panel?.presentation
        if presented == nil { fleet.panelDismissed?() }
    }

    /// A pane in sight fills the whole screen, the clock's and the home bar's part too.
    private var immersive: Bool {
        fleet.showsDetail && fleet.openPages.isEmpty && fleet.current?.immersive == true
    }

    private var expectingWorkspace: Bool {
        guard opening, fleet.panel == nil, let host = fleet.current, host.state == .dialing else { return false }
        return host.profile.mode == .moonship && host.selected != nil && host.profile.keeper != nil
            && host.terminals.isEmpty
    }
    @State private var book = false
    @State private var hinge: CGFloat?
    @State private var fold: CGFloat = 0
    /// The place whose list is in sight.
    @State private var listed: HomeTab?
    /// A page over the session was left, and it is not seen yet for what.
    @State private var leaving = false

    init(fleet: Fleet = Fleet()) { _fleet = State(initialValue: fleet) }
    @State private var preferences = Preferences.shared
    @Environment(\.scenePhase) private var phase
    @Environment(\.colorScheme) private var system
    @Environment(\.horizontalSizeClass) private var horizontal
    private var theme: Theme { preferences.theme(for: system) }

    @Environment(\.dynamicTypeSize) private var dynamicType

    /// In book posture a place's list fills the leading half, up to the
    /// hinge, and what it opens the other: nothing lies across the fold.
    private var listToHinge: CGFloat? {
        if book, let hinge, hinge > 200 { return floor(hinge) }
        return nil
    }

    /// Why the work has the list's room too.
    private enum Alone: Equatable {
        /// A pane fills the screen. A person may draw the list in over it:
        /// another pane or another posture takes the room anew.
        case full(panes: Int, book: Bool)
        /// The person put the list away.
        case left
    }

    /// Room for two panes side by side: the window's. On a screen held
    /// upright and narrow (a folding phone's inner screen, 669 points) the
    /// list now stays beside the work (0.32), which has what the list leaves.
    private var roomForPanes: Bool {
        let upright = window.width < 760 && window.height > window.width
        let list = horizontal == .regular && upright && fleet.visibility != .detailOnly ? listToHinge ?? 340 : 0
        return PaneSpace.permitsSplit(CGSize(width: window.width - list, height: window.height))
    }

    /// The list stays at the left of a wide screen until a person puts it
    /// away or asks for a full screen. A split that needs more room shares the
    /// card, as its panes do on a phone.
    private var alone: Alone? {
        if horizontal == .regular, availableWidth > 0, let host = fleet.current, host.fullScreen, let node = host.group
        {
            return .full(panes: node.ids.count, book: book)
        }
        return fleet.workAlone ? .left : nil
    }

    /// One frame everywhere (0.32): the system's tab view of the four
    /// places, which it draws in a Duo's side column and along an iPhone's
    /// foot. Each place is a split view of its list and what a row opens.
    private var workspace: some View {
        TabView(selection: Binding(get: { fleet.homeTab }, set: fleet.go(to:))) {
            // iOS 27 gives a place's button no identifier set on its Tab:
            // tests find it by its word in the tab bar or the side column.
            ForEach(HomeTab.allCases) { place in
                Tab(place.title, systemImage: place.symbol, value: place) { self.place(place) }
                    .badge(place == .inbox ? inboxBadge : nil)
                    .accessibilityValue(place == .inbox && fleet.inboxUnread > 0 ? Text("\(fleet.inboxUnread) unread") : Text(""))
            }
        }
        .tint(Brand.blue)
        .toolbarVerticalBehavior(.automatic)
        // Each computer's notifications as they change, for the tab's badge.
        .task(id: fleet.inboxRevisions) { await fleet.readInboxes() }
    }

    private var inboxBadge: Text? {
        let unread = fleet.inboxUnread
        return unread > 0 ? Text(verbatim: unread > 99 ? "99+" : "\(unread)") : nil
    }

    @ViewBuilder private func place(_ place: HomeTab) -> some View {
        switch place {
        case .agents:
            work(in: .agents) { WorkspaceList(beside: horizontal == .regular) }
        case .inbox:
            work(in: .inbox) { InboxPage() }
        case .tasks:
            TasksPage(hinge: listToHinge)
        case .more:
            MorePage(hinge: listToHinge)
        }
    }

    /// The agents' list and the inbox open the work: it stands beside them,
    /// or is pushed over them, in the one of the two in front. The other
    /// stays as it was left, and what it says of its column is not heard.
    private func work<List: View>(in place: HomeTab, @ViewBuilder list: () -> List) -> some View {
        let column = Binding(
            get: { fleet.column(of: place) },
            set: { next in
                guard fleet.homeTab == place else { return }
                // As the last page over the session is left, the system says
                // that the list is in front, though it is the session. The
                // list is where it appears too, gone to from the page itself.
                if next == .sidebar, fleet.pageStands, fleet.expanded || listed != place {
                    leaving = !fleet.expanded
                } else {
                    fleet.compactColumn = next
                }
            })
        let pages = Binding(get: { fleet.openPages }, set: { fleet.openPages = $0 })
        // The session stands alone on a narrow screen, as `hidesPlaces` says of it.
        let alone = horizontal == .compact && fleet.homeTab == place && column.wrappedValue == .detail
        let visibility = Binding(get: { fleet.visibility }, set: { fleet.hear(of: $0) })
        return PlaceSplit(visibility: visibility, column: column, hinge: listToHinge, away: fleet.workAlone) {
            list()
                .onAppear {
                    listed = place
                    guard leaving, fleet.homeTab == place else { return }
                    leaving = false
                    if !fleet.expanded { fleet.compactColumn = .sidebar }
                }
                .onDisappear { if listed == place { listed = nil } }
        } detail: {
            // The session's own pages, as its changes and a chat's About,
            // push over it.
            if fleet.homeTab == place {
                NavigationStack(path: pages) { detail.onAppear { leaving = false }.opensWorkPages() }
            }
        }
        // Said of the whole place too: beside a list a session's own word for
        // its pane on the whole screen is not heard.
        .toolbarVisibility(immersive || alone ? .hidden : .automatic, for: .tabBar)
    }

    @ViewBuilder private var detail: some View {
        // A narrow window keeps the work behind the list until a row opens it.
        let inFront = fleet.compactColumn == .detail
        if fleet.newWork {
            // A conversation that has not begun, in the session's place.
            Group {
                if fleet.wide { WideStart(fold: book ? fold : 0) } else { StartPage() }
            }
            .hidesPlaces(inFront: inFront)
        } else if let host = fleet.current {
            WideWorkspace(host: host, card: fleet.wide, book: book, fold: book ? fold : 0).id(host.id)
                .hidesPlaces(inFront: inFront)
        } else {
            ContentUnavailableView("Choose a computer", systemImage: "laptopcomputer")
        }
    }

    var body: some View {
        ZStack {
            theme.backdrop.ignoresSafeArea()
            if fleet.locked {
                MarkPage(unlock: fleet.unlock)
            } else if !fleet.started || expectingWorkspace {
                if let failure = fleet.loadFailure {
                    RetryNotice(error: failure) { fleet.start() }
                } else {
                    MarkPage()
                }
            } else if fleet.computers.isEmpty {
                Welcome()
            } else if let computer = fleet.unopened {
                Welcome(computer: computer)
            } else {
                workspace.background(theme.backdrop)
            }
            if phase != .active && preferences.lock { MarkPage() }
        }
        .overlay(alignment: .top) {
            if phase == .active, !fleet.locked {
                VStack(spacing: Measure.gap) {
                    // Where the closing tab's session is not in sight.
                    if !fleet.closesInSession { CloseNotice() }
                    NetworkNews(seen: fleet.panel == nil)
                }
                .padding(.horizontal, 10).padding(.top, 6)
            }
        }
        .onChange(of: fleet.panel?.presentation, initial: true) { _, next in
            // A question is the system's alert: it holds nothing back, and
            // once answered the shortcuts come back as after a sheet.
            if presented == .question && next == nil { fleet.panelDismissed?() }
            if presented == nil || presented == .question { presented = next }
        }
        .modifier(NameQuestion(ready: presented == .question))
        .modifier(CloseQuestion(ready: presented == .question))
        .modifier(LinkQuestion(ready: presented == nil))
        .modifier(LosingQuestion(ready: presented == nil))
        .modifier(AsksForChanges(ready: presented == nil && phase == .active))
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
            Text(verbatim: fleet.told() ?? "")
        }
        .modifier(UnsentQuestion(fleet: fleet))
        .modifier(FollowsArrivals(fleet: fleet))
        .modifier(FollowsAlerts(fleet: fleet))
        .environment(fleet)
        .environment(preferences)
        .environment(\.theme, theme)
        .preferredColorScheme(preferences.choice == "System" ? nil : theme.isDark ? .dark : .light)
        .tint(Color.primary)
        // Said here: the system asks no page inside the places for its clock.
        .statusBarHidden(immersive)
        .persistentSystemOverlays(immersive ? .hidden : .automatic)
        .task {
            if phase != .background && UIApplication.shared.isProtectedDataAvailable { fleet.start() }
            // Avoid building and immediately discarding an empty split view
            // for a fast saved session. Slow routes still get all controls.
            if expectingWorkspace { try? await Task.sleep(for: .milliseconds(110)) }
            opening = false
        }
        .onChange(of: phase, initial: true) { _, newPhase in fleet.scene(newPhase) }
        .onChange(of: horizontal, initial: true) { _, size in fleet.resize(size == .regular) }
        .onGeometryChange(for: CGFloat.self) { proxy in
            proxy.size.width
        } action: { width in
            availableWidth = width
            fleet.resized = .now
            // Room for the work as a card (0.32).
            let wide = width >= 1000
            if fleet.wide != wide { fleet.wide = wide }
        }
        .onGeometryChange(for: CGRect?.self) { proxy in
            proxy.reservedRegions(kind: .division).first { $0.isActive && $0.frame.height > $0.frame.width }?.frame
        } action: {
            hinge = $0?.minX
            fold = $0?.width ?? 0
            book = $0 != nil
        }
        // A new tab in front, or a close undone, leaves the focus where the
        // tap was: the workspace's keys come back to this window.
        .onChange(of: fleet.current?.selected) {
            // Another session came in front: the pages were not about it.
            if fleet.openPages.isEmpty { fleet.closePages() }
            fleet.panelDismissed?()
        }
        .onChange(of: fleet.openPages.isEmpty) { _, away in if away { fleet.panelDismissed?() } }
        // What came under a page or a sheet is read as that is gone.
        .onChange(of: fleet.sessionInSight) { _, inSight in
            guard inSight else { return }
            fleet.current?.readInFront()
            fleet.current?.attended()
        }
        .onChange(of: fleet.pendingClose == nil) { fleet.panelDismissed?() }
        .onChange(of: roomForPanes, initial: true) { _, room in fleet.roomForPanes = room }
        .onChange(of: alone, initial: true) { _, alone in fleet.visibility = alone == nil ? .all : .detailOnly }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didReceiveMemoryWarningNotification)) { _ in
            for host in fleet.computers { host.trimCache(aggressive: true) }
        }
        .background { HearsTheHand(hand: fleet.hand) }
        .background {
            Color.clear
                .onGeometryChange(for: CGSize.self) { $0.size } action: {
                    window = $0
                    fleet.window(is: $0)
                }
                .ignoresSafeArea(.keyboard)
            NavigationEvents(fleet: fleet)
            FollowsUpdates(fleet: fleet)
            FilePickers(picker: fleet.picker)
        }
    }

}

/// Keep the sheet mounted across tool changes. A new tool owns a fresh
/// navigation path so a pushed detail cannot obscure the new root.
/// Keyboard and scene changes leave the current tool's identity intact.
private struct WorkspaceSheet: View {
    let style: Panel.Presentation
    /// The tool it was opened with: it stays in the sheet while that closes.
    @State private var last: Panel?
    @Environment(Fleet.self) private var fleet
    @Environment(Preferences.self) private var preferences
    @Environment(\.theme) private var theme
    @Environment(\.scenePhase) private var phase
    @State private var darkened = false

    /// The bars over a web page are as light as the page.
    private var light: Bool {
        if case .browser(let id) = panel, let page = fleet.computers.first(where: { $0.id == id })?.browser.light {
            return page
        }
        return !theme.isDark
    }
    private var panel: Panel? { fleet.panel?.presentation == style ? fleet.panel : last }

    var body: some View {
        Group {
            if let panel {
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
        .onChange(of: panel?.id, initial: true) { last = panel }
        .modifier(Fit(fits: style == .sheet && panel?.fits == true))
        .modifier(
            Ground(
                style: style, sheet: panel?.isCard == true && theme.background != 0 ? Ink.card : theme.raisedSheet)
        )
        .tint(Color.primary)
        .preferredColorScheme(light && !darkened ? .light : .dark)
        .onPreferenceChange(DarkCover.self) { [$darkened] in $darkened.wrappedValue = $0 }
        .presentationDragIndicator(style == .sheet ? .visible : .hidden)
        .privacySensitive()
        // Locked, it is on its way out: nothing of it is seen meanwhile.
        .overlay { if fleet.locked || phase != .active && preferences.lock { theme.backdrop.ignoresSafeArea() } }
    }
}

/// Asked for by a cover that stands on black in every look, as a watched
/// screen does: the clock and the bars over it are white then.
struct DarkCover: PreferenceKey {
    static let defaultValue = false
    static func reduce(value: inout Bool, nextValue: () -> Bool) { value = value || nextValue() }
}

/// A sheet is a card over the work. What has the whole screen lies over
/// nothing: it stands on the system's black or white, as the pages do.
private struct Ground: ViewModifier {
    let style: Panel.Presentation
    let sheet: Color
    func body(content: Content) -> some View {
        if style == .fullScreen {
            content.presentationBackground(Color(uiColor: .systemBackground))
        } else {
            content.sheetGround(sheet)
        }
    }
}

/// A list or page that is often short: as tall as it is.
private struct Fit: ViewModifier {
    let fits: Bool
    func body(content: Content) -> some View {
        if fits { content.fittedSheet() } else { content }
    }
}

struct PanelContent: View {
    let panel: Panel
    @Environment(Fleet.self) private var fleet

    private func host(_ id: UUID) -> Computer? { fleet.computers.first { $0.id == id } }
    var body: some View {
        switch panel {
        case .add: AddSheet()
        case .computer(let id):
            if let host = host(id) { ComputerEditor(host, draft: fleet.forms.computer) } else { removed }
        case .login(let id):
            if let host = host(id) { SignIn(computer: host) { fleet.close(panel) } } else { removed }
        case .connections: MoreSheet(first: .row(.computers))
        case .connection(let id): MoreSheet(first: .computer(id))
        case .sessions(let h):
            if let c = host(h) { SessionsView(host: c) } else { unavailable }
        case .settings: MoreSheet(first: .row(.settings))
        // Asked by the system's questions, never in a sheet.
        case .name, .close: EmptyView()
        case .copyMode(let h, let id):
            if let t = host(h)?.terminals[id] { CopyModeView(terminal: t) } else { unavailable }
        case .options(let h): if let c = host(h) { OptionsSheet(host: c) } else { unavailable }
        case .branches: BranchPicker()
        case .delete(let h, let item):
            if let c = host(h) { WorkspaceDeletion(host: c, item: item) } else { unavailable }
        case .startFrom(let opens): StartSheet(opens: opens, computers: fleet.startComputers)
        case .resume(let h):
            if let c = host(h) { ResumeSheet(host: c) } else { unavailable }
        case .live(let h): if let c = host(h) { LiveScreens(host: c, words: fleet.forms) } else { unavailable }
        case .devices(let h, let wanted):
            if let c = host(h) { DevicesPage(host: c, wanted: wanted) } else { unavailable }
        case .browser(let h):
            if let c = host(h) { BrowserView(host: c).id(ObjectIdentifier(c.browser)) } else { unavailable }
        case .send(let h, let id):
            if let c = host(h), let t = c.terminals[id] { SendToAgent(host: c, terminal: t) } else { unavailable }
        case .asked(let asked): AskedSheet(asked: asked)
        case .talk: HeardBySheet()
        }
    }

    private var unavailable: some View {
        ContentUnavailableView("This session is no longer available", systemImage: "apple.terminal")
            .sheetTitle("Moonship")
    }

    /// In a sheet about the computer itself.
    private var removed: some View {
        ContentUnavailableView("This computer was removed", systemImage: MoreRow.computers.symbol)
            .sheetTitle("Moonship")
    }
}
