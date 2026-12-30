import Foundation
import MoonshipBridge
import MoonshipLink
import Network
import Observation
import WebKit

struct Site: Equatable {
    let url: URL
    /// It is a page of the computer itself.
    let isOwn: Bool

    init(_ raw: String) throws {
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let normalized: String
        if text.contains("://") {
            normalized = text
        } else if let number = Int(text) {
            normalized = "http://localhost:\(number)"
        } else {
            let candidate = URLComponents(string: "https://" + text)?.host ?? ""
            normalized = (Self.isPlain(candidate) ? "http://" : "https://") + text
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
        isOwn = Self.isLocal(host)
        url = address
    }

    /// Hardly anything has a certificate that is reached by its number, by a
    /// name of one word or by one that ends in ".local": that is a thing in a
    /// network of one's own.
    private static func isPlain(_ host: String) -> Bool {
        let name = host.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "[]."))
        var number = in_addr()
        return isLocal(host) || !name.contains(".") || name.hasSuffix(".local") || inet_aton(name, &number) == 1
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

    /// The port of the computer that an address is at, where a web view would
    /// look for it on this phone. For a name that ends in localhost it does
    /// not: that goes by the computer as every other name does.
    static func own(_ url: URL) -> OwnPort? {
        guard let host = url.host(), isLocal(host) else { return nil }
        let name = host.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "[]."))
        guard !name.hasSuffix(".localhost"),
            let port = UInt16(exactly: url.port ?? (url.scheme?.lowercased() == "https" ? 443 : 80))
        else { return nil }
        return OwnPort(port, ipv6: IPv6Address(name) == .loopback)
    }

    /// The same address at a port of this phone. A name for the computer that
    /// no system connects to, such as 0.0.0.0, becomes one that it does.
    static func at(_ port: UInt16, _ url: URL) -> URL {
        guard var parts = URLComponents(url: url, resolvingAgainstBaseURL: true), let own = own(url) else { return url }
        if url.port == Int(port) && connects(url) { return url }
        parts.port = Int(port)
        if !connects(url) && !own.ipv6 { parts.host = "127.0.0.1" }
        return parts.url ?? url
    }

    private static func connects(_ url: URL) -> Bool {
        ["localhost", "127.0.0.1", "::1", "[::1]"].contains(url.host()?.lowercased() ?? "")
    }
}

/// The pages of a Terminal's browser and the address being written. All of
/// them come from its computer. A page is never replaced by another: further
/// on its own server it goes itself, with the way back, and any other address
/// opens beside it. Each is in one of the profiles of that computer's browser,
/// and opens anew in another one at a press.
@MainActor @Observable
final class Browser {
    static var full: BridgeFailure { .remote(String(localized: "Close a page to make room.")) }
    nonisolated static let pageLimit = 24

    private(set) var pages = [Page]()
    private(set) var selected: UUID?
    var current: Page? { pages.first { $0.id == selected } }
    /// The address being written; nil while none is. It stays until its page
    /// is there: a wrong address loses no word.
    private(set) var typed: String?
    /// Why an address is none.
    private(set) var refusal: String?
    /// What came of a press, with nothing wrong in it.
    private(set) var said: String?
    /// The profile chosen for the next page, before there is one.
    private var chosen: String?
    /// The servers the computer ran when last asked, for the list to stand at once.
    private(set) var servers: [DevelopmentServer]?
    /// They could not be read.
    private(set) var serversUnread = false
    /// The picture of a page being marked up.
    var capture: Capture?
    /// Whether the page in sight is light: the bars over it are light too.
    var light: Bool? { typed == nil && current?.seen == true ? current?.light : nil }

    /// What the pages of its computer share.
    @ObservationIgnored private let home: @MainActor () -> PageHome?
    /// The profile that a new page opens in where nobody chose one.
    @ObservationIgnored private let usual: @MainActor () -> String?

    init(
        home: @escaping @MainActor () -> PageHome? = { nil }, profile: @escaping @MainActor () -> String? = { nil }
    ) {
        self.home = home
        usual = profile
    }

    // MARK: The profile

    /// The one that an address written now opens in: the one chosen for it, else that of
    /// the page it is written over.
    var profile: String { chosen ?? current?.profile ?? usual() ?? BrowserProfiles.standard }

    /// Has the page in sight in another profile. Where none is in sight the
    /// next one opens in it.
    func use(_ profile: String) {
        refusal = nil
        said = nil
        if typed == nil, let page = current { move(page, to: profile) } else { chosen = profile }
    }

