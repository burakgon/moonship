import Foundation
import MoonshipBridge
import MoonshipLink
import Network
import Observation
import WebKit

struct Site: Identifiable, Equatable {
    let id = UUID()
    let url: URL
    let loopback: Bool
    let ipv6: Bool
    let port: Int

    init(_ raw: String) throws {
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let normalized: String
        if text.contains("://") {
            normalized = text
        } else if let number = Int(text) {
            normalized = "http://localhost:\(number)"
        } else {
            let candidate = URLComponents(string: "https://" + text)?.host ?? ""
            normalized = (Self.isLocal(candidate) ? "http://" : "https://") + text
        }
        guard !text.isEmpty, text.utf8.count < 8192,
            !text.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains),
            !text.contains("\\"),
            let parts = URLComponents(string: normalized), let address = parts.url,
            let scheme = parts.scheme?.lowercased(), ["https", "http"].contains(scheme),
            parts.user == nil, parts.password == nil,
            let host = parts.host, !host.isEmpty, !host.contains(where: \.isWhitespace),
            (1...65535).contains(parts.port ?? 80)
        else { throw BridgeFailure.remote(String(localized: "Enter an HTTP or HTTPS address.")) }
        loopback = Self.isLocal(host)
        ipv6 = loopback && IPv6Address(host.trimmingCharacters(in: CharacterSet(charactersIn: "[]"))) == .loopback
        port = parts.port ?? (scheme == "https" ? 443 : 80)
        url = address
    }

    static func isLocal(_ host: String) -> Bool {
        let name = host.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "[]."))
        if name == "localhost" || name.hasSuffix(".localhost") { return true }
        if let v6 = IPv6Address(name) {
            let data = v6.rawValue
            if data.prefix(15).allSatisfy({ $0 == 0 }), data.last == 0 || data.last == 1 { return true }
            return data.prefix(10).allSatisfy({ $0 == 0 }) && data[10] == 255 && data[11] == 255 && data[12] == 127
        }
        // Match short and integer IPv4 literals just as a browser does.
        var value = in_addr()
        if inet_aton(name, &value) == 1 {
            return value.s_addr == 0 || UInt32(bigEndian: value.s_addr) >> 24 == 127
        }
        return false
    }

    /// Whether two addresses lead to one page: "localhost:5173" is read as
    /// "http://localhost:5173", which a web view then calls ".../".
    static func same(_ one: URL, _ other: URL) -> Bool {
        func plain(_ url: URL) -> String? {
            guard var parts = URLComponents(url: url, resolvingAgainstBaseURL: true) else { return nil }
            parts.scheme = parts.scheme?.lowercased()
            parts.host = parts.host?.lowercased()
            if parts.port == (parts.scheme == "https" ? 443 : 80) { parts.port = nil }
            if parts.path.isEmpty { parts.path = "/" }
            return parts.string
        }
        guard let first = plain(one), let second = plain(other) else { return one == other }
        return first == second
    }

    /// Whether two addresses are on one server.
    static func near(_ one: URL, _ other: URL) -> Bool {
        func server(_ url: URL) -> [String?] {
            let scheme = url.scheme?.lowercased()
            return [scheme, url.host()?.lowercased(), String(url.port ?? (scheme == "https" ? 443 : 80))]
        }
        return server(one) == server(other)
    }

    /// The host, and the port where one is named: "localhost:5173".
    static func place(_ url: URL) -> String {
        guard var host = url.host() else { return url.absoluteString }
        if host.contains(":") { host = "[" + host + "]" }
        return url.port.map { host + ":" + String($0) } ?? host
    }

    /// The shortest writing that is read back as this address: without the
    /// scheme a bare address is given anyway, and without a lone last slash.
    static func written(_ url: URL) -> String {
        var text = url.absoluteString
        if url.path() == "/", url.query() == nil, url.fragment() == nil, text.hasSuffix("/") { text.removeLast() }
        for scheme in ["http://", "https://"] where text.lowercased().hasPrefix(scheme) {
            let short = String(text.dropFirst(scheme.count))
            if let read = try? Site(short), same(read.url, url) { return short }
        }
        return text
    }

    func via(_ localPort: Int) throws -> URL {
        guard loopback, (1...65535).contains(localPort),
            var parts = URLComponents(url: url, resolvingAgainstBaseURL: false)
        else { throw BridgeFailure.malformed }
        parts.host = "127.0.0.1"
        parts.port = localPort
        guard let result = parts.url else { throw BridgeFailure.malformed }
        return result
    }
}

