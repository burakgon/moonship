import MoonshipBridge
import MoonshipLink
import SwiftUI

/// How a computer stands with Moonship Direct.
enum DirectStand: Equatable {
    case unpaired, paired
    /// The road leads there (ADR-0087): it knows this device's key, and nobody
    /// has to pair the two.
    case on
    /// Paired, and left aside: SSH alone is used.
    case off
    /// Its access has run out, and is given anew by pairing again.
    case expired

    init(_ profile: Profile) {
        guard profile.link == nil else {
            self = profile.connects == .ssh ? .off : .on
            return
        }
        guard let access = profile.directAccess else {
            self = .unpaired
            return
        }
        self = !access.ticket.valid ? .expired : access.mode == .ssh ? .off : .paired
    }

    var words: String {
        switch self {
        case .unpaired: String(localized: "Not paired")
        case .paired: String(localized: "Paired")
        case .on: String(localized: "On")
        case .off: String(localized: "Off")
        case .expired: String(localized: "Expired")
        }
    }
}

/// The details of a computer's connection, for whoever wants to know them:
/// what carries the work now, and Moonship Direct with it. What is chosen is
/// used at once: the page stays, and shows how that goes.
struct DirectSettings: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @State private var address = ""
    @State private var asked: Action?
    @State private var busy: Action?
    /// What the last check found, and why the last step was not done.
    @State private var found: Double?
    @State private var problem: String?
    /// The step that was tried last: its words stand under its rows.
    @State private var tried = Action.check
    @FocusState private var typing: Bool

    private enum Action { case pair, check, remove }

    private var access: DirectAccess? { host.profile.directAccess }
    /// The computer knows this device's key, and the road leads there.
    private var known: Bool { host.profile.link != nil }
    private var stand: DirectStand { DirectStand(host.profile) }
    private var live: Bool { host.online && host.directDestination != nil }
    /// The computer can be asked over SSH: to let this device in, or no more.
    private var reached: Bool { host.canInteract && host.profile.supportsDirect && host.ssh?.active == true }
    private var written: String { address.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var valid: Bool {
        written.isEmpty || Endpoint(host: written, user: host.profile.endpoint.user).valid
    }

    var body: some View {
        Form {
            Section { state }
            if let access, access.ticket.valid || known {
                Section {
                    // Another way would cut the one a step is asked by.
                    choices(access).disabled(busy != nil)
                } footer: {
                    if !valid {
                        Text("Use a hostname or IP address without a URL scheme or port.")
                            .foregroundStyle(Ink.waitingText).accessibilityIdentifier("direct-hint")
                    }
                }
            } else if known {
                Section { overRoad.disabled(busy != nil) }
            } else {
                Section {
                    pairing
                } footer: {
                    said([.pair])
                }
            }
            if known {
                if let access = host.profile.activeDirect {
                    Section {
                        check(access)
                    } footer: {
                        said([.check])
                    }
                }
            } else if let access {
                Section {
                    LabeledContent("Access Ends") {
                        Text(access.expires.formatted(date: .long, time: .omitted))
                    }
                }
                Section {
                    if access.ticket.valid, access.mode != .ssh { check(access) }
                    remove(access)
                } footer: {
                    said([.check, .remove])
                }
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .accessibilityIdentifier("direct-page")
        .measures([host])
        .pageFoot(cards: true) { ComputerFoot(host: host) }
        .navigationTitle("Details").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(fleet.computerName(host))
        // Also the one that a new pairing brings, or another window writes; but
        // first what was being written as the app was locked.
        .onChange(of: access?.preferred, initial: true) { _, now in
            if !typing { address = fleet.forms[.direct(host.id)] ?? now ?? "" }
        }
        .onChange(of: address) {
            found = nil
            problem = nil
            if typing { fleet.forms[.direct(host.id)] = address }
        }
        // Return, a touch elsewhere, or leaving the page: what was written is meant.
        .onChange(of: typing) { _, typing in if !typing && !appLeft { useAddress() } }
        .onDisappear { if !appLeft { useAddress() } }
    }

    /// The page and its keyboard go because the app was left in the middle of it.
    private var appLeft: Bool { phase != .active || fleet.locked }

    // MARK: How it stands

    @ViewBuilder private var state: some View {
        LabeledContent {
            StandLine(
                dot: live ? Ink.done : stand == .expired ? Ink.waiting : Ink.tertiary, words: stand.words,
                ink: stand == .expired ? Ink.waitingText : Ink.secondary)
        } label: {
            Text(verbatim: "Moonship Direct")
        }
        .accessibilityIdentifier("direct-status")
        if host.online {
            LabeledContent("Transport") {
                Text(
                    verbatim: live
                        ? "QUIC · " + (host.overRelay ? String(localized: "relay") : String(localized: "direct"))
                        : host.throughName ?? host.transportName)
            }
            .accessibilityIdentifier("transport-status")
            if let latency = host.latency {
                LabeledContent("Round Trip") { Text(verbatim: TimingSamples.shown(latency)).monospacedDigit() }
            }
        }
    }

    /// What was said of a step that was not done, under its rows.
    @ViewBuilder private func said(_ steps: [Action]) -> some View {
        if let problem, steps.contains(tried) {
            Text(verbatim: problem).foregroundStyle(Ink.failedText).accessibilityIdentifier("direct-problem")
        }
    }

    // MARK: What is used

    @ViewBuilder private func choices(_ access: DirectAccess) -> some View {
        // Paired by a code alone, it has no sign-in to fall back on.
        if host.profile.supportsDirect {
            Picker(
                "Use",
                selection: Binding(
                    get: { access.mode },
                    set: { mode in
                        var next = access
                        next.mode = mode
                        use(next)
                    })
            ) {
                Text("Automatic").tag(DirectAccess.Mode.automatic)
                Text("Direct Only").tag(DirectAccess.Mode.direct)
                Text("SSH Only").tag(DirectAccess.Mode.ssh)
            }
            .accessibilityIdentifier("direct-use")
        }
        if access.mode != .ssh {
            LabeledContent("Direct Address") {
                TextField(
                    "Direct Address", text: $address, prompt: Text("Saved addresses").foregroundStyle(Ink.tertiary)
                )
                .literalInput().keyboardType(.URL).submitLabel(.done)
                .focused($typing).onSubmit { typing = false }
                .accessibilityIdentifier("direct-address")
            }
            .labeledContentStyle(FieldRow()).contentShape(.rect).onTapGesture { typing = true }
        }
    }

    /// Nothing but the road and a sign-in: which of them is used.
    private var overRoad: some View {
        Picker(
            "Use",
            selection: Binding(
                get: { host.profile.connects },
                set: { mode in change { $0.overSSH = mode == .ssh ? true : nil } })
        ) {
            Text("Automatic").tag(DirectAccess.Mode.automatic)
            Text("SSH Only").tag(DirectAccess.Mode.ssh)
        }
        .accessibilityIdentifier("direct-use")
    }

    private func useAddress() {
        guard var next = access, next.ticket.valid || known, next.mode != .ssh, valid else { return }
        fleet.forms[.direct(host.id)] = nil
        guard written != next.preferred else { return }
        next.preferred = written
        use(next)
    }

    /// Keeps it, and connects anew by it; a computer that was let go stays so.
    private func use(_ access: DirectAccess?) {
        if access == nil, host.profile.direct != nil { AgentAlerts.shared.revoked(host.id) }
        change { $0.direct = access }
    }

    private func change(_ edit: (inout Profile) -> Void) {
        guard fleet.computers.contains(where: { $0 === host }) else { return }
        let old = (host.profile.direct, host.profile.overSSH)
        let pending = host.requestDirect
        host.requestDirect = false
        edit(&host.profile)
        (found, problem) = (nil, nil)
        do {
            try fleet.save()
            if host.state != .idle { host.connect() }
        } catch {
            (host.profile.direct, host.profile.overSSH) = old
            host.requestDirect = pending
            problem = error.localizedDescription
        }
    }

    // MARK: The pairing

    @ViewBuilder private var pairing: some View {
        Button("Scan a Code", systemImage: AddWay.scan.symbol) { fleet.addComputer(by: .scan) }
            .labelStyle(FormActionLabel()).accessibilityIdentifier("direct-scan")
        if reached {
            step("Pair This iPhone or iPad", .pair) { asked = .pair }
                .accessibilityIdentifier("direct-pair")
                .askBeside(
                    Text("Allow Terminal access?"), isPresented: asks(.pair),
                    message: Text(
                        "This device may open Terminals on the Mac for up to 90 days. Only its public key is sent. Screen sharing has separate controls on the Mac."
                    )
                ) {
                    Button("Allow Terminal Access") { Task { await pair() } }
                        .accessibilityIdentifier("direct-confirm")
                }
        }
    }

    private func check(_ access: DirectAccess) -> some View {
        Button {
            typing = false
            Task { await check(access) }
        } label: {
            HStack(spacing: 6) {
                Text("Check Direct")
                Spacer(minLength: Measure.gap)
                if busy == .check {
                    ProgressView().controlSize(.small)
                } else if let found {
                    Text(verbatim: TimingSamples.shown(found)).foregroundStyle(Ink.secondary).monospacedDigit()
                    Image(systemName: "checkmark.circle").foregroundStyle(Ink.done).accessibilityHidden(true)
                }
            }
        }
        .disabled(busy != nil || !valid).accessibilityIdentifier("direct-check")
    }

    /// Where the Mac can be asked, it closes its door too; else only this
    /// device lets go, and the Mac still lists it.
    private func remove(_ access: DirectAccess) -> some View {
        let there = reached
        return step("Remove Pairing…", .remove, role: .destructive) { asked = .remove }
            .accessibilityIdentifier("direct-remove")
            .askBeside(
                Text("Remove the pairing?"), isPresented: asks(.remove),
                message: there
                    ? Text("Direct connections from this device end. Your Terminals stay open on the Mac.")
                    : Text(
                        "The Mac goes on listing this device: revoke it there too, in Settings › Computers and Phones.")
            ) {
                Button(there ? "Revoke on Mac" : "Forget on This Device", role: .destructive) {
                    if there { Task { await revoke(access) } } else { use(nil) }
                }
                .accessibilityIdentifier("direct-remove-now")
            }
    }

    private func asks(_ action: Action) -> Binding<Bool> {
        Binding(get: { asked == action }, set: { asked = $0 ? action : nil })
    }

    private func step(
        _ title: LocalizedStringKey, _ action: Action, role: ButtonRole? = nil, _ start: @escaping () -> Void
    ) -> some View {
        Button(role: role) {
            typing = false
            start()
        } label: {
            HStack {
                Text(title)
                if busy == action {
                    Spacer(minLength: Measure.gap)
                    ProgressView().controlSize(.small)
                }
            }
        }
        .disabled(busy != nil)
    }

    private func pair() async {
        guard busy == nil, let ssh = host.ssh, reached, let device = host.profile.installation else { return }
        (busy, tried, problem) = (.pair, .pair, nil)
        defer { busy = nil }
        do {
            var access = try await DirectAccess.enroll(
                session: ssh, user: host.profile.endpoint.user, installation: device)
            // Given anew, it is still reached where the person wrote.
            access.preferred = host.profile.directAccess?.preferred ?? ""
            guard host.ssh === ssh, reached, host.profile.installation == device,
                fleet.computers.contains(where: { $0 === host })
            else {
                try? await access.revoke(on: ssh)
                throw BridgeFailure.disconnected
            }
            use(access)
            if host.profile.direct != access { try? await access.revoke(on: ssh) }
        } catch {
            problem = String(localized: "The Mac did not pair. Look at Settings › Computers and Phones there.")
        }
    }

    private func revoke(_ access: DirectAccess) async {
        guard busy == nil, let ssh = host.ssh else { return }
        (busy, tried, problem) = (.remove, .remove, nil)
        defer { busy = nil }
        do {
            try await access.revoke(on: ssh)
            if host.profile.directAccess == access { use(nil) }
        } catch {
            problem = String(localized: "The Mac did not confirm it. Look at Settings › Computers and Phones there.")
        }
    }

    private func check(_ access: DirectAccess) async {
        guard busy == nil else { return }
        (busy, tried, found, problem) = (.check, .check, nil, nil)
        defer { busy = nil }
        var asked = access
        asked.preferred = written
        var places = access.ticket.road == nil ? [] : [DirectDestination.road(access.ticket)]
        if access.ticket.direct {
            places += asked.routes(host.profile.routes).map {
                DirectDestination(
                    host: $0.host.trimmingCharacters(in: CharacterSet(charactersIn: "[]")), ticket: access.ticket)
            }
        }
        for place in places {
            if let time = try? await place.ping() {
                found = time
                host.directAnswered()
                return
            }
        }
        problem =
            known
            ? String(localized: "No answer: the computer was not reached.")
            : String(localized: "Direct did not answer. Check the address, and UDP on the Mac.")
    }
}
