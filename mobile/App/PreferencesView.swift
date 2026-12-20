import LocalAuthentication
import MoonshipBridge
import SwiftUI
import UserNotifications

/// Computers: each with its connection, and one way to add another.
struct Connections: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss

    private func row(_ host: Computer) -> some View {
        NavigationLink {
            ComputerPage(host: host)
        } label: {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(verbatim: fleet.computerName(host)).font(.headline).lineLimit(1)
                    HStack(spacing: 5) {
                        Circle().fill(host.online ? Ink.done : Ink.tertiary).frame(width: 7, height: 7)
                        Text(host.statusLabel)
                        if host.online { Text(verbatim: "· " + host.transportName) }
                    }
                    .font(.subheadline).foregroundStyle(Ink.secondary)
                }
                Spacer(minLength: 4)
                if !host.online && host.state != .dialing {
                    Button(host.state == .login ? "Sign in" : "Connect") { fleet.connect(host) }
                        .buttonStyle(.bordered).font(.subheadline.weight(.semibold))
                }
            }
            .frame(minHeight: 48)
        }
        .accessibilityIdentifier("computer-" + host.profile.name)
    }

    var body: some View {
        List {
            if fleet.computers.isEmpty {
                Text("Add the computer your agents run on. Moonship on a Mac shows a code to scan.")
                    .foregroundStyle(Ink.secondary)
            }
            ForEach(fleet.computers) { host in
                Section {
                    row(host)
                    // What made Moonship open Computers stays in view here.
                    if case .verify(let key) = host.state { Verification(host: host, key: key) }
                    if case .replaced = host.state {
                        Button("Review new terminals") { host.resumeNewKeeper() }
                    }
                    if !host.online, let detail = host.detail {
                        Text(verbatim: detail).font(.footnote).foregroundStyle(Ink.secondary)
                            .textSelection(.enabled)
                    }
                    if !host.online, host.state != .dialing {
                        NavigationLink("Why can't I connect?") { WhyNotConnected(host: host) }
                            .accessibilityIdentifier("why-not-connected")
                    }
                }
            }
            Section {
                AddComputer()
            }
        }
        .tint(.primary)
        .sheetTitle("Computers")
    }
}

/// "Add computer": the ways to reach one, in one place.
struct AddComputer: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        Menu {
            Button("Scan a code", systemImage: "qrcode.viewfinder") { fleet.panel = .pairing }
                .accessibilityIdentifier("computer-pair")
            Button("Enter a code", systemImage: "keyboard") { fleet.panel = .pairingCode }
            Button("Find one nearby", systemImage: "dot.radiowaves.left.and.right") { fleet.panel = .discover }
                .accessibilityIdentifier("discover-computers")
            Button("Enter an address (SSH)", systemImage: "network") { fleet.panel = .computer(nil) }
        } label: {
            Label("Add computer", systemImage: "plus").frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityIdentifier("add-computer")
    }
}

