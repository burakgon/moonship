import MoonshipBridge
import SwiftUI
import Testing
import UIKit
import WebKit

@testable import Moonship

/// The pages that an agent drew, in the answers of a chat.
@MainActor @Suite(.serialized) struct ChatVisualTests {
    static let line = "::moonship-visual{file=\"latency-7c1e.html\" title=\"Latency by region\"}"
    static let page = DrawnPage(file: "latency-7c1e.html", title: "Latency by region")

    init() {
        VisualPool.still = .milliseconds(60)
        VisualPages.later = [.milliseconds(60), .milliseconds(120), .milliseconds(240)]
        (VisualScripts.lets, VisualDoor.shared) = ([], VisualDoor(nil))
    }

    static func answer(_ id: String, _ text: String, at: Int = 2) -> [String: Any] {
        ["id": id, "kind": "text", "at": at, "turn": "t", "text": text]
    }

    private static let turn: [String: Any] = ["id": "t", "kind": "turn", "at": 1, "began": 1000, "ms": 9000, "end": "done"]

    /// A turn that is over, with what it was asked and what it answered.
    private static func next(_ n: Int, _ text: String) -> [[String: Any]] {
        [
            ["id": "u\(n)", "kind": "user", "text": "Question \(n)", "state": "sent"],
            ["id": "t\(n)", "kind": "turn", "began": 1000, "ms": 9000, "end": "done"],
            ["id": "b\(n)", "kind": "text", "turn": "t\(n)", "text": text],
        ]
    }

    /// A page as the program of a chat gives it: `body` after the head it puts before each.
    static func document(_ body: String, runs: Bool = false, policy: Bool = true) -> String {
        let places = VisualRules.hosts.map { "https://" + $0 }.joined(separator: " "), from = "data: blob: " + places
        let scripts = runs ? "'unsafe-inline' " + from : "'none'"
        let said = "default-src 'none'; script-src \(scripts); style-src 'unsafe-inline' \(from); font-src \(from); img-src \(from); connect-src 'none'; frame-src 'none'; child-src 'none'; worker-src 'none'; object-src 'none'; media-src 'none'; manifest-src 'none'; form-action 'none'; base-uri 'none'"
        return """
            <!doctype html>
            <html>
            <head>
            <meta charset="utf-8">
            \(policy ? "<meta http-equiv=\"Content-Security-Policy\" content=\"\(said)\">" : "")
            <meta name="viewport" content="width=device-width, initial-scale=1">
            <style id="moonship-theme">:root{color-scheme:light;--background:#fff;--foreground:#000}</style>
            <style>html{background:var(--background);color:var(--foreground);font:14px/1.5 var(--font-sans);-webkit-text-size-adjust:100%}body{margin:0}</style>
            \(body)
            """
    }

    /// What it answers for a page.
    static func told(_ body: String, file: String = page.file, stamp: String = "1", runs: Bool = false) throws -> String {
        let json = try JSONSerialization.data(
            withJSONObject: ["file": file, "stamp": stamp, "runs": runs, "html": document(body, runs: runs)])
        return #""visual":"# + String(decoding: json, as: UTF8.self)
    }

    /// `full`: its agent may do everything unasked, so that a page in which a script `runs` is drawn by itself.
    private func chat(
        _ body: String, runs: Bool = false, full: Bool = true, said: [[String: Any]]? = nil
    ) async throws -> ScriptedChat {
        let chat = try await ScriptedChat()
        chat.options = [Self.mode(full ? "bypass" : "default")]
        chat.hello = ["visuals": true]
        chat.answers["visual"] = try Self.told(body, runs: runs)
        chat.begin(with: said ?? [Self.turn, Self.answer("a", "Look:\n\n\(Self.line)\n\nThe north is slowest.")])
        return chat
    }

