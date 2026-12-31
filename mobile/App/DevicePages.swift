import MoonshipBridge
import MoonshipLink
import SwiftUI

/// What is asked for a device, in one of the system's own questions.
struct DeviceAsk: Equatable {
    enum Kind: Equatable {
        case link, place, rename, install
        /// A notification for one of its apps; an Android shows one of its own.
        case push(app: String?, name: String)
    }
    let kind: Kind
    let device: Device

    init(_ kind: Kind, _ device: Device) { (self.kind, self.device) = (kind, device) }

    var title: Text {
        switch kind {
        case .link: Text("Open a Link")
        case .place: Text("Set the Location")
        case .rename: Text("Rename")
        case .install: Text("Install an App")
        case .push(_, let name): Text("Notification for \(name)")
        }
    }

    var prompt: Text {
        switch kind {
        case .link: Text(verbatim: "https://… · myapp://…")
        case .place: Text("Latitude, longitude")
        case .rename: Text("Name")
        case .install: Text(verbatim: device.system == .ios ? "/…/App.app" : "/…/app.apk")
        case .push: Text("What it says")
        }
    }

    var message: Text? {
        guard kind == .install else { return nil }
        return device.system == .ios
            ? Text("The path of an .app on that computer, built for the simulator.")
            : Text("The path of an .apk on that computer.")
    }

    var confirm: Text {
        switch kind {
        case .link: Text("Open")
        case .place: Text("Set")
        case .rename: Text("Rename")
        case .install: Text("Install")
        case .push: Text("Send")
        }
    }

    /// Whether what is written can be that.
    func takes(_ words: String) -> Bool {
        switch kind {
        case .link: DeviceWords.link(words) != nil
        case .place: DeviceWords.place(words) != nil
        case .rename, .install: !words.trimmingCharacters(in: .whitespaces).isEmpty
        case .push: true
        }
    }
}

/// What cannot be taken back.
enum DeviceGrave {
    case erase(Device), delete(Device)
    case uninstall(Device, DeviceApp)
}

/// A page over that of the devices.
enum DeviceSheet: Identifiable, Hashable {
    case new(Device.System)
    case apps(Device.ID)
    var id: Self { self }
}

/// The questions about devices. They stand over whatever page is in front:
/// that page alone asks them.
struct DeviceQuestions: ViewModifier {
    @Bindable var model: DevicesModel
    let active: Bool
    @State private var words = ""
    @State private var title = ""
    /// What was asked last: a question keeps its words as it goes.
    @State private var last: DeviceAsk?

    private func item(_ fits: @escaping (DeviceAsk) -> Bool) -> Binding<DeviceAsk?> {
        Binding(
            get: { active ? model.asked.flatMap { fits($0) ? $0 : nil } : nil },
            set: { if $0 == nil, active { model.asked = nil } })
    }

    private static func notifies(_ ask: DeviceAsk) -> Bool { if case .push = ask.kind { true } else { false } }

    func body(content: Content) -> some View {
        let ask = model.asked ?? last
        let pushes = item(Self.notifies)
        content
            .onChange(of: model.asked) { _, asked in
                guard active, let asked else { return }
                last = asked
                words = asked.kind == .rename ? asked.device.name : ""
                title = String(localized: "Hello")
            }
            .nameAlert(
                ask?.title ?? Text(verbatim: ""), item: item { !Self.notifies($0) }, text: $words,
                prompt: ask?.prompt ?? Text(verbatim: ""), confirm: ask?.confirm ?? Text(verbatim: ""),
                message: ask?.message, confirmID: "device-ask-confirm", literal: ask?.kind != .rename,
                takes: { words in ask?.takes(words) ?? false }, onConfirm: does)
            .inSystemInk {
                $0.alert(
                    ask?.title ?? Text(verbatim: ""),
                    isPresented: Binding(get: { pushes.wrappedValue != nil }, set: { if !$0 { pushes.wrappedValue = nil } }),
                    presenting: pushes.wrappedValue
                ) { ask in
                    TextField("Title", text: $title)
                    TextField("What it says", text: $words)
                    Button("Cancel", role: .cancel) {}
                    Button("Send") { does(ask, words) }.keyboardShortcut(.defaultAction)
                        .accessibilityIdentifier("device-ask-send")
                }
            }
            .askInMiddle(graveTitle, item: Binding(get: { active ? model.grave : nil }, set: { if $0 == nil { model.grave = nil } }), message: graveMessage) { grave in
                Button(graveName(grave), role: .destructive) { does(grave) }.accessibilityIdentifier("device-grave")
            }
    }

