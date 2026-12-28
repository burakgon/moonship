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

    /// With every step shown, what ended folds while the turn runs but for the last three of it,
    /// with the thoughts between; what goes on never does.
    @Test func allStepsFoldsWhatEndedButForTheLastThree() {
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
        #expect(ChatWork.summary(folded) == sentence(String(localized: "read 1 file"), String(localized: "thought once")))
        #expect(shape(rows(all, opened: ["fold-server"])) == ["turn-t", "2 › server r0", "h", "r1 r2 r3"])
        // One alone is no line, and over, the turn is one.
        #expect(shape(rows(Array(all.dropLast()))) == ["turn-t", "server r0", "h", "r1 r2"])
        #expect(shape(rows(read, ended: true)) == ["turn-t"])
        #expect(shape(rows(read, ended: true, opened: ["t"])) == ["turn-t", "r0 r1 r2 r3"])
    }

    private func sentence(_ parts: String...) -> String {
        let words = parts.joined(separator: ", ")
        return words.prefix(1).uppercased() + words.dropFirst()
    }

    /// A folded line counts a file once, names the kinds in the order they were used, and says
    /// what failed and was not mended since; and so does the turn's.
    @Test func aFoldedLineTellsTheTruth() {
        let edit = step("e", "edit", ["what": "src/render.rs"])
        let (went, failed) = (step("w", "run", ["exit": 0]), step("f", "run", ["exit": 101]))
        #expect(
            ChatWork.summary([failed, edit, edit, step("r", "read", ["what": "a.rs, b.rs"]), step("x", "tool")])
                == sentence(
                    String(localized: "ran 1 command"), String(localized: "edited 1 file"),
                    String(localized: "read \(2) files"), String(localized: "1 other step")))
        #expect(ChatWork.failed([failed, went]) == 0 && ChatWork.failed([went, failed, edit, failed]) == 2)
        guard case .turn(_, _, _, let steps, _, let bad)? = rows([edit, went, failed], ended: true).first else {
            Issue.record("no head")
            return
        }
        #expect(steps == 3 && bad == 1)
        // It is hidden with what worked only where it did.
        #expect(shape(rows([edit, went, failed], shows: .hide)) == ["turn-t", "2 › f"])
        #expect(ChatStep.end(failed) == String(localized: "exit \("101")"))
        #expect(ChatStep.end(step("s", "run", ["state": "stopped", "ms": 9000])) == String(localized: "stopped"))
        #expect(ChatStep.end(step("s", "read", ["ms": 9000])).isEmpty)
        let hits = step("s", "search", ["out": "a.rs:1: x\na.rs:7: x\nb.rs:2: x\n"])
        #expect(ChatStep.end(hits) == String(localized: "\(2) files"))
        #expect(ChatStep.end(step("s", "search", ["out": "a.rs\nb.rs\n"])) == String(localized: "\(2) found"))
    }

    /// Three sub-agents begun in a row are one line, which opens to them. One that asks the
    /// person stays in sight, and one whose steps are not told says itself what it does.
    @Test func severalSubAgentsAreOneLine() {
        func agent(_ id: String, _ state: String, _ more: [String: Any] = [:]) -> ChatItem {
            step(id, "agent", ["state": state].merging(more) { $1 })
        }
        let all = [
            agent("a", "doing", ["does": ["text": "Reading a.rs"]]), agent("b", "failed", ["came": "No such place."]),
            agent("c", "done", ["came": "It is in b.rs."]),
        ]
        #expect(shape(rows(all)) == ["turn-t", "3 › "])
        #expect(ChatWork.stand(all) == String(localized: "\(1) working") + ", " + String(localized: "\(1) failed"))
        #expect(shape(rows(all, opened: ["agents-a"])) == ["turn-t", "3 › a a-says b b-says c c-says"])
        let asks = item(["id": "q", "kind": "ask", "turn": "t", "in": "a", "state": "open"])
        #expect(shape(rows(all + [asks])) == ["turn-t", "3 › a a-says"])
        // Hidden is what worked: they stay together until each of them did, and what is around
        // them folds by itself.
        let read = [step("r1", "read"), step("r2", "read")]
        #expect(shape(rows(read + all, shows: .hide)) == ["turn-t", "2 › ", "3 › "])
        #expect(shape(rows(read + all.map { agent($0.id, "done") }, shows: .hide)) == ["turn-t", "5 › "])
        // Two have a line each; and one whose steps are told shows the last of them.
        #expect(shape(rows(Array(all.dropFirst()))) == ["turn-t", "b b-says c c-says"])
        let own = step("r", "read", ["in": "a", "state": "doing"])
        #expect(shape(rows([all[0], own])) == ["turn-t", "a r"])
        // A press on one of them, in a turn that is over, opens the way to it.
        let turn = item(["id": "t", "kind": "turn", "began": 1, "ms": 9000, "end": "done"])
        #expect(ChatFeed.open("t", at: { $0.id == "b" }, [turn] + all, state: nil, opened: []) == ["t", "agents-a"])
        let ran = [agent("a", "done", ["began": 1e12, "ms": 5000]), agent("b", "done", ["began": 1e12 + 3000, "ms": 9000])]
        #expect(ChatAgentsLine.took(ran) == 12_000)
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