    /// Longer than a chat is waited for: a view of the web takes its time on a machine that does much else.
    private func until(_ done: () -> Bool, _ place: SourceLocation = #_sourceLocation) async throws {
        for _ in 0..<1_200 where !done() { try await Task.sleep(for: .milliseconds(10)) }
        try #require(done(), sourceLocation: place)
    }

    private func one(_ chat: ScriptedChat, _ file: String = page.file) -> VisualPage { chat.feed.visuals.page(file) }
    private func web(_ chat: ScriptedChat, _ file: String = page.file) -> VisualWeb? { VisualPool.shared.web(of: one(chat, file)) }

    /// How high its place is on the screen, but for the part of a point that its row is rounded by.
    private func high(_ chat: ScriptedChat) -> CGFloat? {
        func place(_ view: UIView) -> UIView? {
            if view is VisualPlace { return view }
            for inner in view.subviews where !inner.isHidden { if let found = place(inner) { return found } }
            return nil
        }
        return chat.window.flatMap(place)?.bounds.height.rounded(.down)
    }

    // MARK: The line

    /// The line that shows a page is nobody's words: its page stands there by its name.
    @Test func aPageStandsInPlaceOfItsLine() async throws {
        let chat = try await chat("<p>x")
        defer { chat.end() }
        try await chat.appear()
        try await until { chat.shows("chat-page") }
        #expect(chat.label("chat-page")?.contains("Latency by region") == true)
        #expect(chat.reads("The north is slowest.") && !chat.reads("moonship-visual"))
    }

