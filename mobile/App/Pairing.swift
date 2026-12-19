import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers

struct SheetTitle: ViewModifier {
    @Environment(\.dismiss) private var dismiss
    /// In one of the list's tabs (0.31), and not a sheet over it: nothing
    /// to close.
    @Environment(\.asTab) private var asTab
    @Environment(\.isPresented) private var presented
    let title: LocalizedStringKey
    func body(content: Content) -> some View {
        content.navigationTitle(title).navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if !asTab || presented {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Close", systemImage: "xmark") { dismiss() }.keyboardShortcut(.cancelAction)
                    }
                }
            }
    }
}

extension View {
    func sheetTitle(_ title: LocalizedStringKey) -> some View { modifier(SheetTitle(title: title)) }
    // On iPad the floating number pad intercepts the first tap outside
    // its popover, including taps on the form's primary action.
    func numericInput() -> some View {
        keyboardType(UIDevice.current.userInterfaceIdiom == .pad ? .numbersAndPunctuation : .numberPad)
    }
    func literalInput() -> some View { textInputAutocapitalization(.never).autocorrectionDisabled() }
}

/// Give large type the whole row. Keeping a leading symbol beside a long
/// translation can leave just one letter of a word on the following line.
struct FormActionLabel: LabelStyle {
    @Environment(\.dynamicTypeSize) private var type

    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 12) {
            if !type.isAccessibilitySize {
                configuration.icon.frame(width: 26).accessibilityHidden(true)
            }
            configuration.title.fixedSize(horizontal: false, vertical: true)
        }.frame(minHeight: 44, alignment: .leading)
    }
}