/// The pages of a Terminal's browser and the address being written. A page is
/// never replaced by another: further on its own server it goes itself, with
/// the way back, and any other address opens beside it. One on the computer
/// is asked about before a tunnel is opened to it.
@MainActor @Observable
final class Browser {
    static var full: BridgeFailure { .remote(String(localized: "Close a page to make room.")) }
    nonisolated static let pageLimit = 24

    /// An address on its way to a page.
    struct Opening: Equatable {
        let site: Site
        /// The page whose place it takes: one whose tunnel ended, or one that has nothing to show.
        var replacing: UUID?
        /// The page itself comes back in its place, whatever the person does meanwhile.
        var returns = false
        /// What stood in the address field when it was asked for: that is done with once the page is there.
        var typed: String?
    }

    /// An address that did not open: why, and what would open on another try.
    struct Refusal: Equatable {
        let words: String
        var again: Opening?
    }

    private(set) var pages = [Page]()
    private(set) var selected: UUID?
    var current: Page? { pages.first { $0.id == selected } }
    /// The address being written; nil while none is. It stays until its page
    /// is there: a wrong address, or a tunnel not wanted, loses no word.
    private(set) var typed: String?
    /// The tunnel that is asked about.
    var pending: Opening?
    /// The address whose tunnel is being opened.
    private(set) var opening: Opening?
    private(set) var refusal: Refusal?
    /// The servers the computer ran when last asked, for the list to stand at once.
    private(set) var servers: [DevelopmentServer]?
    /// They could not be read.
    private(set) var serversUnread = false
    /// The picture of a page being marked up.
    var capture: Capture?
    /// Whether the page in sight is light: the bars over it are light too.
    var light: Bool? { typed == nil && current?.seen == true ? current?.light : nil }

    @ObservationIgnored private var job: Task<Void, Never>?
    /// Opens the tunnel to an address on the computer.
    @ObservationIgnored var dial = Browser.forward

    // MARK: The address

    /// What the address field opens with: where the person is, or nothing.
    private var standing: String { current.map { Site.written($0.address) } ?? "" }
    /// The field holds nothing of the person's own yet.
    var untouched: Bool { typed == standing }

    func startWriting() {
        refusal = nil
        typed = standing
    }

    /// What the field holds now. Another word means another address: one on
    /// its way is let go.
    func write(_ text: String) {
        guard let typed, typed != text else { return }
        letGo()
        self.typed = text
    }

    /// Back to the page, or to the start where none is open.
    func stopWriting() {
        letGo()
        typed = nil
    }

    /// Goes where an address says. A page that stands there comes to the
    /// front, read anew if it was there already. Further on the same server
    /// the page in front goes itself, as it would by a link of its own. Any
    /// other address, and any that was not written over the page (`beside`),
    /// opens a page of its own.
    func visit(_ raw: String, beside: Bool = false) {
        stopOpening()
        do {
            let site = try Site(raw)
            let there = pages.filter { $0.stands(at: site) }
            if let page = there.first(where: { $0.id == selected }) ?? there.first {
                guard page.stopped else {
                    if page.id == selected { page.reload() }
                    return show(page)
                }
                // Its tunnel ended: the page comes back in its own place.
                pending = Opening(site: site, replacing: page.id, returns: true)
                return
            }
            if !beside, let page = current, page.go(to: site) { return show(page) }
            // One that has nothing to show makes way: a wrong port leaves no page behind.
            let void = current.flatMap { $0.void(for: site) ? $0.id : nil }
            guard void != nil || pages.count < Self.pageLimit else { throw Self.full }
            let asked = Opening(site: site, replacing: void, typed: typed)
            if site.loopback { pending = asked } else { start(asked, forward: nil) }
        } catch { refusal = Refusal(words: error.localizedDescription) }
    }

