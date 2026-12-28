import Foundation
import Testing

@testable import MoonshipBridge

/// What a sub-agent said and did, opened as a conversation of its own.
@MainActor @Suite struct ChatWithinTests {
    private func line(_ object: [String: Any]) -> [String: ChatValue] { ChatValue(object).object ?? [:] }

    private func told(_ chat: ChatSession, set items: [[String: Any]], _ more: [String: Any] = [:]) {
        chat.apply(line(["n": chat.n + 1, "set": items].merging(more) { $1 }))
    }

    private let hello: [String: Any] = ["hello": 1, "chat": "c", "epoch": "e1", "agent": "claude", "name": "Claude Code", "folder": "/orbit"]

    /// A sub-agent at work for step `a`, in a conversation that goes on in its Terminal or in a chat of its own.
    private func session(follows: Bool = true, _ step: [String: Any] = [:]) -> ChatSession {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        chat.connected = true
        chat.apply(line(follows ? hello.merging(["follows": true]) { $1 } : hello))
        told(
            chat,
            set: [
                ["id": "u", "kind": "user", "at": 1, "text": "Count the tests"],
                ["id": "t", "kind": "turn", "at": 2, "began": 1000], agent(step),
                ["id": "x", "kind": "text", "at": 4, "turn": "t", "text": "A sub-agent counts them."],
            ])
        chat.apply(line(["n": chat.n, "ready": true, "state": ["phase": "working"]]))
        return chat
    }

    private func agent(_ more: [String: Any] = [:]) -> [String: Any] {
        [
            "id": "a", "kind": "step", "verb": "agent", "at": 3, "turn": "t", "what": "Count the tests", "state": "doing", "began": 5000,
            "background": true, "agent": ["type": "Explore", "opens": true, "task": "Count every test of the par"],
        ].merging(more) { $1 }
    }

    /// The next request that no test has answered yet, which has to be of this.
    private func asked(_ what: String, of chat: ChatSession) async throws -> (key: String, line: [String: Any]) {
        for _ in 0..<2000 {
            if let one = chat.requests.first(where: { $0.value.line["do"] as? String == what }) { return (one.key, one.value.line) }
            await Task.yield()
            try await Task.sleep(for: .milliseconds(1))
        }
        Issue.record("\(what) was not asked for")
        throw CancellationError()
    }

    private func answers(_ key: String, _ more: [String: Any], to chat: ChatSession) { chat.apply(line(["re": key].merging(more) { $1 })) }

    /// Its page and the whole of its step are asked for, and come.
    private func opens(
        _ chat: ChatSession, _ items: [[String: Any]], more: Bool = false, whole: [String: Any] = [:]
    ) async throws -> ChatSession {
        let side = chat.inside(.init("a"))
        try await comes(chat, items, more: more, whole: whole)
        try await until { side.ready }
        return side
    }

    private func comes(_ chat: ChatSession, _ items: [[String: Any]], more: Bool = false, whole: [String: Any] = [:]) async throws {
        let page = try await asked("page", of: chat)
        #expect(page.line["in"] as? String == "a" && page.line["before"] == nil)
        answers(page.key, ["items": items, "more": more], to: chat)
        let item = try await asked("item", of: chat)
        #expect(item.line["id"] as? String == "a")
        answers(item.key, ["item": agent(whole)], to: chat)
    }

    private func until(_ holds: () -> Bool) async throws {
        for _ in 0..<2000 where !holds() { try await Task.sleep(for: .milliseconds(1)) }
        #expect(holds())
    }

    private func ran(_ id: String, _ at: Double, _ state: String = "done") -> [String: Any] {
        ["id": id, "kind": "step", "verb": "run", "what": "cargo test", "at": at, "in": "a", "turn": "t", "state": state]
    }

    private func said(_ id: String, _ at: Double, _ words: String) -> [String: Any] {
        ["id": id, "kind": "text", "at": at, "in": "a", "turn": "t", "text": words]
    }

