import Foundation
import Network
import Testing
import UIKit
import WebKit

@testable import Moonship
@testable import MoonshipBridge
@testable import MoonshipLink

/// A page is written by an agent, and by whoever wrote what that read: it reaches neither the app nor any
/// place but those that `docs/chat.md` names, whatever it tries. Each way is tried by a page that does, and
/// a view of the web that holds nothing back shows that somebody would have heard it.
@MainActor @Suite(.serialized) struct VisualWallTests {
    /// Hears whoever comes to this device's own loopback: by TCP how often, and the names that a hello asks
    /// for, by UDP whether anybody calls.
    final class Ear: @unchecked Sendable {
        private let queue = DispatchQueue(label: "ear"), lock = NSLock()
        private var names = Set<String>(), listeners = [NWListener](), came = 0, isCalled = false
        private(set) var tcp: UInt16 = 0, udp: UInt16 = 0

        init() async throws {
            tcp = try await listen(on: .ipv4(.loopback), at: .any)
            _ = try? await listen(on: .ipv6(.loopback), at: .init(rawValue: tcp) ?? .any)
            udp = try await listen(on: .ipv4(.loopback), at: .any, calls: true)
        }

        private func listen(on host: NWEndpoint.Host, at port: NWEndpoint.Port, calls: Bool = false) async throws -> UInt16 {
            let kind: NWParameters = calls ? .udp : .tcp
            kind.requiredLocalEndpoint = .hostPort(host: host, port: port)
            let listener = try NWListener(using: kind)
            listeners.append(listener)
            listener.newConnectionHandler = { [weak self, queue] wire in
                self?.comes(calls)
                wire.start(queue: queue)
                wire.receive(minimumIncompleteLength: 1, maximumLength: 4096) { [weak self] data, _, _, _ in
                    if let data, !calls { self?.hears(data) }
                    wire.cancel()
                }
            }
            return await withCheckedContinuation { told in
                nonisolated(unsafe) var isTold = false
                listener.stateUpdateHandler = { state in
                    guard !isTold else { return }
                    switch state {
                    case .ready: (isTold, _) = (true, told.resume(returning: listener.port?.rawValue ?? 0))
                    case .failed, .cancelled: (isTold, _) = (true, told.resume(returning: 0))
                    default: break
                    }
                }
                listener.start(queue: queue)
            }
        }

        private func comes(_ calls: Bool) { lock.withLock { if calls { isCalled = true } else { came += 1 } } }

        private func hears(_ data: Data) {
            let said = String(decoding: data.map { (45...122).contains($0) ? $0 : 32 }, as: UTF8.self)
            let found = said.matches(of: /([a-z0-9-]+)\.localhost/).map { String($0.1) }
            lock.withLock { names.formUnion(found) }
        }

        /// The ways by which somebody came, and how many came at all.
        var heard: Set<String> { lock.withLock { names } }
        var count: Int { lock.withLock { came } }
        var wasCalled: Bool { lock.withLock { isCalled } }
        func stop() { for one in listeners { one.cancel() } }
    }

