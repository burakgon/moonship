import LinkPresentation
import MoonshipBridge
import MoonshipLink
import SwiftUI
import WebKit

/// The computer's browser, over the whole screen. The address stands at the
/// foot; writing in it lists where one can go: the pages already open and the
/// servers that run on the computer. Where the system's bar stands in a
/// column, as on a Duo, the column holds Close, the page's menu and the two
/// ways through its history, and the page keeps clear of it. On a screen
/// without one the page has it all, and every control stands in the address's
/// row, so nothing lies along the top.
struct BrowserView: View {
    let host: Computer
    @Bindable var browser: Browser
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.toolbarVerticalEdge) private var barEdge
    @Environment(\.colorScheme) private var scheme
    @Environment(\.horizontalSizeClass) private var width
    /// What the system keeps free below the browser: its own room, or the keyboard.
    @State private var below: CGFloat = 0
    /// A tunnel takes long enough to say so.
    @State private var slow = false

    init(host: Computer) {
        self.host = host
        browser = host.browser
    }

    /// The bar's items stand in a column at the side of the screen.
    private var column: Bool { barEdge != nil }
    private var typing: Bool { browser.typed != nil }
    /// The page in sight: none while an address is written.
    private var page: Page? { typing ? nil : browser.current }
    private var finding: Bool { page?.finding == true }
    /// A page brings its own colours: a Duo's column beside it has them too.
    private var ground: Color {
        if let page, page.seen { Color(uiColor: page.ground) } else { Color(rgb: theme.background) }
    }

    var body: some View {
        Group {
            if let page {
                PageSight(page: page, dark: theme.isDark).id(page.id)
            } else {
                BrowserStart(host: host, browser: browser)
            }
        }
        .safeAreaBar(edge: .bottom, spacing: 0) { foot }
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.bottom } action: { below = $0 }
        // A page's own keyboard, and Find's, come over the foot: the page has the room.
        .ignoresSafeArea(page == nil ? [] : .keyboard, edges: .bottom)
        .background(ground.ignoresSafeArea())
        .navigationTitle("").navigationBarTitleDisplayMode(.inline)
        .toolbarBackground(.hidden, for: .navigationBar)
        .toolbarVisibility(column ? .automatic : .hidden, for: .navigationBar)
        .toolbar { bar }
        .tint(.primary)
        .inSystemInk {
            $0.alert(
                "Open tunnel?",
                isPresented: Binding(get: { browser.pending != nil }, set: { if !$0 { browser.pending = nil } }),
                presenting: browser.pending
            ) { asked in
                Button("Open Tunnel") { open(asked) }.keyboardShortcut(.defaultAction)
                Button("Cancel", role: .cancel) {}
            } message: { asked in
                Text("\(Site.place(asked.site.url)) is on \(fleet.computerName(host)).")
            }
        }
        .modifier(PageAsks(page: browser.pending == nil && browser.capture == nil ? page : nil))
        .fullScreenCover(item: picture) { capture in
            MarkupView(capture: capture, host: host, terminal: host.selectedTerminal)
                .preferredColorScheme(theme.isDark ? .dark : .light)
        }
        .task(id: browser.opening) {
            slow = false
            guard browser.opening != nil else { return }
            try? await Task.sleep(for: .milliseconds(400))
            if !Task.isCancelled { slow = true }
        }
    }

    /// The picture of a page that is being marked up. As the app is locked it
    /// goes with the browser, which the system tells as put away; nobody did
    /// that, and it comes back with the browser.
    private var picture: Binding<Capture?> {
        Binding(get: { browser.capture }, set: { if $0 != nil || !fleet.locked { browser.capture = $0 } })
    }

    // MARK: The column

    @ToolbarContentBuilder private var bar: some ToolbarContent {
        if column {
            ToolbarItem(placement: .cancellationAction) {
                Button("Close", systemImage: "xmark", action: close).accessibilityIdentifier("browser-close")
            }
            if let page {
                PageMenu { PageActions(page: page, browser: browser, host: host).equatable() }
                ToolbarItemGroup(placement: .bottomBar) {
                    Button("Back", systemImage: "chevron.backward") { page.web.goBack() }
                        .disabled(!page.back).accessibilityIdentifier("browser-back")
                    Button("Forward", systemImage: "chevron.forward") { page.web.goForward() }
                        .disabled(!page.next).accessibilityIdentifier("browser-forward")
                }
            }
        }
    }

    // MARK: The foot

    private var foot: some View {
        VStack(spacing: Measure.gap) {
            line
                // Its plane is the app's own, over whatever page.
                .environment(\.colorScheme, theme.isDark ? .dark : .light)
                .frame(maxWidth: column ? AddressButton.width : .infinity)
            row
        }
        .padding(.horizontal, Measure.edge).padding(.top, 6)
        .padding(.bottom, Measure.foot(below: below, column: column))
        .frame(maxWidth: .infinity)
        .background {
            if page == nil {
                FootGround()
            } else if width != .regular {
                PageFade(ground: ground)
            }
        }
        // Find's own bar stands in its place, without a keyboard as with one.
        .opacity(finding ? 0 : 1).allowsHitTesting(!finding).accessibilityHidden(finding)
        // A bar does not follow by itself when a page brings another appearance.
        .environment(\.colorScheme, scheme)
    }

    /// The address, and where no column holds them every other control.
    private var row: some View {
        HStack(spacing: Measure.gap) {
            if !column && !typing {
                GlassCircle("Close", systemImage: "xmark", action: close).accessibilityIdentifier("browser-close")
                    .background(under, in: .circle)
            }
            if !column, let page { PageHistory(page: page).background(under, in: .capsule) }
            if typing {
                AddressField(browser: browser)
                GlassCircle("Cancel", systemImage: "xmark") { browser.stopWriting() }
                    .keyboardShortcut(.cancelAction)
                    .accessibilityIdentifier("browser-cancel")
            } else {
                AddressButton(page: page) { browser.startWriting() }.background(under, in: .capsule)
            }
            if !column, let page {
                GlassCircleMenu("More", systemImage: "ellipsis") {
                    PageActions(page: page, browser: browser, host: host).equatable()
                }
                .accessibilityIdentifier("browser-menu")
                .background(under, in: .circle)
            }
        }
    }

    /// Behind each glass over a page: its lines are not read through the
    /// controls, and stay in sight around them.
    private var under: Color { page == nil ? .clear : ground.opacity(0.9) }

    /// What stands between the person and the page, one thing at a time, and
    /// the one way on.
    @ViewBuilder private var line: some View {
        if !host.online && (page == nil || page?.forward != nil) {
            reaching
        } else if let asked = browser.opening, browser.awaits(asked) {
            if slow { NetLine(.dialing, text: Text("Connecting to \(Site.place(asked.site.url))")) }
        } else if let refusal = browser.refusal {
            if let again = refusal.again {
                NetLine(
                    .failed, text: Text(verbatim: refusal.words), actionTitle: Text("Try Again"),
                    actionID: "browser-again"
                ) { open(again) }
            } else if typing {
                NetLine(.failed, text: Text(verbatim: refusal.words))
            } else {
                passing(Text(verbatim: refusal.words))
            }
        } else if let page, let trouble = page.trouble {
            switch trouble {
            case .ended:
                NetLine(
                    .failed, text: Text("Preview ended"), actionTitle: Text("Reopen"), actionID: "browser-reopen"
                ) { browser.reopen(page, on: host.ssh, direct: host.directDestination) }
            case .freed:
                NetLine(
                    .failed, text: Text("The page was closed to free memory"), actionTitle: Text("Reload"),
                    actionID: "browser-again"
                ) { page.reload() }
            case .file:
                passing(Text("This file can’t be shown here."))
            case .failed(let words):
                NetLine(
                    .failed, text: Text(verbatim: words), actionTitle: Text("Try Again"), actionID: "browser-again"
                ) { page.reload() }
            }
        }
    }

    /// What is said over a page with no way on goes by itself.
    private func passing(_ words: Text) -> some View {
        NetLine(.failed, text: words).task {
            try? await Task.sleep(for: NoticeLine.shown)
            if !Task.isCancelled { browser.forget() }
        }
    }

    /// The computer can't be reached now: neither its servers nor their pages.
    @ViewBuilder private var reaching: some View {
        let name = fleet.computerName(host)
        switch host.state {
        case .dialing:
            NetLine(.dialing, text: Text("Connecting to \(name)"))
        case .login:
            NetLine(
                .needsYou, text: Text("Sign-in needed"), actionTitle: Text("Sign In"), actionID: "browser-connect",
                action: connect)
        case .verify, .replaced:
            NetLine(
                .needsYou, text: Text(host.statusLabel), actionTitle: Text("Connect"), actionID: "browser-connect",
                action: connect)
        default:
            NetLine(
                .offline, text: Text("\(name) is offline"), actionTitle: Text("Connect"),
                actionID: "browser-connect", action: connect)
        }
    }

    /// Connects with the browser open; what needs a page of its own (a
    /// sign-in, an identity to check) takes its place.
    private func connect() {
        switch host.state {
        case .idle, .suspended, .stopped: host.connect()
        default: fleet.connect(host)
        }
    }

    private func open(_ asked: Browser.Opening) {
        browser.openTunnel(asked, on: host.ssh, direct: host.directDestination)
    }

    private func close() {
        browser.stopWriting()
        fleet.panel = nil
    }
}

