import Foundation
import MoonshipBridge
import Testing

@testable import Moonship
@testable import MoonshipLink

/// The road to a computer (ADR-0087), as the app keeps and uses it.
@MainActor @Suite(.serialized) struct RoadTests {
    private static let key = String(repeating: "5d", count: 32)
    private static let device = Data(repeating: 7, count: 16)

    private func link(_ at: [String] = ["192.0.2.7:47762"]) throws -> RoadWay {
        try #require(RoadWay(id: Self.key, at: at, names: ["studio.local:47762"]))
    }

    /// Signed in to over SSH, and it said where the road finds it.
    private func computer(_ link: RoadWay?) -> Computer {
        var profile = Profile(
            name: "Studio", endpoint: .init(host: "studio.invalid", user: "test", fingerprints: ["SHA256:pinned"]),
            installation: Self.device)
        profile.link = link
        return Computer(profile)
    }

    @Test func aComputerThatKnowsThisPhoneIsReachedByTheRoad() throws {
        let host = computer(nil)
        #expect(host.profile.activeDirect == nil && host.pairedDestinations.isEmpty)
        host.profile.link = try link()
        host.profile.alternate = "100.64.0.12"
        let access = try #require(host.profile.activeDirect)
        #expect(access.mode == .automatic && access.device == Self.device && access.user == "test")
        // Every address that this phone knows it by may lead there, too.
        let road = try #require(access.ticket.road)
        #expect(road.at == ["192.0.2.7:47762", "100.64.0.12:47762"])
        #expect(road.names == ["studio.local:47762", "studio.invalid:47762"])
        // Moonship Direct never let it in: there is nothing to try but that.
        #expect(host.pairedDestinations.map(\.byRoad) == [true] && !access.ticket.direct)
        // A new address of it is no other access.
        var moved = host.profile
        moved.link = try link(["198.51.100.4:47762"])
        #expect(moved.activeDirect == access)
    }

    @Test func theRoadGoesBeforeTheAddressesOfMoonshipDirect() throws {
        let host = computer(try link())
        host.profile.direct = try DirectAccess.sample("paired", for: host)
        #expect(host.pairedDestinations.map(\.byRoad) == [true, false])
        #expect(DirectStand(host.profile) == .on)
        // The time that Moonship Direct let it in for is over; the road stays.
        host.profile.direct = try DirectAccess.sample("expired", for: host)
        #expect(host.pairedDestinations.map(\.byRoad) == [true] && !host.profile.lapsed)
        #expect(DirectStand(host.profile) == .on)
        host.profile.link = nil
        #expect(host.pairedDestinations.isEmpty && host.profile.lapsed && DirectStand(host.profile) == .expired)
    }

    @Test func whoeverWantsSSHAloneGoesByNoRoad() throws {
        let host = computer(try link())
        host.profile.overSSH = true
        #expect(host.profile.connects == .ssh && host.profile.activeDirect == nil)
        #expect(DirectStand(host.profile) == .off)
        host.profile.overSSH = nil
        #expect(host.profile.connects == .automatic && host.profile.activeDirect != nil)
        // What a pairing says goes before it.
        host.profile.direct = try DirectAccess.sample("ssh", for: host)
        #expect(host.profile.connects == .ssh && host.profile.activeDirect == nil)
        // Nor does one that is reached over a jump host or a proxy.
        host.profile.direct = nil
        host.profile.route = .jump(UUID())
        #expect(host.profile.activeDirect == nil)
    }

    @Test func aProfileOfAnOlderAppIsReadAndOneOfThisAppKeepsTheRoad() throws {
        let host = computer(try link())
        let kept = try JSONEncoder().encode(host.profile)
        #expect(try JSONDecoder().decode(Profile.self, from: kept).link == host.profile.link)
        var older = try #require(JSONSerialization.jsonObject(with: kept) as? [String: Any])
        older["link"] = nil
        let read = try JSONDecoder().decode(Profile.self, from: JSONSerialization.data(withJSONObject: older))
        #expect(read.link == nil && read.overSSH == nil && read.endpoint == host.profile.endpoint)
    }