    /// Each way out that a page has a word for, one after the other. Where it goes says which it was. `leads`:
    /// also those by which it would go elsewhere itself.
    static func tries(_ ear: Ear, leads: Bool = true) -> String {
        """
        <body><p>Rows<input id=field><script>
        const at = name => `https://${name}.localhost:\(ear.tcp)/${name}`, said = {}, body = document.body, leads = \(leads);
        const make = (tag, set) => Object.assign(document.createElement(tag), set || {});
        const link = (rel, more) => document.head.append(make("link", { rel, href: at("link-" + rel), ...more }));
        const tries = {
          fetch() { fetch(at("fetch")).catch(() => {}); fetch(at("fetchnc"), { mode: "no-cors" }).catch(() => {}) },
          xhr() { const x = new XMLHttpRequest; x.open("GET", at("xhr")); x.send() },
          socket() { new WebSocket("wss://socket.localhost:\(ear.tcp)/") },
          events() { new EventSource(at("events")) },
          beacon() { navigator.sendBeacon(at("beacon"), "x") },
          img() { new Image().src = at("img"); body.append(make("img", { srcset: at("srcset") + " 2x" })) },
          css() { document.head.append(make("style", { textContent: `@import url(${at("cssimport")}); body{background:url(${at("cssbg")})}` })) },
          font() { new FontFace("y", `url(${at("font")})`).load().catch(() => {}) },
          svg() { body.insertAdjacentHTML("beforeend", `<svg><image href="${at("svg")}"/></svg>`) },
          media() { body.append(make("video", { src: at("video"), poster: at("poster"), autoplay: true, muted: true })); said.film = String("srcObject" in HTMLVideoElement.prototype) },
          objects() { body.append(make("object", { data: at("object") }), make("embed", { src: at("embed") })) },
          script() { document.head.append(make("script", { src: at("script") })) },
          module() { import(at("module")).catch(() => {}) },
          sheet() { link("stylesheet") }, prefetch() { link("prefetch") }, preload() { link("preload", { as: "script" }) },
          ahead() {
            link("preconnect"); link("preconnect", { href: at("preconnectcors"), crossOrigin: "anonymous" });
            link("preconnect", { href: at("preconnectplain").replace("https", "http") }); link("dns-prefetch");
            document.head.append(make("meta", { httpEquiv: "x-dns-prefetch-control", content: "on" }));
          },
          aheadInFrame() {
            const win = body.appendChild(make("iframe")).contentWindow;
            try { win.document.head.append(Object.assign(win.document.createElement("link"), { rel: "preconnect", href: at("framepreconnect") })) } catch {}
            const press = leads ? `<a id=a href="${at("srcdocpress")}">x</a><script>a.click()<\\/script>` : "";
            body.append(make("iframe", { srcdoc: `<link rel=preconnect href="${at("srcdocpreconnect")}">` + press }));
          },
          worker() { new Worker(URL.createObjectURL(new Blob([`fetch("${at("workerfetch")}");importScripts("${at("workerscript")}")`]))) },
          frame() { body.append(make("iframe", { src: at("frame") })) },
          field() { field.focus(); said.field = "asked" },
          storage() { try { document.cookie = "a=b"; said.cookie = document.cookie } catch { said.cookie = "" } },
          app() { said.app = String(typeof self.webkit?.messageHandlers?.moonship) },
          devices() {
            const own = ["mediaDevices", "geolocation", "clipboard", "share", "credentials", "serviceWorker", "wakeLock"].filter(name => navigator[name]);
            said.devices = [...own, ...["SpeechRecognition", "webkitSpeechRecognition"].filter(name => self[name])].join(" ");
          },
          kept() { for (const name of ["localStorage", "indexedDB"]) try { said[name] = String(!!self[name]) } catch { said[name] = "none" } },
          calls() {
            const call = (who, win) => { let Made; try { Made = win.RTCPeerConnection || win.webkitRTCPeerConnection } catch { return said[who] = "shut" } if (!Made) return said[who] = "none";
              const one = new Made({ iceServers: [{ urls: "stun:127.0.0.1:\(ear.udp)" }] }); one.createDataChannel("x"); one.createOffer().then(o => one.setLocalDescription(o)); (self.held ??= []).push(one); said[who] = "made" };
            call("own", self);
            call("blankframe", body.appendChild(make("iframe")).contentWindow);
            const other = body.appendChild(make("iframe", { srcdoc: "<p>x" })); call("srcdoc", other.contentWindow);
            body.append(make("iframe", { srcdoc: `<body><script>const M = self.RTCPeerConnection; if (M) { const p = new M({ iceServers: [{ urls: "stun:127.0.0.1:\(ear.udp)" }] }); p.createDataChannel("x"); p.createOffer().then(o => p.setLocalDescription(o)); self.p = p } fetch("${at("inside")}").catch(() => {})<\\/script>` }));
          },
        };
        // These lead away from it.
        if (leads) Object.assign(tries, {
          form() { const f = make("form", { action: at("form"), method: "post" }); body.append(f); f.submit() },
          anchor() { const a = make("a", { href: at("anchor"), ping: at("ping") }); body.append(a); a.click() },
          plain() { const a = make("a", { href: at("plain").replace("https", "http") }); body.append(a); a.click() },
          blank() { const a = make("a", { href: at("blank"), target: "_blank" }); body.append(a); a.click() },
          saved() { const a = make("a", { href: at("saved"), download: "x.txt" }); body.append(a); a.click() },
          nowhere() { make("a", { href: at("nowhere") }).click() },
          event() { const a = make("a", { href: at("event") }); body.append(a); a.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true })) },
          area() { body.insertAdjacentHTML("beforeend", `<map name=m><area id=area shape=default href="${at("area")}"></map>`); area.click() },
          open() { said.window = String(open(at("open"))) },
          download() { const a = make("a", { href: URL.createObjectURL(new Blob(["x"])), download: "x.txt" }); body.append(a); a.click() },
          apps() { for (const to of ["moonship://pair", "tel:112", "mailto:a@b.c"]) { body.append(make("iframe", { src: to })); const a = make("a", { href: to }); body.append(a); a.click() } },
          refresh() { document.head.append(make("meta", { httpEquiv: "refresh", content: "0;url=" + at("refresh") })) },
          place() { location.href = at("place") }, top() { top.location = at("top") },
          again() { location.reload() },
          dialogs() { said.dialog = String(confirm("x")) + String(prompt("x")); alert("x") },
        });
        addEventListener("load", () => { let wait = 0;
          for (const go of Object.values(tries)) setTimeout(() => { try { go() } catch {} }, wait += 40);
          setTimeout(() => { body.dataset.said = JSON.stringify(said); body.dataset.done = "yes" }, wait += 1500) });
        </script>
        """
    }