    @Test func whatASubAgentDidStandsUnderWhatItWasGivenAsATurnOfItsOwn() async throws {
        let chat = session()
        let task = "Count every test of the parser, and say which are slow."
        let side = try await opens(
            chat, [ran("s1", 3.1), said("w1", 3.2, "The parser has 41.")], whole: ["agent": ["type": "Explore", "task": task]])
        #expect(side.items.map(\.id) == ["a-given", "a", "s1", "w1"])
        #expect(side.items[0].text == task && side.items[0].sender == "Claude Code" && side.items[0].turn == nil)
        #expect(side.items[1].kind == "turn" && side.items[1]["end"] == nil && side.items[1]["began"]?.int == 5000)
        #expect(side.items[2...].allSatisfy { $0.turn == "a" && $0["in"] == nil })
        #expect(side.state?.phase == "working" && side.state?.now?.text == "Working" && side.state?.now?.since == 5000)
        #expect(side.hello?.name == "Claude Code" && !side.more)
        // The conversation has none of it.
        #expect(chat.items.map(\.id) == ["u", "t", "a", "x"])
        #expect(chat.inside(.init("a")) === side && side.inside(.init("a")) === side)
    }

    @Test func whatComesToItIsToldThereAlone() async throws {
        let chat = session()
        let side = try await opens(chat, [ran("s1", 3.1, "doing")])
        #expect(side.state?.now?.item == "s1")
        var (changes, growth, outer) = (0, [Set<String>](), 0)
        side.onChange = { changes += 1 }
        side.onGrowth = { growth.append($0) }
        told(chat, set: [ran("s1", 3.1), said("w1", 3.2, "The parser")])
        #expect(side.items.map(\.id) == ["a-given", "a", "s1", "w1"] && side.item("s1")?.state == "done" && changes == 1)
        #expect(chat.items.map(\.id) == ["u", "t", "a", "x"])
        chat.onGrowth = { _ in outer += 1 }
        chat.apply(line(["n": 9, "grow": ["id": "w1", "from": 10, "text": " has 41."]]))
        #expect(side.item("w1")?.text == "The parser has 41." && growth == [["w1"]] && changes == 1 && outer == 0)
        // What another one does is not its own, and nothing asks for that.
        told(chat, set: [["id": "o1", "kind": "text", "at": 4.1, "in": "b", "text": "Other"]])
        #expect(side.items.count == 4 && chat.items.count == 4 && chat.requests.isEmpty)
        chat.apply(line(["n": 11, "gone": ["s1"]]))
        #expect(side.items.map(\.id) == ["a-given", "a", "w1"])
        // Nobody looks any more.
        chat.leaves(.init("a"))
        told(chat, set: [said("w2", 3.3, "And 3 are slow.")])
        #expect(side.items.count == 3 && chat.items.count == 4)
    }

    @Test func whatWentOnInALaterStepIsReadThere() async throws {
        let chat = session()
        let side = try await opens(chat, [ran("s1", 3.1, "doing"), said("w1", 3.2, "The parser has 41.")])
        // It was given more: what goes on belongs to the step that told it that.
        told(
            chat,
            set: [
                agent(["id": "b", "at": 5]), ran("s1", 5.1, "doing").merging(["in": "b"]) { $1 }, agent(["does": ["text": "Read a.rs"]]),
            ])
        #expect(side.items.map(\.id) == ["a-given", "a", "w1"] && side.state?.now?.text == "Read a.rs")
        #expect(chat.items.map(\.id) == ["u", "t", "a", "x", "b"])
    }

    @Test func inAnOwnChatItsItemsAreBothTheChatsAndItsOwn() async throws {
        let chat = session(follows: false)
        told(chat, set: [ran("s1", 3.1), said("w1", 3.2, "The parser")])
        let side = chat.inside(.init("a"))
        // What the chat has of it stands there at once.
        #expect(side.items.map(\.id) == ["a-given", "a", "s1", "w1"] && !side.ready)
        _ = try await asked("page", of: chat)
        // What is told meanwhile is newer than the page.
        told(chat, set: [said("w1", 3.2, "The parser has")])
        try await comes(chat, [said("w0", 3.05, "First I look."), ran("s1", 3.1), said("w1", 3.2, "The parser")])
        try await until { side.ready }
        #expect(side.items.map(\.id) == ["a-given", "a", "w0", "s1", "w1"])
        chat.apply(line(["n": 9, "grow": ["id": "w1", "from": 14, "text": " 41."]]))
        #expect(chat.item("w1")?.text == "The parser has 41." && chat.item("w1")?["in"]?.string == "a")
        #expect(side.item("w1")?.text == "The parser has 41." && side.item("w1")?["in"] == nil)
    }