// MARK: - The page

/// What the page in sight asks by its own script, in the system's alert: who
/// asks, and the words. Only an answer ends it.
private struct PageAsks: ViewModifier {
    let page: Page?
    @State private var shown = false

    func body(content: Content) -> some View {
        let question = page?.question
        // Its name stays while an answered alert goes.
        let name = question?.host ?? page?.place ?? ""
        content.inSystemInk {
            $0.alert(Text(verbatim: name), isPresented: $shown, presenting: question) { question in
                if question.kind == .writes { TextField("", text: Bindable(question).line) }
                if question.kind != .tells {
                    Button("OK") { page?.answer(question, question.line) }.keyboardShortcut(.defaultAction)
                }
                Button(question.kind == .tells ? "OK" : "Cancel", role: .cancel) { page?.answer(question, nil) }
            } message: { question in
                Text(verbatim: question.words)
            }
        }
        // The system shows none while the last one goes, as where a page asks
        // twice in a row, nor over a sheet: it comes once nothing is over the
        // page, and comes again, with what was written, where it was put away.
        .task(id: question.map(ObjectIdentifier.init)) {
            shown = false
            while let page, let question, page.question === question, !Task.isCancelled {
                if page.web.isUncovered {
                    shown = false
                    try? await Task.sleep(for: .milliseconds(20))
                    shown = true
                }
                try? await Task.sleep(for: .milliseconds(200))
            }
        }
    }
}