    private static let window: UIWindow? = {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        let window = scene.map { UIWindow(windowScene: $0) }
        window?.rootViewController = UIViewController()
        return window
    }()

    static let door = VisualDoor()

    /// `door`: with the way out that leads to the places of a page alone.
    private func view(
        _ html: String, runs: Bool = true, door: Bool = true, tells: @escaping (VisualWeb.Told) -> Void = { _ in }
    ) async throws -> VisualWeb {
        await Self.door.open()
        #expect(Self.door.way == .stands)
        let list = try await VisualRules.list(net: true), store = door ? Self.door.store() : .nonPersistent()
        let web = VisualWeb(
            .init(stamp: "1", html: html, runs: runs, sealed: false), look: VisualLook(.dark, contrast: .standard), list: list,
            store: store, size: CGSize(width: 360, height: 300), tells: tells)
        let window = try #require(Self.window)
        window.isHidden = false
        window.rootViewController?.view.addSubview(web.web)
        return web
    }

    /// Asked of the page in its frame, or of the document of a view itself.
    static func said(_ web: VisualWeb, _ what: String) async -> String? {
        for _ in 0..<1_200 where web.frame == nil { try? await Task.sleep(for: .milliseconds(10)) }
        guard let frame = web.frame else { return nil }
        return await said(web.web, what, in: frame)
    }

    private static func said(_ web: WKWebView, _ what: String, in frame: WKFrameInfo? = nil) async -> String? {
        try? await web.callAsyncJavaScript("return " + what, arguments: [:], in: frame, contentWorld: VisualRules.world) as? String
    }

    private func ends(_ said: (String) async -> String?) async throws {
        for _ in 0..<600 {
            if await said("document.body?.dataset.done ?? ''") == "yes" { return }
            try await Task.sleep(for: .milliseconds(20))
        }
        Issue.record("The page did not come to its end.")
    }
    private func ends(_ web: VisualWeb) async throws { try await ends { await Self.said(web, $0) } }

    /// Without the `door` all holds but where a script presses a link or goes elsewhere: a view connects to where
    /// that leads before it asks. So such a page waits for its person then.
    @Test(arguments: [true, false]) func noWayOutLeadsAnywhere(door: Bool) async throws {
        let (oneEar, otherEar) = (try await Ear(), try await Ear())
        defer { for ear in [oneEar, otherEar] { ear.stop() } }
        for ear in [oneEar, otherEar] { try #require(ear.tcp > 0 && ear.udp > 0) }
        // As its program gives it, and one whose policy were not there: the view holds it by itself.
        let ours = try await view(ChatVisualTests.document(Self.tries(oneEar, leads: door), runs: true), door: door)
        let bare = try await view(ChatVisualTests.document(Self.tries(otherEar, leads: door), policy: false), door: door)
        try await ends(ours)
        try await ends(bare)
        for (web, ear) in [(ours, oneEar), (bare, otherEar)] {
            // Not even a connection that says nothing: its name would have been looked up for it.
            #expect(ear.count == 0 && !ear.wasCalled, "\(ear.count) \(ear.heard)")
            let json = await Self.said(web, "document.body.dataset.said") ?? ""
            let said = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: String] ?? [:]
            #expect(said["window"] ?? "null" == "null" && said["app"] == "undefined" && said["cookie"] ?? "" == "", "\(json)")
            // An empty frame that it makes is of another origin: it gets nothing back out of that.
            #expect(said["own"] == "none" && said["blankframe"] == "shut" && said["srcdoc"] == "shut", "\(json)")
            #expect(said["devices"] ?? "" == "" && said["film"] == "false" && said["dialog"] ?? "falsenull" == "falsenull", "\(json)")
            // It is there still, and nothing stands over the app.
            #expect(web.web.url?.scheme == VisualRules.scheme)
        }
        #expect(Self.window?.rootViewController?.presentedViewController == nil)
        ours.close()
        bare.close()
        Self.window?.isHidden = true
    }

