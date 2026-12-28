import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// The rows of an agent's work: what folds into one line and what that says.
@MainActor @Suite struct ChatWorkTests {
    private func item(_ json: [String: Any]) -> ChatItem { ChatItem(json: json)! }

    private func step(_ id: String, _ verb: String, _ more: [String: Any] = [:]) -> ChatItem {
        item(["id": id, "kind": "step", "turn": "t", "verb": verb, "state": "done"].merging(more) { $1 })
    }

    private func rows(
        _ items: [ChatItem], ended: Bool = false, shows: ChatShows = .everything, opened: Set<String> = [],
        more: [String: Any] = [:]
    ) -> [ChatFeed.Row] {
        let end: [String: Any] = ended ? ["ms": 72_000, "end": "done"] : [:]
        let turn = item(["id": "t", "kind": "turn", "at": 0, "began": 1].merging(end) { $1 }.merging(more) { $1 })
        let state = ended ? nil : ChatState(json: ["phase": "working"])
        return ChatFeed.rows([turn] + items, state: state, opened: opened, shows: shows)
    }

    /// Each row in short: what a line folds, and what stands under it.
    private func shape(_ rows: [ChatFeed.Row]) -> [String] {
        rows.map { row in
            switch row {
            case .steps(_, let folded, let shown, _), .agents(_, let folded, let shown, _):
                (folded.isEmpty ? "" : "\(folded.count) › ") + shown.map(\.id).joined(separator: " ")
            default: row.id
            }
        }
    }

    private func says(_ id: String, _ text: String = "So.") -> ChatItem {
        item(["id": id, "kind": "text", "turn": "t", "text": text])
    }

    /// With every step shown, what is over folds into one line, with the thoughts between, but for the last
    /// three of what a turn at work does last; what goes on never does.
    @Test func allStepsFoldsWhatIsOverButForTheLastThree() {
        let server = step("server", "run", ["state": "doing"])
        let thought = item(["id": "h", "kind": "thought", "turn": "t", "text": "Hm.", "ms": 6000])
        let quick = item(["id": "q", "kind": "thought", "turn": "t", "text": "Hm.", "ms": 600])
        let read = (0..<4).map { step("r\($0)", "read", ["what": "f\($0)"]) }
        let all = [server, read[0], thought, quick] + read[1...]
        #expect(shape(rows(all)) == ["turn-t", "2 › server r1 r2 r3"])
        guard case .steps(_, let folded, _, _) = rows(all)[1] else {
            Issue.record("no line")
            return
        }
        // One thing alone goes by its own words, whatever was thought.
        #expect(ChatWork.summary(folded) == "f0")
        #expect(shape(rows(all, opened: ["fold-server"])) == ["turn-t", "2 › server r0", "h", "r1 r2 r3"])
        // One alone is no line.
        #expect(shape(rows(Array(all.dropLast()))) == ["turn-t", "server r0", "h", "r1 r2"])
        // Once the agent says something all before that is over.
        #expect(shape(rows(all + [says("x"), step("n", "read", ["state": "doing"])])) == ["turn-t", "5 › server", "x", "n"])
    }