struct ComputerEditor: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    let host: Computer?
    @State private var profile: Profile
    @State private var scan = false
    @State private var scanned: Pairing?
    @State private var error: String?
    @State private var remove = false

    @State private var port: String
    @State private var portSelection: TextSelection?
    @State private var advanced: Bool
    @FocusState private var field: ConnectionField?
    @Environment(\.theme) private var theme
    private var edited: Profile { profile.edited(port: port) }

    private func invalidPort(_ current: ConnectionField) -> Bool {
        if current == .port { return Profile.connectionPort(port) == 0 }
        if current == .proxyPort, case .proxy(let proxy) = profile.route { return proxy.port == 0 }
        return false
    }

    private var discover: some View {
        Button {
            field = nil
            find = true
        } label: {
            HStack(spacing: 10) {
                Label {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Find computers").font(.body.weight(.medium)).foregroundStyle(.primary)
                        Text("Local network or Tailscale").font(.subheadline).foregroundStyle(
                            theme.muted)
                    }
                } icon: {
                    Image(systemName: "dot.radiowaves.left.and.right").foregroundStyle(theme.tint)
                }
                .labelStyle(FormActionLabel())
                Spacer(minLength: 0)
                Image(systemName: "chevron.forward").font(.footnote.weight(.medium))
                    .foregroundStyle(theme.muted).accessibilityHidden(true)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(.rect)
        }.buttonStyle(.plain).accessibilityIdentifier("computer-find")
    }

    private var fields: some View {
        Section {
            VStack(alignment: .leading, spacing: 6) {
                Text("Hostname or IP address").font(.subheadline.weight(.medium))
                TextField(
                    "Hostname or IP address", text: $profile.endpoint.host,
                    prompt: Text(verbatim: "mac.local").foregroundStyle(theme.muted)
                )
                .keyboardType(.URL).literalInput().accessibilityIdentifier("computer-address")
                .focused($field, equals: .address).submitLabel(.next).onSubmit { field = .user }
            }.padding(.vertical, 4).contentShape(.rect).onTapGesture { field = .address }.id(ConnectionField.address)
            VStack(alignment: .leading, spacing: 6) {
                Text("Username").font(.subheadline.weight(.medium))
                TextField(
                    "Username", text: $profile.endpoint.user,
                    prompt: Text("e.g. sam").foregroundStyle(theme.muted)
                )
                .textContentType(.username).literalInput().accessibilityIdentifier("computer-user")
                .focused($field, equals: .user).submitLabel(.done).onSubmit { field = nil }
            }.padding(.vertical, 4).contentShape(.rect).onTapGesture { field = .user }.id(ConnectionField.user)
            LabeledContent("SSH port") {
                TextField(
                    "Port", text: $port, selection: $portSelection,
                    prompt: Text(verbatim: "22").foregroundStyle(theme.muted)
                )
                .numericInput().multilineTextAlignment(.trailing)
                .focused($field, equals: .port).accessibilityIdentifier("computer-port")
            }.contentShape(.rect).onTapGesture { field = .port }.id(ConnectionField.port)
        } footer: {
            if let issue = edited.saveIssue {
                if issue != .port || field != .port {
                    Text(issue.guidance)
                        .foregroundStyle(issue == .address || issue == .account ? theme.muted : StatusInk.waiting.color)
                        .accessibilityIdentifier("connection-hint")
                }
            } else if host == nil {
                if scanned != nil {
                    Text("The host key must match the code, even if you change the address.")
                } else {
                    Text("You’ll verify the computer before signing in.")
                }
            }
        }
    }

    @ViewBuilder private var advancedOptions: some View {
        RouteEditor(profile: $profile, field: $field)
        if profile.supportsStandby {
            Section {
                Toggle(
                    "Keep a standby connection",
                    isOn: Binding(
                        get: { profile.standby == true }, set: { profile.standby = $0 }
                    )
                ).toggleStyle(GreenSwitch()).accessibilityIdentifier("standby")
            } footer: {
                Text(
                    "Keep a second SSH sign-in ready while viewing a terminal. It uses the alternate address when set. This may use more battery and data. Both connections can fail together."
                )
            }
        }
        if profile.mode != .moonship && profile.route == nil {
            Section {
                Toggle(
                    "Use Mosh for shells", isOn: Binding(get: { profile.mosh == true }, set: { profile.mosh = $0 })
                ).toggleStyle(GreenSwitch())
            } footer: {
                Text(
                    "Start with SSH, then carry terminal traffic over UDP. Requires mosh-server on the computer. Use a named session to keep programs running after the app closes."
                )
            }
        }
    }

    @State private var find: Bool
    init(_ host: Computer?, find: Bool = false) {
        self.host = host
        _find = State(initialValue: find)
        _port = State(initialValue: String(host?.profile.endpoint.port ?? 22))
        _advanced = State(
            initialValue: host?.profile.route != nil || host?.profile.alternate.isEmpty == false
                || host?.profile.usesMosh == true || host?.profile.usesStandby == true)
        _profile = State(initialValue: host?.profile ?? Profile(name: "", endpoint: Endpoint(host: "", user: "")))
    }

    var body: some View {
        ScrollViewReader { reader in
            Form {
                fields
                if host == nil {
                    Section {
                        Button("Scan pairing code", systemImage: "qrcode.viewfinder") {
                            field = nil
                            scan = true
                        }
                        .labelStyle(FormActionLabel()).accessibilityIdentifier("editor-pair")
                        if scanned == nil {
                            discover
                        } else {
                            Button("Remove pairing code", systemImage: "xmark.circle") {
                                // This is a new, unsaved draft. Never remove a saved computer’s pins.
                                scanned = nil
                                profile.endpoint.fingerprints = []
                                error = nil
                            }.labelStyle(FormActionLabel())
                                .accessibilityIdentifier("editor-unpair")
                        }
                    }
                }
                Section {
                    Picker("Connection", selection: $profile.mode) {
                        ForEach(ConnectionMode.allCases) { Text(verbatim: $0.rawValue).tag($0) }
                    }
                    if profile.mode.multiplexer != nil {
                        TextField(
                            "Session name",
                            text: Binding(get: { profile.firstSession ?? "" }, set: { profile.firstSession = $0 }),
                            prompt: Text("moonship").foregroundStyle(theme.muted)
                        ).literalInput().focused($field, equals: .session).id(ConnectionField.session)
                    }
                    TextField(
                        "Name (optional)", text: $profile.name,
                        prompt: Text("Name (optional)").foregroundStyle(theme.muted)
                    ).focused($field, equals: .name).accessibilityIdentifier("computer-name").id(ConnectionField.name)
                    Toggle("Connect on launch", isOn: $profile.automatic).toggleStyle(GreenSwitch())
                } footer: {
                    if profile.mode == .moonship {
                        Text("Choose SSH if Moonship isn’t installed on the computer.").foregroundStyle(theme.muted)
                    }
                }
                Section {
                    DisclosureGroup("Advanced connection settings", isExpanded: $advanced) {
                        TextField("Alternate address", text: $profile.alternate).literalInput().keyboardType(.URL)
                            .focused(
                                $field, equals: .alternate
                            ).id(ConnectionField.alternate)
                    }.accessibilityIdentifier("connection-advanced")
                } footer: {
                    if advanced {
                        Text(
                            "Use the same computer’s LAN or VPN address. Both routes must present a verified host key.")
                    } else {
                        Text("Alternate address, proxy and session options")
                    }
                }
                if advanced { advancedOptions }
                if !profile.endpoint.fingerprints.isEmpty {
                    Section {

                        ForEach(profile.endpoint.fingerprints, id: \.self) { key in
                            Text(verbatim: key).font(.system(.caption, design: .monospaced)).textSelection(.enabled)
                        }
                    } header: {
                        if host == nil { Text("SSH fingerprints") } else { Text("Verified host fingerprints") }
                    }
                }
                if let error { Text(verbatim: error).foregroundStyle(StatusInk.error.color) }
                if host != nil {
                    Button("Remove computer", role: .destructive) { remove = true }
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if let current = field, !find {
                    ConnectionAccessory(
                        field: $field, current: current, fields: current.neighbors,
                        invalidPort: invalidPort(current))
                }
            }
            // The password suggestion bar can appear when moving from address
            // to username. Give the active row room above both keyboard bars.
            .onChange(of: field) { _, value in
                if let value { reader.scrollTo(value, anchor: .center) }
                portSelection = value == .port ? TextSelection(range: port.startIndex..<port.endIndex) : nil
            }
        }
        .navigationDestination(isPresented: $find) {
            DiscoverComputers { hint in
                hint.fill(&profile)
                port = String(profile.endpoint.port)
                error = nil
            }
        }
        .navigationTitle(host == nil ? "Add computer" : "Edit computer")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel", systemImage: "xmark", role: .cancel) { dismiss() }
                    .labelStyle(.iconOnly).tint(.primary)
            }
            ToolbarItem(placement: .confirmationAction) {
                Button("Save", systemImage: "checkmark", action: save).prominentAction()
                    .disabled(!edited.canSave).accessibilityIdentifier("save-computer")
            }
        }
        .confirmationDialog(
            "Remove this computer and its saved login?", isPresented: $remove, titleVisibility: .visible
        ) {
            Button("Remove", role: .destructive) {
                if let host { fleet.remove(host) }
                dismiss()
            }
        } message: {
            Text("Remote terminals stay open. Remove any authorized public key on the computer separately.")
        }
        .sheet(isPresented: $scan) {
            NavigationStack { PairingFlow(completion: useCard) }
        }
    }

    private func useCard(_ card: Pairing) {
        // Replace only the fields supplied by the card. Custom connection
        // methods, jump hosts and an existing session choice belong to the user.
        scanned = card
        profile.name = card.name
        profile.endpoint = card.endpoint
        port = String(card.endpoint.port)
        profile.alternate = card.alternate ?? ""
        error = nil
    }

    private func save() {
        let draft = edited
        guard draft.canSave else { return }
        profile = draft
        profile.name = profile.name.trimmingCharacters(in: .whitespacesAndNewlines)
        if profile.name.isEmpty { profile.name = profile.endpoint.host }
        if !profile.usesMosh { profile.mosh = nil }
        if !profile.usesStandby { profile.standby = nil }
        let target: Computer
        if let host {
            guard fleet.computers.contains(where: { $0 === host }) else {
                dismiss()
                return
            }
            let accountChanged = profile.endpoint.user != host.profile.endpoint.user
            if accountChanged {
                do { try Vault.delete(profile.key) } catch {
                    self.error = error.localizedDescription
                    return
                }
            }
            host.disconnect()
            // Keep changes from other scenes and the current handshake.
            profile.endpoint.fingerprints = host.profile.endpoint.fingerprints
            profile.direct = accountChanged ? nil : host.profile.direct
            profile.installation = accountChanged ? nil : host.profile.installation
            profile.keeper = host.profile.keeper
            profile.selected = host.profile.selected
            profile.receipts = host.profile.receipts
            profile.remote = host.profile.remote
            if accountChanged || profile.mode != host.profile.mode || profile.firstSession != host.profile.firstSession
            {
                profile.forgetSession()
                host.clearWorkspace()
            }
            host.profile = profile
            target = host
        } else {
            if scanned != nil, profile.mode == .moonship, profile.route == nil {
                let card = Pairing(name: profile.name, endpoint: profile.endpoint, alternate: profile.alternate)
                // The account or address could have been edited after scanning.
                // Another window can also have saved the computer in the meantime.
                switch fleet.pairingMatch(card) {
                case .saved, .differentIdentity:
                    do { try fleet.acceptPairing(card) } catch { self.error = error.localizedDescription }
                    return
                case .new: break
                }
            }
            target = fleet.add(profile)
        }
        fleet.show(target)
        fleet.scheduleSave()
        target.connect()
        if target.state == .login {
            fleet.panel = .login(target.id)
        } else {
            dismiss()
        }
    }
}

