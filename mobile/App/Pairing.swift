import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers

/// How a sign-in goes, as its page says it.
enum SignInStand: Equatable {
    case quiet
    /// It is on its way for the first time.
    case reaching
    /// The computer was reached, and took neither the password nor the key.
    case refused
    /// It has not answered yet, and is tried again by itself.
    case silent
    /// It is not tried again: why.
    case stopped(String)

    /// `tried`: this is the sign-in it is on its way with.
    init(_ state: ConnectionState, detail: String?, tried: Bool) {
        switch state {
        case .dialing where tried: self = detail == nil ? .reaching : .silent
        case .suspended where tried: self = .silent
        case .login where tried && detail != nil: self = .refused
        case .stopped(let why): self = .stopped(why)
        default: self = .quiet
        }
    }

    var busy: Bool { self == .reaching || self == .silent }
}

/// Signing in to a computer at its address, with its password; or with a key,
/// for whoever opens the details. The page stays until it is reached and says
/// how that goes; what was written is still there after a try that was refused.
struct SignIn: View {
    let computer: Computer
    /// It was added a moment ago: this is what comes next for it, also where
    /// the app was locked meanwhile.
    var added = false
    /// It is signed in.
    let finished: () -> Void

    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    /// With a key, not with the password.
    @State private var usesKey = false
    /// What only some want to choose is in sight.
    @State private var details = false
    @State private var password = ""
    @State private var remember = true
    @State private var direct = true
    @State private var key: Credential?
    @State private var importing = false
    /// Why a key could not be made, or taken from a file.
    @State private var problem: String?
    @State private var copied = false
    /// Connect was pressed here, and whether something was changed since.
    @State private var tried = false
    @State private var edited = false
    /// Whether it is the right computer is asked, on a page over this one.
    @State private var verifying = false
    /// That page is over this one still, until it has left altogether.
    @State private var covered = false
    /// It was signed in to from there: this page has nothing more to say.
    @State private var ended = false
    /// What the keyboard and the page's foot take of it.
    @State private var below: CGFloat = 0
    @FocusState private var typing: Bool

    private var stand: SignInStand {
        SignInStand(computer.state, detail: computer.detail, tried: tried || added)
    }
    /// What was tried is what stands here: the words about it are of that.
    private var refused: Bool { stand == .refused && !edited }
    private var ready: Bool { usesKey ? key != nil : !password.isEmpty }

    /// Its Moonship could get to know this phone in the same go.
    private var offersDirect: Bool {
        let profile = computer.profile
        return profile.mode == .moonship && profile.route == nil && profile.direct == nil
            && profile.installation == nil && (usesKey || remember)
    }

