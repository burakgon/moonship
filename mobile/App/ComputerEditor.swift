import MoonshipBridge
import SwiftUI

/// A computer's name and address: how it is reached, what it is called, and
/// what it runs. A new one is added with it, as a sheet; for one that is
/// there it is a page of its own, or a sheet where no page of it is open.
struct ComputerEditor: View {
    let host: Computer?
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.pushedPage) private var pushed
    @Environment(\.morePages) private var pages
    @State private var profile: Profile
    @State private var port: String
    @State private var portSelection: TextSelection?
    @State private var scan = false
    @State private var scanned: Pairing?
    @State private var find: Bool
    @State private var advanced = false
    @State private var error: String?
    /// It was saved, or left: nothing is kept of it any more.
    @State private var done = false
    @FocusState private var field: ConnectionField?

    /// `draft`: what was written here before, and is not saved.
    init(_ host: Computer?, find: Bool = false, draft: MorePages.Draft? = nil) {
        self.host = host
        let draft = draft?.computer == host?.id ? draft : nil
        _find = State(initialValue: find && draft == nil)
        _scanned = State(initialValue: draft?.scanned)
        _port = State(initialValue: draft?.port ?? String(host?.profile.endpoint.port ?? 22))
        _profile = State(
            initialValue: draft?.profile ?? host?.profile
                ?? Profile(name: "", endpoint: Endpoint(host: "", user: "")))
    }

    private var edited: Profile { profile.edited(port: port) }
    /// Whether something was written that is not saved.
    private var changed: Bool {
        guard let host else {
            return profile.route != nil
                || [
                    profile.name, profile.endpoint.host, profile.endpoint.user, profile.alternate,
                    profile.firstSession ?? "",
                ].contains { !$0.isEmpty }
        }
        return edited.name != host.profile.name || edited.automatic != host.profile.automatic
            || edited.alternate != host.profile.alternate || !edited.sameWay(as: host.profile)
    }

    var body: some View {
        ScrollViewReader { reader in
            Form {
                account
                if host == nil { otherWays }
                Section {
                    Picker("Connection", selection: $profile.mode) {
                        ForEach(ConnectionMode.allCases) { Text(verbatim: $0.rawValue).tag($0) }
                    }
                    if profile.mode.multiplexer != nil {
                        row("Session", .session) {
                            TextField(
                                "Session name",
                                text: Binding(get: { profile.firstSession ?? "" }, set: { profile.firstSession = $0 }),
                                prompt: Text("moonship").foregroundStyle(Ink.tertiary)
                            ).literalInput()
                        }
                    }
                    row("Name", .name) {
                        TextField("Name", text: $profile.name, prompt: Text("Optional").foregroundStyle(Ink.tertiary))
                            .accessibilityIdentifier("computer-name")
                    }
                    Toggle("Connect on Launch", isOn: $profile.automatic).toggleStyle(GreenSwitch())
                }
                Section {
                    Button {
                        field = nil
                        advanced = true
                    } label: {
                        WayRow(name: "Advanced") { Text(way).foregroundStyle(Ink.secondary) }
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("connection-advanced")
                }
                if !profile.endpoint.fingerprints.isEmpty {
                    Section {
                        DisclosureGroup("SSH Fingerprints") {
                            ForEach(profile.endpoint.fingerprints, id: \.self) { key in
                                Text(verbatim: key).font(.footnote.monospaced()).foregroundStyle(Ink.secondary)
                                    .textSelection(.enabled).tint(Color.primary)
                            }
                        }
                        // Its sign is that of the rows beside it.
                        .tint(WaySign.ink)
                    }
                }
                if let error { Text(verbatim: error).foregroundStyle(Ink.failedText) }
            }
            .scrollDismissesKeyboard(.interactively)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if let current = field, !find, !advanced {
                    ConnectionAccessory(
                        field: $field, current: current, fields: current.neighbors,
                        invalidPort: current == .port && Profile.connectionPort(port) == 0)
                }
            }
            // The password suggestion bar can appear when moving from address
            // to username. Give the active row room above both keyboard bars.
            .onChange(of: field) { _, value in
                if let value { reader.scrollTo(value, anchor: .center) }
                portSelection = value == .port ? TextSelection(range: port.startIndex..<port.endIndex) : nil
            }
        }
        .navigationDestination(isPresented: $advanced) { AdvancedConnection(profile: $profile) }
        .navigationDestination(isPresented: $find) {
            DiscoverComputers { hint in
                hint.fill(&profile)
                port = String(profile.endpoint.port)
                error = nil
            }
        }
        .navigationTitle(host == nil ? "Add Computer" : "Name and Address")
        .navigationBarTitleDisplayMode(.inline)
        // Nothing that was written goes by a slip of the finger: until it is
        // saved the way back is Cancel, a sheet is not drawn away, and both
        // have it again: the page when another row was looked at, the sheet
        // once the app is unlocked.
        .onChange(of: profile) { keep() }
        .onChange(of: port) { keep() }
        .onChange(of: scanned) { keep() }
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
                Button("Save", systemImage: "checkmark", action: save).prominentAction()
                    .disabled(!changed || !edited.canSave).accessibilityIdentifier("save-computer")
            }
        }
        .sheet(isPresented: $scan) {
            NavigationStack { PairingFlow(completion: useCard) }
        }
    }

    // MARK: Its rows

    private var account: some View {
        Section {
            row("Address", .address) {
                TextField(
                    "Address", text: $profile.endpoint.host,
                    prompt: Text(verbatim: "mac.local").foregroundStyle(Ink.tertiary)
                )
                .keyboardType(.URL).literalInput().accessibilityIdentifier("computer-address")
                .submitLabel(.next).onSubmit { field = .user }
            }
            row("User", .user) {
                TextField(
                    "User", text: $profile.endpoint.user,
                    prompt: Text(verbatim: "sam").foregroundStyle(Ink.tertiary)
                )
                .textContentType(.username).literalInput().accessibilityIdentifier("computer-user")
                .submitLabel(.done).onSubmit { field = nil }
            }
            row("Port", .port) {
                TextField(
                    "Port", text: $port, selection: $portSelection,
                    prompt: Text(verbatim: "22").foregroundStyle(Ink.tertiary)
                )
                .numericInput().accessibilityIdentifier("computer-port")
            }
        } footer: {
            // What is left empty shows it by itself.
            if let issue = edited.saveIssue, issue != .address, issue != .account, issue != .port || field != .port {
                Text(issue.guidance).foregroundStyle(Ink.waitingText).accessibilityIdentifier("connection-hint")
            }
        }
    }

    /// A row's name, and its field at the end; at the largest sizes under it.
    private func row(
        _ title: LocalizedStringKey, _ focus: ConnectionField, @ViewBuilder _ content: () -> some View
    ) -> some View {
        LabeledContent(title) { content().focused($field, equals: focus) }
            .labeledContentStyle(FieldRow()).contentShape(.rect).onTapGesture { field = focus }.id(focus)
    }

    /// How it is reached where its address alone does not do.
    private var way: LocalizedStringKey {
        switch profile.route {
        case nil: "Direct"
        case .proxy: "Proxy"
        case .jump: "SSH jump host"
        }
    }

    /// A new computer's address can also come from a code, or from the network.
    private var otherWays: some View {
        Section {
            Button("Scan Pairing Code", systemImage: "qrcode.viewfinder") {
                field = nil
                scan = true
            }
            .labelStyle(FormActionLabel()).accessibilityIdentifier("editor-pair")
            if scanned == nil {
                discover
            } else {
                Button("Remove Pairing Code", systemImage: "xmark.circle") {
                    // This is a new, unsaved draft. Never remove a saved computer’s pins.
                    scanned = nil
                    profile.endpoint.fingerprints = []
                    error = nil
                }
                .labelStyle(FormActionLabel()).accessibilityIdentifier("editor-unpair")
            }
        }
    }

    private var discover: some View {
        Button {
            field = nil
            find = true
        } label: {
            HStack(spacing: 10) {
                Label {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Find Computers")
                        Text("Local network or Tailscale").font(.subheadline).foregroundStyle(Ink.secondary)
                    }
                } icon: {
                    Image(systemName: "dot.radiowaves.left.and.right")
                }
                .labelStyle(FormActionLabel())
                Spacer(minLength: 0)
                WaySign()
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(.rect)
        }
        .buttonStyle(.plain).accessibilityIdentifier("computer-find")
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

    // MARK: Saving

    private func keep() {
        guard !done else { return }
        store(changed ? .init(computer: host?.id, profile: profile, port: port, scanned: scanned) : nil)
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
        if let host {
            guard fleet.computers.contains(where: { $0 === host }) else { return dismiss() }
            do { try host.take(draft) } catch {
                self.error = error.localizedDescription
                return
            }
            fleet.scheduleSave()
            forget()
            leave(host)
        } else {
            if scanned != nil, draft.mode == .moonship, draft.route == nil {
                let card = Pairing(name: draft.name, endpoint: draft.endpoint, alternate: draft.alternate)
                // The account or address could have been edited after scanning.
                // Another window can also have saved the computer in the meantime.
                switch fleet.pairingMatch(card) {
                case .saved, .differentIdentity:
                    do {
                        try fleet.acceptPairing(card)
                        forget()
                    } catch { self.error = error.localizedDescription }
                    return
                case .new: break
                }
            }
            let target = fleet.add(draft)
            forget()
            fleet.bring(target)
            fleet.scheduleSave()
            target.connect()
            leave(target)
        }
    }

    /// Back to where it was opened. A sign-in that is needed takes the
    /// sheet's place, or opens over the page.
    private func leave(_ target: Computer) {
        if pushed || target.state != .login { dismiss() }
        if target.state == .login { fleet.panel = .login(target.id) }
    }
}

