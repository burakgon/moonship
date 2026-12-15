import MoonshipBridge
import SwiftUI

enum ConnectionField: Hashable {
    case address, user, port, name, session, alternate, proxyHost, proxyPort, proxyUser, proxyPassword

    var neighbors: [Self] {
        switch self {
        case .address, .user, .port: [.address, .user, .port]
        case .proxyHost, .proxyPort, .proxyUser, .proxyPassword: [.proxyHost, .proxyPort, .proxyUser, .proxyPassword]
        case .name, .session, .alternate: []
        }
    }
}

/// Keep numeric keyboard navigation and feedback above the keys, even on
/// short displays where the section footer can be outside the viewport.
struct ConnectionAccessory: View {
    let field: FocusState<ConnectionField?>.Binding
    let current: ConnectionField
    let fields: [ConnectionField]
    let invalidPort: Bool
    var prefix = "connection"

    var body: some View {
        HStack(spacing: 4) {
            if let index = fields.firstIndex(of: current) {
                Button("Previous", systemImage: "chevron.up") {
                    if index > 0 { field.wrappedValue = fields[index - 1] }
                }.labelStyle(.iconOnly).buttonStyle(IconAction()).disabled(index == 0)
                    .accessibilityIdentifier(prefix + "-previous")
                Button("Next", systemImage: "chevron.down") {
                    if fields.indices.contains(index + 1) { field.wrappedValue = fields[index + 1] }
                }.labelStyle(.iconOnly).buttonStyle(IconAction()).disabled(index + 1 == fields.count)
                    .accessibilityIdentifier(prefix + "-next")
            }
            Spacer(minLength: 0)
            if invalidPort {
                Text(verbatim: "1–65535").monospacedDigit().font(.footnote.weight(.semibold))
                    .foregroundStyle(StatusInk.waiting.color).lineLimit(1).minimumScaleFactor(0.75)
                    .accessibilityLabel("Enter a port from 1 to 65535.")
                    .accessibilityIdentifier(prefix + "-port-range")
                Spacer(minLength: 0)
            }
            Button {
                field.wrappedValue = nil
            } label: {
                Text("Done").fontWeight(.semibold).frame(minWidth: 44, minHeight: 44).contentShape(.rect)
            }.accessibilityIdentifier(prefix + "-keyboard-done")
        }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.horizontal, 12)
        .background(.bar).overlay(alignment: .top) { Divider() }
        // Leave room for the insertion caret when Passwords expands
        // the keyboard after the new field has taken focus.
        .padding(.top, 12)
    }
}

extension Profile {
    enum SaveIssue: Equatable {
        case address, account, malformedAddress, malformedAccount, port, alternate, proxy, jump, session

        var guidance: LocalizedStringKey {
            switch self {
            case .address: "Enter the computer’s hostname or IP address."
            case .account: "Enter your username on this computer."
            case .malformedAddress: "Use a hostname or IP address. Enter the username and port separately."
            case .malformedAccount: "Enter just your username, without spaces or a host."
            case .port: "Enter a port from 1 to 65535."
            case .alternate: "Check the alternate address or leave it empty."
            case .proxy: "Check the proxy address, port and login."
            case .jump: "Choose a different computer as the jump host."
            case .session: "Check the session name or use the default."
            }
        }
    }

    var canSave: Bool { saveIssue == nil }

    var saveIssue: SaveIssue? {
        if endpoint.host.isEmpty { return .address }
        if !Endpoint(host: endpoint.host, user: "local").valid { return .malformedAddress }
        if endpoint.user.isEmpty { return .account }
        guard (1...65535).contains(endpoint.port) else { return .port }
        guard endpoint.valid else { return .malformedAccount }
        guard mode.multiplexer == nil || Multiplexer.valid(defaultSession) else { return .session }
        guard alternate.isEmpty || alternate == endpoint.host || routes.count > 1 else { return .alternate }
        switch route {
        case nil: return nil
        case .proxy(let settings): return settings.valid ? nil : .proxy
        case .jump(let hop): return hop == id ? .jump : nil
        }
    }

