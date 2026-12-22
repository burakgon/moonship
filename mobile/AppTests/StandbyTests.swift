import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

@MainActor struct StandbyTests {
    @Test func onlyTheSameVerifiedComputerCanProvideTheOtherAddress() throws {
        let active = Endpoint(host: "primary.invalid", port: 2200, user: "dev", fingerprints: ["a"])
        var profile = Profile(name: "Session", endpoint: active)
        #expect(!profile.usesStandby)
        #expect(Standby.routes(profile: profile, active: active).isEmpty)
        profile.installation = Data(repeating: 2, count: 16)
        profile.keeper = Data(repeating: 3, count: 12)
        #expect(Standby.routes(profile: profile, active: active) == [active])
        profile.alternate = "alternate.invalid"
        let choices = Standby.routes(profile: profile, active: active)
        let alt = try #require(choices.first)
        #expect(choices == [alt, active])
        #expect(alt.host == profile.alternate && alt.user == active.user && alt.fingerprints == active.fingerprints)
        #expect(Standby.routes(profile: profile, active: alt) == [active, alt])
        var other = active
        other.user = "other"
        #expect(Standby.routes(profile: profile, active: other).isEmpty)
        other = active
        other.fingerprints = []
        profile.endpoint = other
        #expect(Standby.routes(profile: profile, active: other).isEmpty)
        profile.endpoint = active
        profile.standby = true
        profile.route = .jump(UUID())
        #expect(!profile.usesStandby && Standby.routes(profile: profile, active: active).isEmpty)
        profile.route = nil
        profile.mode = .shell
        #expect(!profile.usesStandby && Standby.routes(profile: profile, active: active).isEmpty)
    }
    @Test func delayedRetryIsLimitedToLostTransports() {
        let origin = ContinuousClock.now
        for error in [
            BridgeFailure.authentication, .changedKeeper, .changedDevice, .hostKey("B"), .incompatible,
            .malformed, .remote("closed"), .ended, .overflow,
        ] {
            var retry = StandbyRetry()
            retry.failed(BridgeFailure.timeout, at: origin)
            retry.failed(error, at: origin)
            #expect(!retry.due(at: origin + .seconds(3600)))
        }
        var retry = StandbyRetry()
        #expect(!retry.due(at: origin))
        for seconds in [4, 8, 16, 32, 64, 120, 120] {
            retry.failed(BridgeFailure.disconnected, at: origin)
            let due = origin + .seconds(seconds)
            #expect(!retry.due(at: due - .milliseconds(1)))
            #expect(retry.due(at: due))
        }
    }

    @Test func switchingTheOptionKeepsThePrimaryAndSurvivesReload() throws {
        let host = Computer(Profile(name: "Workspace", endpoint: .init(host: "test.invalid", user: "dev")))
        let id = host.connectionID
        host.state = .online
        host.selected = 7
        var changes = 0
        host.changed = { changes += 1 }
        host.setStandby(true)
        host.setStandby(true)
        #expect(changes == 1 && host.connectionID == id && host.profile.usesStandby)
        let json = try JSONEncoder().encode(host.profile)
        let loaded = try JSONDecoder().decode(Profile.self, from: json)
        #expect(loaded.usesStandby)
        host.setStandby(false)
        #expect(host.selected == 7 && host.online && host.connectionID == id && changes == 2)
        #expect(host.standby.status == .idle && host.profile.standby == nil)
    }

    /// The page that says how the second connection stands keeps it as a
    /// Terminal in sight does: resting there, it could never read "Ready".
    @Test func theSecondConnectionIsKeptWhileItsPageIsRead() {
        let host = Computer(Profile(name: "Workspace", endpoint: .init(host: "test.invalid", user: "dev")))
        host.state = .online
        host.measuring = 1
        #expect(!host.wantsStandby, "Only where the person asked for one")
        host.setStandby(true)
        #expect(host.wantsStandby)
        // One page comes before the one under it goes.
        host.measuring += 1
        host.measuring -= 1
        #expect(host.wantsStandby)
        host.measuring -= 1
        #expect(!host.wantsStandby, "No Terminal is in sight either")
        host.measuring = 1
        host.state = .suspended
        #expect(!host.wantsStandby)
    }
}
