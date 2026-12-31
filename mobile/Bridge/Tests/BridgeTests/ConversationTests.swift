import Foundation
import Testing

@testable import MoonshipBridge

private let hello = Data("MOONBR01".utf8) + Data(0..<28)
private func frame(_ payload: Data) -> Data { Data(little: UInt32(payload.count)) + payload }

/// What a computer answers to `projects conversations`, read by the Bridge:
/// the reply cut in packets of 32 KB, as a long one comes.
@MainActor private func conversations(_ json: String) async throws -> [Conversation] {
    let bridge = Bridge(send: { _ in }, stop: {})
    try bridge.receive(hello)
    let result = Task.immediate { try await bridge.conversations() }
    let reply = frame(Data([18]) + frame(Data(json.utf8)))
    for start in stride(from: 0, to: reply.count, by: 32768) {
        try bridge.receive(Packet.make(2, 1, reply[start..<min(start + 32768, reply.count)]))
    }
    return try await result.value
}

private func row(
    _ agent: String, _ id: String, _ title: String, folder: String = "/w/orbit", used: String = "1797000000000",
    _ more: String = ""
) -> String {
    let quoted = { (text: String) in String(decoding: try! JSONEncoder().encode(text), as: UTF8.self) }
    return #"{"agent":"\#(agent)","id":"\#(id)","title":\#(quoted(title)),"folder":\#(quoted(folder)),"used":\#(used)\#(more)}"#
}

