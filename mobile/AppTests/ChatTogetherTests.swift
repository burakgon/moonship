import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// Turns that are one to the person who reads them, and what followed a message that was sent into one.
@MainActor @Suite struct ChatTogetherTests {
    private static let long =
        "The search is quick now and opens the right city. There were two faults, and both are mended in the web and on the phone."

    /// A message, and a turn for it that left work going.
    private func asked(_ words: String = "I wait for the reports.", _ more: [String: Any] = [:]) -> [[String: Any]] {
        [
            ["id": "u", "kind": "user", "at": 1, "text": "Mend the search", "state": "sent"],
            ["id": "t1", "kind": "turn", "at": 2, "began": 1000, "ms": 16_000, "end": "done", "keeps": [String]()].merging(more) { $1 },
            ["id": "a1", "kind": "step", "turn": "t1", "at": 3, "verb": "agent", "what": "Look at the cache", "state": "done"],
            ["id": "s1", "kind": "step", "turn": "t1", "at": 4, "verb": "run", "title": "Ran", "what": "make", "state": "done"],
            ["id": "x1", "kind": "text", "turn": "t1", "at": 5, "text": words],
        ]
    }

    /// The turn its agent began by itself as part `n` came back, with a step and words.
    private func woke(_ n: Int, _ words: String, _ more: [String: Any] = [:]) -> [[String: Any]] {
        let turn: [String: Any] = [
            "id": "t\(n)", "kind": "turn", "at": 10 * n + 1, "began": (10 * n + 1) * 1000, "joins": "t1",
        ]
        return [
            ["id": "w\(n)", "kind": "note", "at": 10 * n, "of": "why", "tone": "plain", "text": "“Part \(n)” ended."],
            turn.merging(more) { $1 },
            ["id": "s\(n)", "kind": "step", "turn": "t\(n)", "at": 10 * n + 2, "verb": "read", "title": "Read", "what": "\(n).rs", "state": "done"],
            ["id": "x\(n)", "kind": "text", "turn": "t\(n)", "at": 10 * n + 3, "text": words],
        ]
    }
    private let over: [String: Any] = ["ms": 4000, "end": "done", "keeps": [String]()]
    private func over(keeps: String...) -> [String: Any] { over.merging(["keeps": keeps]) { $1 } }

    /// Its rows in short.
    private func said(
        _ items: [[String: Any]], opened: Set<String> = [], phase: String = "quiet", shows: ChatShows = .hide,
        left: [String: Int] = [:]
    ) -> [String] {
        ChatFeed.rows(
            items.map { ChatItem(json: $0)! }, state: ChatState(json: ["phase": phase]), opened: opened, shows: shows, left: left
        ).map { row in
            switch row {
            case .user(let item), .text(let item, _), .note(let item): return item.text
            case .turn(let turn, let open, _, let steps, let folds, let failed):
                let how = turn["goes"] != nil ? "goes on" : turn["end"] == nil ? "runs" : "\(turn["end"]?.string ?? "") \(turn["ms"]?.int ?? 0)"
                return how + ", \(steps) steps" + (failed > 0 ? ", \(failed) failed" : "") + (open ? ", open" : "") + (folds ? "" : ", nothing to open")
            case .went(_, let from, let went, let open):
                return "after \(from): \(went.ms ?? 0), \(went.steps) steps" + (went.failed > 0 ? ", \(went.failed) failed" : "") + (open ? ", open" : "")
            case .foot(let turn, let words, _, _):
                return ["foot", turn.id, words?.id, turn["ran"]?["line"]?.string].compactMap(\.self).joined(separator: " ")
            case .steps(_, let folded, let shown, _), .agents(_, let folded, let shown, _):
                return ([folded.isEmpty ? nil : "\(folded.count) ›"] + shown.map(\.id)).compactMap(\.self).joined(separator: " ")
            default: return row.id
            }
        }
    }

