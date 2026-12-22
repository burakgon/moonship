import Foundation
import MoonshipBridge
import MoonshipLink
import Testing
import UIKit

@testable import Moonship

/// Where the computer's browser goes, and what it asks and keeps on the way.
/// The pages are of names that lead nowhere.
@MainActor @Suite struct BrowserTests {
    /// A browser with a page open at each address, the last one in front;
    /// each has shown something.
    private func browser(_ addresses: String...) -> Browser {
        let browser = Browser()
        for address in addresses {
            browser.visit(address)
            if let page = browser.current { page.webView(page.web, didFinish: nil) }
        }
        return browser
    }

    private func shown(_ browser: Browser) -> [String] { browser.pages.map { Site.written($0.address) } }

    @Test func anAddressOpensBesideThePageInFront() throws {
        let browser = browser("one.invalid")
        let first = try #require(browser.current)
        browser.startWriting()
        #expect(browser.typed == "one.invalid" && browser.untouched)
        browser.write("two.invalid/deep")
        #expect(!browser.untouched)
        browser.visit("two.invalid/deep")
        #expect(shown(browser) == ["one.invalid", "two.invalid/deep"])
        #expect(browser.pages.first === first && !first.stopped)
        #expect(browser.current === browser.pages.last && browser.typed == nil)
    }

    /// The system makes ready for seconds to show the first page there is:
    /// the line that tells of it stands there from the start.
    @Test func aPageTellsFromItsFirstMomentThatItIsOnItsWay() throws {
        let browser = Browser()
        browser.visit("one.invalid")
        let page = try #require(browser.current)
        #expect(page.loading && page.progress > 0 && !page.drawn)
        #expect(Site.written(page.address) == "one.invalid")
        browser.reset()
    }

    @Test func whatIsWrittenStaysUntilItsPageIsThere() throws {
        let browser = Browser()
        browser.startWriting()
        browser.write("file:///etc/hosts")
        browser.visit("file:///etc/hosts")
        #expect(browser.refusal != nil && browser.refusal?.again == nil && browser.typed == "file:///etc/hosts")
        // The next letter takes what was said of the last address away.
        browser.write("5173")
        #expect(browser.refusal == nil)
        browser.visit("5173")
        #expect(browser.pending?.site.port == 5173 && browser.pages.isEmpty)
        // Asked, and not wanted.
        browser.pending = nil
        #expect(browser.typed == "5173" && browser.refusal == nil)
        // A field that goes hands its words over once more: that begins no new address.
        browser.stopWriting()
        browser.write("5173")
        #expect(browser.typed == nil)
    }

    @Test func aPageThatStandsThereComesForward() throws {
        let browser = browser("one.invalid", "two.invalid")
        let (first, second) = (browser.pages[0], browser.pages[1])
        #expect(browser.current === second)
        browser.startWriting()
        browser.visit("https://ONE.invalid/")
        #expect(browser.pages.count == 2 && browser.current === first && browser.typed == nil)
        // The address in front is read anew, in the page it is in.
        browser.startWriting()
        browser.visit("one.invalid")
        #expect(browser.pages.count == 2 && browser.current === first && browser.typed == nil)
    }

