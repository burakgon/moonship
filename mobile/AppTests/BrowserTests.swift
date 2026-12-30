import Foundation
import MoonshipBridge
import MoonshipLink
import Testing
import UIKit
import WebKit

@testable import Moonship

/// Where the computer's browser goes, and what it says and keeps on the way.
/// The pages are of a computer that does not answer: none ever comes.
@MainActor @Suite struct BrowserTests {
    /// What the pages of such a computer share. Where it is `away`, a page
    /// hears so at once.
    private static func home(away: Bool = false) -> PageHome {
        PageHome(
            store: { _ in .nonPersistent() },
            road: PageRoad(seed: UUID()) {
                if !away { try await Task.sleep(for: .seconds(600)) }
                throw PageTrouble.away
            })
    }

    private func empty(_ home: PageHome? = nil) -> Browser {
        let home = home ?? Self.home()
        return Browser { home }
    }

    /// A browser with a page open at each address, the last one in front;
    /// each has shown something.
    private func browser(_ addresses: String...) -> Browser {
        let browser = empty()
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
        let browser = empty()
        browser.visit("one.invalid")
        let page = try #require(browser.current)
        #expect(page.loading && page.progress > 0 && !page.drawn)
        #expect(Site.written(page.address) == "one.invalid")
        browser.reset()
    }