    static func connectionPort(_ text: String) -> Int {
        guard text.utf8.allSatisfy({ (48...57).contains($0) }), let value = Int(text),
            (1...65535).contains(value)
        else { return 0 }
        return value
    }

    /// Keep invalid port text visible while editing. The numeric TextField
    /// formatter otherwise retains the last valid value on empty input.
    func edited(port: String) -> Self {
        var result = self
        result.endpoint.host = endpoint.host.trimmingCharacters(in: .whitespacesAndNewlines)
        result.endpoint.user = endpoint.user.trimmingCharacters(in: .whitespacesAndNewlines)
        result.alternate = alternate.trimmingCharacters(in: .whitespacesAndNewlines)
        result.endpoint.port = Self.connectionPort(port)
        if case .proxy(var proxy) = result.route {
            proxy.host = proxy.host.trimmingCharacters(in: .whitespacesAndNewlines)
            result.route = .proxy(proxy)
        }
        return result
    }
}

struct RouteEditor: View {
    @Binding var profile: Profile
    let field: FocusState<ConnectionField?>.Binding
    @Environment(Fleet.self) private var fleet

    private var hosts: [Computer] {
        fleet.computers.filter { host in
            guard host.id != profile.id, !host.profile.endpoint.fingerprints.isEmpty else { return false }
            if case .jump = host.profile.route { return false }
            return true
        }
    }
    private var method: Binding<Int> {
        Binding(
            get: {
                switch profile.route {
                case nil: 0
                case .proxy: 1
                case .jump: 2
                }
            },
            set: { value in
                if value == 2, let host = hosts.first {
                    profile.route = .jump(host.id)
                } else if value == 1 {
                    profile.route = .proxy(NetworkProxy())
                } else {
                    profile.route = nil
                }
            })
    }

    var body: some View {
        Section {
            Picker("Connect via", selection: method) {
                Text("Direct").tag(0)
                Text("Proxy").tag(1)
                if !hosts.isEmpty || method.wrappedValue == 2 { Text("SSH jump host").tag(2) }
            }
            switch profile.route {
            case nil: EmptyView()
            case .jump(let hop):
                Picker("Jump host", selection: Binding(get: { hop }, set: { profile.route = .jump($0) })) {
                    if !hosts.contains(where: { $0.id == hop }) { Text("Unavailable").tag(hop) }
                    ForEach(hosts) { host in Text(verbatim: host.profile.name).tag(host.id) }
                }
            case .proxy:
                ProxyForm(
                    proxy: Binding(
                        get: {
                            if case .proxy(let p) = profile.route { return p }
                            return NetworkProxy()
                        }, set: { profile.route = .proxy($0) }), field: field)
            }
        } footer: {
            switch profile.route {
            case nil: EmptyView()
            case .jump:
                Text("Moonship verifies both computers. The jump host must allow SSH port forwarding.")
            case .proxy(let settings):
                if settings.kind == .https {
                    Text("TLS protects the connection to the proxy. SSH verifies the computer.")
                } else {
                    Text(
                        "This proxy can receive its own login in plain text. Use a trusted network or choose HTTPS CONNECT."
                    )
                }
            }
        }
    }
}

private struct ProxyForm: View {
    @Binding var proxy: NetworkProxy
    let field: FocusState<ConnectionField?>.Binding
    @State private var port: String
    @State private var portSelection: TextSelection?
    init(proxy: Binding<NetworkProxy>, field: FocusState<ConnectionField?>.Binding) {
        _proxy = proxy
        self.field = field
        _port = State(initialValue: proxy.wrappedValue.port == 0 ? "" : String(proxy.wrappedValue.port))
    }

