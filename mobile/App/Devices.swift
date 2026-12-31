import MoonshipBridge
import MoonshipLink
import SwiftUI

extension Fleet {
    /// What a device writes of itself, in a tab of its computer. By a shell:
    /// what is opened as Moonship itself passes for a chat there.
    func openDeviceLogs(_ device: Device.ID, app: String? = nil, on host: Computer) {
        panel = nil
        host.openAgent(
            words: ["/bin/sh", "-c", "exec \"$0\" \"$@\"", "moonship", "device", "--on", device, "logs"]
                + (app.map { [$0] } ?? []))
    }
}

/// Opens the simulators and emulators of a computer, where it has what they
/// need: beside its browser and its screens, wherever those are offered.
struct DevicesItem: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if host.hasDevices {
            Button("Devices", systemImage: "iphone") { fleet.panel = .devices(host.id) }
                .accessibilityIdentifier("open-devices")
        }
    }
}

/// Why nothing comes from the computer for longer than a moment, and what
/// helps. It comes back by itself.
struct DevicesCut: View {
    let model: DevicesModel
    @Environment(Fleet.self) private var fleet

    var body: some View {
        switch model.standing {
        case .asking, .open: EmptyView()
        case .away: AwayLine(host: model.host)
        case .older(let between):
            let which = between ? model.host.hop ?? model.host : model.host
            NetLine(
                .needsYou, text: Text("Update Moonship on \(fleet.computerName(which))"), actionTitle: Text("Update…"),
                actionID: "open-updates"
            ) { fleet.openUpdates(of: which) }
        case .failed(let why): NetLine(.failed, text: Text(verbatim: why), textID: "devices-failed")
        }
    }
}

/// The simulators and emulators of a computer, and the one that is looked at
/// and used. On a narrow screen a row opens over the list, on a wide one
/// beside it. The list and the viewer are one page to the end: a fold or a
/// turn only lays it out anew.
struct DevicesPage: View {
    let host: Computer
    /// The one that is looked for, as an agent's command names it.
    let wanted: String?
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    @Environment(\.horizontalSizeClass) private var width
    @State private var model: DevicesModel
    @State private var shown = NavigationSplitViewVisibility.all
    @State private var column = NavigationSplitViewColumn.sidebar
    /// The list's width on a device held like a book: up to its hinge.
    @State private var hinge: CGFloat?
    /// The first list has come, and with it the one that is looked for.
    @State private var begun = false
    /// The viewer has slid in over the list, and does not slide out.
    @State private var rested = false
    /// It was opened at the one that was looked for, as from a chat: back is
    /// there, until the list was asked for.
    @State private var straight = false

    init(host: Computer, wanted: String? = nil) {
        self.host = host
        self.wanted = wanted
        _model = State(initialValue: DevicesModel(host: host))
    }

    private var wide: Bool { width == .regular }
    private var awake: Bool { phase != .background }
    /// There is no list. A wide screen shows why over its whole width.
    private var signed: Bool { model.list == nil }
    /// The list is in front of what was looked at.
    private var left: Bool { !wide && column == .sidebar && model.front != nil }

    private var visibility: Binding<NavigationSplitViewVisibility> {
        Binding(
            get: { model.bare || signed ? .detailOnly : shown },
            set: { if !model.bare, !signed { shown = $0 } })
    }

