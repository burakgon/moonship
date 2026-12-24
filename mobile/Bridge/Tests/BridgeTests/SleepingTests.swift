import Foundation
import Testing

@testable import MoonshipBridge

/// What a computer tells of agents asleep, and what it is asked.
@Suite struct SleepingTests {
    private func facts(
        _ code: UInt32, _ status: String = "idle", _ kind: String = "", ended: Bool = false, message: String = ""
    ) throws -> Facts {
        var w = Writer()
        w.tag(14, 7)
        w.string("Fix the login")
        w.string("claude")
        w.flag(ended)
        w.u32(code)
        for word in [status, kind, "claude-code", message] { w.string(word) }
        w.u64(9)
        w.flag(false)
        w.string("/project")
        w.string("")
        guard case .facts(let facts) = try Reply.decode(w.data) else { throw BridgeFailure.malformed }
        return facts
    }

    private func answer(_ json: String) throws -> ChatValue {
        var w = Writer()
        w.tag(18)
        w.string(json)
        return try ProjectAnswer.read(w.data)
    }

    @Test func howAnAgentStandsWithSleepIsReadWhereAProgramThatRunsHasNoExitStatus() throws {
        let asleep = try facts(2, "done", "The login is fixed.", message: "Asleep · Press Return to wake it")
        #expect(asleep.sleep == .asleep && asleep.sleepSays == "The login is fixed.")
        #expect(asleep.kind.isEmpty && asleep.exitStatus == nil)
        // An answer nobody has read rings on.
        #expect(asleep.needsAttention)
        #expect(try (1...5).map { try facts($0).sleep } == [.can, .asleep, .waking, .notWoken, .notNow])
        #expect(try (1...5).map { try facts($0).sleep.off } == [false, true, true, true, false])
        #expect(try facts(4, "error", "Its folder is no longer there.").sleepSays == "Its folder is no longer there.")
    }

    @Test func aQuestionKeepsItsKindAndSaysItselfWhyItsAgentCannotSleep() throws {
        let asks = try facts(5, "blocked", "permission")
        #expect(asks.kind == "permission" && asks.sleep == .notNow && asks.sleepSays == "Asks You")
    }

    @Test func aComputerThatPutsNoneToSleepAndAnEndedProgramReadAsBefore() throws {
        let before = try facts(0, "blocked", "permission")
        #expect(before.sleep == .untold && before.kind == "permission" && before.sleepSays.isEmpty)
        let ended = try facts(2, "", ended: true)
        #expect(ended.sleep == .untold && ended.exitStatus == 2)
    }

    /// What stands in the place of the kind is no kind either where a later
    /// computer tells a state this app has no word for.
    @Test func aStateOfALaterComputerIsNoneAndNoKind() throws {
        let later = try facts(9, "working", "Dreams of electric sheep")
        #expect(later.sleep == .untold && later.kind.isEmpty)
    }

    @Test func whatCameOfASleepIsReadForEachAgent() throws {
        let told = try SleepTold(
            answer(
                #"""
                {"slept":[{"id":7,"freed":671088640}],"asks":[{"id":9,"lost":[{"kind":"typed","names":[]},
                {"kind":"runs","names":["npm"],"count":1},{"kind":"runs","names":[],"count":2},
                {"kind":"words","names":["--beta","x"]},{"kind":"moon","names":[]}]}],"stays":[{"id":11,"why":"Working"}]}
                """#))
        #expect(told.slept == [7: 671_088_640] && told.stays == [11: "Working"])
        // One it cannot name is left out, and the agent stays awake all the same.
        #expect(
            told.asks == [
                9: [
                    Lost(.typed), Lost(.runs, names: ["npm"], count: 1), Lost(.runs, count: 2),
                    Lost(.words, names: ["--beta", "x"]),
                ]
            ])
        #expect(throws: BridgeFailure.self) { try SleepTold(answer(#"{"version":1}"#)) }
        // A figure nobody can reckon with ends nothing here.
        let odd = try SleepTold(
            answer(#"{"slept":[{"id":7,"freed":1e300},{"id":9,"freed":-5},{"id":11}],"asks":[],"stays":[]}"#))
        #expect(odd.slept == [7: 1 << 50, 9: 0, 11: 0])
    }

    @Test func whatThePersonWasToldOfIsSaidWithTheRequest() throws {
        #expect(try SleepWords.sleep([7, 9, 11], knowing: []) == ["sleep", "7,9,11"])
        #expect(try SleepWords.sleep([9], knowing: [.unseen, .typed]) == ["sleep", "9", "knowing", "typed,unseen"])
        #expect(try SleepWords.wake([7, 9]) == ["wake", "7,9"])
        // Nothing is asked for nobody.
        #expect(throws: BridgeFailure.self) { try SleepWords.wake([]) }
    }

    /// The computer keeps the conversation of each first and answers within
    /// two and a half minutes, however many they are; it is no reading, which
    /// may be sent anew on another way to the computer.
    @Test func aSleepHasTheTimeItsAgentsNeed() {
        let request = { (words: [String]) in ProjectRequest(args: words, connection: UUID()) }
        #expect(Request.projects(request(["sleep", "7"])).waitsForGit && !request(["sleep", "7"]).readOnly)
        #expect(!Request.projects(request(["wake", "7"])).waitsForGit && !request(["wake", "7"]).readOnly)
    }
}