    /// It is left out where the words of an answer go elsewhere, and only there: a person may write it,
    /// and a thought or a plan shows no page.
    @Test func itsLineIsNeitherCopiedNorQuotedNorMarked() async throws {
        func item(_ json: [String: Any]) throws -> ChatItem { try #require(ChatItem(json: json)) }
        let text = "Look:\n\n\(Self.line)\n\nThe north is slowest."
        let answer = try item(Self.answer("a", text))
        #expect(answer.copied == "Look:\n\nThe north is slowest.")
        #expect(ChatPiece.of(.text(answer)).map(\.words) == ["Look:", "The north is slowest."])
        #expect(try item(["id": "u", "kind": "user", "at": 1, "text": text]).copied == text)
        #expect(try item(["id": "p", "kind": "text", "at": 1, "text": text, "plan": true]).copied == text)
        #expect(try item(Self.answer("o", Self.line)).copied.isEmpty)
        let chat = try await ScriptedChat()
        defer { chat.end() }
        try await chat.appear()
        chat.feed.reply(to: answer)
        #expect(chat.feed.extras.quotes.map { $0["text"]?.string } == ["Look:\nThe north is slowest."])
    }

    // MARK: The page in its place

    /// It is as high as what it holds, in the colours of the chat, and grows with it; and it is asked for once.
    @Test func itStandsThereAsHighAsItIsAndIsAskedForOnce() async throws {
        let chat = try await chat("<style>div{height:300px}</style><div id=box>x</div>")
        defer { chat.end() }
        try await chat.appear()
        try await until { high(chat) == 300 }
        let web = try #require(web(chat))
        #expect(chat.asked("visual").count == 1 && chat.asked("visual").first?["have"] == nil)
        let ground = String(format: "rgb(%d, %d, %d)", Theme.dark.background >> 16, Theme.dark.background >> 8 & 255, Theme.dark.background & 255)
        #expect(try await said(web, "getComputedStyle(document.documentElement).backgroundColor") == ground)
        #expect(try await said(web, "String(matchMedia('(prefers-color-scheme: dark)').matches)") == "true")
        // Its head and what is under it stand where they are seen.
        let head = try #require(chat.frame("chat-page")), under = try #require(chat.frame(saying: "The north is slowest."))
        #expect(under.minY - head.maxY > 290 && under.minY - head.maxY < 340)
        _ = try await said(web, "(document.getElementById('box').style.height = '460px')")
        try await until { high(chat) == 460 }
        // Nothing of it is asked for anew by that, nor as other words come.
        chat.feed.visuals.near(chat.feed.items, running: nil)
        try await Task.sleep(for: .milliseconds(120))
        #expect(chat.asked("visual").count == 1)
        #expect(self.web(chat) === web)
    }

    /// Nothing that is read moves as a page over it gets its height.
    @Test func whatIsReadStaysAsAPageOverItGetsItsHeight() async throws {
        let more = (1...14).map { "Paragraph \($0) of the answer goes on for a line or two, as they do." }.joined(separator: "\n\n")
        let chat = try await chat(
            "<div style=height:640px>x</div>",
            said: [Self.turn, Self.answer("a", "Look:\n\n\(Self.line)")] + Self.next(2, more + "\n\nThe last words."))
        chat.holds = ["visual"]
        defer { chat.end() }
        try await chat.appear()
        try await until { !chat.asked("visual").isEmpty }
        let before = try #require(chat.frame(saying: "The last words."))
        chat.holds = []
        chat.reply(to: "visual")
        // It is drawn before it is in sight.
        try await until { one(chat).height(ChatType.room(chat.window?.bounds.width ?? 0, measure: 600), look) == 640 }
        try await Task.sleep(for: .milliseconds(200))
        #expect(abs((chat.frame(saying: "The last words.")?.minY ?? 0) - before.minY) < 1)
    }

    private var look: VisualLook { VisualLook(.dark, contrast: .standard) }

    private func said(_ web: VisualWeb, _ what: String) async throws -> String {
        await VisualWallTests.said(web, what) ?? "none"
    }

    /// Other colours and other letters come without a new load, and what a person did in it stays.
    @Test func itTakesOtherColoursWithoutANewLoad() async throws {
        let chat = try await chat("<p>x<script>document.body.dataset.at = String(performance.timeOrigin)</script>", runs: true)
        defer { chat.end() }
        try await chat.appear()
        try await until { web(chat)?.isLoaded == true }
        let web = try #require(web(chat)), at = try await said(web, "document.body.dataset.at")
        #expect(at != "none")
        let list = try #require(self.list(chat.window))
        list.theme = .light
        try await until { !web.look.isDark }
        for _ in 0..<300 where try await said(web, "String(matchMedia('(prefers-color-scheme: dark)').matches)") == "true" {
            try await Task.sleep(for: .milliseconds(10))
        }
        let ground = Theme.light.background
        #expect(try await said(web, "getComputedStyle(document.documentElement).backgroundColor")
            == "rgb(\(ground >> 16), \(ground >> 8 & 255), \(ground & 255))")
        #expect(try await said(web, "String(matchMedia('(prefers-color-scheme: dark)').matches)") == "false")
        web.wear(VisualLook(.light, contrast: .standard, letters: 1.4))
        #expect(web.web.pageZoom == 1.4)
        #expect(try await said(web, "document.body.dataset.at") == at && self.web(chat) === web)
    }

    /// The chat's list, once it is on the screen.
    private func list(_ view: UIView?) -> ChatListView? {
        view as? ChatListView ?? view?.subviews.lazy.compactMap { self.list($0) }.first
    }

    /// The device is folded or turned: it is laid out anew where it stands, and what one did in it stays.
    @Test func itStaysAsAPersonLeftItAtAnotherWidth() async throws {
        let chat = try await chat(
            "<style>div{height:200px}@media (max-width:330px){div{height:420px}}</style><div>x</div><script>document.body.dataset.at = String(performance.timeOrigin)</script>",
            runs: true)
        defer { chat.end() }
        try await chat.appear()
        try await until { high(chat) == 200 && web(chat)?.isLoaded == true }
        let web = try #require(web(chat)), at = try await said(web, "document.body.dataset.at"), window = try #require(chat.window)
        let wide = window.frame.width
        window.frame.size.width = 330
        try await until { high(chat) == 420 }
        #expect(self.web(chat) === web && chat.asked("visual").count == 1)
        #expect(try await said(web, "document.body.dataset.at") == at)
        // As wide as before it is as high as it was then, at once.
        window.frame.size.width = wide
        try await until { high(chat) == 200 }
        #expect(one(chat).knownHeight(web.web.bounds.width, look) == 200 && self.web(chat) === web)
    }