    var body: some View {
        Picker("Type", selection: $proxy.kind) {
            ForEach(NetworkProxy.Kind.allCases, id: \.self) { type in Text(verbatim: type.rawValue).tag(type) }
        }.onChange(of: proxy.kind) { _, next in
            if [1080, 8080, 443].contains(proxy.port) {
                proxy.port = next == .socks5 ? 1080 : next == .https ? 443 : 8080
                port = String(proxy.port)
            }
        }
        TextField("Proxy address", text: $proxy.host).keyboardType(.URL).literalInput()
            .focused(field, equals: .proxyHost).submitLabel(.next).onSubmit { field.wrappedValue = .proxyPort }.id(
                ConnectionField.proxyHost)
        LabeledContent("Proxy port") {
            TextField(
                "Port",
                text: Binding(
                    get: { port },
                    set: {
                        port = $0
                        proxy.port = Profile.connectionPort($0)
                    }), selection: $portSelection
            )
            .focused(field, equals: .proxyPort).accessibilityIdentifier("proxy-port")
            .onChange(of: field.wrappedValue) { _, current in
                portSelection = current == .proxyPort ? TextSelection(range: port.startIndex..<port.endIndex) : nil
            }
            .multilineTextAlignment(.trailing).numericInput()
        }.contentShape(.rect).onTapGesture { field.wrappedValue = .proxyPort }.id(ConnectionField.proxyPort)
        TextField("Proxy username", text: $proxy.username).literalInput()
            .focused(field, equals: .proxyUser).submitLabel(.next).onSubmit { field.wrappedValue = .proxyPassword }.id(
                ConnectionField.proxyUser)
        SecureField("Proxy password", text: $proxy.password).focused(field, equals: .proxyPassword).id(
            ConnectionField.proxyPassword)
    }
}

struct ForwardsView: View {
    let host: Computer
    @State private var target = ""
    @State private var local = ""
    @State private var retainPort = true
    @State private var busy = false
    @State private var issue: String?
    @State private var opening: Task<Void, Never>?
    private enum Field { case remote, local }
    @FocusState private var editing: Field?
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet

    private var remotePort: Int { Profile.connectionPort(target) }
    private var source: Int { local.isEmpty ? 0 : Profile.connectionPort(local) }
    private var valid: Bool {
        host.canInteract && host.ssh != nil && !busy && remotePort > 0 && (local.isEmpty || source >= 1024)
    }

    private var form: some View {
        Section {
            LabeledContent("Remote port") {
                TextField("Port", text: $target).focused($editing, equals: .remote).numericInput()
                    .multilineTextAlignment(.trailing).accessibilityIdentifier("forward-remote")
                    .onSubmit { editing = .local }
            }.contentShape(.rect).onTapGesture { editing = .remote }
            if !target.isEmpty && remotePort == 0 {
                Text("Enter a port from 1 to 65535.").font(.footnote).foregroundStyle(StatusInk.waiting.color)
                    .accessibilityIdentifier("forward-invalid-remote")
            }
            LabeledContent("Local port") {
                TextField("Automatic", text: $local).focused($editing, equals: .local).numericInput()
                    .multilineTextAlignment(.trailing).accessibilityIdentifier("forward-local")
                    .onSubmit { editing = nil }
            }.contentShape(.rect).onTapGesture { editing = .local }
            if !local.isEmpty && source < 1024 {
                Text("Use a port from 1024 to 65535 or leave it blank for automatic selection.")
                    .font(.footnote).foregroundStyle(StatusInk.waiting.color)
                    .accessibilityIdentifier("forward-invalid-local")
            }
            Toggle("Keep port during short interruptions", isOn: $retainPort)
                .accessibilityIdentifier("retain-forward")
        } header: {
            Text(verbatim: host.profile.name)
        } footer: {
            VStack(alignment: .leading, spacing: 6) {
                Text("Only apps on this device can use this port. It leads to localhost on your computer.")
                if retainPort {
                    Text(
                        "Reserve the address for two minutes. Existing connections close. New connections require the same verified host and login."
                    )
                }
            }.foregroundStyle(theme.muted)
        }.disabled(busy)
    }

