import Foundation
import Testing

@testable import MoonshipBridge

/// The MCP servers of a computer, as it tells them and before one goes to another.
struct McpServersTests {
    @Test func aListIsReadAsFarAsItCanBe() throws {
        let list = try #require(
            McpList(
                json: """
                    {"version":1,"agents":[{"id":"claude","title":"Claude Code"},{"id":"codex"}],"servers":[
                    {"name":"notes","kind":"command","shown":"uvx notes","revision":2,"state":"works","why":"",
                    "tools":[{"name":"read","about":""},{"name":"write","about":""}],"used":[]},
                    {"name":"Wiki","kind":"address","shown":"https://wiki.invalid/mcp","state":"signin","tools":[]},
                    {"name":"later","kind":"command","shown":"later","state":"sleeps"},{"kind":"command"}],"problem":""}
                    """))
        #expect(list.agents == ["claude", "codex"] && list.problem.isEmpty)
        #expect(list.servers.map(\.name) == ["notes", "Wiki", "later"])
        // How one stands that only a later Moonship knows is not told.
        #expect(list.servers.map(\.state) == [.works, .signIn, .untried])
        #expect(list.servers.map(\.tools) == [2, 0, 0] && list.servers.map(\.isAddress) == [false, true, false])
        // Two names that differ only in case are one.
        #expect(list.server("wiki")?.shown == "https://wiki.invalid/mcp" && list.server("maps") == nil)
        #expect(McpList(json: "no") == nil && McpList(json: "{}") == nil)
    }

    @Test func whatGoesAlongIsToldByNames() throws {
        func along(_ more: String) throws -> McpAlong {
            try #require(
                McpAlong(json: #"{"version":1,"name":"notes","revision":3,"address":false,"sure":true,\#(more)}"#))
        }
        let nothing = #""keys":[],"places":[],"own":[],"leads":[]"#
        #expect(try !along(nothing).asks && along(nothing).revision == 3)
        #expect(try along(nothing + #","program":"/opt/bin/uvx","starts":"uvx""#).asks)
        #expect(try along(#""keys":[""],"places":[],"own":[],"leads":[]"#).asks)
        #expect(try along(#""keys":[],"places":[],"own":["HOME"],"leads":[]"#).asks)
    }

    /// It may hold a key: it says nothing of itself, whoever prints it.
    @Test func aServerOnItsWayIsNotPrinted() throws {
        let carried = try #require(
            McpCarried(
                json: #"{"version":1,"name":"notes","add":"{\"variables\":{\"KEY\":\"ghp_0\"}}","off":["codex"]}"#))
        var dumped = ""
        dump(carried, to: &dumped)
        let holds = carried.add.contains("ghp_0")
        let says = [dumped, "\(carried)", String(reflecting: carried)].contains { $0.contains("ghp_0") }
        #expect(holds && !says && carried.off == ["codex"])
    }

    @Test func aServerThatIsTriedHasItsMinuteToAnswer() {
        #expect(Request.mcp("try", "notes").waitsForServers == 110 && Request.mcp("list").waitsForServers == 25)
        #expect(Request.mcp("add", "{}").waitsForServers == 50 && Request.profiles([]).waitsForServers == nil)
        #expect(Request.mcp("list").readsServers && !Request.mcp("add", "{}").readsServers)
        #expect(!Request.profiles(["mcp-access"]).readsServers)
    }
}