    /// At most three are alive; the others stand as they looked last.
    @Test func noMoreThanThreeAreAliveAndTheOthersStandAsTheyLooked() async throws {
        let files = (1...5).map { "page-\($0)a1b.html" }
        let chat = try await ScriptedChat()
        defer { chat.end() }
        chat.hello = ["visuals": true]
        for (at, file) in files.enumerated() {
            chat.answers["visual " + file] = try Self.told("<div style='height:84px;background:rgb(\(at * 40),90,120)'>x</div>", file: file)
        }
        chat.begin(with: [Self.turn, Self.answer("a", files.map { "::moonship-visual{file=\"\($0)\"}" }.joined(separator: "\n\n"))])
        try await chat.appear()
        var most = 0
        try await until {
            most = max(most, VisualPool.shared.count)
            let isSeen = files.allSatisfy { one(chat, $0).hasLook(look, ChatType.room(chat.window?.bounds.width ?? 0, measure: 600)) }
            return isSeen && VisualPool.shared.count == VisualPool.most
        }
        #expect(most == VisualPool.most)
        #expect(files.allSatisfy { one(chat, $0).picture(look, 0) != nil })
        #expect(chat.asked("visual").count == files.count)
    }

    /// One that was just scrolled past is as the person left it when it comes back, and is not loaded again.
    @Test func itStaysAsAPersonLeftItJustOutOfSight() async throws {
        let more = (2...14).flatMap { Self.next($0, "Part \($0).\n\nIt goes on for a line.\n\nAnd it ends there.") }
        let chat = try await chat(
            "<div id=box style=height:200px>x</div><script></script>", runs: true,
            said: [Self.turn, Self.answer("a", "Look:\n\n\(Self.line)")] + more)
        defer { chat.end() }
        try await chat.appear()
        try await until { chat.reads("Part 14.") }
        let list = try #require(chat.scroll(over: "Part 14.")), top = -list.adjustedContentInset.top
        list.contentOffset.y = top
        try await until { web(chat)?.isLoaded == true && high(chat) == 200 && one(chat).hasLook(look, web(chat)?.web.bounds.width ?? 0) }
        let web = try #require(web(chat))
        #expect(try await said(web, "(document.getElementById('box').textContent = 'mine')") == "mine")
        for step in 1...10 {
            list.contentOffset.y = top + CGFloat(step) * 70
            try await Task.sleep(for: .milliseconds(60))
        }
        try await Task.sleep(for: .milliseconds(300))
        #expect(self.web(chat) === web)
        list.contentOffset.y = top
        try await until { high(chat) == 200 && web.web.window != nil && web.web.superview is VisualPlace }
        #expect(self.web(chat) === web && chat.asked("visual").count == 1)
        #expect(try await said(web, "document.getElementById('box').textContent") == "mine")
    }

    // MARK: Who says that it is drawn

    private static func mode(_ value: String) -> [String: Any] {
        [
            "id": "mode", "name": "Mode", "value": value, "before": "bypass",
            "choices": [
                ["id": "default", "name": "Default", "access": "ask"], ["id": "bypass", "name": "Bypass", "access": "full"],
                ["id": "plan", "name": "Plan", "plan": true],
            ],
        ]
    }

