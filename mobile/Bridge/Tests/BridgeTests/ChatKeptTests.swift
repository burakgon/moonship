import Foundation
import Testing

@testable import MoonshipBridge

/// The last of a conversation, as a device keeps it until its program answers again.
@MainActor @Suite struct ChatKeptTests {
    private func line(_ object: [String: Any]) -> [String: ChatValue] { ChatValue(object).object ?? [:] }

    private func session(_ items: [[String: Any]], _ hello: [String: Any] = [:], state: [String: Any] = [:]) -> ChatSession {
        let chat = ChatSession(terminal: 4, app: "test", by: "Test")
        let first: [String: Any] = [
            "hello": 1, "chat": "c", "epoch": "e1", "agent": "claude", "name": "Claude Code", "folder": "/orbit",
        ]
        chat.apply(line(first.merging(hello) { $1 }))
        chat.apply(line(["n": 7, "set": items]))
        chat.apply(line(["n": 7, "state": ["phase": "quiet"].merging(state) { $1 }, "ready": true]))
        return chat
    }

    private func again(_ kept: ChatKept) throws -> ChatKept {
        let data = try #require(kept.written())
        return try #require(ChatKept(data))
    }

    @Test func itStandsThereAsItWasAndItsProgramTellsWhatChangedSince() throws {
        let turn: [String: Any] = ["id": "t", "kind": "turn", "at": 2, "began": 5000, "end": "done", "ms": 900]
        let chat = session(
            [
                ["id": "u", "kind": "user", "at": 1, "text": "Şunu düzelt: 📏"], turn,
                ["id": "a", "kind": "text", "at": 3, "turn": "t", "text": "It is \"blue\".\nNothing else."],
            ],
            ["part": ["from": 1, "more": true, "left": ["t": 12]], "find": true, "clock": 1],
            state: ["can": ["queue"], "context": ["used": 10, "of": 200]])
        let at = Date(timeIntervalSince1970: 1_798_000_000)
        let told = try #require(chat.kept(at: at))
        let kept = try again(told)
        #expect(kept.at == at && kept.n == 7)

        let next = ChatSession(terminal: 4, app: "test", by: "Test")
        #expect(next.begin(with: kept))
        #expect(next.items == chat.items && next.state == chat.state && next.hello == chat.hello)
        #expect(next.more && next.floor == 1 && next.left == ["t": 12] && !next.ready)
        // The turn that was told folded is still asked for as it is opened.
        #expect(next.lacks(try #require(next.item("t"))))
        next.apply(line(["hello": 1, "chat": "c", "epoch": "e1", "agent": "claude", "name": "Claude Code", "folder": "/orbit"]))
        #expect(next.items.count == 3)
        next.apply(line(["n": 9, "set": [["id": "b", "kind": "text", "at": 4, "text": "And this."]], "gone": ["u"]]))
        next.apply(line(["n": 9, "ready": true]))
        #expect(next.items.map(\.id) == ["t", "a", "b"] && next.ready && next.n == 9 && next.more)
        // What was told is newer than any copy.
        #expect(!next.begin(with: kept) && next.items.count == 3)
        // As it began anew nothing of before stays.
        next.apply(line(["hello": 1, "chat": "c", "epoch": "e2"]))
        #expect(next.items.isEmpty)
    }

    /// The newest of a long one, with the turn they are in and what waits, however old that is.
    @Test func ofALongOneTheNewestAreKeptWithWhatTheyAreIn() throws {
        var items: [[String: Any]] = [
            ["id": "w", "kind": "user", "at": 0, "text": "Later", "state": "waiting"],
            ["id": "t", "kind": "turn", "at": 1, "began": 1000],
        ]
        items += (2...10_000).map { ["id": "s\($0)", "kind": "step", "at": $0, "turn": "t", "verb": "run", "state": "done"] }
        let chat = session(items, ["part": ["from": 0, "more": false]], state: ["queue": ["w"]])
        let told = try #require(chat.kept(at: .now))
        let kept = try again(told)
        #expect(kept.items.count == ChatKept.items + 2)
        #expect(kept.items.prefix(3).map(\.id) == ["w", "t", "s9501"] && kept.items.last?.id == "s10000")
        let next = ChatSession(terminal: 4, app: "test", by: "Test")
        #expect(next.begin(with: kept) && next.more && next.floor == 9501 && next.first?.id == "s9501")
    }

    @Test func noMoreIsKeptThanHasRoom() throws {
        let long = String(repeating: "ş", count: 200_000)
        // All in one turn, which goes along with the newest however old it is.
        let turn: [String: Any] = ["id": "t", "kind": "turn", "at": 0, "began": 1000]
        let said = (1...40).map { ["id": "a\($0)", "kind": "text", "at": $0, "turn": "t", "text": long] as [String: Any] }
        let many = session([turn] + said, state: ["queue": ["w"]])
        let data = try #require(many.kept(at: .now)?.written())
        #expect(data.count <= ChatKept.bytes + 4096)
        #expect(try #require(ChatKept(data)).items.map(\.id) == ["t"] + (32...40).map { "a\($0)" })
        // What would go along and has no room is left out; the others stand there without it.
        let step: [String: Any] = [
            "id": "s", "kind": "step", "at": 0.5, "turn": "t", "state": "doing", "verb": "run", "out": String(repeating: "o", count: 900_000),
        ]
        let big = try #require(session([turn, step] + said).kept(at: .now)?.written())
        #expect(big.count <= ChatKept.bytes + 4096)
        #expect(try #require(ChatKept(big)).items.map(\.id) == ["t"] + (32...40).map { "a\($0)" })
        // The very last may have all of it.
        let last: [String: Any] = ["id": "z", "kind": "text", "at": 50, "text": String(repeating: "x", count: ChatKept.bytes - 9_000)]
        #expect(try #require(session([turn] + said + [last]).kept(at: .now)?.written().flatMap(ChatKept.init)).items.map(\.id) == ["z"])
        // Not even the last of this one has.
        let one = session([["id": "a", "kind": "text", "at": 1, "text": String(repeating: "x", count: ChatKept.bytes)]])
        #expect(try #require(one.kept(at: .now)).written() == nil)
        // And of what has not come yet nothing is.
        #expect(ChatSession(terminal: 4, app: "test", by: "Test").kept(at: .now) == nil)
    }

    @Test func oneThatWasTornOrIsInAnotherFormIsNone() throws {
        let data = try #require(session([["id": "a", "kind": "text", "at": 1, "text": "Blue"]]).kept(at: .now)?.written())
        #expect(ChatKept(data) != nil)
        #expect(ChatKept(data.dropLast(3)) == nil && ChatKept(data.prefix(20)) == nil && ChatKept(Data()) == nil)
        let later = String(decoding: data, as: UTF8.self).replacing("\"kept\":1", with: "\"kept\":2")
        #expect(ChatKept(Data(later.utf8)) == nil)
    }

    /// Nobody knows of a copy whether the agent still works, nor whether what it asked was answered.
    @Test func aCopyStandsAtRest() {
        let state = ChatState(json: [
            "phase": "asking", "asks": ["q"], "queue": ["w"], "can": ["queue"], "form": "chat", "now": ["text": "Running tests"],
            "goOn": ["at": 5],
        ])
        #expect(state.atRest.phase == "quiet" && state.atRest.asks.isEmpty && state.atRest.now == nil)
        #expect(state.atRest.goOn == nil && state.atRest.queue == ["w"] && state.atRest.can == ["queue"])
    }
}
