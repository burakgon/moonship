import MoonshipBridge
import SwiftUI

/// The name and address of a computer that is there: how it is reached, what
/// it is called, and what it runs. It is a page of its own, or a sheet where
/// no page of the computer is open.
struct ComputerEditor: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.pushedPage) private var pushed
    @Environment(\.morePages) private var pages
    @State private var profile: Profile
    @State private var port: String
    @State private var details: Bool
    @State private var advanced = false
    @State private var error: String?
    /// It was saved, or left: nothing is kept of it any more.
    @State private var done = false
    @FocusState private var field: ConnectionField?

    /// `draft`: what was written here before, and is not saved.
    init(_ host: Computer, draft: MorePages.Draft? = nil) {
        self.host = host
        let draft = draft?.computer == host.id ? draft : nil
        let profile = draft?.profile ?? host.profile
        _port = State(initialValue: draft?.port ?? String(host.profile.endpoint.port))
        _profile = State(initialValue: profile)
        _details = State(initialValue: profile.special)
    }

    private var edited: Profile { profile.edited(port: port) }
    /// Whether something was written that is not saved.
    private var changed: Bool {
        edited.name != host.profile.name || edited.automatic != host.profile.automatic
            || edited.alternate != host.profile.alternate || !edited.sameWay(as: host.profile)
    }

    var body: some View {
        ScrollViewReader { reader in
            Form {
                AddressRows(
                    profile: $profile, port: $port, field: $field, details: $details, issue: edited.saveIssue
                ) {
                    field = nil
                    advanced = true
                }
                if let error { Text(verbatim: error).foregroundStyle(Ink.failedText) }
            }
            .scrollDismissesKeyboard(.interactively)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if let current = field, !advanced {
                    ConnectionAccessory(
                        field: $field, current: current, fields: current.neighbors(details: details),
                        invalidPort: current == .port && Profile.connectionPort(port) == 0)
                }
            }
            .keeps(field, inSightOf: reader)
        }
        .wholeSheet(advanced)
        .navigationDestination(isPresented: $advanced) { AdvancedConnection(profile: $profile).sheetPage() }
        .navigationTitle("Name and Address")
        .navigationBarTitleDisplayMode(.inline)
        // Nothing that was written goes by a slip of the finger: until it is
        // saved the way back is Cancel, a sheet is not drawn away, and both
        // have it again: the page when another row was looked at, the sheet
        // once the app is unlocked.
        .onChange(of: profile) { keep() }
        .onChange(of: port) { keep() }
        .navigationBarBackButtonHidden(pushed && changed)
        .interactiveDismissDisabled(changed)
        .toolbar {
            if !pushed || changed {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", systemImage: "xmark", role: .cancel) {
                        forget()
                        dismiss()
                    }
                    .labelStyle(.iconOnly).tint(.primary)
                }
            }
            ToolbarItem(placement: .confirmationAction) {
                Button("Save", systemImage: "checkmark", action: save).tint(Brand.blue)
                    .disabled(!changed || !edited.canSave).accessibilityIdentifier("save-computer")
            }
        }
    }

    // MARK: Saving

    private func keep() {
        guard !done else { return }
        store(changed ? .init(computer: host.id, profile: profile, port: port) : nil)
    }

    private func forget() {
        done = true
        store(nil)
    }

    private func store(_ draft: MorePages.Draft?) {
        if pushed { pages?.draft = draft } else { fleet.forms.computer = draft }
    }

    private func save() {
        var draft = edited
        guard draft.canSave else { return }
        draft.name = draft.name.trimmingCharacters(in: .whitespacesAndNewlines)
        if draft.name.isEmpty { draft.name = draft.endpoint.host }
        if !draft.usesMosh { draft.mosh = nil }
        profile = draft
        guard fleet.computers.contains(where: { $0 === host }) else { return dismiss() }
        do { try host.take(draft) } catch {
            self.error = error.localizedDescription
            return
        }
        fleet.scheduleSave()
        forget()
        // Back to where it was opened. A sign-in that is needed takes the
        // sheet's place, or opens over the page.
        if pushed || host.state != .login { dismiss() }
        if host.state == .login { fleet.panel = .login(host.id) }
    }
}

/// The rows of a computer's address: where it is, whose account, and what it
/// is called. What is seldom asked for, and what runs there where that is not
/// Moonship, stands folded under them. What is wrong is said right under the
/// row it is about.
struct AddressRows: View {
    @Binding var profile: Profile
    @Binding var port: String
    @FocusState.Binding var field: ConnectionField?
    @Binding var details: Bool
    let issue: Profile.SaveIssue?
    /// It was tried as it stands: what is still empty is said then, too.
    var asked = false
    /// It is the address of a computer that is there already by another way:
    /// its name and what runs on it are known.
    var known = false
    let advanced: () -> Void
    @State private var portSelection: TextSelection?