    private func does(_ ask: DeviceAsk, _ words: String) {
        let id = ask.device.id
        switch ask.kind {
        case .link:
            if let link = DeviceWords.link(words) { model.does("open", of: id, ["link": .string(link)]) }
        case .place:
            guard let place = DeviceWords.place(words) else { return }
            model.does(
                "location", of: id, ["north": .number(place.north), "east": .number(place.east)],
                then: String(localized: "The location is set"))
        case .rename: model.does("rename", of: id, ["name": .string(words.trimmingCharacters(in: .whitespaces))])
        case .install:
            let path = words.trimmingCharacters(in: .whitespaces)
            let name = path.split(separator: "/").last.map(String.init) ?? path
            model.does(
                "install", of: id, ["path": .string(path)], busy: String(localized: "Installing \(name)…"),
                then: String(localized: "\(name) is installed"))
        case .push(let app, _):
            guard let told = DeviceWords.notification(title: title, text: words) else { return }
            var all: [String: ChatValue] = ["told": told]
            if let app { all["app"] = .string(app) }
            model.does("push", of: id, all)
        }
    }

    // MARK: What cannot be taken back

    private var graveTitle: Text {
        switch model.grave {
        case .erase(let one): Text("Erase \(one.name)?")
        case .delete(let one): Text("Delete \(one.name)?")
        case .uninstall(_, let app): Text("Uninstall \(app.name)?")
        case nil: Text(verbatim: "")
        }
    }

    private var graveMessage: Text? {
        switch model.grave {
        case .erase: Text("Its apps, their data and its settings are deleted. It is as new then.")
        case .delete(let one):
            one.system == .ios
                ? Text("The simulator and all that is on it are deleted from the computer.")
                : Text("The emulator and all that is on it are deleted from the computer.")
        case .uninstall(let one, _): Text("The app and its data are deleted from \(one.name).")
        case nil: nil
        }
    }

    private func graveName(_ grave: DeviceGrave) -> LocalizedStringKey {
        switch grave {
        case .erase: "Erase"
        case .delete: "Delete"
        case .uninstall: "Uninstall"
        }
    }

    private func does(_ grave: DeviceGrave) {
        switch grave {
        case .erase(let one): model.does("erase", of: one.id, then: String(localized: "The device is as new"))
        case .delete(let one): model.does("delete", of: one.id)
        case .uninstall(let one, let app): model.uninstall(app.id, from: one.id)
        }
    }
}

// MARK: - A new one

/// Makes a simulator or an emulator: what it is, which system it runs, and
/// what it is called. All of it is chosen already, and can be another.
struct NewDevicePage: View {
    let model: DevicesModel
    @State private var draft: DeviceDraft
    @State private var busy = false
    @State private var failed: String?
    @Environment(\.dismiss) private var dismiss

    init(model: DevicesModel, system: Device.System) {
        self.model = model
        _draft = State(initialValue: DeviceDraft(system))
    }

    private var all: DeviceKinds? { try? model.kinds?.get() }
    private var why: String? { if case .failure(let why) = model.kinds { why.words } else { nil } }