    func open(_ url: URL) { visit(url.absoluteString, beside: true) }

    // MARK: Pages

    /// Brings a page to the front.
    func show(_ page: Page) {
        letGo()
        selected = page.id
        typed = nil
    }

    func close(_ page: Page) {
        guard let index = pages.firstIndex(where: { $0 === page }) else { return }
        if let asked = pending ?? opening, asked.returns, asked.replacing == page.id { stopOpening() }
        refusal = nil
        page.stop()
        pages.remove(at: index)
        if selected == page.id { selected = pages.isEmpty ? nil : pages[min(index, pages.count - 1)].id }
    }

    /// The page a server is seen in, the one in front first.
    func page(of server: DevelopmentServer) -> Page? {
        let there = pages.filter { !$0.stopped && $0.forward?.remotePort == Int(server.port) }
        return there.first { $0.id == selected } ?? there.first
    }

    /// Ends every tunnel to a server, with its pages.
    func close(_ server: DevelopmentServer) {
        while let page = page(of: server) { close(page) }
    }

    /// What was said with no way on has been read.
    func forget() {
        if refusal?.again == nil { refusal = nil }
        current?.forget()
    }

    // MARK: Tunnels

    /// The answer to the question: opens the tunnel, and its page. Where the
    /// computer is reached through another one, that carries it.
    func openTunnel(
        _ asked: Opening, on session: SSHSession?, direct: DirectDestination?, through: ThroughComputer? = nil,
        to installation: Data? = nil
    ) {
        stopOpening()
        if asked.returns {
            selected = asked.replacing
            typed = nil
        }
        guard session?.active == true || direct != nil || through != nil else {
            return refuse(asked, BridgeFailure.disconnected)
        }
        opening = asked
        job = Task { [dial] in
            do {
                let forward =
                    if let through, session?.active != true, direct == nil {
                        try await PortForward.start(through: through, port: asked.site.port)
                    } else {
                        try await dial(asked.site, session, direct)
                    }
                forward.installation = installation
                // What was asked for since then counts, not this late answer.
                guard !Task.isCancelled else { return forward.close() }
                guard forward.active else { throw BridgeFailure.disconnected }
                stopOpening()
                start(asked, forward: forward)
            } catch {
                guard !Task.isCancelled else { return }
                stopOpening()
                refuse(asked, error)
            }
        }
    }

    /// Says why an address did not open. A page that was to come back says so
    /// itself, when it is looked at: not over another one.
    private func refuse(_ asked: Opening, _ error: Error) {
        guard awaits(asked) else { return }
        refusal = Refusal(words: error.localizedDescription, again: asked)
    }

    /// Whether the person still looks where this address opens.
    func awaits(_ asked: Opening) -> Bool { !asked.returns || asked.replacing == selected && typed == nil }

    /// Opens a page whose tunnel ended once more, where it was.
    func reopen(
        _ page: Page, on session: SSHSession?, direct: DirectDestination?, through: ThroughComputer? = nil,
        to installation: Data? = nil
    ) {
        guard page.stopped, let site = try? Site(page.address.absoluteString) else { return }
        openTunnel(
            Opening(site: site, replacing: page.id, returns: true), on: session, direct: direct, through: through,
            to: installation)
    }

    /// The person went another way. A page that opens again in its own place
    /// goes on: it comes over nothing.
    private func letGo() {
        guard opening?.returns == true else { return stopOpening() }
        pending = nil
        refusal = nil
    }

    private func stopOpening() {
        job?.cancel()
        job = nil
        opening = nil
        pending = nil
        refusal = nil
    }