struct SignIn: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    let computer: Computer
    @Environment(\.theme) private var theme
    @State private var method = 0
    @State private var password = ""
    @State private var remember = true
    @State private var requestDirect = true

    private var offersDirect: Bool {
        let profile = computer.profile
        return profile.mode == .moonship && profile.route == nil && profile.direct == nil
            && profile.installation == nil
    }
    @State private var key: Credential?
    @State private var importing = false
    @State private var error: String?
    @State private var started = false
    @State private var copied = false
    @FocusState private var enteringPassword: Bool

    @Environment(\.dynamicTypeSize) private var type

    private var account: some View {
        VStack(alignment: .leading, spacing: 4) {
            if computer.profile.name != computer.profile.endpoint.host {
                Text(verbatim: computer.profile.name).font(.headline).fixedSize(horizontal: false, vertical: true)
            }
            Text(verbatim: computer.profile.accountLabel)
                .font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }.textSelection(.enabled)
    }

    private var credentials: some View {
        Form {
            Section {
                if type.isAccessibilitySize {
                    account
                } else {
                    Label {
                        account
                    } icon: {
                        Image(
                            systemName: computer.profile.endpoint.fingerprints.isEmpty
                                ? "laptopcomputer" : "lock.shield")
                    }
                }
            }
            if case .verify(let key) = computer.state {
                Verification(host: computer, key: key)
            } else {
                Section {
                    if offersDirect && (method == 1 || remember) {
                        Toggle("Use Direct when available", isOn: $requestDirect).toggleStyle(GreenSwitch())
                            .accessibilityIdentifier("prefer-direct")
                        if requestDirect {
                            Text("Pair with Moonship on this Mac for up to 90 days. SSH stays available as a backup.")
                                .font(.footnote).foregroundStyle(.secondary)
                        }
                    }
                    Picker("Sign in with", selection: $method) {
                        Text("Password").tag(0)
                        Text("SSH key").tag(1)
                    }.pickerStyle(.segmented)
                    if method == 0 {
                        Toggle("Save in Keychain", isOn: $remember).toggleStyle(GreenSwitch())
                            .accessibilityIdentifier("save-ssh-login")
                        VStack(alignment: .leading, spacing: 2) {
                            Text("SSH password").font(.subheadline.weight(.medium)).accessibilityHidden(true)
                            HStack(spacing: 8) {
                                SecureField(
                                    "SSH password", text: $password,
                                    prompt: Text("Account password").foregroundStyle(theme.muted)
                                )
                                .frame(minHeight: 44)
                                .accessibilityIdentifier("ssh-password")
                                .textContentType(.password)
                                .focused($enteringPassword)
                                .submitLabel(.go)
                                .onSubmit(connect)
                                if enteringPassword {
                                    // The cover keyboard can occupy half the screen.
                                    // Keep submit and the save toggle within reach.
                                    Button(action: connect) {
                                        Image(systemName: "arrow.forward.circle.fill").font(.title)
                                            .frame(width: 48, height: 48).contentShape(.rect).accessibilityLabel(
                                                "Connect")
                                    }.buttonStyle(.plain)
                                        .foregroundStyle(
                                            password.isEmpty || computer.state == .dialing
                                                ? theme.muted.opacity(0.5) : theme.tint
                                        )
                                        .accessibilityIdentifier("submit-ssh")
                                        .disabled(password.isEmpty || computer.state == .dialing)
                                }
                            }
                        }.padding(.top, 4).id("password-row")
                    } else {
                        if let publicKey = key?.publicKey {
                            Text(verbatim: publicKey).font(.system(.caption, design: .monospaced)).textSelection(
                                .enabled)
                            Button(
                                copied ? "Copied" : "Copy public key", systemImage: copied ? "checkmark" : "doc.on.doc"
                            ) {
                                UIPasteboard.general.string = publicKey
                                copied = true
                            }
                        } else {
                            Button("Generate device key", systemImage: "key") {
                                do {
                                    let generated = try Credential.generate()
                                    try Vault.save(generated, computer.profile.deviceKey)
                                    key = generated
                                } catch { self.error = error.localizedDescription }
                            }
                        }
                        Button("Import private key", systemImage: "doc") { importing = true }
                    }
                } footer: {
                    if method == 1 {
                        Text(
                            "Add the public key to ~/.ssh/authorized_keys on this computer. Import supports unencrypted Ed25519 OpenSSH and P-256 PEM keys."
                        )
                    } else {
                        Text("Saved logins stay on this device and are available only while it’s unlocked.")
                    }
                }
                if let message = error ?? computer.detail {
                    Text(verbatim: message).foregroundStyle(StatusInk.error.color)
                }
                if !enteringPassword || method != 0 {
                    Button(action: connect) {
                        Group {
                            if computer.state == .dialing {
                                ProgressView().tint(.white)
                            } else {
                                Label("Connect", systemImage: "arrow.forward").bold()
                            }
                        }.frame(maxWidth: .infinity)
                    }.prominentAction().controlSize(.large)
                        .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                        .accessibilityIdentifier("submit-ssh")
                        .disabled((method == 0 ? password.isEmpty : key == nil) || computer.state == .dialing)
                }
            }
        }
        .safeAreaPadding(.bottom, enteringPassword ? 20 : 0)
        .scrollDismissesKeyboard(.interactively)
    }

    var body: some View {
        ScrollViewReader { reader in
            credentials
                .onChange(of: enteringPassword) { _, active in
                    if active { reader.scrollTo("password-row", anchor: .center) }
                }
                .onChange(of: method) { _, new in enteringPassword = new == 0 }
                .onAppear {
                    if let saved = try? Vault.read(Credential.self, computer.profile.key), saved.publicKey != nil {
                        key = saved
                        method = 1
                    } else if let generated = try? Vault.read(Credential.self, computer.profile.deviceKey) {
                        key = generated
                        method = 1
                    } else if computer.state == .login {
                        // A lazy form may not have mounted this field at all at
                        // large text sizes. Reveal the row before requesting focus.
                        if type.isAccessibilitySize { reader.scrollTo("password-row", anchor: .center) }
                        enteringPassword = true
                    }
                }
        }
        .sheetTitle("Sign in")
        .onChange(of: computer.state) { _, state in
            if state == .online && started { dismiss() }
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.data]) { result in
            do {
                let url = try result.get()
                let scoped = url.startAccessingSecurityScopedResource()
                defer { if scoped { url.stopAccessingSecurityScopedResource() } }
                guard (try url.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0) <= 65536 else {
                    throw BridgeFailure.overflow
                }
                key = try Credential.importing(String(contentsOf: url, encoding: .utf8))
                error = nil
            } catch { self.error = error.localizedDescription }
        }
    }

    private func connect() {
        guard computer.state != .dialing, method == 0 ? !password.isEmpty : key != nil else { return }
        started = true
        enteringPassword = false
        error = nil
        computer.requestDirect = offersDirect && requestDirect && (method == 1 || remember)
        fleet.show(computer)
        computer.connect(credential: method == 0 ? .password(password) : key, remember: method == 1 || remember)
        password = ""
    }
}

struct Verification: View {
    let host: Computer
    let key: String
    var body: some View {
        Section {
            Text("Verify this fingerprint on the computer before trusting it.")
            Text(verbatim: key).font(.system(.caption, design: .monospaced)).textSelection(.enabled)
            Button("Trust this host key", systemImage: "checkmark.shield") {
                host.profile.endpoint.fingerprints = [key]
                host.changed?()
                host.connect()
            }
            Button("Cancel", role: .cancel) { host.disconnect() }
        } header: {
            Text("First connection")
        }
    }
}
