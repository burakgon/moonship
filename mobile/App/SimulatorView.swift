import MoonshipBridge
import SwiftUI

struct SimulatorView: View {
    @Environment(Fleet.self) private var fleet
    let host: Computer
    @State private var apple = [RemoteSimulator]()
    @State private var android = [AndroidEmulator]()
    @State private var appleIssue: String?
    @State private var androidIssue: String?
    @State private var loading = true
    @State private var scanning = false
    @State private var includeAndroid = false
    @State private var revision = UUID()

    private func row(_ device: Simulation, detail: String) -> some View {
        NavigationLink {
            SimulatorDisplay(host: host, device: device)
        } label: {
            HStack(spacing: 14) {
                Image(systemName: device.symbol)
                    .font(.title2).frame(width: 32)
                VStack(alignment: .leading, spacing: 3) {
                    Text(verbatim: device.name).font(.headline)
                    Text(verbatim: detail).font(.caption).foregroundStyle(.secondary)
                }
            }.frame(minHeight: 48)
        }.accessibilityIdentifier("simulation-" + device.id)
    }

    var body: some View {
        List {
            if host.canRequestVideo {
                Section {
                    Button("Live simulator windows", systemImage: "play.rectangle") {
                        fleet.panel = .live(host.id, .simulator)
                    }.accessibilityIdentifier("live-simulators")
                } footer: {
                    Text("Watch a running simulator over Direct. Open its window on the Mac first.")
                }
            }
            Button("Open with OpenScreens", systemImage: "display.2") { fleet.panel = .desktop(host.id) }
            if host.ssh != nil || host.directDestination == nil {
                Section {
                    if loading && apple.isEmpty { ProgressView() }
                    ForEach(apple) { item in row(.apple(item), detail: item.runtime) }
                    if let appleIssue {
                        Text(verbatim: appleIssue).font(.footnote).foregroundStyle(.secondary)
                        Button("Try again") { revision = UUID() }
                    } else if apple.isEmpty && !loading {
                        Text("Start a simulator in Xcode on your Mac.").foregroundStyle(.secondary)
                    }
                } header: {
                    Text(verbatim: host.profile.name)
                }
                Section {
                    ForEach(android) { item in row(.android(item), detail: "Android • " + item.id) }
                    if let androidIssue {
                        Text(verbatim: androidIssue).font(.footnote).foregroundStyle(.secondary)
                    } else if includeAndroid && android.isEmpty && !scanning {
                        Text("No running Android emulators.").foregroundStyle(.secondary)
                    }
                    if scanning {
                        ProgressView()
                    } else if !includeAndroid || androidIssue != nil {
                        Button("Find Android emulators", systemImage: "magnifyingglass") {
                            includeAndroid = true
                            revision = UUID()
                        }.accessibilityIdentifier("find-emulators")
                    }
                } header: {
                    Text(verbatim: "Android")
                } footer: {
                    Text("This can start adb on the computer. Only running emulators appear here.")
                }
            }
        }
        .refreshable { await reload() }
        .sheetTitle("Simulators")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("Refresh", systemImage: "arrow.clockwise") { revision = UUID() }.disabled(loading || scanning)
            }
        }
        .task(id: revision) { await reload() }
        .onChange(of: host.connectionID) { _, _ in
            apple = []
            android = []
            includeAndroid = false
            revision = UUID()
        }
        .onChange(of: host.canInteract) { _, connected in if connected { revision = UUID() } }
    }

    private func reload() async {
        let version = revision
        guard let ssh = host.ssh, host.canInteract else {
            appleIssue = BridgeFailure.disconnected.localizedDescription
            loading = false
            scanning = false
            return
        }
        loading = true
        scanning = includeAndroid
        appleIssue = nil
        androidIssue = nil
        func valid() -> Bool { !Task.isCancelled && version == revision && ssh === host.ssh }
        defer {
            if version == revision {
                loading = false
                scanning = false
            }
        }
        do {
            let found = try await ssh.simulators()
            if valid() { apple = found }
        } catch {
            if valid() {
                apple = []
                appleIssue = error.localizedDescription
            }
        }
        guard valid() else { return }
        loading = false
        guard includeAndroid else { return }
        do {
            let found = try await AndroidEmulator.running(on: ssh)
            if valid() { android = found }
        } catch {
            if valid() {
                android = []
                androidIssue = String(localized: "Check that Android SDK Platform-Tools are installed on the computer.")
            }
        }
    }
}

