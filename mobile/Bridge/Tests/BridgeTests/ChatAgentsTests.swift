import Foundation
import Testing

@testable import MoonshipBridge

/// How the sub-agents of a conversation are listed.
@Suite struct ChatAgentsTests {
    private func agent(_ id: String, _ at: Int, _ state: String = "done", in outer: String? = nil, _ more: [String: Any] = [:]) throws -> ChatItem {
        var fields: [String: Any] = ["id": id, "kind": "step", "verb": "agent", "at": at, "what": "Look at \(id)", "state": state]
        fields["in"] = outer
        return try #require(ChatItem(json: fields.merging(more) { $1 }))
    }

    private func flow(_ id: String, _ states: [String], phases: [String] = ["Find", "Check"], of phase: (Int) -> Int? = { $0 % 2 }) throws -> ChatItem {
        let members: [[String: Any]] = states.enumerated().map { at, state in
            var one: [String: Any] = ["id": "m\(at)", "label": "Read \(at)", "state": state, "opens": true, "model": "Haiku 5.5"]
            one["phase"] = phase(at)
            return one
        }
        let told: [String: Any] = ["name": "review", "phases": phases.map { ["title": $0] }, "members": members]
        return try agent(id, 5, states.contains("doing") ? "doing" : "done", ["workflow": told, "agent": ["type": "workflow"]])
    }

    private func lines(_ rows: [ChatAgentRow]) -> [String] {
        rows.map { row in
            let words: String =
                switch row.what {
                case .agent(let step): ChatAgents.name(step) + (row.number.map { " #\($0)" } ?? "")
                case .phase(let one): "\(one.isOpen ? "v" : ">") \(one.title ?? "Others") \(one.done)/\(one.of) \(one.state)"
                case .more(let count): "+\(count)"
                }
            return String(repeating: "  ", count: row.depth) + words
        }
    }

    @Test func thoseAtWorkComeFirstAndTheNewestOfEach() throws {
        let all = [try agent("a", 1), try agent("b", 2, "doing"), try agent("c", 3, "failed"), try agent("d", 4, "doing"), try agent("e", 3, in: "a")]
        let roots = ChatAgents.roots(all)
        #expect(roots.working.map(\.id) == ["d", "b"] && roots.ended.map(\.id) == ["c", "a"])
        // Whose own is not known is not lost.
        #expect(ChatAgents.roots([try agent("x", 1, in: "gone")]).ended.map(\.id) == ["x"])
        #expect(ChatAgents.working(all) == 2)
    }

    @Test func eachHasUnderItThoseItBegan() throws {
        let all = [try agent("a", 1), try agent("a2", 3, in: "a"), try agent("a1", 2, in: "a"), try agent("a11", 4, in: "a1"), try agent("b", 9)]
        let rows = ChatAgents.rows([all[4], all[0]], among: all)
        #expect(lines(rows) == ["Look at b", "Look at a", "  Look at a1", "    Look at a11", "  Look at a2"])
        // One that is in itself is told once.
        #expect(ChatAgents.rows([try agent("r", 1, in: "r")], among: [try agent("r", 1, in: "r")]).count == 1)
    }

    @Test func thoseOfOneNameAreCountedAsTheyWereBegun() throws {
        let same: [String: Any] = ["what": "Review\nthe parser"]
        let steps = [try agent("c", 3, "done", same), try agent("b", 2), try agent("a", 1, "doing", same)]
        #expect(lines(ChatAgents.rows(steps, among: steps)) == ["Review #2", "Look at b", "Review #1"])
    }

    @Test func whatCanBeReadSaysSo() throws {
        let one = try agent("a", 1, "done", ["agent": ["opens": true]])
        let rows = ChatAgents.rows([one, try agent("b", 2)], among: [])
        #expect(rows.map(\.opens) == [ChatWithin("a"), nil])
        let of = ChatAgents.rows([try flow("w", ["doing"], phases: [])], among: [])
        #expect(of.map(\.opens) == [nil, ChatWithin("w", member: "m0")])
    }

