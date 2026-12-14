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