    /// What a script tries leads nowhere by the door: where that stands, a page that has one is drawn as any other.
    @Test func behindTheDoorAPageWithAScriptIsDrawnByItself() async throws {
        VisualDoor.shared = VisualDoor()
        let chat = try await chat("<p>x<script>document.body.dataset.ran = 'yes'</script>", runs: true, full: false)
        defer { chat.end() }
        try await chat.appear()
        try await until { web(chat)?.isLoaded == true }
        #expect(!chat.shows("chat-page-act") && VisualScripts.lets.isEmpty && VisualDoor.shared.way == .stands)
        #expect(try await said(#require(web(chat)), "document.body.dataset.ran") == "yes")
        #expect(try #require(web(chat)).web.configuration.websiteDataStore.proxyConfigurations.count == 1)
    }

    /// Without the door a script can tell any place what stands in its page: so it waits for the person, once for
    /// all of the conversation.
    @Test func aPageWithAScriptIsDrawnOnceThePersonSaysSo() async throws {
        let other = "::moonship-visual{file=\"table-0b1c.html\" title=\"By month\"}"
        let chat = try await chat(
            "<p>x<script>document.body.dataset.ran = 'yes'</script>", runs: true, full: false,
            said: [Self.turn, Self.answer("a", "\(Self.line)\n\n\(other)")])
        chat.answers["visual table-0b1c.html"] = try Self.told("<p>y<script></script>", file: "table-0b1c.html", runs: true)
        defer { chat.end() }
        try await chat.appear()
        try await until { chat.shows("chat-page-act") && chat.asked("visual").count == 2 }
        #expect(chat.label("chat-page-act") == String(localized: "Show Page") && web(chat) == nil && high(chat) == nil)
        try await chat.press("chat-page-act")
        try await until { web(chat)?.isLoaded == true && web(chat, "table-0b1c.html")?.isLoaded == true }
        #expect(!chat.shows("chat-page-act"))
        #expect(try await said(#require(web(chat)), "document.body.dataset.ran") == "yes")
        #expect(VisualScripts.lets == [chat.chat])
    }

    /// But where its agent may do everything unasked, and so reaches those places by itself.
    @Test func withFullAccessItIsDrawnByItself() async throws {
        let chat = try await chat("<p>x<script></script>", runs: true)
        defer { chat.end() }
        try await chat.appear()
        try await until { web(chat)?.isLoaded == true }
        #expect(!chat.shows("chat-page-act") && VisualScripts.lets.isEmpty)
        // It plans first and asks again, whatever it goes back to: so does the page.
        chat.options = [Self.mode("plan")]
        chat.queues([])
        try await until { chat.shows("chat-page-act") && web(chat) == nil }
    }

    /// In what a sub-agent said it goes by the conversation that this one works for, and opens over its page.
    @Test func inASubAgentsWordsItGoesByItsConversation() async throws {
        let chat = try await ScriptedChat(follows: true), place = ChatWithin("s")
        defer { chat.end() }
        chat.options = [Self.mode("default")]
        chat.hello = ["follows": true, "visuals": true]
        let said = Self.answer("w", Self.line, at: 3).merging(["in": "s"]) { $1 }
        chat.answers["page s"] = try #""items":"# + String(decoding: JSONSerialization.data(withJSONObject: [said]), as: UTF8.self)
        chat.answers["visual"] = try Self.told("<p>x<script></script>", runs: true)
        let agent: [String: Any] = ["type": "Explore", "task": "Draw it.", "opens": true]
        chat.begin(with: [
            Self.turn, ["id": "s", "kind": "step", "verb": "agent", "what": "Draw it", "turn": "t", "state": "done", "agent": agent],
        ])
        try await chat.reach()
        try await chat.appear()
        try await chat.show(ChatHelperPage(host: chat.host, terminal: chat.terminal, chat: chat.feed, place: place))
        try await until { chat.shows("chat-page-act") }
        chat.options = [Self.mode("bypass")]
        chat.queues([])
        let page = chat.feed.inner(place).visuals.page(Self.page.file)
        try await until { VisualPool.shared.web(of: page)?.isLoaded == true }
        chat.fleet.pages = [WorkRoute(.helper(place), chat.terminal, on: chat.host)]
        try await chat.press("chat-page")
        #expect(chat.fleet.openPages.map(\.page) == [.helper(place), .visual(Self.page)])
        try await chat.leavePage()
    }