    var body: some View {
        Section {
            ConnectionRow("Address", .address, in: $field) {
                TextField(
                    "Address", text: $profile.endpoint.host,
                    prompt: Text(verbatim: "mac.local").foregroundStyle(Ink.tertiary)
                )
                .keyboardType(.URL).literalInput().accessibilityIdentifier("computer-address")
                .submitLabel(.next).onSubmit { field = .user }
            }
            hint(under: .address)
            ConnectionRow("User", .user, in: $field) {
                TextField(
                    "User", text: $profile.endpoint.user,
                    prompt: Text(verbatim: "sam").foregroundStyle(Ink.tertiary)
                )
                .textContentType(.username).literalInput().accessibilityIdentifier("computer-user")
                .submitLabel(.done).onSubmit { field = nil }
            }
            hint(under: .user)
            if !known {
                ConnectionRow("Name", .name, in: $field) {
                    TextField("Name", text: $profile.name, prompt: Text("Optional").foregroundStyle(Ink.tertiary))
                        .accessibilityIdentifier("computer-name")
                }
            }
        }
        Section {
            FoldRow(open: $details) { Text("Details") }.accessibilityIdentifier("address-details")
                .onChange(of: inside, initial: true) { if inside { details = true } }
            if details {
                more
                if !profile.endpoint.fingerprints.isEmpty { HostKeys(keys: profile.endpoint.fingerprints) }
            }
        }
    }

    @ViewBuilder private var more: some View {
        ConnectionRow("Port", .port, in: $field) {
            TextField(
                "Port", text: $port, selection: $portSelection,
                prompt: Text(verbatim: "22").foregroundStyle(Ink.tertiary)
            )
            .numericInput().accessibilityIdentifier("computer-port")
            .onChange(of: field) { _, value in
                portSelection = value == .port ? TextSelection(range: port.startIndex..<port.endIndex) : nil
            }
        }
        hint(under: .port)
        if !known {
            Picker("Connection", selection: $profile.mode) {
                ForEach(ConnectionMode.allCases) { Text(verbatim: $0.rawValue).tag($0) }
            }
            .accessibilityIdentifier("computer-mode")
            if profile.mode.multiplexer != nil {
                ConnectionRow("Session", .session, in: $field) {
                    TextField(
                        "Session name",
                        text: Binding(get: { profile.firstSession ?? "" }, set: { profile.firstSession = $0 }),
                        prompt: Text("moonship").foregroundStyle(Ink.tertiary)
                    ).literalInput()
                }
                hint(under: .session)
            }
            Toggle("Connect on Launch", isOn: $profile.automatic).toggleStyle(GreenSwitch())
        }
        Button(action: advanced) {
            switch profile.route {
            case nil: WayRow(name: "Advanced") {}
            case .proxy: WayRow(name: "Advanced") { Text("Proxy").foregroundStyle(Ink.secondary) }
            case .jump: WayRow(name: "Advanced") { Text("SSH Jump Host").foregroundStyle(Ink.secondary) }
            }
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("connection-advanced")
        hint(under: nil)
    }

    /// What is wrong stands among what is folded: that has to be seen.
    private var inside: Bool {
        guard let issue, asked || !issue.missing else { return false }
        return issue.field != .address && issue.field != .user
    }

    /// What is wrong with the field over it; `nil`: with what Advanced holds.
    /// One that is being written in is not corrected before it is done.
    @ViewBuilder private func hint(under place: ConnectionField?) -> some View {
        if let issue, issue.field == place, asked || !issue.missing && (place == nil || field != place) {
            Text(issue.guidance).font(.subheadline).foregroundStyle(asked ? Ink.failedText : Ink.waitingText)
                .fixedSize(horizontal: false, vertical: true)
                .listRowSeparator(.hidden, edges: .top)
                .accessibilityIdentifier("connection-hint")
        }
    }
}

/// The keys by which this phone knows a computer again, for whoever opened
/// the details; and, where it is asked whether they are the right ones, how
/// the computer itself shows its own.
struct HostKeys: View {
    let keys: [String]
    var command: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(keys.count == 1 ? "SSH Fingerprint" : "SSH Fingerprints").font(.subheadline)
            ForEach(keys, id: \.self) { key in
                Text(verbatim: key).font(.footnote.monospaced()).textSelection(.enabled).tint(Color.primary)
                    .accessibilityIdentifier("host-key")
            }
            if let command {
                Text("The computer shows its key with this command:").font(.subheadline).padding(.top, 4)
                Text(verbatim: command).font(.footnote.monospaced()).textSelection(.enabled).tint(Color.primary)
            }
        }
        .foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .contain).accessibilityIdentifier("host-keys")
    }
}