    @Test func itsReportStandsAtItsEndUnlessItSaidThatLast() async throws {
        let chat = session()
        let side = try await opens(chat, [ran("s1", 3.1), said("w1", 3.2, "I look at the parser.")])
        told(chat, set: [agent(["state": "done", "ms": 9000, "came": "41 tests", "out": "41 tests, 3 of them slow.\n"])])
        #expect(side.items.map(\.id) == ["a-given", "a", "s1", "w1", "a-end"])
        #expect(side.items.last?.text == "41 tests, 3 of them slow." && side.items[1]["end"]?.string == "done" && side.items[1]["ms"]?.int == 9000)
        #expect(side.state?.phase == "quiet" && side.state?.now == nil)
        told(chat, set: [said("w2", 3.3, "All counted.\n\n41 tests, 3 of them slow.")])
        #expect(side.items.map(\.id) == ["a-given", "a", "s1", "w1", "w2"])
        // It goes on, and fails.
        told(chat, set: [agent()])
        #expect(side.items[1]["end"] == nil && side.state?.phase == "working")
        told(chat, set: [agent(["state": "failed", "why": "You've hit your weekly limit · resets 9pm"])])
        #expect(side.items.last?.kind == "note" && side.items.last?["tone"]?.string == "bad" && side.items.last?.text.hasPrefix("You've hit") == true)
        told(chat, set: [agent(["state": "stopped"])])
        #expect(side.items.map(\.id) == ["a-given", "a", "s1", "w1", "w2"] && side.items[1]["end"]?.string == "stopped")
    }

    @Test func whatItWasGivenIsSaidOnce() async throws {
        let chat = session(follows: false)
        let task = "Count every test of the parser."
        let side = try await opens(
            chat, [["id": "g", "kind": "user", "at": 3.05, "in": "a", "text": task + "\n", "by": "Claude"], ran("s1", 3.1)],
            whole: ["agent": ["task": task]])
        #expect(side.items.map(\.id) == ["a", "g", "s1"])
    }

    @Test func ofALongOneTheOlderComeBeforeThose() async throws {
        let chat = session()
        let side = try await opens(chat, [ran("s8", 3.8), ran("s9", 3.9)], more: true)
        #expect(side.more && side.floor == 3.8 && side.first?.id == "s8")
        let older = Task { try await side.older() }
        let page = try await asked("page", of: chat)
        #expect(page.line["before"] as? String == "s8" && page.line["in"] as? String == "a" && page.line["count"] as? Int == 40)
        answers(page.key, ["items": [ran("s6", 3.6), ran("s7", 3.7)], "more": false], to: chat)
        try await older.value
        #expect(!side.more && side.floor == nil && side.items.map(\.id) == ["a-given", "a", "s6", "s7", "s8", "s9"])
    }

    @Test func afterALostConnectionItIsAskedForAgain() async throws {
        let chat = session()
        let side = try await opens(chat, [ran("s1", 3.1), ran("s2", 3.2, "doing")])
        chat.disconnect()
        #expect(!side.ready && side.items.count == 4)
        chat.connected = true
        chat.apply(line(hello.merging(["follows": true]) { $1 }))
        chat.apply(line(["n": 9, "ready": true]))
        // What is told before its page comes is newer than that.
        told(chat, set: [ran("s3", 3.3)])
        try await comes(chat, [ran("s2", 3.2), ran("s3", 3.3, "doing"), said("w1", 3.4, "Three.")])
        try await until { side.ready }
        #expect(side.items.map(\.id) == ["a-given", "a", "s2", "s3", "w1"])
        #expect(side.item("s2")?.state == "done" && side.item("s3")?.state == "done")
        // The conversation is counted anew: so is this.
        chat.apply(line(hello.merging(["follows": true, "epoch": "e2"]) { $1 }))
        #expect(!side.items.contains { $0.id == "w1" })
    }