    @Test func whatIsWrittenStaysWhereItIsNoAddress() throws {
        let browser = empty()
        browser.startWriting()
        browser.write("file:///etc/hosts")
        browser.visit("file:///etc/hosts")
        #expect(browser.refusal != nil && browser.typed == "file:///etc/hosts" && browser.pages.isEmpty)
        // The next letter takes what was said of the last address away.
        browser.write("5173")
        #expect(browser.refusal == nil)
        // A page of the computer opens as any other does: nothing is asked.
        browser.visit("5173")
        #expect(shown(browser) == ["localhost:5173"] && browser.typed == nil)
        // A field that goes hands its words over once more: that begins no new address.
        browser.startWriting()
        browser.stopWriting()
        browser.write("5173")
        #expect(browser.typed == nil)
        browser.reset()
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
        // On the computer itself it is the same.
        browser.open(try #require(URL(string: "http://localhost:5173")))
        let page = try #require(browser.current)
        page.webView(page.web, didFinish: nil)
        browser.startWriting()
        browser.visit("localhost:5173/deep")
        #expect(browser.typed == nil && browser.current === page && browser.pages.count == 5)
        await until { Site.written(page.address) == "localhost:5173/deep" }
        browser.open(try #require(URL(string: "http://localhost:5173/link")))
        browser.visit("localhost:3000")
        #expect(browser.pages.count == 7 && browser.current !== page)
        browser.reset()
    }

    @Test func aPageThatNeverShowedAnythingMakesWay() throws {
        let browser = empty()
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

    /// Nobody has to press anything once the computer is there again.
    @Test func aPageComesBackByItselfWithItsComputer() async throws {
        // Another computer has the same port here: this one's gets another.
        let other = Self.home()
        defer { other.close() }
        _ = try await other.leads(try #require(URL(string: "http://localhost:5173")))
        let browser = empty(Self.home(away: true))
        browser.visit("localhost:5173/deep")
        browser.visit("one.invalid", beside: true)
        await until(seconds: 20) { browser.pages.allSatisfy(\.waits) }
        #expect(browser.pages.map(\.trouble) == [.lost(.away, "localhost:5173"), .lost(.away, "one.invalid")])
        browser.pages[1].webView(browser.pages[1].web, didFailProvisionalNavigation: nil, withError: URLError(.badURL))
        browser.back()
        #expect(browser.pages[0].trouble == nil && browser.pages[0].loading)
        #expect(shown(browser) == ["localhost:5173/deep", "one.invalid"])
        browser.reset()
        #expect(browser.pages.isEmpty && browser.current == nil)
    }

    @Test func aServerIsSeenInThePageItHasUntilItIsClosed() throws {
        let browser = empty()
        for address in ["http://localhost:5173/", "http://127.0.0.1:5173/deep", "http://localhost:8000/"] {
            browser.open(try #require(URL(string: address)))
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

    @Test func whatIsSaidWithNoWayOnGoes() throws {
        let browser = browser("one.invalid")
        browser.visit("file:///etc/hosts")
        #expect(browser.refusal != nil)
        browser.forget()
        #expect(browser.refusal == nil)
        // What can be tried again stays until it is.
        let page = try #require(browser.current)
        page.webView(page.web, didFailProvisionalNavigation: nil, withError: URLError(.cannotFindHost))
        browser.forget()
        #expect(page.trouble != nil)
        browser.reset()
    }

    /// The system tells of a lost network where the computer has no answer.
    /// Anything else is in the system's own words.
    @Test func aPlaceThatDoesNotAnswerIsNamed() throws {
        let browser = browser("one.invalid", "localhost:5173")
        let host = Computer(Profile(name: "Office", endpoint: .init(host: "office.invalid", user: "fixture")))
        for (page, words) in zip(
            browser.pages,
            [String(localized: "\("one.invalid") does not answer \("Office")."), String(localized: "\("localhost:5173") did not answer.")])
        {
            for code in [URLError.Code.networkConnectionLost, .cannotConnectToHost, .timedOut] {
                page.webView(page.web, didFailProvisionalNavigation: nil, withError: URLError(code))
                guard case .lost(let why, let place) = page.trouble else {
                    Issue.record("\(String(describing: page.trouble))")
                    continue
                }
                #expect(why == .silent && host.says(why, at: place) { $0.profile.name } == words)
            }
            page.webView(page.web, didFailProvisionalNavigation: nil, withError: URLError(.badServerResponse))
            #expect(page.trouble == .failed(URLError(.badServerResponse).localizedDescription))
        }
        browser.reset()
    }

    /// A web view looks for these on the phone itself: each has a port here
    /// that leads to the computer's, and reads as it does there.
    @Test func anAddressOfTheComputerLeadsToIt() async throws {
        let home = Self.home()
        defer { home.close() }
        func led(_ address: String) async throws -> URL { try await home.leads(#require(URL(string: address))) }
        let page = try await led("http://localhost:5173/app?week=12#plan")
        let port = try #require(page.port)
        #expect(page.absoluteString == "http://localhost:\(port)/app?week=12#plan")
        #expect(home.shown(page).absoluteString == "http://localhost:5173/app?week=12#plan" && home.has(page))
        // It is there already: a web view that goes to it is not sent on once more.
        #expect(try await home.leadsOn(page) == page)
        #expect(try await led("http://127.0.0.1:5173/").absoluteString == "http://127.0.0.1:\(port)/")
        #expect(try await led("https://localhost:5173/").absoluteString == "https://localhost:\(port)/")
        // A name that no system connects to, and the newer address alone.
        #expect(try await led("http://0.0.0.0:5173/a").absoluteString == "http://127.0.0.1:\(port)/a")
        let newer = try await led("http://[::1]:5173/")
        #expect(newer.host() == "::1" && home.shown(newer).port == 5173)
        // Every other server has its own, and every other name goes as it is.
        #expect(try await led("http://localhost:3000/").port != port)
        for other in ["http://shop.localhost:5173/", "https://one.invalid/", "http://192.168.1.4:5173/"] {
            #expect(try await led(other).absoluteString == other)
        }
    }

    @Test func anAddressIsWrittenAsShortAsItIsReadBack() throws {
        for (address, written) in [
            "http://localhost:5173/": "localhost:5173", "http://localhost:5173": "localhost:5173",
            "http://localhost:5173/a/?b=c#d": "localhost:5173/a/?b=c#d", "https://example.org/": "example.org",
            "http://example.org/": "http://example.org", "https://localhost:8443/": "https://localhost:8443",
            "http://[::1]:8080/": "[::1]:8080", "https://example.org/?q=/": "example.org/?q=/",
            "http://192.168.1.1/": "192.168.1.1", "http://nas:5000/": "nas:5000", "http://nas.local/": "nas.local",
            "https://nas.local/": "https://nas.local",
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
    /// port that it has on the phone.
    @Test func whatAPageAsksIsAnswered() async throws {
        let home = Self.home()
        let browser = empty(home)
        for address in ["one.invalid", "localhost:80"] { browser.visit(address, beside: true) }
        for page in browser.pages {
            let own = try await home.leads(page.site.url)
            await until { page.web.url != nil }
            func run(_ script: String) {
                page.web.loadHTMLString("<title>-</title><script>\(script)</script>", baseURL: own)
            }
            func asked(_ kind: PageQuestion.Kind, _ words: String) async throws -> PageQuestion {
                await until(seconds: 20) { page.question?.words == words }
                let question = try #require(page.question)
                #expect(question.kind == kind && question.host == Site.place(page.site.url))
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
        await until { page.web.url != nil }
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

    /// The first page of a run takes the system some seconds to show.
    private func until(
        seconds: Int = 3, at place: SourceLocation = #_sourceLocation, _ done: () -> Bool
    ) async {
        for _ in 0..<(seconds * 100) where !done() { try? await Task.sleep(for: .milliseconds(10)) }
        #expect(done(), sourceLocation: place)
    }

    private static func server(_ port: Int) throws -> DevelopmentServer {
        try JSONDecoder().decode(
            DevelopmentServer.self, from: Data(#"{"port":\#(port),"runtime":"Vite","ipv6":false}"#.utf8))
    }
}