/// How a computer is reached when its address alone does not do.
struct AdvancedConnection: View {
    @Binding var profile: Profile
    /// Of one that is there, its own page has the standby connection.
    var new = false
    @FocusState private var field: ConnectionField?

    private var invalidPort: Bool {
        if field == .proxyPort, case .proxy(let proxy) = profile.route { return proxy.port == 0 }
        return false
    }

    var body: some View {
        ScrollViewReader { reader in
            Form {
                Section {
                    ConnectionRow("Backup Address", .alternate, in: $field) {
                        TextField(
                            "Backup Address", text: $profile.alternate,
                            prompt: Text("LAN or VPN").foregroundStyle(Ink.tertiary)
                        )
                        .literalInput().keyboardType(.URL).accessibilityIdentifier("computer-alternate")
                    }
                } footer: {
                    // As it is, apart from what else is still to be written.
                    if !profile.validAlternate, field != .alternate {
                        Text(Profile.SaveIssue.alternate.guidance).foregroundStyle(Ink.waitingText)
                    }
                }
                RouteEditor(profile: $profile, field: $field)
                if new && profile.supportsStandby {
                    Section {
                        Toggle(
                            "Keep a Standby Connection",
                            isOn: Binding(get: { profile.usesStandby }, set: { profile.standby = $0 ? true : nil })
                        )
                        .toggleStyle(GreenSwitch()).accessibilityIdentifier("live-standby")
                    }
                }
                if profile.mode != .moonship && profile.route == nil {
                    Section {
                        Toggle(
                            "Use Mosh for Shells",
                            isOn: Binding(get: { profile.mosh == true }, set: { profile.mosh = $0 })
                        ).toggleStyle(GreenSwitch())
                    } footer: {
                        Text("Needs mosh-server on the computer.").foregroundStyle(Ink.secondary)
                    }
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if let field {
                    ConnectionAccessory(
                        field: $field, current: field, fields: field.neighbors(), invalidPort: invalidPort)
                }
            }
            .keeps(field, inSightOf: reader)
        }
        .navigationTitle("Advanced").navigationBarTitleDisplayMode(.inline)
    }
}

extension Profile {
    /// It is reached otherwise than most computers are, or runs something else.
    var special: Bool {
        endpoint.port != 22 || mode != .moonship || route != nil || !alternate.isEmpty || firstSession?.isEmpty == false
    }

    /// Both are reached the same way: as the same account at the same
    /// address, through the same route, for the same sessions.
    func sameWay(as other: Profile) -> Bool {
        endpoint.host == other.endpoint.host && endpoint.user == other.endpoint.user
            && endpoint.port == other.endpoint.port && route == other.route && mode == other.mode
            && defaultSession == other.defaultSession && usesMosh == other.usesMosh
    }
}

extension Computer {
    /// Takes what was written of its name and address. It is connected anew
    /// only where it is reached another way now: a new name keeps its work.
    func take(_ draft: Profile) throws {
        let moved = !draft.sameWay(as: profile)
        let another = draft.alternate != profile.alternate
        let account = draft.endpoint.user != profile.endpoint.user
        let sessions = account || draft.mode != profile.mode || draft.defaultSession != profile.defaultSession
        // Another account's sign-in is not this one's.
        let signsIn = keepsLogin || login != nil
        if account { try Vault.delete(profile.key) }
        if moved { disconnect() }
        // Changes from other windows and from the last handshake stay.
        var next = profile
        next.name = draft.name
        next.automatic = draft.automatic
        next.endpoint.host = draft.endpoint.host
        next.endpoint.user = draft.endpoint.user
        next.endpoint.port = draft.endpoint.port
        next.alternate = draft.alternate
        next.route = draft.route
        next.mode = draft.mode
        next.firstSession = draft.firstSession
        next.mosh = draft.mosh
        // Another computer may answer there: it says anew where the road finds
        // it. One without another way in keeps what it has.
        if moved, signsIn || next.directAccess != nil { next.link = nil }
        if account {
            next.direct = nil
            (next.link, next.overSSH) = (nil, nil)
            next.installation = nil
            (next.through, next.phone, next.draftAccount) = (nil, nil, nil)
        }
        if sessions {
            next.forgetSession()
            clearWorkspace()
        }
        profile = next
        // A second address is tried where the first one did not do.
        if moved || another && ![.online, .dialing].contains(state) { connect() }
    }
}
