import MoonshipBridge
import SwiftUI

/// One computer: how it is reached, what it asks where it asks something,
/// and everything that changes that. Connecting stays on the page, which
/// shows how it goes.
struct ComputerPage: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @State private var removing = false
    /// How it is signed in to over SSH, as the Keychain has it.
    @State private var login: Login?

    private enum Login { case key, password }

    var body: some View {
        let stand = ComputerStand(host, version: fleet.morePlace.versions[host.id])
        Form {
            Section { state(stand) }
            asks
            Section { reached }
            Section {
                NavigationLink("Diagnostics", value: MoreRoute.diagnostics).accessibilityIdentifier("diagnostics")
            }
            Section {
                if host.online || host.state == .dialing {
                    Button("Disconnect") { host.disconnect() }.accessibilityIdentifier("computer-disconnect")
                }
                remove
            }
        }
        .accessibilityIdentifier("computer-page")
        .measures([host])
        .pageFoot(cards: true) { ComputerFoot(host: host) }
        .navigationTitle(Text(verbatim: fleet.computerName(host))).navigationBarTitleDisplayMode(.inline)
        .task(id: host.state) {
            let saved = try? Vault.read(Credential.self, host.profile.key)
            login = saved.map { $0.publicKey == nil ? .password : .key }
        }
    }

    // MARK: How it stands

    @ViewBuilder private func state(_ stand: ComputerStand) -> some View {
        LabeledContent("Status") {
            StandLine(
                dot: stand.dot, words: stand.on ? String(localized: "Connected") : stand.words,
                ink: stand.asks ? Ink.waitingText : Ink.secondary)
        }
        .accessibilityIdentifier("computer-status")
        if host.online {
            LabeledContent("Connection", value: Self.carried(host)).accessibilityIdentifier("computer-transport")
            if let latency = host.latency {
                LabeledContent("Round Trip") { Text(verbatim: TimingSamples.shown(latency)).monospacedDigit() }
                    .accessibilityIdentifier("connection-details")
            }
            if let runs = moonship { LabeledContent("Moonship") { Text(verbatim: runs) } }
        } else {
            if let why = host.why {
                Text(verbatim: why).font(.subheadline).foregroundStyle(Ink.secondary).textSelection(.enabled)
            }
            if stand.unreached {
                NavigationLink("Why Can’t I Connect?", value: MoreRoute.why(host.id))
                    .lineLimit(2).minimumScaleFactor(0.7)
                    .accessibilityIdentifier("why-not-connected")
            }
        }
    }

    /// What carries it now, as the person chose or as it found its way.
    static func carried(_ host: Computer) -> String {
        host.directDestination == nil ? host.transportName : String(localized: "Direct") + " · QUIC"
    }

    /// Which Moonship it has, and how that stands to this app's; nil until it
    /// told, and where it runs none.
    private var moonship: String? {
        guard host.profile.mode == .moonship else { return nil }
        guard let version = fleet.morePlace.versions[host.id] else {
            return host.projects.catalog != nil && !host.doesWork ? String(localized: "should be updated") : nil
        }
        return version + " · "
            + (ComputerVersion.older(version, than: ComputerStand.phone)
                ? String(localized: "should be updated") : String(localized: "up to date"))
    }

    /// What it needs before it can be connected.
    @ViewBuilder private var asks: some View {
        if case .verify(let key) = host.state { Verification(host: host, key: key) }
        if case .replaced = host.state {
            Section {
                Text("Moonship restarted on this computer. The Terminals that were open there are closed.")
                Button("Review New Terminals") { host.resumeNewKeeper() }.accessibilityIdentifier("review-terminals")
            }
        }
    }

    // MARK: How it is reached

    @ViewBuilder private var reached: some View {
        NavigationLink(value: MoreRoute.address(host.id)) {
            LabeledContent("Name and Address") { Text(verbatim: host.profile.endpoint.host).lineLimit(1) }
        }
        .accessibilityIdentifier("computer-edit")
        NavigationLink(value: MoreRoute.signIn(host.id)) { LabeledContent("Sign-In") { signIn } }
            .accessibilityIdentifier("computer-login")
        if host.profile.mode == .moonship && host.profile.route == nil {
            NavigationLink(value: MoreRoute.direct(host.id)) {
                LabeledContent("Moonship Direct") { Text(verbatim: DirectStand(host.profile).words) }
            }
            .accessibilityIdentifier("direct-settings")
        }
        if host.profile.supportsStandby {
            Toggle(
                "Keep a Standby Connection",
                isOn: Binding(get: { host.profile.usesStandby }, set: host.setStandby)
            )
            .toggleStyle(GreenSwitch()).accessibilityIdentifier("live-standby")
        }
    }

    private var signIn: Text {
        switch login {
        case .key: Text("SSH key")
        case .password: Text("Password")
        case nil: host.profile.activeDirect != nil ? Text("By code") : Text("Not saved")
        }
    }

    // MARK: Letting it go

    private var remove: some View {
        Button("Remove Computer…", role: .destructive) { removing = true }
            .accessibilityIdentifier("computer-remove")
            .askBeside(
                Text("Remove \(fleet.computerName(host))?"), isPresented: $removing, message: Text(verbatim: leaves)
            ) {
                Button("Remove", role: .destructive) { fleet.remove(host) }
                    .accessibilityIdentifier("computer-remove-now")
            }
    }

    /// What goes with it, and what stays there.
    private var leaves: String {
        let here = String(localized: "Its sign-in leaves this device. Its Terminals keep running on the computer.")
        guard host.profile.directAccess != nil else { return here }
        return here + " "
            + String(
                localized:
                    "The Mac goes on listing this device: revoke it there too, in Settings › Computers and Phones.")
    }
}

extension Fleet {
    /// Connects a computer from a page that shows how it goes: the person
    /// stays there. Only a sign-in that is needed first opens over it.
    func connectHere(_ host: Computer) {
        guard !finished, computers.contains(where: { $0 === host }) else { return }
        switch host.state {
        case .idle, .suspended, .stopped: host.connect()
        case .online, .dialing, .login, .verify, .replaced: break
        }
        if host.state == .login { panel = .login(host.id) }
    }
}

extension View {
    /// Said of a page that says how computers are connected, for as long as
    /// it is in front.
    func measures(_ hosts: [Computer]) -> some View { modifier(Measures(hosts: hosts)) }
}

private struct Measures: ViewModifier {
    let hosts: [Computer]
    @State private var held = [Computer]()

    func body(content: Content) -> some View {
        content
            .onAppear {
                guard held.isEmpty else { return }
                held = hosts
                for host in held { host.measuring += 1 }
            }
            .onDisappear {
                for host in held { host.measuring -= 1 }
                held = []
            }
    }
}
