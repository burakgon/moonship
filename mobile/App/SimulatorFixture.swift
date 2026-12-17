#if DEBUG && targetEnvironment(simulator)
    import Foundation
    import MoonshipBridge
    import UIKit

    /// A fixture never registers for normal profile persistence.
    extension Fleet {
        func openFixtureIfRequested() throws -> Bool {
            guard ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") else { return false }
            let arguments = ProcessInfo.processInfo.arguments
            if let at = arguments.firstIndex(of: "-MoonshipTestTheme"), at + 1 < arguments.count {
                Preferences.shared.choice = arguments[at + 1]
            }
            if let at = arguments.firstIndex(of: "-MoonshipTestTask"), at + 2 < arguments.count {
                startDraft.words = arguments[at + 1]
                startDraft.agent = arguments[at + 2]
            }
            if let at = arguments.firstIndex(of: "-MoonshipTestPlace"), at + 1 < arguments.count {
                startDraft.place = .from(arguments[at + 1])
            }
            if ProcessInfo.processInfo.arguments.contains("-MoonshipBlank") {
                started = true
                return true
            }
            struct Fixture: Decodable {
                let port: Int
                let name, key, fingerprint, user: String
                let mode: ConnectionMode?
                let preview: Int?
                /// More private computers, each with its own server.
                let others: [Fixture]?
            }
            let url = URL.temporaryDirectory.appending(path: "TestHost.json")
            let f = try JSONDecoder().decode(Fixture.self, from: Data(contentsOf: url))
            let login = try Credential.importing(f.key)
            let endpoint = Endpoint(host: "127.0.0.1", port: f.port, user: f.user, fingerprints: [f.fingerprint])
            // Use an identity specific to this server across app relaunches.
            guard let hash = Data(base64Encoded: String(f.fingerprint.dropFirst(7)) + "="), hash.count == 32 else {
                throw BridgeFailure.malformed
            }
            let id = UUID(uuid: hash.withUnsafeBytes { $0.loadUnaligned(as: uuid_t.self) })
            let name = ProcessInfo.processInfo.environment["MS_TEST_COMPUTER_NAME"] ?? f.name
            let host = add(Profile(id: id, name: name, endpoint: endpoint, mode: f.mode ?? .moonship))
            if ProcessInfo.processInfo.environment["MS_TEST_OFFLINE_ALTERNATE"] == "1" {
                host.profile.alternate = "::1"
            }
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestComputers") {
                for port in [2233, 2244] {
                    add(
                        Profile(
                            name: "İstanbul", endpoint: .init(host: "atlas.local", port: port, user: "build"),
                            automatic: false))
                }
                add(
                    Profile(
                        name: "Luna", endpoint: .init(host: "luna.invalid", user: "alex"), mode: .tmux, automatic: false
                    ))
            }
            host.requestDirect = ProcessInfo.processInfo.arguments.contains("-MoonshipTestFirstSignIn")
            host.profile.mosh = ProcessInfo.processInfo.arguments.contains("-MoonshipTestMosh")
            host.profile.standby = ProcessInfo.processInfo.arguments.contains("-MoonshipTestStandby")
            if ProcessInfo.processInfo.arguments.contains("-MoonshipMeasureRecovery") {
                let forward = ProcessInfo.processInfo.arguments.contains("-MoonshipTestForward") ? f.preview : nil
                let observer = MeasuredFrame(forward: forward)
                if let mode = ProcessInfo.processInfo.environment["MS_RELAY_MODE"] {
                    Task { @MainActor [weak self, weak host] in
                        guard let host else { return }
                        do {
                            let limit = ContinuousClock.now + .seconds(10)
                            while host.firstGridMs == nil && ContinuousClock.now < limit {
                                try await Task.sleep(for: .milliseconds(10))
                            }
                            guard host.online, let ssh = host.ssh, let id = host.profile.installation else { return }
                            var access = try await DirectAccess.enroll(session: ssh, user: f.user, installation: id)
                            access.mode = mode == "auto" ? .automatic : .direct
                            guard host.ssh === ssh else { return }
                            host.profile.direct = access
                            var window = LiveFixture.source
                            host.testFrame = { [weak self, weak host] terminal in
                                guard let host else { return }
                                observer.capture(terminal, in: host)
                                if window != nil, host.directDestination?.host == "127.0.0.1" {
                                    window = nil
                                    Task { @MainActor [weak self] in self?.panel = .live(host.id, nil) }
                                }
                            }
                            host.connect()
                        } catch { host.notice = "Direct fixture unavailable" }
                    }
                } else {
                    host.testFrame = { [weak host] terminal in
                        if let host { observer.capture(terminal, in: host) }
                    }
                }
            }
            windows.attach(self)
            started = true
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestSignIn") {
                focused = host.id
                host.state = .login
                return true
            }
            for other in f.others ?? [] {
                let endpoint = Endpoint(
                    host: "127.0.0.1", port: other.port, user: other.user, fingerprints: [other.fingerprint])
                guard let hash = Data(base64Encoded: String(other.fingerprint.dropFirst(7)) + "="), hash.count == 32
                else { throw BridgeFailure.malformed }
                let id = UUID(uuid: hash.withUnsafeBytes { $0.loadUnaligned(as: uuid_t.self) })
                let peer = add(Profile(id: id, name: other.name, endpoint: endpoint, mode: other.mode ?? .moonship))
                peer.connect(credential: try Credential.importing(other.key))
            }
            show(host)
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestList") { compactColumn = .sidebar }
            host.connect(credential: login)
            // -MoonshipTestChat: open the first Terminal that holds a chat, once it is listed.
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestChat") {
                Task { @MainActor [weak self, weak host] in
                    for _ in 0..<100 {
                        try? await Task.sleep(for: .milliseconds(100))
                        guard let self, let host else { return }
                        if let chat = host.layout.chats.keys.min() ?? host.layout.talks.keys.min(),
                            host.terminals[chat] != nil
                        {
                            self.select(host, chat)
                            self.compactColumn = .detail
                            // -MoonshipTestShowTerminal: a followed conversation, as its Terminal.
                            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestShowTerminal") {
                                host.showTalk(chat, as: .terminal)
                            }
                            // -MoonshipTestLandscape: the phone on its side, where the
                            // tool can't turn the simulator.
                            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestLandscape") {
                                for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
                                    scene.requestGeometryUpdate(.iOS(interfaceOrientations: .landscapeRight))
                                }
                            }
                            return
                        }
                    }
                }
            }
            return true
        }
    }

    /// Exercise the normal picker, video transport and renderer on a
    /// disposable loopback helper. No input, pixels or keys are recorded.
    @MainActor enum LiveFixture {
        static let source: String? = {
            let process = ProcessInfo.processInfo
            guard process.arguments.contains("-MoonshipTestHost"),
                process.arguments.contains("-MoonshipMeasureRecovery"),
                process.environment["MS_RELAY_DIRECT"] != nil,
                let name = process.environment["MS_TEST_WINDOW"],
                ["sample-mac", "sample-web", "sample-sim"].contains(name)
            else { return nil }
            return name
        }()
        private static var openings = 0
        static func rendered(_ live: LivePlayback, source id: String, stages: [String: Int]) {
            guard id == source, let elapsed = live.firstPicture else { return }
            openings += 1
            let record = stages.merging([
                "pid": Int(ProcessInfo.processInfo.processIdentifier), "opens": openings,
                "first": elapsed, "control": live.controlling ? 1 : 0,
            ]) { _, b in b }
            let file = URL.temporaryDirectory.appending(path: "MoonshipVideo.json")
            try? JSONEncoder().encode(record).write(to: file, options: .atomic)
        }
    }

    /// Report one completed draw per connection. A stale canvas, a hidden
    /// pane and a half-finished frame cannot advance the test. The optional
    /// loopback tunnel is created once and must survive every subsequent cut.
    @MainActor private final class MeasuredFrame: NSObject {
        private let forward: Int?
        private var reported: UUID?
        private var direct: Bool?
        // Only a fresh marker painted in the selected, interactive live grid
        // can complete the output test. No terminal contents leave the app.
        private var outputMarker = ProcessInfo.processInfo.environment["MS_TEST_OUTPUT_MARKER"]
        private let phaseFile = URL.temporaryDirectory.appending(path: "MoonshipPhase")
        init(forward: Int?) {
            self.forward = forward
            super.init()
            let events = NotificationCenter.default
            events.addObserver(
                self, selector: #selector(didHide), name: UIApplication.didEnterBackgroundNotification, object: nil)
            events.addObserver(
                self, selector: #selector(didReturn), name: UIApplication.didBecomeActiveNotification, object: nil)
            if UIApplication.shared.applicationState == .active { didReturn() }
        }

        // A cold launch of Settings can take seconds even after simctl
        // reports success. Interrupt only after UIKit finishes the handoff.
        @objc private func didHide() { publish("background") }
        @objc private func didReturn() { publish("active") }
        private func publish(_ phase: String) {
            let pid = ProcessInfo.processInfo.processIdentifier
            try? "\(pid) \(phase)".write(to: phaseFile, atomically: true, encoding: .utf8)
        }

        func capture(_ terminal: Terminal, in host: Computer) {
            guard host.canInteract, host.selectedTerminal === terminal, terminal.inputReady,
                host.visible.contains(terminal.id), let grid = host.firstGridMs
            else { return }
            if let marker = outputMarker, !marker.isEmpty, terminal.live?.text.contains(marker) == true {
                let file = URL.temporaryDirectory.appending(path: "MoonshipOutput")
                let pid = ProcessInfo.processInfo.processIdentifier
                try? "\(pid) \(terminal.id) \(marker)".write(to: file, atomically: true, encoding: .utf8)
                outputMarker = nil
            }
            let isDirect = host.directDestination != nil
            guard host.connectionID != reported || direct != isDirect else { return }
            direct = isDirect
            reported = host.connectionID
            let record = [
                "pid": Int(ProcessInfo.processInfo.processIdentifier),
                "terminal": Int(terminal.id), "errors": host.errorCount,
                "ssh": host.authenticatedMs ?? -1, "sidebar": host.firstScreenMs ?? -1,
                "grid": grid, "recovery": host.lastRecoveryMs ?? -1,
                "standby": host.standby.switches,
                "direct": host.directDestination == nil ? 0 : 1,
            ]
            Task {
                do {
                    var values = record
                    if let forward {
                        if host.errorCount == 0, host.directDestination != nil {
                            let limit = ContinuousClock.now + .seconds(5)
                            while host.ssh == nil && host.online && ContinuousClock.now < limit {
                                try await Task.sleep(for: .milliseconds(10))
                            }
                        }
                        if host.errorCount == 0, host.forwards.isEmpty, let session = host.ssh {
                            let tunnel = try await PortForward.start(on: session, port: forward, lifetime: .recoverable)
                            host.track(tunnel)
                        }
                        values["local"] = host.forwards.first(where: { $0.active })?.localPort ?? 0
                    }
                    let file = URL.temporaryDirectory.appending(path: "MoonshipRecovery.json")
                    try JSONEncoder().encode(values).write(to: file, options: .atomic)
                } catch { host.notice = error.localizedDescription }
            }
        }
    }
#endif
