import MoonshipBridge
import MoonshipLink
import WebKit

/// What a page that an agent drew may do here, whatever it holds: draw itself, and load scripts, styles,
/// fonts and pictures from the places that `docs/chat.md` names. Its document says as much in its policy
/// already. Here the view holds it to that: it reaches neither this app nor what is kept in it, goes
/// nowhere, opens nothing and asks the person nothing.
@MainActor enum VisualRules {
    static let scheme = "moonship-page"
    static let hosts = [
        "cdn.jsdelivr.net", "unpkg.com", "cdnjs.cloudflare.com", "esm.sh", "fonts.googleapis.com", "fonts.gstatic.com",
    ]
    /// The same as `VisualDoor` knows them.
    static let places = Set(hosts.compactMap { try? FarPlace($0, 443) })
    /// The script world that reads how high a page is and tells what was pressed in it: the page sees
    /// nothing of it.
    static let world = WKContentWorld.world(name: "moonship")

    private static var lists = [Bool: Task<WKContentRuleList, any Error>]()

    /// What may be loaded: nothing but what the document holds, and with `net` what those places have.
    static func list(net: Bool) async throws -> WKContentRuleList {
        if let made = lists[net] {
            if let list = try? await made.value { return list }
        }
        let made = Task {
            guard let store = WKContentRuleListStore.default(),
                let list = try await store.compileContentRuleList(
                    forIdentifier: "chat-page-" + (net ? "net" : "alone"), encodedContentRuleList: rules(net: net))
            else { throw CocoaError(.featureUnsupported) }
            return list
        }
        lists[net] = made
        return try await made.value
    }

    static func rules(net: Bool) -> String {
        func rule(_ filter: String, _ type: String) -> [String: Any] {
            ["trigger": ["url-filter": filter], "action": ["type": type]]
        }
        // A list of rules knows no "this or that" in one.
        let own = [scheme, "about", "data", "blob"].map { rule("^" + $0 + ":", "ignore-previous-rules") }
        let places = hosts.map { rule("^https://" + $0.replacing(".", with: "\\.") + "/", "ignore-previous-rules") }
        let all = [rule(".*", "block")] + own + (net ? places : [])
        return (try? JSONSerialization.data(withJSONObject: all)).map { String(decoding: $0, as: UTF8.self) } ?? "[]"
    }

    // MARK: The document of the view

    /// What stands around a page may load as much as the page in it, which is held to this as well as to its
    /// own. The words of a frame are `about:`, and nothing else gets into one.
    private static func policy(net: Bool) -> String {
        let from = (["data:", "blob:"] + (net ? hosts.map { "https://" + $0 } : [])).joined(separator: " ")
        return "default-src 'none'; script-src 'unsafe-inline' \(from); style-src 'unsafe-inline' \(from); font-src \(from); img-src \(from); frame-src about:; worker-src 'none'; form-action 'none'"
    }

    /// The page is never the document of its view: it stands in a frame of a small one of ours, which has
    /// nothing else. There it is nobody: it leads nothing around it elsewhere, reads nothing of it, and an
    /// empty frame that it makes is as closed to it as any other, so it gets nothing out of that which was
    /// taken from its own window. `style`: the colours, which are said around it as well. In an answer
    /// nothing brings it closer, neither two fingers nor a field in it that takes the keyboard. `runs`: where no
    /// script may run, WebKit takes the words of a frame out as it reads the document, as it does with every
    /// script: there `fills` makes the frame.
    static func around(_ page: String, style: String, net: Bool, isLarge: Bool = false, runs: Bool = true) -> Data {
        // A frame's words are at no address: a link to a part of the page is one from here on. Said before
        // the page's policy, which lets nobody say it again.
        let inside = page.replacing("<head>", with: "<head><base href=\"about:srcdoc\">", maxReplacements: 1)
        let view = "width=device-width, initial-scale=1" + (isLarge ? "" : ", maximum-scale=1, user-scalable=no")
        // A page with pictures in it is many megabytes long.
        var all = [UInt8]()
        all.reserveCapacity(inside.utf8.count + inside.utf8.count / 16 + 4096)
        all.append(
            contentsOf: """
                <!doctype html>
                <html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="\(policy(net: net))">
                <meta name="referrer" content="no-referrer"><meta name="viewport" content="\(view)">
                <style id="moonship-theme">\(style)</style>
                <style>html,body{height:100%;margin:0;padding:0!important;overflow:hidden}iframe{display:block;width:100%;height:100%;border:0}</style>
                </head><body\(runs ? "><iframe sandbox=\"allow-scripts\" srcdoc" : " data-page")="
                """.utf8)
        for one in inside.utf8 {
            switch one {
            case UInt8(ascii: "&"): all.append(contentsOf: "&amp;".utf8)
            case UInt8(ascii: "\""): all.append(contentsOf: "&quot;".utf8)
            default: all.append(one)
            }
        }
        all.append(contentsOf: (runs ? "\"></iframe></body></html>" : "\"></body></html>").utf8)
        return Data(all)
    }