    var body: some View {
        NavigationStack {
            Form {
                if let list = model.list, list.ios.able, list.android.able {
                    Picker("System", selection: $draft.system) {
                        Text(verbatim: "iOS").tag(Device.System.ios)
                        Text(verbatim: "Android").tag(Device.System.android)
                    }
                    .pickerStyle(.segmented).labelsHidden()
                    .listRowBackground(Color.clear).listRowInsets(EdgeInsets())
                    .accessibilityIdentifier("device-new-system")
                }
                Section {
                    if all == nil, why == nil {
                        HStack {
                            Text("Looking what it can be…").foregroundStyle(Ink.secondary)
                            Spacer()
                            ProgressView()
                        }
                    } else if draft.versions(all).isEmpty {
                        Text(verbatim: why ?? "").foregroundStyle(Ink.secondary)
                        Button("Try Again") { read() }
                    } else {
                        kind
                        Picker("System", selection: $draft.version) {
                            ForEach(draft.versions(all)) { Text(verbatim: ChatWords.sentences($0.name)).tag(Optional($0.id)) }
                        }
                        .accessibilityIdentifier("device-new-version")
                        LabeledContent("Name") {
                            TextField("Name", text: $draft.name).submitLabel(.done).autocorrectionDisabled()
                                .accessibilityIdentifier("device-new-name")
                        }
                        .labeledContentStyle(FieldRow())
                    }
                }
                if let failed {
                    Section { Text(verbatim: failed).foregroundStyle(Ink.waitingText).accessibilityIdentifier("device-new-failed") }
                }
            }
            .sheetTitle(draft.system == .ios ? "New Simulator" : "New Emulator")
            .pageFoot(cards: true) {
                MainAction("Create and Start", busy: busy, action: make).disabled(draft.asked(all) == nil)
                    .accessibilityIdentifier("device-new-make")
            }
        }
        .task { read() }
        .onChange(of: draft) { settle() }
        .interactiveDismissDisabled(busy)
    }

    private var kind: some View {
        let kinds = draft.kinds(all)
        var families = [String]()
        for kind in kinds where !families.contains(kind.family) { families.append(kind.family) }
        return Picker("Device", selection: $draft.kind) {
            ForEach(families, id: \.self) { family in
                Section {
                    ForEach(kinds.filter { $0.family == family }) { Text(verbatim: $0.name).tag(Optional($0.id)) }
                } header: {
                    if families.count > 1 { Self.name(family) }
                }
            }
        }
        .pickerStyle(.navigationLink)
        .accessibilityIdentifier("device-new-kind")
    }

    private static func name(_ family: String) -> Text {
        switch family {
        case "phone": Text("Phones")
        case "foldable": Text("Foldables")
        case "tablet": Text("Tablets")
        case "watch": Text("Watches")
        case "tv": Text("Televisions")
        default: Text(verbatim: family)
        }
    }

    private func read() {
        Task {
            await model.readKinds()
            settle()
        }
    }

    private func settle() {
        var settled = draft
        settled.settle(all, taken: model.list?.devices.map(\.name) ?? [])
        if settled != draft { draft = settled }
    }

    private func make() {
        guard let told = draft.asked(all), !busy else { return }
        (busy, failed) = (true, nil)
        Task {
            do {
                try await model.make(told)
                dismiss()
            } catch { failed = error.localizedDescription }
            busy = false
        }
    }
}

// MARK: - Its apps

/// The apps on a device. A press opens one there.
struct DeviceAppsPage: View {
    @Bindable var model: DevicesModel
    let id: Device.ID
    @State private var apps: Result<[DeviceApp], DevicesModel.Refused>?
    @State private var query = ""
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss

    private var device: Device? { model.device(id) }

