import MoonshipBridge
import MoonshipLink
import SwiftUI

struct DirectSettings: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var type
    let host: Computer
    @State private var mode: DirectAccess.Mode = .automatic
    @State private var preferred = ""
    @State private var busy = false
    @State private var question: Action?
    @State private var feedback: String?
    @State private var result: Double?
    @State private var checking = false
    @FocusState private var editingAddress: Bool
    @Environment(\.theme) private var theme
    private enum Action { case enroll, revoke, remove }
    private var isLive: Bool { host.online && host.directDestination != nil }
    private var canEnroll: Bool { host.canInteract && host.profile.supportsDirect && host.ssh?.active == true }
    private var selectedAddress: String { preferred.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var valid: Bool {
        selectedAddress.isEmpty || Endpoint(host: selectedAddress, user: host.profile.endpoint.user).valid
    }

    var body: some View {
        Form {
            Section {
                VStack(alignment: .leading, spacing: 12) {
                    HStack {
                        Image(systemName: "bolt.horizontal.circle.fill")
                            .font(.largeTitle).symbolRenderingMode(.hierarchical)
                            .foregroundStyle(isLive ? StatusInk.finished.color : StatusInk.working.color)
                        Text(verbatim: "Moonship Direct").font(.headline)
                    }.accessibilityElement(children: .combine)
                    if host.online {
                        HStack {
                            StatusDot(color: host.statusColor)
                            Text(verbatim: host.transportName).font(.subheadline.weight(.semibold))
                            if !type.isAccessibilitySize, let latency = host.latency {
                                Spacer()
                                Text(verbatim: TimingSamples.time(latency)).font(.subheadline.monospacedDigit())
                            }
                        }.accessibilityIdentifier("transport-status")
                        if type.isAccessibilitySize, let latency = host.latency {
                            Text(verbatim: TimingSamples.time(latency)).font(.subheadline.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                        Text(verbatim: host.address).font(.system(.footnote, design: .monospaced))
                            .foregroundStyle(.secondary).textSelection(.enabled)
                    } else {
                        Text(host.statusLabel).foregroundStyle(.secondary)
                    }
                }.padding(.vertical, 6)
                if let access = host.profile.directAccess, access.ticket.valid, mode != .ssh {
                    checkButton(access)
                }
            } footer: {
                if host.profile.directAccess?.ticket.valid != true {
                    Text(
                        "Pair once with a verified Mac. QUIC carries the terminal and live video over the network you choose."
                    )
                }
            }
            if let access = host.profile.directAccess, access.ticket.valid {
                if host.profile.supportsDirect {
                    Section {
                        Picker("Transport", selection: $mode) {
                            Text("Automatic").tag(DirectAccess.Mode.automatic)
                            Text("Direct only").tag(DirectAccess.Mode.direct)
                            Text("SSH only").tag(DirectAccess.Mode.ssh)
                        }.pickerStyle(.inline)
                    } footer: {
                        switch mode {
                        case .automatic:
                            Text(
                                "Try Direct first. Use SSH for files, tunnels and as a backup when UDP is unavailable.")
                        case .direct: Text("Use only QUIC. SSH tools such as files and tunnels stay offline.")
                        case .ssh: Text("Keep the pairing on this device and connect using SSH.")
                        }
                    }
                }
                Section {
                    if mode != .ssh { addressField }
                    Button("Apply and connect", systemImage: "checkmark") {
                        var updated = access
                        if mode != .ssh { updated.preferred = selectedAddress }
                        updated.mode = mode
                        apply(updated)
                    }
                    .disabled(
                        (!valid && mode != .ssh)
                            || (isLive && mode == access.mode && selectedAddress == access.preferred)
                    )
                    .accessibilityIdentifier("direct-apply")
                } footer: {
                    if mode != .ssh { addressHelp }
                }
            } else {
                Section {
                    Button("Scan pairing code", systemImage: "qrcode.viewfinder") {
                        fleet.panel = .pairing
                    }.accessibilityIdentifier("direct-scan")
                    addressField
                    Button("Pair this iPhone or iPad", systemImage: "lock.shield") { question = .enroll }
                        .disabled(!canEnroll || !valid).accessibilityIdentifier("direct-pair")
                } header: {
                    Text("Set up on this Mac")
                } footer: {
                    VStack(alignment: .leading, spacing: 8) {
                        Text(
                            "On your Mac, choose Computers → Connect phone in Moonship. Or authorize this device using a verified SSH connection."
                        )
                        addressHelp
                    }
                }
            }

            if let access = host.profile.directAccess {
                Section {
                    LabeledContent(
                        "Access expires", value: access.expires.formatted(date: .abbreviated, time: .omitted))
                    LabeledContent("Device key") {
                        Text(
                            verbatim: access.ticket.identity.pin.prefix(6).map { String(format: "%02X", $0) }.joined(
                                separator: " ")
                        )
                        .font(.system(.footnote, design: .monospaced)).textSelection(.enabled)
                    }
                    if canEnroll {
                        Button("Revoke on Mac", role: .destructive) { question = .revoke }
                    } else {
                        Button("Forget on this device", role: .destructive) { question = .remove }
                    }
                } footer: {
                    Text(
                        "Revoke a key on the Mac to block it immediately. Removing a local copy leaves the Mac’s access list unchanged."
                    )
                }
            }
        }
        .navigationTitle("Direct").navigationBarTitleDisplayMode(.inline)
        .disabled(busy)
        .scrollDismissesKeyboard(.interactively)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if let feedback {
                HStack(alignment: .top, spacing: 8) {
                    Text(verbatim: feedback).font(.callout).fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Button("Close", systemImage: "xmark") { self.feedback = nil }
                        .labelStyle(.iconOnly).buttonStyle(IconAction())
                }.padding(.horizontal, 16).padding(.vertical, 10)
                    .background(.regularMaterial)
            } else if busy && !checking {
                ProgressView().frame(maxWidth: .infinity).padding(14).background(.bar)
            }
        }
        .onAppear {
            if let access = host.profile.directAccess {
                preferred = access.preferred
                mode = access.mode
            }
        }
        .onChange(of: preferred) {
            result = nil
            feedback = nil
        }
        .onChange(of: mode) {
            result = nil
            feedback = nil
        }
        .confirmationDialog(
            "Moonship Direct", isPresented: Binding(get: { question != nil }, set: { if !$0 { question = nil } }),
            titleVisibility: .visible, presenting: question
        ) { action in
            switch action {
            case .enroll:
                Button("Allow terminal access") { Task { await enroll() } }.accessibilityIdentifier("direct-confirm")
            case .revoke:
                Button("Revoke on Mac", role: .destructive) { Task { await revoke() } }
            case .remove:
                Button("Forget on this device", role: .destructive) { apply(nil) }
            }
        } message: { action in
            if action == .enroll {
                Text(
                    "Allow this device to open terminals on the Mac for up to 90 days. Only its public key is sent. Screen sharing has separate controls on the Mac."
                )
            } else {
                Text("Direct connections from this device will end. Your terminals stay open on the Mac.")
            }
        }
    }

    private func checkButton(_ access: DirectAccess) -> some View {
        Button {
            editingAddress = false
            Task { await check(access) }
        } label: {
            let stacked = type >= .xxLarge
            let layout =
                stacked
                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6))
                : AnyLayout(HStackLayout(spacing: 8))
            layout {
                if !stacked {
                    if checking {
                        ProgressView()
                    } else if result != nil {
                        Image(systemName: "checkmark.circle.fill").foregroundStyle(StatusInk.finished.color)
                    } else {
                        Image(systemName: "waveform.path.ecg")
                    }
                }
                if checking {
                    Text("Checking Direct…")
                } else if let result {
                    Text("Verified round trip").font(.subheadline).foregroundStyle(.primary)
                    if !stacked { Spacer(minLength: 0) }
                    Text(verbatim: TimingSamples.time(result)).font(.body.weight(.semibold).monospacedDigit())
                        .foregroundStyle(StatusInk.finished.color)
                } else {
                    Text("Check Direct")
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading).contentShape(.rect)
        }
        .accessibilityIdentifier("direct-check")
        .accessibilityHint(result == nil ? Text("") : Text("Check again"))
        .disabled(!valid)
    }

    private var addressField: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Direct address (optional)").font(.subheadline.weight(.medium))
            TextField(
                "Direct address (optional)", text: $preferred,
                prompt: Text(verbatim: "mac.local").foregroundStyle(theme.muted)
            )
            .literalInput().keyboardType(.URL)
            .focused($editingAddress).submitLabel(.done).onSubmit { editingAddress = false }
            .accessibilityIdentifier("direct-address")
            if !valid {
                Text("Use a hostname or IP address without a URL scheme or port.")
                    .font(.footnote).foregroundStyle(StatusInk.waiting.color)
            }
        }.padding(.vertical, 4)
    }
    private var addressHelp: some View {
        Text("Leave blank to use the computer’s saved addresses, or choose a LAN, VPN or Tailscale address.")
    }

    private func apply(_ access: DirectAccess?) {
        guard fleet.computers.contains(where: { $0 === host }) else { return }
        let old = host.profile.direct
        let pending = host.requestDirect
        host.requestDirect = false
        host.profile.direct = access
        do {
            try fleet.save()
            host.connect()
            dismiss()
        } catch {
            host.profile.direct = old
            host.requestDirect = pending
            feedback = error.localizedDescription
        }
    }

    private func enroll() async {
        guard !busy, let ssh = host.ssh, canEnroll, let device = host.profile.installation else { return }
        busy = true
        feedback = nil
        defer { busy = false }
        do {
            var access = try await DirectAccess.enroll(
                session: ssh, user: host.profile.endpoint.user, installation: device)
            guard host.ssh === ssh, canEnroll, host.profile.installation == device,
                fleet.computers.contains(where: { $0 === host })
            else {
                try? await access.revoke(on: ssh)
                throw BridgeFailure.disconnected
            }
            access.preferred = selectedAddress
            apply(access)
            if host.profile.direct != access { try? await access.revoke(on: ssh) }
        } catch {
            feedback = String(
                localized: "Couldn’t pair. Open Moonship on this Mac and check Direct in the Moonship menu."
            )
        }
    }

    private func revoke() async {
        guard !busy, let ssh = host.ssh, let access = host.profile.directAccess else { return }
        busy = true
        defer { busy = false }
        do {
            try await access.revoke(on: ssh)
            guard host.profile.directAccess == access else { return }
            apply(nil)
        } catch {
            feedback = String(localized: "Revocation wasn’t confirmed. Check the device list on the Mac.")
        }
    }

    private func check(_ access: DirectAccess) async {
        guard !busy else { return }
        busy = true
        checking = true
        result = nil
        feedback = nil
        defer {
            busy = false
            checking = false
        }
        var updated = access
        updated.preferred = selectedAddress
        for route in updated.routes(host.profile.routes) {
            let endpoint = DirectDestination(
                host: route.host.trimmingCharacters(in: CharacterSet(charactersIn: "[]")),
                ticket: access.ticket)
            if let ms = try? await endpoint.ping() {
                result = ms
                return
            }
        }
        feedback = String(localized: "Direct didn’t respond. Check the selected address and UDP access on the Mac.")
    }
}
