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

    /// The Terminal it was in is still the one that is there.
    var there: Bool { terminal.map { host.terminals[$0.id] === $0 } ?? true }

    var available: Bool {
        guard host.connectionID == connection, there, host.canInteract else { return false }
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

/// What a session says of itself for a moment and then no more: what became
/// of a link sent to the computer ("Opened on Studio"), or that another
/// account started it.
struct SessionNotice: Equatable, Identifiable {
    let id = UUID()
    let text: String
    /// The Terminal it is of.
    let terminal: ObjectIdentifier
    /// Takes back what it says was done.
    var undo: (() -> Void)?
    /// It stands until it is taken away, not for a moment.
    var lasts = false

    static func == (one: SessionNotice, other: SessionNotice) -> Bool { one.id == other.id }
}

extension Fleet {
    /// Says it in the session of `terminal`; where it `lasts`, until what this
    /// gives back is called.
    @discardableResult
    func say(
        _ words: String, in terminal: Terminal, lasts: Bool = false, undo: (() -> Void)? = nil
    ) -> () -> Void {
        var notice = SessionNotice(text: words, terminal: ObjectIdentifier(terminal), lasts: lasts)
        notice.undo = undo.map { undo in
            { [weak self] in
                self?.said = nil
                undo()
            }
        }
        said = notice
        let away = { [weak self] in if self?.said == notice { self?.said = nil } }
        if !lasts {
            Task {
                try? await Task.sleep(for: undo == nil ? NoticeLine.shown : NoticeLine.undone)
                away()
            }
        }
        return away
    }

    /// What the session of this Terminal says now.
    func said(in terminal: Terminal) -> SessionNotice? { said?.terminal == ObjectIdentifier(terminal) ? said : nil }
}

/// Where a tapped link opens: the system's question, titled with the
/// address, offers this phone, the computer it came from, and a copy.
/// `Fleet.link` holds what is asked, the session says what became of it, and
/// the window asks: a Duo that is folded or opened makes the page with
/// the link anew, and a question of that page would go with it.
struct LinkQuestion: ViewModifier {
    /// Nothing else is shown over the window.
    let ready: Bool
    @State private var opening: Task<Void, Never>?
    @Environment(Fleet.self) private var fleet

    /// What it was asked about went: there is nothing left to open.
    private var gone: Bool { fleet.link.map { !fleet.has($0) } ?? false }

    func body(content: Content) -> some View {
        content
            .askInMiddle(
                Text(verbatim: fleet.link.map { Self.shown($0.address.url) } ?? ""),
                item: Binding(get: { ready ? fleet.link : nil }, set: { fleet.link = $0 })
            ) { item in
                Button("Open on This Phone") { openHere(item) }
                    .accessibilityIdentifier("link-here")
                if item.available {
                    Button("Open on \(fleet.computerName(item.host))") { openThere(item) }
                        .accessibilityIdentifier("link-computer")
                }
                Button("Copy Link") { UIPasteboard.general.string = item.address.url.absoluteString }
                    .accessibilityIdentifier("link-copy")
            }
            .onChange(of: gone) { _, gone in if gone { fleet.link = nil } }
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
        guard fleet.acceptsNavigation, fleet.has(item) else { return }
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
                words = String(localized: "Opened on \(fleet.computerName(item.host))")
            } catch {
                words =
                    (error as? LinkFailure) == .rejected
                    ? String(localized: "To open links on the Mac, enable web links in Moonship Direct.")
                    : String(localized: "Opening was not confirmed. Check the computer before trying again.")
            }
            if !Task.isCancelled, let terminal = item.terminal { fleet.say(words, in: terminal) }
        }
    }
}

extension Fleet {
    /// The computer a link came from and the Terminal it was in are there.
    fileprivate func has(_ link: WebInvitation) -> Bool {
        computers.contains { $0 === link.host } && link.there
    }
}