    var body: some View {
        ScrollViewReader { reader in
            Form {
                account
                if usesKey { byKey } else { byPassword }
                special
            }
            .scrollDismissesKeyboard(.interactively)
            .onChange(of: typing) { if typing { reader.scrollTo("password", anchor: .center) } }
            // Refused, the field and why stand over the keyboard together,
            // however it came up; at the largest sizes the field at the top.
            // The form has the keyboard's room a moment after this page knows
            // of it: asked at once, it would stay where it is.
            .onGeometryChange(for: CGFloat.self) {
                $0.safeAreaInsets.bottom
            } action: {
                below = $0
            }
            .task(id: refused && typing ? below : nil) {
                guard refused, typing, (try? await Task.sleep(for: .milliseconds(50))) != nil else { return }
                showWhy(reader)
            }
            .onAppear {
                guard key == nil, password.isEmpty else { return }
                if let known = Self.key(of: computer.profile) {
                    (key, usesKey, details) = (known, true, true)
                } else if computer.state == .login {
                    // A lazy form may not have made this row at all at the
                    // largest text: it is brought in sight before it is asked
                    // to take the keys.
                    if type.isAccessibilitySize { reader.scrollTo("password", anchor: .center) }
                    typing = true
                }
            }
        }
        .labeledContentStyle(ValueRow())
        .pageFoot(cards: true) {
            MainAction("Connect", busy: stand.busy && !edited, action: connect)
                .disabled(!ready).accessibilityIdentifier("submit-ssh")
        }
        .sheetTitle("Sign In")
        // On a small screen the title's row would go as the form is brought
        // up over the keyboard, come back, and take the form down with it.
        .toolbarMinimizationBehavior(.never, for: .navigationBar)
        .interactiveDismissDisabled(!password.isEmpty)
        .navigationDestination(isPresented: $verifying) {
            FirstConnection(computer: computer) {
                ended = true
                finished()
            }
            .environment(\.pushedPage, true).sheetPage(cards: true)
            // Now this page is at rest. On its way back it would make no room
            // for the keyboard, which then covers Connect.
            .onDisappear {
                covered = false
                if !ended, !fleet.locked { follow(computer.state) }
            }
        }
        // While that is asked, its own page hears how it goes on.
        .onChange(of: computer.state, initial: true) { _, state in if !covered { follow(state) } }
        .onChange(of: verifying) {
            // The way back from the question is no to it.
            if !verifying, !fleet.locked, case .verify = computer.state { computer.disconnect() }
        }
        .onChange(of: password) { edited = true }
        .onChange(of: usesKey) {
            edited = true
            typing = !usesKey
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.data], onCompletion: take)
    }

    private func showWhy(_ reader: ScrollViewProxy) {
        withAnimation {
            if type.isAccessibilitySize {
                reader.scrollTo("password", anchor: .top)
            } else {
                reader.scrollTo("problem", anchor: .bottom)
            }
        }
    }

    // MARK: Its cards

    private var account: some View {
        Section {
            LabeledContent("Account") {
                Text(verbatim: computer.profile.accountLabel).textSelection(.enabled)
                    .lineLimit(type.isAccessibilitySize ? nil : 2)
            }
            .accessibilityIdentifier("sign-in-account")
            switch stand {
            case .silent:
                VStack(alignment: .leading, spacing: 4) {
                    Text("It has not answered yet; Moonship keeps trying.").foregroundStyle(Ink.waitingText)
                    Text(
                        "Check its address, and that it is awake and on this network or, like the phone, on Tailscale. A Mac also needs Remote Login: System Settings › General › Sharing."
                    )
                    .foregroundStyle(Ink.secondary)
                }
                .font(.subheadline).fixedSize(horizontal: false, vertical: true)
                .accessibilityElement(children: .combine).accessibilityIdentifier("sign-in-silent")
                TailnetOffer(hosts: computer.profile.routes.map(\.host))
            case .stopped(let why):
                words(Text(verbatim: why), ink: Ink.failedText, id: "sign-in-stopped")
                if why == BridgeFailure.incompatible.localizedDescription {
                    words(
                        Text("If it is not, choose Shell as its connection."), ink: Ink.secondary, id: "sign-in-shell")
                }
            case .quiet, .reaching, .refused: EmptyView()
            }
        }
    }

    /// A key in the password's place, and the way that needs neither once
    /// Moonship there knows this phone.
    private var special: some View {
        Section {
            FoldRow(open: $details) { Text("Details") }.accessibilityIdentifier("sign-in-details")
            if details {
                Toggle("Use a Key Instead", isOn: $usesKey).toggleStyle(GreenSwitch())
                    .accessibilityIdentifier("sign-in-key")
                if offersDirect {
                    Toggle("Use Direct Where Available", isOn: $direct).toggleStyle(GreenSwitch())
                        .accessibilityIdentifier("prefer-direct")
                }
            }
        } footer: {
            if details, offersDirect, direct {
                Text("Moonship there then knows this phone for up to 90 days. SSH stays as a backup.")
                    .foregroundStyle(Ink.secondary)
            }
        }
    }

    private var byPassword: some View {
        Section {
            SecureField("Password", text: $password, prompt: Text("Password").foregroundStyle(Ink.tertiary))
                .textContentType(.password).focused($typing).submitLabel(.go).onSubmit(connect)
                .accessibilityIdentifier("ssh-password").id("password")
            if refused {
                words(
                    Text("The computer refused it. Check the user and the password. Some computers take only a key."),
                    ink: Ink.failedText, id: "sign-in-problem"
                )
                .id("problem")
            }
            Toggle("Save in Keychain", isOn: $remember).toggleStyle(GreenSwitch())
                .accessibilityIdentifier("save-ssh-login")
        }
    }

    private var byKey: some View {
        Section {
            if let words = key?.publicKey {
                Text(verbatim: words).font(.footnote.monospaced()).foregroundStyle(Ink.secondary)
                    .textSelection(.enabled).tint(Color.primary).accessibilityIdentifier("ssh-public-key")
                Button(copied ? "Copied" : "Copy Public Key", systemImage: copied ? "checkmark" : "doc.on.doc") {
                    UIPasteboard.general.string = words
                    copied = true
                }
                .accessibilityIdentifier("ssh-key-copy")
                .task(id: copied) {
                    guard copied, (try? await Task.sleep(for: .seconds(2))) != nil else { return }
                    copied = false
                }
            } else {
                Button("Create a Key", systemImage: "key", action: create).accessibilityIdentifier("ssh-key-create")
            }
            Button("Import Private Key…", systemImage: "square.and.arrow.down") { importing = true }
                .accessibilityIdentifier("ssh-key-import")
            if let problem {
                words(Text(verbatim: problem), ink: Ink.failedText, id: "sign-in-problem")
            } else if refused {
                words(
                    Text("The computer refused this key. Add its public key to ~/.ssh/authorized_keys there."),
                    ink: Ink.failedText, id: "sign-in-problem")
            }
        } footer: {
            if key == nil {
                Text("A private key from a file must be Ed25519 (OpenSSH) or P-256 (PEM), without a passphrase.")
                    .foregroundStyle(Ink.secondary)
            } else {
                Text("On the computer, the public key goes in ~/.ssh/authorized_keys").foregroundStyle(Ink.secondary)
            }
        }
    }

    private func words(_ words: Text, ink: Color, id: String) -> some View {
        words.font(.subheadline).foregroundStyle(ink).fixedSize(horizontal: false, vertical: true)
            .accessibilityIdentifier(id)
    }

    // MARK: What it does

    private func connect() {
        guard ready, !stand.busy || edited else { return }
        (tried, edited, problem, typing) = (true, false, nil, false)
        // What was wrong with the try before is not of this one.
        computer.detail = nil
        computer.requestDirect = offersDirect && direct
        fleet.bring(computer)
        computer.connect(
            credential: usesKey ? key : .password(password), remember: usesKey || remember)
    }

    private func follow(_ state: ConnectionState) {
        switch state {
        case .verify: (covered, verifying) = (true, true)
        case .online, .replaced: if tried || added { finished() }
        case .login: if tried, !usesKey { typing = true }
        case .dialing, .idle, .suspended, .stopped: break
        }
    }

    /// The key it is signed in with already, or that was made for it here.
    private static func key(of profile: Profile) -> Credential? {
        if let saved = try? Vault.read(Credential.self, profile.key), saved.publicKey != nil { return saved }
        return try? Vault.read(Credential.self, profile.deviceKey)
    }

    private func create() {
        do {
            let made = try Credential.generate()
            try Vault.save(made, computer.profile.deviceKey)
            (key, problem, edited) = (made, nil, true)
        } catch { problem = error.localizedDescription }
    }

    private func take(_ file: Result<URL, any Error>) {
        do {
            let url = try file.get()
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            guard (try url.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0) <= 65536 else {
                throw BridgeFailure.overflow
            }
            key = try Credential.importing(String(contentsOf: url, encoding: .utf8))
            (problem, edited) = (nil, true)
        } catch {
            guard (error as? CocoaError)?.code != .userCancelled else { return }
            problem = String(
                localized: "This key cannot be used. It must be Ed25519 (OpenSSH) or P-256 (PEM), without a passphrase.")
        }
    }
}