/// The page at the width its content has: beside a column's bar, and under
/// what lies above and below it, clear of both at its two ends.
private struct PageSight: View {
    let page: Page
    let dark: Bool

    var body: some View {
        GeometryReader { box in
            ZStack {
                if !page.blank {
                    WebPage(page: page, covered: box.safeAreaInsets, dark: dark)
                        .opacity(!page.drawn ? 0 : page.alive ? 1 : 0.45)
                }
                if let picture = page.picture {
                    Color.clear.overlay(alignment: .top) {
                        Image(uiImage: picture).resizable().scaledToFill().accessibilityHidden(true)
                    }
                    .clipped().opacity(0.45)
                }
            }
            .ignoresSafeArea(.container, edges: .vertical)
        }
        // The system's bar for Find tells no one when it is put away.
        .task(id: page.finding) {
            while page.finding, !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(200))
                page.foundOut()
            }
        }
        .onDisappear { page.stopFinding() }
    }
}

/// The web view a page keeps for as long as it is open, whatever is built
/// anew around it when the screen changes.
private struct WebPage: UIViewRepresentable {
    let page: Page
    /// What the bars cover of it at each end.
    let covered: EdgeInsets
    let dark: Bool

    final class Frame: UIView {
        override func layoutSubviews() {
            super.layoutSubviews()
            for view in subviews { view.frame = bounds }
        }
    }

