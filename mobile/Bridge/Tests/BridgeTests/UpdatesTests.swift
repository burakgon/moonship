import Foundation
import Testing

@testable import MoonshipBridge

/// What a computer tells of versions and updates, and what is asked of it.
@Suite struct UpdatesTests {
    /// A list of one Terminal with everything before its last part, as the
    /// computers write it.
    private func list(_ tail: (inout Writer) -> Void) throws -> Sidebar {
        var w = Writer()
        w.tag(13, 1, 0, 7, 0, 0, 0, 8)
        w.u64(17)
        w.u64(32)
        w.u32(0)
        w.u32(0)
        w.u32(0)
        w.u64(5060)
        w.u32(0)
        w.u32(1)
        // The workspaces, the marks, the muted, those looked at, the bell and the plans.
        for _ in 0..<4 { w.u32(0) }
        w.u64(44)
        w.u32(3)
        w.u32(0)
        w.u32(1)
        tail(&w)
        guard case .sidebar(let list) = try Reply.decode(w.data) else { throw BridgeFailure.malformed }
        return list
    }

    private let book = """
        [{"id":4,"kind":"moonship","profile":"moonship","title":"Moonship","from":"0.46.0","to":"0.47.0","state":"runs","terminal":9},
        {"id":5,"kind":"update","profile":"codex","profiles":["codex","codex@work"],"title":"Codex","from":"0.178.0",
        "to":"0.179.0","state":"waits","at_work":2},{"id":6,"kind":"dream","profile":"pi","title":"Pi","state":"later"},{"id":7}]
        """

    @Test func theUpdatesStandAtTheListsVeryEndBehindTheHelpersAndTheAgentsAsleep() throws {
        let none = try list { _ in }
        #expect(none.updates.isEmpty)
        let told = try list { w in
            w.u32(1)
            w.u32(12)
            w.string("0123456789abcdef")
            w.u32(1)
            w.u32(1)
            w.u32(7)
            w.u64(5000)
            w.u32(1)
            w.string(book)
            w.u32(1)
        }
        #expect(told.updates.map(\.id) == [4, 5, 6] && told.list?.unread == 3 && told.awake)
        #expect(told.updates[1].state == .waits(2) && told.updates[1].profiles == ["codex", "codex@work"])
        // What a later version names goes on as what this one knows.
        #expect(told.updates[2].kind == .update && told.updates[2].state == .runs)
        // A part that does not read leaves the list as it is.
        let torn = try list { w in
            w.u32(900)
            w.u32(1)
        }
        #expect(torn.updates.isEmpty && torn.list == none.list && torn.ordered == [7])
    }