    var body: some View {
        NavigationStack {
            Group {
                switch apps {
                case nil: ProgressView { Text("Looking what is on it…").foregroundStyle(Ink.secondary) }
                case .failure(let why):
                    ContentUnavailableView {
                        Label("Its apps did not come", systemImage: "square.grid.2x2")
                    } description: {
                        Text(verbatim: why.words)
                    } actions: {
                        Button("Try Again") { Task { await read() } }.quietWay()
                    }
                case .success(let apps): list(apps)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            // What a press in here did is said in here, not on the page under it.
            .safeAreaInset(edge: .bottom, spacing: 0) { SaidLine(said: $model.said) }
            .navigationTitle(device.map { Text("Apps on \($0.name)") } ?? Text("Apps"))
            .navigationBarTitleDisplayMode(.inline).closesSheet()
        }
        .task(id: model.uninstalled) { await read() }
        .modifier(DeviceQuestions(model: model, active: true))
    }

    private func read() async {
        do { apps = .success(DeviceApp.all(try await model.ask("apps", of: id))) } catch {
            apps = .failure(error as? DevicesModel.Refused ?? .init(words: error.localizedDescription))
        }
    }

    private func list(_ apps: [DeviceApp]) -> some View {
        let term = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let found = apps.filter {
            term.isEmpty || $0.name.localizedStandardContains(term) || $0.id.localizedStandardContains(term)
        }
        let (own, system) = (found.filter { !$0.system }, found.filter(\.system))
        return List {
            Section {
                ForEach(own) { row($0) }
                if own.isEmpty, term.isEmpty {
                    Text("Nothing was installed on it yet.").foregroundStyle(Ink.secondary)
                }
            } header: {
                CardTitle("Installed")
            }
            if !system.isEmpty {
                Section { ForEach(system) { row($0) } } header: { CardTitle("Came with the system") }
            }
        }
        .listStyle(.insetGrouped)
        .overlay { if found.isEmpty, !term.isEmpty { ContentUnavailableView.search(text: query) } }
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .automatic), prompt: "Find an app")
        .refreshable { await Task { await read() }.value }
        .accessibilityIdentifier("device-apps")
    }

    private func row(_ app: DeviceApp) -> some View {
        HStack(spacing: Measure.gap) {
            Button {
                launch(app)
            } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: app.name).lineLimit(1)
                    if app.id != app.name {
                        Text(verbatim: app.id).font(.footnote).foregroundStyle(Ink.secondary).lineLimit(1)
                            .truncationMode(.middle)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityHint("Opens it on the device")
            .accessibilityIdentifier("device-app-" + app.id)
            Menu {
                items(app)
            } label: {
                Image(systemName: "ellipsis").foregroundStyle(Ink.secondary)
                    .frame(width: Measure.target, height: 36).contentShape(.rect)
                    .accessibilityLabel("More")
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("device-app-more-" + app.id)
        }
        .contextMenu { items(app) }
    }

    private func launch(_ app: DeviceApp) {
        model.does("launch", of: id, ["app": .string(app.id)])
        model.show(id)
        dismiss()
    }

    @ViewBuilder private func items(_ app: DeviceApp) -> some View {
        if let device {
            Section {
                Button("Open", systemImage: "arrow.up.forward.app") { launch(app) }
                Button("Stop", systemImage: "stop") { model.does("end", of: id, ["app": .string(app.id)]) }
                Button("Logs in a Terminal", systemImage: "apple.terminal") {
                    fleet.openDeviceLogs(id, app: app.id, on: model.host)
                }
                if device.system == .ios {
                    Button("Send a Notification…", systemImage: "app.badge") {
                        model.asked = DeviceAsk(.push(app: app.id, name: app.name), device)
                    }
                }
                Menu("Permissions", systemImage: "hand.raised") {
                    ForEach(DeviceChoices.permissions(device.system), id: \.value) { what in
                        Menu(what.name) {
                            Button("Allow") { allow(app, what.value, "yes") }
                            Button("Do Not Allow") { allow(app, what.value, "no") }
                            Button("Ask Again") { allow(app, what.value, "ask") }
                        }
                    }
                }
                Button("Copy Identifier", systemImage: "doc.on.doc") { UIPasteboard.general.string = app.id }
            }
            if !app.system {
                Section {
                    Button("Uninstall…", systemImage: "trash", role: .destructive) { model.grave = .uninstall(device, app) }
                }
            }
        }
    }

    private func allow(_ app: DeviceApp, _ what: String, _ allow: String) {
        model.does(
            "permission", of: id, ["app": .string(app.id), "what": .string(what), "allow": .string(allow)],
            then: String(localized: "The app may need to be opened again"))
    }
}