    func makeUIView(context: Context) -> Frame { Frame() }

    func updateUIView(_ frame: Frame, context: Context) {
        let web = page.web
        if web.superview !== frame { frame.addSubview(web) }
        // The page is asked for in the app's own appearance. The bars follow
        // what it answers with, and so does Find's while it stands there.
        let style: UIUserInterfaceStyle = (page.finding ? !page.light : dark) ? .dark : .light
        if web.overrideUserInterfaceStyle != style { web.overrideUserInterfaceStyle = style }
        web.scrollView.contentInsetAdjustmentBehavior = .never
        // Lines that pass under the time are not read through it. The foot
        // has a fade of its own, which no picture of the page holds.
        web.scrollView.topEdgeEffect.style = .hard
        web.scrollView.bottomEdgeEffect.isHidden = true
        clear(web)
    }

    static func dismantleUIView(_ frame: Frame, coordinator: ()) {
        for view in frame.subviews { view.removeFromSuperview() }
    }

    /// The page starts and ends clear of the bars and passes under them; what
    /// it pins to its own edges stands beside them. By how much this changed,
    /// for the web view adds a keyboard's height to the same insets, and from
    /// what was asked for, for it rounds what it is given.
    private func clear(_ web: WKWebView) {
        let next = UIEdgeInsets(top: covered.top, left: 0, bottom: covered.bottom, right: 0)
        let was = page.covered
        guard was != next else { return }
        page.covered = next
        let scroll = web.scrollView
        let atTop = scroll.contentOffset.y <= 0.5 - was.top
        web.obscuredContentInsets = next
        scroll.contentInset.top += next.top - was.top
        scroll.contentInset.bottom += next.bottom - was.bottom
        scroll.verticalScrollIndicatorInsets.top += next.top - was.top
        scroll.verticalScrollIndicatorInsets.bottom += next.bottom - was.bottom
        if atTop { scroll.contentOffset.y = -next.top }
    }
}

/// Under the controls at its foot a page fades into its own ground.
private struct PageFade: View {
    let ground: Color

    var body: some View {
        LinearGradient(
            stops: [
                .init(color: ground.opacity(0), location: 0), .init(color: ground.opacity(0.85), location: 0.4),
                .init(color: ground, location: 0.7),
            ], startPoint: .top, endPoint: .bottom
        )
        .ignoresSafeArea(.all, edges: [.bottom, .trailing])
        .allowsHitTesting(false).accessibilityHidden(true)
    }
}

/// What can be done with the page in front. Kept apart from what changes
/// around it: an open menu closes when it is built anew.
private struct PageActions: View, Equatable {
    let page: Page
    let browser: Browser
    let host: Computer

    nonisolated static func == (one: Self, other: Self) -> Bool {
        one.page === other.page && one.browser === other.browser && one.host === other.host
    }

    var body: some View {
        Section {
            Button("Reload", systemImage: "arrow.clockwise") { page.reload() }
            Button("Find in Page", systemImage: "magnifyingglass") { page.find() }
            Toggle(
                "Desktop Site", systemImage: "desktopcomputer",
                isOn: Binding(get: { page.desktop }, set: { page.ask(desktop: $0) }))
        }
        .disabled(page.stopped)
        Section {
            Button("Share…", systemImage: "square.and.arrow.up", action: share)
            Button("Mark Up and Send to Agent", systemImage: "pencil.tip.crop.circle", action: markUp)
                .disabled(host.selectedTerminal == nil)
        }
        .disabled(page.stopped)
        Section {
            Button("Close Page", systemImage: "xmark", role: .destructive) { browser.close(page) }
        }
    }