    /// One line over all of them, from where the first began to where the last ended; how things stood on
    /// the way is in the fold, with what set each going.
    @Test func turnsBegunAsWorkCameBackAreOneWithTheTurnThatLeftItGoing() {
        let all = asked() + woke(2, "The same as mine.", over) + woke(3, Self.long, over(keeps: "x3"))
        #expect(said(all) == ["Mend the search", "done 34000, 4 steps", Self.long, "foot t3 x3"])
        // Opened, by whichever of them, it has all of it in its order.
        for turn in ["t1", "t3"] {
            #expect(
                said(all, opened: [turn]) == [
                    "Mend the search", "done 34000, 4 steps, open", "a1", "s1", "I wait for the reports.", "“Part 2” ended.", "s2",
                    "The same as mine.", "“Part 3” ended.", "s3", Self.long, "foot t3 x3",
                ])
        }
        // One that did not go on with it stands by itself, as from a program that does not tell it.
        var apart = asked("I wait.", ["keeps": ["x1"]]) + woke(2, "The same.", over(keeps: "x2"))
        apart[6]["joins"] = nil
        #expect(
            said(apart) == [
                "Mend the search", "done 16000, 2 steps", "I wait.", "foot t1 x1", "“Part 2” ended.", "done 4000, 1 steps", "The same.",
                "foot t2 x2",
            ])
        // The first of them may not be held yet.
        #expect(
            said(woke(2, "The same.", over) + woke(3, Self.long, over(keeps: "x3"))) == ["done 14000, 2 steps", Self.long, "foot t3 x3"])
        // While one of them is not all here, a press leaves it as it is.
        #expect(said(all, opened: ["t1"], left: ["t2": 9])[1] == "done 34000, 12 steps")
        // What ended it is how the last ended, and what all come to is as the program counts it.
        let whole: [String: Any] = ["whole": ["turns": 2, "ms": 90_000, "steps": 31, "failed": 1]]
        #expect(said(asked("I wait.", whole) + woke(2, "So.", over.merging(["end": "stopped"]) { $1 }))[1] == "stopped 90000, 31 steps, 1 failed, open")
    }

    /// Once another conversation has begun in the same chat, or one of before goes on there, nothing the agent does
    /// belongs to a turn above that line, whatever was told of it: that waits for nothing, and has its own time.
    @Test(arguments: ["new", "other"]) func aLineOfAnotherConversationEndsWhatIsOne(_ of: String) {
        let waits: [String: Any] = ["waits": ["agents": 1, "since": 17_000], "keeps": ["x1"]]
        let told = waits.merging(["whole": ["turns": 3, "ms": 34_000, "steps": 4]]) { $1 }
        let line: [String: Any] = ["id": "l", "kind": "note", "at": 15, "of": of, "tone": "plain", "text": "From here on it is another."]
        let above = ["Mend the search", "done 16000, 2 steps", "I wait for the reports.", "foot t1 x1", "From here on it is another."]
        let all = asked("I wait for the reports.", told) + [line] + woke(2, "The same as mine.", over) + woke(3, Self.long, over(keeps: "x3"))
        #expect(said(all) == above + ["done 14000, 2 steps", Self.long, "foot t3 x3"])
        let items = all.compactMap(ChatItem.init(json:))
        #expect(ChatTogether.all(with: "t1", in: items) == ["t1"])
        #expect(ChatTogether.all(with: "t3", in: items) == ["t2", "t3"])
        // Nothing came after the line yet: what stands above it is over.
        #expect(said(asked("I wait for the reports.", waits) + [line]) == above)
    }

    /// An answer stays whatever was said after it, and what the agent went on for stands between the two.
    @Test func anAnswerStaysWhateverWasSaidAfterIt() {
        let all =
            asked(Self.long, ["keeps": ["x1"]]) + woke(2, "The phone is mended too.", over) + woke(3, "All reports are in.", over(keeps: "x3"))
        #expect(
            said(all) == [
                "Mend the search", "done 34000, 4 steps", Self.long, "foot t1 x1", "“Part 3” ended.", "All reports are in.", "foot t3 x3",
            ])
        // Of one turn, too, more than its last words may stay.
        let one = [
            ["id": "t", "kind": "turn", "at": 1, "began": 1, "ms": 9000, "end": "done", "keeps": ["a", "c"]],
            ["id": "a", "kind": "text", "turn": "t", "at": 2, "text": "It is mended."],
            ["id": "s", "kind": "step", "turn": "t", "at": 3, "verb": "run", "state": "done"],
            ["id": "b", "kind": "text", "turn": "t", "at": 4, "text": "I look once more."],
            ["id": "c", "kind": "text", "turn": "t", "at": 5, "text": "The watch is on."],
        ]
        #expect(said(one) == ["done 9000, 1 steps", "It is mended.", "The watch is on.", "foot t c"])
        #expect(said(one, opened: ["t"]) == ["done 9000, 1 steps, open", "It is mended.", "s", "I look once more.", "The watch is on.", "foot t c"])
    }

    /// While one of them runs, or work they left goes on, the line over them goes on counting; what the agent
    /// does now stands open under it, without a line of its own.
    @Test func whileOneOfThemRunsTheLineGoesOnCounting() {
        let runs = asked() + woke(2, "The same as mine.", over(keeps: "x2")) + woke(3, "Now the phone.")
        let open = ["runs, 1 steps, open, nothing to open", "s3", "Now the phone."]
        #expect(
            said(runs, phase: "working") == ["Mend the search", "goes on, 3 steps", "The same as mine.", "foot t2 x2", "“Part 3” ended."] + open)
        #expect(said(runs, phase: "asking")[5...] == open[...])
        let waits: [String: Any] = ["waits": ["agents": 1, "since": 17_000], "keeps": ["x1"]]
        var left = asked("I wait for the reports.", waits)
        left[2]["state"] = "doing"
        #expect(said(left) == ["Mend the search", "goes on, 2 steps", "I wait for the reports.", "a1"])
        #expect(said(left, opened: ["t1"]) == ["Mend the search", "goes on, 2 steps, open", "a1", "s1", "I wait for the reports.", "foot t1 x1"])
        // With the messages alone there is no line.
        #expect(said(runs, phase: "working", shows: .messages)[1] == "The same as mine.")
    }

    /// What ran in all of them is told once, and by the last word on it; each that changed files says which.
    @Test func whatRanInAllOfThemIsToldOnce() {
        func feet(_ first: [String: Any], _ second: [String: Any]) -> [String] {
            said(asked("I wait.", first) + woke(2, Self.long, over(keeps: "x2").merging(second) { $1 })).filter { $0.hasPrefix("foot") }
        }
        let passed: [String: Any] = ["ran": ["line": "passed", "about": "tests", "n": 41]]
        #expect(feet(passed, [:]) == ["foot t2 x2 passed"])
        #expect(feet(passed, ["files": 1, "add": 2, "ran": ["line": "untested"]]) == ["foot t2 x2 stale"])
        #expect(feet(["ran": ["line": "failed", "about": "tests", "n": 2, "of": 41]], passed) == ["foot t2 x2 passed"])
        #expect(feet(["files": 3, "add": 9], ["files": 1, "add": 2, "ran": ["line": "untested"]]) == ["foot t1", "foot t2 x2 untested"])
    }

    /// Nothing was done: nothing folds, and there is no line to open.
    @Test func whatAHookHadItAddToItsAnswerStaysWithThat() {
        let items: [[String: Any]] = [
            ["id": "t1", "kind": "turn", "at": 2, "began": 1000, "ms": 2000, "end": "done", "keeps": ["x1"]],
            ["id": "x1", "kind": "text", "turn": "t1", "at": 3, "text": "Hello."],
            ["id": "w2", "kind": "note", "at": 4, "of": "why", "by": "hook", "tone": "plain", "text": "A hook asked it to go on."],
            ["id": "t2", "kind": "turn", "at": 5, "began": 4000, "ms": 2000, "end": "done", "joins": "t1", "keeps": ["x2"]],
            ["id": "x2", "kind": "text", "turn": "t2", "at": 6, "text": "All is well."],
        ]
        #expect(said(items) == ["Hello.", "foot t1 x1", "A hook asked it to go on.", "All is well.", "foot t2 x2"])
    }

    /// Under a message that was sent into the work what followed it folds by itself; the line on top says all.
    @Test func whatFollowedAMessageFoldsByItself() {
        let parts: [[String: Any]] = [["ms": 60_000, "steps": 1], ["from": "m", "ms": 30_000, "steps": 2, "failed": 1]]
        let turn: [String: Any] = [
            "id": "t", "kind": "turn", "at": 1, "began": 1, "ms": 90_000, "end": "done", "steps": 3, "failed": 1, "keeps": ["a", "b"],
            "parts": parts,
        ]
        let items: [[String: Any]] = [
            turn,
            ["id": "s1", "kind": "step", "turn": "t", "at": 2, "verb": "run", "state": "done"],
            ["id": "a", "kind": "text", "turn": "t", "at": 3, "text": "The web is mended."],
            ["id": "m", "kind": "user", "turn": "t", "at": 4, "text": "And the phone", "state": "sent"],
            ["id": "s2", "kind": "step", "turn": "t", "at": 5, "verb": "read", "state": "done"],
            ["id": "s3", "kind": "step", "turn": "t", "at": 6, "verb": "run", "state": "done", "exit": 2],
            ["id": "b", "kind": "text", "turn": "t", "at": 7, "text": "The phone, too."],
        ]
        let (first, last) = (["The web is mended.", "And the phone"], ["The phone, too.", "foot t b"])
        #expect(said(items, shows: .everything) == ["done 90000, 3 steps, 1 failed"] + first + ["after m: 30000, 2 steps, 1 failed"] + last)
        #expect(
            said(items, opened: ["went-m"], shows: .everything)
                == ["done 90000, 3 steps, 1 failed"] + first + ["after m: 30000, 2 steps, 1 failed, open", "2 ›"] + last)
        #expect(
            said(items, opened: ["t"], shows: .everything)
                == ["done 90000, 3 steps, 1 failed, open", "s1"] + first + ["after m: 30000, 2 steps, 1 failed"] + last)
        // What went wrong stays in sight where what worked is hidden; what is told folded has its line, too.
        #expect(said(items)[4...] == ["s3", "The phone, too.", "foot t b"])
        #expect(said(items, left: ["t": 3])[3] == "after m: 30000, 2 steps, 1 failed")
        // Whoever is led to a step of it has that open.
        let all = items.map { ChatItem(json: $0)! }
        #expect(ChatFeed.open("t", at: { $0.id == "s3" }, all, state: nil, opened: []).isSuperset(of: ["t", "went-m"]))
    }

    /// A press opens all of them, with one word to the computer where they were told folded, and another folds
    /// them, with one that came since.
    @Test func aPressOpensAndFoldsAllOfThem() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let all = asked() + woke(2, "The same.", over) + woke(3, Self.long, over(keeps: "x3"))
        talk.part = ["from": 1, "more": false, "left": ["t1": 2, "t2": 1]]
        talk.begin(with: all.filter { !["a1", "s1", "s2"].contains($0["id"] as? String) })
        try await talk.reach()
        let feed = talk.feed
        let missing = try JSONSerialization.data(withJSONObject: all.filter { ["a1", "s1", "s2"].contains($0["id"] as? String) })
        talk.answers["page"] = #""more":false,"items":"# + String(decoding: missing, as: UTF8.self)
        feed.press("t1")
        #expect(feed.opened == ["t1", "t2", "t3"])
        try await talk.until { feed.left.isEmpty }
        #expect(talk.asked("page").count == 1 && talk.asked("page").first?["group"] as? Bool == true)
        #expect(feed.rows.contains { $0.holds("s1") } && feed.rows.contains { $0.holds("s2") })
        talk.begin(with: all + woke(4, "So.", over(keeps: "x4")))
        try await talk.until { feed.items.contains { $0.id == "x4" } }
        #expect(feed.rows.contains { $0.holds("s4") })
        feed.press("t4")
        #expect(feed.opened.isEmpty)
        // A turn that nothing is one with is asked for alone.
        feed.press("t9")
        #expect(feed.opened == ["t9"])
    }
}