@Test @MainActor func whatAComputerTellsIsReadAndARowThatIsNotWholeIsLeftOut() async throws {
    let rows = [
        row("claude", "a", "Fix \"it\" 🚀", used: "1797000400000", #","chat":true,"running":true,"terminal":3,"later":1"#),
        row("codex", "b", ""),
        row("codex", "c", "Bad\u{1b}[2J"),
        row("other", "d", "Of an agent the app does not know"),
        row("claude", "e", "No time", used: "-5"),
        row("claude", "f", "Terminal none", #","terminal":0"#),
        row("claude", "g", "Somewhere", folder: "relative"),
        #"{"agent":"claude","id":"h","folder":"/w"}"#,
        "7",
        row("antigravity", "i", "Draw the picker", folder: "/w/Çalışma atlas", used: "1797000000000"),
        row("codex", "j", "Rename the socket", #","running":true"#),
        row("pi", "k", "Read the map", #","chat":true"#),
        row("opencode", "l", "Sort the imports"),
        row("gemini", "m", "A chat had there", #","chat":true,"journal":true"#),
    ]
    let read = try await conversations(#"{"version":1,"conversations":[\#(rows.joined(separator: ","))]}"#)
    #expect(read.map(\.id) == ["a", "i", "j", "k", "l", "m"])
    #expect(read.map(\.journal) == [false, false, false, false, false, true])
    #expect(Conversation.agents.map(AgentName.title) == [
        "Claude Code", "Codex", "Antigravity", "Pi", "OpenCode", "Gemini CLI", "Qwen Code", "Auggie", "Kimi", "Cline",
        "Droid",
    ])
    // The one in a tab by the name a chat has for it: also one that opens as
    // a chat alone, where a person typed its command.
    for (app, program, name) in [
        ("claude-code", "zsh", "claude"), ("", "agy", "antigravity"), ("kimi", "zsh", "kimi"), ("", "droid", "droid"),
        ("", "zsh", nil),
    ] {
        var facts = Facts(id: 1)
        (facts.app, facts.program) = (app, program)
        #expect(AgentName.running(facts) == name)
    }
    #expect(
        read.first
            == Conversation(
                agent: "claude", id: "a", title: "Fix \"it\" 🚀", folder: "/w/orbit", used: 1_797_000_400_000, chat: true,
                running: true, terminal: 3))
    // Open in a Terminal of Moonship's: not running elsewhere.
    #expect(read.map(\.elsewhere) == [false, false, true, false, false, false])
    #expect(read[1].folder == "/w/Çalışma atlas" && !read[1].chat && read[1].terminal == nil)
    await #expect(throws: BridgeFailure.malformed) {
        try await conversations(#"{"version":2,"conversations":[]}"#)
    }
    #expect(try await conversations(#"{"version":1,"conversations":[]}"#).isEmpty)
}

@Test @MainActor func fourHundredConversationsWithLongTitlesComeThroughWhole() async throws {
    let words = "Seçiciyi yeniden çiz ve İstanbul’daki 東京 sunucusunu dene 🎨 "
    let rows = (0..<400).map { n in
        let title = String(String(repeating: words, count: 3).prefix(119)) + "\(n % 10)"
        let folder = "/Users/someone/Developer/" + String(repeating: "çok-uzun-bir-klasör-", count: 6) + "\(n)"
        return row(
            ["claude", "codex", "antigravity"][n % 3], "\(n)-6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d", title, folder: folder,
            used: "\(1_797_000_000_000 - n * 60_000)", n % 7 == 0 ? #","chat":true"# : "")
    }
    let json = #"{"version":1,"conversations":[\#(rows.joined(separator: ","))]}"#
    // More than four packets of the connection.
    #expect(json.utf8.count > 4 * 32768)
    let read = try await conversations(json)
    #expect(read.count == 400)
    #expect(read.allSatisfy { $0.title.count == 120 })
    #expect(read.last?.used == 1_797_000_000_000 - 399 * 60_000 && read.last?.folder.hasSuffix("-399") == true)
    #expect(read.filter(\.chat).count == 58)
}

/// A person copied the file of a conversation to another account: both have it
/// by one id, and one of them is open.
@Test @MainActor func theCopyAnotherAccountHasByTheSameIdIsOneOfItsOwn() async throws {
    let rows = [
        row("claude", "a", "A game studio", #","chat":true,"terminal":61,"profile":"claude@work""#),
        row("claude", "a", "A game studio", #","chat":true,"profile":"claude@home""#),
        row("claude", "a", "A game studio", #","chat":true"#),
        // Whose it is cannot be read: it could not be named to the computer.
        row("claude", "a", "A game studio", #","chat":true,"profile":7"#),
    ]
    let read = try await conversations(#"{"version":1,"conversations":[\#(rows.joined(separator: ","))]}"#)
    #expect(read.map(\.profile) == ["claude@work", "claude@home", ""])
    #expect(read.map(\.terminal) == [61, nil, nil] && Set(read.map(\.key)).count == 3)
    // By its name alone it is the one that is open, or the first of them.
    #expect(read.reversed().called("a", by: "claude")?.profile == "claude@work")
    #expect(read.dropFirst().called("a", by: "claude")?.profile == "claude@home")
    #expect(read.called("a", by: "codex") == nil && read.called("b", by: "claude") == nil)
}

@Test @MainActor func aConversationIsResumedByItsAgentAndIdAsAChatOrNotAndARefusalIsItsSentence() async throws {
    var sent = [Data]()
    let bridge = Bridge(send: { sent.append($0) }, stop: {})
    try bridge.receive(hello)
    let one = Conversation(
        agent: "claude", id: "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d", title: "Flaky bridge test", folder: "/w", used: 1,
        chat: true, running: false, terminal: nil, profile: "claude@work")
    func asked(_ words: [String]) -> Data {
        var call = Writer()
        call.tag(56, UInt32(words.count))
        for word in words { call.string(word) }
        return call.data
    }
    let chat = Task.immediate { try await bridge.resume(one, chat: true) }
    let whose = ["through", "claude@work"]
    #expect(
        sent.last == Packet.make(1, 1) + Packet.make(2, 1, frame(asked(["resume", "claude", one.id, "chat"] + whose))))
    try bridge.receive(Packet.make(2, 1, frame(Data([18]) + frame(Data(#"{"version":1,"terminal":41}"#.utf8)))))
    #expect(try await chat.value == 41)
    // Open already: the Terminal that has it. The account its agent has as it
    // is installed is named by no profile.
    let usual = Conversation(
        agent: "claude", id: one.id, title: one.title, folder: "/w", used: 1, chat: true, running: false, terminal: 41)
    let again = Task.immediate { try await bridge.resume(usual, chat: false) }
    #expect(
        sent.last == Packet.make(1, 2) + Packet.make(2, 2, frame(asked(["resume", "claude", one.id, "through", ""]))))
    try bridge.receive(
        Packet.make(2, 2, frame(Data([18]) + frame(Data(#"{"version":1,"terminal":41,"open":true}"#.utf8)))))
    #expect(try await again.value == 41)
    // A refusal is the computer's sentence, to be said in the phone's language.
    let refused = Task.immediate { try await bridge.resume(one, chat: false) }
    var refusal = Writer()
    refusal.data.append(4)
    refusal.string("This conversation is running outside Moonship. Resume it once it has ended there.")
    try bridge.receive(Packet.make(2, 3, frame(refusal.data)))
    await #expect(
        throws: BridgeFailure.remote("This conversation is running outside Moonship. Resume it once it has ended there.")
    ) { try await refused.value }
    // Said once: only a computer that does not know the account's words, and
    // began nothing by them, is asked again, without them.
    let older = Task.immediate { try await bridge.resume(one, chat: true) }
    var unknown = Writer()
    unknown.data.append(4)
    unknown.string("Unknown Projects command.")
    try bridge.receive(Packet.make(2, 4, frame(unknown.data)))
    let without = Packet.make(1, 5) + Packet.make(2, 5, frame(asked(["resume", "claude", one.id, "chat"])))
    for _ in 0..<500 where !sent.contains(without) { try await Task.sleep(for: .milliseconds(10)) }
    // It would wait for its answer without an end.
    try #require(sent.contains(without))
    try bridge.receive(Packet.make(2, 5, frame(Data([18]) + frame(Data(#"{"version":1,"terminal":42}"#.utf8)))))
    #expect(try await older.value == 42)
}

@Test func readingConversationsMayBeAskedAgainButResumingIsNot() {
    // Only a request that changes nothing may stand while the connection
    // goes over to another route; one that starts a program waits for its answer.
    let connection = UUID()
    #expect(ProjectRequest(args: ["conversations"], connection: connection).readOnly)
    #expect(ProjectRequest(args: ["conversations", "--with", "a"], connection: connection).readOnly)
    #expect(!ProjectRequest(args: ["resume", "claude", "a"], connection: connection).readOnly)
    #expect(!ProjectRequest(args: ["open", "a"], connection: connection).readOnly)
}

@Test func aComputerSaysWhetherItHasConversations() throws {
    let before = #"{"version":1,"workspaces":[],"bots":[],"agents":["claude"],"sharedWorkspaces":true}"#
    let now = #"{"version":1,"workspaces":[],"bots":[],"agents":["claude"],"sharedWorkspaces":true,"conversations":true}"#
    #expect(try !JSONDecoder().decode(ProjectCatalog.self, from: Data(before.utf8)).conversations)
    #expect(try JSONDecoder().decode(ProjectCatalog.self, from: Data(now.utf8)).conversations)
    // Where workspaces share a folder, the flag is in the whole list inside.
    let shared =
        #"{"version":1,"workspaces":[],"bots":[],"agents":[],"workspaceCatalog":{"version":1,"workspaces":[],"bots":[],"agents":[],"sharedWorkspaces":true,"conversations":true}}"#
    #expect(try JSONDecoder().decode(ProjectCatalog.self, from: Data(shared.utf8)).conversations)
}

/// What a computer answers to a search of what was said, read by the Bridge.
@MainActor private func said(_ json: String, from: Int = 0) async throws -> (asked: Data?, answer: SaidAnswer) {
    var sent = [Data]()
    let bridge = Bridge(send: { sent.append($0) }, stop: {})
    try bridge.receive(hello)
    let result = Task.immediate { try await bridge.said("flaky test", from: from) }
    let asked = sent.last
    try bridge.receive(Packet.make(2, 1, frame(Data([18]) + frame(Data(json.utf8)))))
    return (asked, try await result.value)
}

@Test @MainActor func whatWasSaidIsReadWithWhereItsWordsStandAndWhoseConversationsWereLookedThrough() async throws {
    func words(_ words: [String]) -> Data {
        var call = Writer()
        call.tag(56, UInt32(words.count))
        for word in words { call.string(word) }
        return Packet.make(1, 1) + Packet.make(2, 1, frame(call.data))
    }
    let line = "Çok flaky bir test"
    let hits = [
        #"{"you":true,"at":2,"line":"\#(line)","spots":[[5,10],[15,19]]}"#,
        // Not on letters of the line, or not a place in it at all.
        #"{"at":3,"line":"\#(line)","spots":[[1,4],[9,900],[-1,3],[4,4],[7],[5,10]]}"#,
        #"{"you":true,"at":4,"line":"Bad\u001b[2J","spots":[]}"#,
        #"{"you":true,"at":5}"#, "7",
    ]
    let rows = [
        row("claude", "a", "Flaky bridge test", #","hits":[\#(hits.joined(separator: ","))]"#),
        row("gemini", "b", "Had there", #","chat":true,"journal":true,"hits":[{"line":"a test","spots":[[2,6]]}]"#),
        row("codex", "c", "No message told"),
        row("codex", "d", "None whole", #","hits":[7]"#),
        row("other", "e", "Of an agent the app does not know", #","hits":[{"line":"a test"}]"#),
    ]
    let agents =
        #"[{"name":"claude","title":"Claude Code"},{"name":"opencode","title":"OpenCode","needs":"sqlite3"},{"name":"gemini","title":"Gemini CLI","chats":true},{"title":"Bad\u001b[2J"},{"name":"x"},7]"#
    let told = try await said(
        #"{"version":1,"read":120,"of":400,"conversations":[\#(rows.joined(separator: ","))],"agents":\#(agents)}"#)
    #expect(told.asked == words(["conversations", "--with", "flaky test"]))
    let answer = told.answer
    #expect(answer.read == 120 && answer.of == 400)
    #expect(answer.found.map(\.conversation.id) == ["a", "b"])
    let first = try #require(answer.found.first)
    #expect(first.lines.map(\.at) == [2, 3] && first.lines.map(\.you) == [true, false])
    #expect(first.lines.map { line in line.spots.map { String(line.line[$0]) } } == [["flaky", "test"], ["flaky"]])
    #expect(answer.found[1].conversation.journal && answer.found[1].lines.map(\.line) == ["a test"])
    #expect(
        answer.agents
            == SearchedAgents(
                whole: ["Claude Code"], chats: ["Gemini CLI"], needs: [.init(agent: "OpenCode", program: "sqlite3")]))
    // From where it left off; and a computer that does not say whose yet.
    let older = try await said(#"{"version":1,"read":400,"of":400,"conversations":[]}"#, from: 120)
    #expect(older.asked == words(["conversations", "--with", "flaky test", "--from", "120"]))
    #expect(older.answer == SaidAnswer(found: [], read: 400, of: 400, agents: nil))
    await #expect(throws: BridgeFailure.malformed) { try await said(#"{"version":2,"conversations":[]}"#) }
    #expect(BridgeFailure.remote("Unknown Projects command.").unknownThere && !BridgeFailure.timeout.unknownThere)
}

@Test @MainActor func aConversationThatGoesOnElsewhereSaysWhere() async throws {
    let rows = [
        row("claude", "a", "Copied", #","wentOn":{"to":"workbench","of":"computer"}"#),
        row("claude", "b", "Handed over", #","wentOn":{"to":"Claude · work","of":"account"}"#),
        row("claude", "c", "Of a newer Moonship", #","wentOn":{"to":"moon","of":"planet"}"#),
        row("claude", "d", "Nowhere", #","wentOn":{"of":"computer"}"#), row("claude", "e", "Here"),
        row("claude", "f", "Not whole", #","wentOn":7"#),
    ]
    let told = try await conversations(#"{"version":1,"conversations":[\#(rows.joined(separator: ","))]}"#)
    #expect(told.map(\.wentOn?.to) == ["workbench", "Claude · work", "moon", nil, nil, nil])
    #expect(told.map(\.wentOn?.isComputer) == [true, false, false, nil, nil, nil])
}
