import MoonshipBridge
import MoonshipLink
import SwiftUI

/// Bind a tap to the computer and transport that produced it. Never race
/// two routes, or retry an open if its acknowledgement might have been lost.
@MainActor
struct WebInvitation: Identifiable {
    let id = UUID()
    let host: Computer
    let terminal: Terminal?
    let address: WebAddress
    private let connection: UUID
    private let direct: DirectDestination?
    private let session: SSHSession?

    init?(_ url: URL, host: Computer, terminal: Terminal?) {
        guard let address = WebAddress(url.absoluteString) else { return nil }
        self.host = host
        self.terminal = terminal
        self.address = address
        connection = host.connectionID
        direct = host.directDestination
        session = host.ssh
    }

    var valid: Bool {
        guard host.connectionID == connection else { return false }
        if let terminal { return host.terminals[terminal.id] === terminal }
        return true
    }

    var available: Bool {
        guard valid, host.canInteract else { return false }
        if let direct { return direct == host.directDestination && host.pairedDestinations.contains(direct) }
        return session?.active == true && session === host.ssh
    }

    /// The URL is data on this channel's standard input, never shell
    /// source or a keystroke in the user's foreground terminal.
    private static let readAddress = #"""
        /bin/sh -c '
        IFS= read -r address || exit 1
        case "$address" in
          [Hh][Tt][Tt][Pp]://*|[Hh][Tt][Tt][Pp][Ss]://*) ;;
          *) exit 2 ;;
        esac
        """#

    private static let launch =
        readAddress + "\n" + #"""
            case "$(uname -s)" in
              Darwin) exec /usr/bin/open "$address" ;;
              Linux) exec xdg-open "$address" ;;
              *) exit 3 ;;
            esac'
            """#

    func openOnComputer() async throws {
        guard available else { throw LinkFailure.disconnected }
        try Task.checkCancellation()
        if let direct {
            let stream = try await direct.open(.openLink)
            defer { stream.close() }
            guard available else { throw LinkFailure.disconnected }
            let bytes = try LinkMessage.encode(address.url.absoluteString)
            try await stream.limited(to: .seconds(6)) {
                try Task.checkCancellation()
                try await stream.send(bytes)
                guard try await stream.read(count: 1) == Data([1]) else { throw LinkFailure.unavailable }
            }
        } else if let session {
            var command = Self.launch
            #if DEBUG && targetEnvironment(simulator)
                if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") {
                    command =
                        Self.readAddress + "\n" + #"""
                            test "$MOONSHIP_RUNTIME_DIR" = "$HOME/run" || exit 1
                            case "$address" in https://example.invalid/*|http://localhost:*) printf "%s" "$address" >"$HOME/opened-link" ;; *) exit 3 ;; esac'
                            """#
                }
            #endif
            _ = try await session.run(
                command, limit: 2048, seconds: 6, input: Data((address.url.absoluteString + "\n").utf8))
        } else {
            throw LinkFailure.disconnected
        }
    }
}

extension View {
    func webDestinations(_ invitation: Binding<WebInvitation?>) -> some View {
        modifier(LinkPresentation(invitation: invitation))
    }
}

private struct LinkPresentation: ViewModifier {
    @Binding var invitation: WebInvitation?
    @State private var here: WebInvitation?
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        content.sheet(item: $invitation, onDismiss: openHere) { item in
            LinkPicker(item: item) {
                here = item
                invitation = nil
            }
        }.onChange(of: phase) { _, next in
            if next == .background {
                here = nil
                invitation = nil
            }
        }
    }

    private func openHere() {
        guard let item = here else { return }
        here = nil
        let host = item.host
        guard !fleet.locked, phase == .active, fleet.computers.contains(where: { $0 === host }), item.valid else {
            return
        }
        if let terminal = item.terminal, host.selected != terminal.id { fleet.select(host, terminal.id) }
        host.browser.open(item.address.url)
        fleet.panel = .browser(host.id)
    }
}

private struct LinkPicker: View {
    let item: WebInvitation
    let openHere: () -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var size
    @State private var state: SendState = .idle
    @State private var copied = false
    @Environment(\.verticalSizeClass) private var heightClass

    private var scrollActions: Bool { size.isAccessibilitySize || heightClass == .compact }

    private enum SendState { case idle, sending, opened, denied, unknown }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 15) {
                    HStack {
                        Label(item.address.url.host() ?? "", systemImage: "globe")
                            .font(.headline).lineLimit(2).truncationMode(.middle)
                        Spacer(minLength: 4)
                        Button {
                            UIPasteboard.general.string = item.address.url.absoluteString
                            copied = true
                        } label: {
                            Image(systemName: copied ? "checkmark" : "doc.on.doc")
                        }.accessibilityLabel(copied ? "Copied" : "Copy link")
                            .buttonStyle(IconAction()).accessibilityIdentifier("link-copy")
                    }
                    Text(verbatim: item.address.url.absoluteString)
                        .font(.system(.callout, design: .monospaced)).textSelection(.enabled)
                        .foregroundStyle(.primary).fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("link-address")
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(14).background(theme.sheet, in: .rect(cornerRadius: 15))
                }.padding(.horizontal, 18).padding(.bottom, 12)
                if scrollActions { actions }
            }
            .scrollBounceBehavior(.basedOnSize)
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if !scrollActions { actions }
            }
            .background(theme.backdrop)
            .navigationTitle("Open link").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", role: .cancel) { dismiss() }
                        .accessibilityIdentifier("link-cancel")
                }
            }
        }
        .presentationDetents(scrollActions || size > .xLarge ? [.large] : [.height(388), .large])
        .presentationDragIndicator(.visible)
        .task(id: state) {
            if state == .sending {
                do {
                    try await item.openOnComputer()
                    if !Task.isCancelled { state = .opened }
                } catch {
                    if !Task.isCancelled { state = (error as? LinkFailure) == .rejected ? .denied : .unknown }
                }
            } else if state == .opened {
                try? await Task.sleep(for: .milliseconds(620))
                if !Task.isCancelled { dismiss() }
            }
        }
    }

    private var actions: some View {
        VStack(spacing: 8) {
            if state == .denied {
                Text("To open links on the Mac, enable web links in Moonship Direct.")
                    .font(.footnote).foregroundStyle(StatusInk.waiting.color)
            } else if state == .unknown {
                Text("Opening was not confirmed. Check the computer before trying again.")
                    .font(.footnote).foregroundStyle(StatusInk.waiting.color)
            } else if !item.available && state != .opened {
                Text("The computer is unavailable. Connect again to open links there.")
                    .font(.footnote).foregroundStyle(theme.muted)
            }
            Button(action: openHere) {
                destination("Open on this device", "safari", subtitle: "Moonship")
            }
            .accessibilityIdentifier("link-here")
            .disabled(!item.valid || state == .sending || state == .opened)
            Button {
                state = .sending
            } label: {
                if state == .sending {
                    ProgressView().frame(maxWidth: .infinity, minHeight: 60)
                } else if state == .opened {
                    destination("Opened on computer", "checkmark.circle.fill", subtitle: item.host.profile.name)
                } else {
                    destination("Open on computer", "desktopcomputer", subtitle: item.host.profile.name)
                }
            }
            .disabled(!item.available || state != .idle)
            .accessibilityIdentifier("link-computer")
        }
        .buttonStyle(.plain)
        .padding(.horizontal, 16).padding(.top, 8).padding(.bottom, 10)
        .background(theme.backdrop)
    }

    private func destination(_ label: LocalizedStringKey, _ glyph: String, subtitle: String) -> some View {
        HStack(spacing: 14) {
            Image(systemName: glyph).font(.title3.weight(.medium)).foregroundStyle(theme.tint).frame(width: 28)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(label).font(.body.weight(.medium)).fixedSize(horizontal: false, vertical: true)
                Text(verbatim: subtitle).lineLimit(1).truncationMode(.middle).font(.footnote).foregroundStyle(
                    theme.muted)
            }
            Spacer()
            Image(systemName: "arrow.up.right").foregroundStyle(theme.muted).accessibilityHidden(true)
        }.padding(.horizontal, 15).padding(.vertical, 9)
            .frame(maxWidth: .infinity, minHeight: 62, alignment: .leading)
            .background(theme.sheet, in: .rect(cornerRadius: 18)).contentShape(.rect)
    }
}
