#if DEBUG
    import AppKit
    import Foundation
    import MoonshipLink
    import SwiftUI
    import Testing
    import Vision

    @testable import MoonshipHost

    @MainActor @Suite(.serialized)
    struct InvitationUITests {
        private func render(_ console: HostConsole, into folder: URL, name: String) async throws -> CGImage {
            _ = NSApplication.shared
            let window = DirectPanel(
                contentRect: NSRect(x: 0, y: 0, width: 522, height: 650),
                styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)
            window.isReleasedWhenClosed = false
            window.appearance = NSAppearance(named: .darkAqua)
            let view = NSHostingView(rootView: DirectWindow(console: console))
            window.contentView = view
            defer { window.close() }
            view.layoutSubtreeIfNeeded()
            try await Task.sleep(for: .milliseconds(160))
            view.layoutSubtreeIfNeeded()
            view.display()
            let bitmap = try #require(view.bitmapImageRepForCachingDisplay(in: view.bounds))
            view.cacheDisplay(in: view.bounds, to: bitmap)
            try bitmap.representation(using: .png, properties: [:])?.write(to: folder.appending(path: name + ".png"))
            return try #require(bitmap.cgImage)
        }

        /// The simulator reads only the pixels displayed by the Mac. Its
        /// confirmation code must match before the test can grant any access.
        @Test(.enabled(if: ProcessInfo.processInfo.environment["MS_TEST_INVITATION"] == "1"))
        func pairSimulatedPhone() async throws {
            let root = try #require(HostStore.fixtureDirectory)
            let store = HostStore.standard
            let settings = try store.settings()
            try #require(
                settings.addresses == ["127.0.0.1"] && store.home.deletingLastPathComponent().path == root.path)
            try #require(try store.members().isEmpty)
            let installation = try Data(contentsOf: root.appending(path: "config/device-id"))
            try #require(installation.count == 16)
            let server = HostPairing(store: store, installation: installation)
            defer { server.cancel() }
            let loopback = "127.0.0.1"
            let networks = [HostInterface(name: "Studio", address: loopback, loopback: false)]
            let initial = HostConsole(preview: store, interfaces: networks, bound: [loopback])
            initial.apply(settings)
            _ = try await render(initial, into: root, name: "settings")
            server.begin(host: loopback, alternate: nil, name: "Studio", user: "alex")
            let console = HostConsole(preview: store, interfaces: networks, bound: [loopback], pairing: server)
            let deadline = ContinuousClock.now + .seconds(110)
            while server.phase == .preparing && ContinuousClock.now < deadline {
                try await Task.sleep(for: .milliseconds(15))
            }
            guard case .scan(let offer) = server.phase else { throw LinkFailure.unavailable }
            let image = try await render(console, into: root, name: "scan")
            let qr = VNDetectBarcodesRequest()
            qr.symbologies = [.qr]
            try VNImageRequestHandler(cgImage: image).perform([qr])
            let value = try #require(qr.results?.first?.payloadStringValue)
            let data = Data(value.utf8)
            try #require(try data == offer.encoded)
            try data.write(to: root.appending(path: "invite.json"), options: .atomic)
            while case .scan = server.phase, ContinuousClock.now < deadline {
                try await Task.sleep(for: .milliseconds(90))
            }
            guard case .confirm(let code) = server.phase else { throw LinkFailure.timeout }
            _ = try await render(console, into: root, name: "approval")
            let answer = root.appending(path: "phone-code")
            while !FileManager.default.fileExists(atPath: answer.path), ContinuousClock.now < deadline {
                try await Task.sleep(for: .milliseconds(80))
            }
            let comparison = try String(contentsOf: answer, encoding: .utf8)
            try #require(comparison == code && comparison.count == 6)
            server.approve(code: comparison)
            while server.phase == .authorizing && ContinuousClock.now < deadline {
                try await Task.sleep(for: .milliseconds(20))
            }
            try #require(server.phase == .paired)
            try #require(try store.members().count == 1)
            _ = try await render(console, into: root, name: "paired")
        }
    }
#endif
