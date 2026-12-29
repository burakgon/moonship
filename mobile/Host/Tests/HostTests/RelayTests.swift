import Foundation
import MoonshipBridge
import MoonshipLink
import Testing

@testable import MoonshipHost

private let testEnvironment = ProcessInfo.processInfo.environment

@MainActor private final class SampleTerminal {
    let client: Bridge
    let ssh: SSHSession?
    var reader: Task<Void, Never>?
    var problem: (any Error)?
    var listing: Sidebar?
    var length: Int?
    var buffer = Data()
    var acknowledgement: ContinuousClock.Instant?

    init(_ pipe: any BridgePipe, ssh: SSHSession?, expected: Greeting?, attach: TerminalID?) {
        let client = Bridge(pipe)
        self.client = client
        self.ssh = ssh
        reader = Task { [weak self] in
            do {
                try await client.run(pipe, device: expected?.device, keeper: expected?.keeper) { _ in
                    try client.subscribe(.sidebar) { result in
                        if case .success(.sidebar(let sidebar)) = result { self?.listing = sidebar }
                        if case .failure(let error) = result { self?.problem = error }
                    }
                    if let attach { try self?.watch(attach) }
                }
            } catch { self?.problem = error }
        }
    }

    func watch(_ id: TerminalID) throws {
        try client.subscribe(.attach(id)) { [weak self] result in
            guard let self else { return }
            switch result {
            case .success(.attached(_, _, let count)):
                length = Int(count)
                buffer.removeAll(keepingCapacity: true)
            case .success(.output(let data)):
                buffer.append(data)
                acknowledgement = .now
            case .failure(let error): problem = error
            default: break
            }
        }
    }

    func wait(_ check: () -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(7)
        while !check() {
            if let problem { throw problem }
            guard ContinuousClock.now < deadline else { throw LinkFailure.timeout }
            try await Task.sleep(for: .microseconds(150))
        }
    }
    func stop() {
        client.close()
        ssh?.close()
        reader?.cancel()
    }
}

/// Opened from a shell of another Moonship, or one with folders of its own,
/// a window shows the Terminals it was told of: a phone gets those, too.
@Test func thePhoneReachesTheTerminalsItsWindowShows() {
    let places = ["HOME": "/Users/ada", "TMPDIR": "/private/tmp/shell", "MOONSHIP_RUNTIME_DIR": "/private/tmp/ada/moonship"]
    let others = ["MOONSHIP_TERMINAL": "1", "MOONSHIP_EXE": "/elsewhere/moonship", "API_KEY": "secret", "PATH": "/odd"]
    var told = TerminalRelay.environment(of: places.merging(others) { $1 })
    #expect(told.removeValue(forKey: "PATH") == "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin")
    // And that its person asks, as the far end hears it of a window.
    #expect(told.removeValue(forKey: "MOONSHIP_BRIDGE_GATES") == "5")
    #expect(told == places)
}

