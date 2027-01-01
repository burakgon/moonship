import CoreGraphics
import CryptoKit
import Foundation
import MoonshipLink
import Testing

@testable import MoonshipHost

@Suite(.serialized) struct AccessTests {
    @Test func listenersRequireSpecificLocalAddresses() throws {
        let samples = ["127.0.0.1", "10.0.1.5", "100.97.0.5", "::1", "fd7a:115c:a1e0::1", "tailscale"]
        let selection = HostStore.Settings(addresses: samples, port: 47761, advertise: false)
        try selection.validate()
        #expect(!selection.screens && !selection.input && !selection.directory && selection.web != true)
        for values in [
            [], [""], ["0.0.0.0"], ["::"], ["::ffff:127.0.0.1"], ["224.0.0.1"], ["ff02::1"], ["fe80::1%en0"],
            ["10.0.1.5", "10.0.1.5"], ["host.local"], ["*"],
        ] {
            var invalid = selection
            invalid.addresses = values
            #expect(throws: LinkFailure.invalid) { try invalid.validate() }
        }
        var invalid = selection
        invalid.port = 22
        #expect(throws: LinkFailure.invalid) { try invalid.validate() }
        invalid = selection
        invalid.input = true
        #expect(throws: LinkFailure.invalid) { try invalid.validate() }
        #expect(HostInterface(name: "en0", address: "192.168.1.5", loopback: false).privateLAN)
        #expect(!HostInterface(name: "utun1", address: "192.168.1.5", loopback: false).privateLAN)
        #expect(!HostInterface(name: "en0", address: "100.73.5.2", loopback: false).privateLAN)
    }

    @Test func savingNetworkPreferencesKeepsTheIdentityAndNeverReinstatesRemovedKeys() throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let store = fixture.store
        let identity = try store.identity()
        let pin = fixture.ticket.pin
        #expect(store.allowed(pin))
        #expect(!store.allowed(pin.dropLast()))
        let expires = TimeInterval(fixture.grant.expires) - Date().timeIntervalSince1970
        #expect(expires > 89 * 86400 && expires <= 90 * 86400)
        let extra = P256.Signing.PrivateKey()
        let grant = try store.grant(extra.publicKey.x963Representation)
        let second = try LinkTicket(grant: grant, key: extra)
        try store.revoke(pin)
        var updated = try store.settings()
        updated.addresses = ["tailscale"]
        updated.web = true
        try store.configure(updated)
        #expect(try store.settings() == updated)
        #expect(try store.identity() == identity)
        #expect(!store.allowed(pin) && store.allowed(second.pin))
        try store.revoke(nil)
        #expect(try store.members().isEmpty)
        #expect(!store.allowed(second.pin))
        #expect(throws: (any Error).self) { try store.grant(Data(repeating: 0, count: 65)) }
        #expect(try store.members().isEmpty)
    }

    @Test func expiredKeysAndFilesThatOthersCouldWriteFailClosed() throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let store = fixture.store
        let pin = fixture.ticket.pin
        let manager = FileManager.default
        let path = store.home.appending(path: "members.json")
        for name in ["settings.json", "host.json", "members.json", "changes.lock"] {
            let info = try manager.attributesOfItem(atPath: store.home.appending(path: name).path)
            #expect((info[.posixPermissions] as? NSNumber)?.intValue == 0o600)
        }
        let row = HostStore.Member(pin: pin, expires: 1)
        try JSONEncoder().encode([row]).write(to: path)
        #expect(!store.allowed(pin))
        let fresh = try store.grant(fixture.key.publicKey.x963Representation)
        let other = try LinkTicket(grant: fresh, key: fixture.key)
        #expect(try store.members().count == 1)
        #expect(store.allowed(other.pin))
        try manager.setAttributes([.posixPermissions: 0o666], ofItemAtPath: path.path)
        #expect(!store.allowed(other.pin))
        #expect(throws: LinkFailure.untrusted) { try store.members() }
        try manager.setAttributes([.posixPermissions: 0o600], ofItemAtPath: path.path)
        try manager.setAttributes([.posixPermissions: 0o777], ofItemAtPath: store.home.path)
        #expect(!store.allowed(other.pin))
        #expect(throws: LinkFailure.untrusted) { try store.identity() }
    }

    /// As a copy without its permissions leaves them: no phone is out by that.
    @Test func filesThatOthersCouldOnlyReadAreClosedAndBelieved() throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let manager = FileManager.default
        let home = fixture.store.home
        func mode(_ file: URL) throws -> Int? {
            (try manager.attributesOfItem(atPath: file.path)[.posixPermissions] as? NSNumber)?.intValue
        }
        let files = ["host.json", "members.json", "settings.json"].map { home.appending(path: $0) }
        for file in files { try manager.setAttributes([.posixPermissions: 0o644], ofItemAtPath: file.path) }
        try manager.setAttributes([.posixPermissions: 0o755], ofItemAtPath: home.path)
        #expect(fixture.store.allowed(fixture.ticket.pin))
        #expect(try fixture.store.identity().pin == fixture.ticket.server)
        #expect(try fixture.store.settings().addresses == ["127.0.0.1"])
        #expect(try mode(home) == 0o700)
        for file in files { #expect(try mode(file) == 0o600) }
    }

    /// What ended Direct, or kept it from beginning, is no word of a person.
    @Test @MainActor func directBeginsAgainByItselfUntilAPersonTurnsItOff() async throws {
        let fixture = try Fixture()
        defer { fixture.clean() }
        let host = fixture.store.home.appending(path: "host.json")
        let kept = try Data(contentsOf: host)
        try Data("{".utf8).write(to: host)
        let console = HostConsole(store: fixture.store, installation: Data(count: 16))
        defer { console.shutdown() }
        console.launch()
        #expect(!console.running)
        try kept.write(to: host)
        let deadline = ContinuousClock.now + .seconds(10)
        while !console.running, ContinuousClock.now < deadline { try await Task.sleep(for: .milliseconds(100)) }
        #expect(console.running)
        // As it ends by itself: off is kept also then.
        console.shutdown()
        try console.turn(on: false)
        try await Task.sleep(for: .seconds(3))
        #expect(!console.running)
        #expect(try fixture.store.settings().enabled == false)
    }

    @MainActor @Test func windowCoordinatesUseCoreGraphicsNumbers() throws {
        let rect = CGRect(x: -250, y: 137, width: 1250, height: 810)
        var item = [String: Any]()
        item[kCGWindowNumber as String] = NSNumber(value: 43)
        item[kCGWindowOwnerPID as String] = NSNumber(value: 15)
        item[kCGWindowLayer as String] = NSNumber(value: 0)
        item[kCGWindowBounds as String] = rect.dictionaryRepresentation
        let window = try #require(MacControl.Window(item))
        #expect(window.rect == rect)
        item[kCGWindowAlpha as String] = NSNumber(value: 0.0)
        #expect(MacControl.Window(item) == nil)
    }
}
