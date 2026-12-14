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

@MainActor @Observable
final class Browser {
    enum Dock: String, Codable, CaseIterable {
        case left, right, top, bottom
        var horizontal: Bool { self == .right || self == .left }
        var leading: Bool { self == .top || self == .left }
    }
    nonisolated static let pageLimit = 24
    var dock: Dock = .right
    var visibleDock: Dock?
    var dockedTo: TerminalID?
    var share: Double = 0.48
    var pages = [Page]()
    var selected: UUID? {
        willSet { if newValue != selected { current?.recorder.stop() } }
    }
    var current: Page? { pages.first { $0.id == selected } }
    var closed = [URL]()
    var instruction: Instruction?
    var reopening: URL?
    var pending: Site?
    var replacePending: UUID?
    var failure: String?
    var loading = false
    var loadingGroup = false
    @ObservationIgnored var job: Task<Void, Never>?

    func open(_ url: URL) { visit(url.absoluteString) }

    func visit(_ raw: String, replacing: UUID? = nil) {
        guard !loading else { return }
        pending = nil
        reopening = nil
        replacePending = nil
        failure = nil
        do {
            let site = try Site(raw)
            guard replacing != nil || pages.count < Self.pageLimit else { throw Self.full }
            if let replacing, let page = pages.first(where: { $0.id == replacing }),
                page.navigate(site)
            {
                return
            }
            if site.loopback {
                pending = site
                replacePending = replacing
            } else {
                start(site, forward: nil, replacing: replacing)
            }
        } catch { failure = error.localizedDescription }
    }

    func preview(_ site: Site, on session: SSHSession?, direct: DirectDestination? = nil) {
        guard session?.active == true || direct != nil else {
            failure = BridgeFailure.disconnected.localizedDescription
            return
        }
        guard !loading else { return }
        loading = true
        let replacing = replacePending
        job = Task {
            defer {
                loading = false
                job = nil
            }
            do {
                let forward: PortForward
                if let session, session.active {
                    forward = try await PortForward.start(
                        on: session, port: site.port, lifetime: .recoverable, ipv6: site.ipv6)
                } else if let direct {
                    let targets = try await direct.servers()
                    guard let target = targets.first(where: { Int($0.port) == site.port }) else {
                        throw BridgeFailure.remote(
                            String(
                                localized: "Select a running development server or connect with SSH for other ports."))
                    }
                    forward = try await PortForward.start(
                        preview: .init(address: direct.host, ticket: direct.ticket, server: target))
                } else {
                    throw BridgeFailure.disconnected
                }
                try Task.checkCancellation()
                guard forward.active else { throw BridgeFailure.disconnected }
                start(site, forward: forward, replacing: replacing)
            } catch { if !Task.isCancelled { failure = error.localizedDescription } }
        }
    }

    private func start(_ site: Site, forward: PortForward?, replacing: UUID?) {
        do {
            guard !loadingGroup else {
                forward?.close()
                return
            }
            guard pages.count < Self.pageLimit || pages.contains(where: { $0.id == replacing }) else { throw Self.full }
            let page = try Page(site: site, forward: forward)
            page.newTab = { [weak self] url in self?.open(url) }
            if let replacing, let index = pages.firstIndex(where: { $0.id == replacing }) {
                let old = pages[index]
                pages[index] = page
                old.stop()
            } else {
                pages.append(page)
            }
            selected = page.id
            if site.url == reopening && closed.last == reopening {
                _ = closed.popLast()
                reopening = nil
            }
        } catch {
            forward?.close()
            failure = error.localizedDescription
        }
    }

    // Moves the original WebView with its history, isolated cookies and SSH listener.
    @discardableResult
    func move(_ id: UUID, to destination: UUID) -> Bool {
        guard let start = pages.firstIndex(where: { $0.id == id }),
            let end = pages.firstIndex(where: { $0.id == destination }), start != end
        else { return false }
        let page = pages.remove(at: start)
        pages.insert(page, at: end)
        return true
    }

    func shift(_ page: Page, by amount: Int) {
        guard let index = pages.firstIndex(where: { $0 === page }), pages.indices.contains(index + amount) else {
            return
        }
        move(page.id, to: pages[index + amount].id)
    }

    func keepOnly(_ page: Page) {
        guard pages.contains(where: { $0 === page }) else { return }
        selected = page.id
        for other in pages.reversed() where other !== page { close(other) }
    }

    func close(_ page: Page) {
        guard let index = pages.firstIndex(where: { $0 === page }) else { return }
        if let url = page.displayURL {
            closed.append(url)
            if closed.count > 16 { closed.removeFirst() }
        }
        page.stop()
        pages.remove(at: index)
        if selected == page.id { selected = pages.isEmpty ? nil : pages[min(index, pages.count - 1)].id }
        if pages.isEmpty { dockedTo = nil }
    }