    private static func forward(
        to site: Site, on session: SSHSession?, direct: DirectDestination?
    ) async throws -> PortForward {
        if let session, session.active {
            return try await PortForward.start(on: session, port: site.port, lifetime: .recoverable, ipv6: site.ipv6)
        }
        guard let direct else { throw BridgeFailure.disconnected }
        let targets = try await direct.servers()
        guard let target = targets.first(where: { Int($0.port) == site.port }) else {
            throw BridgeFailure.remote(
                String(
                    localized:
                        "Only a server that the list has can be opened here. Refresh the list, or start the server."))
        }
        return try await PortForward.start(
            preview: .init(address: direct.host, ticket: direct.ticket, server: target))
    }

    func start(_ asked: Opening, forward: PortForward?) {
        do {
            let place = asked.replacing.flatMap { id in pages.firstIndex { $0.id == id } }
            // The page it was for was closed meanwhile.
            guard place != nil || !asked.returns else {
                forward?.close()
                return
            }
            guard place != nil || pages.count < Self.pageLimit else { throw Self.full }
            let page = try Page(site: asked.site, forward: forward)
            page.newTab = { [weak self] url in self?.open(url) }
            if let place {
                let old = pages[place]
                if asked.returns { page.follow(old) }
                pages[place] = page
                if selected == old.id { selected = page.id }
                old.stop()
            } else {
                pages.append(page)
            }
            guard !asked.returns else { return }
            selected = page.id
            // An address begun since then goes on being written.
            if typed == asked.typed { typed = nil }
        } catch {
            forward?.close()
            refusal = Refusal(words: error.localizedDescription)
        }
    }

    func suspendPreviews(keepingSSH: Bool = false) {
        if !keepingSSH { interrupt() }
        for page in pages where !keepingSSH || page.forward?.usesDirect == true { page.forward?.suspend() }
    }

    func replaceSSHPreviews(_ old: SSHSession, with new: SSHSession) {
        for page in pages { page.forward?.replace(old, with: new) }
    }

    func resumePreviews(direct: DirectDestination) {
        for page in pages {
            guard let forward = page.forward, let server = forward.developmentServer, forward.localPort != 0,
                !forward.active
            else { continue }
            do { try forward.resume(preview: .init(address: direct.host, ticket: direct.ticket, server: server)) } catch
            { page.expire() }
        }
    }

    func resumePreviews(on session: SSHSession, to installation: Data?) {
        for page in pages {
            guard let forward = page.forward, !forward.usesDirect, forward.localPort != 0, !forward.active else {
                continue
            }
            do { try forward.resume(on: session, to: installation) } catch { page.expire() }
        }
    }

    func resumePreviews(through way: ThroughComputer) {
        for page in pages {
            guard let forward = page.forward, forward.localPort != 0, !forward.active else { continue }
            do { try forward.resume(through: way) } catch { page.expire() }
        }
    }

    func stopPreviews() {
        interrupt()
        for page in pages where page.forward != nil { page.expire() }
    }

    /// The connection went while a tunnel was being opened: it can be asked for again.
    private func interrupt() {
        guard let asked = opening else { return }
        stopOpening()
        refuse(asked, BridgeFailure.disconnected)
    }

    func reset() {
        stopOpening()
        for page in pages { page.stop() }
        pages = []
        selected = nil
        typed = nil
        servers = nil
        serversUnread = false
        capture = nil
    }

    // MARK: Servers

    /// Asks the computer which servers run on it. A list once read stays in
    /// sight through a failure that passes.
    func readServers(on host: Computer) async {
        do {
            servers = try await AppInventory.servers(host).rows
            serversUnread = false
        } catch {
            if !Task.isCancelled && servers == nil && host.canInspectServices { serversUnread = true }
        }
    }
}