    /// One in which no script runs is drawn by itself, and none does, whatever it holds.
    @Test func inAPageWithoutAScriptNoneRuns() async throws {
        let chat = try await chat(
            "<body onload=\"document.title='ran'\"><p>x<script>document.title = 'ran'</script><img src=x onerror=\"document.title='ran'\">",
            full: false)
        defer { chat.end() }
        try await chat.appear()
        try await until { web(chat)?.isLoaded == true }
        try await Task.sleep(for: .milliseconds(100))
        #expect(try await said(#require(web(chat)), "document.title") == "")
    }

    // MARK: What is not there

    @Test func aPageThatIsNotWrittenYetIsAskedForAgain() async throws {
        let chat = try await chat("", said: [
            ["id": "t", "kind": "turn", "at": 1, "began": 1000], Self.answer("a", "Look:\n\n\(Self.line)\n\nIt comes."),
        ])
        chat.working = true
        chat.answers["visual"] = #""visual":{"file":"latency-7c1e.html","why":"gone"}"#
        defer { chat.end() }
        try await chat.appear()
        try await until { chat.asked("visual").count >= 2 }
        #expect(!chat.reads(VisualPage.Why.gone.words()))
        chat.answers["visual"] = try Self.told("<div style=height:222px>x</div>")
        try await until { high(chat) == 222 }
        #expect(chat.asked("visual").count >= 3)
    }

    /// It says why it is not there, and comes once the person tries again and it is.
    @Test(arguments: ["gone", "large", "not-text", "outside"]) func whyItIsNotThereIsSaid(why: String) async throws {
        let said: VisualPage.Why = why == "gone" ? .gone : why == "large" ? .large : .unread
        let chat = try await chat("")
        chat.answers["visual"] = #""visual":{"file":"latency-7c1e.html","why":"\#(why)"}"#
        defer { chat.end() }
        try await chat.appear()
        try await until { chat.reads(said.words()) }
        #expect(chat.asked("visual").count == 1 && chat.label("chat-page-act") == String(localized: "Try Again"))
        chat.answers["visual"] = try Self.told("<div style=height:222px>x</div>")
        try await chat.press("chat-page-act")
        try await until { high(chat) == 222 }
        #expect(chat.asked("visual").count == 2)
    }

    @Test func aComputerOfBeforeIsAskedNothing() async throws {
        let chat = try await chat("<p>x")
        chat.hello = [:]
        chat.begin(with: [Self.turn, Self.answer("a", Self.line)])
        defer { chat.end() }
        try await chat.appear()
        let name = chat.fleet.computerName(chat.host)
        try await until { chat.reads(String(localized: "Update Moonship on \(name) to see this page.")) }
        #expect(chat.asked("visual").isEmpty)
    }

    /// One that ends is loaded once more, and then says that it stopped, until the person tries it again.
    @Test func aPageThatEndsTwiceSaysSo() async throws {
        let chat = try await chat("<div style=height:200px>x</div>")
        defer { chat.end() }
        try await chat.appear()
        try await until { web(chat)?.isLoaded == true }
        let first = try #require(web(chat))
        first.webViewWebContentProcessDidTerminate(first.web)
        #expect(!first.isLoaded)
        try await until { first.isLoaded }
        #expect(!chat.reads(VisualPage.Why.stopped.words()))
        first.webViewWebContentProcessDidTerminate(first.web)
        try await until { chat.reads(VisualPage.Why.stopped.words()) }
        #expect(web(chat) == nil)
        try await chat.press("chat-page-act")
        try await until { web(chat)?.isLoaded == true && high(chat) == 200 }
    }

