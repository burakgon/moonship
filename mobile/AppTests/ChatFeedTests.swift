import MoonshipBridge
import Testing

@testable import Moonship

/// How the feed lays out a conversation (CONTRACT.md §5).
@MainActor @Suite struct ChatFeedRows {
    private func item(_ json: [String: Any]) -> ChatItem { ChatItem(json: json)! }

    private func ids(_ rows: [ChatFeed.Row]) -> [String] { rows.map(\.id) }

    private var finished: [ChatItem] {
        [
            item(["id": "u1", "kind": "user", "at": 1, "text": "Skip idle frames", "state": "sent"]),
            item(["id": "t1", "kind": "turn", "at": 2, "began": 0, "ms": 72000, "end": "done", "files": 4]),
            item(["id": "a", "kind": "text", "at": 3, "turn": "t1", "text": "First"]),
            item(["id": "s", "kind": "step", "at": 4, "turn": "t1", "verb": "read", "state": "done"]),
            item(["id": "b", "kind": "text", "at": 5, "turn": "t1", "text": "Last"]),
        ]
    }

    @Test func aFinishedTurnFoldsToItsHeadItsLastWordsAndItsFiles() {
        let rows = ChatFeed.rows(finished, state: nil, opened: [])
        #expect(ids(rows) == ["u1", "turn-t1", "b", "files-t1"])
    }

    @Test func anOpenedTurnShowsEverything() {
        let rows = ChatFeed.rows(finished, state: nil, opened: ["t1"])
        #expect(ids(rows) == ["u1", "turn-t1", "a", "steps-s", "b", "files-t1"])
    }

    @Test func stepsBeyondTheLastThreeOfARowFoldIntoOneLine() {
        var items = [item(["id": "t2", "kind": "turn", "at": 1, "began": 0])]
        for n in 0..<5 {
            items.append(
                item(["id": "s\(n)", "kind": "step", "at": 2 + n, "turn": "t2", "verb": "read", "state": "done"]))
        }
        let rows = ChatFeed.rows(items, state: ChatState(json: ["phase": "asking"]), opened: [])
        guard case .steps(_, let folded, let shown) = rows.last else {
            Issue.record("no row of steps")
            return
        }
        #expect(folded.map(\.id) == ["s0", "s1"] && shown.map(\.id) == ["s2", "s3", "s4"])
        #expect(ChatTime.summary(folded) == "Read 2 files")
        let open = ChatFeed.rows(items, state: nil, opened: ["fold-s0"])
        guard case .steps(_, let none, let all) = open.last else { return }
        #expect(none.isEmpty && all.count == 5)
    }

    @Test func aWaitingMessageStandsAboveTheComposerNotInTheFeed() {
        let items = [
            item(["id": "u1", "kind": "user", "at": 1, "text": "Now", "state": "sent"]),
            item(["id": "q", "kind": "user", "at": 2, "text": "Then the changelog", "state": "waiting"]),
        ]
        #expect(ids(ChatFeed.rows(items, state: nil, opened: [])) == ["u1"])
    }

    @Test func whileATurnRunsAQuickThoughtAndAnAskedStepAreNoLinesAndThePlanStandsAside() {
        let items = [
            item(["id": "t", "kind": "turn", "at": 1, "began": 0]),
            item(["id": "p", "kind": "plan", "at": 2, "turn": "t", "steps": [["text": "Measure", "state": "doing"]]]),
            item(["id": "quick", "kind": "thought", "at": 3, "turn": "t", "text": "Hm", "ms": 1300]),
            item(["id": "slow", "kind": "thought", "at": 4, "turn": "t", "text": "Long", "ms": 6000]),
            item([
                "id": "run", "kind": "step", "at": 5, "turn": "t", "verb": "run", "what": "cargo bench",
                "state": "doing",
            ]),
            item([
                "id": "ask", "kind": "ask", "at": 6, "turn": "t", "of": "allow", "code": "cargo bench", "state": "open",
            ]),
        ]
        #expect(ids(ChatFeed.rows(items, state: nil, opened: [])) == ["turn-t", "slow", "ask"])
        // In a finished turn, opened, the quick thought is there.
        var done = items
        done[0] = item(["id": "t", "kind": "turn", "at": 1, "began": 0, "ms": 9000, "end": "done"])
        done[5] = item([
            "id": "ask", "kind": "ask", "at": 6, "turn": "t", "of": "allow", "code": "x", "state": "answered",
        ])
        #expect(ids(ChatFeed.rows(done, state: nil, opened: ["t"])).contains("quick"))
    }

    @Test func timesReadAsADuration() {
        #expect(ChatTime.duration(72000) == "1 m 12 s")
        // No time under a second.
        #expect(ChatTime.duration(400) == nil)
        #expect(ChatTime.worked(444_000, end: "stopped") == "Stopped after 7 m 24 s")
    }

    @Test func aCardShowsWhatIsHiddenAsWhatItIs() {
        // A line break stays one, and says so; a bidi mark and controls are named.
        #expect(ChatVisible.text("a\nb") == "a␊\nb")
        #expect(ChatVisible.text("echo \u{202E}done") == "echo ‹U+202E›done")
        #expect(ChatVisible.text("x\ty\u{0}\u{7F}") == "x␉y␀␡")
        #expect(ChatVisible.text("İstanbul 東京 🚀") == "İstanbul 東京 🚀")
    }

    @Test func languagesOverCodeAreNamed() {
        #expect(ChatCode.name("rs") == "Rust" && ChatCode.name("ts") == "TypeScript" && ChatCode.name("sh") == "Shell")
        #expect(ChatCode.name("zig") == "zig")
    }
}