    func suspendPreviews(keepingSSH: Bool = false) {
        if !keepingSSH { job?.cancel() }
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

    func resumePreviews(on session: SSHSession) {
        for page in pages {
            guard let forward = page.forward, !forward.usesDirect, forward.localPort != 0, !forward.active else {
                continue
            }
            do { try forward.resume(on: session) } catch { page.expire() }
        }
    }

    func stopPreviews() {
        job?.cancel()
        for page in pages where page.forward != nil { page.expire() }
    }

    func reset() {
        job?.cancel()
        for page in pages { page.stop() }
        pages = []
        dockedTo = nil
        replacePending = nil
        closed = []
        instruction = nil
        reopening = nil
        pending = nil
        failure = nil
        selected = nil
    }
}

@MainActor @Observable
final class Page: NSObject, Identifiable, WKNavigationDelegate, WKUIDelegate {
    let id = UUID()
    let web: WKWebView
    let site: Site
    let forward: PortForward?
    private(set) var stopped = false
    var capture: Capture?
    let recorder = PageRecorder()
    var title = ""
    @ObservationIgnored private var webObservations = [NSKeyValueObservation]()
    var displayURL: URL?
    var loading = false
    var failure: String?
    var inspectable = false { didSet { web.isInspectable = inspectable } }
    var desktop = false
    var viewport: CGFloat = 0
    var zoom: CGFloat = 1 { didSet { web.pageZoom = zoom } }
    var back = false
    var next = false
    var newTab: ((URL) -> Void)?
    var address: String { (displayURL ?? site.url).absoluteString }

    init(site: Site, forward: PortForward?, settings: SavedPage? = nil) throws {
        guard site.loopback == (forward != nil) else { throw BridgeFailure.disconnected }
        self.site = site
        self.forward = forward
        self.displayURL = site.url
        let configuration = WKWebViewConfiguration()
        configuration.websiteDataStore = .nonPersistent()
        web = WKWebView(frame: .zero, configuration: configuration)
        super.init()
        if let settings {
            viewport = settings.viewport
            desktop = settings.desktop
            zoom = settings.zoom
            web.pageZoom = zoom
        }
        web.navigationDelegate = self
        web.uiDelegate = self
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
        ]
        forward?.onExpired = { [weak self] in self?.expire() }
        web.allowsBackForwardNavigationGestures = true
        let url = try forward.map { try site.via($0.localPort) } ?? site.url
        web.load(URLRequest(url: url))
    }

    func navigate(_ destination: Site) -> Bool {
        let url: URL
        if let forward {
            guard destination.loopback, forward.active, destination.port == site.port, destination.ipv6 == site.ipv6,
                destination.url.scheme == site.url.scheme, let routed = try? destination.via(forward.localPort)
            else { return false }
            url = routed
        } else {
            guard !destination.loopback else { return false }
            url = destination.url
        }
        failure = nil
        displayURL = destination.url
        web.load(URLRequest(url: url))
        return true
    }

    func stop() {
        guard !stopped else { return }
        stopped = true
        inspectable = false
        recorder.discard()
        capture = nil
        forward?.onExpired = nil
        webObservations.removeAll()
        web.navigationDelegate = nil
        web.uiDelegate = nil
        web.stopLoading()
        // A closed local port can later belong to another application.
        // Tear down the page and timers that know the old origin.
        if forward != nil { web.loadHTMLString("", baseURL: nil) }
        forward?.close()
        loading = false
    }

    func expire() {
        stop()
        failure = String(localized: "Preview ended. Open a new tunnel to continue.")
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
        if navigationAction.navigationType == .linkActivated && Site.isLocal(url.host ?? "") { newTab?(url) }
        return (.cancel, preferences)
    }

    func webView(
        _ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration,
        for navigationAction: WKNavigationAction, windowFeatures: WKWindowFeatures
    ) -> WKWebView? {
        if navigationAction.targetFrame == nil, navigationAction.navigationType == .linkActivated,
            let url = navigationAction.request.url
        {
            if Site.isLocal(url.host ?? ""), isAllowed(url) { web.load(navigationAction.request) } else { newTab?(url) }
        }
        return nil
    }

    private func update() {
        guard web.navigationDelegate != nil else { return }
        title = String((web.title ?? "").prefix(512))
        back = web.canGoBack
        next = web.canGoForward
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

    func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
        inspectable = false
        loading = true
        failure = nil
        update()
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        loading = false
        update()
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        loading = false
        if (error as NSError).code != NSURLErrorCancelled { failure = error.localizedDescription }
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        self.webView(webView, didFailProvisionalNavigation: navigation, withError: error)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        loading = false
        failure = String(localized: "The page was closed to free memory. Reload it to continue.")
    }
}
