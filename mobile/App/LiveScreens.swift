import MoonshipLink
import SwiftUI

extension SharedSurface.Kind {
    /// The groups in the order they are listed: what holds the rest first.
    static let listed: [Self] = [.display, .window, .browser, .simulator]

    var icon: String {
        switch self {
        case .display: "display"
        case .window: "macwindow"
        case .browser: "globe"
        case .simulator: "iphone"
        }
    }
    var heading: LocalizedStringKey {
        switch self {
        case .display: "Screens"
        case .window: "Windows"
        case .browser: "Browser Pages"
        case .simulator: "Simulators"
        }
    }
}

/// A computer's screens, windows, browser pages and simulators, and the one
/// that is watched. On a narrow screen a row opens over the list, on a wide
/// one beside it; while the Mac is controlled the picture has it all.
///
/// The list and the viewer are one page to the end: what is watched is kept
/// here, so a fold or a turn only lays it out anew.
struct LiveScreens: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    @Environment(\.horizontalSizeClass) private var width
    @State private var model: LiveScreensModel
    @State private var shown = NavigationSplitViewVisibility.all
    @State private var column = NavigationSplitViewColumn.sidebar
    /// The list went as the picture took the whole screen, and comes back
    /// once that is over.
    @State private var aside = false
    /// The list's width on a device held like a book: up to its hinge.
    @State private var hinge: CGFloat?
    @State private var query = ""
    @State private var pairing = false
    /// The viewer has slid in over the list, and does not slide out.
    @State private var rested = false

    init(host: Computer, words: FormWords) {
        self.host = host
        _model = State(initialValue: LiveScreensModel(host: host, words: words))
    }

    private var wide: Bool { width == .regular }
    private var awake: Bool { phase != .background }

    /// The picture has a wide screen to itself: a finger on it is the Mac's,
    /// or everything else was put away.
    private var alone: Bool { model.playback.controlling || model.isBare }

    /// Why nothing is listed. A wide screen shows that over its whole width.
    private var signed: Bool {
        switch model.page {
        case .list, .reading: false
        case .unpaired, .refused, .away, .silent, .off, .permission, .nothing: model.choice == nil
        }
    }

    /// The list is in front of what was watched.
    private var left: Bool { !wide && column == .sidebar && model.choice != nil }

    private var visibility: Binding<NavigationSplitViewVisibility> {
        Binding(
            get: { aside || signed ? .detailOnly : shown },
            set: { visibility in
                // By the list's own button, or a finger that pulls it in.
                guard !alone, !signed else { return }
                if visibility != .detailOnly { aside = false }
                shown = visibility
            })
    }

    /// When the list is asked for by itself: at first, and whenever the
    /// computer or the key to it is another, or can be reached again.
    private struct Reach: Equatable {
        let connection: UUID
        let key: DirectAccess?
        let reachable: Bool
    }

    var body: some View {
        let run = model.run(awake: awake)
        NavigationSplitView(columnVisibility: visibility, preferredCompactColumn: $column) {
            page.modifier(Bar(close: { dismiss() }))
                .toolbar(removing: alone || signed ? .sidebarToggle : nil)
                .environment(\.wordsGround, wide ? .column : .page)
                .navigationSplitViewColumnWidth(min: hinge ?? 300, ideal: hinge ?? 340, max: hinge ?? 380)
        } detail: {
            NavigationStack { detail }
                .navigationSplitViewColumnWidth(min: 320, ideal: 640)
        }
        .navigationSplitViewStyle(.balanced)
        .tint(.primary)
        .environment(\.onSystemGround, true)
        // The clock stands over the picture, and so does the list beside it.
        // One that slides away under the viewer keeps its look till it is gone.
        .preference(key: DarkCover.self, value: model.choice != nil && (wide || rested))
        // Said here: the system asks no page inside the columns for its clock.
        .statusBarHidden(model.isBare)
        .persistentSystemOverlays(model.isBare ? .hidden : .automatic)
        .onGeometryChange(for: CGFloat?.self) { proxy in
            proxy.reservedRegions(kind: .division)
                .first { $0.isActive && $0.frame.height > $0.frame.width }
                .flatMap { $0.frame.minX > 200 ? $0.frame.minX.rounded(.down) : nil }
        } action: {
            hinge = $0
        }
        .task(
            id: Reach(
                connection: host.connectionID, key: host.profile.activeDirect,
                reachable: awake && host.canRequestVideo)
        ) {
            guard awake, host.canRequestVideo else { return }
            await model.refresh()
            guard !Task.isCancelled else { return }
            model.reached()
            #if DEBUG && targetEnvironment(simulator)
                await openFixture()
            #endif
        }
        .task(id: run) { await model.play(run) }
        // Allowed or opened on the Mac, it is shown by itself.
        .task(id: awake && model.waits) {
            while awake, model.waits {
                guard (try? await Task.sleep(for: .seconds(3))) != nil else { return }
                await model.refresh(quietly: true)
            }
        }
        // The picture stands still: whether the window is still there.
        .task(id: model.doubts) {
            var pause = Duration.milliseconds(300)
            while model.doubts {
                guard (try? await Task.sleep(for: pause)) != nil else { return }
                await model.look()
                guard !model.playback.live else { return }
                pause = .seconds(2)
            }
        }
        .onChange(of: model.choice?.viewer) { _, viewer in if viewer != nil { column = .detail } }
        // Back, by the button or a swipe. The picture goes with its page.
        .onChange(of: left) { _, left in if left { model.releaseControl() } }
        .task(id: left) {
            guard left, (try? await Task.sleep(for: .milliseconds(500))) != nil else { return }
            model.leave()
        }
        .onChange(of: alone) { _, alone in
            // Control that was taken away leaves the page as it is, to read
            // what happened. The list is a press away.
            aside = alone || model.playback.controlNotice != nil
        }
        // The phone does not lock over what is being watched.
        .onChange(of: model.playback.live && phase == .active, initial: true) { _, watching in
            UIApplication.shared.isIdleTimerDisabled = watching
        }
        .onDisappear {
            UIApplication.shared.isIdleTimerDisabled = false
            model.leave()
        }
        .sheet(isPresented: $pairing) {
            NavigationStack { DirectSettings(host: host).modifier(ClosesWith(close: { pairing = false })) }
                .addsOver().overSheet()
        }
    }

    /// From the viewer to the list, wherever that is.
    private func back() {
        guard wide else {
            column = .sidebar
            return
        }
        model.playback.controlNotice = nil
        if model.playback.controlling { model.releaseControl() }
        aside = false
        shown = .all
    }

    #if DEBUG && targetEnvironment(simulator)
        private func openFixture() async {
            guard model.choice == nil, let id = LiveFixture.source,
                let surface = model.catalog?.sources.first(where: { $0.id == id })
            else { return }
            let delay = Int(ProcessInfo.processInfo.environment["MS_WINDOW_DELAY"] ?? "") ?? 0
            if delay > 0 { try? await Task.sleep(for: .milliseconds(min(delay, 3000))) }
            guard !Task.isCancelled else { return }
            model.choose(surface)
            await LiveFixture.goOn(in: model)
        }
    #endif

    // MARK: What a row opens

    @ViewBuilder private var detail: some View {
        if model.choice != nil {
            LiveViewer(
                model: model, beside: wide && visibility.wrappedValue != .detailOnly, back: back,
                pair: { pairing = true }
            )
            .background { Rest { rested = $0 }.frame(width: 0, height: 0) }
        } else if wide, signed {
            page.modifier(Bar(close: { dismiss() }))
        } else if !wide {
            // The black of the viewer that is just going.
            Color.black.ignoresSafeArea()
        } else if model.page == .list {
            ContentUnavailableView("Choose a screen or a window", systemImage: "display")
        }
    }

    // MARK: The list

    @ViewBuilder private var page: some View {
        let page = model.page
        Group {
            switch page {
            case .list: rows
            case .reading:
                ProgressView().accessibilityLabel("Connecting")
            case .unpaired:
                LiveSign(.unpaired, computer: host) {
                    if host.profile.supportsDirect { LivePair { pairing = true } }
                }
            case .refused: LiveSign(.refused, computer: host) { LivePair { pairing = true } }
            case .silent:
                LiveSign(.silent, computer: host) {
                    Button("Try Again") { Task { await model.refresh() } }.quietWay()
                        .accessibilityIdentifier("live-again")
                }
            case .off: LiveSign(.off, computer: host)
            case .permission: LiveSign(.permission, computer: host)
            case .nothing: LiveSign(.nothing, computer: host)
            // The way to reach it is at the foot, and that it is being
            // reached. With no view at all there were no foot and no bar.
            case .away: if host.state == .dialing { Color.clear } else { LiveSign(.away, computer: host) }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .searchUnderTitle()
        .safeAreaBar(edge: .bottom, spacing: 0) {
            if away {
                AwayLine(host: host)
                    .padding(.horizontal, Measure.margin).padding(.top, 6).padding(.bottom, Measure.gap)
            }
        }
    }

    /// Paired, and out of reach for now.
    private var away: Bool {
        switch model.page {
        case .away: true
        case .list, .nothing: !host.canRequestVideo && !host.online
        default: false
        }
    }

    private var rows: some View {
        let term = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let found = (model.catalog?.sources ?? []).filter {
            term.isEmpty || $0.name.localizedStandardContains(term) || $0.title.localizedStandardContains(term)
        }
        let listed = SharedSurface.Kind.listed.filter { kind in found.contains { $0.kind == kind } }
        return List {
            if model.trouble == .silent, !away {
                let name = fleet.computerName(host)
                NetLine(
                    model.asking ? .dialing : .failed,
                    text: model.asking ? Text("Connecting to \(name)") : Text("\(name) did not answer"),
                    actionTitle: model.asking ? nil : Text("Try Again"), actionID: "live-again"
                ) { Task { await model.refresh() } }
                .planeRow()
            }
            ForEach(listed, id: \.self) { kind in
                // A header would come over the line at the foot.
                Section {
                    // Another row as it comes first: a list may keep the height
                    // of one whose room alone is another.
                    TitleRow(kind.heading, first: kind == listed.first, close: true).id(kind == listed.first)
                    ForEach(found.filter { $0.kind == kind }) { row($0) }
                }
            }
        }
        .listStyle(.plain)
        // Before what lies over it: written after, it would be the name of that too.
        .accessibilityIdentifier("live-list")
        // The names of the groups are lower than the rows.
        .environment(\.defaultMinListRowHeight, 1)
        .overlay {
            if found.isEmpty { EmptySearch("No matching screens", text: $query, id: "live") }
        }
        .searchable(
            text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Find a screen or window"
        )
        .background { SearchFieldName(id: "live-search").frame(width: 0, height: 0) }
        .clearTop()
        .scrollDismissesKeyboard(.immediately)
        // Outlives the row it was pulled from: the answer may replace it.
        .refreshable { await Task { await model.refresh() }.value }
    }

    private func row(_ surface: SharedSurface) -> some View {
        let lit = wide && model.choice?.surface.id == surface.id
        return Button {
            // The search stays as it was typed; only its keyboard goes. At
            // once: what has it as the page slides in has it again as the
            // page goes.
            UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
            // The one that is shown beside the list already goes on.
            if !wide || model.choice?.surface.id != surface.id || model.ended != nil { model.choose(surface) }
        } label: {
            LiveRow(surface: surface, opens: !wide)
        }
        .buttonStyle(.plain)
        .disabled(away)
        .transformEnvironment(\.wordsGround) { if lit { $0 = .chosen } }
        .listRowInsets(EdgeInsets(top: 8, leading: Measure.margin, bottom: 8, trailing: Measure.margin))
        .listRowSeparator(wide ? .hidden : .automatic)
        .listRowBackground(RowFace(lit: lit))
        .accessibilityAddTraits(lit ? .isSelected : [])
        .accessibilityIdentifier("live-source-" + surface.id)
    }
}

/// The bar of Screens: its name, and the way out.
private struct Bar: ViewModifier {
    let close: () -> Void
    func body(content: Content) -> some View {
        content.navigationTitle("Screens").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", systemImage: "xmark", action: close).keyboardShortcut(.cancelAction)
                        .accessibilityIdentifier("live-close")
                }
            }
    }
}