    @Test func furtherOnItsServerThePageInFrontGoesItself() async throws {
        let browser = browser("one.invalid", "two.invalid")
        let (first, second) = (browser.pages[0], browser.pages[1])
        browser.startWriting()
        browser.visit("TWO.invalid/deep")
        #expect(browser.pages.count == 2 && browser.current === second && browser.typed == nil)
        await until { Site.written(second.address) == "two.invalid/deep" }
        // Not a page that is out of sight, and not for a link from elsewhere.
        browser.visit("one.invalid/deep")
        #expect(browser.pages.count == 3 && Site.written(first.address) == "one.invalid")
        browser.open(try #require(URL(string: "https://one.invalid/link")))
        #expect(browser.pages.count == 4)
        // On the computer it needs no second tunnel, and no second question.
        browser.dial = { site, _, _ in try await Self.tunnel(to: site.port) }
        try await dial("localhost:5173", in: browser)
        await until { browser.pages.count == 5 }
        let page = try #require(browser.current)
        page.webView(page.web, didFinish: nil)
        browser.startWriting()
        browser.visit("localhost:5173/deep")
        #expect(browser.pending == nil && browser.typed == nil && browser.current === page)
        await until { Site.written(page.address) == "localhost:5173/deep" }
        browser.open(try #require(URL(string: "http://localhost:5173/link")))
        #expect(browser.pending?.site.url.path() == "/link" && browser.current === page)
        browser.visit("localhost:3000")
        #expect(browser.pending?.site.port == 3000)
        browser.reset()
    }

    @Test func aPageThatNeverShowedAnythingMakesWay() async throws {
        let browser = Browser()
        browser.visit("one.invalid")
        func fail(_ page: Page) {
            page.webView(page.web, didFailProvisionalNavigation: nil, withError: URLError(.cannotFindHost))
        }
        let wrong = try #require(browser.current)
        fail(wrong)
        #expect(wrong.trouble != nil && !wrong.drawn)
        browser.startWriting()
        browser.visit("two.invalid")
        #expect(shown(browser) == ["two.invalid"] && browser.typed == nil && wrong.stopped)
        // One that was seen stays, whatever became of its last address.
        let seen = try #require(browser.current)
        seen.webView(seen.web, didFinish: nil)
        fail(seen)
        #expect(seen.trouble != nil && seen.drawn)
        browser.visit("three.invalid")
        #expect(shown(browser) == ["two.invalid", "three.invalid"] && !seen.stopped)
        // Closed by hand while the next address opens: that one still comes.
        let late = try #require(browser.current)
        fail(late)
        browser.dial = { site, _, _ in try await Self.tunnel(to: site.port) }
        try await dial("localhost:5173", in: browser)
        browser.close(late)
        await until { browser.opening == nil }
        #expect(shown(browser) == ["two.invalid", "localhost:5173"])
        browser.reset()
    }

    @Test func aClosedPageLeavesItsNeighbourInFront() {
        let browser = browser("one.invalid", "two.invalid", "three.invalid")
        browser.show(browser.pages[1])
        browser.close(browser.pages[1])
        #expect(shown(browser) == ["one.invalid", "three.invalid"] && browser.current === browser.pages[1])
        browser.close(browser.pages[1])
        #expect(browser.current === browser.pages[0])
        browser.close(browser.pages[0])
        #expect(browser.current == nil && browser.selected == nil)
    }

    @Test func aPageWhoseTunnelEndedComesBackInItsOwnPlace() async throws {
        let browser = browser("one.invalid")
        browser.dial = { site, _, _ in try await Self.tunnel(to: site.port) }
        try await dial("localhost:5173/deep", in: browser)
        await until { browser.pages.count == 2 }
        browser.visit("three.invalid")
        let (first, ended, third) = (browser.pages[0], browser.pages[1], browser.pages[2])
        ended.webView(ended.web, didFinish: nil)
        #expect(ended.forward?.active == true && ended.forward?.remotePort == 5173 && ended.seen)
        browser.stopPreviews()
        #expect(ended.trouble == .ended && ended.stopped && !ended.alive && ended.forward?.active == false)
        #expect(first.trouble == nil && !first.stopped && shown(browser)[1] == "localhost:5173/deep")
        // Someone who looks at another page, and writes, when it is back: neither is disturbed.
        browser.reopen(ended, on: nil, direct: Self.route)
        #expect(browser.selected == ended.id)
        browser.show(third)
        browser.startWriting()
        browser.write("four")
        await until { browser.opening == nil }
        #expect(browser.pages.count == 3 && browser.pages[1] !== ended && browser.pages[1].trouble == nil)
        // What was left of it stands until the page shows something itself.
        #expect(browser.pages[1].seen && !browser.pages[1].drawn)
        #expect(shown(browser)[1] == "localhost:5173/deep" && browser.pages[1].forward?.active == true)
        #expect(browser.current === third && browser.typed == "four")
        // Its address written, it is asked about, and comes back to the front where it was.
        browser.stopPreviews()
        browser.visit("localhost:5173/deep")
        #expect(browser.pending?.replacing == browser.pages[1].id)
        browser.openTunnel(try #require(browser.pending), on: nil, direct: Self.route)
        await until { browser.opening == nil }
        #expect(browser.pages.count == 3 && browser.current === browser.pages[1] && browser.typed == nil)
        // Another address of its server takes its place: what it showed is gone.
        browser.stopPreviews()
        let gone = browser.pages[1]
        browser.visit("localhost:5173/other")
        #expect(browser.pending?.replacing == gone.id && browser.pending?.returns == false)
        browser.openTunnel(try #require(browser.pending), on: nil, direct: Self.route)
        #expect(browser.current === gone)
        await until { browser.opening == nil }
        #expect(shown(browser) == ["one.invalid", "localhost:5173/other", "three.invalid"])
        #expect(browser.current === browser.pages[1])
        // One that could not come back says so where it is looked at, not over another page.
        browser.stopPreviews()
        browser.dial = { _, _, _ in throw BridgeFailure.timeout }
        browser.reopen(browser.pages[1], on: nil, direct: Self.route)
        await until { browser.opening == nil }
        #expect(browser.refusal?.again?.replacing == browser.pages[1].id)
        browser.reopen(browser.pages[1], on: nil, direct: Self.route)
        browser.show(third)
        await until { browser.opening == nil }
        #expect(browser.refusal == nil && browser.current === third && browser.pages[1].trouble == .ended)
        // Closed while its tunnel opens, it does not come back.
        browser.reopen(browser.pages[1], on: nil, direct: Self.route)
        browser.close(browser.pages[1])
        #expect(browser.opening == nil)
        try await Task.sleep(for: .milliseconds(100))
        #expect(shown(browser) == ["one.invalid", "three.invalid"])
        browser.reset()
        #expect(browser.pages.isEmpty && browser.current == nil)
    }

    @Test func aServerIsSeenInThePageItHasUntilItsTunnelIsClosed() async throws {
        let browser = Browser()
        browser.dial = { site, _, _ in try await Self.tunnel(to: site.port) }
        for address in ["http://localhost:5173/", "http://localhost:5173/deep", "http://localhost:8000/"] {
            browser.open(try #require(URL(string: address)))
            browser.openTunnel(try #require(browser.pending), on: nil, direct: Self.route)
            await until { browser.opening == nil }
        }
        #expect(browser.pages.count == 3)
        let server = try Self.server(5173)
        #expect(browser.page(of: server) === browser.pages[0])
        browser.show(browser.pages[1])
        #expect(browser.page(of: server) === browser.pages[1])
        #expect(browser.page(of: try Self.server(3000)) == nil)
        browser.close(server)
        #expect(shown(browser) == ["localhost:8000"] && browser.page(of: server) == nil)
        browser.reset()
    }

    @Test func aTunnelThatDidNotOpenCanBeTriedAgain() async throws {
        let browser = Browser()
        let calls = Calls()
        browser.dial = { _, _, _ in
            calls.count += 1
            throw BridgeFailure.timeout
        }
        browser.startWriting()
        browser.write("localhost:5173")
        browser.visit("localhost:5173")
        let asked = try #require(browser.pending)
        // Nothing to reach it by.
        browser.openTunnel(asked, on: nil, direct: nil)
        #expect(calls.count == 0 && browser.pending == nil && browser.refusal?.again == asked)
        #expect(browser.typed == "localhost:5173")
        browser.openTunnel(asked, on: nil, direct: Self.route)
        #expect(browser.opening == asked && browser.refusal == nil)
        await until { browser.opening == nil }
        #expect(calls.count == 1 && browser.refusal?.again == asked && browser.typed == "localhost:5173")
    }

    @Test func whatIsSaidWithNoWayOnGoes() throws {
        let browser = browser("one.invalid")
        browser.visit("file:///etc/hosts")
        #expect(browser.refusal != nil && browser.refusal?.again == nil)
        browser.forget()
        #expect(browser.refusal == nil)
        // What can be tried again stays until it is.
        let page = try #require(browser.current)
        page.webView(page.web, didFailProvisionalNavigation: nil, withError: URLError(.cannotFindHost))
        browser.openTunnel(.init(site: try Site("5173")), on: nil, direct: nil)
        browser.forget()
        #expect(browser.refusal?.again?.site.port == 5173 && page.trouble != nil)
    }

    /// Nobody at the port on the computer is no lost network. A page of the web keeps the system's words.
    @Test func aServerThatDoesNotAnswerIsNamed() async throws {
        let browser = browser("one.invalid")
        let web = try #require(browser.current)
        browser.dial = { site, _, _ in try await Self.tunnel(to: site.port) }
        browser.openTunnel(.init(site: try Site("5173")), on: nil, direct: Self.route)
        await until { browser.opening == nil }
        let served = try #require(browser.current)
        #expect(served.forward != nil && web.forward == nil)
        for code in [URLError.Code.networkConnectionLost, .cannotConnectToHost, .timedOut] {
            for page in [web, served] {
                page.webView(page.web, didFailProvisionalNavigation: nil, withError: URLError(code))
            }
            #expect(served.trouble == .failed(String(localized: "\("localhost:5173") didn’t respond.")))
            #expect(web.trouble == .failed(URLError(code).localizedDescription))
        }
        served.webView(served.web, didFailProvisionalNavigation: nil, withError: URLError(.badServerResponse))
        #expect(served.trouble == .failed(URLError(.badServerResponse).localizedDescription))
        browser.reset()
    }

    @Test func whatIsAskedForLastCounts() async throws {
        let browser = browser("one.invalid", "two.invalid")
        let calls = Calls()
        browser.dial = { _, _, _ in
            calls.count += 1
            await withCheckedContinuation { calls.waiting.append($0) }
            throw BridgeFailure.timeout
        }
        // Another page chosen, another word written, or nothing after all: the late answer says nothing.
        try await dial("localhost:5173", in: browser)
        await until { calls.waiting.count == 1 }
        browser.show(browser.pages[0])
        #expect(browser.opening == nil)
        try await dial("localhost:5174", in: browser)
        await until { calls.waiting.count == 2 }
        browser.write("localhost:51")
        #expect(browser.opening == nil && browser.typed == "localhost:51")
        try await dial("localhost:5175", in: browser)
        await until { calls.waiting.count == 3 }
        browser.stopWriting()
        #expect(browser.opening == nil && browser.typed == nil)
        // The connection goes while one opens: it says so, and can be asked for again.
        try await dial("localhost:5176", in: browser)
        await until { calls.waiting.count == 4 }
        browser.suspendPreviews()
        #expect(browser.opening == nil && browser.refusal?.again?.site.port == 5176)
        for waiting in calls.waiting { waiting.resume() }
        try await Task.sleep(for: .milliseconds(50))
        #expect(browser.refusal?.again?.site.port == 5176 && browser.pages.count == 2)
    }

    @Test func aServersOwnAddressStaysInItsTunnel() async throws {
        let browser = browser("one.invalid")
        browser.dial = { site, _, _ in try await Self.tunnel(to: site.port) }
        try await dial("localhost:5173", in: browser)
        await until { browser.pages.count == 2 }
        let page = browser.pages[1]
        let local = try #require(page.forward?.localPort)
        func through(_ address: String, in page: Page = page) -> String? {
            page.through(URL(string: address)!)?.absoluteString
        }
        #expect(through("http://localhost:5173/app?week=12#plan") == "http://127.0.0.1:\(local)/app?week=12#plan")
        #expect(through("http://127.0.0.1:5173/") == "http://127.0.0.1:\(local)/")
        // Another server, another scheme, another address family, or no server of the computer at all.
        for other in ["http://localhost:3000/", "https://localhost:5173/", "http://[::1]:5173/", "http://one.invalid/"] {
            #expect(through(other) == nil, "\(other)")
        }
        #expect(through("http://localhost:5173/", in: browser.pages[0]) == nil)
        browser.stopPreviews()
        #expect(through("http://localhost:5173/") == nil)
        browser.reset()
    }

    @Test func aLinkThatOpensLateLeavesWhatIsWrittenAlone() async throws {
        let browser = browser("one.invalid")
        browser.dial = { site, _, _ in try await Self.tunnel(to: site.port) }
        browser.open(try #require(URL(string: "http://localhost:3000/")))
        browser.openTunnel(try #require(browser.pending), on: nil, direct: Self.route)
        browser.startWriting()
        await until { browser.pages.count == 2 }
        #expect(browser.current === browser.pages[1] && browser.typed == "one.invalid")
        browser.reset()
    }

    @Test func anAddressIsWrittenAsShortAsItIsReadBack() throws {
        for (address, written) in [
            "http://localhost:5173/": "localhost:5173", "http://localhost:5173": "localhost:5173",
            "http://localhost:5173/a/?b=c#d": "localhost:5173/a/?b=c#d", "https://example.org/": "example.org",
            "http://example.org/": "http://example.org", "https://localhost:8443/": "https://localhost:8443",
            "http://[::1]:8080/": "[::1]:8080", "https://example.org/?q=/": "example.org/?q=/",
        ] {
            let url = try #require(URL(string: address))
            #expect(Site.written(url) == written)
            #expect(Site.same(try Site(written).url, url))
        }
        func url(_ text: String) throws -> URL { try #require(URL(string: text)) }
        #expect(Site.same(try url("HTTP://LocalHost:80"), try url("http://localhost/")))
        #expect(!Site.same(try url("http://localhost:5173"), try url("https://localhost:5173")))
        #expect(!Site.same(try url("http://localhost:5173/a"), try url("http://localhost:5173/A")))
        #expect(Site.place(try url("http://localhost:5173/a?b")) == "localhost:5173")
        #expect(Site.place(try url("http://[::1]:8080/")) == "[::1]:8080")
        #expect(Site.place(try url("https://example.org/a")) == "example.org")
    }

    @Test func theBarsTakeThePagesLight() {
        #expect(Page.isLight(.white) && !Page.isLight(.black))
        #expect(Page.isLight(UIColor(red: 1, green: 0.99, blue: 0.97, alpha: 1)))
        #expect(!Page.isLight(UIColor(red: 0.06, green: 0.07, blue: 0.1, alpha: 1)))
        // A middle colour takes the ink that reads better on it.
        #expect(Page.isLight(UIColor(red: 0.31, green: 0.49, blue: 1, alpha: 1)))
        #expect(!Page.isLight(UIColor(red: 0.2, green: 0.2, blue: 0.7, alpha: 1)))
    }

    /// A page's script stands still at what it asks, and goes on with the
    /// answer. Who asks is named as a person knows the server, never by the
    /// tunnel's own address.
    @Test func whatAPageAsksIsAnswered() async throws {
        let browser = browser("one.invalid")
        browser.dial = { site, _, _ in try await Self.tunnel(to: site.port) }
        try await dial("localhost:5173", in: browser)
        await until { browser.pages.count == 2 }
        for page in browser.pages {
            let own = page.forward.map { "http://127.0.0.1:\($0.localPort)/" } ?? "https://one.invalid/"
            func run(_ script: String) {
                page.web.loadHTMLString("<title>-</title><script>\(script)</script>", baseURL: URL(string: own))
            }
            func asked(_ kind: PageQuestion.Kind, _ words: String) async throws -> PageQuestion {
                await until(seconds: 20) { page.question?.words == words }
                let question = try #require(page.question)
                #expect(question.kind == kind && question.host == page.place && !question.host.contains("127.0.0.1"))
                return question
            }
            run("document.title = confirm('Delete it?') ? 'yes' : 'no'")
            page.answer(try await asked(.asks, "Delete it?"), "")
            await until { page.title == "yes" && page.question == nil }
            run("document.title = confirm('And this?') ? 'yes' : 'no'")
            page.answer(try await asked(.asks, "And this?"), nil)
            await until { page.title == "no" }
            run("alert('Read'); document.title = prompt('Its name?', 'orbit')")
            page.answer(try await asked(.tells, "Read"), nil)
            let name = try await asked(.writes, "Its name?")
            #expect(name.line == "orbit")
            name.line = "moon"
            page.answer(name, name.line)
            await until { page.title == "moon" }
            // An answer that comes late is for no other question.
            run("document.title = String(prompt('Once more?'))")
            let last = try await asked(.writes, "Once more?")
            page.answer(name, "late")
            #expect(page.question === last && last.line.isEmpty)
            page.answer(last, nil)
            await until { page.title == "null" }
        }
        // A page that is closed waits for nothing.
        let page = try #require(browser.current)
        page.web.loadHTMLString("<script>confirm('Stay?')</script>", baseURL: page.web.url)
        await until { page.question != nil }
        browser.close(page)
        #expect(page.question == nil)
        browser.reset()
    }

    /// One that asks on and on would hold the person: it is no longer heard.
    @Test func aPageThatAsksOnAndOnIsNoLongerHeard() async throws {
        let browser = browser("one.invalid")
        let page = try #require(browser.current)
        page.web.loadHTMLString(
            "<script>let n = 0; while (n < 60) { alert('Again'); n++ } document.title = 'left ' + n</script>",
            baseURL: URL(string: "https://one.invalid/"))
        var answered = 0
        await until(seconds: 20) {
            if let question = page.question {
                page.answer(question, nil)
                answered += 1
            }
            return page.title == "left 60"
        }
        #expect(answered > 5 && answered < 15, "\(answered)")
        browser.reset()
    }

    /// Writes an address on the computer, and answers the question with yes.
    private func dial(_ address: String, in browser: Browser) async throws {
        browser.startWriting()
        browser.write(address)
        browser.visit(address)
        browser.openTunnel(try #require(browser.pending), on: nil, direct: Self.route)
    }

    /// The first page of a run takes the system some seconds to show.
    private func until(
        seconds: Int = 3, at place: SourceLocation = #_sourceLocation, _ done: () -> Bool
    ) async {
        for _ in 0..<(seconds * 100) where !done() { try? await Task.sleep(for: .milliseconds(10)) }
        #expect(done(), sourceLocation: place)
    }

    private final class Calls {
        var count = 0
        var waiting = [CheckedContinuation<Void, Never>]()
    }

    /// A paired computer that is nowhere.
    private static let route = DirectDestination(host: "desk.invalid", ticket: ticket)

    private static let ticket: LinkTicket = {
        let server = Data(repeating: 7, count: 32).base64EncodedString()
        let words = #"{"identity":{"certificate":"","key":""},"server":"\#(server)","port":4433,"expires":4102444800}"#
        return try! JSONDecoder().decode(LinkTicket.self, from: Data(words.utf8))
    }()

    private static func server(_ port: Int) throws -> DevelopmentServer {
        try JSONDecoder().decode(
            DevelopmentServer.self, from: Data(#"{"port":\#(port),"runtime":"Vite","ipv6":false}"#.utf8))
    }

    /// A tunnel whose near end is there, and whose far end is not.
    private static func tunnel(to port: Int) async throws -> PortForward {
        try await PortForward.start(preview: .init(address: "desk.invalid", ticket: ticket, server: server(port)))
    }
}
