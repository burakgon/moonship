import LocalAuthentication
import MoonshipBridge
import SwiftUI
import UserNotifications

struct Connections: View {
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss

    private func portForwarding(_ host: Computer) -> some View {
        Button {
            fleet.panel = .forwards(host.id)
        } label: {
            HStack {
                if !type.isAccessibilitySize {
                    Image(systemName: "point.3.connected.trianglepath.dotted")
                }
                Text("Port forwarding").fixedSize(horizontal: false, vertical: true)
            }.font(.body)
        }
    }

    var body: some View {
        List {
            if fleet.computers.isEmpty {
                Section {
                    VStack(spacing: 12) {
                        Image(systemName: "laptopcomputer.and.iphone")
                            .font(.system(size: 40)).foregroundStyle(.tint).accessibilityHidden(true)
                        Text("No saved computers").font(.title3.weight(.semibold))
                        Text("Find a nearby computer or enter its address to connect.")
                            .font(.body).foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.vertical, 12)
                }.listRowBackground(Color.clear)
            }
            Section {
                Button("Scan pairing code", systemImage: "qrcode.viewfinder") { fleet.panel = .pairing }
                    .labelStyle(FormActionLabel()).accessibilityIdentifier("computer-pair")
                Button {
                    fleet.panel = .discover
                } label: {
                    Label("Find computers", systemImage: "dot.radiowaves.left.and.right").labelStyle(FormActionLabel())
                }.accessibilityIdentifier("discover-computers")
                if fleet.computers.isEmpty {
                    Button("Add computer", systemImage: "plus") { fleet.panel = .computer(nil) }
                }
                if fleet.computers.contains(where: { $0.canInspectServices }) {
                    Button {
                        fleet.panel = .servers(fleet.computers.filter { $0.canInspectServices }.map(\.id))
                    } label: {
                        Label("Find development servers", systemImage: "server.rack").labelStyle(FormActionLabel())
                    }.accessibilityIdentifier("computer-servers")
                }
            }
            ForEach(fleet.computers) { host in
                Section {
                    VStack(alignment: .leading, spacing: 5) {
                        Button {
                            fleet.show(host)
                            dismiss()
                        } label: {
                            let layout =
                                type.isAccessibilitySize
                                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6))
                                : AnyLayout(HStackLayout())
                            layout {
                                HStack {
                                    StatusDot(color: host.statusColor)
                                    Text(verbatim: host.profile.name).font(.headline)
                                        .fixedSize(horizontal: false, vertical: true)
                                }
                                if !type.isAccessibilitySize { Spacer() }
                                Text(host.statusLabel).font(.caption).foregroundStyle(.secondary)
                            }.frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
                        }.buttonStyle(.plain).accessibilityHint("View computer")
                        Text(verbatim: "\(host.profile.endpoint.user)@\(host.profile.endpoint.host)")
                            .font(.system(.footnote, design: .monospaced)).foregroundStyle(.secondary).textSelection(
                                .enabled
                            )
                            .accessibilityLabel("Computer")
                            .accessibilityValue(
                                Text(
                                    verbatim: [
                                        String(localized: "Username"), host.profile.endpoint.user,
                                        String(localized: "Hostname or IP address"), host.profile.endpoint.host,
                                    ].joined(separator: ", ")))
                    }.padding(.vertical, 4)
                    if case .verify(let key) = host.state { Verification(host: host, key: key) }
                    if host.profile.mode == .moonship && host.profile.route == nil {
                        NavigationLink {
                            DirectSettings(host: host)
                        } label: {
                            let layout =
                                type >= .xxLarge
                                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 5))
                                : AnyLayout(HStackLayout(spacing: 10))
                            layout {
                                Label("Moonship Direct", systemImage: "bolt.horizontal.circle").labelStyle(
                                    FormActionLabel())
                                if host.online {
                                    if type < .xxLarge { Spacer(minLength: 2) }
                                    Text(verbatim: host.transportName).font(.caption).foregroundStyle(.secondary)
                                        .fixedSize(horizontal: false, vertical: true)
                                }
                            }
                        }.accessibilityIdentifier("direct-settings")
                    }
                    Button {
                        fleet.panel = .desktop(host.id)
                    } label: {
                        Label("Remote desktop", systemImage: "display").labelStyle(FormActionLabel())
                    }
                    .accessibilityIdentifier("connection-desktop")
                    if host.canRequestVideo {
                        Button {
                            fleet.panel = .live(host.id, nil)
                        } label: {
                            Label("Live screens", systemImage: "rectangle.on.rectangle").labelStyle(FormActionLabel())
                        }.accessibilityIdentifier("connection-live")
                    }
                    if host.online {
                        if host.ssh != nil { portForwarding(host) }
                        if host.profile.supportsStandby {
                            let state = host.standby.status
                            let title =
                                host.profile.usesStandby
                                ? Text("Standby connection · \(state.label)") : Text("Keep a standby connection")
                            Toggle(isOn: Binding(get: { host.profile.usesStandby }, set: host.setStandby)) {
                                title
                                Text(
                                    "One extra SSH connection while this workspace is visible. Uses more battery and data."
                                )
                            }.accessibilityIdentifier("live-standby")
                        }
                        DisclosureGroup {
                            if let latency = host.latency {
                                LabeledContent("Round trip", value: String(format: "%.1f ms", latency))
                            }
                            if let elapsed = host.firstScreenMs {
                                LabeledContent("Time to terminal list", value: "\(elapsed) ms")
                            }
                            if let bridge = host.bridge {
                                LabeledContent(
                                    "Received",
                                    value: ByteCountFormatter.string(
                                        fromByteCount: Int64(clamping: bridge.receivedBytes), countStyle: .binary))
                            }
                            LabeledContent("Route", value: host.address)
                        } label: {
                            LabeledContent("Connection details") {
                                if let latency = host.latency {
                                    Text(verbatim: String(format: "%.1f ms", latency)).font(.callout.monospacedDigit())
                                } else {
                                    Text(verbatim: host.transportName).font(.callout)
                                }
                            }
                        }.accessibilityIdentifier("connection-details")
                    } else {
                        if !host.forwards.isEmpty {
                            portForwarding(host)
                        }
                        if let detail = host.detail {
                            Text(verbatim: detail).font(.footnote).foregroundStyle(.secondary).textSelection(.enabled)
                        }
                        switch host.state {
                        case .replaced: Button("Review new terminals") { host.resumeNewKeeper() }
                        case .login: Button("Sign in", systemImage: "key") { fleet.panel = .login(host.id) }
                        case .verify: EmptyView()
                        case .dialing, .suspended: Button("Disconnect", systemImage: "power") { host.disconnect() }
                        default:
                            Button("Connect", systemImage: "power") {
                                fleet.show(host)
                                host.connect()
                            }
                        }
                    }
                    Button("Edit computer", systemImage: "pencil") { fleet.panel = .computer(host.id) }
                    if host.state != .login {
                        Button("Change login", systemImage: "key") { fleet.panel = .login(host.id) }
                    }
                    if host.online {
                        Button("Disconnect", systemImage: "power") { host.disconnect() }
                    }
                } header: {
                    Text(verbatim: host.profile.mode.rawValue)
                }
            }
        }.sheetTitle("Computers")
            .toolbar {
                if !fleet.computers.isEmpty {
                    ToolbarItem(placement: .primaryAction) {
                        Button("Add computer", systemImage: "plus") { fleet.panel = .computer(nil) }
                            .accessibilityIdentifier("add-computer")
                    }
                }
            }
    }
}