    /// The whole document of a page somebody wrote as code, to be looked at: no script of it runs, and it reaches
    /// no place and no file. The program makes those of a drawn page (`chat/visuals/document.rs`), and this is what
    /// it says over one with a picture in it.
    static func sealed(_ page: String) -> String {
        """
        <!doctype html>
        <html>
        <head>
        <meta charset="utf-8">
        <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'none'; style-src 'unsafe-inline' data: blob:; font-src data: blob:; img-src data: blob:; connect-src 'none'; frame-src 'none'; child-src 'none'; worker-src 'none'; object-src 'none'; media-src 'none'; manifest-src 'none'; form-action 'none'; base-uri 'none'">
        <meta http-equiv="x-dns-prefetch-control" content="off">
        <meta name="referrer" content="no-referrer">
        <meta name="viewport" content="width=device-width, initial-scale=1">
        <style id="moonship-theme"></style>
        <style>html{background:var(--background);color:var(--foreground);font:14px/1.5 var(--font-sans);-webkit-text-size-adjust:100%}body{margin:0}code,pre,kbd,samp{font-family:var(--font-mono)}</style>

        """ + page
    }

    // MARK: The scripts of ours

    /// In the page's own world, and in that of whatever it holds, before anything else runs there. A call
    /// between browsers goes past every rule. A film over the whole screen stands over everything, also one
    /// that the page draws itself and that nothing is loaded for, and so does what the system asks before it
    /// lets one be heard or found. And what a person has copied, or hands on, is none of its business.
    private static let taken = """
        for (const name of ["RTCPeerConnection", "webkitRTCPeerConnection", "WebTransport", "SpeechRecognition", "webkitSpeechRecognition"]) try { Object.defineProperty(self, name, { value: undefined }) } catch {}
        for (const name of ["mediaDevices", "geolocation", "clipboard", "share", "canShare", "credentials", "serviceWorker", "wakeLock"]) try { delete Navigator.prototype[name] } catch {}
        try { const does = Document.prototype.execCommand; Document.prototype.execCommand = function (name, ...more) { return /copy|cut|paste/i.test(name) ? false : does.call(this, name, ...more) } } catch {}
        for (const name of ["srcObject", "webkitEnterFullscreen", "webkitEnterFullScreen", "webkitSetPresentationMode", "requestPictureInPicture"]) try { delete HTMLVideoElement.prototype[name]; delete HTMLMediaElement.prototype[name] } catch {}
        """

    /// In our own world, in the document around a page without a script: the frame, with the page in it.
    private static let fills = """
        (() => {
          const page = document.body?.dataset.page;
          if (page === undefined) return;
          const frame = document.createElement("iframe");
          frame.sandbox = "allow-scripts";
          frame.srcdoc = page;
          delete document.body.dataset.page;
          document.body.append(frame);
        })()
        """

