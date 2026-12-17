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
        row("pi", "d", "Not one of the three"),
        row("claude", "e", "No time", used: "-5"),
        row("claude", "f", "Terminal none", #","terminal":0"#),
        row("claude", "g", "Somewhere", folder: "relative"),
        #"{"agent":"claude","id":"h","folder":"/w"}"#,
        "7",
        row("antigravity", "i", "Draw the picker", folder: "/w/Çalışma atlas", used: "1797000000000"),
        row("codex", "j", "Rename the socket", #","running":true"#),
    ]
    let read = try await conversations(#"{"version":1,"conversations":[\#(rows.joined(separator: ","))]}"#)
    #expect(read.map(\.id) == ["a", "i", "j"])
    #expect(
        read.first
            == Conversation(
                agent: "claude", id: "a", title: "Fix \"it\" 🚀", folder: "/w/orbit", used: 1_797_000_400_000, chat: true,
                running: true, terminal: 3))
    // Open in a Terminal of Moonship's: not running elsewhere.
    #expect(read.map(\.elsewhere) == [false, false, true])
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

@Test @MainActor func aConversationIsResumedByItsAgentAndIdAsAChatOrNotAndARefusalIsItsSentence() async throws {
    var sent = [Data]()
    let bridge = Bridge(send: { sent.append($0) }, stop: {})
    try bridge.receive(hello)
    let one = Conversation(
        agent: "claude", id: "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d", title: "Flaky bridge test", folder: "/w", used: 1,
        chat: true, running: false, terminal: nil)
    func asked(_ words: [String]) -> Data {
        var call = Writer()
        call.tag(56, UInt32(words.count))
        for word in words { call.string(word) }
        return call.data
    }
    let chat = Task.immediate { try await bridge.resume(one, chat: true) }
    #expect(sent.last == Packet.make(1, 1) + Packet.make(2, 1, frame(asked(["resume", "claude", one.id, "chat"]))))
    try bridge.receive(Packet.make(2, 1, frame(Data([18]) + frame(Data(#"{"version":1,"terminal":41}"#.utf8)))))
    #expect(try await chat.value == 41)
    // Open already: the Terminal that has it.
    let again = Task.immediate { try await bridge.resume(one, chat: false) }
    #expect(sent.last == Packet.make(1, 2) + Packet.make(2, 2, frame(asked(["resume", "claude", one.id]))))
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
}

@Test func readingConversationsMayBeAskedAgainButResumingIsNot() {
    // Only a request that changes nothing may stand while the connection
    // goes over to another route; one that starts a program waits for its answer.
    let connection = UUID()
    #expect(ProjectRequest(args: ["conversations"], connection: connection).readOnly)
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