/// A sheet's page with its way out at the bar's start.
private struct ClosesWith: ViewModifier {
    let close: () -> Void
    func body(content: Content) -> some View {
        content.toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Close", systemImage: "xmark", action: close).keyboardShortcut(.cancelAction)
            }
        }
    }
}

/// One of them: whose it is, what it shows, and how large. The words come
/// first: the size stands beside them only where some fifteen letters have
/// room there, in every row alike, and under a name that is longer.
struct LiveRow: View {
    let surface: SharedSurface
    /// It opens over the list, not beside it.
    let opens: Bool
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var fifteen: CGFloat = 128

    var body: some View {
        let large = type.isAccessibilitySize
        HStack(spacing: 12) {
            if !large {
                Image(systemName: surface.kind.icon).foregroundStyle(Ink.secondary).frame(width: 26)
                    .accessibilityHidden(true)
            }
            if large {
                // At the largest sizes the words need the row's whole width.
                words(over: true)
            } else {
                ViewThatFits(in: .horizontal) {
                    ZStack {
                        least.hidden()
                        words(over: false)
                    }
                    words(over: true)
                }
            }
            if opens { WaySign() }
        }
        .frame(minHeight: 36).contentShape(.rect)
    }

    /// `over`: they stand over the size, not beside it.
    private func words(over: Bool) -> some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: surface.name).lineLimit(over ? 2 : 1)
                if !surface.title.isEmpty, surface.title != surface.name {
                    // A title may be cut: it has no say in where the size goes.
                    Text(verbatim: surface.title).font(.subheadline).foregroundStyle(Ink.secondary)
                        .lineLimit(type.isAccessibilitySize ? 2 : 1).frame(idealWidth: 0, alignment: .leading)
                }
                if over { size }
            }
            Spacer(minLength: 4)
            if !over { size.fixedSize() }
        }
    }

    /// The room that every row asks for, whatever its own letters and digits.
    private var least: some View {
        HStack(spacing: 12) {
            Color.clear.frame(width: fifteen, height: 1)
            Spacer(minLength: 4)
            Text(verbatim: "0000 × 0000").font(Self.digits).fixedSize()
        }
    }

    private static let digits = Font.system(.footnote, design: .monospaced)

    private var size: some View {
        Text(verbatim: "\(surface.width) × \(surface.height)").font(Self.digits).foregroundStyle(Ink.secondary)
            // Whole, however narrow the list and large the text.
            .lineLimit(1).minimumScaleFactor(type.isAccessibilitySize ? 0.5 : 1)
    }
}

/// Tells when the page it stands on has come to rest, and when it begins to
/// go: while it slides in or out it does not rest.
private struct Rest: UIViewControllerRepresentable {
    let changed: (Bool) -> Void

    func makeUIViewController(context: Context) -> Watch { Watch() }
    func updateUIViewController(_ watch: Watch, context: Context) { watch.changed = changed }

    final class Watch: UIViewController {
        var changed: (Bool) -> Void = { _ in }

        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            changed(true)
        }

        override func viewWillDisappear(_ animated: Bool) {
            super.viewWillDisappear(animated)
            changed(false)
        }
    }
}