enum SettingsSection: String, CaseIterable {
    case appearance, terminal, shortcuts, privacy, drafts, watch, workspace, about

    var title: LocalizedStringKey {
        switch self {
        case .appearance: "Appearance"
        case .terminal: "Terminal"
        case .shortcuts: "Shortcuts"
        case .privacy: "Privacy and alerts"
        case .drafts: "Drafts"
        case .watch: "Apple Watch"
        case .workspace: "Workspace"
        case .about: "About Moonship"
        }
    }

    var icon: String {
        switch self {
        case .appearance: "paintpalette"
        case .terminal: "terminal"
        case .shortcuts: "keyboard"
        case .privacy: "lock"
        case .drafts: "doc.text"
        case .watch: "applewatch"
        case .workspace: "rectangle.split.2x1"
        case .about: "info.circle"
        }
    }
}

struct PreferencesView: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Preferences.self) private var preferences
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var importing = false
    @State private var error: String?

    var body: some View {
        @Bindable var prefs = preferences
        ScrollViewReader { reader in
            Form {
                Section {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(verbatim: "❯ git status").foregroundStyle(Color(rgb: theme.foreground))
                        Text(verbatim: "  main ✓").foregroundStyle(Color(rgb: theme.indexed(2)))
                        Text(verbatim: "❯ ▏").foregroundStyle(theme.tint)
                    }
                    .font(Font(preferences.type.font() as CTFont))
                    .padding(14).frame(maxWidth: .infinity, alignment: .leading)
                    .background(theme.sheet, in: .rect(cornerRadius: 16)).id(SettingsSection.appearance)
                    Picker("Theme", selection: $prefs.choice) {
                        Text("System").tag("System")
                        ForEach(prefs.themes) { theme in Text(verbatim: theme.name).tag(theme.name) }
                    }
                    Button("Import Ghostty or iTerm theme", systemImage: "square.and.arrow.down") { importing = true }
                        .labelStyle(FormActionLabel())
                } header: {
                    Text("Appearance")
                }
                Section("Terminal") {
                    Picker("Font", selection: $prefs.type.family) {
                        ForEach(["SF Mono", "Menlo", "Courier", "CourierNewPSMT"], id: \.self) { family in
                            Text(verbatim: family).tag(family)
                        }
                    }.id(SettingsSection.terminal)
                    Stepper("Size \(Int(prefs.type.size)) pt", value: $prefs.type.size, in: 8...28)
                    let leading = prefs.type.leading.formatted(.number.precision(.fractionLength(2)))
                    let layout =
                        type >= .xxLarge
                        ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6))
                        : AnyLayout(HStackLayout())
                    layout {
                        Text("Line height").fixedSize(horizontal: false, vertical: true).accessibilityHidden(true)
                        HStack {
                            Slider(value: $prefs.type.leading, in: 1...1.65, step: 0.05)
                                .accessibilityLabel("Line height")
                                .accessibilityValue(Text(verbatim: leading))
                            Text(verbatim: leading).font(.caption.monospacedDigit()).fixedSize().accessibilityHidden(
                                true)
                        }
                    }
                    Picker("Cursor", selection: $prefs.type.cursor) {
                        Text("Block").tag(0)
                        Text("Underline").tag(1)
                        Text("Bar").tag(2)
                    }
                    Toggle("Bright bold text", isOn: $prefs.type.bright)
                    Toggle("Improve contrast", isOn: $prefs.type.improveContrast)
                }
                Section("Shortcuts") {
                    Button("Key bar", systemImage: "keyboard") { fleet.panel = .keyBar }.id(SettingsSection.shortcuts)
                    NavigationLink("Custom shortcuts") { Shortcuts() }
                    NavigationLink("Drawn shortcuts") { GestureSettings() }
                }
                Section {
                    Toggle(
                        "Lock Moonship",
                        isOn: Binding(
                            get: { prefs.lock },
                            set: { enable in
                                Task {
                                    do {
                                        if try await LAContext().evaluatePolicy(
                                            .deviceOwnerAuthentication,
                                            localizedReason: String(localized: "Change Moonship lock"))
                                        {
                                            prefs.lock = enable
                                        }
                                    } catch { self.error = error.localizedDescription }
                                }
                            })
                    ).id(SettingsSection.privacy)
                    Button("Activity", systemImage: "waveform.path") { fleet.panel = .activity }
                    Toggle(
                        "Agent alerts",
                        isOn: Binding(
                            get: { prefs.alerts },
                            set: { enable in
                                if !enable {
                                    prefs.alerts = false
                                    return
                                }
                                Task {
                                    do {
                                        prefs.alerts = try await UNUserNotificationCenter.current()
                                            .requestAuthorization(
                                                options: [.sound, .alert, .badge])
                                        if !prefs.alerts {
                                            error = String(localized: "Allow notifications in Settings.")
                                        }
                                    } catch { self.error = error.localizedDescription }
                                }
                            }))
                } header: {
                    Text("Privacy and alerts")
                } footer: {
                    Text(
                        "Alerts use live status reports. If iOS suspends the connection, new reports arrive the next time you open Moonship."
                    )
                }
                DraftSettings()
                if PhoneWatch.supported {
                    Section {
                        Toggle("Apple Watch", isOn: $prefs.watch)
                            .accessibilityIdentifier("watch-access").id(SettingsSection.watch)
                    } footer: {
                        Text(
                            "While Moonship is open and unlocked, your paired watch can request agent updates and send replies you confirm. No SSH keys are shared."
                        )
                    }
                }
                Section("Workspace") {
                    Button("Computers", systemImage: "laptopcomputer") { fleet.panel = .connections }.id(
                        SettingsSection.workspace)
                    Button("Commands", systemImage: "command") { fleet.panel = .commands }
                }
                Section("About Moonship") {
                    NavigationLink("Diagnostics") { DiagnosticsView() }.id(SettingsSection.about)
                    NavigationLink("Acknowledgements") { Acknowledgements() }
                    let info = Bundle.main.infoDictionary ?? [:]
                    let version = info["CFBundleShortVersionString"] as? String ?? ""
                    let build = info["CFBundleVersion"] as? String ?? ""
                    LabeledContent("Moonship", value: "\(version) (\(build))")
                }
            }
            .sheetTitle("Settings")
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    Menu("Settings sections", systemImage: "list.bullet") {
                        ForEach(SettingsSection.allCases, id: \.self) { section in
                            if section != .watch || PhoneWatch.supported {
                                Button(section.title, systemImage: section.icon) {
                                    withAnimation(reduceMotion ? nil : .snappy) {
                                        reader.scrollTo(section, anchor: .top)
                                    }
                                }.accessibilityIdentifier("settings-" + section.rawValue)
                            }
                        }
                    }.accessibilityIdentifier("settings-sections")
                }
            }
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.data]) { result in
            do {
                var custom = try Theme.imported(result.get())
                custom.name = "◆ " + custom.name
                prefs.custom = custom
                prefs.choice = custom.name
            } catch { self.error = error.localizedDescription }
        }
        .alert("Moonship", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: error ?? "")
        }
    }
}

private struct Acknowledgements: View {
    private let parts = ["Acknowledgements.txt", "LICENSE"].compactMap { name in
        guard let url = Bundle.main.url(forResource: name, withExtension: nil),
            let text = try? String(contentsOf: url, encoding: .utf8)
        else { return nil as String? }
        return text
    }.joined(separator: "\n\n").components(separatedBy: "\n\n")

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 12) {
                ForEach(parts.indices, id: \.self) { index in
                    Text(verbatim: parts[index]).font(.footnote).textSelection(.enabled)
                }
            }.padding()
        }.navigationTitle("Acknowledgements").navigationBarTitleDisplayMode(.inline)
    }
}