/// What a page asks by its own script: words to read, a yes or no, or a line
/// to write. The page stands still until it is answered.
@MainActor @Observable
final class PageQuestion: Identifiable {
    enum Kind { case tells, asks, writes }
    let kind: Kind
    /// The server whose words they are, as a person knows it.
    let host: String
    let words: String
    /// The line, as far as it is written.
    var line: String
    fileprivate let answered: CheckedContinuation<String?, Never>

    fileprivate init(
        _ kind: Kind, host: String, words: String, line: String, answered: CheckedContinuation<String?, Never>
    ) {
        self.kind = kind
        self.host = host
        self.words = String(words.prefix(2000))
        self.line = line
        self.answered = answered
    }
}

@MainActor @Observable
final class Page: NSObject, Identifiable, WKNavigationDelegate, WKUIDelegate {
    /// What went wrong with a page; each has one way out.
    enum Trouble: Equatable {
        /// Its tunnel ended: it opens again through a new one.
        case ended
        /// The system took its memory: read anew, it is back.
        case freed
        /// An address did not load, and why.
        case failed(String)
        /// A link led to a file that no page can show: the page stays.
        case file
    }

    let id = UUID()
    let web: WKWebView
    let site: Site
    let forward: PortForward?
    /// Closed, or its tunnel ended: it loads nothing any more.
    private(set) var stopped = false
    /// Its web view holds nothing any more, and shows nothing.
    private(set) var blank = false
    /// What it showed when its tunnel ended; one that comes back has it from
    /// the one before it, until it shows something itself.
    private(set) var picture: UIImage?
    private(set) var title = ""
    private(set) var displayURL: URL?
    private(set) var loading = false
    private(set) var progress = 0.0
    private(set) var trouble: Trouble?
    private(set) var desktop = false
    /// Something of it can be seen.
    private(set) var drawn = false
    /// Its colours are known: its own, or those of the one it comes back from.
    private(set) var seen = false
    /// The colour the page stands on, and whether that is light.
    private(set) var ground = UIColor.systemBackground
    private(set) var light = true
    private(set) var back = false
    private(set) var next = false
    /// Words are looked for in it. The bar for them stands over the page and
    /// has the look of its web view: the page's own for as long.
    private(set) var finding = false
    /// What it asks by itself, until that is answered.
    private(set) var question: PageQuestion?
    var newTab: ((URL) -> Void)?
    /// What the bars cover of its web view, as last handed to it.
    @ObservationIgnored var covered = UIEdgeInsets.zero
    /// Where an address that did not load leads, through the tunnel.
    @ObservationIgnored private var failed: URL?
    /// How many times in a row the page was sent on to its own address.
    @ObservationIgnored private var sentOn = 0
    /// When its last question was answered, and how many came at once after one.
    @ObservationIgnored private var heard = ContinuousClock.now
    @ObservationIgnored private var insists = 0
    @ObservationIgnored private var webObservations = [NSKeyValueObservation]()

    var address: URL { displayURL ?? site.url }
    /// The host and the port, as a person reads where they are.
    var place: String { Site.place(address) }
    /// What is seen is the page itself, not what is left of one that ended.
    var alive: Bool {
        switch trouble {
        case .ended, .freed: false
        case .failed, .file, nil: true
        }
    }

    /// Nothing is lost when an address takes its place: it never showed
    /// anything, or its tunnel ended and the address is on the same server.
    func void(for other: Site) -> Bool {
        switch trouble {
        case .failed: !drawn
        case .ended: Site.near(address, other.url)
        case .freed, .file, nil: false
        }
    }

    func stands(at other: Site) -> Bool { Site.same(address, other.url) }

