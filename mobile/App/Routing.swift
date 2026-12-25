import MoonshipBridge
import SwiftUI

enum ConnectionField: Hashable {
    case address, user, port, name, session, alternate, proxyHost, proxyPort, proxyUser, proxyPassword

    /// The fields that the keyboard's own arrows lead to from here. `details`:
    /// the port is in sight.
    func neighbors(details: Bool = true) -> [Self] {
        switch self {
        case .address, .user, .name, .port: details ? [.address, .user, .name, .port] : [.address, .user, .name]
        case .proxyHost, .proxyPort, .proxyUser, .proxyPassword: [.proxyHost, .proxyPort, .proxyUser, .proxyPassword]
        case .session, .alternate: []
        }
    }
}

/// The row of one of these fields: its name, and the field at the end; at the
/// largest sizes under it. A touch anywhere in the row goes to its field.
struct ConnectionRow<Field: View>: View {
    let title: LocalizedStringKey
    let place: ConnectionField
    @FocusState.Binding var field: ConnectionField?
    let content: Field

    init(
        _ title: LocalizedStringKey, _ place: ConnectionField, in field: FocusState<ConnectionField?>.Binding,
        @ViewBuilder content: () -> Field
    ) {
        self.title = title
        self.place = place
        _field = field
        self.content = content()
    }

    var body: some View {
        LabeledContent(title) { content.focused($field, equals: place) }
            .labeledContentStyle(FieldRow()).contentShape(.rect).onTapGesture { field = place }.id(place)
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
                    .foregroundStyle(Ink.waitingText).lineLimit(1).minimumScaleFactor(0.75)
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
            case .alternate: "Check the backup address, or leave it empty."
            case .proxy: "Check the proxy address, port and login."
            case .jump: "Choose a different computer as the jump host."
            case .session: "Check the session name or use the default."
            }
        }

        /// It is not wrong, only not written yet.
        var missing: Bool { self == .address || self == .account }

        /// The field it is about; none where that stands in Advanced.
        var field: ConnectionField? {
            switch self {
            case .address, .malformedAddress: .address
            case .account, .malformedAccount: .user
            case .port: .port
            case .session: .session
            case .alternate, .proxy, .jump: nil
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

    /// Its second address is none, or one that can be used.
    var validAlternate: Bool {
        let second = alternate.trimmingCharacters(in: .whitespacesAndNewlines)
        return second.isEmpty || Endpoint(host: second, user: "local").valid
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
    /// The proxy as it was written, while another way is looked at.
    @State private var proxy: NetworkProxy?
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
                var written = proxy
                profile.route = Self.route(value, after: profile.route, by: hosts.first?.id, proxy: &written)
                proxy = written
            })
    }

    /// The way that is chosen, over `host` where it is a jump. A proxy that
    /// was written is put aside meanwhile, and is there again after it.
    static func route(
        _ way: Int, after route: ConnectionRoute?, by host: UUID?, proxy: inout NetworkProxy?
    ) -> ConnectionRoute? {
        if case .proxy(let written) = route { proxy = written }
        if way == 2, let host { return .jump(host) }
        return way == 1 ? .proxy(proxy ?? NetworkProxy()) : nil
    }

    var body: some View {
        Section {
            Picker("Connect Via", selection: method) {
                Text("Direct").tag(0)
                Text("Proxy").tag(1)
                if !hosts.isEmpty || method.wrappedValue == 2 { Text("SSH Jump Host").tag(2) }
            }
            .accessibilityIdentifier("connection-way")
            switch profile.route {
            case nil: EmptyView()
            case .jump(let hop):
                Picker("Jump Host", selection: Binding(get: { hop }, set: { profile.route = .jump($0) })) {
                    if !hosts.contains(where: { $0.id == hop }) { Text("Unavailable").tag(hop) }
                    ForEach(hosts) { host in Text(verbatim: fleet.computerName(host)).tag(host.id) }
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
                    .foregroundStyle(Ink.secondary)
            case .proxy(let settings):
                Group {
                    if settings.kind == .https {
                        Text("TLS protects the connection to the proxy. SSH verifies the computer.")
                    } else {
                        Text(
                            "This proxy can receive its own login in plain text. Use a trusted network or choose HTTPS CONNECT."
                        )
                    }
                }
                .foregroundStyle(Ink.secondary)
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
        ConnectionRow("Proxy Address", .proxyHost, in: field) {
            TextField(
                "Proxy Address", text: $proxy.host,
                prompt: Text(verbatim: "proxy.local").foregroundStyle(Ink.tertiary)
            )
            .keyboardType(.URL).literalInput().submitLabel(.next).onSubmit { field.wrappedValue = .proxyPort }
        }
        ConnectionRow("Port", .proxyPort, in: field) {
            TextField(
                "Port",
                text: Binding(
                    get: { port },
                    set: {
                        port = $0
                        proxy.port = Profile.connectionPort($0)
                    }), selection: $portSelection
            )
            .accessibilityIdentifier("proxy-port")
            .onChange(of: field.wrappedValue) { _, current in
                portSelection = current == .proxyPort ? TextSelection(range: port.startIndex..<port.endIndex) : nil
            }
            .numericInput()
        }
        ConnectionRow("User", .proxyUser, in: field) {
            TextField("User", text: $proxy.username, prompt: Text("Optional").foregroundStyle(Ink.tertiary))
                .literalInput().submitLabel(.next).onSubmit { field.wrappedValue = .proxyPassword }
        }
        ConnectionRow("Password", .proxyPassword, in: field) {
            SecureField("Password", text: $proxy.password, prompt: Text("Optional").foregroundStyle(Ink.tertiary))
                .submitLabel(.done).onSubmit { field.wrappedValue = nil }
        }
    }
}
