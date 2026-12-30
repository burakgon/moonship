import MoonshipBridge
import SwiftUI

/// One computer: how it is reached, what it asks where it asks something,
/// and everything that changes that. Connecting stays on the page, which
/// shows how it goes.
struct ComputerPage: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @State private var removing = false
    @State private var clearing = false
    /// How it is signed in to, as the Keychain has it.
    @State private var login: Login?
    /// Says over the page's foot what came of putting its agents to sleep.
    @State private var marking = ListMarking()

    private enum Login { case key, password }

    private var name: String { fleet.computerName(host) }

    var body: some View {
        let stand = ComputerStand(host, version: fleet.morePlace.versions[host.id])
        Form {
            Section { state(stand) }
            asks
            Section { if host.profile.byItself { reached } else { through } }
            Section {
                QuietSleepItem(host: host, say: marking.say).labelStyle(.titleOnly)
                NavigationLink("Diagnostics", value: MoreRoute.diagnostics).accessibilityIdentifier("diagnostics")
                if host.pageProfiles.list != nil {
                    NavigationLink("Browser Profiles", value: MoreRoute.pageProfiles(host.id))
                        .accessibilityIdentifier("computer-page-profiles")
                }
                clear
            }
            Section {
                if host.online || host.state == .dialing {
                    Button("Disconnect") { host.leave() }.accessibilityIdentifier("computer-disconnect")
                }
                remove
            }
        }
        .accessibilityIdentifier("computer-page")
        .measures([host])
        .pageFoot(cards: true) {
            VStack(spacing: 0) {
                ListSaid(marking: marking).padding(.horizontal, Measure.margin).padding(.bottom, Measure.gap)
                ComputerFoot(host: host)
            }
            .animation(.snappy, value: marking.said?.id)
        }
        .navigationTitle(Text(verbatim: name)).navigationBarTitleDisplayMode(.inline)
        .asksDeviceName(of: .computer(host.id))
        .task(id: host.state) {
            let saved = try? Vault.read(Credential.self, host.profile.key)
            login = saved.map { $0.publicKey == nil ? .password : .key }
        }
    }

    // MARK: How it stands

    @ViewBuilder private func state(_ stand: ComputerStand) -> some View {
        LabeledContent("Status") {
            StandLine(
                dot: stand.dot, words: stand.on ? String(localized: "Connected") : stand.short,
                ink: stand.asks ? Ink.waitingText : Ink.secondary)
        }
        .accessibilityIdentifier("computer-status")
        if host.online || host.profile.mode == .moonship {
            LabeledContent("Connection", value: way).accessibilityIdentifier("computer-transport")
        }
        if host.online {
            if let latency = host.latency {
                LabeledContent("Round Trip") { Text(verbatim: TimingSamples.shown(latency)).monospacedDigit() }
                    .accessibilityIdentifier("connection-details")
            }
            if let runs = moonship {
                NavigationLink(value: MoreRoute.updates(host.id)) {
                    LabeledContent("Moonship") { Text(verbatim: runs) }
                }
                .accessibilityIdentifier("computer-moonship")
            }
        }
        if stand.need == .again, !stand.waits {
            Text("\(name) no longer knows this phone").font(.subheadline).foregroundStyle(Ink.waitingText)
                .accessibilityIdentifier("computer-forgotten")
        } else if let why = fleet.why(host) {
            quiet(Text(verbatim: why)).textSelection(.enabled)
        }
        if stand.unreached {
            NavigationLink("Why Can’t I Connect?", value: MoreRoute.why(host.id))
                .lineLimit(2).minimumScaleFactor(0.7)
                .accessibilityIdentifier("why-not-connected")
        }
        if host.hidesScreens {
            quiet(Text("Its screens can be seen once this phone reaches \(name) directly."))
                .accessibilityIdentifier("computer-screens")
        }
        if host.online, host.neighbours.older {
            quiet(Text("Update Moonship on \(name) to have its other computers here."))
                .accessibilityIdentifier("computer-older")
            NavigationLink("Update…", value: MoreRoute.updates(host.id)).accessibilityIdentifier("open-updates")
        }
    }

    private func quiet(_ words: Text) -> some View {
        words.font(.subheadline).foregroundStyle(Ink.secondary)
    }

    /// By which way it is reached. Of one that runs no Moonship there is only
    /// what its person chose to reach it with.
    private var way: String {
        guard host.profile.mode == .moonship else { return host.transportName }
        return host.throughName ?? String(localized: "Directly")
    }

    /// Which Moonship it has, and how that stands to this app's; nil until it
    /// told, and where it runs none.
    private var moonship: String? {
        guard host.profile.mode == .moonship else { return nil }
        guard let version = fleet.morePlace.versions[host.id] else {
            return host.projects.catalog != nil && !host.doesWork ? String(localized: "should be updated") : nil
        }
        // The newest is what that computer calls so, where it tells it.
        let newest = fleet.morePlace.updates.moonship(on: host).map(\.newest) ?? ""
        let behind = ComputerVersion.older(version, than: newest.isEmpty ? ComputerStand.phone : newest)
        return version + " · " + (behind ? String(localized: "should be updated") : String(localized: "up to date"))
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
            NavigationLink("Details", value: MoreRoute.direct(host.id)).accessibilityIdentifier("direct-settings")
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
        case .key: Text("Saved")
        case .password: Text("Password")
        case nil: host.profile.activeDirect != nil ? Text("By code") : Text("Not saved")
        }
    }

    /// Another computer leads to it, which gives it to this phone: there is
    /// no sign-in and no address, until a person writes one.
    @ViewBuilder private var through: some View {
        Button {
            fleet.askName(of: .computer(host.id))
        } label: {
            WayRow(name: "Name") { Text(verbatim: host.profile.name).lineLimit(1).truncationMode(.middle) }
        }
        .buttonStyle(.plain).accessibilityIdentifier("computer-rename")
        Button("Enter Its Address…") { fleet.enterAddress(of: host) }.accessibilityIdentifier("computer-address-enter")
        Toggle(
            "Connect on Launch",
            isOn: Binding(
                get: { host.profile.automatic },
                set: {
                    host.profile.automatic = $0
                    fleet.scheduleSave()
                })
        )
        .toggleStyle(GreenSwitch())
    }

    /// The sites that a person signed in to by way of it.
    private var clear: some View {
        Button("Clear Browser Data…") { clearing = true }
            .accessibilityIdentifier("computer-browser-clear")
            .askBeside(
                Text("Clear browser data?"), isPresented: $clearing,
                message: Text(
                    "This signs you out of the sites you opened via \(name) on this phone and closes its pages.")
            ) {
                Button("Clear", role: .destructive) { host.clearPages() }
                    .accessibilityIdentifier("computer-browser-clear-now")
            }
    }

    // MARK: Letting it go

    private var remove: some View {
        Button("Remove Computer…", role: .destructive) { removing = true }
            .accessibilityIdentifier("computer-remove")
            .askBeside(
                Text("Remove \(name)?"), isPresented: $removing,
                message: Text(verbatim: fleet.parting(with: host).joined(separator: "\n"))
            ) {
                Button("Remove", role: .destructive) { fleet.remove(host) }
                    .accessibilityIdentifier("computer-remove-now")
            }
    }
}

extension Fleet {
    /// Connects a computer from a page that shows how it goes: the person
    /// stays there. Only a sign-in that is needed first opens over it.
    func connectHere(_ host: Computer) {
        guard !finished, computers.contains(where: { $0 === host }), let next = dial(host) else { return }
        if next.state == .login { panel = .login(next.id) }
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