    init(site: Site, forward: PortForward?) throws {
        guard site.loopback == (forward != nil) else { throw BridgeFailure.disconnected }
        self.site = site
        self.forward = forward
        self.displayURL = site.url
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        web = WKWebView(frame: .zero, configuration: configuration)
        super.init()
        web.navigationDelegate = self
        web.uiDelegate = self
        web.isFindInteractionEnabled = true
        // Titles may arrive after didFinish. History API navigation can
        // also change the address without starting a new document.
        webObservations = [
            web.observe(\.title, options: [.new]) { [weak self] _, _ in
                Task { @MainActor in self?.update() }
            },
            web.observe(\.url, options: [.new]) { [weak self] _, _ in
                Task { @MainActor in self?.update() }
            },
            web.observe(\.canGoBack, options: [.new]) { [weak self] _, _ in
                Task { @MainActor in self?.update() }
            },
            web.observe(\.canGoForward, options: [.new]) { [weak self] _, _ in
                Task { @MainActor in self?.update() }
            },
            web.observe(\.isLoading, options: [.new]) { [weak self] _, _ in
                Task { @MainActor in self?.update() }
            },
            web.observe(\.estimatedProgress, options: [.new]) { [weak self] _, _ in
                Task { @MainActor in self?.update() }
            },
            web.observe(\.underPageBackgroundColor, options: [.new]) { [weak self] _, _ in
                Task { @MainActor in self?.readGround() }
            },
        ]
        forward?.onExpired = { [weak self] in self?.expire() }
        web.allowsBackForwardNavigationGestures = true
        load(try routed(site.url))
    }

    /// Asks for an address. That it is on its way is told from the first
    /// moment, while the system still makes ready to show it.
    private func load(_ url: URL) {
        dropQuestion()
        web.load(URLRequest(url: url))
        update()
    }

    /// Comes back in the place of one whose tunnel ended: what was left of
    /// that one stands until something of this one can be seen.
    func follow(_ old: Page) {
        guard old.seen else { return }
        picture = old.picture
        ground = old.ground
        light = old.light
        seen = true
    }

    /// Where an address of this page leads: through its tunnel, where it has one.
    private func routed(_ url: URL) throws -> URL {
        guard let forward else { return url }
        return try Site(url.absoluteString).via(forward.localPort)
    }

    /// Where an address leads that a server gives itself, such as the
    /// "http://localhost:5173/app" it sends on to: the same place, through
    /// this page's tunnel.
    func through(_ url: URL) -> URL? {
        guard let forward, forward.active, let own = try? Site(url.absoluteString), own.loopback,
            own.port == site.port, own.ipv6 == site.ipv6, own.url.scheme?.lowercased() == site.url.scheme?.lowercased()
        else { return nil }
        return try? own.via(forward.localPort)
    }

    /// Goes on to an address of the server it shows, or back to its own;
    /// false where that is another server's.
    func go(to other: Site) -> Bool {
        guard !stopped else { return false }
        let near = Site.near(address, other.url) ? other.url : nil
        guard let url = other.loopback ? through(other.url) : near else { return false }
        trouble = nil
        failed = nil
        load(url)
        return true
    }

    /// Reads the page anew; an address that did not load is asked for once more.
    func reload() {
        guard !stopped else { return }
        dropQuestion()
        trouble = nil
        if let url = failed ?? (web.url == nil ? try? routed(address) : nil) {
            failed = nil
            load(url)
        } else {
            web.reload()
            update()
        }
    }

    /// A file that could not be shown leaves the page as it was.
    func forget() {
        if trouble == .file { trouble = nil }
    }

    func find() {
        finding = true
        web.overrideUserInterfaceStyle = light ? .light : .dark
        web.findInteraction?.presentFindNavigator(showingReplace: false)
    }

    /// Puts the bar of Find away, which would lie over whatever comes next;
    /// whether it was there.
    @discardableResult func stopFinding() -> Bool {
        guard finding else { return false }
        web.findInteraction?.dismissFindNavigator()
        finding = false
        return true
    }

    /// Whether the person has put the bar of Find away.
    func foundOut() {
        if finding && web.findInteraction?.isFindNavigatorVisible != true { finding = false }
    }

    /// Asks for the page as a computer or as a phone gets it.
    func ask(desktop: Bool) {
        guard self.desktop != desktop else { return }
        self.desktop = desktop
        reload()
    }