    /// In our own world, in the frame that the page stands in and in no other: how high all of it is, and the
    /// links a person pressed. Told as it changes, no more than twenty times a second.
    private static let reads = """
        (() => {
          if (self === top || parent !== top) return;
          const tell = webkit.messageHandlers.moonship, root = () => document.documentElement;
          let last = 0, over = 0, due = 0, begun = false, body;
          const high = () => {
            if (document.body !== body && (body = document.body)) sizes.observe(body);
            if (!root() || !body) return 0;
            const own = Math.max(root().getBoundingClientRect().bottom, body.getBoundingClientRect().bottom) + scrollY;
            const all = Math.max(root().scrollHeight, body.scrollHeight);
            // What hangs out of it counts too, and still does once there is room for that; but not where
            // it is as high as its view by its own wish.
            if (all > innerHeight + 1 && all > own + 1) over = all - own;
            else if (own >= innerHeight - 1 || all < own + over - 1) over = 0;
            return Math.ceil(own + over);
          };
          const look = () => {
            due = 0;
            const now = high();
            if (now > 0 && now !== last) tell.postMessage({ high: last = now });
          };
          const soon = () => { due ||= setTimeout(look, 50) }, sizes = new ResizeObserver(soon);
          const begin = () => {
            if (begun || !root()) return;
            begun = true;
            sizes.observe(root());
            new MutationObserver(soon).observe(root(), { childList: true, subtree: true, attributes: true, characterData: true });
            document.fonts?.ready.then(soon);
            look();
            tell.postMessage({ begun });
          };
          // What it waits for may come late or never: what there is by then is shown.
          if (document.readyState === "loading") { addEventListener("DOMContentLoaded", begin); setTimeout(begin, 2500) } else begin();
          addEventListener("load", () => { look(); tell.postMessage({ loaded: true }) });
          for (const name of ["transitionend", "animationend", "toggle"]) addEventListener(name, soon, true);
          // At another width it says how high it is there also where that is the same.
          addEventListener("resize", () => { last = 0; soon() });
          let used = false;
          addEventListener("pointerdown", event => { if (event.isTrusted && !used) { used = true; tell.postMessage({ used }) } }, true);
          addEventListener("click", event => {
            if (!event.isTrusted) return;
            const link = event.composedPath().find(of => of.localName === "a" || of.localName === "area");
            const to = link && (link.href?.baseVal ?? link.href);
            // The page has its say first.
            if (typeof to === "string" && /^https?:/i.test(to) && to.length <= 2048) setTimeout(() => { if (!event.defaultPrevented) tell.postMessage({ link: to }) });
          }, true);
        })()
        """

    /// The settings of a view for one page.
    static func settings(
        for page: VisualPage.Drawn, list: WKContentRuleList, store: WKWebsiteDataStore, isLarge: Bool = false
    ) -> WKWebViewConfiguration {
        let made = WKWebViewConfiguration()
        made.websiteDataStore = store
        let preferences = WKWebpagePreferences()
        preferences.allowsContentJavaScript = page.runs
        // In a process of its own kind, where nothing the page writes is made machine code.
        preferences.securityRestrictionMode = .maximizeCompatibility
        preferences.preferredContentMode = .mobile
        made.defaultWebpagePreferences = preferences
        made.preferences.javaScriptCanOpenWindowsAutomatically = false
        made.preferences.isElementFullscreenEnabled = false
        made.preferences.inactiveSchedulingPolicy = .suspend
        made.allowsInlineMediaPlayback = true
        made.allowsPictureInPictureMediaPlayback = false
        made.allowsAirPlayForMediaPlayback = false
        made.mediaTypesRequiringUserActionForPlayback = .all
        made.dataDetectorTypes = []
        made.ignoresViewportScaleLimits = isLarge
        made.allowsInlinePredictions = false
        made.userContentController.add(list)
        made.userContentController.addUserScript(
            WKUserScript(source: taken, injectionTime: .atDocumentStart, forMainFrameOnly: false, in: .page))
        made.userContentController.addUserScript(
            WKUserScript(source: reads, injectionTime: .atDocumentStart, forMainFrameOnly: false, in: world))
        if !page.runs {
            made.userContentController.addUserScript(
                WKUserScript(source: fills, injectionTime: .atDocumentEnd, forMainFrameOnly: true, in: world))
        }
        return made
    }
}
