import MoonshipBridge
import SwiftUI
import WebKit

struct PageView: UIViewRepresentable {
    let page: Page
    let fullScreen: Bool
    func makeUIView(context: Context) -> WKWebView { page.web }
    func updateUIView(_ uiView: WKWebView, context: Context) {
        // The full-screen frame already excludes the camera. Applying
        // the side bar inset again leaves a blank column in the webpage.
        let mode: UIScrollView.ContentInsetAdjustmentBehavior = fullScreen ? .never : .automatic
        if uiView.scrollView.contentInsetAdjustmentBehavior != mode {
            uiView.scrollView.contentInsetAdjustmentBehavior = mode
        }
    }
}

struct BrowserView: View {
    let host: Computer
    @Bindable var browser: Browser
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet
    @State private var address = ""
    @State private var selection: TextSelection?
    @State private var immersive = false
    let embedded: Bool
    @Environment(\.dismiss) private var dismiss
    @State private var replacement: UUID?
    @State private var finding = false
    @State private var groups = false
    @State private var keeping: Page?
    @State private var picking = false
    @State private var inspected: PickedElement?
    @State private var tools: Page?
    @State private var editing = false
    @State private var capture: Capture?
    @State private var recording: PageClip?
    @Environment(\.scenePhase) private var phase
    @FocusState private var focus: Bool

    init(host: Computer, embedded: Bool = false) {
        self.embedded = embedded
        self.host = host
        browser = host.browser
    }

    var body: some View {
        Group {
            if embedded {
                VStack(spacing: 0) {
                    HStack(spacing: 0) {
                        Button("Close preview", systemImage: "xmark") { browser.dockedTo = nil }
                            .frame(minWidth: 44, minHeight: 44)
                        if let page = browser.current {
                            Text(verbatim: page.title.isEmpty ? page.site.url.host ?? "" : page.title)
                                .font(.subheadline.weight(.semibold)).lineLimit(1)
                                .frame(maxWidth: .infinity, alignment: .leading)
                            pageMenu(page).frame(minWidth: 44, minHeight: 44)
                            newTab.frame(minWidth: 44, minHeight: 44)
                        }
                    }.labelStyle(.iconOnly).padding(.horizontal, 4).background(.bar)
                    surface
                }
            } else {
                surface.fullScreenSurface(immersive).sheetTitle("Browser")
            }
        }
        .background {
            if !embedded && !groups && inspected == nil && tools == nil && capture == nil && recording == nil
                && browser.pending == nil && browser.failure == nil
            {
                keyboardCommands
            }
        }
        .overlay(alignment: .topTrailing) {
            if immersive {
                FloatingControls { RestoreControls { immersive = false } }
            }
        }
        .toolbar(!embedded && browser.current != nil ? .hidden : .automatic, for: .navigationBar)
        .statusBarHidden(immersive)
        .persistentSystemOverlays(immersive ? .hidden : .automatic)
        .onChange(of: browser.instruction, initial: true) { _, action in
            if embedded, case .browser = fleet.panel { return }
            guard let action else { return }
            browser.instruction = nil
            perform(action)
        }
    }

    private func perform(_ action: Browser.Instruction) {
        immersive = false
        switch action {
        case .newTab, .address:
            replacement = action == .address ? browser.current?.id : nil
            address = action == .address ? browser.current?.address ?? "" : ""
            selection = address.isEmpty ? nil : TextSelection(range: address.startIndex..<address.endIndex)
            editing = true
            finding = false
            picking = false
            focus = true
        case .groups: groups = true
        case .find: finding.toggle()
        case .pick: picking.toggle()
        case .markup: if let page = browser.current { snapshot(page) }
        case .record:
            if let page = browser.current, page.recorder.clip == nil, !page.recorder.finishing, page.failure == nil {
                if page.recorder.started != nil { page.recorder.stop() } else { page.recorder.start(in: page.web) }
            }
        case .reopen: browser.reopen()
        case .inspector:
            focus = false
            editing = false
            tools = browser.current
        }
    }

