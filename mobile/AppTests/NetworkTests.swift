import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// What this phone reaches through its computers: which of them are on it and
/// by which way, what is offered, what leaves and comes back, and what each of
/// them is told of this phone. One test after another: they share the phone's
/// own name and what a person has put away.
@MainActor @Suite(.serialized) struct NetworkTests {
    private typealias Row = ScriptedNetwork.Row

    /// A window that keeps nothing beyond itself.
    @MainActor private final class Room {
        let fleet: Fleet
        private let name: String?
        private let passed: Set<Data>

        init() {
            (name, passed) = (ThisPhone.shared.given, Preferences.shared.passed)
            try? ThisPhone.shared.call("")
            Preferences.shared.passed = []
            var kept = [Departed.Entry]()
            let departed = Departed(read: { kept }, save: { kept = $0 })
            fleet = Fleet(windows: ProfileWindows(departed: departed))
            fleet.started = true
            fleet.locked = false
        }

        func close() {
            fleet.shutdown()
            try? ThisPhone.shared.call(name ?? "")
            Preferences.shared.passed = passed
        }

        /// A computer that is connected, and says what `script` has.
        func computer(_ name: String, _ script: ScriptedNetwork, asked: Bool = true) async throws -> Computer {
            var profile = Profile(name: name, endpoint: Endpoint(host: name.lowercased() + ".invalid", user: "test"))
            profile.installation = ScriptedNetwork.installation(of: name)
            script.name = name
            let host = fleet.add(profile)
            host.bridge = Bridge(ScriptedNetwork.StillPipe())
            host.neighbours.script = script
            host.state = .online
            if asked { try await ask(host) }
            return host
        }

        func ask(_ host: Computer) async throws { try await host.neighbours.tell(on: host) }

        /// By its name, wherever it came from.
        func named(_ name: String) -> Computer? { fleet.computers.first { $0.profile.name == name } }
        var names: [String] { fleet.computers.map(\.profile.name) }
    }

    private func until(_ met: () -> Bool, _ place: SourceLocation = #_sourceLocation) async throws {
        for _ in 0..<400 where !met() { try await Task.sleep(for: .milliseconds(10)) }
        try #require(met(), sourceLocation: place)
    }

    private func said(_ key: String.LocalizationValue) -> String { String(localized: key) }

    // MARK: Which computers are on this phone

    @Test func whatAComputerGivesThisPhoneIsOnItEachOnce() async throws {
        let room = Room()
        defer { room.close() }
        let mac = try await room.computer(
            "Mac",
            ScriptedNetwork([
                Row("studio", title: "Studio", kind: "server", yours: true), Row("pc"),
                Row("new", yours: true, reached: false),
            ]))
        #expect(room.names == ["Mac", "Studio"])
        let studio = try #require(room.named("Studio"))
        #expect(!studio.profile.byItself && studio.profile.ways == [Way(over: mac.id, name: "studio", title: "Studio")])
        #expect(studio.profile.device == .server)
        #expect(studio.profile.installation == ScriptedNetwork.installation(of: "studio"))
        #expect(studio.throughName == said("Through \("Mac")") && studio.hop === mac)
        #expect(room.fleet.news?.words == said("\(2) computers are on this phone now"))
        // The same one of another computer is one more way to it, and no news.
        room.fleet.news = nil
        let same = ScriptedNetwork([Row("st", title: "St", yours: true)])
        same.rows[0].installation = ScriptedNetwork.installation(of: "studio")
        let desk = try await room.computer("Desk", same)
        #expect(room.names == ["Mac", "Studio", "Desk"] && studio.profile.name == "Studio")
        #expect(studio.profile.ways.map(\.over) == [mac.id, desk.id] && room.fleet.news == nil)
        // One of the two ways was taken back: it stays by the other.
        mac.neighbours.script?.turn { $0.rows[0].yours = false }
        try await room.ask(mac)
        #expect(room.names == ["Mac", "Studio", "Desk"] && studio.profile.ways.map(\.over) == [desk.id])
    }

    @Test func aComputerWithAnAddressKeepsItAndGetsAWay() async throws {
        let room = Room()
        defer { room.close() }
        let studio = try await room.computer("studio", ScriptedNetwork(), asked: false)
        let mac = try await room.computer("Mac", ScriptedNetwork([Row("studio", yours: true)]))
        #expect(room.names == ["studio", "Mac"] && room.fleet.news == nil)
        #expect(studio.profile.byItself && studio.profile.ways.map(\.over) == [mac.id] && studio.hop == nil)
        mac.neighbours.script?.turn { $0.rows[0].yours = false }
        try await room.ask(mac)
        #expect(room.names == ["studio", "Mac"] && studio.profile.ways.isEmpty)
    }

