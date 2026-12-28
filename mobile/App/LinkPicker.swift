import AuthenticationServices
import MoonshipBridge
import MoonshipLink
import SwiftUI

/// A link that was pressed in what a computer shows: in a Terminal, or in
/// what an agent says.
@MainActor
struct PressedLink: Identifiable {
    let id = UUID()
    let host: Computer
    let terminal: Terminal?
    let url: URL
    /// Where a program of the computer waits for the answer of the sign-in
    /// that the link begins.
    let signIn: OwnPort?
    /// It was read whole and pressed to be opened on this phone: it is not asked where.
    var here = false

    init?(_ url: URL, host: Computer, terminal: Terminal?) {
        guard let address = WebAddress(url.absoluteString) else { return nil }
        self.host = host
        self.terminal = terminal
        self.url = address.url
        signIn = Self.comesBack(address.url)
    }

    /// A page of the computer itself: no other place has it.
    var isOwn: Bool { Site.isLocal(url.host() ?? "") }

    /// The Terminal it was in is still the one that is there.
    var there: Bool { terminal.map { host.terminals[$0.id] === $0 } ?? true }

    /// The port of the computer itself that a browser is sent to once a person
    /// has signed in: the address that the agent gave the service. None where
    /// there is more than one: the page may bring one of its own.
    static func comesBack(_ url: URL) -> OwnPort? {
        func plain(_ text: Substring) -> String? { text.replacing("+", with: " ").removingPercentEncoding }
        let named = (url.query(percentEncoded: true) ?? "").split(separator: "&").filter { ask in
            plain(ask.prefix { $0 != "=" }) == "redirect_uri"
        }
        guard named.count == 1, let value = plain(named[0].drop { $0 != "=" }.dropFirst()),
            let back = URLComponents(string: value), back.scheme?.lowercased() == "http",
            let port = back.port.flatMap(UInt16.init(exactly:)), port >= 1024
        else { return nil }
        switch back.host?.lowercased() {
        case "localhost", "127.0.0.1": return OwnPort(port)
        case "::1", "[::1]": return OwnPort(port, ipv6: true)
        default: return nil
        }
    }
}

/// What a session says of itself for a moment and then no more, such as why a
/// link was not opened, or that another account started it.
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

/// Where a pressed link opens: the system's question, titled with the
/// address. On this phone it opens as any other link does, in the app it
/// belongs to or in the person's own browser, where they are signed in. By way
/// of the computer it opens in that computer's browser here.
/// `Fleet.link` holds what is asked, and the window asks: a Duo that is folded
/// or opened makes the page with the link anew, and a question of that page
/// would go with it.
struct LinkQuestion: ViewModifier {
    /// Nothing else is shown over the window.
    let ready: Bool
    /// Leads out of the app, as a link of any app does.
    static var leave: (URL) -> Void = { UIApplication.shared.open($0) }
    @State private var signing: Task<Void, Never>?
    @Environment(Fleet.self) private var fleet
    @Environment(\.webAuthenticationSession) private var signIn

    /// What it was asked about went: there is nothing left to open.
    private var gone: Bool { fleet.link.map { !fleet.has($0) } ?? false }

    func body(content: Content) -> some View {
        content
            .askInMiddle(
                Text(verbatim: fleet.link.map { Self.shown($0.url) } ?? ""),
                item: Binding(get: { ready && fleet.link?.here == false ? fleet.link : nil }, set: { fleet.link = $0 }),
                message: fleet.link.map(words)
            ) { item in
                Button("Open on This Phone") { openHere(item) }
                    .accessibilityIdentifier("link-here")
                Button("Open via \(fleet.computerName(item.host))") { fleet.browse(item) }
                    .accessibilityIdentifier("link-computer")
                Button("Copy Link") { UIPasteboard.general.string = item.url.absoluteString }
                    .accessibilityIdentifier("link-copy")
            }
            .onChange(of: gone) { _, gone in if gone { fleet.link = nil } }
            .onChange(of: fleet.link?.here == true ? fleet.link?.id : nil, initial: true) { _, id in
                guard id != nil, let link = fleet.link else { return }
                fleet.link = nil
                openHere(link)
            }
    }

    private func words(_ item: PressedLink) -> Text {
        let name = fleet.computerName(item.host)
        return item.signIn == nil
            ? Text("Via \(name) the page comes over its network, so pages that only it reaches open too.")
            : Text("The sign-in reaches \(name) by itself either way.")
    }

    /// The address as people read it: without "https://".
    static func shown(_ url: URL) -> String {
        let whole = url.absoluteString
        for scheme in ["https://", "http://"] where whole.lowercased().hasPrefix(scheme) {
            return String(whole.dropFirst(scheme.count))
        }
        return whole
    }

    private func openHere(_ item: PressedLink) {
        guard let port = item.signIn else { return Self.leave(item.url) }
        signing?.cancel()
        signing = Task {
            // The browser comes back to this phone's own address: for as long
            // as the sign-in is open, that port here leads to the computer.
            // The app stays in front meanwhile, which only this kind of page
            // allows that knows the person's sign-ins too.
            let road = PageRoad(seed: item.host.id) { [weak host = item.host] in
                guard let host else { throw PageTrouble.away }
                return try await host.pageWay()
            }
            defer { road.close() }
            do { _ = try await road.port(port, exactly: true) } catch {
                let name = fleet.computerName(item.host)
                let words = String(
                    localized: "Port \(String(port.port)) is in use on this phone. Open the link via \(name) instead.")
                if let terminal = item.terminal { fleet.say(words, in: terminal) } else { item.host.notice = words }
                return
            }
            _ = try? await signIn.authenticate(using: item.url, callback: .customScheme("moonship"), additionalHeaderFields: [:])
        }
    }
}

extension Fleet {
    /// The computer a link came from and the Terminal it was in are there.
    fileprivate func has(_ link: PressedLink) -> Bool {
        computers.contains { $0 === link.host } && link.there
    }

    /// What a press on a link does that leads to no file: a letter goes to the
    /// app for letters, a page of the computer itself opens at once, and of
    /// any other page it is asked where. False where it leads nowhere.
    @discardableResult
    func press(_ url: URL, on host: Computer, in terminal: Terminal?) -> Bool {
        if url.scheme?.lowercased() == "mailto" {
            UIApplication.shared.open(url)
            return true
        }
        guard let pressed = PressedLink(url, host: host, terminal: terminal) else { return false }
        if pressed.isOwn { browse(pressed) } else { link = pressed }
        return true
    }

    /// Opens a page that the person read the address of, without asking where: in their own
    /// browser on this phone, or one of the computer itself in that computer's. False where it is
    /// no page of the web.
    func openHere(_ url: URL, on host: Computer, in terminal: Terminal?) -> Bool {
        guard var pressed = PressedLink(url, host: host, terminal: terminal) else { return false }
        if pressed.isOwn {
            browse(pressed)
        } else {
            pressed.here = true
            link = pressed
        }
        return true
    }

    /// Opens it in the browser of the computer that it came from.
    fileprivate func browse(_ link: PressedLink) {
        guard acceptsNavigation, has(link) else { return }
        if let terminal = link.terminal, link.host.selected != terminal.id { select(link.host, terminal.id) }
        link.host.browser.open(link.url)
        panel = .browser(link.host.id)
    }
}