@Test(.enabled(if: testEnvironment["MS_TEST_DIR"] != nil)) @MainActor
func compareBothTransportsOnTheSameTerminal() async throws {
    let env = testEnvironment
    let dir = try #require(env["MS_TEST_DIR"])
    let bin = try #require(env["MS_TEST_BIN"])
    guard env["MOONSHIP_RUNTIME_DIR"] == dir + "/run",
        dir.hasPrefix(FileManager.default.homeDirectoryForCurrentUser.path + "/.moonship-check."),
        !bin.contains("'"), !dir.contains("'")
    else { throw LinkFailure.invalid }
    let endpoint = try Endpoint(
        host: "127.0.0.1", port: #require(Int(env["MS_TEST_PORT"] ?? "")),
        user: #require(env["MS_TEST_USER"]), fingerprints: [#require(env["MS_TEST_HOST_KEY"])])
    let key = try Credential.importing(String(contentsOfFile: dir + "/viewer", encoding: .utf8))
    let fixture = try Fixture()
    defer { fixture.clean() }
    let relay = TerminalRelay(
        executable: URL(fileURLWithPath: bin),
        environment: env.merging(["HOME": dir, "SHELL": "/bin/sh"]) { _, new in new },
        directory: URL(fileURLWithPath: dir))
    let destination = UInt16(env["MS_DIRECT_LISTEN"] ?? "") ?? 0
    let listener = try LinkListener(store: fixture.store, address: "127.0.0.1", port: destination) {
        channel, connection, _ in
        guard channel == .terminal || channel == .resume else { throw LinkFailure.invalid }
        try await relay.serve(connection, resume: channel == .resume)
    }
    defer { listener.stop() }
    let bound = try await listener.start()
    let port = UInt16(env["MS_DIRECT_RELAY"] ?? "") ?? bound

    func open(direct: Bool, known: Greeting? = nil, terminal: TerminalID? = nil) async throws -> SampleTerminal {
        let result: SampleTerminal
        if direct {
            let pipe = try await DirectPipe.connect(
                to: "127.0.0.1", ticket: fixture.ticket, port: port, device: known?.device, keeper: known?.keeper,
                selected: terminal)
            result = SampleTerminal(pipe, ssh: nil, expected: known, attach: terminal)
        } else {
            let ssh = try await SSHSession.connect(to: endpoint, using: key)
            let pipe = try await ssh.open(
                .execute(
                    #"test "$MOONSHIP_RUNTIME_DIR" = '\#(dir)/run' || exit 9; export HOME='\#(dir)' SHELL=/bin/sh; exec '\#(bin)' bridge serve"#
                ))
            result = SampleTerminal(pipe, ssh: ssh, expected: known, attach: terminal)
        }
        do {
            try await result.wait {
                result.listing != nil && (terminal == nil || result.buffer.count >= (result.length ?? .max))
            }
            return result
        } catch {
            print(
                "CHECK failure direct", direct, "hello", result.client.greeting != nil, "bytes",
                result.client.receivedBytes, "sidebar", result.listing != nil)
            result.stop()
            throw error
        }
    }

    let initial = try await open(direct: true)
    defer { initial.stop() }
    let known = try #require(initial.client.greeting)
    guard case .opened(let id) = try await initial.client.request(.open(["/bin/cat"], "")) else {
        throw LinkFailure.unavailable
    }
    for hostChanged in [false, true] {
        var device = known.device
        var keeper = known.keeper
        if hostChanged { device[device.startIndex] ^= 1 } else { keeper[keeper.startIndex] ^= 1 }
        do {
            let wrong = try await DirectPipe.connect(
                to: "127.0.0.1", ticket: fixture.ticket, port: port,
                device: device, keeper: keeper, selected: id)
            wrong.close()
            Issue.record("A mismatched greeting was accepted")
        } catch let error as BridgeFailure {
            #expect(error == (hostChanged ? .changedDevice : .changedKeeper))
        }
    }
    func millis(_ value: Duration) -> Double {
        let parts = value.components
        return Double(parts.seconds) * 1000 + Double(parts.attoseconds) / 1e15
    }
    let count = min(100, max(2, Int(env["MS_DIRECT_ROUNDS"] ?? "") ?? 5))
    let keys = min(100, max(1, Int(env["MS_DIRECT_SAMPLES"] ?? "") ?? 12))
    var prior: Data?
    for i in 0..<count {
        for direct in (i % 2 == 0 ? [false, true] : [true, false]) {
            let started = ContinuousClock.now
            let session = try await open(direct: direct, known: known, terminal: id)
            defer { session.stop() }
            let restored = millis(.now - started)
            #expect(session.client.greeting == known)
            if let prior { #expect(session.buffer.range(of: prior) != nil) }
            var times = [Double]()
            for j in 0..<keys {
                let token = Data("k\(i)-\(j)-\(direct ? 1:0)-✓".utf8)
                let start = ContinuousClock.now
                try session.client.write(to: id, token + Data([13]))
                try await session.wait {
                    session.buffer.range(of: token) != nil && session.client.unacknowledgedWrites == 0
                }
                times.append(millis((session.acknowledgement ?? .now) - start))
                prior = token
            }
            print("CHECK \(direct ? "quic" : "ssh") \(restored) " + times.map { String($0) }.joined(separator: " "))
        }
    }
    _ = try await initial.client.request(.close(id, []))
}