    /// Opened by the page itself: the system's own link to its share sheet
    /// does nothing in the menu of a Duo's column.
    private func share() {
        page.stopFinding()
        let web = page.web
        guard let stage = sequence(first: web as UIResponder, next: \.next).first(where: { $0 is UIViewController })
        else { return }
        let shared = SharedPage(page.address, title: page.title.isEmpty ? page.place : page.title)
        let sheet = UIActivityViewController(activityItems: [shared], applicationActivities: nil)
        sheet.overrideUserInterfaceStyle = page.light ? .light : .dark
        // A wide screen asks where it belongs: at the column the menu is in.
        sheet.popoverPresentationController?.sourceView = web
        sheet.popoverPresentationController?.sourceRect = CGRect(
            x: web.bounds.maxX, y: page.covered.top, width: 0, height: web.bounds.height / 2)
        (stage as? UIViewController)?.present(sheet, animated: true)
    }

    /// What is seen of the page, without the strip at the top that holds the time.
    private func markUp() {
        let web = page.web
        let shot = WKSnapshotConfiguration()
        shot.rect = web.bounds.inset(by: UIEdgeInsets(top: page.covered.top, left: 0, bottom: 0, right: 0))
        Task {
            // Find's marks go from the page before its picture is taken.
            if page.stopFinding() { try? await Task.sleep(for: .milliseconds(350)) }
            guard let image = try? await web.takeSnapshot(configuration: shot) else { return }
            browser.capture = Capture(image: image)
        }
    }
}

/// A page's address as it is handed on, under the title it has here: asked by
/// the system, this phone would look for the computer's own address on itself.
private final class SharedPage: NSObject, UIActivityItemSource {
    let url: URL
    let title: String

    init(_ url: URL, title: String) {
        self.url = url
        self.title = title
    }

    func activityViewControllerPlaceholderItem(_ sheet: UIActivityViewController) -> Any { url }
    func activityViewController(
        _ sheet: UIActivityViewController, itemForActivityType type: UIActivity.ActivityType?
    ) -> Any? { url }
    func activityViewController(
        _ sheet: UIActivityViewController, subjectForActivityType type: UIActivity.ActivityType?
    ) -> String { title }
    func activityViewControllerLinkMetadata(_ sheet: UIActivityViewController) -> LPLinkMetadata? {
        let known = LPLinkMetadata()
        known.originalURL = url
        known.url = url
        known.title = title
        return known
    }
}

/// Back and Forward side by side, where no column holds them.
private struct PageHistory: View {
    let page: Page

    var body: some View {
        HStack(spacing: 0) {
            key("Back", "chevron.backward", "browser-back", page.back) { page.web.goBack() }
            key("Forward", "chevron.forward", "browser-forward", page.next) { page.web.goForward() }
        }
        .buttonStyle(.plain).padding(.horizontal, 4)
        .glassEffect(.regular.interactive(), in: .capsule)
    }

    private func key(
        _ name: LocalizedStringKey, _ symbol: String, _ id: String, _ ready: Bool, action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.body).imageScale(.large)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .frame(width: 40, height: Measure.target).contentShape(.rect)
        }
        .disabled(!ready)
        .accessibilityLabel(Text(name)).accessibilityIdentifier(id)
    }
}

// MARK: - The address

/// Where the person is, by host and port; a press opens the field. With no
/// page it is the field itself, waiting to be written in.
private struct AddressButton: View {
    /// On a wide screen an address is no wider than it reads.
    static let width: CGFloat = 440
    let page: Page?
    let write: () -> Void

    var body: some View {
        Button(action: write) {
            Group {
                if let page {
                    // The end of a long host says whose it is.
                    Text(verbatim: page.place).font(.callout).truncationMode(.head)
                        .frame(maxWidth: .infinity)
                } else {
                    HStack(spacing: Measure.gap) {
                        Image(systemName: "magnifyingglass").frame(width: 20)
                        Text("Address or port")
                        Spacer(minLength: 0)
                    }
                    .foregroundStyle(Ink.secondary)
                }
            }
            .lineLimit(1).minimumScaleFactor(0.75)
            // It holds as much as a bar does: larger text is shown when it is held.
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .padding(.horizontal, Measure.inset).frame(minHeight: Measure.target)
            .overlay(alignment: .bottomLeading) { if let page { PageProgress(page: page) } }
            .clipShape(.capsule).contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .accessibilityShowsLargeContentViewer { page.map { Text(verbatim: $0.place) } ?? Text("Address or port") }
        .glassEffect(.regular.interactive(), in: .capsule)
        .frame(maxWidth: Self.width)
        .accessibilityLabel(page == nil ? Text("Address or port") : Text("Address"))
        .accessibilityValue(Text(verbatim: page?.place ?? ""))
        .accessibilityIdentifier("browser-address")
    }
}

/// How far a page has come, along the foot of its address: from where the
/// foot is straight, so that the first of it is seen.
private struct PageProgress: View {
    let page: Page
    private static let round: CGFloat = 18