    @Test func howAnUpdateStandsIsReadWithWhatBelongsToIt() {
        func one(_ words: String) -> UpdateEntry? {
            UpdateEntry.book(reading: #"[{"id":3,"kind":"moonship","profile":"moonship",\#(words)}]"#).first
        }
        #expect(one(#""state":"asks","says":"Continue? [y/N]""#)?.state == .asks("Continue? [y/N]"))
        #expect(one(#""state":"quiet","minutes":2,"terminal":9"#)?.state == .quiet(2))
        #expect(one(#""state":"failed","says":"The disk is full""#)?.state == .failed("The disk is full"))
        #expect(one(#""state":"cut","says":"Moonship ended""#)?.state == .cut("Moonship ended"))
        let done = one(#""state":"done","to":"0.47.0","on":"studio","kept":1,"window":"waits""#)
        #expect(done?.state == .done && done?.on == "studio" && done?.kept == 1 && done?.windowWaits == true)
        #expect(UpdateEntry.book(reading: "").isEmpty && UpdateEntry.book(reading: "{}").isEmpty)
    }

    @Test func whatIsAskedOfAComputerIsWrittenAsItReadsIt() throws {
        var version = Writer()
        version.tag(65)
        version.string("codex@work")
        version.u32(1)
        #expect(try Request.versions("codex@work", fresh: true).encode().dropFirst(4) == version.data)
        var updates = Writer()
        updates.tag(131, 2)
        updates.string("now")
        updates.string("5")
        #expect(try Request.updates(["now", "5"]).encode().dropFirst(4) == updates.data)
        let codex = VersionReading(installed: "0.178.0", newest: "0.179.0", state: .behind, runs: true, beside: true)
        #expect(
            UpdateOrder(profiles: ["codex", "codex@work"], title: "Codex", reading: codex).word
                == #"{"beside":true,"from":"0.178.0","kind":"update","profile":"codex","profiles":["codex","codex@work"],"title":"Codex","to":"0.179.0"}"#
        )
        let moonship = VersionReading(newest: "0.47.0", state: .behind, runs: true)
        #expect(
            UpdateOrder(moonship: moonship, title: "Studio", on: "studio").word
                == #"{"kind":"moonship","on":"studio","profile":"moonship","title":"Studio","to":"0.47.0"}"#)
    }

    @Test func aVersionAndWhatAComputerCanAreReadAsFarAsTheyAreKnown() throws {
        let reading = try #require(
            VersionReading(
                json: """
                    {"profile":"codex","program":"/usr/bin/codex","installed":"0.178.0","newest":"0.179.0","state":"behind",
                    "method":"npm","command":"npm install -g @openai/codex","runs":true,"busy":1,"read":5}
                    """))
        #expect(reading.updatable && reading.program == "/usr/bin/codex" && !reading.beside)
        #expect(VersionReading(json: #"{"state":"dreaming"}"#)?.state == .unknown && VersionReading(json: "[]") == nil)
        let can = UpdateAbility(reading: #"{"profiles":[],"agentVersions":true,"agentUpdates":true}"#)
        #expect(can == UpdateAbility(versions: true, agents: true) && UpdateAbility(reading: "no") == nil)
    }

    /// Two profiles of one program are one thing; what is behind comes first,
    /// Moonship before the agents.
    @Test func eachProgramIsListedOnceAndWhatIsBehindFirst() {
        func profile(_ id: String, _ agent: String) -> AgentProfile { AgentProfile(id: id, agent: agent, title: id) }
        func reading(_ program: String, _ state: VersionReading.State) -> VersionReading {
            VersionReading(program: program, installed: "1.0", newest: "1.1", state: state, runs: true)
        }
        let profiles = [
            profile("claude", "claude"), profile("codex", "codex"), profile("codex@work", "codex"), profile("pi", "pi"),
            profile("opencode", "opencode"),
        ]
        let readings = [
            "claude": reading("/bin/claude", .current), "codex": reading("/bin/codex", .behind),
            "codex@work": reading("/bin/codex", .behind), "pi": reading("", .missing),
        ]
        var agents = UpdateThing.agents(profiles, readings: readings, book: [])
        // Pi is not installed there, and nothing was told of OpenCode yet.
        #expect(agents.map(\.id) == ["claude", "codex"] && agents[1].profiles.count == 2 && agents[1].title == "Codex")
        let moonship = UpdateThing(moonship: VersionReading(installed: "0.47.0", state: .current))
        #expect(UpdateThing.inOrder([moonship] + agents).map(\.id) == ["codex", "moonship", "claude"])
        // An update is that of the program, whichever profile it was asked as.
        let done = UpdateEntry(id: 5, profiles: ["codex@work", "codex"], state: .done)
        agents = UpdateThing.agents(profiles, readings: readings, book: [done])
        #expect(agents[1].entry == done && !agents[1].behind && !agents[1].underWay)
        let failed = UpdateEntry(id: 6, profiles: ["codex"], state: .failed("The disk is full"))
        agents = UpdateThing.agents(profiles, readings: readings, book: [done, failed])
        #expect(agents[1].entry == failed && agents[1].behind)
        // What this phone knows only by its update has a row all the same.
        let there = UpdateThing(
            known: UpdateEntry(id: 7, kind: .moonship, profiles: ["moonship"], on: "studio", state: .runs))
        #expect(there.isMoonship && there.elsewhere == "studio" && there.underWay && moonship.elsewhere == nil)
    }
}