    @Test func aPhaseIsOpenWhileSomethingInItGoesOnOrWentWrong() throws {
        let step = try flow("w", ["done", "doing", "done", "waits"])
        #expect(lines(ChatAgents.rows([step], among: [])) == [
            "Look at w", "  > Find 2/2 done", "  v Check 0/2 doing", "    Read 1", "    Read 3",
        ])
        // A press has the last word.
        #expect(lines(ChatAgents.rows([step], among: [], turned: ["w/0", "w/1"])) == [
            "Look at w", "  v Find 2/2 done", "    Read 0", "    Read 2", "  > Check 0/2 doing",
        ])
        #expect(ChatAgents.working([step]) == 1)
        let failed = try flow("w", ["done", "waits", "failed", "waits"])
        #expect(lines(ChatAgents.rows([failed], among: [])) == [
            "Look at w", "  v Find 1/2 failed", "    Read 2", "    Read 0", "  > Check 0/2 waits",
        ])
        // Nobody is in it yet: there is nothing to open.
        let empty = try flow("w", ["doing"], of: { _ in 0 })
        #expect(lines(ChatAgents.rows([empty], among: [], turned: ["w/1"])).last == "  > Check 0/0 waits")
    }

    @Test func thoseInNoPhaseStandAfterThePhases() throws {
        let step = try flow("w", ["done", "doing"], of: { $0 == 0 ? 0 : 7 })
        #expect(lines(ChatAgents.rows([step], among: [])) == [
            "Look at w", "  > Find 1/1 done", "  > Check 0/0 waits", "  v Others 0/1 doing", "    Read 1",
        ])
        // Of a workflow without phases they stand under it.
        #expect(lines(ChatAgents.rows([try flow("w", ["done", "kept"], phases: [])], among: [])) == ["Look at w", "  Read 1", "  Read 0"])
    }

    @Test func ofManyTheFirstFewStandThere() throws {
        let states = ["done", "done", "doing", "waits", "failed", "done", "stopped", "kept", "done"]
        let step = try flow("w", states, phases: ["All"], of: { _ in 0 })
        #expect(lines(ChatAgents.rows([step], among: [])) == [
            "Look at w", "  v All 5/9 doing", "    Read 4", "    Read 2", "    Read 3", "    Read 6", "    Read 7", "    +4",
        ])
        #expect(ChatAgents.rows([step], among: [], turned: ["w/0/more"]).count == 11)
        // One more alone stands there itself.
        let six = try flow("w", Array(repeating: "doing", count: 6), phases: [])
        #expect(ChatAgents.rows([six], among: []).count == 7)
    }

    @Test func thoseOfAWorkflowStandInTheOrderOfItsPhases() throws {
        let step = try flow("w", ["done", "doing", "failed", "waits"], of: { $0 == 3 ? nil : 1 - $0 % 2 })
        let rows = ChatAgents.members(step)
        #expect(lines(rows) == ["Read 1", "Read 0", "Read 2", "Read 3"])
        #expect(rows.map(\.opens?.member) == ["m1", "m0", "m2", "m3"])
        #expect(ChatAgents.members(try agent("a", 1)).isEmpty)
    }

    @Test func howAPhaseStandsIsReadFromThoseInIt() throws {
        func state(_ states: String...) throws -> String { ChatAgents.state(of: try states.map { try agent("x", 1, $0) }) }
        #expect(try state("waits", "waits") == "waits")
        #expect(try state("done", "waits") == "doing")
        #expect(try state("failed", "doing") == "doing")
        #expect(try state("failed", "done", "waits") == "failed")
        #expect(try state("done", "kept") == "done")
        #expect(try state("done", "stopped") == "stopped")
        #expect(try state() == "waits")
    }
}
