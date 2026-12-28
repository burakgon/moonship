import MoonshipBridge
import MoonshipLink
import UIKit
import WebKit

/// One page as it is drawn, alive: a view of the web for it alone, and what is heard of it.
@MainActor final class VisualWeb: NSObject {
    enum Told {
        /// So high it is now, in points.
        case high(CGFloat)
        /// All of it came.
        case loaded
        /// A finger is on it.
        case used
        /// A person pressed a link that leads out of it.
        case link(URL)
        /// It ended while the app was away, as the system ends what nobody looks at.
        case gone
        /// It ended by itself, or did not answer, and once more after that.
        case stopped
    }

    /// Where the page is, for its view: in the words of its frame.
    private static let inside = "about:srcdoc"
    /// A page that is asked nothing in between answers sooner than this, also with much to do.
    static var patience = Duration.seconds(15)

    let web: WKWebView
    let drawn: VisualPage.Drawn
    /// In its answer it is as high as its place, and moves in its frame only where it is higher than that may
    /// be; large it is brought closer as well.
    let isLarge: Bool
    private(set) var look: VisualLook
    private(set) var isLoaded = false
    /// It said how high it is: there is something to see.
    private(set) var hasBegun = false
    private let tells: (Told) -> Void
    private var address: URL
    /// The frame that the page stands in, once it said a word; and the look that its document has.
    private(set) var frame: WKFrameInfo?
    private var worn: VisualLook?
    /// How high all of the page is.
    private var high: CGFloat = 0
    private var waits: Task<Void, Never>?
    private var pressed: ContinuousClock.Instant?
    /// The loads that are let through, each once: our document, and the page in its frame.
    private var expects = (document: false, page: false)
    private var began = ContinuousClock.now
    /// It ended by itself, and was loaded once more.
    private var isSecond = false
    private var hasGone = false

    /// `store`: what the pages of one conversation load is kept for the others of it, in memory alone.
    init(
        _ drawn: VisualPage.Drawn, look: VisualLook, list: WKContentRuleList, store: WKWebsiteDataStore, size: CGSize,
        isLarge: Bool = false, tells: @escaping (Told) -> Void
    ) {
        (self.drawn, self.look, self.isLarge, self.tells) = (drawn, look, isLarge, tells)
        address = Self.place()
        let settings = VisualRules.settings(for: drawn, list: list, store: store, isLarge: isLarge)
        let ear = Ear()
        settings.setURLSchemeHandler(ear, forURLScheme: VisualRules.scheme)
        settings.userContentController.add(ear, contentWorld: VisualRules.world, name: "moonship")
        web = WKWebView(frame: CGRect(origin: .zero, size: size), configuration: settings)
        super.init()
        ear.owner = self
        web.navigationDelegate = self
        web.uiDelegate = self
        web.isOpaque = false
        web.backgroundColor = .clear
        web.underPageBackgroundColor = .clear
        web.allowsLinkPreview = false
        web.allowsBackForwardNavigationGestures = false
        web.isFindInteractionEnabled = false
        web.overrideUserInterfaceStyle = look.isDark ? .dark : .light
        web.pageZoom = look.zoom
        web.accessibilityIdentifier = "chat-page-web"
        web.alpha = 0
        web.scrollView.delegate = self
        settles()
        load()
    }

    /// What is higher than its place moves in its frame. The view around that moves only where it was brought
    /// closer.
    private func settles() {
        let scroll = web.scrollView
        scroll.isScrollEnabled = isLarge
        scroll.bounces = false
        scroll.scrollsToTop = false
        scroll.contentInsetAdjustmentBehavior = .never
        scroll.pinchGestureRecognizer?.isEnabled = isLarge
    }

    private func load() {
        (isLoaded, hasBegun, expects, began) = (false, false, (true, false), .now)
        (frame, worn) = (nil, nil)
        web.load(URLRequest(url: address))
        waits?.cancel()
        waits = Task { [weak self] in
            try? await Task.sleep(for: Self.patience)
            guard !Task.isCancelled, let self, !hasBegun else { return }
            ended()
        }
    }

    /// It is loaded once more; where it ends again soon after that it stays so.
    private func ended() {
        guard !hasGone else { return }
        // Away the system ends it, and that is heard only once the app is back.
        guard UIApplication.shared.applicationState == .active, web.window != nil else { return tells(.gone) }
        if isSecond, began.duration(to: .now) < .seconds(60) { return tells(.stopped) }
        isSecond = true
        web.alpha = 0
        address = Self.place()
        load()
    }

