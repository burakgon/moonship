import MoonshipBridge
import SwiftUI

/// What this phone tells of, on alerts and on the Lock Screen; and, where the build can, what the computers send to it
/// while Moonship is closed.
struct AlertsPage: View {
    @Environment(Preferences.self) private var preferences
    @Environment(Fleet.self) private var fleet
    private let alerts = AgentAlerts.shared

    var body: some View {
        @Bindable var preferences = preferences
        Form {
            Section {
                ForEach(kinds) { kind in
                    Toggle(isOn: on(kind)) { Text(verbatim: Self.name(kind)) }
                        .accessibilityIdentifier("alerts-" + kind.rawValue)
                }
            } header: {
                CardTitle("Tell Me About")
            }
            Section {
                Toggle("Show Agents at Work", isOn: $preferences.atWork).accessibilityIdentifier("alerts-at-work")
            } footer: {
                Text("On the Lock Screen and in the Dynamic Island, for as long as Moonship is awake.")
            }
            if alerts.offered { closed }
        }
        .toggleStyle(GreenSwitch())
        .navigationTitle("Alerts").navigationBarTitleDisplayMode(.inline)
    }

    private var kinds: [AlertKind] { alerts.on ? AlertKind.allCases : AlertKind.allCases.filter(AlertKind.first.contains) }

    private func on(_ kind: AlertKind) -> Binding<Bool> {
        Binding(get: { preferences.alertKinds.contains(kind) }, set: { alerts.choose(kind, $0) })
    }

    static func name(_ kind: AlertKind, bundle: Bundle = .main) -> String {
        switch kind {
        case .asks: String(localized: "Agents Need You", bundle: bundle)
        case .done: String(localized: "Agents Are Done", bundle: bundle)
        case .failed: String(localized: "Agents Failed", bundle: bundle)
        case .limit: String(localized: "Plan Limits", bundle: bundle)
        case .checks: String(localized: "Checks of Pull Requests", bundle: bundle)
        case .tasks: String(localized: "Scheduled Tasks", bundle: bundle)
        case .renewed: String(localized: "Renewed Limits", bundle: bundle)
        case .resets: String(localized: "Banked Resets", bundle: bundle)
        }
    }

    // MARK: While Moonship is closed

    @ViewBuilder private var closed: some View {
        let hosts = fleet.computers.filter { $0.profile.mode == .moonship }
        Section {
            Toggle(isOn: Binding(get: { alerts.on && alerts.stand != .refused }, set: alerts.turn)) {
                Text("Agent Alerts")
                Text(verbatim: Self.says(alerts.stand)).foregroundStyle(alerts.stand == .refused ? Ink.waitingText : Ink.secondary)
            }
            .accessibilityIdentifier("alerts-closed")
            if alerts.stand == .refused {
                Button("Open Settings") {
                    if let url = URL(string: UIApplication.openNotificationSettingsURLString) { UIApplication.shared.open(url) }
                }
            }
        } header: {
            CardTitle("While Moonship Is Closed")
        } footer: {
            Text("Your computers send them, locked for this device. The service that carries them reads none of it.")
        }
        if alerts.on, alerts.stand != .refused, !hosts.isEmpty {
            Section {
                ForEach(hosts) { host in
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(verbatim: fleet.computerName(host))
                            Text(verbatim: Self.says(alerts.there[host.id], test: alerts.tests[host.id], knows: alerts.knows(host.id)))
                                .font(.subheadline).foregroundStyle(Ink.secondary)
                        }
                        Spacer(minLength: 8)
                        if case .off? = alerts.there[host.id] {
                            Button("Turn On") { alerts.turnOn(at: host.id) }.buttonStyle(.bordered)
                        }
                    }
                    .accessibilityElement(children: .contain)
                }
                Button("Send a Test") { alerts.test(of: hosts.map(\.id)) }
                    .disabled(alerts.tests.values.contains(.sending)).accessibilityIdentifier("alerts-test")
            } header: {
                CardTitle("Computers")
            }
        }
    }

    static func says(_ stand: AgentAlerts.Stand, bundle: Bundle = .main) -> String {
        switch stand {
        case .off: String(localized: "Off", bundle: bundle)
        case .whileOpen: String(localized: "While Moonship is open", bundle: bundle)
        case .turningOn: String(localized: "Turning on…", bundle: bundle)
        case .refused: String(localized: "Not allowed in the phone’s settings", bundle: bundle)
        case .silent(let since):
            String(localized: "The alert service has not answered since \(Clock.time(since, zone: .current)).", bundle: bundle)
        case .on: String(localized: "On", bundle: bundle)
        }
    }

    static func says(_ there: AgentAlerts.There?, test: AgentAlerts.Test?, knows: Bool, bundle: Bundle = .main) -> String {
        switch test {
        case .sending?: return String(localized: "Sending…", bundle: bundle)
        case .offline?: return String(localized: "It is not reached now.", bundle: bundle)
        case .answered("sent")?: return String(localized: "The test was sent.", bundle: bundle)
        case .answered?: return String(localized: "The alert service did not take the test.", bundle: bundle)
        case nil: break
        }
        switch there {
        case .on(let quiet?, _)?: return String(localized: "On, but quiet from \(quiet.from) to \(quiet.to)", bundle: bundle)
        case .on(nil, let since?)?:
            return String(localized: "Nothing went out since \(Clock.time(since, zone: .current)).", bundle: bundle)
        case .on?: return String(localized: "On", bundle: bundle)
        case .curl?: return String(localized: "It needs curl to send alerts.", bundle: bundle)
        case .older?: return String(localized: "Update Moonship there to get its alerts.", bundle: bundle)
        case .off(let why)?: return why ?? String(localized: "Stopped on that computer", bundle: bundle)
        case .failed(let why)?: return why
        case nil: return knows ? String(localized: "On", bundle: bundle) : String(localized: "It is told as it is reached next.", bundle: bundle)
        }
    }
}

/// The part of a window that the alerts of closed phones follow: which computers it reaches, and the one question.
/// A build that has no service for them asks nothing and tells nobody.
struct FollowsAlerts: ViewModifier {
    let fleet: Fleet
    @Environment(\.scenePhase) private var phase
    @State private var alerts = AgentAlerts.shared

    func body(content: Content) -> some View {
        if alerts.offered {
            let open = fleet.acceptsNavigation && phase == .active
            let hosts = fleet.computers.map { [$0.id.uuidString, String($0.canInteract), $0.profile.name] }
            content
                .onChange(of: open, initial: true) { alerts.see(fleet, open: open) }
                .onChange(of: hosts) { alerts.see(fleet, open: open) }
                .onChange(of: Preferences.shared.lock) { alerts.see(fleet, open: open) }
                .askInMiddle(
                    Text("Tell you while Moonship is closed?"), isPresented: $alerts.asking,
                    message: Text("Your computers can send an alert as an agent asks you or is done. Only this device can read it.")
                ) {
                    Button("Turn On Alerts") { alerts.turn(true) }
                    Button("Not Now", role: .cancel) {}
                }
        } else {
            content
        }
    }
}
