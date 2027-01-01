import Foundation
import MoonshipBridge
import MoonshipLink
import Testing
import WebKit

@testable import Moonship

/// The profiles of a computer's browser on this phone: which one a page is
/// in, how it comes into another one, and what each keeps here. The pages are
/// of a computer that does not answer.
@MainActor @Suite struct PageProfilesTests {
    private static let list = """
        {"profiles":[{"id":"default","name":"Default","agents":{"how":"but","keys":[]}},
        {"id":"private","name":"Private","agents":{"how":"only","keys":["codex"]}},
        {"id":"pwork","name":"Work","colour":1,"agents":{"how":"but","keys":["codex"]}},
        {"id":"pshop","name":"Shop","colour":2,"agents":{"how":"only","keys":[]}}],
        "default":"default","projects":{"/work/shop":"pshop"},"opens":{}}
        """

    /// What each profile was given to keep things in, by its name.
    @MainActor private final class Shelves {
        var given = [String: [WKWebsiteDataStore]]()
        func store(_ profile: String) -> WKWebsiteDataStore {
            let store = WKWebsiteDataStore.nonPersistent()
            given[profile, default: []].append(store)
            return store
        }
    }

    private func home(_ shelves: Shelves = Shelves()) -> PageHome {
        PageHome(
            store: { shelves.store($0) },
            road: PageRoad(seed: UUID()) {
                try await Task.sleep(for: .seconds(600))
                throw PageTrouble.away
            })
    }

    private func browser(usual: String? = nil, home: PageHome? = nil, _ addresses: String...) -> Browser {
        let home = home ?? self.home()
        let browser = Browser(home: { home }, profile: { usual })
        for address in addresses { see(address, in: browser) }
        return browser
    }

    private func see(_ address: String, in browser: Browser) {
        browser.visit(address)
        if let page = browser.current { page.webView(page.web, didFinish: nil) }
    }

    private func shown(_ browser: Browser) -> [String] {
        browser.pages.map { $0.profile + " " + Site.written($0.address) }
    }

    @Test func aPageIsInAnotherProfileAtAPress() throws {
        let shelves = Shelves()
        let browser = browser(home: home(shelves), "one.invalid", "two.invalid/deep")
        #expect(browser.profile == "default")
        browser.use("pwork")
        // In its place, at the address that it was at.
        #expect(shown(browser) == ["default one.invalid", "pwork two.invalid/deep"] && browser.profile == "pwork")
        #expect(browser.current === browser.pages[1] && browser.said == nil)
        #expect(browser.pages[1].web.configuration.websiteDataStore === shelves.given["pwork"]?.first)
        // And back: what each keeps stays its own.
        browser.use("default")
        #expect(shown(browser) == ["default one.invalid", "default two.invalid/deep"])
        #expect(shelves.given.mapValues(\.count) == ["default": 1, "pwork": 1])
        // One that stands there in that profile already comes to the front.
        browser.visit("two.invalid/deep", in: "pwork")
        browser.show(browser.pages[1])
        browser.use("pwork")
        #expect(shown(browser) == ["default one.invalid", "pwork two.invalid/deep"] && browser.profile == "pwork")
        browser.reset()
    }

    @Test func whatWasTypedInAPageIsNotLost() async throws {
        let browser = browser("one.invalid")
        let page = try #require(browser.current)
        await until { page.web.url != nil }
        page.web.loadHTMLString("<input id=name>", baseURL: URL(string: "https://one.invalid/"))
        await until { page.title.isEmpty && !page.web.isLoading }
        // A script's own writing is nothing of the person's.
        _ = try? await page.web.evaluateJavaScript(
            "document.getElementById('name').value = 'x'; document.getElementById('name').dispatchEvent(new Event('input', {bubbles: true})); 1")
        try await Task.sleep(for: .milliseconds(100))
        #expect(!page.written)
        page.wasWritten()
        browser.use("pwork")
        #expect(shown(browser) == ["default one.invalid", "pwork one.invalid"] && browser.current?.profile == "pwork")
        #expect(browser.said != nil && browser.pages[0] === page && !page.stopped)
        browser.show(page)
        #expect(browser.said == nil && browser.profile == "default")
        browser.reset()
    }

