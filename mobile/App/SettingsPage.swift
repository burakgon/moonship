import LocalAuthentication
import SwiftUI
import UserNotifications

/// How the Terminal looks and is typed in, what this phone tells of the
/// agents, its lock, and what the app is made of.
struct SettingsPage: View {
    @Environment(Preferences.self) private var preferences
    @Environment(\.scenePhase) private var phase
    /// What the phone's own settings say of Moonship's notifications.
    @State private var permission: UNAuthorizationStatus?
    @State private var asksForAlerts = false
    @State private var lockProblem: String?

    var body: some View {
        @Bindable var prefs = preferences
        Form {
            Section {
                Picker("Font", selection: $prefs.type.family) {
                    ForEach(TypeSettings.families, id: \.self) { Text(verbatim: TypeSettings.title($0)).tag($0) }
                }
                .accessibilityIdentifier("settings-font")
                Stepper("Size \(Int(prefs.type.size)) pt", value: $prefs.type.size, in: 8...28)
                    .monospacedDigit().labeledContentStyle(.automatic).accessibilityIdentifier("settings-size")
                NavigationLink(value: MoreRoute.colours) {
                    LabeledContent("Colors") { Text(verbatim: preferences.colours) }
                }
                .accessibilityIdentifier("settings-colors")
                NavigationLink(value: MoreRoute.keys) {
                    LabeledContent("Key Bar") { Text("\(preferences.keyBar.keys.count) keys") }
                }
                .accessibilityIdentifier("settings-key-bar")
            } header: {
                CardTitle("Terminal")
            }
            Section {
                NavigationLink(value: MoreRoute.talk) {
                    LabeledContent("Talk Instead of Typing") { Text(verbatim: Ears.name(Ears.language)) }
                }
                .accessibilityIdentifier("settings-talk")
            }
            Section {
                Toggle(isOn: alerts) {
                    Text("Notifications")
                    if permission == .denied && preferences.alerts {
                        Text("Not allowed in the phone’s settings").foregroundStyle(Ink.waitingText)
                    } else {
                        // Nothing reaches the phone once the system has put the app to rest.
                        Text("While Moonship is open, and some minutes after").foregroundStyle(Ink.secondary)
                    }
                }
                .accessibilityIdentifier("settings-alerts")
                .askInMiddle(
                    Text("Allow notifications?"), isPresented: $asksForAlerts,
                    message: Text("The phone’s settings do not let Moonship send any.")
                ) {
                    Button("Open Settings") {
                        preferences.alerts = true
                        if let url = URL(string: UIApplication.openNotificationSettingsURLString) {
                            UIApplication.shared.open(url)
                        }
                    }
                }
                if preferences.alerts || AgentAlerts.shared.offered {
                    NavigationLink("Alerts", value: MoreRoute.alerts).accessibilityIdentifier("settings-alert-kinds")
                }
                Toggle("Lock Moonship", isOn: Binding(get: { prefs.lock }, set: setLock))
                    .accessibilityIdentifier("settings-lock")
                    .alert(
                        "The lock was not changed",
                        isPresented: Binding(get: { lockProblem != nil }, set: { if !$0 { lockProblem = nil } })
                    ) {
                        Button("OK", role: .cancel) {}
                    } message: {
                        Text(verbatim: lockProblem ?? "")
                    }
            }
            Section {
                NavigationLink(value: MoreRoute.keptChats) {
                    LabeledContent("Kept Chats") { KeptChatsSize() }
                }
                .accessibilityIdentifier("settings-kept-chats")
            }
            Section {
                NewsLink()
                NavigationLink("Acknowledgements", value: MoreRoute.acknowledgements)
                    .accessibilityIdentifier("settings-acknowledgements")
            }
        }
        .toggleStyle(GreenSwitch())
        .accessibilityIdentifier("settings-page")
        .navigationTitle("Settings").navigationBarTitleDisplayMode(.inline)
        // Changed outside the app, too: looked at each time it is back.
        .task(id: phase) {
            guard phase == .active else { return }
            await readPermission()
        }
    }

    private func readPermission() async {
        permission = await UNUserNotificationCenter.current().notificationSettings().authorizationStatus
    }

    /// On only where alerts can come: what is wanted here, and allowed by the phone.
    private var alerts: Binding<Bool> {
        Binding(
            get: { preferences.alerts && ![.denied, .notDetermined].contains(permission) },
            set: { on in
                // Once refused, they are allowed in the phone's own settings
                // alone: wanted here only by who goes there.
                guard on, permission != .denied else {
                    preferences.alerts = false
                    asksForAlerts = on
                    return
                }
                Task {
                    let allowed = try? await UNUserNotificationCenter.current()
                        .requestAuthorization(options: [.sound, .alert, .badge])
                    preferences.alerts = allowed == true
                    await readPermission()
                }
            })
    }

    private func setLock(_ on: Bool) {
        Task {
            do {
                if try await LAContext().evaluatePolicy(
                    .deviceOwnerAuthentication, localizedReason: String(localized: "Change Moonship lock"))
                {
                    preferences.lock = on
                }
            } catch let error as LAError where [.userCancel, .appCancel, .systemCancel].contains(error.code) {
                // The person's own answer.
            } catch {
                lockProblem = error.localizedDescription
            }
        }
    }
}

/// "What’s New", with this app's version, and a dot until it was read.
private struct NewsLink: View {
    @AppStorage(NewsPage.read) private var readVersion = ""

    var body: some View {
        let version = Diagnostics.version
        let unread = readVersion != version
        NavigationLink(value: MoreRoute.news) {
            LabeledContent {
                Text(verbatim: ComputerStand.phone).monospacedDigit()
            } label: {
                HStack(spacing: 8) {
                    Text("What’s New")
                    if unread { Circle().fill(Brand.blue).frame(width: 8, height: 8).accessibilityHidden(true) }
                }
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("What’s New")
        .accessibilityValue(unread ? Text("Unread · \(version)") : Text(verbatim: version))
        .accessibilityIdentifier("settings-whats-new")
    }
}

/// The licences of what the app is made of.
struct Acknowledgements: View {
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
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Measure.margin).padding(.vertical, 12)
        }
        .navigationTitle("Acknowledgements").navigationBarTitleDisplayMode(.inline)
    }
}

extension TypeSettings {
    static let families = ["SF Mono", "Menlo", "Courier", "CourierNewPSMT"]

    /// A typeface by the name people know; the last goes by its file's name.
    static func title(_ family: String) -> String { family == "CourierNewPSMT" ? "Courier New" : family }
}