    /// Each has a place of its own, so that what one could keep is no other's.
    private static func place() -> URL {
        URL(string: "\(VisualRules.scheme)://\(UUID().uuidString.lowercased())/page") ?? URL(filePath: "/")
    }

    /// There is something to see of it.
    private func begins() {
        waits?.cancel()
        guard !hasBegun else { return }
        hasBegun = true
        guard web.superview != nil, !UIAccessibility.isReduceMotionEnabled else { return web.alpha = 1 }
        UIView.animate(withDuration: 0.12) { [web] in web.alpha = 1 }
    }

    /// The document of the view, with the page in it as it looks now.
    fileprivate func document() -> Data {
        worn = look
        return VisualRules.around(
            look.applied(to: drawn.html, large: isLarge), style: look.style(large: isLarge), net: !drawn.sealed,
            isLarge: isLarge, runs: drawn.runs)
    }

    /// In other colours, or with larger letters: nothing of it is loaded anew.
    func wear(_ look: VisualLook) {
        guard look != self.look else { return }
        self.look = look
        web.overrideUserInterfaceStyle = look.isDark ? .dark : .light
        if web.pageZoom != look.zoom { web.pageZoom = look.zoom }
        dress()
    }

    /// The colours that it has now, in its frame and around that.
    private func dress() {
        guard let frame, worn != look else { return }
        worn = look
        for one in [nil, frame] {
            web.callAsyncJavaScript(
                """
                let style = document.getElementById("moonship-theme");
                if (!style) { style = document.createElement("style"); style.id = "moonship-theme"; document.head?.prepend(style) }
                style.textContent = css;
                """, arguments: ["css": look.style(large: isLarge)], in: one, in: VisualRules.world)
        }
    }

    /// How it looks now; none where that cannot be had.
    func picture() async -> UIImage? {
        guard hasBegun, !hasGone, web.bounds.width > 0, web.window != nil, web.alpha > 0 else { return nil }
        let settings = WKSnapshotConfiguration()
        settings.afterScreenUpdates = false
        return try? await web.takeSnapshot(configuration: settings)
    }

    /// All of it, also what is out of sight of it now, up to where a picture is more than memory bears.
    func whole() async -> UIImage? {
        guard hasBegun, !hasGone, let place = web.superview else { return nil }
        let scroll = web.scrollView, frame = web.frame, at = scroll.contentOffset, zoom = scroll.zoomScale
        let size = CGSize(width: frame.width, height: min(high, 8000))
        guard size.height > frame.height else { return await picture() }
        // It is laid out as high as it is for as long as that takes, over its place, which hides the rest.
        scroll.zoomScale = scroll.minimumZoomScale
        scroll.contentOffset = .zero
        let mask = web.autoresizingMask
        web.autoresizingMask = []
        web.frame.size = size
        place.layoutIfNeeded()
        let settings = WKSnapshotConfiguration()
        settings.afterScreenUpdates = true
        let picture = try? await web.takeSnapshot(configuration: settings)
        web.frame = place.bounds
        web.autoresizingMask = mask
        scroll.zoomScale = zoom
        scroll.contentOffset = at
        return picture
    }

    func close() {
        hasGone = true
        waits?.cancel()
        web.stopLoading()
        web.navigationDelegate = nil
        web.uiDelegate = nil
        web.scrollView.delegate = nil
        web.configuration.userContentController.removeAllScriptMessageHandlers()
        web.configuration.userContentController.removeAllUserScripts()
        web.removeFromSuperview()
    }

    fileprivate func heard(_ said: [String: Any], in frame: WKFrameInfo) {
        guard !hasGone else { return }
        // Loaded once more, it stands in another frame than before.
        self.frame = frame
        dress()
        if let high = said["high"] as? Double, high.isFinite {
            begins()
            self.high = high * look.zoom
            tells(.high(self.high))
        }
        if said["begun"] as? Bool == true { begins() }
        if said["used"] as? Bool == true { tells(.used) }
        if said["loaded"] as? Bool == true {
            isLoaded = true
            tells(.loaded)
        }
        if let link = said["link"] as? String { leads(link) }
    }

    /// A link that was pressed goes where one in an answer does, at most one in a second.
    private func leads(_ link: String) {
        guard link.utf8.count <= 2048, let page = WebAddress(link)?.url else { return }
        let now = ContinuousClock.now
        guard pressed.map({ $0.duration(to: now) >= .seconds(1) }) ?? true else { return }
        pressed = now
        tells(.link(page))
    }