    /// SwiftUI registers these shortcuts only while this sheet owns focus.
    /// An embedded preview leaves the workspace's terminal bindings intact.
    private var keyboardCommands: some View {
        ZStack {
            Button("Open URL") { perform(.address) }.keyboardShortcut("l")
            Button("New browser tab") { perform(.newTab) }.keyboardShortcut("t")
            Button("Reopen last tab") { perform(.reopen) }.keyboardShortcut("t", modifiers: [.command, .shift])
            Button("Focus terminal") { dismiss() }.keyboardShortcut("b", modifiers: [.command, .option])
            Button("Hide browser") {
                browser.dockedTo = nil
                dismiss()
            }.keyboardShortcut("b", modifiers: [.command, .shift])
            if let page = browser.current {
                Button("Close tab") { browser.close(page) }.keyboardShortcut("w")
                Button("Find on page") { perform(.find) }.keyboardShortcut("f")
                Button("Reload") { page.web.reload() }.keyboardShortcut("r")
                Button("Inspect page") { perform(.inspector) }.keyboardShortcut("i", modifiers: [.option, .command])
                Button("Inspect page") { perform(.inspector) }.keyboardShortcut("ı", modifiers: [.option, .command])
                Button("Capture and mark up") { perform(.markup) }.keyboardShortcut("m", modifiers: [.shift, .command])
                Button("Zoom page") { zoomPage() }.keyboardShortcut(.return, modifiers: [.command, .shift])
                Button("Next tab") { browser.switchPage(by: 1) }.keyboardShortcut(.tab, modifiers: .control)
                Button("Previous tab") { browser.switchPage(by: -1) }.keyboardShortcut(
                    .tab, modifiers: [.control, .shift])
                ForEach(1...9, id: \.self) { number in
                    Button("Tab \(number)") {
                        let slot = number == 9 ? browser.pages.count - 1 : number - 1
                        if browser.pages.indices.contains(slot) { browser.selected = browser.pages[slot].id }
                    }.keyboardShortcut(KeyEquivalent(Character(String(number))))
                }
            }
        }.frame(width: 0, height: 0).clipped().accessibilityHidden(true).allowsHitTesting(false)
    }

    private func zoomPage() {
        guard !embedded, let page = browser.current, page.recorder.started == nil else { return }
        editing = false
        picking = false
        finding = false
        focus = false
        immersive.toggle()
    }

    private var newTab: some View {
        Button("New tab", systemImage: "plus") { perform(.newTab) }
            .accessibilityIdentifier("browser-new-tab")
    }