    /// It stands there as it was while its computer is away, from what this device keeps of it.
    @Test func itStandsThereWhileItsComputerIsAway() async throws {
        ChatKeeping.soon = .milliseconds(30)
        let chat = try await chat("<div style=height:210px>x</div>")
        defer { chat.end() }
        try await chat.appear()
        try await until { high(chat) == 210 }
        for _ in 0..<300 where await KeptChats.shared.page(Self.page.file, of: chat.chat, on: chat.host.id) == nil {
            try await Task.sleep(for: .milliseconds(10))
        }
        try await chat.leave()
        await chat.feed.visuals.settled()
        await chat.feed.keeping.settled()
        let asked = chat.asked("visual").count
        chat.startAnew()
        try await chat.appear(ready: false)
        try await until { high(chat) == 210 && web(chat)?.isLoaded == true }
        #expect(chat.asked("visual").count == asked)
        // What changed since is asked for once it is there again, and what is here does not come twice.
        chat.answers["visual"] = #""visual":{"file":"latency-7c1e.html","stamp":"1","same":true}"#
        try await chat.reach()
        try await until { chat.asked("visual").count == asked + 1 }
        #expect(chat.asked("visual").last?["have"] as? String == "1" && high(chat) == 210)
    }

    // MARK: Large

    @Test func aPressOnItsHeadShowsItLarge() async throws {
        let chat = try await chat("<div style=height:200px>x</div>")
        defer { chat.end() }
        try await chat.appear()
        try await until { chat.shows("chat-page") }
        try await chat.press("chat-page")
        #expect(chat.fleet.openPages.map(\.page) == [.visual(Self.page)])
        try await chat.show(ChatVisualPage(host: chat.host, terminal: chat.terminal, page: Self.page))
        try await until { chat.shows("chat-page-large") }
        try await chat.leavePage()
    }

    /// It comes large also where no answer in sight shows it, and while the chat under it is not in front.
    @Test func largeItComesByItself() async throws {
        let page = DrawnPage(file: "table-0b1c.html", title: "By month")
        let chat = try await chat("<p>x", said: [Self.turn, Self.answer("a", "Nothing is drawn here.")])
        chat.answers["visual " + page.file] = try Self.told("<p>y", file: page.file)
        defer { chat.end() }
        try await chat.appear()
        try await until { chat.reads("Nothing is drawn here.") }
        chat.feed.hide(.page, true)
        try await chat.show(ChatVisualPage(host: chat.host, terminal: chat.terminal, page: page))
        try await until { chat.shows("chat-page-large") }
        #expect(chat.asked("visual").map { $0["file"] as? String } == [page.file])
        try await chat.leavePage()
    }

    /// Where an answer is shown without its pages, the card of one says where it is to be seen.
    @Test func whereNoneIsDrawnItsCardSaysWhereItIs() async throws {
        let chat = try await chat("<p>x"), name = "workbench"
        defer { chat.end() }
        try await chat.appear()
        try await chat.show(ChatVisualBlock(page: Self.page).environment(\.chatComputer, name))
        try await until { chat.reads(String(localized: "See this page on \(name).")) }
        #expect(!chat.shows("chat-page-act"))
        try await chat.leavePage()
    }