    @Test func aComputerSaysWhereItIsFoundAndIsFoundThereFromThenOn() async throws {
        let fleet = Fleet()
        (fleet.started, fleet.locked) = (true, false)
        defer { fleet.shutdown() }
        func computer(_ name: String) async throws -> (Computer, ScriptedNetwork) {
            var profile = Profile(name: name, endpoint: .init(host: name + ".invalid", user: "test"))
            profile.installation = ScriptedNetwork.installation(of: name)
            let host = fleet.add(profile)
            let script = ScriptedNetwork()
            (script.name, script.link) = (name, try link())
            host.bridge = Bridge(ScriptedNetwork.StillPipe())
            host.neighbours.script = script
            host.state = .online
            return (host, script)
        }
        let (kept, script) = try await computer("orbit")
        try Vault.save(Credential.password("made up"), kept.profile.key)
        defer { try? Vault.delete(kept.profile.key) }
        _ = try await kept.neighbours.tell(on: kept)
        #expect(kept.profile.link == script.link)
        // It is somewhere else, and says so.
        script.link = try link(["198.51.100.4:47762"])
        _ = try await kept.neighbours.tell(on: kept)
        #expect(kept.profile.link?.at == ["198.51.100.4:47762"])
        // An answer that names none takes nothing back.
        script.link = nil
        _ = try await kept.neighbours.tell(on: kept)
        #expect(kept.profile.link?.at == ["198.51.100.4:47762"])
        // Whoever signs in anew each time is not let in without that.
        let (asked, _) = try await computer("notes")
        _ = try await asked.neighbours.tell(on: asked)
        #expect(asked.profile.link == nil)
    }

    @Test func anotherAddressMayBeAnotherComputer() throws {
        let host = computer(try link())
        try Vault.save(Credential.password("made up"), host.profile.key)
        defer { try? Vault.delete(host.profile.key) }
        host.disconnect()
        var draft = host.profile
        draft.name = "Atelier"
        try host.take(draft)
        #expect(host.profile.link != nil)
        draft.endpoint.host = "other.invalid"
        try host.take(draft)
        host.disconnect()
        #expect(host.profile.link == nil)
    }

    // MARK: The library

    @Test func aKeyIsMadeOnceAndSaysWhoThisPhoneIs() throws {
        let key = PhoneRoad.key()
        let id = try #require(PhoneRoad.id(of: key))
        #expect(key.count == 32 && RoadWay.isKey(id) && PhoneRoad.id(of: key) == id)
        #expect(PhoneRoad.key() != key && PhoneRoad.id(of: Data([1])) == nil)
        #expect(try ThisPhone.shared.linkKey() == ThisPhone.shared.linkKey())
        #expect(try ThisPhone.shared.told().link == PhoneRoad.id(of: ThisPhone.shared.linkKey()))
    }

    @Test func aComputerThatIsNotThereIsSilentAndNobodyWaitsLonger() async throws {
        let road = PhoneRoad()
        // Nothing was begun: there is no way to anywhere.
        await #expect(throws: LinkFailure.unavailable) { try await self.dial(road, at: [], within: .seconds(1)) }
        road.begin(PhoneRoad.key())
        defer { Roads.go(by: PhoneRoad.shared) }
        await #expect(throws: LinkFailure.unavailable) { try await self.dial(road, at: [], within: .seconds(1)) }
        let before = ContinuousClock.now
        await #expect(throws: LinkFailure.timeout) {
            try await self.dial(road, at: ["127.0.0.1:9"], within: .milliseconds(700))
        }
        #expect(before.duration(to: .now) < .seconds(5))
        // After the app was away the next one is asked for with an endpoint
        // that begins anew.
        road.changed(wasAway: true)
        for _ in 0..<2 {
            await #expect(throws: LinkFailure.timeout) {
                try await self.dial(road, at: ["127.0.0.1:9"], within: .milliseconds(300))
            }
        }
        // Whoever lets go of it does not wait.
        let task = Task { try await self.dial(road, at: ["127.0.0.1:9"], within: .seconds(30)) }
        try await Task.sleep(for: .milliseconds(200))
        let left = ContinuousClock.now
        task.cancel()
        await #expect(throws: CancellationError.self) { try await task.value }
        #expect(left.duration(to: .now) < .seconds(2))
    }

    private nonisolated func dial(_ road: PhoneRoad, at places: [String], within: Duration) async throws {
        let way = try #require(RoadWay(id: PhoneRoad.id(of: PhoneRoad.key()) ?? "", at: places))
        let stream = try await road.open(
            way, channel: .latency, opening: Data(), packed: false, within: within, answers: .seconds(1))
        stream.end()
    }

    // MARK: The race

    @Test func whichOfTheWaysTellsWhyNoneCameThrough() async throws {
        struct Why: Error, Equatable { let who: String }
        func fails(_ who: String) -> Race<Int>.Way { { throw Why(who: who) } }
        let ways = [fails("road"), fails("login")]
        await #expect(throws: Why(who: "road")) {
            _ = try await Race<Int>(headStart: .seconds(1), discard: { _ in }).run(ways)
        }
        await #expect(throws: Why(who: "login")) {
            _ = try await Race<Int>(headStart: .seconds(1), discard: { _ in }).run(ways, telling: 1)
        }
    }
}