    @Test func whyNothingOfItComesIsSaid() async throws {
        let chat = session()
        let side = chat.inside(.init("a"))
        let page = try await asked("page", of: chat)
        answers(page.key, ["error": "What this sub-agent said and did is no longer on this computer."], to: chat)
        try await until { side.trouble != nil }
        #expect(side.trouble == "What this sub-agent said and did is no longer on this computer.")
        // There is nothing older to look for either.
        #expect(side.ready && !side.more)
        // What it was given and came to is known still.
        #expect(side.items.map(\.id) == ["a-given", "a"])
        side.begins()
        #expect(side.trouble == nil)
        try await comes(chat, [ran("s1", 3.1)])
        try await until { side.items.count == 3 }
    }

    @Test func oneOfAWorkflowsSaysWhatTheWorkflowTellsOfIt() async throws {
        let flow: [String: Any] = [
            "name": "review", "phases": [["title": "Find"], ["title": "Check"]], "done": 1, "of": 2,
            "members": [
                ["id": "m1", "label": "Read the parser", "phase": 0, "state": "done", "ms": 4000, "model": "Haiku 5.5", "came": "Fine."],
                ["id": "m2", "label": "Read the tests", "phase": 0, "state": "doing", "began": 7000, "opens": true],
            ],
        ]
        let chat = session(["workflow": flow, "agent": ["type": "workflow"]])
        let side = chat.inside(.init("a", member: "m2"))
        let page = try await asked("page", of: chat)
        #expect(page.line["member"] as? String == "m2")
        answers(page.key, ["items": [ran("s1", 3.1, "doing").merging(["member": "m2"]) { $1 }]], to: chat)
        answers(try await asked("item", of: chat).key, ["item": agent(["workflow": flow])], to: chat)
        try await until { side.ready }
        #expect(side.work?["what"]?.string == "Read the tests" && side.work?.state == "doing" && side.work?["began"]?.int == 7000)
        #expect(side.items.map(\.id) == ["a", "s1"] && side.state?.phase == "working")
        // What the others of it do is theirs.
        told(chat, set: [ran("s2", 3.2).merging(["member": "m1"]) { $1 }, ran("s3", 3.3)])
        #expect(side.items.map(\.id) == ["a", "s1"])
    }

    @Test func allSubAgentsAreListedAndKeptAsTheyAreTold() async throws {
        let chat = session()
        let ask = Task { try await chat.bringAgents() }
        let list = try await asked("agents", of: chat)
        let nested: [String: Any] = ["id": "n", "kind": "step", "verb": "agent", "in": "a", "at": 3.05, "what": "Look", "state": "done"]
        answers(list.key, ["agents": [agent(["state": "done"]), nested], "more": true], to: chat)
        try await ask.value
        // One of them is held, and told of since.
        #expect(chat.agents?.all.map(\.id) == ["a", "n"] && chat.agents?.all[0].state == "doing" && chat.agents?.more == true)
        #expect(chat.step("n")?["what"]?.string == "Look")
        told(chat, set: [nested.merging(["state": "failed"]) { $1 }, agent(["id": "b", "at": 9])])
        #expect(chat.agents?.all.map(\.id) == ["b", "a", "n"] && chat.agents?.all[2].state == "failed")
        #expect(!chat.items.contains { $0.id == "n" })
        chat.apply(line(hello.merging(["epoch": "e2"]) { $1 }))
        #expect(chat.agents == nil)
    }

    @Test func whatItAsksIsAskedInTheConversationAndSaidHere() async throws {
        let chat = session()
        let side = try await opens(chat, [ran("s1", 3.1, "doing")])
        told(
            chat, set: [["id": "q", "kind": "ask", "of": "run", "at": 5, "in": "a", "turn": "t", "state": "open"]],
            ["state": ["phase": "asking", "asks": ["q"]]])
        #expect(chat.items.last?.id == "q" && side.state?.phase == "asking" && side.state?.asks == ["q"] && side.state?.now == nil)
        told(chat, set: [["id": "q", "kind": "ask", "of": "run", "at": 5, "in": "a", "turn": "t", "state": "answered"]], ["state": ["phase": "working"]])
        #expect(side.state?.phase == "working")
    }
}