    func stop() {
        guard !stopped else { return }
        halt()
        clear()
    }

    /// Nothing more is loaded, and nothing told.
    private func halt() {
        stopped = true
        forward?.onExpired = nil
        dropQuestion()
        webObservations.removeAll()
        web.navigationDelegate = nil
        web.uiDelegate = nil
        web.stopLoading()
        forward?.close()
        loading = false
        back = false
        next = false
    }

    /// A closed local port can later belong to another application. Tear
    /// down the page and timers that know the old origin.
    private func clear() {
        guard !blank else { return }
        blank = true
        if forward != nil { web.loadHTMLString("", baseURL: nil) }
    }

    /// The tunnel ended. A page in sight leaves its picture behind the words
    /// that say so.
    func expire() {
        guard !stopped else { return }
        let seen = drawn && web.window != nil && UIApplication.shared.applicationState != .background
        halt()
        trouble = .ended
        guard seen else { return clear() }
        web.takeSnapshot(with: nil) { [weak self] image, _ in
            guard let self, !self.blank else { return }
            self.picture = image
            self.clear()
        }
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(500))
            self?.clear()
        }
    }

    private func isAllowed(_ url: URL) -> Bool {
        guard let host = url.host, let scheme = url.scheme?.lowercased(),
            ["http", "https"].contains(scheme), url.user == nil, url.password == nil
        else { return false }
        if Site.isLocal(host) {
            return host == "127.0.0.1" && forward?.active == true && url.port == forward?.localPort
                && scheme == site.url.scheme?.lowercased()
        }
        return true
    }

    func webView(
        _ webView: WKWebView, decidePolicyFor navigationAction: WKNavigationAction,
        preferences: WKWebpagePreferences
    ) async -> (WKNavigationActionPolicy, WKWebpagePreferences) {
        guard let url = navigationAction.request.url else { return (.cancel, preferences) }
        if isAllowed(url) {
            preferences.preferredContentMode = desktop ? .desktop : .recommended
            return (.allow, preferences)
        }
        let pressed = navigationAction.navigationType == .linkActivated
        if navigationAction.request.httpMethod == "GET", navigationAction.targetFrame?.isMainFrame != false,
            let own = through(url)
        {
            sentOn = pressed ? 0 : sentOn + 1
            if sentOn < 20 {
                web.load(URLRequest(url: own))
            } else {
                sentOn = 0
                trouble = .failed(String(localized: "The page redirects too many times."))
            }
        } else if pressed && Site.isLocal(url.host ?? "") {
            newTab?(url)
        }
        return (.cancel, preferences)
    }

    func webView(
        _ webView: WKWebView, decidePolicyFor navigationResponse: WKNavigationResponse
    ) async -> WKNavigationResponsePolicy {
        if navigationResponse.canShowMIMEType { return .allow }
        if navigationResponse.isForMainFrame { trouble = .file }
        return .cancel
    }

    func webView(
        _ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration,
        for navigationAction: WKNavigationAction, windowFeatures: WKWindowFeatures
    ) -> WKWebView? {
        // Only what a person pressed asks for a window: a link, or a button's own script.
        if navigationAction.targetFrame == nil, let url = navigationAction.request.url,
            ["http", "https"].contains(url.scheme?.lowercased())
        {
            if Site.isLocal(url.host ?? ""), isAllowed(url) { web.load(navigationAction.request) } else { newTab?(url) }
        }
        return nil
    }

    // MARK: What it asks

    func webView(
        _ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String,
        initiatedByFrame frame: WKFrameInfo
    ) async {
        _ = await ask(.tells, message, in: frame)
    }

    func webView(
        _ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String,
        initiatedByFrame frame: WKFrameInfo
    ) async -> Bool {
        await ask(.asks, message, in: frame) != nil
    }

    func webView(
        _ webView: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String, defaultText: String?,
        initiatedByFrame frame: WKFrameInfo
    ) async -> String? {
        await ask(.writes, prompt, line: defaultText ?? "", in: frame)
    }

    private func ask(
        _ kind: PageQuestion.Kind, _ words: String, line: String = "", in frame: WKFrameInfo
    ) async -> String? {
        // One that asks on and on, each time at once, is no longer heard:
        // nobody could leave it.
        insists = heard.duration(to: .now) < .seconds(1) ? insists + 1 : 0
        guard !stopped, question == nil, insists < 10 else {
            heard = .now
            return nil
        }
        let origin = frame.securityOrigin
        let own =
            frame.isMainFrame || origin.host.isEmpty
            || origin.host == "127.0.0.1" && origin.port == forward?.localPort
        let host = own ? place : origin.port == 0 ? origin.host : "\(origin.host):\(origin.port)"
        return await withCheckedContinuation { answered in
            question = PageQuestion(kind, host: host, words: words, line: line, answered: answered)
        }
    }

    /// Lets the page go on, with a line where it asked for one; with nothing
    /// where its question was put away.
    func answer(_ question: PageQuestion, _ line: String?) {
        guard self.question === question else { return }
        self.question = nil
        heard = .now
        question.answered.resume(returning: line)
    }

    /// The page goes, or goes on elsewhere: nothing waits for an answer now.
    private func dropQuestion() {
        if let question { answer(question, nil) }
    }

    private func update() {
        guard !stopped else { return }
        title = String((web.title ?? "").prefix(512))
        back = web.canGoBack
        next = web.canGoForward
        loading = web.isLoading
        progress = web.estimatedProgress
        guard let url = web.url else { return }
        if let forward, url.host == "127.0.0.1", url.port == forward.localPort,
            var parts = URLComponents(url: url, resolvingAgainstBaseURL: false)
        {
            parts.host = site.url.host
            parts.port = site.url.port
            displayURL = parts.url
        } else {
            displayURL = url
        }
    }

    private func readGround() {
        guard !stopped else { return }
        ground = web.underPageBackgroundColor.resolvedColor(with: web.traitCollection)
        light = Self.isLight(ground)
    }

    /// Whether black reads better on a colour than white.
    static func isLight(_ colour: UIColor) -> Bool {
        var (red, green, blue): (CGFloat, CGFloat, CGFloat) = (1, 1, 1)
        guard colour.getRed(&red, green: &green, blue: &blue, alpha: nil) else { return true }
        func byte(_ part: CGFloat) -> UInt32 { UInt32((min(1, max(0, part)) * 255).rounded()) }
        return Theme.luminance(byte(red) << 16 | byte(green) << 8 | byte(blue)) >= 0.179
    }

    func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
        trouble = nil
        failed = nil
        update()
    }

    func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
        sentOn = 0
        guard !drawn else { return }
        // Its first lines follow a moment later, on the page's own ground:
        // shown sooner, a dark page would come out of a white flash.
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(120))
            self?.draw()
        }
    }

    private func draw() {
        guard !drawn, !stopped else { return }
        readGround()
        seen = true
        drawn = true
        picture = nil
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        update()
        draw()
        readGround()
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        update()
        let error = error as NSError
        // Let go on purpose: by the person, or for where the page may not go.
        let interrupted = error.domain == WKError.errorDomain || error.domain == "WebKitErrorDomain"
        guard error.code != NSURLErrorCancelled, !(interrupted && error.code == 102) else { return }
        failed = error.userInfo[NSURLErrorFailingURLErrorKey] as? URL
        // The tunnel is there, and nobody at its end: the system would say
        // that the network is lost.
        let silent = [NSURLErrorNetworkConnectionLost, NSURLErrorCannotConnectToHost, NSURLErrorTimedOut]
        trouble = .failed(
            forward != nil && silent.contains(error.code)
                ? String(localized: "\(place) did not answer.") : error.localizedDescription)
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        self.webView(webView, didFailProvisionalNavigation: navigation, withError: error)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        dropQuestion()
        update()
        trouble = .freed
    }
}
