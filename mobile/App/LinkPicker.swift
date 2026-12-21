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

/// What became of a link sent to the computer: "Opened on Studio", or why
/// it may not have opened. It stands for a moment and goes.
struct LinkNotice: Equatable, Identifiable {
    let id = UUID()
    let text: String
}

extension View {
    /// Where a tapped link opens: the system's dialog, titled with the
    /// address, offers this phone, the computer it came from, and a copy.
    /// What became of an open on the computer shows in `notice` where the
    /// caller shows it, else on a line at the view's foot.
    func webDestinations(_ invitation: Binding<WebInvitation?>, notice: Binding<LinkNotice?>? = nil) -> some View {
        modifier(LinkPresentation(invitation: invitation, told: notice))
    }
}

private struct LinkPresentation: ViewModifier {
    @Binding var invitation: WebInvitation?
    var told: Binding<LinkNotice?>?
    @State private var own: LinkNotice?
    @State private var opening: Task<Void, Never>?
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        content
            .confirmationDialog(
                Text(verbatim: invitation.map { Self.shown($0.address.url) } ?? ""),
                isPresented: Binding(get: { invitation != nil }, set: { if !$0 { invitation = nil } }),
                titleVisibility: .visible, presenting: invitation
            ) { item in
                Button("Open on This Phone") { openHere(item) }
                    .accessibilityIdentifier("link-here")
                if item.available {
                    Button("Open on \(item.host.profile.name)") { openThere(item) }
                        .accessibilityIdentifier("link-computer")
                }
                Button("Copy Link") { UIPasteboard.general.string = item.address.url.absoluteString }
                    .accessibilityIdentifier("link-copy")
                Button("Cancel", role: .cancel) {}
                    .accessibilityIdentifier("link-cancel")
            }
            .overlay(alignment: .bottom) {
                if told == nil, let own {
                    NoticeLine(Text(verbatim: own.text), undo: nil)
                        .padding(Measure.margin)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
            .animation(.snappy, value: own)
            .onChange(of: phase) { _, next in
                if next == .background { invitation = nil }
            }
            .onDisappear { opening?.cancel() }
    }

    /// The address as people read it: without "https://".
    static func shown(_ url: URL) -> String {
        let whole = url.absoluteString
        for scheme in ["https://", "http://"] where whole.lowercased().hasPrefix(scheme) {
            return String(whole.dropFirst(scheme.count))
        }
        return whole
    }

    private func openHere(_ item: WebInvitation) {
        let host = item.host
        guard !fleet.locked, phase == .active, fleet.computers.contains(where: { $0 === host }), item.valid else {
            return
        }
        if let terminal = item.terminal, host.selected != terminal.id { fleet.select(host, terminal.id) }
        host.browser.open(item.address.url)
        fleet.panel = .browser(host.id)
    }

    /// Sends it to the computer once, never again on its own: an open whose
    /// answer was lost may still have happened.
    private func openThere(_ item: WebInvitation) {
        opening?.cancel()
        opening = Task {
            let words: String
            do {
                try await item.openOnComputer()
                words = String(localized: "Opened on \(item.host.profile.name)")
            } catch {
                words =
                    (error as? LinkFailure) == .rejected
                    ? String(localized: "To open links on the Mac, enable web links in Moonship Direct.")
                    : String(localized: "Opening was not confirmed. Check the computer before trying again.")
            }
            guard !Task.isCancelled else { return }
            let notice = LinkNotice(text: words)
            tell(notice)
            try? await Task.sleep(for: NoticeLine.shown)
            if !Task.isCancelled, (told?.wrappedValue ?? own) == notice { tell(nil) }
        }
    }

    private func tell(_ notice: LinkNotice?) {
        if let told { told.wrappedValue = notice } else { own = notice }
    }
}
