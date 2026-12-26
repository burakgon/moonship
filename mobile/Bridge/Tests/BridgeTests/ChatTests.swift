import Foundation
import Testing

@testable import MoonshipBridge

private let env = ProcessInfo.processInfo.environment

private func line(_ json: String) -> [String: ChatValue] {
    ChatValue(try! JSONSerialization.jsonObject(with: Data(json.utf8))).object ?? [:]
}

/// The contract's lines, applied without a computer.
@MainActor @Suite struct ChatLines {
    @Test func aTerminalGoesOnAsAChatByTag60() throws {
        #expect(try Request.asChat(7).encode() == Data([5, 0, 0, 0, 60, 7, 0, 0, 0]))
    }

    @Test func theComputerNamesItsChatAgentsAndOneWithoutTheFieldHasNone() throws {
        let with =
            #"{"version":1,"workspaces":[],"agents":["claude"],"sharedWorkspaces":true,"workspaceTasks":true,"taskAgents":["claude","agy"],"chatAgents":["claude","antigravity"]}"#
        #expect(
            try JSONDecoder().decode(ProjectCatalog.self, from: Data(with.utf8)).chatAgents == [
                "claude", "antigravity",
            ])
        let before = #"{"version":1,"workspaces":[],"agents":["claude"]}"#
        #expect(try JSONDecoder().decode(ProjectCatalog.self, from: Data(before.utf8)).chatAgents.isEmpty)
    }

    @Test func aPhoneAsksForAChatAsAPersonNotAProgramInATerminal() throws {
        // Tag 59, the Terminal, then inside: 0. Nine bytes after the length.
        #expect(try Request.chat(0x0102_0304).encode() == Data([9, 0, 0, 0, 59, 4, 3, 2, 1, 0, 0, 0, 0]))
    }

    @Test func itemsStandByTheirMomentAndASetReplacesItsOwnId() {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        chat.apply(line(#"{"hello":1,"chat":"c","epoch":"e1","agent":"claude","name":"Claude Code","folder":"/o"}"#))
        chat.apply(
            line(
                #"{"n":3,"set":[{"id":"b","kind":"text","at":2,"text":"second"},{"id":"a","kind":"user","at":1,"text":"first"}]}"#
            ))
        chat.apply(line(#"{"n":4,"set":[{"id":"c","kind":"text","at":1.5,"text":"between"}]}"#))
        #expect(chat.items.map(\.id) == ["a", "c", "b"])
        chat.apply(line(#"{"n":5,"set":[{"id":"a","kind":"user","at":1,"text":"first, sent","state":"sent"}]}"#))
        #expect(chat.items.map(\.id) == ["a", "c", "b"])
        #expect(chat.item("a")?.text == "first, sent")
        #expect(chat.n == 5 && chat.hello?.agent == "claude")
        chat.apply(line(#"{"n":6,"gone":["c"]}"#))
        #expect(chat.items.map(\.id) == ["a", "b"])
    }

    @Test func growthAppendsOnlyWhereTheLengthsAgree() {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        chat.apply(line(#"{"hello":1,"epoch":"e1"}"#))
        chat.apply(line(#"{"n":1,"set":[{"id":"t","kind":"text","at":1,"text":"📏 I","open":true}]}"#))
        // An emoji is two UTF-16 units: the held text is 4 long.
        chat.apply(line(#"{"n":2,"grow":{"id":"t","from":4,"text":"’ll measure"}}"#))
        #expect(chat.item("t")?.text == "📏 I’ll measure")
        chat.apply(line(#"{"n":3,"grow":{"id":"t","from":99,"text":"lost"}}"#))
        #expect(chat.item("t")?.text == "📏 I’ll measure")
        chat.apply(line(#"{"n":4,"set":[{"id":"s","kind":"step","at":2,"out":"a\n"}]}"#))
        chat.apply(line(#"{"n":5,"grow":{"id":"s","from":2,"out":"b\n"}}"#))
        #expect(chat.item("s")?["out"]?.string == "a\nb\n")
    }

    /// Words that come to an item change nothing else: who draws them is told so, and once for
    /// all the lines that came together.
    @Test func wordsThatComeAreToldApartFromEveryOtherChange() {
        let chat = ChatSession(terminal: 1, app: "test", by: "phone")
        var (changes, growth) = (0, [Set<String>]())
        chat.onChange = { changes += 1 }
        say(#"{"n":1,"set":[{"id":"a","kind":"text","at":1,"text":"One"},{"id":"b","kind":"step","at":2}]}"#, to: chat)
        say(#"{"n":2,"grow":{"id":"a","from":3,"text":" two"}}"#, to: chat)
        #expect(changes == 2)
        chat.onGrowth = { growth.append($0) }
        say(#"{"n":3,"grow":{"id":"a","from":7,"text":" three"}}"#, #"{"n":4,"grow":{"id":"b","out":"x"}}"#, to: chat)
        #expect(changes == 2 && growth == [["a"], ["b"]] && chat.n == 4 && chat.items[0].text == "One two three")
        // With anything else beside it, it is a change.
        say(#"{"n":5,"grow":{"id":"a","from":13,"text":"."},"state":{"phase":"quiet"}}"#, to: chat)
        #expect(changes == 3 && growth.count == 2 && chat.items[0].text == "One two three.")
    }

    @Test func whatIsAskedOfAConversationInItsTerminalNamesIt() {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        #expect(chat.asking(["do": "stop"], key: "k1").keys.sorted() == ["do", "key"])
        chat.meant = "s1"
        #expect(chat.asking(["do": "send", "text": "Go on"], key: "k2")["for"] as? String == "s1")
    }

    @Test func anotherEpochDropsWhatWasHeld() {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        chat.apply(line(#"{"hello":1,"epoch":"e1"}"#))
        chat.apply(line(#"{"n":7,"set":[{"id":"a","kind":"user","at":1,"text":"old"}]}"#))
        chat.apply(line(#"{"hello":1,"epoch":"e1"}"#))
        #expect(chat.items.count == 1 && chat.n == 7)
        chat.apply(line(#"{"hello":1,"epoch":"e2"}"#))
        #expect(chat.items.isEmpty && chat.n == 0 && chat.epoch == "e2")
    }

    @Test func theStateAndTheEndOfTheFirstPart() {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        chat.apply(line(#"{"hello":1,"epoch":"e1"}"#))
        chat.apply(
            line(
                #"{"n":2,"state":{"phase":"asking","asks":["i40"],"queue":["i44"],"can":["stop","queue"],"form":"chat","later":1}}"#
            ))
        #expect(chat.state?.phase == "asking" && chat.state?.asks == ["i40"] && chat.state?.queue == ["i44"])
        #expect(chat.state?.can == ["stop", "queue"] && !chat.ready)
        chat.apply(line(#"{"ready":true,"n":2}"#))
        #expect(chat.ready)
    }

    /// Items `from` to `to` of a conversation in one turn, which is its first item.
    private func part(_ from: Int, _ to: Int) -> String {
        (from...to).map { k in
            k == 1
                ? #"{"id":"i1","kind":"turn","at":1,"began":5}"#
                : #"{"id":"i\#(k)","kind":"step","at":\#(k),"verb":"run","state":"done","turn":"i1"}"#
        }.joined(separator: ",")
    }

    private func say(_ lines: String..., to chat: ChatSession) { for one in lines { chat.apply(line(one)) } }

    /// What the chat asks next, once `act` has it ask.
    private func asked(_ what: String, of chat: ChatSession) async throws -> (key: String, line: [String: Any]) {
        for _ in 0..<1000 {
            for key in chat.waiting.reversed() {
                if let line = chat.requests[key]?.line, line["do"] as? String == what { return (key, line) }
            }
            await Task.yield()
        }
        throw BridgeFailure.timeout
    }

    /// A page is asked for and answered; the item it was asked for from.
    private func page(_ items: String, more: Bool, part: String = "", to chat: ChatSession) async throws -> String? {
        let older = Task { try await chat.older() }
        let (key, line) = try await asked("page", of: chat)
        #expect(line["folded"] as? Bool == true)
        say(#"{"re":"\#(key)","ok":true,"items":[\#(items)],"more":\#(more)\#(part)}"#, to: chat)
        try await older.value
        return line["before"] as? String
    }

    @Test func aPageIsAskedForFromThePartHeldWithoutAGapWhateverOlderCame() async throws {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        let hello = #"{"hello":1,"chat":"c","epoch":"e1","agent":"claude","name":"Claude Code","folder":"/f"}"#
        // The last ones, the turn they came in, and a question from before.
        let ask = #"{"id":"i9","kind":"ask","at":9,"state":"open","turn":"i1"}"#
        say(hello, #"{"n":8,"set":[\#(part(1, 1)),\#(ask),\#(part(961, 1000))]}"#, to: chat)
        #expect(chat.floor == nil, "No part is here whole yet.")
        say(#"{"n":9,"ready":true}"#, to: chat)
        #expect(chat.first?.id == "i961" && chat.more && chat.items.count == 42)
        let (turn, last) = (try #require(chat.item("i1")), try #require(chat.item("i961")))
        #expect(!chat.follows(turn) && chat.follows(last))
        // Told anew the turn and the question are held, and the part begins where it began.
        say(
            #"{"n":10,"set":[{"id":"i1","kind":"turn","at":1,"began":5,"files":3}]}"#,
            #"{"n":11,"set":[{"id":"i9","kind":"ask","at":9,"state":"answered","turn":"i1"}]}"#, to: chat)
        #expect(chat.first?.id == "i961" && chat.item("i1")?["files"]?.int == 3)
        #expect(chat.item("i9")?.state == "answered")
        // One from between that nothing here lies in comes with its page; what waits or
        // goes on is held at once.
        say(#"{"n":12,"set":[\#(part(500, 500))]}"#, to: chat)
        #expect(chat.item("i500") == nil && chat.n == 12)
        say(
            #"{"n":13,"set":[{"id":"i600","kind":"user","at":600,"state":"waiting"},"#
                + #"{"id":"i601","kind":"step","at":601,"state":"doing","turn":"i1"}]}"#, to: chat)
        #expect(chat.items.prefix(5).map(\.id) == ["i1", "i9", "i600", "i601", "i961"])
        #expect(chat.first?.id == "i961")
        #expect(try await page(part(901, 960), more: true, to: chat) == "i961")
        #expect(chat.first?.id == "i901" && chat.items.count == 104)
        // A connection that comes back brings what changed, and the part begins where it did.
        say(
            hello, #"{"n":14,"set":[\#(part(1, 1)),\#(part(1001, 1050))]}"#, #"{"n":14,"ready":true}"#, to: chat)
        #expect(chat.first?.id == "i901" && chat.more)
        #expect(try await page(part(1, 900), more: false, to: chat) == "i901")
        #expect(chat.first?.id == "i1" && !chat.more && chat.items.count == 1050)
        #expect(chat.follows(turn))
        #expect(zip(chat.items, chat.items.dropFirst()).allSatisfy { $0.at < $1.at })
        // With nothing left before it what is put in at the very front is held.
        say(#"{"n":15,"set":[{"id":"i1-task","kind":"note","at":0.5}]}"#, to: chat)
        #expect(chat.items.first?.id == "i1-task" && chat.first?.id == "i1-task")
        // Another epoch has a first part of its own: of fewer items than were asked for
        // there are no others.
        say(hello.replacing("e1", with: "e2"), to: chat)
        #expect(chat.floor == nil && chat.more)
        say(#"{"n":1,"set":[\#(part(1, 39))]}"#, #"{"n":1,"ready":true}"#, to: chat)
        #expect(chat.first?.id == "i1" && !chat.more)
        // An older computer leaves the turn out of it: told anew it is held, as what is
        // here lies in it.
        say(
            hello.replacing("e1", with: "e3"), #"{"n":1,"set":[\#(part(961, 1000))]}"#, #"{"n":1,"ready":true}"#,
            #"{"n":2,"set":[\#(part(1, 1))]}"#, to: chat)
        #expect(chat.items.first?.id == "i1" && chat.first?.id == "i961")
    }

    @Test func aTurnToldFoldedLacksItsStepsUntilAllOfThemCame() async throws {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        func turn(_ id: String, _ at: Int) -> String { #"{"id":"\#(id)","kind":"turn","at":\#(at),"end":"done"}"# }
        func text(_ at: Int, _ turn: String) -> String {
            #"{"id":"w\#(at)","kind":"text","at":\#(at),"turn":"\#(turn)","text":"Done."}"#
        }
        func step(_ at: Int, _ turn: String) -> String {
            #"{"id":"s\#(at)","kind":"step","at":\#(at),"turn":"\#(turn)","verb":"run","state":"done"}"#
        }
        func lacks(_ id: String) throws -> Bool { chat.lacks(try #require(chat.item(id))) }
        func answer(_ key: String, _ items: String..., more: Bool) {
            say(#"{"re":"\#(key)","ok":true,"items":[\#(items.joined(separator: ","))],"more":\#(more)}"#, to: chat)
        }
        say(
            #"{"hello":1,"epoch":"e1","part":{"from":7,"more":true,"left":{"t2":3}}}"#,
            #"{"n":9,"set":[\#(turn("t2", 7)),\#(text(11, "t2"))]}"#, #"{"n":9,"ready":true}"#, to: chat)
        #expect(try lacks("t2") && chat.more && chat.left == ["t2": 3] && chat.first?.id == "t2")
        // A page brings the turn before it, folded as well.
        let before = try await page(
            "\(turn("t1", 1)),\(text(5, "t1"))", more: false,
            part: #","part":{"from":1,"more":false,"left":{"t1":3}}"#, to: chat)
        #expect(before == "t2" && chat.left == ["t1": 3, "t2": 3] && !chat.more && chat.items.count == 4)
        // It is whole with the last of the answers, its latest part first.
        let whole = Task { try await chat.whole(turn: "t2") }
        let late = try await asked("page", of: chat)
        #expect(late.line["turn"] as? String == "t2" && late.line["before"] == nil)
        answer(late.key, step(10, "t2"), text(11, "t2"), more: true)
        let early = try await asked("page", of: chat)
        #expect(try lacks("t2") && early.line["before"] as? String == "s10" && chat.items.count == 4)
        answer(early.key, turn("t2", 7), step(8, "t2"), step(9, "t2"), more: false)
        try await whole.value
        #expect(try !lacks("t2") && chat.items.map(\.at) == [1, 5, 7, 8, 9, 10, 11])
        // One that runs, and began before what is told of it, stands over that; ended,
        // its beginning is asked for.
        say(
            #"{"hello":1,"epoch":"e2","part":{"from":30,"more":true,"left":{}}}"#,
            #"{"n":3,"set":[{"id":"t3","kind":"turn","at":20},\#(step(30, "t3"))]}"#, #"{"n":3,"ready":true}"#, to: chat)
        #expect(chat.items.map(\.id) == ["t3", "s30"] && chat.first?.id == "s30")
        #expect(try !lacks("t3"))
        say(#"{"n":4,"set":[\#(turn("t3", 20))]}"#, to: chat)
        #expect(try lacks("t3") && chat.left.isEmpty)
        let rest = Task { try await chat.whole(turn: "t3") }
        answer(try await asked("page", of: chat).key, turn("t3", 20), step(21, "t3"), step(30, "t3"), more: false)
        try await rest.value
        #expect(try !lacks("t3") && chat.first?.id == "t3")
    }

    @Test func aPageAskedForInAnEpochBeforeMovesNothing() async throws {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        func first(_ epoch: String, _ from: Int, _ to: Int) {
            say(
                #"{"hello":1,"chat":"c","epoch":"\#(epoch)"}"#, #"{"n":2,"set":[\#(part(from, to))]}"#,
                #"{"n":2,"ready":true}"#, to: chat)
        }
        first("e1", 101, 140)
        let older = Task { try await chat.older() }
        let key = try await asked("page", of: chat).key
        // The program behind it began anew before it answered, and the page is asked for
        // again: up to where the part began then.
        first("e2", 961, 1000)
        say(#"{"re":"\#(key)","ok":true,"items":[\#(part(41, 100))],"more":true}"#, to: chat)
        try await older.value
        #expect(chat.first?.id == "i961" && chat.more && chat.items.count == 40)
    }

    @Test func whatGrowsFarBeforeIsAskedForOnceAndHeldWhereItGoesOn() async throws {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        func answer(_ item: String) async throws {
            let key = try await asked("item", of: chat).key
            say(#"{"re":"\#(key)","ok":true,"item":\#(item)}"#, to: chat)
            for _ in 0..<100 { await Task.yield() }
        }
        say(
            #"{"hello":1,"chat":"c","epoch":"e1"}"#, #"{"n":2,"set":[\#(part(961, 1000))]}"#,
            #"{"n":2,"ready":true}"#, to: chat)
        // What a sub-agent writes there comes with its page.
        say(#"{"n":3,"grow":{"id":"i500","from":3,"text":"more"}}"#, to: chat)
        try await answer(#"{"id":"i500","kind":"text","at":500,"text":"So more","in":"i400"}"#)
        say(#"{"n":4,"grow":{"id":"i500","from":7,"text":"!"}}"#, to: chat)
        for _ in 0..<100 { await Task.yield() }
        #expect(chat.item("i500") == nil && chat.items.first?.id == "i961" && chat.waiting.isEmpty)
        // A server that was started there still runs: it is told of over the composer.
        say(#"{"n":5,"grow":{"id":"i600","from":3,"out":"up"}}"#, to: chat)
        try await answer(
            #"{"id":"i600","kind":"step","at":600,"state":"doing","background":true,"out":"It is up"}"#)
        say(#"{"n":6,"grow":{"id":"i600","from":8,"out":"!"}}"#, to: chat)
        #expect(chat.item("i600")?["out"]?.string == "It is up!" && chat.first?.id == "i961")
    }
}

/// A real `moonship chat --play` on the test computer, over a real Bridge.
@MainActor @Suite(.enabled(if: env["MS_TEST_PORT"] != nil && env["MS_TEST_CHAT"] == "1"))
struct ChatOverABridge {
    private func script() -> String {
        URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appending(path: "crates/moonship/tests/chat/play/orbit.jsonl").path
    }

    private func until(_ seconds: Int = 20, _ condition: () -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(seconds)
        while !condition() {
            guard ContinuousClock.now < deadline else { throw BridgeFailure.timeout }
            try await Task.sleep(for: .milliseconds(20))
        }
    }

    @Test func aPlayedChatArrivesGrowsAnswersOnceAndComesBack() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let bin = try #require(env["MS_TEST_BIN"])
        let opened = try await link.session.run(
            "'\(bin)' open -- '\(bin)' chat --play " + Shell.quote(script()))
        let id = try #require(
            TerminalID(String(decoding: opened, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)))
        // The Sidebar names it a chat.
        try await link.wait { link.sidebar?.chats[id] != nil }
        let chat = ChatSession(terminal: id, app: "iphone test", by: "Test iPhone")
        try chat.connect(link.client)
        try await until { chat.ready }
        #expect(chat.hello?.agent == "claude" && chat.hello?.name == "Claude Code")
        #expect(chat.item("i1")?.text == "Skip the frames nothing changed in")
        // Growth arrives whole, and the step's output with it.
        try await until { chat.item("i16")?.open == false }
        #expect(chat.item("i16")?.text == "📏 I’ll measure the frames a hidden pane draws, then compare both builds.")
        try await until(30) { chat.state?.asks.contains("i22") == true }
        // The first answer counts; a second one is told whose did.
        try await chat.request(["do": "answer", "ask": "i22", "choice": "allow"])
        try await until { chat.item("i22")?["answer"]?["by"]?.string == "Test iPhone" }
        await #expect(throws: ChatFailure.refused("Test iPhone answered it already.")) {
            try await chat.request(["do": "answer", "ask": "i22", "choice": "deny"])
        }
        // Lost and back: only what changed since comes, and nothing is lost.
        let held = chat.items.map(\.id)
        let epoch = chat.epoch
        chat.disconnect()
        try chat.connect(link.client)
        try await until { chat.ready }
        #expect(chat.epoch == epoch)
        #expect(Array(chat.items.map(\.id).prefix(held.count)) == held)
        // Older items page in before the first held.
        try await chat.older(count: 5)
        #expect(chat.items.first?.id == "i1")
        try await until(30) { chat.state?.asks.contains("i24") == true }
        try await chat.request(["do": "answer", "ask": "i24", "answers": ["q1": ["keep"], "q2": ["tabs"]]])
        try await until(30) { chat.item("i26") != nil }
        #expect(chat.item("i25")?.text.contains("**0 frames**") == true)
    }
}

/// With the engine's stand-in for Claude Code on the computer (MS_TEST_CHAT_AGENT=1).
@MainActor @Suite(.enabled(if: env["MS_TEST_PORT"] != nil && env["MS_TEST_CHAT_AGENT"] == "1"))
struct ChatWithAnAgentOverABridge {
    private func until(_ seconds: Int = 20, _ condition: () -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(seconds)
        while !condition() {
            guard ContinuousClock.now < deadline else { throw BridgeFailure.timeout }
            try await Task.sleep(for: .milliseconds(20))
        }
    }

    /// "A message you write without a connection waits on the phone and is
    /// sent once": written while the connection is gone, it goes when the
    /// connection is back; and when the app was closed in between, the new
    /// one sends it again with the same key and the chat takes it once.
    @Test func aMessageWrittenWithoutAConnectionGoesOnceAlsoAfterTheAppWasClosed() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let bin = try #require(env["MS_TEST_BIN"])
        // A real chat, with the engine's stand-in for Claude Code.
        let opened = try await link.session.run("'\(bin)' open -- '\(bin)' chat --agent claude")
        let id = try #require(
            TerminalID(String(decoding: opened, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)))
        try await link.wait { link.sidebar?.chats[id] != nil }
        func sent(_ chat: ChatSession, _ text: String) -> Int {
            chat.items.filter { $0.kind == "user" && $0.text == text }.count
        }

        // Written while the connection is gone: it waits, then goes once.
        let first = ChatSession(terminal: id, app: "iphone test", by: "Test iPhone")
        try first.connect(link.client)
        try await until { first.ready }
        first.disconnect()
        let waiting = Task { try await first.request(["do": "send", "text": "Written offline"], key: "offline-1") }
        try await Task.sleep(for: .milliseconds(500))
        try first.connect(link.client)
        _ = try await waiting.value
        try await until { sent(first, "Written offline") == 1 }

        // Written while gone, and the app closed before the connection came back: the
        // phone kept it with its key, and the app started again, on a connection of its
        // own, sends it once more; twice even, as a restart that lost the answer would.
        first.disconnect()
        let lost = Task { try await first.request(["do": "send", "text": "Kept on the phone"], key: "offline-2") }
        try await Task.sleep(for: .milliseconds(300))
        lost.cancel()
        link.stop()
        let relaunched = try await Link.connect()
        defer { relaunched.stop() }
        try await relaunched.wait { relaunched.sidebar?.chats[id] != nil }
        let again = ChatSession(terminal: id, app: "iphone test", by: "Test iPhone")
        try again.connect(relaunched.client)
        try await until { again.ready }
        _ = try await again.request(["do": "send", "text": "Kept on the phone"], key: "offline-2")
        _ = try await again.request(["do": "send", "text": "Kept on the phone"], key: "offline-2")
        _ = try await again.request(["do": "send", "text": "Written offline"], key: "offline-1")
        try await until { sent(again, "Kept on the phone") >= 1 }
        try await Task.sleep(for: .seconds(1))
        #expect(sent(again, "Kept on the phone") == 1)
        #expect(sent(again, "Written offline") == 1)
    }
}