    var body: some View {
        NavigationSplitView(columnVisibility: visibility, preferredCompactColumn: $column) {
            page.modifier(Bar { dismiss() })
                .toolbar(removing: model.bare || signed ? .sidebarToggle : nil)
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
        .preference(key: DarkCover.self, value: model.front != nil && (wide || rested))
        // Said here: the system asks no page inside the columns for these. A
        // swipe over an edge is the device's first, and this phone's when it
        // is made again; that goes only with the bar for it in sight.
        .statusBarHidden(model.bare)
        .defersSystemGestures(on: model.bare ? .all : [])
        .onGeometryChange(for: CGFloat?.self) { proxy in
            proxy.reservedRegions(kind: .division)
                .first { $0.isActive && $0.frame.height > $0.frame.width }
                .flatMap { $0.frame.minX > 200 ? $0.frame.minX.rounded(.down) : nil }
        } action: {
            hinge = $0
        }
        .task(id: awake) { if awake { await model.run() } }
        .onChange(of: model.list != nil, initial: true) { _, there in
            // What a person most likely comes for is in front by itself.
            guard there, !begun else { return }
            begun = true
            let found = wanted.flatMap(model.named)
            straight = found != nil
            if let id = found ?? model.chosen() { model.show(id) }
        }
        .onChange(of: model.front) { _, front in column = front == nil ? .sidebar : .detail }
        // Back, by the button. The picture goes with its page.
        .task(id: left) {
            guard left, (try? await Task.sleep(for: .milliseconds(500))) != nil else { return }
            model.leave()
        }
        // The phone does not lock over what is being looked at.
        .onChange(of: model.playback.live && phase == .active, initial: true) { _, watching in
            LitScreen.keep(model, watching)
        }
        .onDisappear {
            LitScreen.keep(model, false)
            model.leave()
        }
        .modifier(DeviceQuestions(model: model, active: model.opened == nil))
        .sheet(item: $model.opened) { sheet in
            Group {
                switch sheet {
                case .new(let system): NewDevicePage(model: model, system: system)
                case .apps(let id): DeviceAppsPage(model: model, id: id)
                }
            }
            .overSheet()
        }
        .sheet(item: $model.made) { made in
            ShareSheet(file: made.file).presentationDetents([.medium, .large]).ignoresSafeArea()
        }
    }

    // MARK: What a row opens

    @ViewBuilder private var detail: some View {
        if let device = model.device {
            DeviceViewer(
                model: model, device: device, beside: wide && visibility.wrappedValue != .detailOnly,
                leaves: straight && !wide ? { dismiss() } : nil
            ) {
                straight = false
                if wide { shown = .all } else { column = .sidebar }
            }
            .background { Rest { rested = $0 }.frame(width: 0, height: 0) }
        } else if wide, signed {
            page.modifier(Bar { dismiss() })
        } else if !wide {
            // The black of the viewer that is just going.
            Color.black.ignoresSafeArea()
        } else {
            ContentUnavailableView("Choose a device", systemImage: "iphone")
        }
    }

    // MARK: The list

    @ViewBuilder private var page: some View {
        Group {
            if let list = model.list {
                if list.devices.isEmpty, !list.ios.able, !list.android.able {
                    ContentUnavailableView {
                        Label("\(fleet.computerName(host)) has no simulators or emulators", systemImage: "iphone.slash")
                    } description: {
                        Text(verbatim: [list.ios.why, list.android.why].filter { !$0.isEmpty }.map(ChatWords.sentences).joined(separator: "\n"))
                    }
                } else {
                    rows(list)
                }
            } else {
                sign
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .safeAreaBar(edge: .bottom, spacing: 0) {
            VStack(spacing: Measure.gap) {
                if model.front == nil { SaidLine(said: $model.said) }
                // Without a list the page itself says the rest.
                if model.standing == .away || model.cut && model.list != nil {
                    DevicesCut(model: model).padding(.horizontal, Measure.margin)
                }
            }
            .padding(.top, 6).padding(.bottom, Measure.gap)
        }
    }

    @ViewBuilder private var sign: some View {
        let name = fleet.computerName(host)
        switch model.standing {
        case .asking, .open:
            ProgressView { Text("Looking for simulators and emulators…").foregroundStyle(Ink.secondary) }
        // The way to reach it is at the foot, and that it is being reached.
        case .away:
            if host.state == .dialing {
                Color.clear
            } else {
                ContentUnavailableView("\(name) is not connected", systemImage: "wifi.slash")
            }
        case .older(let between):
            let which = between ? host.hop ?? host : host
            ContentUnavailableView {
                Label("Update Moonship on \(fleet.computerName(which))", systemImage: "arrow.down.circle")
            } description: {
                Text("Its simulators and emulators are seen and used here then.")
            } actions: {
                UpdateWay(host: which)
            }
        case .failed(let why):
            ContentUnavailableView {
                Label("\(name) did not answer", systemImage: "iphone.slash")
            } description: {
                Text(verbatim: why)
            }
        }
    }

    private func rows(_ list: DeviceList) -> some View {
        let running = list.running
        return List {
            if !running.isEmpty {
                Section {
                    TitleRow("Running", first: true, close: true)
                    ForEach(running) { row($0) }
                }
            }
            ForEach(Device.System.allCases, id: \.self) { system in
                let means = list.means(system)
                let off = list.off(system)
                if means.able || !off.isEmpty || !means.why.isEmpty {
                    let first = running.isEmpty && system == .ios
                    Section {
                        TitleRow(Text(verbatim: system == .ios ? "iOS" : "Android"), first: first, close: true).id(first)
                        ForEach(off) { row($0) }
                        if means.able {
                            Button {
                                model.opened = .new(system)
                            } label: {
                                Label(system == .ios ? "New Simulator…" : "New Emulator…", systemImage: "plus")
                                    .foregroundStyle(Brand.blue)
                                    .frame(maxWidth: .infinity, minHeight: 36, alignment: .leading).contentShape(.rect)
                            }
                            .buttonStyle(.plain)
                            .listRowInsets(EdgeInsets(top: 4, leading: Measure.margin, bottom: 4, trailing: Measure.margin))
                            .listRowSeparator(.hidden).listRowBackground(Color.clear)
                            .accessibilityIdentifier("device-new-" + system.rawValue)
                        } else if !means.why.isEmpty {
                            Text(verbatim: ChatWords.sentences(means.why)).font(.footnote).foregroundStyle(Ink.secondary)
                                .listRowInsets(EdgeInsets(top: 2, leading: Measure.margin, bottom: 8, trailing: Measure.margin))
                                .listRowSeparator(.hidden).listRowBackground(Color.clear)
                        }
                    }
                }
            }
        }
        .listStyle(.plain)
        .accessibilityIdentifier("device-list")
        // The names of the groups are lower than the rows.
        .environment(\.defaultMinListRowHeight, 1)
        .clearTop()
        .disabled(model.standing == .away)
    }

    private func row(_ device: Device) -> some View {
        let lit = wide && model.front == device.id
        return Button { model.show(device.id) } label: { DeviceRow(host: host, device: device, opens: !wide) }
            .buttonStyle(.plain)
            .listRowInsets(EdgeInsets(top: 8, leading: Measure.margin, bottom: 8, trailing: Measure.margin))
            .listRowSeparator(wide ? .hidden : .automatic)
            .rowFace(lit: lit)
            .contextMenu {
                if device.state != .off {
                    Section {
                        Button("Show", systemImage: device.sign) { model.show(device.id) }
                        if device.state == .on {
                            Button("Apps…", systemImage: "square.grid.2x2") { model.opened = .apps(device.id) }
                        }
                    }
                }
                DeviceEnds(model: model, device: device)
                Section {
                    Button("Rename…", systemImage: "pencil") { model.asked = DeviceAsk(.rename, device) }
                    Button(device.system == .ios ? "Copy Identifier" : "Copy Name", systemImage: "doc.on.doc") {
                        UIPasteboard.general.string = device.id.hasPrefix("avd:") ? String(device.id.dropFirst(4)) : device.id
                    }
                    Button("Delete…", systemImage: "trash", role: .destructive) { model.grave = .delete(device) }
                }
            }
            .swipeActions(allowsFullSwipe: false) {
                Button("Delete…", systemImage: "trash") { model.grave = .delete(device) }.tint(.red)
                if device.state.runs {
                    Button("Shut Down", systemImage: "power") { model.does("stop", of: device.id) }.tint(.gray)
                }
            }
            .accessibilityAddTraits(lit ? .isSelected : [])
            .accessibilityIdentifier("device-row-" + device.name)
    }
}

/// The bar of the page: its name, and the way out.
private struct Bar: ViewModifier {
    let close: () -> Void
    func body(content: Content) -> some View {
        content.navigationTitle("Devices").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", systemImage: "xmark", action: close).keyboardShortcut(.cancelAction)
                        .accessibilityIdentifier("devices-close")
                }
            }
    }
}

/// One of them: what it is, how it stands, and who uses it.
private struct DeviceRow: View {
    let host: Computer
    let device: Device
    /// It opens over the list, not beside it.
    let opens: Bool
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        HStack(spacing: 12) {
            if !type.isAccessibilitySize {
                Image(systemName: device.sign).foregroundStyle(Ink.secondary).frame(width: 26).accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: device.name).lineLimit(2)
                if !device.about.isEmpty { quiet(Text(verbatim: device.about)) }
                if let why = device.broken {
                    Text(verbatim: ChatWords.sentences(why)).font(.subheadline).foregroundStyle(Ink.waitingText).lineLimit(3)
                } else if !users.isEmpty {
                    quiet(Text("Used by \(users)"))
                }
            }
            Spacer(minLength: 4)
            stands
            if opens, device.state != .off { WaySign() }
        }
        .frame(minHeight: 36).contentShape(.rect)
    }

    private func quiet(_ words: Text) -> some View {
        words.font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(type.isAccessibilitySize ? 3 : 1)
    }

    /// The tabs whose agents use it now, by their names.
    private var users: String {
        device.users.compactMap { host.terminals[$0]?.called.nilIfEmpty }.joined(separator: ", ")
    }

    @ViewBuilder private var stands: some View {
        switch device.state {
        case .on: Circle().fill(.green).frame(width: 7, height: 7).accessibilityLabel("On")
        case .starting, .stopping:
            HStack(spacing: 6) {
                ProgressView().controlSize(.small)
                Text(device.state == .starting ? "Starting…" : "Shutting down…").font(.footnote).foregroundStyle(Ink.secondary)
            }
        case .off:
            if device.broken == nil {
                Text("Start").font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue)
            }
        }
    }
}