/// One computer: its connection, Direct, sign-in, and the ways to let it go.
private struct ComputerPage: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @State private var removing = false

    var body: some View {
        List {
            Section {
                LabeledContent("Status") {
                    Text(host.statusLabel)
                }
                if host.online { LabeledContent("Connection", value: host.transportName) }
                LabeledContent("Account") { Text(verbatim: host.profile.accountLabel).textSelection(.enabled) }
                if let latency = host.latency {
                    LabeledContent("Round trip", value: String(format: "%.0f ms", latency))
                        .accessibilityIdentifier("connection-details")
                }
                if case .verify(let key) = host.state { Verification(host: host, key: key) }
                if case .replaced = host.state { Button("Review new terminals") { host.resumeNewKeeper() } }
                if !host.online, let detail = host.detail {
                    Text(verbatim: detail).font(.footnote).foregroundStyle(Ink.secondary).textSelection(.enabled)
                }
            }
            Section {
                if host.profile.mode == .moonship && host.profile.route == nil {
                    NavigationLink("Moonship Direct") { DirectSettings(host: host) }
                        .accessibilityIdentifier("direct-settings")
                }
                if host.profile.supportsStandby {
                    Toggle(
                        "Keep a standby connection",
                        isOn: Binding(get: { host.profile.usesStandby }, set: host.setStandby)
                    ).toggleStyle(GreenSwitch()).accessibilityIdentifier("live-standby")
                }
                Button(host.state == .login ? "Sign in…" : "Change sign-in…") { fleet.panel = .login(host.id) }
                Button("Edit computer…") { fleet.panel = .computer(host.id) }
            }
            Section {
                if host.online || host.state == .dialing {
                    Button("Disconnect") { host.disconnect() }
                } else {
                    Button("Connect") { fleet.connect(host) }
                }
                Button("Remove computer…", role: .destructive) { removing = true }
            }
            Section {
                NavigationLink("Diagnostics") { DiagnosticsView() }
            }
        }
        .navigationTitle(fleet.computerName(host)).navigationBarTitleDisplayMode(.inline)
        .confirmationDialog(
            "Remove \(host.profile.name)?", isPresented: $removing, titleVisibility: .visible
        ) {
            Button("Remove", role: .destructive) { fleet.remove(host) }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Its sign-in leaves this device. Its terminals keep running on the computer.")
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
        ScrollViewReader { _ in
            Form {
                Section {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(verbatim: "❯ git status").foregroundStyle(Color(rgb: theme.foreground))
                        Text(verbatim: "  main ✓").foregroundStyle(Color(rgb: theme.indexed(2)))
                        Text(verbatim: "❯ ▏").foregroundStyle(theme.tint)
                    }
                    .font(Font(preferences.type.font() as CTFont))
                    .padding(14).frame(maxWidth: .infinity, alignment: .leading)
                    .background(theme.sheet, in: .rect(cornerRadius: 16))
                    Picker("Theme", selection: $prefs.choice) {
                        Text("System").tag("System")
                        Text("Light").tag(Theme.light.name)
                        Text("Dark").tag(Theme.dark.name)
                        Text("OLED").tag(Theme.oled.name)
                        if let custom = prefs.custom { Text(verbatim: custom.name).tag(custom.name) }
                    }
                    Button("Import Ghostty or iTerm theme", systemImage: "square.and.arrow.down") { importing = true }
                        .labelStyle(FormActionLabel())
                } header: {
                    Text("Appearance")
                }
                Section {
                    Picker("Font", selection: $prefs.type.family) {
                        ForEach(["SF Mono", "Menlo", "Courier", "CourierNewPSMT"], id: \.self) { family in
                            Text(verbatim: family).tag(family)
                        }
                    }
                    Stepper("Size \(Int(prefs.type.size)) pt", value: $prefs.type.size, in: 8...28)
                } header: {
                    Text("Text")
                } footer: {
                    Text("In a terminal, autocorrect and capitals are off: what you type goes as you typed it.")
                }
                Section {
                    Button("Key bar") { fleet.panel = .keyBar }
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
                    )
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
                    Text("Alerts and lock")
                } footer: {
                    Text(
                        "Alerts come while Moonship is open or was open in the last minutes."
                    ).foregroundStyle(theme.muted).fixedSize(horizontal: false, vertical: true)
                }
                Section("About Moonship") {
                    ReleaseNotesLink()
                    NavigationLink("Acknowledgements") { Acknowledgements() }
                }
            }
        }
        .toggleStyle(GreenSwitch())
        .sheetTitle("Settings")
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

/// A switch that is green when on, while the rest of the app is ink.
struct GreenSwitch: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        Toggle(configuration).toggleStyle(.switch).tint(.green)
    }
}

/// "Why can't I connect?" (0.31): what was tried, what answered, and what
/// to look at on the computer.
struct WhyNotConnected: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet

    var body: some View {
        List {
            Section("What was tried") {
                let endpoint = host.profile.endpoint
                LabeledContent("Address", value: endpoint.host + (endpoint.port == 22 ? "" : ":\(endpoint.port)"))
                if host.profile.mode == .moonship {
                    LabeledContent("Way", value: host.profile.activeDirect != nil
                        ? String(localized: "Paired with a code") : String(localized: "SSH, then Moonship there"))
                } else {
                    LabeledContent("Way", value: String(localized: "SSH"))
                }
                if !host.profile.alternate.isEmpty { LabeledContent("Backup address", value: host.profile.alternate) }
                LabeledContent("Account") { Text(verbatim: host.profile.accountLabel) }
            }
            Section("What answered") {
                if let loss = host.keeperLoss {
                    TimelineView(.periodic(from: loss.since, by: 1)) { tick in
                        let here = loss.mac ? "this Mac" : "this computer"
                        let hint = tick.date.timeIntervalSince(loss.since) > 10
                            ? " If this stays, quit Moonship and open it again: your Terminals keep running." : ""
                        Text(verbatim: "Moonship lost touch with its background program on \(here). Reconnecting…\(hint)")
                            .textSelection(.enabled)
                    }
                } else {
                    Text(verbatim: host.detail ?? String(localized: "Nothing answered: the computer was not reached."))
                        .textSelection(.enabled)
                }
            }
            Section("Look on the computer") {
                Text("Moonship is open there, and the computer is awake.")
                Text("This phone and the computer are on the same network, or both on Tailscale.")
                Text("In Moonship there: Computers ▸ Connect a Phone… still lists this phone; pair again where it does not.")
                if host.profile.mode != .moonship || host.profile.activeDirect == nil {
                    Text("For SSH: Remote Login is on in the computer's settings, and the account above may sign in.")
                }
            }
            Section {
                Button("Try Again") { fleet.connect(host) }.fontWeight(.semibold)
                Button("Edit computer…") { fleet.panel = .computer(host.id) }
            }
        }
        .navigationTitle("Why can't I connect?").navigationBarTitleDisplayMode(.inline)
    }
}