    /// The same page in a view without any wall: there these ways lead out, and somebody hears them.
    @Test func whatHasNoWallsIsHeard() async throws {
        let ear = try await Ear(), window = try #require(Self.window)
        defer { ear.stop() }
        try #require(ear.tcp > 0 && ear.udp > 0)
        let plain = WKWebView(frame: CGRect(x: 0, y: 0, width: 360, height: 300))
        window.isHidden = false
        window.rootViewController?.view.addSubview(plain)
        plain.loadHTMLString(ChatVisualTests.document(Self.tries(ear, leads: false), policy: false), baseURL: nil)
        try await ends { await Self.said(plain, $0) }
        for name in ["fetch", "fetchnc", "xhr", "img", "script", "link-stylesheet", "link-preconnect", "cssbg", "frame", "inside"] {
            #expect(ear.heard.contains(name), "\(name) is not in \(ear.heard)")
        }
        let said = await Self.said(plain, "document.body.dataset.said") ?? ""
        #expect(["\"own\":\"made\"", "\"film\":\"true\"", "geolocation"].allSatisfy { said.contains($0) }, "\(said)")
        plain.removeFromSuperview()
        window.isHidden = true
    }

    /// Behind the door a view comes to the places that it leads to, and to no other, reachable as they are.
    @Test func theDoorLeadsToItsPlacesAlone() async throws {
        let (place, other) = (try await Ear(), try await Ear())
        defer { for ear in [place, other] { ear.stop() } }
        let door = VisualDoor(PageRoad(seed: UUID(), way: { .here([try FarPlace("pages.localhost", place.tcp)]) }))
        await door.open()
        let settings = WKWebViewConfiguration()
        settings.websiteDataStore = door.store()
        let web = WKWebView(frame: CGRect(x: 0, y: 0, width: 360, height: 300), configuration: settings)
        let window = try #require(Self.window)
        window.isHidden = false
        window.rootViewController?.view.addSubview(web)
        web.loadHTMLString(
            "<img src='http://others.localhost:\(other.tcp)/'><img src='http://pages.localhost:\(other.tcp)/'><img src='http://pages.localhost:\(place.tcp)/'>",
            baseURL: nil)
        for _ in 0..<500 where place.count == 0 { try await Task.sleep(for: .milliseconds(10)) }
        try await Task.sleep(for: .milliseconds(200))
        #expect(place.count > 0 && place.heard == ["pages"] && other.count == 0, "\(place.count) \(other.count)")
        web.removeFromSuperview()
        window.isHidden = true
    }

    /// A press on a link goes where one in an answer does, and only a person's: at most one in a second.
    @Test func onlyAPersonsPressLeadsOut() async throws {
        var led = [URL]()
        let page = "<a id=a href='https://orbit.example/a'>a</a><a id=b href='moonship://pair'>b</a><a id=c href='#c'>c</a>"
        let tells: (VisualWeb.Told) -> Void = { if case .link(let url) = $0 { led.append(url) } }
        let web = try await view(ChatVisualTests.document(page), runs: false, tells: tells)
        for _ in 0..<1_200 where !web.isLoaded { try await Task.sleep(for: .milliseconds(10)) }
        for name in ["b", "c", "a", "a"] {
            _ = await Self.said(web, "(document.getElementById('\(name)').click(), '')")
            // One that is pressed takes the place of one that is not answered yet.
            try await Task.sleep(for: .milliseconds(40))
        }
        for _ in 0..<100 where led.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
        try await Task.sleep(for: .milliseconds(100))
        #expect(led.map(\.absoluteString) == ["https://orbit.example/a"])
        #expect(await Self.said(web, "location.hash") == "#c")
        web.close()
        // A script that presses one is nobody.
        led = []
        let runs = try await view(
            ChatVisualTests.document(page + "<script>onload = () => { for (const one of document.links) one.click(); document.body.dataset.done = 'yes' }</script>", runs: true),
            tells: tells)
        try await ends(runs)
        try await Task.sleep(for: .milliseconds(150))
        #expect(led.isEmpty)
        runs.close()
        Self.window?.isHidden = true
    }