    private var surface: some View {
        VStack(spacing: 0) {
            if !immersive && !editing && browser.pages.count > 1 { tabs }
            if let page = browser.current {
                if finding { WebSearch(page: page, presented: $finding).id(page.id) }
                content(page)
                if !immersive {
                    if editing { location } else { controls(page) }
                }
            } else {
                ScrollView {
                    VStack(spacing: 22) {
                        ProjectStart(host: host, browser: browser)
                        desktopTabs
                        if !browser.closed.isEmpty {
                            Button("Reopen last tab", systemImage: "arrow.uturn.backward") { browser.reopen() }
                        }
                        if host.profile.savedTabs?.isEmpty == false {
                            tabGroups
                        }
                        bookmarkRows
                    }.frame(maxWidth: 470).padding(.horizontal, 22).padding(.vertical, 16)
                }.scrollDismissesKeyboard(.interactively)
                location
            }
        }
        .overlay { if browser.loading { ProgressView().padding(18).glassEffect() } }
        .alert(
            "Open a private preview?",
            isPresented: Binding(
                get: { browser.pending != nil },
                set: { if !$0 { browser.pending = nil } }), presenting: browser.pending
        ) { site in
            Button("Open tunnel") { browser.preview(site, on: host.ssh, direct: host.directDestination) }.disabled(
                !host.canInteract)
            Button("Cancel", role: .cancel) {}
        } message: { site in
            Text(
                "Forward port \(String(site.port)) from \(host.profile.name) to this device while the tab is open. After a brief interruption, the tunnel can resume on the same verified computer."
            )
        }
        .alert(
            "Browser", isPresented: Binding(get: { browser.failure != nil }, set: { if !$0 { browser.failure = nil } })
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: browser.failure ?? "")
        }
        .confirmationDialog(
            "Close the other tabs?", isPresented: Binding(get: { keeping != nil }, set: { if !$0 { keeping = nil } }),
            titleVisibility: .visible, presenting: keeping
        ) { page in
            Button("Close other tabs", role: .destructive) { browser.keepOnly(page) }
        } message: { _ in
            Text("This stops their private previews and discards any unsaved page changes.")
        }
        .sheet(isPresented: $groups) {
            NavigationStack { TabGroups(host: host, browser: browser) }
        }
        .fullScreenCover(item: $capture) { item in
            MarkupView(capture: item, host: host, terminal: host.selectedTerminal, resumable: true)
        }
        .sheet(item: $recording) { item in
            NavigationStack {
                MovieReview(clip: item, host: host, terminal: host.selectedTerminal) {
                    browser.pages.first { $0.recorder.clip === item }?.recorder.discard()
                }
            }
        }
        .onChange(of: browser.current?.recorder.clip?.id) { _, id in
            if let id, let clip = browser.current?.recorder.clip, clip.id == id, phase == .active { recording = clip }
        }
        .onChange(of: browser.current?.recorder.failure) { _, message in
            if let message {
                browser.failure = message
                browser.current?.recorder.failure = nil
            }
        }
        .onChange(of: phase) { _, new in
            if new != .active { browser.current?.recorder.stop() }
        }
        .onDisappear { if capture == nil { browser.current?.recorder.stop() } }
        .sheet(item: $tools) { page in
            NavigationStack { PageInspector(page: page) }
        }
        .sheet(item: $inspected) { data in
            NavigationStack { ElementInfo(data: data, terminal: host.selectedTerminal) }
        }
        .onChange(of: browser.selected) { _, _ in
            immersive = false
            selection = nil
            editing = false
            focus = false
            address = ""
            finding = false
            picking = false
            replacement = nil
        }
    }

    private var tabGroups: some View {
        Button("Tab groups", systemImage: "rectangle.stack") { groups = true }.accessibilityIdentifier("tab-groups")
    }

    @ViewBuilder private var bookmarkRows: some View {
        ForEach(host.profile.bookmarks ?? [], id: \.absoluteString) { url in
            Button {
                browser.open(url)
            } label: {
                Label(url.host ?? url.absoluteString, systemImage: "bookmark")
                    .lineLimit(1).truncationMode(.middle)
            }.accessibilityIdentifier("browser-bookmark")
        }
    }

    private func dock(_ position: Browser.Dock) {
        browser.dock = position
        browser.dockedTo = host.selected
        if !embedded { dismiss() }
    }

    @ViewBuilder private var desktopTabs: some View {
        if host.profile.mode == .moonship, let id = host.selected {
            Button("Open with OpenScreens", systemImage: "display.2") { fleet.panel = .desktop(host.id) }
            if host.canRequestVideo {
                Button("Live browser windows", systemImage: "play.rectangle") { fleet.panel = .live(host.id, .browser) }
            }
            Button("Desktop tabs", systemImage: "display") { fleet.panel = .desktopTabs(host.id, id) }
                .disabled(!host.canInteract).accessibilityIdentifier("desktop-tabs")
        }
    }

    private func pageMenu(_ page: Page) -> some View {
        @Bindable var page = page
        return Menu {
            ControlGroup {
                Button("Forward", systemImage: "chevron.right") { page.web.goForward() }.disabled(!page.next)
                reload(page)
                Button("Find on page", systemImage: "magnifyingglass") { finding.toggle() }
            }
            Menu("Tabs", systemImage: "square.on.square") {
                tabGroups
                if !browser.closed.isEmpty {
                    Button("Reopen last tab", systemImage: "arrow.uturn.backward") { browser.reopen() }
                }
                if browser.pages.count > 1 { tabActions(page) }
                Button("Close tab", systemImage: "xmark", role: .destructive) { browser.close(page) }
            }.accessibilityIdentifier("page-tabs")
            Menu("Layout", systemImage: "rectangle.split.2x1") {
                if !embedded && page.recorder.started == nil {
                    Button("Zoom page", systemImage: "arrow.up.left.and.arrow.down.right") { zoomPage() }
                }
                ForEach(Browser.Dock.allCases, id: \.self) { side in
                    Button(side.label, systemImage: side.symbol) { dock(side) }
                }
                if browser.dockedTo != nil {
                    Button("Undock", systemImage: "rectangle") { browser.dockedTo = nil }
                }
                Menu("Viewport", systemImage: "rectangle.dashed") {
                    Picker("Width", selection: $page.viewport) {
                        Text("Fit").tag(CGFloat.zero)
                        Text("Compact • 320").tag(CGFloat(320))
                        Text("Phone • 390").tag(CGFloat(390))
                        Text("Tablet • 768").tag(CGFloat(768))
                        Text("Desktop • 1280").tag(CGFloat(1280))
                    }
                    Picker("Zoom", selection: $page.zoom) {
                        ForEach([75, 90, 100, 110, 125, 150, 175, 200], id: \.self) { zoom in
                            Text(verbatim: String(zoom) + "%").tag(CGFloat(zoom) / 100)
                        }
                    }
                }
                Button(page.desktop ? "Use default site" : "Request desktop site", systemImage: "desktopcomputer") {
                    page.desktop.toggle()
                    page.web.reload()
                }
            }
            if host.profile.mode == .moonship, host.selected != nil {
                Menu("Computer", systemImage: "desktopcomputer") { desktopTabs }
                    .accessibilityIdentifier("page-computer")
            }
            Divider()
            Button("Inspect page", systemImage: "hammer") { perform(.inspector) }
                .accessibilityIdentifier("inspect-page")
            Button(picking ? "Stop picking" : "Pick element", systemImage: "scope") { picking.toggle() }
            Menu("Capture and share", systemImage: "camera.viewfinder") {
                Button("Capture and mark up", systemImage: "pencil.tip.crop.circle") { snapshot(page) }
                if page.recorder.started != nil {
                    Button("Stop recording", systemImage: "stop.circle.fill") { page.recorder.stop() }
                } else if let saved = page.recorder.clip {
                    Button("Review recording", systemImage: "play.rectangle") { recording = saved }
                    Button("Record again", systemImage: "record.circle") { page.recorder.start(in: page.web) }
                        .disabled(page.recorder.finishing || page.failure != nil)
                } else {
                    Button("Record page", systemImage: "record.circle") { page.recorder.start(in: page.web) }
                        .accessibilityIdentifier("record-page")
                        .disabled(page.recorder.finishing || page.failure != nil)
                }
                if let saved = page.capture {
                    Button("Resume mark up", systemImage: "pencil.and.scribble") { capture = saved }
                }
                if let url = page.displayURL { ShareLink(item: url) }
            }.accessibilityIdentifier("page-capture")
            if page.displayURL != nil || host.profile.bookmarks?.isEmpty == false {
                Menu("Bookmarks", systemImage: "book") {
                    if let url = page.displayURL {
                        let exists = host.profile.bookmarks?.contains(url) == true
                        Button(
                            exists ? "Remove bookmark" : "Bookmark this page",
                            systemImage: exists ? "bookmark.slash" : "bookmark"
                        ) {
                            var list = host.profile.bookmarks ?? []
                            if exists { list.removeAll { $0 == url } } else { list.insert(url, at: 0) }
                            host.profile.bookmarks = Array(list.prefix(100))
                            host.changed?()
                        }
                    }
                    if host.profile.bookmarks?.isEmpty == false {
                        Divider()
                        bookmarkRows
                    }
                }
            }
        } label: {
            Label("Page options", systemImage: "ellipsis")
                .labelStyle(.iconOnly).frame(minWidth: 44, minHeight: 44).contentShape(.rect)
        }
        .accessibilityIdentifier("page-options")
    }

    private func pickOverlay(_ page: Page) -> some View {
        GeometryReader { proxy in
            ZStack(alignment: .top) {
                Color.clear.contentShape(.rect)
                    .onTapGesture { point in
                        let x = point.x / max(1, proxy.size.width)
                        let y = point.y / max(1, proxy.size.height)
                        picking = false
                        Task {
                            do { inspected = try await page.pick(x: x, y: y) } catch {
                                browser.failure = error.localizedDescription
                            }
                        }
                    }
                Button("Cancel pick", systemImage: "xmark") { picking = false }
                    .buttonStyle(.glass).padding(10)
            }.overlay { Rectangle().strokeBorder(theme.tint, lineWidth: 2).allowsHitTesting(false) }
        }
    }

    @ViewBuilder
    private func tabActions(_ page: Page) -> some View {
        if let url = page.displayURL {
            Button("Duplicate tab", systemImage: "plus.square.on.square") { browser.open(url) }
                .disabled(browser.pages.count >= Browser.pageLimit)
        }
        Button("Move tab left", systemImage: "arrow.left") { browser.shift(page, by: -1) }
            .disabled(browser.pages.first === page)
        Button("Move tab right", systemImage: "arrow.right") { browser.shift(page, by: 1) }
            .disabled(browser.pages.last === page)
        Button("Close other tabs", systemImage: "xmark.rectangle", role: .destructive) { keeping = page }
    }

    private var tabs: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal) {
                HStack(spacing: 6) {
                    ForEach(browser.pages) { page in
                        HStack(spacing: 4) {
                            Button {
                                browser.selected = page.id
                            } label: {
                                Text(verbatim: page.title.isEmpty ? page.site.url.host ?? page.address : page.title)
                                    .font(.subheadline).lineLimit(1).frame(maxWidth: 152, minHeight: 44)
                            }.buttonStyle(.plain)
                                .accessibilityIdentifier("select-browser-tab")
                                .accessibilityAddTraits(page.id == browser.selected ? .isSelected : [])
                                .contextMenu { tabActions(page) }
                                .draggable("page-" + page.id.uuidString)
                                .dropDestination(for: String.self) { values, _ in
                                    guard let token = values.first, token.hasPrefix("page-"),
                                        let source = UUID(uuidString: String(token.dropFirst(5)))
                                    else { return false }
                                    return browser.move(source, to: page.id)
                                }
                            Button("Close tab", systemImage: "xmark") { browser.close(page) }
                                .labelStyle(.iconOnly).font(.caption).buttonStyle(IconAction())
                                .contentShape(.rect)
                                .accessibilityIdentifier("close-browser-tab")
                                .accessibilityHint(Text(verbatim: page.label))
                        }
                        .padding(.leading, 14).padding(.trailing, 4)
                        .background(
                            browser.selected == page.id ? theme.tint.opacity(0.16) : Color.secondary.opacity(0.08),
                            in: .capsule
                        )
                        .id(page.id)
                    }
                }.padding(.horizontal, 12).padding(.vertical, 6)
            }
            .scrollIndicators(.hidden)
            .onChange(of: browser.selected, initial: true) { _, id in if let id { proxy.scrollTo(id, anchor: .center) }
            }
        }
    }

    /// Keep a single address bar at the keyboard edge. Editing replaces
    /// the idle controls without taking space above the page too.
    private var location: some View {
        HStack(spacing: 5) {
            HStack(spacing: 7) {
                Image(systemName: "globe").foregroundStyle(theme.muted).accessibilityHidden(true)
                TextField("URL or port", text: $address, selection: $selection)
                    .literalInput().keyboardType(.URL).focused($focus)
                    .onSubmit(navigate).submitLabel(.go).accessibilityIdentifier("browser-address")
                if !address.isEmpty {
                    Button("Clear", systemImage: "xmark.circle.fill") {
                        selection = nil
                        address = ""
                        focus = true
                    }.labelStyle(.iconOnly).foregroundStyle(theme.muted).buttonStyle(IconAction())
                        .accessibilityIdentifier("browser-address-clear")
                }
            }
            .padding(.leading, 13).padding(.trailing, 3).frame(minHeight: 44)
            .background(.quinary, in: .capsule)
            Button("Go", systemImage: "arrow.right.circle.fill", action: navigate)
                .labelStyle(.iconOnly).font(.title2).buttonStyle(IconAction())
                .disabled(address.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                .accessibilityIdentifier("browser-go")
            if editing || focus {
                Button("Cancel", systemImage: "xmark") {
                    focus = false
                    editing = false
                    replacement = nil
                    selection = nil
                    address = ""
                }.labelStyle(.iconOnly).buttonStyle(IconAction())
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
        .padding(.horizontal, 10).padding(.vertical, 5).background(.bar)
        .onAppear { if editing { focus = true } }
    }

    private func navigate() {
        browser.visit(address, replacing: replacement)
        replacement = nil
        editing = false
        focus = false
    }

    @ViewBuilder private func content(_ page: Page) -> some View {
        if let failure = page.failure {
            RetryNotice(error: failure) {
                if page.forward?.active == false {
                    let url = page.displayURL ?? page.site.url
                    browser.close(page)
                    browser.open(url)
                } else {
                    page.failure = nil
                    if page.web.url != nil {
                        page.web.reload()
                    } else {
                        let url = page.site.url
                        browser.close(page)
                        browser.open(url)
                    }
                }
            }
        } else {
            GeometryReader { geometry in
                let size = geometry.size
                let viewport = page.viewport > 0 ? page.viewport : max(1, size.width)
                let scale = max(0.05, min(1, size.width / viewport))
                PageView(page: page, fullScreen: immersive).id(page.id)
                    .frame(width: viewport, height: max(1, size.height / scale))
                    .overlay { if picking { pickOverlay(page) } }
                    .scaleEffect(scale, anchor: .center)
                    .position(x: size.width / 2, y: size.height / 2)
            }.clipped().background(theme.backdrop)
        }
    }

    /// A loaded page has one toolbar, at the keyboard edge. Preserve
    /// fixed positions for the most common controls as the page loads.
    private func controls(_ page: Page) -> some View {
        GeometryReader { proxy in
            let roomy = proxy.size.width >= (embedded ? 302 : 464)
            HStack(spacing: 1) {
                if !embedded {
                    Button("Close", systemImage: "xmark") { dismiss() }
                        .buttonStyle(IconAction()).accessibilityIdentifier("browser-close")
                }
                if let started = page.recorder.started {
                    Button {
                        page.recorder.stop()
                    } label: {
                        HStack(spacing: 4) {
                            Image(systemName: "stop.circle.fill").font(.title3)
                            Text(started, style: .timer).monospacedDigit().font(.subheadline.bold())
                        }.foregroundStyle(StatusInk.error.color).frame(minWidth: 78, minHeight: 44)
                            .contentShape(.rect)
                    }
                    .accessibilityLabel("Stop recording").accessibilityIdentifier("stop-recording")
                } else if page.recorder.finishing {
                    ProgressView().frame(width: 78, height: 44)
                } else {
                    Button("Back", systemImage: "chevron.left") { page.web.goBack() }
                        .buttonStyle(IconAction()).disabled(!page.back)
                    if roomy {
                        Button("Forward", systemImage: "chevron.right") { page.web.goForward() }
                            .buttonStyle(IconAction()).disabled(!page.next)
                    }
                }
                Button {
                    perform(.address)
                } label: {
                    HStack(spacing: 6) {
                        if page.forward?.active == true {
                            Image(systemName: "point.3.connected.trianglepath.dotted")
                                .foregroundStyle(theme.tint).accessibilityHidden(true)
                        }
                        Text(verbatim: page.displayURL?.host ?? page.address).lineLimit(1).truncationMode(.middle)
                            .font(.subheadline)
                        if page.loading { ProgressView().controlSize(.small) }
                    }.padding(.horizontal, 8).frame(maxWidth: .infinity, minHeight: 44)
                        .background(.quinary, in: .capsule).contentShape(.capsule)
                }.buttonStyle(.plain).accessibilityIdentifier("browser-location")
                if roomy || embedded {
                    reload(page).buttonStyle(IconAction())
                }
                if !embedded {
                    newTab.buttonStyle(IconAction())
                    if page.recorder.started == nil {
                        Button("Full screen", systemImage: "arrow.up.left.and.arrow.down.right") { zoomPage() }
                            .buttonStyle(IconAction()).accessibilityIdentifier("browser-fullscreen")
                    }
                    pageMenu(page)
                }
            }
            .labelStyle(.iconOnly).padding(.horizontal, 5).padding(.vertical, 4).background(.bar)
        }.frame(height: 52)
    }

    private func reload(_ page: Page) -> some View {
        Button {
            if page.loading {
                page.web.stopLoading()
                page.loading = false
            } else {
                page.web.reload()
            }
        } label: {
            if page.loading {
                Label("Stop", systemImage: "xmark")
            } else {
                Label("Reload", systemImage: "arrow.clockwise")
            }
        }
    }

    private func snapshot(_ page: Page) {
        Task {
            do {
                let image = try await page.web.takeSnapshot(configuration: nil)
                guard browser.current === page else { return }
                let result = Capture(image: image)
                page.capture = result
                capture = result
            } catch { browser.failure = error.localizedDescription }
        }
    }
}