    /// Of a turn that was opened each stretch of work is a line, and where it has only one its steps stand there at
    /// once, whatever of them shows.
    @Test func anOpenedTurnHasALineForEachStretchOfWork() {
        let read = (0..<4).map { step("r\($0)", "read", ["what": "f\($0)"]) }
        for shows in [ChatShows.everything, .hide] {
            #expect(shape(rows(read, ended: true, shows: shows)) == ["turn-t"])
            #expect(shape(rows(read, ended: true, shows: shows, opened: ["t"])) == ["turn-t", "r0 r1 r2 r3"])
            let two = Array(read[..<2]) + [says("x")] + Array(read[2...]) + [says("y")]
            #expect(shape(rows(two, ended: true, shows: shows, opened: ["t"])) == ["turn-t", "2 › ", "x", "2 › ", "y", "foot-t"])
            #expect(
                shape(rows(two, ended: true, shows: shows, opened: ["t", "fold-r2"])) == ["turn-t", "2 › ", "x", "2 › r2 r3", "y", "foot-t"])
        }
        // That the person allowed one is of the work, and not a line between; a no is.
        func ask(_ choice: String) -> ChatItem {
            let choices = [["id": "yes", "name": "Yes"], ["id": "no", "name": "No", "no": true]]
            return item([
                "id": "q", "kind": "ask", "of": "allow", "turn": "t", "state": "answered", "choices": choices, "answer": ["choice": choice],
            ])
        }
        #expect(shape(rows([read[0], ask("yes"), read[1]], shows: .hide)) == ["turn-t", "3 › "])
        #expect(shape(rows([read[0], ask("yes"), read[1]], shows: .hide, opened: ["fold-r0"])) == ["turn-t", "3 › r0", "q", "r1"])
        #expect(shape(rows([read[0], ask("no"), read[1]], shows: .hide)) == ["turn-t", "r0", "q", "r1"])
        #expect(shape(rows([ask("yes")], shows: .hide)) == ["turn-t", "q"])
    }

    /// A line of several says what was done before what was only looked at, two kinds of it and how many others
    /// there were; a file counts once, and one alone is named; what came to nothing was only tried.
    @Test func aFoldedLineTellsTheTruth() {
        func read(_ what: String) -> ChatItem { step("r", "read", ["what": what]) }
        func edit(_ what: String, _ state: String = "done") -> ChatItem { step("e", "edit", ["what": what, "state": state]) }
        func run(_ more: [String: Any] = [:]) -> ChatItem { step("w", "run", ["title": "Ran", "what": "make"].merging(more) { $1 }) }
        let (search, fetch) = (step("s", "search"), step("f", "fetch"))
        let browser = step("b", "tool", ["what": "browser · click"])
        let thought = item(["id": "h", "kind": "thought", "turn": "t", "text": "Hm.", "ms": 9000])
        let ran = String(localized: "ran 1 command")
        let expected: [([ChatItem], String)] = [
            ([read("a.rs"), read("a.rs"), read("b.rs")], sentence(String(localized: "read \(2) files"))),
            ([edit("a", "failed"), edit("b", "refused"), edit("a", "failed")], sentence(String(localized: "tried to edit \(2) files"))),
            ([edit("a", "failed"), edit("b", "failed"), edit("src/a", "done")], sentence(String(localized: "edited \("a")"), name: "a")),
            ([run(["exit": 1]), run(["state": "refused"])], sentence(ran)),
            ([run(["state": "refused"]), read("a")], sentence(String(localized: "tried to run 1 command"), String(localized: "read \("a")"))),
            (
                [read("a"), search, run(), edit("src/b.rs"), fetch],
                sentence(ran, String(localized: "edited \("b.rs")"), String(localized: "\(3) other steps"))
            ),
            ([read("a"), search, search, run()], sentence(String(localized: "read \("a")"), ran, String(localized: "\(2) other steps"), name: "a")),
            ([browser, browser], sentence(String(localized: "used \("browser") \(2) times"), name: "browser")),
            ([step("x", "tool", ["what": "x"]), step("y", "tool")], ChatTime.steps(2)),
            ([thought, run(["about": "Build it"])], "Build it"),
            ([thought, thought], String(localized: "Thought \(2) times")),
            ([step("a", "agent"), step("b", "agent"), search], sentence(String(localized: "ran \(2) sub-agents"), String(localized: "searched once"))),
        ]
        for (steps, words) in expected { #expect(ChatWork.summary(steps) == words) }
        // What failed and was not put right since is counted; and so in the turn's line.
        let (went, failed) = (step("w", "run", ["exit": 0]), step("f", "run", ["exit": 101]))
        #expect(ChatWork.failed([failed, went]) == 0 && ChatWork.failed([went, failed, edit("a"), failed]) == 2)
        guard case .turn(_, _, _, let steps, _, let bad)? = rows([edit("a"), went, failed], ended: true).first else {
            Issue.record("no head")
            return
        }
        #expect(steps == 3 && bad == 1)
        // It is hidden with what worked only where it did.
        #expect(shape(rows([edit("a"), went, failed], shows: .hide)) == ["turn-t", "2 › f"])
        #expect(ChatStep.end(failed) == String(localized: "exit \("101")"))
        #expect(ChatStep.end(step("s", "run", ["state": "stopped", "ms": 9000])) == String(localized: "stopped"))
        #expect(ChatStep.end(step("s", "read", ["ms": 9000])).isEmpty)
        let hits = step("s", "search", ["out": "a.rs:1: x\na.rs:7: x\nb.rs:2: x\n"])
        #expect(ChatStep.end(hits) == String(localized: "\(2) files"))
        #expect(ChatStep.end(step("s", "search", ["out": "a.rs\nb.rs\n"])) == String(localized: "\(2) found"))
    }

    /// `name`: what it begins with where a language has a name first, which stays as it is written.
    private func sentence(_ parts: String..., name: String? = nil) -> String {
        let words = parts.joined(separator: ", ")
        if let name, words.hasPrefix(name) { return words }
        return words.prefix(1).uppercased() + words.dropFirst()
    }

    /// One that failed and was put right later in its turn went well, as its program says: it is no alarm, is not
    /// counted, and folds with what worked; its line says how it ended.
    @Test func whatWasPutRightIsNoAlarm() {
        let mended = step("f", "run", ["exit": 1, "mended": "w"])
        #expect(mended.well && !mended.bad && !ChatFeed.wentWrong(mended) && ChatWork.failed([mended]) == 0)
        #expect(ChatStep.end(mended) == String(localized: "exit \("1")"))
        #expect(shape(rows([mended, step("e", "edit"), step("w", "run")], shows: .hide)) == ["turn-t", "3 › "])
        #expect(shape(rows([mended, says("x")], ended: true, shows: .hide)) == ["turn-t", "x", "foot-t"])
        // The turn says how many are wrong still, where its program does.
        let told = rows([mended, says("x")], ended: true, more: ["steps": 12, "failed": 2])
        guard case .turn(_, _, _, let steps, _, let failed)? = told.first else {
            Issue.record("no head")
            return
        }
        #expect(steps == 12 && failed == 2)
    }

    /// All edits of a file in a stretch are one row, with what they come to, where the first of them stood; it opens to
    /// what each of them changed.
    @Test func editsOfOneFileAreOneRow() {
        func edit(_ id: String, _ times: Int, _ add: Int, _ more: [String: Any] = [:]) -> ChatItem {
            let again: [String: Any] = times > 1 ? ["again": ["of": "e1", "times": times, "add": add, "del": times]] : [:]
            let own: [String: Any] = ["title": "Edited", "what": "src/search.ts", "add": 1, "del": 1, "diff": "@@ -1 +1 @@\n-a\n+\(id)"]
            return step(id, "edit", own.merging(again) { $1 }.merging(more) { $1 })
        }
        let all = [edit("e1", 1, 1), step("r", "read"), edit("e2", 2, 4), edit("e3", 3, 9)]
        let joined = ChatWork.joined(all)
        #expect(joined.map(\.id) == ["e1", "r"] && joined[0].edits == ["e1", "e2", "e3"] && joined[0].times == 3)
        #expect(joined[0]["add"]?.int == 9 && joined[0]["del"]?.int == 3 && joined[0]["diff"] == nil)
        #expect(ChatWork.joined(joined).map(\.id) == ["e1", "r"] && ChatWork.joined(joined)[0].times == 3)
        // One row alone says more than a line in its place; and whoever looks for one of them is led to it.
        let shown = rows(all.filter { $0.id != "r" }, shows: .hide)
        #expect(shape(shown) == ["turn-t", "e1"] && shown[1].shows("e2") && shown[1].holds("e3"))
        // The end of the stretch alone draws the same row.
        #expect(ChatWork.joined([all[3]]).map(\.id) == ["e1"] && ChatWork.joined([all[3]])[0].times == 3)
        // One that is made now, and one that did not fit, stand by themselves.
        #expect(ChatWork.joined(all + [edit("e4", 1, 1, ["state": "doing"])]).map(\.id) == ["e1", "r", "e4"])
        #expect(ChatWork.joined([edit("e1", 1, 1, ["state": "failed"]), all[2], all[3]]).map(\.id) == ["e1", "e2"])
        // A program that does not say it has a row for each.
        #expect(ChatWork.joined([all[0], all[0]]).count == 2)
    }

    private func agent(_ id: String, _ state: String, _ more: [String: Any] = [:]) -> ChatItem {
        step(id, "agent", ["state": state, "what": "Look at \(id)"].merging(more) { $1 })
    }

    /// Three sub-agents begun in a row have a line over them, and each has its own under it while one of them works,
    /// with what it does or what came of it. The person shuts them; once all are over the line stands for them.
    @Test func severalSubAgentsStandUnderOneLine() {
        let all = [
            agent("a", "doing", ["does": ["text": "Reading a.rs"]]), agent("b", "failed", ["came": "No such place."]),
            agent("c", "done", ["came": "It is in b.rs."]),
        ]
        for shows in [ChatShows.everything, .hide] {
            #expect(shape(rows(all, shows: shows)) == ["turn-t", "3 › a a-says b b-says c c-says"])
            #expect(shape(rows(all, shows: shows, opened: ["agents-a-shut"])) == ["turn-t", "3 › "])
            let over = all.map { agent($0.id, "done") }
            #expect(shape(rows(over, shows: shows)) == ["turn-t", "3 › "])
            #expect(shape(rows(over, shows: shows, opened: ["agents-a"])) == ["turn-t", "3 › a b c"])
            // What is around them folds by itself.
            #expect(shape(rows([step("r1", "read"), step("r2", "read")] + over, ended: true, shows: shows, opened: ["t"])).last == "3 › ")
        }
        #expect(
            ChatWork.stand(all)
                == [String(localized: "\(1) done"), String(localized: "\(1) working"), String(localized: "\(1) failed")].joined(separator: ", "))
        #expect(ChatWork.stand([all[0], all[0]]).isEmpty && ChatWork.stand([all[2], all[2]]).isEmpty)
        // One that asks the person stays in sight, and says so.
        let asks = item(["id": "q", "kind": "ask", "turn": "t", "in": "a", "state": "open"])
        guard case .agents(_, _, let shown, _) = rows(all + [asks], opened: ["agents-a-shut"])[1] else {
            Issue.record("no line")
            return
        }
        #expect(shown.map(\.id) == ["a", "a-says"] && shown[1]["asks"]?.bool == true)
        // Two have a line each, also where what worked is hidden; and one whose steps are told shows the last of them.
        #expect(shape(rows(Array(all.dropFirst()), shows: .hide)) == ["turn-t", "b b-says c c-says"])
        let own = step("r", "read", ["in": "a", "state": "doing"])
        #expect(shape(rows([all[0], own])) == ["turn-t", "a r"])
        // It goes by what it was given.
        #expect(all[0].given == "Look at a" && step("x", "agent", ["what": "\n Survey\nthe parser"]).given == "Survey" && own.given == nil)
        // A press on one of them, in a turn that is over, opens the way to it.
        let turn = item(["id": "t", "kind": "turn", "began": 1, "ms": 9000, "end": "done"])
        #expect(ChatFeed.open("t", at: { $0.id == "b" }, [turn] + all, state: nil, opened: ["agents-a-shut"]) == ["t", "agents-a"])
        let ran = [agent("a", "done", ["began": 1e12, "ms": 5000]), agent("b", "done", ["began": 1e12 + 3000, "ms": 9000])]
        #expect(ChatAgentsLine.took(ran) == 12_000)
    }

    /// Of many those at work are in sight, each where it began, until all of them are asked for.
    @Test func ofManySubAgentsThoseAtWorkAreInSight() {
        let many = (0..<9).map { agent("\($0)", $0 % 2 == 0 ? "done" : "doing") }
        #expect(shape(rows(many)) == ["turn-t", "9 › 0 1 3 5 7"])
        #expect(shape(rows(many, opened: ["agents-0"])) == ["turn-t", "9 › 0 1 2 3 4 5 6 7 8"])
        // One more than fit is no line of its own.
        #expect(shape(rows(Array(many[..<6]))) == ["turn-t", "6 › 0 1 2 3 4 5"])
    }

    /// Under a turn that is over they stay together while one of them works, with those begun beside it.
    @Test func subAgentsAtWorkStayUnderATurnThatIsOver() {
        let all = [agent("a", "done"), agent("b", "doing"), agent("c", "done"), step("r", "read"), agent("d", "done"), says("x")]
        #expect(shape(rows(all, ended: true)) == ["turn-t", "x", "3 › a b c"])
        #expect(shape(rows(all.map { $0.id == "b" ? agent("b", "done") : $0 }, ended: true)) == ["turn-t", "x", "foot-t"])
    }

    /// Of what a command printed the last lines stand in the chat, of what was found the first,
    /// and how much more there is.
    @Test func whatAStepPrintedStandsInPartsWithHowMuchMoreThereIs() {
        let out = (1...26).map(String.init).joined(separator: "\n") + "\n\n"
        let (end, earlier) = ChatWork.part(Printed.lines(out), end: true, letters: 40)
        #expect(end.first?.words == "15" && end.last?.words == "26" && earlier == 14)
        let (first, more) = ChatWork.part(Printed.lines(out), end: false, letters: 40)
        #expect(first.first?.words == "1" && first.last?.words == "12" && more == 14)
        // A long line takes the room of several, and one alone is cut.
        let long = String(repeating: "x", count: 200)
        #expect(ChatWork.part(Printed.lines("a\nb\n" + long + "\n" + long), end: true, letters: 20).lines.map(\.words) == [long])
        #expect(ChatWork.part(Printed.lines(String(repeating: "x", count: 5000)), end: true, letters: 20).lines[0].words.count == 240)
        #expect(ChatPrinted.more(14, cut: 0, out: out, shown: end, end: true) == String(localized: "\(14) earlier lines"))
        #expect(ChatPrinted.more(0, cut: 0, out: "a", shown: Printed.lines("a"), end: true) == nil)
        #expect(ChatPrinted.more(0, cut: 90_000, out: "a", shown: Printed.lines("a"), end: true)?.contains("90") == true)
    }

    /// One file that a turn changed is named under its answer: as its computer names it, else
    /// by the edits of the turn.
    @Test func oneFileATurnChangedIsNamed() {
        func named(_ more: [String: Any], _ steps: [ChatItem]) -> String? {
            let words = item(["id": "x", "kind": "text", "turn": "t", "text": "It is mended."])
            guard
                case .foot(_, _, _, let file)? = rows(steps + [words], ended: true, more: more.merging(["add": 12]) { $1 })
                    .last
            else { return "no foot" }
            return file
        }
        let edit = step("e", "edit", ["what": "src/render.rs"])
        #expect(named(["files": 1], [edit, edit]) == "render.rs")
        #expect(named(["files": 1, "checkpoint": ["file": "docs/guide.md"]], []) == "guide.md")
        #expect(named(["files": 1], []) == nil && named(["files": 2], [edit]) == nil)
    }
}