    @Test func theNextPageOpensInTheOneThatWasChosen() throws {
        let browser = browser(usual: "pshop")
        // The project's own, where nobody chose one.
        #expect(browser.profile == "pshop")
        browser.use("pwork")
        see("one.invalid", in: browser)
        #expect(shown(browser) == ["pwork one.invalid"])
        // An address written over a page goes on in that one's; a link from elsewhere in the project's.
        browser.startWriting()
        see("two.invalid", in: browser)
        browser.open(try #require(URL(string: "https://one.invalid/")))
        #expect(shown(browser) == ["pwork one.invalid", "pwork two.invalid", "pshop one.invalid"])
        // Chosen over the address that is being written, and let go of with that.
        browser.startWriting()
        browser.use("private")
        #expect(browser.profile == "private" && browser.current?.profile == "pshop" && browser.typed != nil)
        browser.stopWriting()
        #expect(browser.profile == "pshop")
        // A page that opens another one has it in its own.
        browser.show(browser.pages[0])
        browser.current?.newTab?(try #require(URL(string: "https://three.invalid/")))
        #expect(shown(browser).last == "pwork three.invalid")
        browser.reset()
    }

    /// The same server is another page in every profile.
    @Test func aServerIsSeenInTheChosenProfile() throws {
        let browser = browser("localhost:5173")
        let server = try JSONDecoder().decode(
            DevelopmentServer.self, from: Data(#"{"port":5173,"runtime":"Vite","ipv6":false}"#.utf8))
        browser.startWriting()
        #expect(browser.page(of: server) === browser.pages[0])
        browser.use("pwork")
        #expect(browser.page(of: server) == nil)
        browser.visit("localhost:5173")
        #expect(shown(browser) == ["default localhost:5173", "pwork localhost:5173"])
        browser.close(server)
        #expect(browser.pages.isEmpty)
    }

    @Test func privateKeepsNothingOnceItsLastPageIsClosed() throws {
        let shelves = Shelves()
        let home = home(shelves)
        let browser = browser(home: home, "one.invalid")
        for address in ["one.invalid", "two.invalid"] { browser.visit(address, in: "private") }
        #expect(shelves.given["private"]?.count == 1)
        browser.close(browser.pages[2])
        #expect(home.store(of: "private") === shelves.given["private"]?.first)
        browser.close(browser.pages[1])
        #expect(home.store(of: "private") !== shelves.given["private"]?.first && shelves.given["default"]?.count == 1)
        browser.reset()
    }

    @Test func thePagesOfADeletedProfileGoWithIt() {
        let browser = browser("one.invalid")
        for address in ["one.invalid", "two.invalid"] { browser.visit(address, in: "pwork") }
        browser.visit("two.invalid", in: "pshop")
        browser.leave(["pwork"])
        #expect(shown(browser) == ["default one.invalid", "pshop two.invalid"] && browser.current != nil)
        browser.startWriting()
        browser.use("pwork")
        browser.leave(["pwork"])
        #expect(browser.profile == "pshop")
        browser.reset()
    }

    /// What the computer told last stands while it is away, in the next run too.
    @Test func whatIsKnownOfThemStays() throws {
        let name = "PageProfilesTests." + UUID().uuidString
        let shelf = try #require(UserDefaults(suiteName: name))
        defer { shelf.removePersistentDomain(forName: name) }
        let computer = UUID()
        let known = PageProfiles(of: computer, shelf: shelf)
        #expect(known.list == nil && known.keeps("default") && !known.keeps("pwork"))
        #expect(try known.take(Self.list).isEmpty && known.list?.profiles.count == 4)
        // Private never keeps anything, and each of the others its own.
        #expect(!known.store(of: "private").isPersistent && !known.keeps("private"))
        #expect(known.store(of: "pwork").identifier == BrowserProfiles.store(of: "pwork", on: computer))
        #expect(known.store(of: "default").identifier == computer && known.keeps("pwork"))
        let later = PageProfiles(of: computer, shelf: shelf)
        #expect(later.list == known.list && later.keeps("pwork") && !later.keeps("pshop"))
        #expect(PageProfiles(of: UUID(), shelf: shelf).list == nil)
        // Deleted on the computer, it goes here too.
        let left = Self.list.replacing(#"{"id":"pwork","name":"Work","colour":1,"agents":{"how":"but","keys":["codex"]}},"#, with: "")
        let unread = left.replacing(#""profiles":["#, with: #""removed":["pother"],"profiles":["#)
        #expect(try later.take(unread).isEmpty && later.keeps("pwork") && later.list?["pwork"] == nil)
        #expect(try later.take(left) == ["pwork"] && !later.keeps("pwork") && later.list?["pwork"] == nil)
        #expect(throws: (any Error).self) { try later.take("{}") }
        #expect(later.list != nil)
        later.forget()
        #expect(PageProfiles(of: computer, shelf: shelf).list == nil && shelf.dictionary(forKey: "browser-profiles." + computer.uuidString) == nil)
    }

    @Test func theAgentsOfAProfileAreNamed() throws {
        let list = try #require(BrowserProfiles(json: Self.list))
        let accounts = [
            AgentProfile(id: "claude", agent: "claude", title: "Claude Code"),
            AgentProfile(id: "claude@work", agent: "claude", title: "Claude Code · Work"),
            AgentProfile(id: "codex", agent: "codex", title: "Codex"),
        ]
        // A bundle without sentences of its own has the app's as they are written.
        let english = Bundle(for: Shelves.self)
        func words(_ id: String) throws -> String {
            PageProfileWords.agents(try #require(list[id]).agents, of: accounts, bundle: english)
        }
        #expect(try words("default") == "Every agent" && words("pwork") == "Every agent but Codex")
        #expect(try words("private") == "Codex" && words("pshop") == "No agent")
        #expect(PageProfileWords.ordered(list).map(\.id) == ["default", "pwork", "pshop", "private"])
        #expect(PageProfileWords.way("Studio", list["pwork"], bundle: english) == "Work · Studio")
        #expect(PageProfileWords.way("Studio", list["default"], bundle: english) == "Through Studio")
        #expect(PageProfileWords.takes("Work") && !PageProfileWords.takes("  ") && !PageProfileWords.takes(String(repeating: "a", count: 49)))
    }

    private func until(seconds: Int = 20, at place: SourceLocation = #_sourceLocation, _ done: () -> Bool) async {
        for _ in 0..<(seconds * 100) where !done() { try? await Task.sleep(for: .milliseconds(10)) }
        #expect(done(), sourceLocation: place)
    }
}
