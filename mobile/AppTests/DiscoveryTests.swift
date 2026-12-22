import Foundation
import MoonshipBridge
import MoonshipLink
import Testing

@testable import Moonship

@MainActor struct DiscoveryTests {
    @Test func connectionFieldsExplainTheFirstMissingValueAndKeepInvalidPortsInvalid() {
        var form = Profile(name: "", endpoint: .init(host: "", user: ""))
        #expect(form.saveIssue == .address)
        form.endpoint.host = "mac.local"
        #expect(form.saveIssue == .account)
        form.endpoint.user = "u"
        #expect(form.canSave)
        for text in ["", " 22", "22.0", "22abc", "-1", "0", "65536", "99999999999999999999999"] {
            #expect(form.edited(port: text).saveIssue == .port)
            #expect(!form.edited(port: text).canSave)
        }
        #expect(form.edited(port: "65535").canSave)
        form.endpoint.host = "https://mac.local"
        #expect(form.saveIssue == .malformedAddress)
        form.endpoint.host = "[fd00::3]"
        form.endpoint.user = "u@email"
        #expect(form.saveIssue == .malformedAccount)
        form.endpoint.user = " u "
        form.endpoint.host = "  mac.local\n"
        form.alternate = " second.local "
        let valid = form.edited(port: "2222")
        #expect(valid.canSave && valid.endpoint.port == 2222)
        #expect(valid.endpoint.user == "u" && valid.endpoint.host == "mac.local")
        #expect(valid.routes.map(\.host) == ["mac.local", "second.local"])
        #expect(form.endpoint.user == " u " && form.endpoint.port == 22)
    }

    @Test func deletingAProxyPortCannotSaveThePreviousValue() {
        var form = Profile(name: "Mac", endpoint: .init(host: "studio.local", user: "dev"))
        for text in ["", "0", "-1", "1e2", "+12", "321654"] {
            form.route = .proxy(NetworkProxy(host: "proxy.local", port: Profile.connectionPort(text)))
            #expect(form.edited(port: "22").saveIssue == .proxy)
        }
        form.route = .proxy(NetworkProxy(host: " proxy.local ", port: Profile.connectionPort("443")))
        #expect(form.edited(port: "22").canSave)
    }

    @Test func aProxyIsThereAgainAfterAnotherWayWasLookedAt() {
        let written = NetworkProxy(kind: .http, host: "proxy.local", port: 3128, username: "u")
        let jump = UUID()
        var aside: NetworkProxy?
        func choose(_ way: Int, after route: ConnectionRoute?, by host: UUID?) -> ConnectionRoute? {
            RouteEditor.route(way, after: route, by: host, proxy: &aside)
        }
        #expect(choose(1, after: nil, by: jump) == .proxy(NetworkProxy()))
        #expect(choose(2, after: .proxy(written), by: jump) == .jump(jump))
        #expect(choose(0, after: .jump(jump), by: jump) == nil)
        #expect(choose(1, after: nil, by: jump) == .proxy(written))
        // No computer to go through is no way.
        #expect(choose(2, after: .proxy(written), by: nil) == nil)
    }

    @Test func aVideoCanSurviveTransportChangesButNeverAnIdentityChange() {
        for state in [ConnectionState.online, .suspended, .dialing] {
            #expect(VideoRoutes.allowed(in: state, sameSession: false))
        }
        #expect(VideoRoutes.allowed(in: .idle, sameSession: true))
        #expect(!VideoRoutes.allowed(in: .idle, sameSession: false))
        for state in [ConnectionState.replaced, .verify("other"), .login, .stopped("ended")] {
            #expect(!VideoRoutes.allowed(in: state, sameSession: true))
            #expect(!VideoRoutes.allowed(in: state, sameSession: false))
        }
    }

    @Test func anOutageCannotConsumeTheNextPicturesRetryBudget() {
        let now = ContinuousClock.now
        for conserving in [false, true] {
            var recovery = VideoRecovery()
            func next(_ age: Int, duration: Duration? = nil, answered: Bool = false, temporary: Bool = true)
                -> Duration?
            {
                recovery.delay(
                    temporary: temporary, displayed: duration, hasImage: true, answered: answered,
                    alternate: false, conserving: conserving, now: now + .seconds(age))
            }
            let limit = conserving ? 30 : 120
            #expect(next(0, duration: .seconds(5), answered: true) == .zero)
            #expect(next(4) != nil)
            #expect(next(8) != nil)
            #expect(next(limit - 1) != nil)
            #expect(next(limit) == nil)
            for i in 1...12 {
                #expect(next(limit + i, duration: .milliseconds(400), answered: true) == .zero)
            }
            #expect(next(limit + 13, temporary: false) == nil)
            #expect(next(limit + 13, answered: true) != nil)
            #expect(next(limit + 14, answered: true) != nil)
            #expect(next(limit + 15, answered: true) == nil)
        }
    }

