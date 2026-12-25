import CryptoKit
import Foundation
import MoonshipLink
import Testing

@testable import MoonshipHost

@MainActor @Suite(.serialized)
struct IntegratedDirectTests {
    @Test func autoStartIsPrivateAndAnExplicitStopSurvivesRestart() throws {
        let store = HostStore(home: URL.temporaryDirectory.appending(path: UUID().uuidString))
        defer { try? FileManager.default.removeItem(at: store.home) }
        let settings = try store.prepare()
        #expect(settings.enabled == true && settings.addresses == ["local"])
        #expect(!settings.screens && !settings.input && !settings.directory && !settings.advertise)
        #expect(settings.links != true && settings.web != true)
        #expect(try store.members().isEmpty)
        let lan = HostInterface(name: "en0", address: "10.1.1.5", loopback: false)
        let changed = HostInterface(name: "en1", address: "192.168.218.43", loopback: false)
        let privateVPN = HostInterface(name: "utun4", address: "10.1.1.2", loopback: false)
        let tail = HostInterface(name: "utun5", address: "100.99.4.6", loopback: false)
        let publicIP = HostInterface(name: "en1", address: "192.0.2.5", loopback: false)
        let excluded = [publicIP, privateVPN, tail]
        #expect(settings.endpoints(on: excluded + [lan], tailscale: tail.address) == [lan.address])
        #expect(settings.endpoints(on: excluded + [changed], tailscale: tail.address) == [changed.address])
        #expect(settings.endpoints(on: excluded, tailscale: tail.address).isEmpty)
        let pin = try store.identity().pin
        try store.setEnabled(false)
        let saved = try store.prepare()
        #expect(saved.enabled == false)
        #expect(saved.endpoints(on: [lan], tailscale: nil).isEmpty)
        #expect(throws: LinkFailure.rejected) {
            try store.grant(P256.Signing.PrivateKey().publicKey.x963Representation)
        }
        #expect(try store.identity().pin == pin)
        try FileManager.default.removeItem(at: store.home.appending(path: "settings.json"))
        #expect(throws: LinkFailure.untrusted) { try store.prepare() }
    }

    @Test func anExistingInstallationKeepsItsIdentityGrantsAndOverrides() throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let store = fixture.store
        var prefs = try store.settings()
        prefs.addresses = ["tailscale", "10.5.3.1"]
        prefs.links = true
        try store.configure(prefs)
        #expect(try store.prepare() == prefs)
        #expect(try store.identity().pin == fixture.ticket.server)
        #expect(store.allowed(fixture.ticket.identity.pin))
    }

    private func begin(_ fixture: Fixture) async throws -> (HostPairing, LinkInvitation) {
        let server = HostPairing(store: fixture.store, installation: Data(repeating: 3, count: 16))
        server.begin(host: "127.0.0.1", alternate: nil, name: "Studio", user: "example")
        let deadline = ContinuousClock.now + .seconds(3)
        while server.phase == .preparing && ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(10))
        }
        guard case .scan(let card) = server.phase else {
            server.cancel()
            throw LinkFailure.unavailable
        }
        return (server, card)
    }

    private func awaitConfirmation(_ server: HostPairing) async throws -> String {
        let deadline = ContinuousClock.now + .seconds(4)
        while ContinuousClock.now < deadline {
            if case .confirm(let code) = server.phase { return code }
            try await Task.sleep(for: .milliseconds(12))
        }
        throw LinkFailure.timeout
    }

    @MainActor private final class Display {
        var code: String?
        func show(_ value: String) { code = value }
    }

    @Test func signedPairingRequiresTheSameCodeAndAPhysicalApproval() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let (server, card) = try await begin(fixture)
        defer { server.cancel() }
        let data = try card.encoded
        let offer = try JSONDecoder().decode(LinkInvitation.self, from: data)
        try offer.validate()
        #expect(throws: LinkFailure.expired) { try offer.validate(now: Date().addingTimeInterval(121)) }
        #expect(!String(decoding: data, as: UTF8.self).contains("certificate"))
        let phone = Display()
        let client = Task { try await offer.pair { code in await phone.show(code) } }
        defer { client.cancel() }
        let code = try await awaitConfirmation(server)
        #expect(code.count == 6 && code == phone.code)
        #expect(try fixture.store.members().count == 1)
        server.approve(code: "wrong")
        #expect(try fixture.store.members().count == 1)
        server.approve(code: code)
        server.approve(code: code)
        let (ticket, installation) = try await client.value
        #expect(ticket.valid && ticket.server == fixture.ticket.server)
        #expect(installation == Data(repeating: 3, count: 16))
        #expect(fixture.store.allowed(ticket.identity.pin))
        #expect(try fixture.store.members().count == 2)
        let listener = try fixture.listener()
        defer { listener.stop() }
        let port = try await listener.start()
        let session = try await DirectStream.dial("127.0.0.1", ticket: ticket, channel: .latency, port: port)
        defer { session.close() }
        try await session.send(Data([5]))
        #expect(try await session.read(count: 1) == Data([5]))
        try fixture.store.revoke(ticket.identity.pin)
        #expect(!fixture.store.allowed(ticket.identity.pin))
    }

    /// The card of Moonship's window, from the code to the phone that gets in,
    /// by what the window is told alone.
    @Test func theWindowConnectsAPhoneThatSaysWhatItIs() async throws {
        struct Reply: Decodable {
            let stage: String
            let code, over, digits, phone: String?
            let who: LinkInvitation.Who?
        }
        let fixture = try Fixture()
        defer { fixture.clean() }
        let networks = [HostInterface(name: "Studio", address: "127.0.0.1", loopback: false)]
        let console = HostConsole(
            preview: fixture.store, interfaces: networks, bound: ["127.0.0.1"],
            installation: Data(repeating: 3, count: 16))
        let window = DirectInterface(console)
        func ask(_ said: String) throws -> Reply {
            try JSONDecoder().decode(Reply.self, from: try #require(window.answer(Data(said.utf8))))
        }
        func comes(_ stage: String) async throws -> Reply {
            for _ in 0..<400 {
                let reply = try ask(#"{"do":"look"}"#)
                if reply.stage == stage { return reply }
                try await Task.sleep(for: .milliseconds(10))
            }
            throw LinkFailure.timeout
        }
        #expect(window.answer(Data("begin".utf8)) == nil && window.answer(Data(#"{"do":"open"}"#.utf8)) == nil)
        #expect(try ask(#"{"do":"look"}"#).stage == "none")
        #expect(try ask(#"{"do":"begin"}"#).stage == "preparing")
        let shows = try await comes("shows")
        #expect(shows.over == "127.0.0.1")
        let text = try #require(shows.code)
        // What is changed beside it does not end the code, nor does a phone
        // that is on its way have to be told another port.
        #expect(window.answer(Data(#"{"do":"set","links":true,"port":50321}"#.utf8)) != nil)
        #expect(try fixture.store.settings().port == 50321 && fixture.store.settings().links == true)
        #expect(try ask(#"{"do":"look"}"#).code == text)
        let offer = try JSONDecoder().decode(LinkInvitation.self, from: Data(text.utf8))
        let phone = Display()
        let who = LinkInvitation.Who(name: " iPhone\u{202E} 17\nPro", kind: "phone")
        #expect(who.name == "iPhone 17 Pro")
        let client = Task { try await offer.pair(as: who) { code in await phone.show(code) } }
        defer { client.cancel() }
        let compares = try await comes("compares")
        #expect(compares.who == who && compares.digits == phone.code)
        #expect(try fixture.store.members().count == 1)
        // Other digits than those that stand are no answer.
        #expect(try ask(#"{"do":"answer","digits":"000","yes":true}"#).stage == "compares")
        let digits = try #require(compares.digits)
        _ = try ask(#"{"do":"answer","digits":"\#(digits)","yes":true}"#)
        let (ticket, _) = try await client.value
        #expect(ticket.port == 50321)
        let done = try await comes("done")
        #expect(done.phone == ticket.identity.pin.map { String(format: "%02x", $0) }.joined())
        #expect(fixture.store.allowed(ticket.identity.pin))
        #expect(try ask(#"{"do":"end"}"#).stage == "none")
        // A press on Cancel while the digits stand lets nobody in.
        _ = try ask(#"{"do":"begin"}"#)
        let code = try #require(try await comes("shows").code)
        let again = try JSONDecoder().decode(LinkInvitation.self, from: Data(code.utf8))
        let refused = Task { try await again.pair { _ in } }
        #expect(try await comes("compares").who?.name == "")
        #expect(try ask(#"{"do":"answer","yes":false}"#).stage == "none")
        if case .success = await refused.result { Issue.record("A phone got in that nobody allowed") }
        #expect(try fixture.store.members().count == 2)
    }

    /// The window draws the code, and has room for so much of it.
    @Test func aCodeCanBeDrawnWhateverThisMacIsCalled() throws {
        let (one, other) = ("2001:db8:85a3:1111:2222:8a2e:3370:7334", "fd7a:115c:a1e0:1111:2222:8a2e:3370:7335")
        func code(_ name: String, user: String = "alexander") -> LinkInvitation {
            .drawable(
                name: name, user: user, host: one, port: 65535, server: Data(repeating: 255, count: 32),
                alternate: other)
        }
        #expect(code("Studio").name == "Studio" && code("Studio").alternate == other)
        for long in ["Ayşe’nin MacBook Pro’su, Geliştirme Bilgisayarı", String(repeating: "👩‍👩‍👧‍👦", count: 9)] {
            let made = code(long)
            try made.validate()
            #expect(long.hasPrefix(made.name) && made.name.utf8.count <= 40 && made.alternate == other)
            #expect(try made.encoded.count <= LinkInvitation.room)
        }
        // Two ways and a long account have no room together.
        let made = code("Studio", user: String(repeating: "u", count: 60))
        #expect(made.alternate == nil && made.name == "Studio")
        #expect(try made.encoded.count <= LinkInvitation.room)
    }

    /// The sample stands beside the program that reads it on the Mac.
    @Test func aPhoneSaysNothingInItsNameThatMisleads() throws {
        struct Sample: Decodable {
            struct Name: Decodable { let said, shown: String }
            let says: LinkInvitation.Who
            let names: [Name]
        }
        let folder = URL(filePath: #filePath).deletingLastPathComponent()
        let file = folder.appending(path: "../../../../crates/moonship/tests/network/who.json")
        let sample = try JSONDecoder().decode(Sample.self, from: Data(contentsOf: file))
        #expect(sample.says == .init(name: "iPhone 17 Pro", kind: "phone") && sample.names.count == 9)
        for name in sample.names { #expect(LinkInvitation.Who(name: name.said, kind: "phone").name == name.shown) }
    }

    /// What Moonship's window reads of the settings.
    private struct Settings: Decodable {
        struct Network: Decodable { let address: String; let on, here: Bool }
        let on, elsewhere, screens, input, links, tailscale_list: Bool
        let port: UInt16
        let networks: [Network]
        let failed: String?
        var chosen: [String] { networks.filter(\.on).map(\.address) }
    }

    @Test func aSettingIsKeptAsItIsPressedAndTheOthersStay() throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let window = DirectInterface(HostConsole(preview: fixture.store, interfaces: []))
        func ask(_ said: String) throws -> Settings {
            try JSONDecoder().decode(Settings.self, from: try #require(window.answer(Data(said.utf8))))
        }
        let first = try ask(#"{"do":"settings"}"#)
        #expect(!first.on && !first.elsewhere && first.port == 47761 && !first.links && first.failed == nil)
        #expect(first.chosen == ["127.0.0.1"])
        #expect(first.networks.prefix(2).map(\.address) == ["local", "tailscale"])
        #expect(try ask(#"{"do":"set","links":true}"#).links)
        #expect(try ask(#"{"do":"set","tailscale_list":true}"#).tailscale_list)
        #expect(try fixture.store.settings().links == true && fixture.store.settings().directory)
        // Nobody controls a screen that they do not see.
        let unseen = try ask(#"{"do":"set","input":true}"#)
        #expect(unseen.failed == "unseen" && !unseen.input)
        #expect(try ask(#"{"do":"set","screens":true,"input":true}"#).input)
        let without = try ask(#"{"do":"set","screens":false}"#)
        #expect(!without.screens && !without.input && without.links && without.failed == nil)
        #expect(try ask(#"{"do":"set","network":"local","yes":true}"#).networks.first?.on == true)
        // Direct has to be reached at one at least, and not at a port of the
        // system's own: it stays as it was, and that is said.
        _ = try ask(#"{"do":"set","network":"local","yes":false}"#)
        let last = try ask(#"{"do":"set","network":"127.0.0.1","yes":false}"#)
        #expect(last.failed == "networks" && last.chosen == ["127.0.0.1"])
        let port = try ask(#"{"do":"set","port":80}"#)
        #expect(port.failed == "port" && port.port == 47761)
        // The command line changes them as well.
        var other = try fixture.store.settings()
        other.links = false
        try fixture.store.configure(other)
        #expect(try !ask(#"{"do":"settings"}"#).links)
    }

    @Test func theNetworksAtHomeAreChosenTogetherOrOneByOne() throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let networks = [
            HostInterface(name: "en0", address: "192.168.1.12", loopback: false),
            HostInterface(name: "utun9", address: "100.96.1.7", loopback: false),
            HostInterface(name: "lo0", address: "127.0.0.1", loopback: true),
            HostInterface(name: "lo0", address: "::1", loopback: true),
        ]
        let window = DirectInterface(HostConsole(preview: fixture.store, interfaces: networks))
        func chosen(_ network: String, _ yes: Bool = true) throws -> [String] {
            let said = #"{"do":"set","network":"\#(network)","yes":\#(yes)}"#
            let reply = try JSONDecoder().decode(Settings.self, from: try #require(window.answer(Data(said.utf8))))
            #expect(reply.failed == nil && reply.networks.allSatisfy(\.here))
            #expect(
                reply.networks.map(\.address) == ["local", "tailscale", "192.168.1.12", "127.0.0.1", "100.96.1.7"])
            return reply.chosen
        }
        #expect(try chosen("192.168.1.12") == ["192.168.1.12", "127.0.0.1"])
        #expect(try chosen("local") == ["local", "127.0.0.1"])
        #expect(try chosen("tailscale") == ["local", "tailscale", "127.0.0.1"])
        #expect(try chosen("127.0.0.1", false) == ["local", "tailscale"])
        #expect(try chosen("192.168.1.12") == ["tailscale", "192.168.1.12"])
    }

    @Test func whatCannotBeReadIsBegunAnewByAPersonAlone() throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let all = HostStore.Settings(
            addresses: ["127.0.0.1"], port: 50321, advertise: true, screens: true, input: true, directory: true,
            web: true, links: true, enabled: false)
        try fixture.store.configure(all)
        let mac = try fixture.store.identity().pin
        // Turned on again it is as it was.
        try fixture.store.turnOn()
        #expect(try fixture.store.settings().screens && fixture.store.settings().enabled == true)
        try Data("{".utf8).write(to: fixture.store.home.appending(path: "settings.json"))
        #expect(throws: (any Error).self) { try fixture.store.prepare() }
        let window = DirectInterface(HostConsole(preview: fixture.store, interfaces: []))
        let told = try #require(window.answer(Data(#"{"do":"set","links":true}"#.utf8)))
        let settings = try JSONDecoder().decode(Settings.self, from: told)
        #expect(settings.failed == "kept" && !settings.on && !settings.links && !settings.screens)
        #expect(throws: (any Error).self) { try fixture.store.settings() }
        // Nobody sees or controls anything by it, and the phones that were
        // connected are those that get in.
        try fixture.store.turnOn()
        #expect(try fixture.store.settings() == .initial)
        #expect(try fixture.store.members().count == 1 && fixture.store.identity().pin == mac)
    }

    @Test func thatMacOSWasAskedIsRememberedAsItNeverSaysSo() throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        #expect(fixture.store.asked().isEmpty)
        try fixture.store.asks(for: .screens)
        try fixture.store.asks(for: .screens)
        #expect(fixture.store.asked() == [.screens])
        try fixture.store.asks(for: .input)
        #expect(fixture.store.asked() == [.screens, .input])
    }

    @Test func cancelledOrSupersededApprovalCannotGrantAccess() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        for expired in [false, true] {
            let (server, offer) = try await begin(fixture)
            let client = Task { try await offer.pair { _ in } }
            let code = try await awaitConfirmation(server)
            if expired { server.expire() } else { server.cancel() }
            server.approve(code: code)
            if case .success = await client.result { Issue.record("Cancelled approval was accepted") }
            #expect(try fixture.store.members().count == 1)
        }
    }

    @Test func aPendingCertificateIsNotUsableBeforeDeliveryAndCannotSurviveStop() throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let key = P256.Signing.PrivateKey()
        let grant = try fixture.store.grant(key.publicKey.x963Representation, pending: true)
        let ticket = try LinkTicket(grant: grant, key: key)
        #expect(!fixture.store.allowed(ticket.identity.pin))
        try fixture.store.setEnabled(false)
        #expect(throws: LinkFailure.rejected) { try fixture.store.accept(grant) }
        #expect(!fixture.store.allowed(ticket.identity.pin))
    }
}