    /// Opens a page in another profile at the address it is at, in its place;
    /// beside it where the person wrote something in it, which would be lost.
    private func move(_ page: Page, to profile: String) {
        guard page.profile != profile, let index = pages.firstIndex(where: { $0 === page }),
            let site = try? Site(page.address.absoluteString), let home = home()
        else { return }
        let stays = page.written && page.alive
        if let there = pages.first(where: { $0.profile == profile && $0.stands(at: site) }) {
            selected = there.id
            if !stays { drop(page) }
        } else {
            guard !stays || pages.count < Self.pageLimit else { return refusal = Self.full.localizedDescription }
            let next = make(site, in: profile, of: home, desktop: page.desktop)
            if stays {
                pages.insert(next, at: index + 1)
            } else {
                page.stop()
                pages[index] = next
            }
            selected = next.id
        }
        if stays { said = String(localized: "What you typed stays in the page before.") }
    }

    private func make(_ site: Site, in profile: String, of home: PageHome, desktop: Bool = false) -> Page {
        let page = Page(site: site, home: home, profile: profile, desktop: desktop)
        // Where a page leads one is known as on the page itself.
        page.newTab = { [weak self] url in self?.open(url, in: profile) }
        return page
    }

    /// Profiles are no more: neither are their pages.
    func leave(_ profiles: Set<String>) {
        for page in pages where profiles.contains(page.profile) { close(page) }
        if let chosen, profiles.contains(chosen) { self.chosen = nil }
    }

    // MARK: The address

    /// What the address field opens with: where the person is, or nothing.
    private var standing: String { current.map { Site.written($0.address) } ?? "" }
    /// The field holds nothing of the person's own yet.
    var untouched: Bool { typed == standing }

    func startWriting() {
        refusal = nil
        said = nil
        typed = standing
    }

    /// What the field holds now.
    func write(_ text: String) {
        guard let typed, typed != text else { return }
        refusal = nil
        self.typed = text
    }

    /// Back to the page, or to the start where none is open.
    func stopWriting() {
        refusal = nil
        typed = nil
        if current != nil { chosen = nil }
    }

    /// Goes where an address says. A page that stands there comes to the
    /// front, read anew if it was there already. Further on the same server
    /// the page in front goes itself, as it would by a link of its own. Any
    /// other address, and any that was not written over the page (`beside`),
    /// opens a page of its own. All that is so within one profile: the same
    /// address in another one is another page.
    func visit(_ raw: String, beside: Bool = false, in named: String? = nil) {
        refusal = nil
        said = nil
        do {
            let site = try Site(raw)
            let profile = named ?? (beside ? usual() ?? BrowserProfiles.standard : profile)
            let there = pages.filter { $0.profile == profile && $0.stands(at: site) }
            if let page = there.first(where: { $0.id == selected }) ?? there.first {
                if page.id == selected { page.reload() }
                return show(page)
            }
            if !beside, let page = current, page.profile == profile, page.go(to: site) { return show(page) }
            guard let home = home() else { throw BridgeFailure.disconnected }
            // One that has nothing to show makes way: a wrong port leaves no page behind.
            let void = pages.firstIndex { $0.id == selected && $0.void }
            guard void != nil || pages.count < Self.pageLimit else { throw Self.full }
            let page = make(site, in: profile, of: home)
            if let void {
                pages[void].stop()
                pages[void] = page
            } else {
                pages.append(page)
            }
            selected = page.id
            typed = nil
            chosen = nil
        } catch { refusal = error.localizedDescription }
    }

    func open(_ url: URL, in profile: String? = nil) { visit(url.absoluteString, beside: true, in: profile) }

    // MARK: Pages

    /// Brings a page to the front.
    func show(_ page: Page) {
        refusal = nil
        said = nil
        selected = page.id
        typed = nil
        chosen = nil
    }

    func close(_ page: Page) {
        refusal = nil
        said = nil
        drop(page)
    }

    private func drop(_ page: Page) {
        guard let index = pages.firstIndex(where: { $0 === page }) else { return }
        page.stop()
        pages.remove(at: index)
        if selected == page.id { selected = pages.isEmpty ? nil : pages[min(index, pages.count - 1)].id }
    }

    private func pages(of server: DevelopmentServer) -> [Page] {
        pages.filter { Site.own($0.address)?.port == server.port }
    }

    /// The page a server is seen in, the one in front first; once a profile
    /// was chosen for the next page, one that is in it.
    func page(of server: DevelopmentServer) -> Page? {
        let there = pages(of: server).filter { chosen == nil || $0.profile == chosen }
        return there.first { $0.id == selected } ?? there.first
    }