    @Test func aStillDisplayCannotRetainTheLastReportedFrameRate() {
        let start = ContinuousClock.now
        var samples = PlaybackMeter(start: start)
        for _ in 0..<60 { samples.presented() }
        #expect(samples.sample(at: start + .milliseconds(10)) == nil)
        #expect(samples.sample(at: start + .seconds(1)) == 60)
        #expect(samples.sample(at: start + .seconds(2)) == 0)
        for _ in 0..<45 { samples.presented() }
        #expect(samples.sample(at: start + .milliseconds(3500)) == 30)
    }

    @Test func optionalDirectoryHasOnlyOnlineComputerAddresses() async throws {
        let data = Data(
            #"{"BackendState":"Running","Self":{"Online":true,"HostName":"Studio","OS":"macOS","TailscaleIPs":["100.96.0.4"],"DNSName":"studio.example.ts.net."},"Peer":{"1":{"Online":true,"HostName":"Atlas","DNSName":"atlas.example.ts.net.","OS":"linux","TailscaleIPs":["fd7a:115c:a1e0::5","100.96.1.7"],"sshHostKeys":["demo"]},"2":{"Online":false,"HostName":"Offline","TailscaleIPs":["100.96.1.9"]},"3":{"Online":true,"HostName":"Pocket","OS":"iOS","TailscaleIPs":["100.96.1.6"]},"4":{"Online":true,"HostName":"Orion","OS":"macOS","TailscaleIPs":["100.96.1.8"]},"5":{"Online":true,"HostName":"Not on tailnet","TailscaleIPs":["127.0.0.1"]},"6":{"Online":true,"Expired":true,"TailscaleIPs":["100.96.4.5"]}}}"#
                .utf8)
        let rows = try await ComputerDirectory.parse(data)
        #expect(rows.map(\.name) == ["Studio", "Atlas", "Orion"])
        let row = try #require(rows.first(where: { $0.name == "Atlas" }))
        #expect(row.address == "100.96.1.7")
        #expect(CommandSearch("linux atlas 1.7").matches(row))
        #expect(CommandSearch("example.ts.net atlas").matches(row))
        #expect(!CommandSearch("orion 1.7").matches(row))
        #expect(!CommandSearch("demo").matches(row))
        #expect(row.matches("100.96.1.7"))
        #expect(row.matches("Atlas.EXAMPLE.ts.net."))
        #expect(!row.matches("atlas"))
        #expect(!row.matches("100.96.1.71"))
        #expect(row.publishedSSH && !row.source)
        #expect(rows.allSatisfy { $0.valid })
        let json = String(decoding: try JSONEncoder().encode(rows), as: UTF8.self)
        #expect(!json.contains("demo") && !json.contains("sshHostKeys"))
    }