    private var actions: some View {
        HStack(spacing: 12) {
            if editing != nil {
                Button("Hide keyboard", systemImage: "keyboard.chevron.compact.down") { editing = nil }
                    .labelStyle(.iconOnly).buttonStyle(IconAction())
                    .accessibilityIdentifier("forward-hide-keyboard")
            }
            Button {
                open()
            } label: {
                HStack(spacing: 10) {
                    if busy {
                        ProgressView()
                    } else if !type.isAccessibilitySize {
                        Image(systemName: "point.3.connected.trianglepath.dotted")
                    }
                    Text("Forward port").font(.body.weight(.semibold)).fixedSize(horizontal: false, vertical: true)
                }
                .frame(maxWidth: .infinity, minHeight: 44).contentShape(.rect)
            }.prominentAction().disabled(!valid).accessibilityIdentifier("forward-start")
                .keyboardShortcut(.return, modifiers: .command)
        }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.horizontal, 16).padding(.vertical, 8).background(.bar)
    }

    var body: some View {
        Form {
            let previews = host.previewPorts
            if !previews.isEmpty {
                Section { PreviewPortRows(host: host, previews: previews) }
            }
            if !host.forwards.isEmpty {
                Section("Local ports") {
                    PortRows(host: host, ports: host.forwards)
                }
            }
            if host.ssh != nil {
                form
            } else {
                Section {
                    Text("Manual port forwarding requires an SSH session.")
                    if host.canInspectServices {
                        Button("Find development servers", systemImage: "server.rack") {
                            fleet.panel = .servers([host.id])
                        }.labelStyle(FormActionLabel())
                    }
                }
            }
        }.sheetTitle("Port forwarding")
            .scrollDismissesKeyboard(.interactively)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if host.ssh != nil { actions }
            }
            .alert("Port forwarding", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(verbatim: issue ?? "")
            }
            .onDisappear { opening?.cancel() }
    }

    private func open() {
        guard valid, let ssh = host.ssh else { return }
        let port = remotePort
        let portOnDevice = source
        let lifetime: PortForward.Lifetime = retainPort ? .recoverable : .connection
        busy = true
        editing = nil
        opening = Task {
            defer {
                busy = false
                opening = nil
            }
            do {
                let tunnel = try await PortForward.start(on: ssh, port: port, local: portOnDevice, lifetime: lifetime)
                guard ssh === host.ssh, host.canInteract, tunnel.active, !Task.isCancelled else {
                    tunnel.close()
                    return
                }
                host.track(tunnel)
                local = ""
                target = ""
            } catch { if !Task.isCancelled { issue = error.localizedDescription } }
        }
    }
}

