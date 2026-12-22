import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers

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
        fleet.bring(computer)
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
            CardTitle("First connection")
        }
    }
}