    /// Closes every page of a server.
    func close(_ server: DevelopmentServer) { for page in pages(of: server) { close(page) } }

    /// What was said with no way on has been read.
    func forget() {
        refusal = nil
        said = nil
        current?.forget()
    }

    /// The computer is there again: what did not come from it is asked for once more.
    func back() { for page in pages where page.waits { page.reload() } }

    func reset() {
        refusal = nil
        said = nil
        for page in pages { page.stop() }
        pages = []
        selected = nil
        typed = nil
        chosen = nil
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
        /// The system took its memory: read anew, it is back.
        case freed
        /// An address did not load, and what the system says of it.
        case failed(String)
        /// It did not come from the computer: why, and from where there.
        case lost(PageTrouble, String)
        /// A link led to a file that no page can show: the page stays.
        case file
    }

    let id = UUID()
    let web: WKWebView
    let site: Site
    /// The profile of the computer's browser that it is in, for good.
    let profile: String
    private let home: PageHome
    /// Closed: it loads nothing any more.
    private(set) var stopped = false
    private(set) var title = ""
    private(set) var displayURL: URL?
    private(set) var loading = false
    private(set) var progress = 0.0
    private(set) var trouble: Trouble?
    private(set) var desktop: Bool
    /// The person wrote something in it since it came: anew, it would not
    /// have that.
    private(set) var written = false
    /// Something of it can be seen.
    private(set) var drawn = false
    /// Its colours are known.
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
    /// The address that did not load.
    @ObservationIgnored private var failed: URL?
    /// It is being found out where an address leads.
    @ObservationIgnored private var going: Task<Void, Never>?
    /// How many times in a row the page was sent on to its own address.
    @ObservationIgnored private var sentOn = 0
    /// When its last question was answered, and how many came at once after one.
    @ObservationIgnored private var heard = ContinuousClock.now
    @ObservationIgnored private var insists = 0
    @ObservationIgnored private var webObservations = [NSKeyValueObservation]()

    var address: URL { displayURL ?? site.url }
    /// The host and the port, as a person reads where they are.
    var place: String { Site.place(address) }
    /// What is seen is the page itself, not what is left of it.
    var alive: Bool { trouble != .freed }
    /// It waits for the computer to be there again.
    var waits: Bool { if case .lost(.away, _) = trouble { true } else { false } }
    /// Nothing is lost when an address takes its place: it never showed anything.
    var void: Bool {
        switch trouble {
        case .failed, .lost: !drawn
        case .freed, .file, nil: false
        }
    }

    func stands(at other: Site) -> Bool { Site.same(address, other.url) }
    func wasWritten() { written = true }

    /// What tells of the person's own writing, in no script of the page's.
    private static let pen = WKContentWorld.world(name: "moonship")
    private final class Pen: NSObject, WKScriptMessageHandler {
        weak var page: Page?
        func userContentController(_ content: WKUserContentController, didReceive message: WKScriptMessage) {
            page?.wasWritten()
        }
    }

    init(site: Site, home: PageHome, profile: String = BrowserProfiles.standard, desktop: Bool = false) {
        self.site = site
        self.home = home
        self.profile = profile
        self.desktop = desktop
        self.displayURL = site.url
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = home.store(of: profile)
        let pen = Pen()
        configuration.userContentController.add(pen, contentWorld: Self.pen, name: "pen")
        configuration.userContentController.addUserScript(
            WKUserScript(
                source:
                    "addEventListener('input', event => { if (event.isTrusted) webkit.messageHandlers.pen.postMessage(0) }, true)",
                injectionTime: .atDocumentStart, forMainFrameOnly: false, in: Self.pen))
        // A call between browsers goes past every proxy: out from this phone.
        configuration.userContentController.addUserScript(
            WKUserScript(
                source: "delete window.RTCPeerConnection; delete window.webkitRTCPeerConnection",
                injectionTime: .atDocumentStart, forMainFrameOnly: false))
        web = WKWebView(frame: .zero, configuration: configuration)
        super.init()
        pen.page = self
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
        web.allowsBackForwardNavigationGestures = true
        home.opened(in: profile)
        load(site.url)
    }

