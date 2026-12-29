import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// The kinds of rows that no chat shows, and chats that show the last answers alone: the window's cases
/// (`talk/feed/hidden.rs`).
@MainActor @Suite struct ChatHidesTests {
    private func item(_ json: [String: Any]) -> ChatItem { ChatItem(json: json)! }

    private let work: [[String: Any]] = [
        ["id": "a", "kind": "text", "turn": "t", "at": 3, "text": "I look first."],
        ["id": "b", "kind": "step", "turn": "t", "at": 4, "verb": "read", "title": "Read", "what": "a.rs", "state": "done"],
        ["id": "c", "kind": "step", "turn": "t", "at": 5, "verb": "run", "title": "Ran", "what": "make", "state": "done"],
        ["id": "d", "kind": "step", "turn": "t", "at": 6, "verb": "run", "title": "Ran", "what": "make test", "state": "failed"],
        ["id": "e", "kind": "text", "turn": "t", "at": 7, "text": "It is done."],
    ]

    /// What stands there: the steps by their ids, and all else by its row.
    private func shown(
        ended: Bool, opened: Set<String> = [], shows: ChatShows = .hide, hides: String = "", more: [String: Any] = [:]
    ) -> [String] {
        let end: [String: Any] = ended ? ["end": "done", "ms": 9000, "steps": 3] : [:]
        let turn = ["id": "t", "kind": "turn", "at": 2, "began": 1000].merging(end) { $1 }.merging(more) { $1 }
        let items = ([["id": "u", "kind": "user", "at": 1, "text": "Look at it."], turn] + work).map(item)
        let state = ended ? nil : ChatState(json: ["phase": "working"])
        return ChatFeed.rows(items, state: state, opened: opened, shows: shows, hides: ChatHides(parse: hides)).flatMap { row in
            switch row {
            case .steps(_, _, let shown, _): shown.map(\.id)
            case .hidden(_, let count, let open): ["\(count) hidden" + (open ? ", open" : "")]
            case .user(let item), .text(let item, _): [item.id]
            default: [String]()
            }
        }
    }

    @Test func theWordsOfANewerMoonshipStay() {
        let hides = ChatHides(parse: "reads, dreams commands reads")
        #expect(hides.all == [.reads, .commands] && hides.value == "reads commands dreams")
        #expect(ChatHides(parse: "none").value == "none" && ChatHides().value == "none" && ChatHides(parse: "").all.isEmpty)
    }

    @Test func aKindThatIsHiddenGoesButForWhatFailedAndItsLineBringsItBack() {
        let line = "hidden-t"
        #expect(shown(ended: true, opened: ["t"], shows: .everything, hides: "reads commands") == ["u", "a", "d", "2 hidden", "e"])
        let open = shown(ended: true, opened: ["t", line], shows: .everything, hides: "reads commands")
        #expect(open == ["u", "a", "b", "c", "d", "2 hidden, open", "e"])
        #expect(!shown(ended: true, opened: ["t"], shows: .everything).contains { $0.contains("hidden") })
    }

    @Test func onlyTheLastAnswerOfATurnShowsWhereThatIsAllOneWants() {
        #expect(shown(ended: true, shows: .answers) == ["u", "e"])
        // At work: what was asked alone, and what a find led to.
        #expect(shown(ended: false, shows: .answers) == ["u"])
        #expect(shown(ended: false, opened: ["a"], shows: .answers) == ["u", "a"])
    }

    @Test func whatStandsUnderATurnGoesButForARunThatFailed() {
        let turn = item([
            "id": "t", "kind": "turn", "at": 1, "end": "done", "files": 3, "checkpoint": "c1", "ran": ["line": "passed"],
        ])
        #expect(turn.without(ChatHides([.files])).fields.keys.sorted() == ["at", "end", "id", "kind", "ran"])
        #expect(turn.without(ChatHides([.ran]))["ran"] == nil && turn.without(ChatHides([.ran]))["files"]?.int == 3)
        let failed = item(["id": "t", "kind": "turn", "at": 1, "end": "done", "ran": ["line": "failed"]])
        #expect(failed.without(ChatHides([.ran]))["ran"] != nil && turn.without(ChatHides([.reads])) == turn)
    }
}