    @Test func peersAreHintsIndependentOfMalformedRowsAndExternalExitNodes() throws {
        let data = Data(
            #"""
            {"BackendState":"Running","Peer":{
              "bad":{"Online":true,"HostName":88,"TailscaleIPs":["100.81.1.5"]},
              "gone":null,
              "share":{"Online":true,"ShareeNode":true,"TailscaleIPs":["100.81.1.6"]},
              "exit":{"Online":true,"ExitNodeOption":true,"Location":{},"TailscaleIPs":["100.81.1.7"]},
              "vpn":{"Online":true,"DNSName":"provider.mullvad.ts.net.","TailscaleIPs":["100.81.1.8"]},
              "v6":{"Online":true,"HostName":"Build","OS":"Linux","TailscaleIPs":["fd7a:115c:a1e0::8"]},
              "user":{"Online":true,"HostName":"My Mac","ExitNodeOption":true,"TailscaleIPs":["100.81.1.9"]}
            }}
            """#.utf8)
        let rows = try TailComputer.online(in: data)
        #expect(rows.map(\.name) == ["Build", "My Mac"])
        #expect(rows.first?.matches("[fd7a:115c:a1e0::8]") == true)
    }

    @Test func aKnownSSHKeyAloneDoesNotAllowBackgroundInventory() async throws {
        var profile = Profile(name: "Local", endpoint: .init(host: "lab.invalid", user: "operator"))
        profile.endpoint.fingerprints = ["SHA256:local"]
        let host = Computer(profile)
        #expect(!host.canInspectServices && host.pairedDestinations.isEmpty)
        await #expect(throws: LinkFailure.untrusted) { try await ComputerDirectory.online(through: host) }
        do {
            _ = try await AppInventory.servers(host)
            Issue.record("An unpaired offline server must not produce results")
        } catch { #expect(host.state == .idle) }
    }

    @Test func dataAndAddressesAreCheckedBeforeUse() throws {
        for address in [
            "0.0.0.0", "127.0.0.1", "100.63.255.255", "100.128.0.1", "fd7a:115c:a1e1::1",
            "fd7a:115c:a1e0::2%en0", "fe80::1", "1.2.3.4", "100.96.7.3/path", "",
        ] {
            #expect(!TailComputer.isTailAddress(address))
        }
        for address in ["100.64.0.0", "100.127.255.255", "fd7a:115c:a1e0::2"] {
            #expect(TailComputer.isTailAddress(address))
        }
        #expect(throws: LinkFailure.unavailable) {
            try TailComputer.online(in: Data(#"{"BackendState":"Stopped","Peer":{}}"#.utf8))
        }
        #expect(throws: LinkFailure.invalid) { try TailComputer.online(in: Data("{}".utf8)) }
        #expect(throws: LinkFailure.overflow) { try TailComputer.online(in: Data(count: (4 << 20) + 1)) }
        let data = Data(
            #"{"Peer":{"x":{"Online":true,"TailscaleIPs":["100.72.0.9"],"HostName":"dev\u202eA","DNSName":"127.0.0.1/evil"}}}"#
                .utf8)
        let row = try #require(TailComputer.online(in: data).first)
        #expect(row.name == row.address && row.dns == nil)
    }

    @Test func listenersAreBoundedAndOnlyExposeLoopbackDevelopmentTools() throws {
        let sample = """
            p1
            cnode
            tIPv6
            n*:3050
            tIPv4
            n127.0.0.1:3050
            n127.0.0.1:80
            n127.0.0.1:65536
            n192.168.1.1:4040
            n127.0.0.1:3050->127.0.0.1:4545
            p2
            cPython3.14
            tIPv6
            n[::1]:8080
            p3
            cUnknown
            tIPv4
            n*:6335
            p4
            n*:3000
            p5
            cvite
            tIPv4
            n0.0.0.0:1200
            """
        let listeners = try DevelopmentServer.localListeners(in: Data(sample.utf8))
        #expect(listeners.map(\.endpoint) == ["localhost:1200", "localhost:3050", "[::1]:8080"])
        #expect(listeners.map(\.runtime) == ["Vite", "Node.js", "Python"])
        #expect(listeners.allSatisfy { $0.valid })
        #expect(
            listeners.filter { CommandSearch("studio python 8080").matches($0, on: "Stúdio") }.map(\.port) == [8080])
        #expect(listeners.filter { CommandSearch("node 3050").matches($0, on: "Lab") }.map(\.port) == [3050])
        #expect(!listeners.contains { CommandSearch("python 1200").matches($0, on: "Lab") })
        #expect(!listeners.contains { CommandSearch("studio").matches($0, on: "Lab") })
        for item in listeners {
            let site = try Site("http://" + item.endpoint)
            #expect(site.loopback && site.ipv6 == item.ipv6 && site.port == Int(item.port))
            #expect(try site.via(8790).absoluteString == "http://127.0.0.1:8790")
        }
        let json = String(decoding: try JSONEncoder().encode(listeners), as: UTF8.self)
        #expect(!json.contains("127.0.0.1") && !json.contains("Unknown") && !json.contains("192.168.1.1"))
        let many = "p1\ncnode\ntIPv4\n" + (1024...1300).reversed().map { "n*:\($0)\n" }.joined()
        let capped = try DevelopmentServer.localListeners(in: Data(many.utf8))
        #expect(capped.count == 128)
        #expect(capped.first?.port == 1024)
        #expect(throws: LinkFailure.overflow) { try DevelopmentServer.localListeners(in: Data(count: (256 << 10) + 1)) }
    }

    @Test func onlyATransportLossCanKeepAnIndependentPreviewAlive() {
        for error in [BridgeFailure.disconnected, .ended, .timeout] {
            #expect(DirectConnection.interrupted(error))
        }
        for error in [BridgeFailure.changedDevice, .changedKeeper, .authentication, .malformed, .hostKey("changed")] {
            #expect(!DirectConnection.interrupted(error))
        }
        #expect(DirectConnection.interrupted(LinkFailure.disconnected))
        for error in [LinkFailure.rejected, .untrusted, .changedKeeper, .changedHost, .expired, .invalid] {
            #expect(!DirectConnection.interrupted(error))
        }
        #expect(!DirectConnection.interrupted(CancellationError()))
    }

    @Test func aFasterBackupNeverShortensTheOnlyAvailableRoute() {
        for mode in [DirectAccess.Mode.direct, .automatic] {
            #expect(DirectConnection.handshakeBudget(for: mode, rtt: 1, hasLogin: false, ready: false) == .seconds(3))
        }
        #expect(DirectConnection.handshakeBudget(for: .direct, rtt: 1, hasLogin: true, ready: true) == .seconds(3))
        #expect(
            DirectConnection.handshakeBudget(for: .automatic, rtt: 6, hasLogin: true, ready: true) == .milliseconds(190)
        )
        #expect(
            DirectConnection.handshakeBudget(for: .automatic, rtt: 6, hasLogin: true, ready: false)
                == .milliseconds(510))
        #expect(
            DirectConnection.handshakeBudget(for: .automatic, rtt: 230, hasLogin: true, ready: true)
                == .milliseconds(780))
        #expect(
            DirectConnection.handshakeBudget(for: .automatic, rtt: .infinity, hasLogin: true, ready: true)
                == .milliseconds(345))
    }

    @Test func anAlternativeNetworkHasItsOwnTimeToConnect() {
        let floor = DirectConnection.handshakeBudget(
            for: .automatic, rtt: 3, hasLogin: true, ready: true, switchingAddress: true)
        #expect(floor == .milliseconds(510))
        #expect(
            DirectConnection.handshakeBudget(
                for: .automatic, rtt: 300, hasLogin: true, ready: true, switchingAddress: true) == .milliseconds(990))
    }

    private var primary: Endpoint { Endpoint(host: "mac.local", user: "me") }

    @Test func temporaryFallbackBacksOffAndDoesNotRedialOnRepeatedPathEvents() {
        let start = ContinuousClock.now
        var retry = DirectRetry()
        func attempt(at date: ContinuousClock.Instant, conserving: Bool) -> Bool {
            !retry.begin([primary], at: date, conserving: conserving).isEmpty
        }
        #expect(attempt(at: start, conserving: false))
        retry.pathChanged(at: start + .seconds(1))
        #expect(!attempt(at: start + .seconds(2), conserving: false))
        #expect(attempt(at: start + .seconds(4), conserving: false))
        #expect(!attempt(at: start + .seconds(10), conserving: false))
        retry.pathChanged(at: start + .seconds(10))
        #expect(attempt(at: start + .seconds(10), conserving: true))
        #expect(!attempt(at: start + .seconds(21), conserving: true))
        #expect(attempt(at: start + .seconds(22), conserving: true))
        retry.deferRetry(until: start + .seconds(70))
        #expect(!attempt(at: start + .seconds(60), conserving: true))
    }

    @Test func aBriefLossDoesNotSpendTheRestOfTheSessionInBackoff() {
        let start = ContinuousClock.now
        var retry = DirectRetry()
        func attempt(at date: ContinuousClock.Instant, conserving: Bool) -> Bool {
            !retry.begin([primary], at: date, conserving: conserving).isEmpty
        }
        retry.lost(on: primary.host, after: .seconds(2), at: start, conserving: false)
        #expect(!attempt(at: start + .seconds(2), conserving: false))
        #expect(attempt(at: start + .seconds(3), conserving: false))
        retry.lost(on: primary.host, after: .seconds(1), at: start + .seconds(5), conserving: false)
        #expect(!attempt(at: start + .seconds(15), conserving: false))
        #expect(attempt(at: start + .seconds(20), conserving: false))
        retry.lost(on: primary.host, after: .seconds(90), at: start + .seconds(111), conserving: false)
        #expect(attempt(at: start + .seconds(112), conserving: false))
        retry.lost(on: primary.host, after: .seconds(1), at: start + .seconds(114), conserving: true)
        #expect(!attempt(at: start + .seconds(120), conserving: true))
        #expect(attempt(at: start + .seconds(129), conserving: true))
    }

    @Test func changingNetworksCannotShortenAnIdentityMismatchDelay() {
        let start = ContinuousClock.now
        var retry = DirectRetry()
        func attempt(_ now: ContinuousClock.Instant) -> Bool {
            !retry.begin([primary], at: now, conserving: false).isEmpty
        }
        #expect(attempt(start))
        retry.deferRetry(until: start + .seconds(120))
        retry.pathChanged(at: start + .seconds(8))
        #expect(!attempt(start + .seconds(9)))
        retry.pathChanged(at: start + .seconds(118))
        #expect(!attempt(start + .seconds(119)))
        #expect(attempt(start + .seconds(120)))
    }

    @Test func aNewlyVerifiedTerminalDoesNotInheritOldDialFailures() {
        let start = ContinuousClock.now
        var retry = DirectRetry()
        func attempt(_ now: ContinuousClock.Instant) -> Bool {
            !retry.begin([primary], at: now, conserving: false).isEmpty
        }
        for seconds in [0, 4, 12, 28, 60, 124] {
            #expect(attempt(start + .seconds(seconds)))
        }
        retry.lost(on: primary.host, after: .seconds(2), at: start + .seconds(127), conserving: false)
        #expect(!attempt(start + .seconds(129)))
        #expect(attempt(start + .seconds(130)))
        #expect(!attempt(start + .seconds(133)))
        #expect(attempt(start + .seconds(134)))
    }

    @Test func aFlappingAddressCanYieldToTheOtherPairedRouteOnce() {
        let start = ContinuousClock.now
        let other = Endpoint(host: "100.96.2.7", user: "me")
        let routes = [primary, other]
        var retry = DirectRetry()
        func dial(_ seconds: Int, _ addresses: [Endpoint], conserving: Bool = false) -> [Endpoint] {
            retry.begin(addresses, at: start + .seconds(seconds), conserving: conserving)
        }
        retry.lost(on: primary.host, after: .seconds(2), at: start, conserving: false)
        #expect(dial(3, routes) == routes)
        retry.lost(on: primary.host, after: .seconds(1), at: start + .seconds(5), conserving: false)
        #expect(dial(7, routes).isEmpty)
        #expect(dial(8, [primary]).isEmpty)
        #expect(dial(8, routes, conserving: true).isEmpty)
        #expect(dial(8, routes) == [other])
        #expect(dial(12, routes).isEmpty)
        #expect(dial(19, [other, primary]).isEmpty)
        #expect(dial(20, routes) == routes)
        retry.lost(on: other.host, after: .seconds(1), at: start + .seconds(22), conserving: false)
        #expect(dial(25, [other, primary]) == [primary])
        retry.lost(on: primary.host, after: .seconds(1), at: start + .seconds(27), conserving: true)
        #expect(dial(32, routes).isEmpty)
        #expect(dial(42, routes) == routes)
    }

    @Test func alternateChecksRespectAddressAliasesAndIdentityHolds() {
        let start = ContinuousClock.now
        var retry = DirectRetry()
        let v6 = Endpoint(host: "[::1]", user: "me")
        let same = Endpoint(host: "0:0:0:0:0:0:0:1", user: "me")
        func dial(_ hosts: [Endpoint], _ seconds: Int) -> [Endpoint] {
            retry.begin(hosts, at: start + .seconds(seconds), conserving: false)
        }
        retry.lost(on: primary.host, after: .seconds(2), at: start, conserving: false)
        retry.lost(on: "MAC.LOCAL", after: .seconds(1), at: start + .seconds(4), conserving: false)
        #expect(dial([primary], 7).isEmpty)
        #expect(dial([primary, v6], 7) == [v6])
        retry.lost(on: v6.host, after: .seconds(1), at: start + .seconds(9), conserving: false)
        #expect(dial([v6, same], 12).isEmpty)
        retry.deferRetry(until: start + .seconds(132))
        #expect(dial([v6, primary], 14).isEmpty)
        retry.pathChanged(at: start + .seconds(16))
        #expect(dial([primary], 28).isEmpty)
        #expect(dial([primary], 132) == [primary])
    }

    @Test func choosingAnAdvertisementDoesNotGrantTrust() {
        var profile = Profile(name: "", endpoint: .init(host: "", user: ""))
        let hint = ComputerHint(name: "Atlas", address: "100.96.1.7", port: 2222, shell: true)
        hint.fill(&profile)
        #expect(profile.mode == .shell && profile.endpoint.host == hint.address && profile.endpoint.port == 2222)
        #expect(profile.endpoint.user.isEmpty && profile.endpoint.fingerprints.isEmpty)
        #expect(profile.direct == nil && !profile.canSave)
        profile.endpoint.fingerprints = ["known"]
        let before = profile
        ComputerHint(name: "Spoof", address: "other.invalid").fill(&profile)
        #expect(profile == before)
    }
}