    @Test(arguments: [
        ("Latency by region", "Latency by region.html"), ("a/b:c?", "a-b-c-.html"), ("..hidden", "hidden.html"), ("  ", "page.html"),
        ("Süre", "Süre.html"),
    ])
    func theFileThatIsSharedHasItsName(title: String, name: String) { #expect(VisualShare.name(title, "html") == name) }

    // MARK: Its colours

    @Test func itHasEveryNameThatAPageIsWrittenWith() {
        let names = [
            "background", "foreground", "card", "card-foreground", "popover", "popover-foreground", "primary", "primary-foreground",
            "secondary", "secondary-foreground", "muted", "muted-foreground", "accent", "accent-foreground", "destructive",
            "destructive-foreground", "success", "warning", "info", "border", "input", "ring", "code-background", "chart-1", "chart-2",
            "chart-3", "chart-4", "chart-5", "chart-6", "radius", "font-sans", "font-mono",
        ]
        for theme in [Theme.dark, .light, .oled] {
            for contrast in [ColorSchemeContrast.standard, .increased] {
                let css = VisualLook(theme, contrast: contrast).css
                for name in names { #expect(css.contains(";--\(name):"), "\(name)") }
                #expect(css.hasPrefix(":root{color-scheme:\(theme.isDark ? "dark" : "light");"))
                // What is small can be read on its ground.
                func color(_ name: String) -> UInt32 {
                    css.components(separatedBy: "--\(name):#").last.flatMap { UInt32($0.prefix(6), radix: 16) } ?? 0
                }
                for name in ["muted-foreground", "destructive", "success", "warning", "info"] {
                    #expect(Theme.contrast(color(name), color("background")) >= (contrast == .increased ? 7 : 4.5) - 0.01, "\(name)")
                }
            }
        }
        #expect(VisualLook(.dark, contrast: .standard, letters: 3).zoom == 1.6)
    }
}

/// The pages this device keeps with a conversation.
@MainActor @Suite(.serialized) struct KeptPagesTests {
    @Test func theyAreSealedAndGoWithTheirComputer() async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        defer { try? FileManager.default.removeItem(at: folder) }
        let chats = KeptChats(folder: folder, keyName: "chats-key.test"), home = UUID()
        let page = VisualPage.Drawn(stamp: "s1", html: "<p>The key is under the mat.", runs: false, sealed: true)
        #expect(await chats.page("a.html", of: "talk", on: home) == nil)
        await chats.keep(page, of: "a.html", in: "talk", on: home)
        #expect(await chats.page("a.html", of: "talk", on: home) == page)
        #expect(await chats.page("b.html", of: "talk", on: home) == nil)
        #expect(await chats.page("a.html", of: "other", on: home) == nil)
        let heights = ["a.html": VisualHeights(stamp: "s1", by: ["361 100": 240])]
        await chats.keep(heights, in: "talk", on: home)
        #expect(await chats.heights(of: "talk", on: home) == heights)
        // Neither its words nor its name are on the disk to be read.
        let files = (FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil)?.allObjects as? [URL] ?? [])
            .filter { !$0.hasDirectoryPath }
        #expect(files.count == 2 && !files.contains { $0.path.contains("a.html") })
        for file in files { #expect(try Data(contentsOf: file).range(of: Data("mat".utf8)) == nil) }
        // Another page's file in its place is not taken for it.
        let own = try #require(files.first { $0.deletingLastPathComponent().lastPathComponent == "pages" })
        try FileManager.default.copyItem(at: own, to: own.deletingLastPathComponent().appending(path: KeptChats.name("b.html")))
        #expect(await chats.page("b.html", of: "talk", on: home) == nil)
        try await chats.forget(home)
        #expect(await chats.page("a.html", of: "talk", on: home) == nil)
        await chats.keep(page, of: "a.html", in: "talk", on: home)
        #expect(!FileManager.default.fileExists(atPath: folder.appending(path: home.uuidString).path))
    }

    @Test func thoseDrawnLongestAgoGoFirst() async throws {
        let folder = URL.temporaryDirectory.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        defer { try? FileManager.default.removeItem(at: folder) }
        let chats = KeptChats(folder: folder, keyName: "chats-key.test"), home = UUID()
        let large = String(repeating: "x", count: KeptChats.pages / 3)
        for at in 1...4 {
            await chats.keep(.init(stamp: "\(at)", html: large), of: "\(at).html", in: "talk", on: home)
            try await Task.sleep(for: .milliseconds(20))
        }
        #expect(await chats.page("1.html", of: "talk", on: home) == nil)
        #expect(await chats.page("4.html", of: "talk", on: home)?.stamp == "4")
    }
}
