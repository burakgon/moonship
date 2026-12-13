import Foundation
import MoonshipBridge
import OpenScreensCore
import OpenScreensUI
import RFBTestServer
import Testing

@testable import Moonship

@MainActor @Suite(.serialized) struct RemoteDesktopTests {
    @Test func addressHintsAreNotCredentials() throws {
        var draft = DesktopAddress()
        #expect(draft.target == nil)
        for name in [
            "foo/bar", "bad\nhost", "user@host", "https://host", "10.0.0.3:5901", "1.2.3.4?next", "x\u{202e}y",
        ] {
            draft.address = name
            #expect(draft.target == nil)
        }
        draft.address = "[fd7a:115c:a1e0::1]"
        draft.username = "previous"
        let mac = try #require(draft.target)
        #expect(mac.host == "fd7a:115c:a1e0::1" && mac.port == 5900)
        #expect(mac.settings.quality == .highPerformance && mac.settings.frameRate == 60)
        #expect(mac.settings.remoteAudio && !mac.settings.syncVideoToAudio && !mac.settings.sharedClipboard)
        #expect(mac.settings.resolution == .matchWindow && mac.settings.reconnectAutomatically)
        draft.accept(ComputerHint(name: "Work", address: "100.90.40.10", system: "Windows"))
        let windows = try #require(draft.target)
        #expect(windows.username == nil && windows.remoteProtocol == .rdp && windows.port == 3389)
        draft.accept(ComputerHint(name: "Pi", address: "pi.local", port: 5902, system: "linux"))
        #expect(draft.target?.kind == .linux && draft.port == "5902")
        draft.accept(ComputerHint(name: "Laptop", address: "100.90.40.11", system: "Darwin"))
        #expect(draft.kind == .mac && draft.port == "5900")
        for bad in ["65536", "0", "", " 5900", "+5900", "59O0", "5.9"] {
            draft.port = bad
            #expect(!draft.portIsValid && draft.target == nil)
        }
        draft.port = "65535"
        #expect(draft.portIsValid && draft.target?.port == 65535)
    }

    @Test func savedDesktopTrustAndPasswordsAreIndependentPerEndpoint() throws {
        let library = DesktopLibrary(memory: true)
        var draft = DesktopAddress()
        draft.address = "Studio.local."
        draft.username = "work"
        draft.clipboard = true
        let one = try #require(draft.target)
        let restored = DesktopAddress(saved: one)
        #expect(restored.username == "work" && !restored.clipboard)
        #expect(restored.target?.id != one.id)
        draft.port = "5902"
        let two = try #require(draft.target)
        for item in [one, two] {
            library.model.library.add(item)
            try library.model.credentials.setPassword("fixture", for: item.id)
            try library.trusted.trust(
                host: item.host, port: item.port, key: .init(type: "VNC", fingerprint: "SHA256:fixture"))
            #expect(library.hasLogin(for: item))
        }
        let entry = try #require(try library.trusted.all().first { $0.port == one.port })
        try library.forgetIdentity(entry)
        #expect(library.items.count == 2 && !library.hasLogin(for: one) && library.hasLogin(for: two))
        #expect(try library.trusted.all().map(\.port) == [5902])
        #expect(library.forgetLogin(two))
        #expect(!library.hasLogin(for: two))
        #expect(try library.trusted.all().count == 1)
        try library.forgetIdentity(nil)
        #expect(try library.trusted.all().isEmpty)
    }

    @Test func screenConnectionsDoNotBypassTerminalProxySettings() {
        var profile = Profile(name: "Lab", endpoint: .init(host: "lab.local", user: "operator"))
        profile.route = .jump(UUID())
        #expect(DesktopAddress(host: Moonship.Computer(profile)).address.isEmpty)
    }

    @Test(arguments: [false, true]) func renderedDesktopRespectsViewOnly(_ restricted: Bool) async throws {
        let desktop = try #require(DemoDesktop.testCard())
        let server = RFBTestServer(image: desktop)
        let port = try await server.start()
        defer { server.stop() }
        let library = DesktopLibrary(memory: true)
        var form = DesktopAddress()
        form.address = "127.0.0.1"
        form.change(to: .vnc)
        form.port = String(port)
        form.observe = restricted
        form.clipboard = true
        let contact = try #require(form.target)
        #expect(contact.settings.sharedClipboard == !restricted)
        var config = contact
        config.settings.sharedClipboard = false
        let session = library.open(config, rememberAddress: true)
        defer { session.end() }
        session.viewport.viewSize = CGSize(width: 640, height: 400)
        session.start()
        let until = ContinuousClock.now + .seconds(8)
        while ContinuousClock.now < until && (!session.isConnected || session.screenshot() == nil) {
            try await Task.sleep(for: .milliseconds(20))
        }
        #expect(session.isConnected)
        let image = try #require(session.screenshot())
        #expect(image.width == 320 && image.height == 200)
        #expect(session.activeQuality == .standard && session.canSendInput == !restricted)
        server.clearEvents()
        session.click(at: CGPoint(x: 112, y: 84))
        session.tap(keysym: 65)
        let input = await server.waitForEvents(timeout: .milliseconds(750)) { events in
            events.contains(.key(keysym: 65, isDown: true)) && events.contains(.pointer(x: 112, y: 84, buttons: 1))
        }
        #expect(input == !restricted)
        if restricted {
            #expect(
                !server.events.contains { event in
                    switch event {
                    case .key, .pointer: true
                    default: false
                    }
                })
        }
        session.end()
        let saved = try #require(library.items.first)
        #expect(saved.id == contact.id)
        library.remove(saved)
        #expect(library.items.isEmpty)
    }
}