// MARK: - A computer that is reached for the first time

/// Which kind of key a computer showed, and where it keeps that one.
struct HostKeyKind {
    let file: String

    init(_ kind: String) {
        let name = kind.hasPrefix("ecdsa") ? "ecdsa" : kind.hasSuffix("rsa") ? "rsa" : "ed25519"
        file = "ssh_host_" + name + "_key.pub"
    }

    /// Says the fingerprint of the computer's own key, in a Terminal there.
    var command: String { "ssh-keygen -lf /etc/ssh/" + file }
}

/// What is asked where this phone reaches a computer at its address for the
/// first time: whether it is the person's own. By what it is known from then
/// on, and how to compare that, stands under the details for whoever looks.
private struct UnknownComputer: View {
    let host: Computer
    let key: String
    @Binding var details: Bool

    var body: some View {
        Text(
            "This phone has not been connected with \(host.profile.endpoint.host) before. Go on if the computer is yours. The phone knows it from then on, and stops if another one answers in its place."
        )
        .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("unknown-computer")
    }

    @ViewBuilder var fold: some View {
        FoldRow(open: $details) { Text("Details") }.accessibilityIdentifier("unknown-details")
        if details { HostKeys(keys: [key], command: HostKeyKind(host.offeredKind).command) }
    }
}

