import OpenScreensCore
import OpenScreensUI
import SwiftUI

struct RemoteDesktop: View {
    @Environment(\.scenePhase) private var phase
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Fleet.self) private var fleet
    @State private var draft: DesktopAddress
    @State private var discovering = false
    @State private var remember = false
    @State private var session: RemoteSession?
    @State private var removing: DesktopComputer?
    @State private var forgetting: DesktopComputer?
    @State private var advanced = false
    @FocusState private var field: ConnectionField?
    @State private var portSelection: TextSelection?
    @State private var library = DesktopLibrary.shared

    init(host: Computer?) {
        _draft = State(initialValue: DesktopAddress(host: host))
    }

    private func connect(_ target: DesktopComputer) {
        guard session == nil, !fleet.locked, phase == .active else { return }
        field = nil
        session = library.open(target, rememberAddress: remember && library.issue == nil)
    }
    private func close() {
        session?.end()
        session = nil
    }

    var body: some View {
        List {
            if !library.items.isEmpty {
                Section("Saved desktops") {
                    ForEach(library.items) { item in
                        Button {
                            connect(item)
                        } label: {
                            HStack(spacing: 12) {
                                Image(systemName: item.kind.symbolName).font(.title2).foregroundStyle(theme.tint)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(verbatim: item.displayName).font(.headline).lineLimit(2)
                                    Text(verbatim: item.displayAddress).font(.system(.footnote, design: .monospaced))
                                        .foregroundStyle(.secondary)
                                }
                                Spacer()
                                Image(systemName: "arrow.up.right")
                            }.frame(minHeight: 52).contentShape(.rect)
                        }.buttonStyle(.plain).accessibilityIdentifier("screen-saved")
                            .swipeActions { Button("Remove", role: .destructive) { removing = item } }
                            .contextMenu {
                                Button("Use address", systemImage: "pencil") {
                                    draft = DesktopAddress(saved: item)
                                    remember = false
                                }
                                if library.hasLogin(for: item) {
                                    Button("Forget login", systemImage: "key.slash", role: .destructive) {
                                        forgetting = item
                                    }
                                }
                                Button("Remove", systemImage: "trash", role: .destructive) { removing = item }
                            }
                    }
                }
            }
            Section {
                Picker("Connection", selection: Binding(get: { draft.kind }, set: { draft.change(to: $0) })) {
                    Text(verbatim: "Mac").tag(DesktopAddress.Kind.mac)
                    Text(verbatim: "VNC").tag(DesktopAddress.Kind.vnc)
                    Text(verbatim: "RDP").tag(DesktopAddress.Kind.rdp)
                }.pickerStyle(.segmented).accessibilityIdentifier("screen-protocol")
            }.listRowBackground(Color.clear).listRowInsets(.init())
            Section {
                let layout =
                    type.isAccessibilitySize
                    ? AnyLayout(VStackLayout(alignment: .leading, spacing: 12)) : AnyLayout(HStackLayout(spacing: 12))
                layout {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Hostname or IP address").font(.caption).foregroundStyle(.secondary)
                        TextField(
                            "Hostname or IP address",
                            text: Binding(
                                get: { draft.address },
                                set: { new in
                                    if new != draft.address {
                                        draft.label = ""
                                        draft.username = ""
                                    }
                                    draft.address = new
                                }), prompt: Text(verbatim: "studio.local")
                        ).literalInput().keyboardType(.URL)
                            .focused($field, equals: .address).submitLabel(.next)
                            .onSubmit { field = .port }.accessibilityIdentifier("screen-address")
                    }.frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                        .contentShape(.rect).onTapGesture { field = .address }
                    if !type.isAccessibilitySize { Divider() }
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Port").font(.caption).foregroundStyle(.secondary)
                        TextField("Port", text: $draft.port, selection: $portSelection)
                            .focused($field, equals: .port).numericInput().monospacedDigit()
                            .accessibilityIdentifier("screen-port")
                    }.frame(width: type.isAccessibilitySize ? nil : 84, alignment: .leading).frame(minHeight: 44)
                        .contentShape(.rect).onTapGesture { field = .port }
                }
                if !draft.portIsValid && field != .port {
                    Text("Enter a port from 1 to 65535.").font(.footnote)
                        .foregroundStyle(StatusInk.waiting.color)
                }
                Button("Find computers", systemImage: "dot.radiowaves.left.and.right") {
                    field = nil
                    discovering = true
                }
                .accessibilityIdentifier("screen-find")
                if draft.kind != .vnc {
                    HStack(spacing: 12) {
                        Image(systemName: "person").foregroundStyle(.secondary).accessibilityHidden(true)
                        TextField("Username", text: $draft.username).literalInput().textContentType(.username)
                            .focused($field, equals: .user).submitLabel(.done)
                            .onSubmit { field = nil }.accessibilityIdentifier("screen-user")
                    }
                }
                if draft.kind == .mac {
                    Picker("Quality", selection: $draft.quality) {
                        Text("High Performance").tag(QualityMode.highPerformance)
                        Text("Standard").tag(QualityMode.standard)
                        Text("Full Quality").tag(QualityMode.fullQuality)
                    }
                }
                Toggle("View only", isOn: $draft.observe).accessibilityIdentifier("screen-observe")
                Button {
                    if let target = draft.target { connect(target) }
                } label: {
                    Label("Open desktop", systemImage: "display").font(.headline)
                        .frame(maxWidth: .infinity, minHeight: 46)
                }.prominentAction().disabled(draft.target == nil)
                    .listRowBackground(Color.clear).listRowInsets(.init(top: 10, leading: 0, bottom: 4, trailing: 0))
                    .accessibilityIdentifier("screen-open")
            } header: {
                Text(verbatim: "OpenScreens").lineLimit(1).minimumScaleFactor(0.65)
            } footer: {
                if draft.kind == .mac {
                    Text(
                        "On the Mac, turn on Screen Sharing in System Settings → General → Sharing. Sign in with your Mac account."
                    )
                } else if draft.kind == .rdp {
                    Text("Use the Remote Desktop address and account on your Windows or Linux computer.")
                } else {
                    Text("Use a trusted network or VPN for VNC. Some VNC servers don’t encrypt the picture.")
                }
            }.listSectionSpacing(8)
            Section {
                DisclosureGroup("Desktop options", isExpanded: $advanced) {
                    Toggle("Fit this display", isOn: $draft.fit)
                    if draft.kind != .vnc { Toggle("Remote audio", isOn: $draft.sound) }
                    Toggle("Touch mode", isOn: $draft.directTouch)
                    if !draft.observe { Toggle("Share clipboard", isOn: $draft.clipboard) }
                }
                Toggle("Save desktop", isOn: $remember).disabled(library.issue != nil)
                if remember { TextField("Name", text: $draft.label) }
                NavigationLink {
                    TrustedScreens(library: library)
                } label: {
                    Label("Trusted screens", systemImage: "checkmark.shield")
                }.accessibilityIdentifier("trusted-screens")
                if let issue = library.issue {
                    Text(verbatim: issue).font(.callout).foregroundStyle(StatusInk.waiting.color)
                }
            } footer: {
                Text("Screen sharing has its own login. Terminal passwords and keys are never reused.")
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if let field, !discovering {
                ConnectionAccessory(
                    field: $field, current: field,
                    fields: draft.kind == .vnc ? [.address, .port] : [.address, .port, .user],
                    invalidPort: field == .port && !draft.portIsValid, prefix: "screen")
            }
        }
        .onChange(of: field) { _, current in
            portSelection = current == .port ? TextSelection(range: draft.port.startIndex..<draft.port.endIndex) : nil
        }
        .onChange(of: draft.kind) { field = nil }
        .sheetTitle("Remote desktop")
        .navigationDestination(isPresented: $discovering) {
            DiscoverComputers(forScreen: true) { hint in draft.accept(hint) }
        }
        .confirmationDialog(
            "Remove this desktop and its saved login?",
            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
            titleVisibility: .visible, presenting: removing
        ) { item in
            Button("Remove", role: .destructive) { library.remove(item) }
        }
        .confirmationDialog(
            "Forget this desktop’s saved login?",
            isPresented: Binding(get: { forgetting != nil }, set: { if !$0 { forgetting = nil } }),
            titleVisibility: .visible, presenting: forgetting
        ) { item in
            Button("Forget login", role: .destructive) { library.forgetLogin(item) }
        } message: { item in
            Text("You’ll sign in again the next time you open \(item.displayName). The address stays saved.")
        }
        .alert(
            "Saved login",
            isPresented: Binding(
                get: { library.actionError != nil }, set: { if !$0 { library.actionError = nil } }
            )
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: library.actionError ?? "")
        }
        .fullScreenCover(item: $session, onDismiss: close) { active in
            MoonshipSession(model: library.model, session: active, onClose: close)
                .privacySensitive()
                .overlay { if phase != .active && Preferences.shared.lock { theme.backdrop.ignoresSafeArea() } }
                .interactiveDismissDisabled()
                .onChange(of: fleet.locked) { if fleet.locked { close() } }
                .onDisappear { active.end() }
        }
    }
}