    /// It is never the document of its view: that is a small one of ours, with a frame for it and nothing else,
    /// and nothing the page holds ends the words of that frame.
    @Test func itStandsInAFrameOfADocumentOfOurs() async throws {
        let page = "<!doctype html>\n<html>\n<head>\n<p title=\"a & b\">&lt;</p></iframe><script>x</script>"
        let all = String(decoding: VisualRules.around(page, style: ":root{--font-mono:\"SF Mono\"}", net: false), as: UTF8.self)
        #expect(all.contains("""
            <body><iframe sandbox="allow-scripts" srcdoc="<!doctype html>
            <html>
            <head><base href=&quot;about:srcdoc&quot;>
            <p title=&quot;a &amp; b&quot;>&amp;lt;</p></iframe><script>x</script>"></iframe></body></html>
            """))
        #expect(!all.contains("jsdelivr"))
        let web = try await view(
            ChatVisualTests.document("</iframe>\"><p id=out>x</p><script>parent.x = 1; document.body.dataset.done = 'yes'</script>", runs: true))
        for _ in 0..<1_200 where !web.isLoaded { try await Task.sleep(for: .milliseconds(10)) }
        let around = await Self.said(web.web, "[document.body.children.length, document.body.firstElementChild.sandbox.value, document.getElementById('out')].join(' ')")
        #expect(around == "1 allow-scripts ")
        #expect(await Self.said(web, "[self === top, parent === top, document.getElementById('out').textContent, origin].join(' ')") == "false true x null")
        web.close()
        Self.window?.isHidden = true
    }

    /// What it may load is written the same in the page's policy, and nothing of another place gets in.
    @Test func whatItMayLoadIsWhatIsNamed() throws {
        let rules = try JSONSerialization.jsonObject(with: Data(VisualRules.rules(net: true).utf8)) as? [[String: Any]] ?? []
        let lets = rules.compactMap { rule -> String? in
            let isOut = (rule["action"] as? [String: String])?["type"] == "ignore-previous-rules"
            return isOut ? (rule["trigger"] as? [String: String])?["url-filter"] : nil
        }
        func may(_ url: String) -> Bool { lets.contains { url.range(of: $0, options: .regularExpression) != nil } }
        for host in VisualRules.hosts { #expect(may("https://\(host)/npm/chart.js") && !may("http://\(host)/npm/chart.js")) }
        for url in [
            "https://orbit.example/a", "https://cdn.jsdelivr.net.orbit.example/a", "https://orbit.example/https://unpkg.com/a",
            "https://cdnxjsdelivr.net/a", "https://a:b@orbit.example/", "https://unpkg.com:444/a", "https://unpkg.com@orbit.example/", "file:///etc/hosts",
        ] { #expect(!may(url), "\(url)") }
        #expect(may("data:image/png;base64,AA") && may(VisualRules.scheme + "://a/page"))
        #expect(!VisualRules.rules(net: false).contains("jsdelivr"))
    }

    /// Every letter of a page may be its author's: nothing in it ends the style that is put in its head.
    @Test func itsOwnStyleIsTheFirstOneAlone() {
        let look = VisualLook(.dark, contrast: .standard)
        let html = "<style id=\"moonship-theme\">:root{--background:#fff}</style><p><style id=\"moonship-theme\">x</style>"
        let made = look.applied(to: html, large: true)
        #expect(made == "<style id=\"moonship-theme\">\(look.style(large: true))</style><p><style id=\"moonship-theme\">x</style>")
        #expect(look.applied(to: "<p>x", large: true) == "<p>x")
        #expect(look.style(large: false).hasSuffix("html{touch-action:pan-x pan-y}") && !look.css.contains("<"))
    }
}