    @Test func aComputerThatIsTakenAwayThereClosesHereAndIsTheSameOnceItComesBack() async throws {
        let room = Room()
        defer { room.close() }
        let mac = try await room.computer("Mac", ScriptedNetwork([Row("studio", yours: true), Row("pc", yours: true)]))
        let studio = try #require(room.named("studio"))
        studio.profile.selected = 12
        room.fleet.show(studio)
        room.fleet.panel = .connection(studio.id)
        mac.neighbours.script?.turn { $0.rows[0].yours = false }
        try await room.ask(mac)
        // Its page closes, and another computer is in front.
        #expect(room.names == ["Mac", "pc"] && room.fleet.panel == nil && room.fleet.current === mac)
        #expect(room.fleet.news?.words == said("\("studio") is no longer on this phone"))
        // It is not offered in the row the next moment, and can be put back on the map.
        #expect(room.fleet.offering == nil && room.fleet.offers.map { $0.rows.map(\.name) } == [["studio"]])
        mac.neighbours.script?.turn { $0.rows[0].yours = true }
        try await room.ask(mac)
        let back = try #require(room.named("studio"))
        #expect(back !== studio && back.id == studio.id && back.profile.selected == 12)
    }

    @Test func severalThatLeaveAreNamedInOneSentence() async throws {
        let room = Room()
        defer { room.close() }
        let rows = ["studio", "mac-mini", "pc"].map { Row($0, yours: true) }
        let mac = try await room.computer("Mac", ScriptedNetwork(rows))
        mac.neighbours.script?.turn { script in for at in script.rows.indices { script.rows[at].yours = false } }
        try await room.ask(mac)
        #expect(room.names == ["Mac"])
        #expect(
            room.fleet.news?.words
                == said("\(["studio", "mac-mini", "pc"].inWords) are no longer on this phone"))
    }

    @Test func aComputerIsCalledAsItIsThereUntilItHasANameHere() async throws {
        let room = Room()
        defer { room.close() }
        let mac = try await room.computer("Mac", ScriptedNetwork([Row("studio", title: "Studio", yours: true)]))
        let studio = try #require(room.named("Studio"))
        mac.neighbours.script?.turn { $0.rows[0].title = "Atelier" }
        try await room.ask(mac)
        #expect(studio.profile.name == "Atelier")
        room.fleet.name(studio, " Work ")
        mac.neighbours.script?.turn { $0.rows[0].title = "Studio" }
        try await room.ask(mac)
        #expect(studio.profile.name == "Work" && studio.profile.ways.map(\.title) == ["Studio"])
        // With nothing written it goes by its own again.
        room.fleet.name(studio, "")
        #expect(studio.profile.name == "Studio")
    }

    @Test func aPhoneThatWasRemovedKeepsItsComputersUntilItsPersonSaysMore() async throws {
        let room = Room()
        defer { room.close() }
        let script = ScriptedNetwork([Row("studio", yours: true), Row("pc")])
        let mac = try await room.computer("Mac", script)
        script.turn { $0.phone = nil }
        try await room.ask(mac)
        #expect(mac.forgot && room.names == ["Mac", "studio"] && room.fleet.forgotten === mac)
        #expect(room.fleet.offers.isEmpty && NetworkLine(room.fleet) == .forgot(mac))
        #expect(mac.profile.phone == nil && !mac.listsThisPhone)
        // Asked again on every connection, it is not told to know the phone by that.
        #expect(script.told.last == [])
        room.fleet.connectAgain(mac)
        try await until { !mac.forgot }
        // It hears both in one go: the phone, and what the phone still has through it.
        #expect(script.told.last == [.join, .use(["studio"])] && mac.listsThisPhone)
        // Where it cannot be asked its code is needed.
        mac.state = .suspended
        room.fleet.connectAgain(mac)
        guard case .add(.scan, nil) = room.fleet.panel else {
            Issue.record("No code is scanned")
            return
        }
    }

    // MARK: What is offered

    @Test func whatAComputerHasMoreIsOfferedOnceAndOfOneComputer() async throws {
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let script = ScriptedNetwork([Row("studio"), Row("pc"), Row("never", reached: false)])
        let mac = try await room.computer("Mac", script)
        let desk = try await room.computer("Desk", ScriptedNetwork([Row("pc"), Row("nas"), Row("Mac")]))
        // The one that both have stands with the first, and one that is here is not offered.
        #expect(fleet.offers.map { $0.rows.map(\.name) } == [["studio", "pc"], ["nas"]])
        #expect(fleet.offers.map(\.all) == [true, false])
        let first = try #require(fleet.offering)
        #expect(first.host === mac && first.rows.count == 2 && first.all && NetworkLine(fleet) == .more(first))
        // Put away, the row is about the next one, and then about none.
        fleet.pass(first)
        #expect(fleet.offering?.host === desk && fleet.offering?.all == false)
        fleet.pass(try #require(fleet.offering))
        #expect(fleet.offering == nil && fleet.offers.count == 2 && NetworkLine(fleet) == nil)
        // One that nobody put away brings it back, alone.
        script.turn { $0.rows.append(Row("orion")) }
        try await room.ask(mac)
        #expect(fleet.offering?.rows.map(\.name) == ["orion"] && fleet.offering?.all == false)
        // Those of a computer that is away wait, last on the map.
        mac.state = .suspended
        #expect(fleet.offers.map { $0.host.profile.name } == ["Desk", "Mac"])
        #expect(fleet.offers.map(\.ready) == [true, false] && fleet.offering == nil)
    }

    @Test func onePressAsksForAllOfThemOrForThoseItNames() async throws {
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let script = ScriptedNetwork([Row("studio"), Row("pc"), Row("nas")])
        script.takes = .milliseconds(60)
        let mac = try await room.computer("Mac", script)
        let offer = try #require(fleet.offering)
        // One of them by its own plus, on the map.
        fleet.use(offer, only: offer.rows[1])
        try await until { mac.neighbours.comes("pc") }
        #expect(!mac.neighbours.comes("studio") && fleet.offers.first?.comes == true)
        try await until { room.named("pc") != nil }
        #expect(script.told.last == [.use(["pc"])] && !mac.neighbours.comes("pc"))
        // The rest is all that it has: also what comes later.
        fleet.use(try #require(fleet.offering))
        try await until { room.names.count == 4 }
        #expect(script.told.last == [.useAll] && fleet.offering == nil && fleet.offers.isEmpty)
        // One that a person put away is not brought by those they press for.
        script.turn {
            $0.all = false
            $0.rows += [Row("orion"), Row("vega"), Row("lab")]
        }
        try await room.ask(mac)
        Preferences.shared.passed.insert(ScriptedNetwork.installation(of: "vega"))
        fleet.use(try #require(fleet.offering))
        try await until { room.named("lab") != nil }
        #expect(script.told.last == [.use(["orion", "lab"])] && room.named("vega") == nil)
    }

    @Test func thoseThatAPressBringsStandTogetherOnceTheyAreConnected() async throws {
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let mac = try await room.computer("Mac", ScriptedNetwork([Row("studio"), Row("pc"), Row("nas")]))
        fleet.use(try #require(fleet.offering))
        #expect(NetworkLine(fleet)?.arrival?.words == said("Connecting to \(3) computers"))
        try await until { room.names.count == 4 }
        // They are on this phone, and none of them is connected yet.
        let coming = try #require(fleet.arrival)
        #expect(fleet.computers.map { coming.has($0) } == [false, true, true, true] && !coming.has(mac))
        #expect(fleet.news == nil && NetworkLine(fleet) == .coming(coming))
        try await until { fleet.arrival == nil }
        #expect(fleet.computers.allSatisfy(\.online) && NetworkLine(fleet) == nil)
        #expect(fleet.news?.words == said("\(4) computers are on this phone now"))
    }

    @Test func oneThatDoesNotAnswerOrDoesNotComeKeepsTheOthersFromNothing() async throws {
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let script = ScriptedNetwork([Row("studio"), Row("pc", state: "away"), Row("nas")])
        _ = try await room.computer("Mac", script)
        script.failed = [["what": "use", "computer": "nas", "why": "nas is not there any more."]]
        fleet.use(try #require(fleet.offering))
        try await until { fleet.arrival == nil }
        #expect(room.names == ["Mac", "studio", "pc"] && room.named("pc")?.online == false)
        // Why one did not come stands there, and that one is what is left to add.
        #expect(fleet.news?.words.contains("nas") == true)
        #expect(fleet.offering?.rows.map(\.name) == ["nas"])
        let one = Arrival(try #require(fleet.offering).rows)
        #expect(one.words == said("Connecting to \("nas")"))
        // What is pressed meanwhile comes along, and one that does not come is not waited for.
        var both = Arrival(fleet.offers[0].rows, with: one)
        #expect(both.id != one.id && both.coming.count == 1)
        both.settle(fleet.offers[0].rows, failed: true) { _ in false }
        #expect(both.coming.isEmpty && both.failed)
    }

    @Test func whyAPressDidNothingIsSaid() async throws {
        let room = Room()
        defer { room.close() }
        let script = ScriptedNetwork([Row("studio")])
        let mac = try await room.computer("Mac", script)
        script.failed = [["what": "use", "computer": "studio", "why": "studio is not there any more."]]
        room.fleet.use(try #require(room.fleet.offering))
        try await until { room.fleet.news?.words.contains("studio") == true && room.fleet.arrival == nil }
        #expect(room.names == ["Mac"])
        script.failed = []
        script.failure = BridgeFailure.timeout
        room.fleet.news = nil
        room.fleet.connectAgain(mac)
        try await until { room.fleet.news != nil }
        #expect(room.fleet.news?.words == said("\("Mac") did not answer"))
    }

    // MARK: Taking one away

    @Test func aComputerThatIsRemovedHereTakesAlongWhatItLeadsToAndForgetsThisPhone() async throws {
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let script = ScriptedNetwork([Row("studio", yours: true), Row("pc", yours: true), Row("nas", yours: true)])
        let mac = try await room.computer("Mac", script)
        let desk = try await room.computer("Desk", ScriptedNetwork([Row("nas", yours: true)]))
        #expect(Set(fleet.behind(mac).map(\.profile.name)) == ["studio", "pc"])
        let words = fleet.parting(with: mac)
        #expect(words.contains(said("\(["studio", "pc"].inWords) are reached through it and leave this phone too.")))
        #expect(words.last == said("\("Mac") forgets this phone too."))
        #expect(!words.contains { $0.contains("nas") })
        fleet.remove(mac)
        #expect(room.names == ["nas", "Desk"] && room.named("nas")?.profile.ways.map(\.over) == [desk.id])
        try await until { script.phone == nil }
        #expect(script.told.last == [.forget])
        try await until { mac.state == .idle }
        // What it goes on saying to a phone it forgot is not heard any more.
        #expect(room.names == ["nas", "Desk"])
    }

    @Test func oneThatAnotherComputerGivesIsTakenThereTooAndNotOfferedAgain() async throws {
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let script = ScriptedNetwork([Row("studio", yours: true), Row("pc", yours: true)])
        let mac = try await room.computer("Mac", script)
        let studio = try #require(room.named("studio"))
        #expect(fleet.parting(with: studio) == [said("It stays connected with \("Mac").")])
        // The computer in between is away: it hears of that once it is there.
        script.failure = BridgeFailure.timeout
        fleet.remove(studio)
        #expect(room.names == ["Mac", "pc"] && mac.profile.phone?.leaving == ["studio"])
        try await until { script.told.last == [.leave(["studio"])] }
        script.failure = nil
        try await room.ask(mac)
        #expect(script.told.last == [.leave(["studio"])] && mac.profile.phone?.leaving == nil)
        #expect(room.names == ["Mac", "pc"] && fleet.offering == nil)
        #expect(fleet.offers.map { $0.rows.map(\.name) } == [["studio"]])
        // Its plus on the map brings it back.
        let offer = try #require(fleet.offers.first)
        fleet.use(offer, only: offer.rows.first)
        try await until { room.named("studio") != nil }
    }

    @Test func aComputerSaysOnlyWhatIsTrueOfThisPhoneOnIt() async throws {
        // Words of chats whose computer nobody knows would be those of the last one.
        ChatWriting.forget(of: UUID(), alone: true)
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let host = fleet.add(Profile(name: "Pi", endpoint: Endpoint(host: "pi.invalid", user: "test")))
        let kept = said("Its sign-in leaves this device. Its Terminals keep running on the computer.")
        // One that is only signed in to shows no phone.
        #expect(fleet.parting(with: host) == [kept])
        // One that was told shows it on, for as long as it is not told more.
        host.profile.phone = Acquaintance(called: "iPhone")
        #expect(
            fleet.parting(with: host) == [
                kept,
                said(
                    "\("Pi") is not connected now, so it goes on showing this phone until you remove it there too, in Settings › Computers and Phones."
                ),
            ])
        host.state = .online
        #expect(
            fleet.parting(with: host).last
                == said("\("Pi") goes on showing this phone: remove it there too, in Settings › Computers and Phones."))
        host.state = .idle
    }

    @Test func whatLeftWaitsThirtyDays() {
        var kept = [Departed.Entry]()
        let departed = Departed(read: { kept }, save: { kept = $0 })
        func profile(_ name: String) -> Profile {
            var made = Profile(name: name, endpoint: Endpoint(host: "", user: ""))
            made.installation = ScriptedNetwork.installation(of: name)
            return made
        }
        let now = Date.now
        let (old, new) = (profile("old"), profile("new"))
        departed.keep(old, at: now.addingTimeInterval(-31 * 86400))
        departed.keep(new, at: now.addingTimeInterval(-29 * 86400))
        #expect(departed.settle(at: now).map(\.id) == [old.id] && kept.map(\.profile.id) == [new.id])
        #expect(departed.takeBack(ScriptedNetwork.installation(of: "old")) == nil)
        #expect(departed.takeBack(ScriptedNetwork.installation(of: "new"))?.id == new.id && kept.isEmpty)
        // What cannot be read now is neither gone nor written over.
        var saved = false
        let locked = Departed(read: { throw BridgeFailure.malformed }, save: { _ in saved = true })
        locked.keep(new)
        #expect(locked.settle().isEmpty && !saved)
    }

    // MARK: Which way leads there

    @Test func oneThatIsReachedThroughAnotherStandsAsThatOneDoes() async throws {
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let mac = try await room.computer("Mac", ScriptedNetwork([Row("studio", yours: true), Row("pc", yours: true)]))
        let studio = try #require(room.named("studio"))
        try await until { studio.online }
        #expect(studio.waitsFor == nil && ComputerStand(studio).on)
        #expect(ComputerStand(studio).line(through: studio.throughName) == said("Through \("Mac")"))
        mac.missed()
        studio.missed()
        #expect(studio.waitsFor === mac && mac.silent && fleet.waiting(on: studio) == nil)
        // Where computers say in a line that they are away, one line is enough.
        room.named("pc")?.missed()
        #expect(fleet.computers.away.map(\.profile.name) == ["Mac"] && [studio].away.count == 1)
        #expect(
            fleet.waiting(on: mac) == said("Does not answer · \(2) computers are reached through it"))
        #expect(fleet.why(studio) == said("\("Mac") does not answer, and \("studio") is reached through it"))
        let stand = ComputerStand(studio)
        #expect(stand.waits && !stand.asks && !stand.unreached && stand.need == .connect && stand.matter == nil)
        #expect(stand.line(through: studio.throughName) == said("Through \("Mac")"))
        // A person let go of it: nothing is said to be the matter.
        mac.disconnect()
        #expect(fleet.waiting(on: mac) == nil && !mac.silent)
        // What the one in between needs is what the other needs.
        mac.turnAway()
        #expect(ComputerStand(studio).need == .again && ComputerStand(studio).matter == nil)
        // Under its own name it is said without it, and its dot is that of one
        // that is not connected.
        let gone = ComputerStand(mac)
        #expect(gone.matter == said("No longer knows this phone") && !gone.on && gone.dot == Ink.tertiary)
        #expect(fleet.why(studio) == said("\("Mac") no longer knows this phone"))
    }

    @Test func anotherComputerInItsPlaceIsLookedAtAndNotTriedAgain() {
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let host = fleet.add(Profile(name: "Studio", endpoint: Endpoint(host: "studio.invalid", user: "test")))
        host.state = .stopped(said("The shell ended. Open a new one to continue."))
        #expect(host.otherAt == nil && !fleet.looks(at: host))
        host.state = .stopped(
            said(
                "Another computer answers at \("studio.invalid"), or it was set up anew. If you set it up anew, remove it here and add it again."
            ))
        #expect(host.otherAt == "studio.invalid")
        let stand = ComputerStand(host)
        #expect(stand.need == .look && stand.asks)
        #expect(stand.words == said("Another computer answers at \("studio.invalid")"))
        #expect(stand.matter == stand.words && stand.short == said("Not connected"))
        fleet.connect(host)
        guard case .connection(host.id) = fleet.panel, case .stopped = host.state else {
            Issue.record("Its page is not in front, or it was tried")
            return
        }
    }

    @Test func aComputerThatAnotherOneOfThisPhoneHasAlreadyIsOne() async throws {
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let mac = try await room.computer("Mac", ScriptedNetwork([Row("studio", title: "Studio", yours: true)]))
        let studio = try #require(room.named("Studio"))
        studio.profile.selected = 4
        // Its address was written, and what answered there is this very one.
        let added = fleet.add(
            Profile(name: "New", endpoint: Endpoint(host: "studio.invalid", user: "sam", fingerprints: ["SHA256:k"])))
        added.profile.installation = ScriptedNetwork.installation(of: "studio")
        fleet.unite(added)
        #expect(room.names == ["Mac", "Studio"] && studio.profile.byItself)
        #expect(studio.profile.endpoint.host == "studio.invalid")
        #expect(studio.profile.endpoint.fingerprints == ["SHA256:k"])
        #expect(studio.profile.selected == 4 && studio.profile.ways.map(\.over) == [mac.id])
        // What was written there before belongs to it still.
        #expect(studio.profile.draftAccount == "")
        studio.disconnect()
        // Another computer than that is one more.
        let other = fleet.add(Profile(name: "Other", endpoint: Endpoint(host: "other.invalid", user: "sam")))
        other.profile.installation = ScriptedNetwork.installation(of: "other")
        fleet.unite(other)
        #expect(room.names == ["Mac", "Studio", "Other"])
    }

    // MARK: Names

    @Test func aNameThatAComputerGaveThisPhoneIsItsNameEverywhere() async throws {
        let room = Room()
        defer { room.close() }
        let model = ThisPhone.shared.model
        let (one, two) = (ScriptedNetwork(), ScriptedNetwork())
        let mac = try await room.computer("Mac", one)
        _ = try await room.computer("Desk", two)
        // One that tells two of a model apart gives no name.
        one.turn { $0.phone = model + " 2" }
        try await room.ask(mac)
        #expect(ThisPhone.shared.given == nil && ThisPhone.shared.name == model)
        one.turn { $0.phone = "Ada’s phone" }
        try await room.ask(mac)
        #expect(ThisPhone.shared.name == "Ada’s phone")
        try await until { two.phone == "Ada’s phone" }
        #expect(two.told.last == [.name("Ada’s phone")])
        // Given here, both are told, once.
        let before = (one.told.count, two.told.count)
        room.fleet.name(thisPhone: "Pocket")
        try await until { one.phone == "Pocket" && two.phone == "Pocket" }
        try await room.ask(mac)
        #expect(one.told.count == before.0 + 2 && two.told.count == before.1 + 1 && one.told.last == [])
        room.fleet.name(thisPhone: "")
        try await until { one.phone == model && two.phone == model }
        #expect(ThisPhone.shared.given == nil)
    }

    @Test func aComputerIsToldFirstThatItKnowsThisPhoneAgain() throws {
        let room = Room()
        defer { room.close() }
        let phone = ThisPhone.shared
        try phone.call("Pocket")
        var kept = Acquaintance(called: "Pocket", told: "iPhone", leaving: ["pc"], joins: true)
        #expect(
            kept.told([.use(["studio"])], by: phone, forgot: false) == [
                .join, .use(["studio"]), .name("Pocket"), .leave(["pc"]),
            ])
        // One that is to forget the phone is told that alone.
        #expect(kept.told([.forget], by: phone, forgot: false) == [.forget])
        kept.joins = nil
        #expect(kept.told([], by: phone, forgot: true) == [])
        #expect(kept.told([.join], by: phone, forgot: true) == [.join, .name("Pocket"), .leave(["pc"])])
        kept = Acquaintance(called: "Pocket", told: "Pocket")
        #expect(kept.told([], by: phone, forgot: false) == [])
    }

    @Test func aComputerThatWasAddedByItsAddressHearsThat() async throws {
        let room = Room()
        defer { room.close() }
        let script = ScriptedNetwork()
        script.phone = nil
        let host = try await room.computer("Mac", script, asked: false)
        room.fleet.join(host)
        try await room.ask(host)
        #expect(script.told == [[.join]] && host.profile.phone?.joins == nil && !host.forgot)
    }

    // MARK: Older ones

    @Test func onlyItsListOfProjectsSaysThatAMoonshipIsOlder() async throws {
        let room = Room()
        defer { room.close() }
        let script = ScriptedNetwork([Row("studio")])
        let mac = try await room.computer("Mac", script, asked: false)
        script.failure = BridgeFailure.ended
        mac.neighbours.listed(1, on: mac)
        try await until { script.told.count == 1 }
        #expect(!mac.neighbours.older && mac.neighbours.answer == nil)
        // It is asked again, and answers.
        script.failure = nil
        try await until { mac.neighbours.answer != nil }
        let asked = script.told.count
        mac.neighbours.listed(1, on: mac)
        try await Task.sleep(for: .milliseconds(60))
        #expect(script.told.count == asked, "The same number is no news")
        script.turn { $0.rows[0].yours = true }
        mac.neighbours.listed(2, on: mac)
        try await until { room.names == ["Mac", "studio"] }
        // An older one says no number at all, and is not asked: the phone keeps what it has through it.
        let before = script.told.count
        script.older = true
        mac.neighbours.listed(nil, on: mac)
        #expect(mac.neighbours.older && mac.neighbours.answer == nil && room.fleet.offers.isEmpty)
        try await Task.sleep(for: .milliseconds(60))
        #expect(script.told.count == before && room.names == ["Mac", "studio"])
        // Brought up to date, it is asked again.
        script.older = false
        mac.neighbours.listed(2, on: mac)
        try await until { mac.neighbours.answer != nil }
        #expect(!mac.neighbours.older)
    }

    @Test func aNumberThatComesThroughAnotherComputerIsLeftAlone() async throws {
        let room = Room()
        defer { room.close() }
        _ = try await room.computer("Mac", ScriptedNetwork([Row("studio", yours: true)]))
        let studio = try #require(room.named("studio"))
        try await until { studio.online }
        let script = ScriptedNetwork([Row("pc")])
        studio.bridge = Bridge(ScriptedNetwork.StillPipe())
        studio.neighbours.script = script
        for number in [41, 42, nil] as [UInt64?] { studio.neighbours.listed(number, on: studio) }
        try await Task.sleep(for: .milliseconds(60))
        #expect(script.told.isEmpty && !studio.neighbours.older && room.fleet.offers.isEmpty)
        await #expect(throws: BridgeFailure.disconnected) { try await studio.neighbours.tell(on: studio) }
        #expect(script.told.isEmpty)
        // Reached by itself it is asked, whatever number it has then.
        studio.missed()
        studio.state = .online
        studio.neighbours.listed(42, on: studio)
        try await until { studio.neighbours.answer != nil }
        #expect(script.told.count == 1 && room.fleet.offers.map { $0.rows.map(\.name) } == [["pc"]])
    }

    // MARK: What an agent asks

    @Test func whatAnAgentAsksForIsSaidInWholeSentences() throws {
        func asked(_ asks: ScriptedNetwork.Ask) throws -> AskedChange {
            let script = ScriptedNetwork([], asks: [asks])
            return AskedChange(host: UUID(), ask: try #require(try script.answer().asks.first))
        }
        #expect(
            try asked(.init(adds: ["studio"])).sentences == [said("Connect this phone with \("studio")")])
        #expect(
            try asked(.init(adds: ["studio", "mac-mini", "pc"])).sentences
                == [said("Connect this phone with \("studio, mac-mini") and \("pc")")])
        #expect(
            try asked(.init(adds: ["studio", "pc"], all: true)).sentences
                == [said("Connect this phone with all computers: \(["studio", "pc"].inWords)")])
        #expect(try asked(.init(all: true)).sentences == [said("Connect this phone with all computers")])
        // It is about both, and about another phone: two sentences, by its name.
        #expect(
            try asked(.init(other: "Pixel 10", adds: ["studio"], leaves: ["pc", "nas"])).sentences == [
                said("Connect \("Pixel 10") with \("studio")"),
                said("Disconnect \("Pixel 10") from \("pc") and \("nas")"),
            ])
        #expect(try asked(.init(leaves: ["pc"])).sentences == [said("Disconnect this phone from \("pc")")])
        #expect(try asked(.init(by: "", all: true)).agent == said("An agent"))
    }

    @Test func anAnswerGoesToTheComputerThatAskedAndTheQuestionGoesAtOnce() async throws {
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let script = ScriptedNetwork(
            [Row("studio"), Row("pc")], asks: [.init(adds: ["studio"]), .init(id: 8, adds: ["pc"])])
        script.takes = .milliseconds(60)
        let mac = try await room.computer("Mac", script)
        #expect(fleet.asked.map(\.ask.id) == [7, 8] && NetworkLine(fleet) == fleet.asked.first.map { .asks($0) })
        fleet.look(at: fleet.asked[0])
        guard case .asked(let shown) = fleet.panel, shown.ask.id == 7, shown.host == mac.id else {
            Issue.record("The question is not in front")
            return
        }
        #expect(fleet.seen == [shown])
        fleet.answer(shown, yes: true)
        try await until { mac.neighbours.answers(7) }
        // The computer has not taken it yet, and nobody is asked a second time.
        #expect(fleet.asked.map(\.ask.id) == [8])
        try await until { room.named("studio") != nil }
        fleet.answer(try #require(fleet.asked.first), yes: false)
        try await until { fleet.asked.isEmpty && !mac.neighbours.answers(8) }
        #expect(script.told.suffix(2) == [[.answer(7, yes: true)], [.answer(8, yes: false)]])
        #expect(room.named("pc") == nil)
        // One that is away asks nothing.
        script.turn { $0.asks = [.init(id: 9, all: true)] }
        try await room.ask(mac)
        #expect(fleet.asked.count == 1)
        mac.state = .suspended
        #expect(fleet.asked.isEmpty)
    }

    @Test func aPressCountsOnlyOnceItsAnswerHasStoodStill() {
        let settled = Settled()
        let start = ContinuousClock.now
        func after(_ milliseconds: Int) -> ContinuousClock.Instant { start + .milliseconds(milliseconds) }
        let place = CGRect(x: 0, y: 500, width: 160, height: 44)
        settled.stands(at: place, after(0))
        #expect(!settled.counts(after(1000)), "Its page still comes")
        settled.rests(true, after(1000))
        #expect(!settled.counts(after(1340)) && settled.counts(after(1350)))
        // It moves, as the page grows: from there on anew.
        settled.stands(at: place.offsetBy(dx: 0, dy: -60), after(2000))
        #expect(!settled.counts(after(2100)))
        settled.stands(at: place.offsetBy(dx: 0, dy: -60), after(2200))
        #expect(settled.counts(after(2350)))
        settled.rests(false, after(3000))
        #expect(!settled.counts(after(4000)))
    }

    // MARK: The map

    @Test func theMapShowsThoseOnThisPhoneAndThenThoseThatCouldBe() async throws {
        let room = Room()
        defer { room.close() }
        let fleet = room.fleet
        let script = ScriptedNetwork([
            Row("studio", yours: true), Row("pc", state: "away", yours: true), Row("nas"), Row("lab", reached: false),
        ])
        let mac = try await room.computer("Mac", script)
        try await until { room.named("studio")?.online == true && room.named("pc")?.state == .suspended }
        #expect(fleet.mapped.map(\.name) == ["Mac", "studio", "pc", "nas"])
        #expect(fleet.mapped.map(\.stand) == [.connected, .connected, .away, .offered])
        let words = ["Connected", "Connected", "Not connected", "Add"].map { said(.init($0)) }
        #expect(fleet.mapped.map(\.words) == words)
        #expect(fleet.mapped.map(\.acts) == [true, true, true, true])
        // Nobody changes place while it is looked at, whatever becomes of one.
        var places = MapPlaces()
        places.keep(fleet.mapped)
        let order = places.order(fleet.mapped).map(\.id)
        script.rows.append(Row("orion"))
        fleet.use(try #require(fleet.offers.first), only: fleet.offers.first?.rows.first)
        try await until { room.named("nas") != nil }
        #expect(places.order(fleet.mapped).map(\.name) == ["Mac", "studio", "pc", "nas", "orion"])
        #expect(Array(places.order(fleet.mapped).map(\.id).prefix(4)) == order)
        // While the computer that has it is away one cannot be added.
        mac.state = .suspended
        let pale = try #require(fleet.mapped.last)
        #expect(pale.name == "orion" && !pale.acts && pale.words == said("Not connected"))
    }

    @Test func aComputerThatIsSavedTwiceStandsTwice() async throws {
        let room = Room()
        defer { room.close() }
        for _ in 0..<2 { _ = try await room.computer("Mac", ScriptedNetwork()) }
        let ids = room.fleet.mapped.map(\.id)
        #expect(ids.count == 2 && Set(ids).count == 2)
    }

    // MARK: Screens

    @Test func onlyAMacIsAskedForItsScreens() async throws {
        let room = Room()
        defer { room.close() }
        let script = ScriptedNetwork([Row("mini", system: "macOS", yours: true), Row("pc", yours: true)])
        let mac = try await room.computer("Mac", script)
        let (mini, pc) = (try #require(room.named("mini")), try #require(room.named("pc")))
        #expect(mac.hasScreens && !mac.hidesScreens)
        // Of one that is reached through another they do not come this way.
        #expect(mini.hasScreens && mini.hidesScreens && !pc.hasScreens && !pc.hidesScreens)
        let new = room.fleet.add(Profile(name: "New", endpoint: Endpoint(host: "new.invalid", user: "test")))
        #expect(new.hasScreens && !new.hidesScreens, "It has not said yet what it runs")
    }
}