/// Browser previews have their own section and lifetime. The bulk
/// action below always operates on manual forwards alone.
struct ForwardedPorts: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var query = ""

    private struct Group: Identifiable {
        let host: Computer
        let ports: [PortForward]
        let previews: [PreviewPort]
        var id: UUID { host.id }
    }

    private var groups: [Group] {
        let search = CommandSearch(query)
        return fleet.computers.compactMap { host in
            let ports = host.forwards.filter { forward in
                search.matches(host.profile, localPort: forward.localPort, remotePort: forward.remotePort)
            }
            let previews = host.previewPorts.filter { $0.matches(search, on: host) }
            guard !ports.isEmpty || !previews.isEmpty else { return nil }
            return Group(host: host, ports: ports, previews: previews)
        }
    }

    var body: some View {
        let matches = groups
        let hasPorts = fleet.computers.contains(where: \.hasForwardedPorts)
        return List {
            if !hasPorts {
                ContentUnavailableView("No forwarded ports", systemImage: "point.3.connected.trianglepath.dotted")
            } else if matches.isEmpty {
                EmptySearch("No matching ports", text: $query, id: "ports")
            }
            ForEach(matches) { group in
                Section {
                    if !group.previews.isEmpty {
                        PreviewPortRows(host: group.host, previews: group.previews)
                    }
                    if !group.ports.isEmpty {
                        if !group.previews.isEmpty {
                            Text("Manual forwards").font(.subheadline.weight(.semibold)).foregroundStyle(theme.muted)
                                .accessibilityAddTraits(.isHeader)
                        }
                        PortRows(host: group.host, ports: group.ports)
                    }
                } header: {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(verbatim: group.host.profile.name).font(.headline)
                        Text(verbatim: group.host.profile.accountLabel).font(.caption.monospaced())
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityLabel("Computer")
                            .accessibilityValue(Text(verbatim: group.host.profile.spokenAccount))
                    }.textCase(nil).foregroundStyle(theme.muted)
                }
            }
        }
        .listFilter("Computer, tab or port", text: $query, id: "ports", enabled: hasPorts)
        .scrollDismissesKeyboard(.immediately)
        .sheetTitle("Forwarded ports")
    }
}

struct PortRows: View {
    let host: Computer
    let ports: [PortForward]
    var narrow = false
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.theme) private var theme

    // Snapshot exactly the listed forwards. If one expires or a new one
    // reuses its port during confirmation, never close the replacement.
    private struct Review: Identifiable {
        let id = UUID()
        let account: String
        let ports: [PortForward]
        let labels: [String]
    }
    @State private var review: Review?

    var body: some View {
        ForEach(ports, id: \.id) { forward in row(forward) }
        if ports.count > 1 {
            Button("Close \(ports.count) ports", role: .destructive) {
                review = Review(
                    account: host.profile.name + " · " + host.profile.accountLabel,
                    ports: ports, labels: ports.map { "127.0.0.1:\($0.localPort) → \($0.remotePort)" })
            }
            .foregroundStyle(StatusInk.error.color)
            .accessibilityIdentifier("forward-close-listed")
            .alert(item: $review) { target in
                Alert(
                    title: Text("Close these ports?"),
                    message: Text(verbatim: ([target.account] + target.labels).joined(separator: "\n")),
                    primaryButton: .destructive(Text("Close ports")) {
                        for port in target.ports where host.forwards.contains(where: { $0 === port }) {
                            port.close()
                        }
                    }, secondaryButton: .cancel())
            }
        }
    }

    private func row(_ forward: PortForward) -> some View {
        let address = "127.0.0.1:" + String(forward.localPort)
        let stacked = narrow || type >= .xxLarge
        let layout =
            stacked ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 4))
        return layout {
            VStack(alignment: .leading, spacing: 6) {
                Text(verbatim: address).font(.system(.subheadline, design: .monospaced)).textSelection(.enabled)
                    .accessibilityLabel("Local port")
                    .accessibilityValue(Text(verbatim: String(forward.localPort)))
                Label("Remote port \(String(forward.remotePort))", systemImage: "arrow.turn.down.right")
                    .font(.caption).foregroundStyle(theme.muted)
                if !host.online || !forward.active {
                    Label("Port reserved", systemImage: "pause.circle").font(.caption).foregroundStyle(theme.muted)
                }
            }
            if !stacked { Spacer(minLength: 0) }
            HStack(spacing: stacked ? 20 : 8) {
                PortAddressButton(forward: forward) { host.forwards.contains(where: { $0 === forward }) }
                    .accessibilityIdentifier("forward-copy")
                Button("Close port", systemImage: "xmark.circle", role: .destructive) {
                    forward.close()
                }.accessibilityValue(Text(verbatim: host.profile.name + " · " + address))
                    .accessibilityIdentifier("forward-close").foregroundStyle(StatusInk.error.color)
            }.buttonStyle(IconAction()).labelStyle(.iconOnly)
        }
    }
}