    var body: some View {
        GeometryReader { box in
            let whole = max(0, box.size.width - 2 * Self.round)
            Rectangle().fill(Brand.blue)
                .frame(width: whole * (page.loading ? max(0.12, page.progress) : 1), height: 2)
                .frame(maxHeight: .infinity, alignment: .bottom)
                .padding(.leading, Self.round)
        }
        .opacity(page.loading ? 1 : 0)
        .animation(.easeOut(duration: 0.25), value: page.progress)
        .animation(.easeOut(duration: 0.3), value: page.loading)
        .allowsHitTesting(false).accessibilityHidden(true)
    }
}

/// The address being written: whole and chosen at first, so that another
/// takes its place at once. What the person wrote is never chosen: built anew
/// as the screen folds, the field goes on at the end of it.
private struct AddressField: View {
    let browser: Browser
    @Environment(\.theme) private var theme
    @Environment(\.colorScheme) private var scheme
    @Environment(\.dynamicTypeSize) private var size
    @State private var selection: TextSelection?
    @FocusState private var focused: Bool

    /// A question about the address, or its tunnel, is under way.
    private var asked: Bool { browser.pending != nil || browser.opening != nil }

    var body: some View {
        HStack(spacing: Measure.gap) {
            if !size.isAccessibilitySize {
                Image(systemName: "magnifyingglass").foregroundStyle(Ink.secondary).frame(width: 20)
                    .accessibilityHidden(true)
            }
            TextField(
                text: Binding(get: { browser.typed ?? "" }, set: { browser.write($0) }), selection: $selection,
                prompt: Text("Address or port").foregroundStyle(Ink.secondary)
            ) { Text("Address or port") }
            .textInputAutocapitalization(.never).autocorrectionDisabled().keyboardType(.URL).submitLabel(.go)
            // The largest that stands whole in the field, with a host and its port in sight.
            .dynamicTypeSize(...DynamicTypeSize.accessibility1)
            .focused($focused)
            .onSubmit(go)
            .accessibilityIdentifier("browser-address")
        }
        .padding(.horizontal, Measure.inset).frame(minHeight: Measure.target)
        .glassEffect(.regular, in: .capsule)
        // The page's appearance goes with it a moment later; a keyboard called before that would keep it.
        .onChange(of: scheme == (theme.isDark ? .dark : .light), initial: true) { _, own in
            if own { focused = true }
        }
        .onChange(of: focused) { _, focused in
            guard focused, let typed = browser.typed, browser.untouched else { return }
            selection = TextSelection(range: typed.startIndex..<typed.endIndex)
        }
        // The question took the keyboard: answered no, or without a page, it comes back.
        .onChange(of: asked) { _, asked in if !asked { focused = true } }
    }

    private func go() {
        guard let typed = browser.typed, !typed.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            focused = true
            return
        }
        browser.visit(typed)
        if browser.typed != nil && !asked { focused = true }
    }
}

// MARK: - Where one can go