private struct SimulatorDisplay: View {
    @Environment(\.dismiss) private var dismiss
    let host: Computer
    let device: Simulation
    @Environment(\.scenePhase) private var phase
    @Environment(\.theme) private var theme
    @State private var screens = [RemoteSimulator.Display]()
    @State private var selected: Int?
    @State private var picture: Simulation.Picture?
    @State private var refreshing = false
    @State private var live = false
    @State private var failure: String?
    @State private var markup: Capture?
    @State private var revision = UUID()
    @State private var display = UUID()
    @State private var interactive = false
    @State private var immersive = false
    @State private var helper = false
    @State private var controlIssue: String?
    @State private var request: Input?

    private struct Input: Identifiable {
        let id = UUID()
        let display: UUID
        let action: SimulatorAction
        let picture: Simulation.Picture
    }

    private var active: Bool {
        phase == .active && host.canInteract && markup == nil && picture?.connection == host.connectionID
            && (picture?.panel?.active == true || picture?.emulator != nil)
    }

    var body: some View {
        GeometryReader { proxy in
            let fold = DisplayDivision.active(in: proxy, minimum: CGSize(width: 240, height: 170))
            let divided = immersive ? nil : fold
            let axis = LiveDeckLayout(size: proxy.size, division: divided, enabled: false, preference: nil)
            let image = picture?.photo.size ?? .zero
            let rail =
                !immersive && divided == nil && proxy.size.height >= 340 && image.height > 0
                && proxy.size.width - 62 >= proxy.size.height * image.width / image.height
            let vertical = rail ? AnyLayout(HStackLayout(spacing: 0)) : AnyLayout(VStackLayout(spacing: 0))
            vertical {
                if let picture {
                    surface(picture).frame(maxWidth: .infinity, maxHeight: .infinity).background(.black)
                } else if let failure {
                    RetryNotice(error: failure) { revision = UUID() }
                } else {
                    ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
                }
                if !immersive, picture != nil, axis.inspector == nil {
                    if rail {
                        actionButtons(vertical: true).labelStyle(.iconOnly)
                            .frame(width: 60).frame(maxHeight: .infinity).background(.bar)
                    } else {
                        controls.padding(.horizontal, 8).padding(.vertical, 4).background(.bar)
                    }
                }
            }.frame(width: axis.picture.width, height: axis.picture.height)
                .position(x: axis.picture.midX, y: axis.picture.midY)
            if let space = axis.inspector, picture != nil {
                VStack(spacing: 14) {
                    Image(systemName: device.symbol).font(.largeTitle).foregroundStyle(theme.tint)
                    Text(verbatim: device.name).font(.headline).lineLimit(2)
                    if space.height > 240 { stats }
                    ViewThatFits(in: .horizontal) {
                        actions
                        actions.labelStyle(.iconOnly)
                        ScrollView(.horizontal) { actions.labelStyle(.iconOnly) }
                    }.padding(8).background(.bar, in: .rect(cornerRadius: 20))
                }.frame(width: space.width, height: space.height)
                    .position(x: space.midX, y: space.midY)
            }
        }
        .fullScreenSurface(immersive, source: picture?.photo.size)
        .overlay(alignment: .bottom) {
            if let failure, picture != nil {
                Text(verbatim: failure).font(.caption).padding(8)
                    .background(.regularMaterial, in: .rect(cornerRadius: 12)).padding(.bottom, 65)
            }
        }
        .overlay(alignment: .topTrailing) {
            if immersive {
                FloatingControls {
                    HStack(spacing: 6) {
                        if interactive {
                            Button("Stop controlling", systemImage: "hand.raised.fill") { interactive = false }
                                .buttonStyle(IconAction()).foregroundStyle(theme.tint)
                                .background(.black.opacity(0.72), in: .circle)
                        }
                        RestoreControls { immersive = false }.accessibilityIdentifier("simulator-restore")
                    }.labelStyle(.iconOnly)
                }
            }
        }
        .toolbar(picture != nil ? .hidden : .automatic, for: .navigationBar)
        .statusBarHidden(immersive)
        .persistentSystemOverlays(immersive ? .hidden : .automatic)
        .navigationTitle(device.name)
        .navigationBarTitleDisplayMode(.inline)
        .presentationContentInteraction(.scrolls)
        .interactiveDismissDisabled(interactive)
        .onChange(of: selected) { _, _ in reset(clear: true) }
        .onChange(of: phase) { _, state in reset(clear: state == .background) }
        .onChange(of: host.canInteract) { _, _ in reset(clear: false) }
        .onChange(of: host.connectionID) { _, _ in reset(clear: true) }
        .onChange(of: markup?.id) { _, _ in reset(clear: false) }
        .onDisappear { reset(clear: true) }
        .sheet(item: $markup) { data in
            NavigationStack { MarkupView(capture: data, host: host, terminal: host.selectedTerminal) }
        }
        .alert(
            "Simulator control",
            isPresented: Binding(get: { controlIssue != nil }, set: { if !$0 { controlIssue = nil } })
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: controlIssue ?? "")
        }
        .task(id: revision) { await refresh() }
        .task(id: request?.id) { if let request { await send(request) } }
    }

    private func surface(_ picture: Simulation.Picture) -> some View {
        Group {
            if interactive {
                Image(uiImage: picture.photo).resizable().scaledToFit().overlay {
                    if request == nil && active {
                        SimulatorInput(display: display, canZoom: !device.android, submit: submit)
                    }
                }
                .overlay { Rectangle().strokeBorder(theme.tint, lineWidth: 2).allowsHitTesting(false) }
            } else {
                ZoomPicture(image: picture.photo, continuous: true, tapped: { immersive.toggle() })
            }
        }.accessibilityLabel("Simulator preview").accessibilityIdentifier("simulator-image")
            .overlay(alignment: .topLeading) {
                if request != nil { ProgressView().padding(12).background(.regularMaterial, in: .circle).padding(8) }
            }
    }

    private var controls: some View {
        ViewThatFits(in: .horizontal) {
            HStack {
                stats
                Spacer()
                actions
            }
            actions
            actions.labelStyle(.iconOnly)
            ScrollView(.horizontal) { actions.labelStyle(.iconOnly) }
        }
    }

    @ViewBuilder private var stats: some View {
        if let picture {
            VStack(alignment: .leading, spacing: 3) {
                if interactive {
                    Label("Control on", systemImage: "hand.tap.fill").foregroundStyle(theme.tint)
                } else {
                    Text(picture.received, style: .time)
                }
                Text(Int64(picture.byteCount), format: .byteCount(style: .file))
            }.font(.caption.monospacedDigit()).foregroundStyle(.secondary).fixedSize()
        }
    }

    private var actions: some View { actionButtons(vertical: false) }

    private func actionButtons(vertical: Bool) -> some View {
        let axis = vertical ? AnyLayout(VStackLayout(spacing: 2)) : AnyLayout(HStackLayout(spacing: 2))
        return axis {
            Button("Back", systemImage: "chevron.backward") { dismiss() }
                .buttonStyle(IconAction()).labelStyle(.iconOnly)
                .accessibilityIdentifier("simulator-back")
            Button {
                live.toggle()
                if !live { interactive = false }
                revision = UUID()
            } label: {
                if live { Label("Pause", systemImage: "pause.fill") } else { Label("Live", systemImage: "play.fill") }
            }.buttonStyle(IconAction()).disabled(!host.canInteract || request != nil)
            Button("Refresh", systemImage: "arrow.clockwise") { revision = UUID() }
                .labelStyle(.iconOnly).buttonStyle(IconAction()).disabled(refreshing || request != nil)
            Button("Mark up", systemImage: "pencil.tip.crop.circle") {
                if let picture { markup = .init(image: picture.photo) }
            }.labelStyle(.iconOnly).buttonStyle(IconAction()).disabled(picture == nil || request != nil)
            Button {
                if interactive {
                    interactive = false
                } else if helper || device.android {
                    interactive = true
                    live = true
                    revision = UUID()
                } else {
                    controlIssue = String(
                        localized:
                            "For touch and fold controls, install devicehubctl on the Mac. Rotation works with Xcode alone."
                    )
                }
            } label: {
                Image(systemName: interactive ? "hand.tap.fill" : "hand.tap")
                    .frame(width: 44, height: 44).background(
                        interactive ? theme.tint.opacity(0.17) : .clear, in: .circle)
            }
            .accessibilityLabel(interactive ? "Stop controlling" : "Control simulator")
            .accessibilityIdentifier("simulator-control")
            .disabled(!active || request != nil)
            Button("Full screen", systemImage: "arrow.up.left.and.arrow.down.right") {
                immersive = true
            }.labelStyle(.iconOnly).buttonStyle(IconAction()).accessibilityIdentifier("simulator-fullscreen")
            if device.canRotate || screens.count > 1 {
                Menu {
                    if screens.count > 1 {
                        Picker("Display", selection: $selected) {
                            Text("Active display").tag(Int?.none)
                            ForEach(screens) { screen in Text(verbatim: screen.name).tag(Optional(screen.id)) }
                        }
                    }
                    if device.canRotate {
                        Group {
                            Button("Rotate right", systemImage: "rotate.right") { submit(.rotateRight) }
                            if device.duo {
                                Button("Cover screen", systemImage: "iphone") { submit(.posture(.closed)) }.disabled(
                                    !helper)
                                Button("Book position", systemImage: "book") { submit(.posture(.book)) }.disabled(
                                    !helper)
                                Button("Open flat", systemImage: "rectangle.split.2x1") { submit(.posture(.open)) }
                                    .disabled(
                                        !helper)
                            }
                            if device.android {
                                Button("Home screen", systemImage: "house") { submit(.home) }
                                Button("Back", systemImage: "chevron.left") { submit(.back) }
                            }

                        }.disabled(!active)
                    }
                } label: {
                    Image(systemName: "ellipsis.circle").frame(width: 44, height: 44).accessibilityLabel(
                        "Device controls")
                }.disabled(request != nil || (!active && screens.count < 2))
            }
        }.dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    private func reset(clear: Bool) {
        if interactive { live = false }
        interactive = false
        request = nil
        display = UUID()
        if clear {
            immersive = false
            picture = nil
            screens = []
            helper = false
        }
        revision = UUID()
    }

    private func submit(_ action: SimulatorAction) {
        guard active, request == nil, let picture else { return }
        guard picture.timestamp.duration(to: .now) < .seconds(12) else {
            controlIssue = String(localized: "The picture was out of date. Check the refreshed screen and try again.")
            reset(clear: false)
            return
        }
        request = Input(display: display, action: action, picture: picture)
        revision = UUID()
    }

    private func send(_ input: Input) async {
        guard !Task.isCancelled, let ssh = host.ssh, active, input.display == display, input.id == request?.id,
            input.picture.connection == host.connectionID
        else { return }
        do {
            try await device.send(input.action, picture: input.picture, on: ssh)
            // An Apple capture already checks the display geometry before
            // the screenshot. Only a rotation or hinge move needs to settle.
            switch input.action {
            case .rotateRight, .posture: try await Task.sleep(for: .milliseconds(125))
            default: if device.android { try await Task.sleep(for: .milliseconds(34)) }
            }
        } catch {
            guard !Task.isCancelled, input.id == request?.id else { return }
            controlIssue = error.localizedDescription
            interactive = false
            live = false
        }
        guard !Task.isCancelled, input.id == request?.id else { return }
        request = nil
        switch input.action {
        case .rotateRight, .posture:
            selected = nil
            reset(clear: true)
        default:
            revision = UUID()
        }
    }

    private func refresh() async {
        let token = revision
        refreshing = false
        guard phase == .active, markup == nil, request == nil else { return }
        failure = nil
        defer { if token == revision { refreshing = false } }
        do {
            guard let ssh = host.ssh, host.canInteract else { throw BridgeFailure.disconnected }
            if case .apple(let sim) = device, !helper {
                let present = (try? await sim.supportsTouch(on: ssh)) ?? false
                guard !Task.isCancelled, token == revision, ssh === host.ssh else { return }
                helper = present
            }
            repeat {
                refreshing = true
                let start = ContinuousClock.now
                let (next, list) = try await device.capture(on: ssh, connection: host.connectionID, display: selected)
                guard !Task.isCancelled, token == revision, ssh === host.ssh, request == nil else { return }
                if let previous = picture, !previous.sameDisplay(as: next) {
                    display = UUID()
                    if interactive {
                        interactive = false
                        live = false
                    }
                }
                picture = next
                screens = list
                refreshing = false
                if live {
                    // Count time spent on the capture itself. There is never
                    // a queue of obsolete screenshot jobs behind an input.
                    let conserving = host.constrainedPath || ProcessInfo.processInfo.isLowPowerModeEnabled
                    let cadence: Duration =
                        conserving ? .seconds(1) : interactive ? .milliseconds(250) : .milliseconds(750)
                    let next = max(start + cadence, ContinuousClock.now + .milliseconds(50))
                    try await Task.sleep(until: next, clock: .continuous)
                }
            } while live && !Task.isCancelled && host.canInteract
        } catch {
            if !Task.isCancelled, token == revision {
                live = false
                interactive = false
                failure = error.localizedDescription
            }
        }
    }
}