    /// Gives the view its page, and hears what our own script tells: held by the view, which this one holds.
    private final class Ear: NSObject, WKURLSchemeHandler, WKScriptMessageHandler {
        weak var owner: VisualWeb?

        func webView(_ web: WKWebView, start task: any WKURLSchemeTask) {
            guard let owner, let url = task.request.url, url == owner.address, task.request.httpMethod == "GET",
                let head = HTTPURLResponse(
                    url: url, statusCode: 200, httpVersion: "HTTP/1.1",
                    headerFields: [
                        "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store",
                        // Our document has no origin either: what got out of its frame would be nobody too.
                        "Content-Security-Policy": "sandbox allow-scripts",
                        "Referrer-Policy": "no-referrer", "X-Content-Type-Options": "nosniff",
                    ])
            else { return task.didFailWithError(URLError(.unsupportedURL)) }
            task.didReceive(head)
            task.didReceive(owner.document())
            task.didFinish()
        }

        func webView(_ web: WKWebView, stop task: any WKURLSchemeTask) {}

        func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
            guard !message.frameInfo.isMainFrame, let said = message.body as? [String: Any] else { return }
            owner?.heard(said, in: message.frameInfo)
        }
    }
}

extension VisualWeb: WKNavigationDelegate, WKUIDelegate, UIScrollViewDelegate {
    /// It goes nowhere: only our document is let through and the page in its frame, each once, and after that
    /// a part of the page.
    func webView(
        _ web: WKWebView, decidePolicyFor action: WKNavigationAction, preferences: WKWebpagePreferences
    ) async -> (WKNavigationActionPolicy, WKWebpagePreferences) {
        guard let url = action.request.url, !action.shouldPerformDownload else { return (.cancel, preferences) }
        // Without a script of its own only a person presses a link in it.
        if !drawn.runs, action.navigationType == .linkActivated { leads(url.absoluteString) }
        guard let frame = action.targetFrame else { return (.cancel, preferences) }
        if frame.isMainFrame {
            guard expects.document, url == address, action.navigationType == .other else { return (.cancel, preferences) }
            expects = (false, true)
            return (.allow, preferences)
        }
        if url.absoluteString == Self.inside, expects.page {
            expects.page = false
            return (.allow, preferences)
        }
        return (hasBegun && url.absoluteString.hasPrefix(Self.inside + "#") ? .allow : .cancel, preferences)
    }

    func webView(_ web: WKWebView, decidePolicyFor response: WKNavigationResponse) async -> WKNavigationResponsePolicy {
        response.response.url == (response.isForMainFrame ? address : URL(string: Self.inside)) ? .allow : .cancel
    }

    func webView(
        _ web: WKWebView, respondTo challenge: URLAuthenticationChallenge
    ) async -> (URLSession.AuthChallengeDisposition, URLCredential?) {
        let asks = challenge.protectionSpace.authenticationMethod
        return (asks == NSURLAuthenticationMethodServerTrust ? .performDefaultHandling : .cancelAuthenticationChallenge, nil)
    }

    func webView(_ web: WKWebView, didFinish navigation: WKNavigation?) { settles() }

    func webViewWebContentProcessDidTerminate(_ web: WKWebView) { ended() }

    func webView(
        _ web: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
        windowFeatures: WKWindowFeatures
    ) -> WKWebView? { nil }

    func webView(
        _ web: WKWebView, decideMediaCapturePermissionsFor origin: WKSecurityOrigin, initiatedBy frame: WKFrameInfo,
        type: WKMediaCaptureType
    ) async -> WKPermissionDecision { .deny }

    func webView(
        _ web: WKWebView, requestDeviceOrientationAndMotionPermissionFor origin: WKSecurityOrigin,
        initiatedByFrame frame: WKFrameInfo, decisionHandler: @escaping @MainActor (WKPermissionDecision) -> Void
    ) { decisionHandler(.deny) }

    func webView(
        _ web: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters, initiatedByFrame frame: WKFrameInfo
    ) async -> [URL]? { nil }

    func webView(
        _ web: WKWebView, contextMenuConfigurationFor element: WKContextMenuElementInfo
    ) async -> UIContextMenuConfiguration? { nil }

    /// In an answer the view does not move, also where a field in the page takes the keyboard.
    func scrollViewDidScroll(_ scroll: UIScrollView) {
        if !isLarge, scroll.contentOffset != .zero { scroll.contentOffset = .zero }
    }
}