/// The pages already open, then the servers that run on the computer: shown
/// while there is no page, and while an address is written.
private struct BrowserStart: View {
    let host: Computer
    let browser: Browser
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.toolbarVerticalEdge) private var barEdge
    /// Asks again at once, not in its own time.
    @State private var attempt = 0

    private struct Reading: Equatable {
        let connection: UUID
        let active: Bool
        let attempt: Int
    }

    var body: some View {
        List {
            if !browser.pages.isEmpty {
                Section {
                    title(Text("Open Pages"), first: true)
                    ForEach(browser.pages) { row($0) }
                }
            }
            // Out of reach with nothing read before, the line over the address says so alone.
            if host.online || browser.servers != nil {
                Section {
                    title(Text("Servers Running on \(fleet.computerName(host))"), first: browser.pages.isEmpty)
                    servers
                }
            }
        }
        .listStyle(.plain).scrollContentBackground(.hidden)
        .environment(\.defaultMinListRowHeight, 1)
        .scrollDismissesKeyboard(.never)
        // A server begun meanwhile comes into the list by itself.
        .task(id: Reading(connection: host.connectionID, active: phase == .active && host.canInteract, attempt: attempt))
        {
            guard phase == .active && host.canInteract else { return }
            while !Task.isCancelled {
                await browser.readServers(on: host)
                try? await Task.sleep(for: .seconds(browser.serversUnread ? 20 : 4))
            }
        }
    }

    /// The name over a group. The first stands clear of the time where that is
    /// over it, and at the top where it stands in a column.
    private func title(_ name: Text, first: Bool) -> some View {
        name.font(.subheadline.weight(.semibold)).foregroundStyle(Ink.secondary)
            .titleRow(first: first && barEdge != nil).listRowBackground(Color.clear)
    }

    private func row(_ page: Page) -> some View {
        Button {
            browser.show(page)
        } label: {
            VStack(alignment: .leading, spacing: 2) {
                let address = Site.written(page.address)
                Text(verbatim: page.title.isEmpty ? address : page.title)
                    .lineLimit(size.isAccessibilitySize ? 3 : 1)
                if !page.title.isEmpty { self.address(address) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .modifier(StartRow())
        .swipeActions {
            Button("Close", systemImage: "xmark", role: .destructive) { browser.close(page) }.tint(.red)
        }
        .accessibilityAddTraits(page.id == browser.selected ? .isSelected : [])
        .accessibilityIdentifier("open-page")
    }

    @ViewBuilder private var servers: some View {
        if let servers = browser.servers {
            if servers.isEmpty { Text("None running.").foregroundStyle(Ink.secondary).modifier(StartRow()) }
            ForEach(servers) { row($0) }
        } else if browser.serversUnread {
            Text("Moonship couldn’t read the servers on this computer.").foregroundStyle(Ink.secondary)
                .modifier(StartRow())
            Button("Try Again") { attempt += 1 }.fontWeight(.semibold).foregroundStyle(Brand.blue).modifier(StartRow())
        } else {
            ProgressView().frame(maxWidth: .infinity, minHeight: Measure.target).modifier(StartRow())
        }
    }

    private func row(_ server: DevelopmentServer) -> some View {
        let page = browser.page(of: server)
        return Button {
            if let page { browser.show(page) } else { browser.visit("http://" + server.endpoint) }
        } label: {
            HStack(spacing: 12) {
                if !size.isAccessibilitySize {
                    Image(systemName: "globe").foregroundStyle(.secondary).frame(width: 24)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: server.runtime)
                    address(server.endpoint)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .disabled(page == nil && !host.online)
        .modifier(StartRow())
        .swipeActions {
            if page != nil {
                Button("Close Tunnel", systemImage: "xmark", role: .destructive) { browser.close(server) }
                    .tint(.red).accessibilityIdentifier("server-stop")
            }
        }
        .accessibilityIdentifier("running-server")
    }

    private func address(_ text: String) -> some View {
        // On one line, however large: broken anywhere, a port is not read as one.
        Text(verbatim: text).font(.footnote.monospaced()).foregroundStyle(Ink.secondary)
            .lineLimit(1).minimumScaleFactor(size.isAccessibilitySize ? 0.5 : 1).truncationMode(.middle)
    }
}

/// How a row of the start stands: at the page's margin, on the page's ground.
private struct StartRow: ViewModifier {
    func body(content: Content) -> some View {
        content
            .frame(minHeight: Measure.target - 16)
            .listRowInsets(EdgeInsets(top: 8, leading: Measure.margin, bottom: 8, trailing: Measure.margin))
            .listRowSeparator(.hidden, edges: .top)
            .listRowBackground(Color.clear)
    }
}