    /// Asks the computer for an address. That it is on its way is told from
    /// the first moment, while the way there is still being made.
    private func load(_ url: URL) {
        dropQuestion()
        trouble = nil
        failed = nil
        going?.cancel()
        going = Task { [weak self, home] in
            let there: Result<URL, any Error>
            do { there = .success(try await home.leads(url)) } catch { there = .failure(error) }
            guard let self, !Task.isCancelled, !stopped else { return }
            going = nil
            switch there {
            case .success(let there): web.load(URLRequest(url: there))
            case .failure(let error):
                failed = url
                trouble = .failed(error.localizedDescription)
            }
            update()
        }
        update()
    }

    /// Goes on to an address of the server it shows; false where that is
    /// another server's.
    func go(to other: Site) -> Bool {
        guard !stopped, Site.near(address, other.url) else { return false }
        load(other.url)
        return true
    }

    /// Reads the page anew; an address that did not load is asked for once more.
    func reload() {
        guard !stopped else { return }
        // The port that it was at here may be gone.
        let gone = web.url.map { !home.has($0) } ?? true
        if failed != nil || gone { return load(failed ?? address) }
        dropQuestion()
        trouble = nil
        web.reload()
        update()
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

    /// It is closed: nothing more is loaded, and nothing told.
    func stop() {
        guard !stopped else { return }
        stopped = true
        dropQuestion()
        going?.cancel()
        going = nil
        webObservations.removeAll()
        web.navigationDelegate = nil
        web.uiDelegate = nil
        web.stopLoading()
        // Its scripts end with it, not when the system comes to that.
        web.loadHTMLString("", baseURL: nil)
        (loading, back, next) = (false, false, false)
        home.closed(in: profile)
    }

    func webView(
        _ webView: WKWebView, decidePolicyFor navigationAction: WKNavigationAction,
        preferences: WKWebpagePreferences
    ) async -> (WKNavigationActionPolicy, WKWebpagePreferences) {
        let request = navigationAction.request
        guard let url = request.url, let scheme = url.scheme?.lowercased() else { return (.cancel, preferences) }
        preferences.preferredContentMode = desktop ? .desktop : .recommended
        let pressed = navigationAction.navigationType == .linkActivated
        let whole = navigationAction.targetFrame?.isMainFrame != false
        switch scheme {
        case "http", "https":
            guard url.user == nil, url.password == nil, let there = try? await home.leadsOn(url) else {
                return (.cancel, preferences)
            }
            // A link that is pressed may belong to an app of this phone: the
            // page goes on here. An address of the computer may have another
            // port here; what is more than asked for cannot be sent there anew.
            guard there != url || pressed && whole && url.host() != web.url?.host() else {
                return (.allow, preferences)
            }
            guard whole, request.httpMethod == "GET" else { return (.cancel, preferences) }
            sentOn = pressed ? 0 : sentOn + 1
            if sentOn < 20 {
                web.load(URLRequest(url: there))
            } else {
                sentOn = 0
                trouble = .failed(String(localized: "The page redirects too many times."))
            }
        case "about", "blob": return (.allow, preferences)
        case "data": return (whole ? .cancel : .allow, preferences)
        // A letter, a number, an address of another app: this phone's.
        default: if pressed && scheme != "file" && scheme != "javascript" { leave(for: url) }
        }
        return (.cancel, preferences)
    }

    private func leave(for url: URL) { UIApplication.shared.open(url) }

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
            newTab?(home.shown(url))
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
            frame.isMainFrame || origin.host.isEmpty || origin.host == web.url?.host() && origin.port == web.url?.port ?? 0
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
        loading = going != nil || web.isLoading
        progress = going != nil ? 0.05 : web.estimatedProgress
        guard let url = web.url.map(home.shown) else { return }
        displayURL = url
        // As it was written, where a web view needs another name for the computer.
        guard site.isOwn, url.host() == "127.0.0.1", url.port == site.url.port,
            var parts = URLComponents(url: url, resolvingAgainstBaseURL: false)
        else { return }
        parts.host = site.url.host()
        displayURL = parts.url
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
        written = false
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
        let there = (error.userInfo[NSURLErrorFailingURLErrorKey] as? URL).map(home.shown) ?? address
        failed = there
        // The system knows only that nothing came over the way it was given.
        let silent = [
            NSURLErrorNetworkConnectionLost, NSURLErrorCannotConnectToHost, NSURLErrorTimedOut,
            NSURLErrorCannotFindHost, NSURLErrorNotConnectedToInternet,
        ]
        let known = home.trouble(at: there)
        trouble =
            known != nil || silent.contains(error.code)
            ? .lost(known ?? .silent, Site.place(there)) : .failed(error.localizedDescription)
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