/// How a computer is reached when its address alone does not do.
private struct AdvancedConnection: View {
    @Binding var profile: Profile
    @FocusState private var field: ConnectionField?

    private var invalidPort: Bool {
        if field == .proxyPort, case .proxy(let proxy) = profile.route { return proxy.port == 0 }
        return false
    }

    var body: some View {
        ScrollViewReader { reader in
            Form {
                Section {
                    LabeledContent("Backup Address") {
                        TextField(
                            "Backup Address", text: $profile.alternate,
                            prompt: Text("LAN or VPN").foregroundStyle(Ink.tertiary)
                        )
                        .literalInput().keyboardType(.URL)
                        .focused($field, equals: .alternate).accessibilityIdentifier("computer-alternate")
                    }
                    .labeledContentStyle(FieldRow())
                    .contentShape(.rect).onTapGesture { field = .alternate }.id(ConnectionField.alternate)
                } footer: {
                    if let issue = profile.edited(port: "22").saveIssue, issue == .alternate {
                        Text(issue.guidance).foregroundStyle(Ink.waitingText)
                    }
                }
                RouteEditor(profile: $profile, field: $field)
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
                        field: $field, current: field, fields: field.neighbors, invalidPort: invalidPort)
                }
            }
            .onChange(of: field) { _, value in if let value { reader.scrollTo(value, anchor: .center) } }
        }
        .navigationTitle("Advanced").navigationBarTitleDisplayMode(.inline)
    }
}

extension Profile {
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
        if account {
            next.direct = nil
            next.installation = nil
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