/// That question on a page over the sign-in. Nothing is signed in to before
/// it is answered.
struct FirstConnection: View {
    let computer: Computer
    /// It was reached, and is the one it was taken for.
    let reached: () -> Void
    @Environment(\.dismiss) private var dismiss
    /// What the page says once it is answered, and while it goes.
    @State private var last = ""
    @State private var details = false

    private var asks: String? { if case .verify(let key) = computer.state { key } else { nil } }

    var body: some View {
        let unknown = UnknownComputer(host: computer, key: asks ?? last, details: $details)
        Form {
            Section { unknown }
            Section { unknown.fold }
        }
        .pageFoot(cards: true) {
            VStack(spacing: 0) {
                // Until it is reached as that one: then the page before says more.
                MainAction("Connect", busy: [.dialing, .suspended, .online].contains(computer.state)) {
                    if let asks { computer.trust(asks) }
                }
                .accessibilityIdentifier("trust-key")
                Button {
                    dismiss()
                } label: {
                    Text("Cancel").font(.subheadline.weight(.semibold)).foregroundStyle(Color.primary)
                        .frame(minWidth: 120, minHeight: Measure.target).contentShape(.rect)
                }
                .buttonStyle(.plain).accessibilityIdentifier("trust-cancel")
            }
        }
        .navigationTitle("Is this your computer?").navigationBarTitleDisplayMode(.inline)
        .onChange(of: asks, initial: true) { if let asks { last = asks } }
        // Heard here: the page before is told nothing while this one covers it.
        .onChange(of: computer.state) { _, state in
            switch state {
            case .verify, .dialing, .suspended: break
            case .online, .replaced: reached()
            // Refused, or not reached: the page before says why.
            case .idle, .login, .stopped: dismiss()
            }
        }
    }
}

/// The same question on a page that stays: the computer's own, and the work's
/// where there is none yet.
struct Verification: View {
    let host: Computer
    let key: String
    @State private var details = false

    var body: some View {
        let unknown = UnknownComputer(host: host, key: key, details: $details)
        Section {
            unknown
            Button("Connect") { host.trust(key) }.accessibilityIdentifier("trust-key")
            Button("Cancel", role: .cancel) { host.disconnect() }.accessibilityIdentifier("trust-cancel")
            unknown.fold
        } header: {
            CardTitle("Is this your computer?")
        }
    }
}
