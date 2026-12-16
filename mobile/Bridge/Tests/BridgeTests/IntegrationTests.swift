import Foundation
import Testing

@testable import MoonshipBridge

private let env = ProcessInfo.processInfo.environment

@MainActor
final class Link {
    let session: SSHSession
    let client: Bridge
    var connected = false
    var failure: Error?
    var reader: Task<Void, Never>?
    var sidebar: Sidebar?
    var facts: [TerminalID: Facts] = [:]
    var output = Data()
    var first: UInt64?
    var snapshot = 0
    var grid: (columns: UInt16, rows: UInt16)?
    var receivedGreeting: ContinuousClock.Instant?

    init(_ session: SSHSession, pipe: SSHPipe) {
        self.session = session
        client = Bridge(pipe)
    }

    func stop() {
        client.close()
        session.close()
        reader?.cancel()
    }

    func wait(_ condition: () -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(6)
        while !condition() {
            if let failure { throw failure }
            guard ContinuousClock.now < deadline else { throw BridgeFailure.timeout }
            try await Task.sleep(for: .milliseconds(1))
        }
    }

    static func connect(again: Greeting? = nil, attach: TerminalID? = nil, relay: Int? = nil) async throws -> Link {
        let (endpoint, credential) = try credentials()
        var destination = endpoint
        if let relay { destination.port = relay }
        let session = try await SSHSession.connect(to: destination, using: credential)
        let dir = try #require(env["MS_TEST_DIR"])
        let bin = try #require(env["MS_TEST_BIN"])
        // Verify isolation at the far end before opening or changing any Terminal.
        let pipe = try await session.open(
            .execute(
                #"test "$MOONSHIP_RUNTIME_DIR" = '\#(dir)/run' || exit 9; export HOME='\#(dir)' SHELL=/bin/sh; exec '\#(bin)' bridge serve"#
            ))
        let link = Link(session, pipe: pipe)
        link.reader = Task {
            do {
                try await link.client.run(pipe, device: again?.device, keeper: again?.keeper) { _ in
                    link.receivedGreeting = .now
                    try link.client.subscribe(.sidebar) { result in
                        switch result {
                        case .success(.sidebar(let s)): link.sidebar = s
                        case .success(.facts(let f)): link.facts[f.id] = f
                        case .failure(let error): link.failure = error
                        default: break
                        }
                    }
                    if let attach, again != nil { try link.watch(attach) }
                    link.connected = true
                }
            } catch { link.failure = error }
        }
        do { try await link.wait { link.connected && link.sidebar != nil } } catch {
            link.stop()
            throw error
        }
        return link
    }

    func watch(_ id: TerminalID) throws {
        try client.subscribe(.attach(id)) { result in
            switch result {
            case .success(.attached(let columns, let rows, let length)):
                self.grid = (columns, rows)
                self.snapshot = Int(length)
                self.output = Data()
            case .success(.numbered(let first)): self.first = first
            case .success(.output(let bytes)): self.output.append(bytes)
            case .failure(let error): self.failure = error
            default: break
            }
        }
    }
}

private func credentials() throws -> (Endpoint, Credential) {
    let dir = try #require(env["MS_TEST_DIR"])
    let endpoint = try Endpoint(
        host: "127.0.0.1", port: #require(Int(env["MS_TEST_PORT"] ?? "")),
        user: #require(env["MS_TEST_USER"]), fingerprints: [#require(env["MS_TEST_HOST_KEY"])])
    let key = try Credential.importing(String(contentsOfFile: dir + "/viewer", encoding: .utf8))
    return (endpoint, key)
}

@MainActor private final class MuxFixture {
    let prefix: String
    let program: Multiplexer
    let sessionName: String
    var pipe: SSHPipe?
    var reader: Task<Void, Never>?
    var terminal = Data()

    init(_ program: Multiplexer) throws {
        self.program = program
        sessionName = "moonship-" + String(UUID().uuidString.prefix(6))
        let path = try #require(env["MS_TEST_DIR"]) + "/" + String(sessionName.suffix(6))
        let tools = try #require(env["MS_TEST_MUX_BIN"])
        try FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: false)
        let dir = Shell.quote(path)
        prefix =
            "cd \(dir) && export HOME=\(dir) SHELL=/bin/sh XDG_CONFIG_HOME=\(dir) XDG_CACHE_HOME=\(dir) XDG_DATA_HOME=\(dir) XDG_RUNTIME_DIR=\(dir) TMPDIR=\(dir)/ TMUX_TMPDIR=\(dir) ZELLIJ_SOCKET_DIR=\(dir) PATH=\(Shell.quote(tools)):/usr/bin:/bin LANG=\(program == .tmux ? "C" : "en_US.UTF-8"); "
    }
    func start(on ssh: SSHSession, create: Bool) async throws {
        close()
        terminal = Data()
        let command = prefix + (try program.attach(sessionName, create: create))
        let remote = try await ssh.open(.terminal(command: command, columns: 100, rows: 28))
        pipe = remote
        reader = Task {
            do {
                for try await event in remote.output {
                    guard !Task.isCancelled else { return }
                    if case .bytes(let bytes) = event { terminal.append(bytes) }
                    if case .stderr(let bytes) = event { terminal.append(bytes) }
                    if terminal.count > 256 << 10 { terminal.removeFirst(terminal.count - (256 << 10)) }
                }
            } catch {}
        }
        for _ in 0..<120 where terminal.isEmpty { try await Task.sleep(for: .milliseconds(25)) }
    }
    func close() {
        reader?.cancel()
        reader = nil
        pipe?.close()
        pipe = nil
    }
    func list(_ ssh: SSHSession) async throws -> [String] {
        try program.sessions(from: await ssh.run(prefix + program.list))
    }
    func tabs(_ ssh: SSHSession) async throws -> [Multiplexer.Tab] {
        let bytes = try await ssh.run(prefix + program.tabs(sessionName))
        print("Mux • \(program.rawValue) \(String(decoding:bytes.prefix(384),as:UTF8.self))")
        return try program.tabs(from: bytes)
    }
    func cleanup(_ ssh: SSHSession) async {
        close()
        let command =
            switch program {
            case .tmux: "tmux kill-session -t ="
            case .zellij: "zellij kill-session "
            case .herdr: "herdr session stop "
            }
        _ = try? await ssh.run(prefix + command + Shell.quote(sessionName))
    }
}

// Keep isolated fixtures below OpenSSH's default limit on concurrent
// unauthenticated logins. Tests of connection races opt in explicitly.
@Suite(.serialized) struct LocalSSHTests: Sendable {
    @Test(.enabled(if: env["MS_TEST_CHROMIUM"] != nil && env["MS_TEST_DIR"] != nil)) @MainActor
    func mobileDesktopBrowserReusesTheOriginalTab() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let parent = try #require(TerminalID(env["MS_TEST_CHROMIUM"] ?? ""))
        try #require(link.sidebar?.ordered.contains(parent) == true)
        let initial = link.sidebar?.focus
        let browser = try await DesktopBrowser.connect(ssh: link.session, bridge: link.client, parent: parent)
        defer { browser.close() }
        let helper = try #require(browser.helper)
        try await link.wait { link.sidebar?.parents[helper] == parent }
        #expect(link.sidebar?.focus == initial)
        let rows = try await browser.list()
        let page = try #require(rows.first { $0.terminal == parent && $0.host == "127.0.0.1" })
        try #require(page.title == "Orbit Studio")
        let shot = try await browser.capture(page)
        let full = try await browser.capture(page, full: true)
        print("Chromium • page \(page.id) from a live desktop, PNG \(shot.count) full \(full.count)")
        #expect(shot.count > 4096 && full.count > 4096)
        let nodes = try await browser.snapshot(page)
        let linkNode = try #require(nodes.first { $0.role == "link" && $0.name.contains("Next story") })
        #expect(linkNode.actionable)
        let text = try await browser.inspect(page, .text)
        try #require(String(decoding: text, as: UTF8.self).contains("A day near the shore"))
        try await browser.perform(.phone, on: page)
        _ = try await browser.capture(page)
        try await browser.perform(.reset, on: page)
        // The same node number with a different accessible name cannot
        // stand in for the one the person just confirmed.
        let obsolete = try JSONDecoder().decode(
            ChromiumNode.self,
            from: JSONEncoder().encode([
                "id": linkNode.id, "role": linkNode.role, "name": "Old title",
            ]))
        await #expect(throws: BridgeFailure.self) {
            try await browser.perform(.click(obsolete), on: page)
        }
        #expect(try await browser.list().contains(page))
        let field = try #require(nodes.first { $0.name == "Story title" && $0.field == .text })
        let edition = try #require(nodes.first { $0.name == "Edition" && $0.field == .option })
        let published = try #require(nodes.first { $0.name == "Published" && $0.role == "textbox" })
        #expect(published.field == nil && published.readonly == .on)
        await #expect(throws: BridgeFailure.malformed) {
            try await browser.perform(.replace(published, "2030"), on: page)
        }
        let changedName = try JSONDecoder().decode(
            ChromiumNode.self,
            from: JSONEncoder().encode(["id": field.id, "role": field.role, "name": "Old title"]))
        await #expect(throws: BridgeFailure.self) {
            try await browser.perform(.replace(changedName, "stale"), on: page)
        }
        let story = "Kıyıda akşam • 🌙 \"1\""
        try await browser.perform(.replace(field, story), on: page)
        try await browser.perform(.replace(edition, "tr"), on: page)
        let updated = try await browser.inspect(page, .text)
        let body = String(decoding: updated, as: UTF8.self)
        #expect(body.contains(story + " / tr"))
        try await browser.perform(.replace(field, ""), on: page)
        let cleared = try await browser.inspect(page, .text)
        #expect(!String(decoding: cleared, as: UTF8.self).contains(story))
        try await browser.perform(.hover(linkNode), on: page)
        #expect(try await browser.list().first(where: { $0.id == page.id })?.title == page.title)
        await #expect(throws: BridgeFailure.malformed) {
            _ = try await browser.stopRecording(page)
        }
        for source: ChromiumReport in [.network, .console] {
            _ = try await browser.inspect(page, source)
        }
        try await browser.perform(.show, on: page)
        for _ in 0..<24 {
            if try await browser.list().contains(where: { $0.id == page.id && $0.visible }) { break }
            try await Task.sleep(for: .milliseconds(80))
        }
        try #require(try await browser.list().contains { $0.id == page.id && $0.visible })
        try await browser.perform(.startRecording, on: page)
        try await Task.sleep(for: .milliseconds(750))
        let video = try await browser.stopRecording(page)
        #expect(video.count > 4096)
        print("Chromium • clip \(video.count) bytes")
        if case .text(let output) = try await link.client.request(.text(helper)) {
            #expect(!output.contains("Orbit Studio") && !output.contains("127.0.0.1") && !output.contains(story))
        }
        try await browser.perform(.click(linkNode), on: page)
        for _ in 0..<25 {
            let new = try await browser.inspect(page, .text)
            if String(decoding: new, as: UTF8.self).contains("After the last ferry") { break }
            try await Task.sleep(for: .milliseconds(80))
        }
        let changed = try await browser.inspect(page, .text)
        #expect(String(decoding: changed, as: UTF8.self).contains("After the last ferry"))
        let next = try await browser.list()
        let latest = try #require(next.first { $0.id == page.id })
        #expect(latest != page)
        await #expect(throws: BridgeFailure.self) { try await browser.perform(.reload, on: page) }
        try await browser.perform(.back, on: latest)
        browser.close()
        try await link.wait { link.sidebar?.parents[helper] == nil }
        #expect(link.client.ready && link.sidebar?.ordered.contains(parent) == true)
        await #expect(throws: BridgeFailure.disconnected) { _ = try await browser.list() }
        // Simulate iOS ending without a normal Close action. A second,
        // independent client observes cleanup of just this temporary Helper.
        let observer = try await Link.connect()
        defer { observer.stop() }
        let other = try await DesktopBrowser.connect(ssh: link.session, bridge: link.client, parent: parent)
        let orphan = try #require(other.helper)
        try await observer.wait { observer.sidebar?.parents[orphan] == parent }
        try other.keepAlive()
        let open = try await other.list()
        #expect(open.contains { $0.id == page.id })
        link.stop()
        try await observer.wait { observer.sidebar?.parents[orphan] == nil }
        #expect(observer.sidebar?.ordered.contains(parent) == true)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func tokenSummaryNeverTransmitsConversationContent() async throws {
        let dir = try #require(env["MS_TEST_DIR"])
        let (endpoint, login) = try credentials()
        let session = try await SSHSession.connect(to: endpoint, using: login)
        defer { session.close() }
        let home = try await session.run(#"printf '%s\n%s\n%s' "$HOME" "$CODEX_HOME" "$CLAUDE_CONFIG_DIR""#)
        try #require(URL(filePath: dir).lastPathComponent.hasPrefix(".moonship-check."))
        try #require(
            String(decoding: home, as: UTF8.self) == [dir, dir + "/.codex", dir + "/.claude"].joined(separator: "\n"))
        for provider in AgentUsage.Provider.allCases {
            let raw = try await session.run(AgentUsage.command(provider), limit: 8192, seconds: 4)
            let tree = try #require(JSONSerialization.jsonObject(with: raw) as? [String: [[String: Any]]])
            #expect(Set(tree.keys) == ["samples", "windows"])
            #expect(!String(decoding: raw, as: UTF8.self).contains("NOT-A-COUNTER"))
            for (key, rows) in tree {
                for row in rows {
                    let expected: Set<String> =
                        key == "samples"
                        ? ["time", "input", "cached", "output"] : ["time", "minutes", "percent", "reset"]
                    #expect(Set(row.keys) == expected)
                    #expect(row.values.allSatisfy { $0 is NSNumber })
                }
            }
            let result = try await AgentUsage.read(provider, on: session)
            try #require(result.samples.count == 12)
            let values = result.samples
            #expect(values[0].time < values[1].time)
            #expect(values[0].input == 35 * (provider == .codex ? 100 : 82))
            let latest = try #require(values.last)
            if provider == .codex {
                #expect(latest.total == 124 * 109 && latest.cached == 124 * 72)
                #expect(result.windows.map(\.minutes) == [300, 10080])
                #expect(result.windows.first?.percent == 68.5)
            } else {
                #expect(latest.total == 124 * 88 && latest.cached == 124 * 44)
                #expect(result.windows.isEmpty)
            }
        }
        let empty = try await session.run("export CODEX_HOME=\"$HOME/no-such-agent\"; " + AgentUsage.command(.codex))
        #expect(try AgentUsage(decoding: empty).samples.isEmpty)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func browseSelectedConversationsOverSSH() async throws {
        let dir = try #require(env["MS_TEST_DIR"])
        let (endpoint, login) = try credentials()
        let ssh = try await SSHSession.connect(to: endpoint, using: login)
        defer { ssh.close() }
        let home = try await ssh.run(#"printf '%s\n%s\n%s' "$CODEX_HOME" "$CLAUDE_CONFIG_DIR" "$PI_CODING_AGENT_DIR""#)
        try #require(URL(filePath: dir).lastPathComponent.hasPrefix(".moonship-check."))
        try #require(
            String(decoding: home, as: UTF8.self)
                == [dir + "/.codex", dir + "/.claude", dir + "/.pi/agent"].joined(separator: "\n"))
        let root = try await ssh.run(#"printf '%s' "${XDG_DATA_HOME:-$HOME/.local/share}""#)
        try #require([dir, dir + "/.local/share"].contains(String(decoding: root, as: UTF8.self)))
        let id = "203ae38f-2a08-4fa1-bb59-279b556d2353"
        for agent in SavedConversation.Program.allCases {
            let list = try await SavedConversation.recent(agent, on: ssh)
            try #require(list.count == 1)
            let item = list[0]
            #expect(item.title == "How does the sky look tonight?")
            #expect(item.project == "Observatory")
            var pages = [SavedConversation.Transcript]()
            try await item.read(on: ssh) { pages.append($0) }
            let page = try #require(pages.first)
            #expect(page.messages.map(\.role) == [.user, .assistant])
            #expect(page.messages.last?.text.hasPrefix("## Tonight") == true)
            #expect(!page.messages.contains { $0.text.contains("INTERNAL-FIXTURE-CONTENT") })
            #expect(!page.partial)
            guard case .open(let argv, let folder) = try await item.resumeRequest(for: page, on: ssh) else {
                Issue.record("Expected an argv for a fresh terminal")
                return
            }
            #expect(folder == dir + "/Projects/Observatory")
            let token = agent == .opencode ? "ses_123456789abcAbCdEfG1234567" : id
            #expect(
                argv == [
                    agent.rawValue, agent == .codex ? "resume" : agent == .claude ? "--resume" : "--session", token,
                ])
            if agent == .opencode {
                let database = URL(filePath: dir).appending(path: "legacy/opencode/opencode.db")
                let before = try Data(contentsOf: database)
                let base =
                    #"export XDG_DATA_HOME="$HOME/legacy"; exec python3 -I -S -c "#
                    + Shell.quote(ConversationReader.openCode)
                    + " opencode "
                let rows = try await ssh.run(base + "'' list")
                let legacy = try #require(SavedConversation.decodeList(rows, program: .opencode).first)
                let raw = try await ssh.run(base + Shell.quote(legacy.id) + " read")
                let previous = try legacy.decode(raw)
                #expect(previous.messages == page.messages)
                #expect(!String(decoding: raw, as: UTF8.self).contains("INTERNAL-FIXTURE-CONTENT"))
                #expect(try Data(contentsOf: database) == before)
            }
            if agent == .codex {
                let file = URL(filePath: dir).appending(
                    path: ".codex/sessions/2026/02/17/rollout-2026-02-17T19-22-13-" + id + ".jsonl")
                let watch = Task { try await item.read(on: ssh, follow: true) { pages.append($0) } }
                defer { watch.cancel() }
                let start = ContinuousClock.now
                while pages.count < 2 && ContinuousClock.now < start + .seconds(5) {
                    try await Task.sleep(for: .milliseconds(30))
                }
                try #require(pages.count == 2)
                let out = try FileHandle(forWritingTo: file)
                try out.seekToEnd()
                try out.write(
                    contentsOf: Data(
                        "\n{\"type\":\"event_msg\",\"payload\":{\"type\":\"assistant_internal\",\"message\":\"HIDDEN\"}}\n"
                            .utf8))
                try out.write(
                    contentsOf: Data(
                        "{\"type\":\"event_msg\",\"payload\":{\"type\":\"agent_message\",\"message\":\"New answer\"}}\n"
                            .utf8))
                try out.close()
                while pages.count < 3 && ContinuousClock.now < start + .seconds(8) {
                    try await Task.sleep(for: .milliseconds(30))
                }
                #expect(pages.last?.messages.last?.text == "New answer")
                #expect(pages.last?.messages.count == 3)
                watch.cancel()
                _ = try? await watch.value
                // Even with the same path, title and session ID, a replaced
                // file must not authorize starting a new program.
                try Data(contentsOf: file).write(to: file, options: .atomic)
                do {
                    _ = try await item.resumeRequest(for: page, on: ssh)
                    Issue.record("Accepted a replaced conversation")
                } catch is BridgeFailure {}
            }
        }
        try await ssh.probe()
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func previewAndInstallForIsolatedAgent() async throws {
        let dir = try #require(env["MS_TEST_DIR"])
        let (endpoint, login) = try credentials()
        let session = try await SSHSession.connect(to: endpoint, using: login)
        defer { session.close() }
        // Fail closed before even reading agent status on another account.
        let home = try await session.run(
            #"printf '%s\n%s\n%s\n%s' "$HOME" "$CODEX_HOME" "$CLAUDE_CONFIG_DIR" "$MOONSHIP_RUNTIME_DIR""#)
        try #require(
            String(decoding: home, as: UTF8.self)
                == [dir, dir + "/.codex", dir + "/.claude", dir + "/run"].joined(separator: "\n"))
        func codex() async throws -> AgentSetup.Status {
            let records = try await AgentSetup.status(on: session)
            return try #require(records.first { $0.program == .codex })
        }
        let before = try await codex()
        try #require(before.skill == .missing && before.hook == .missing)
        let plan = try await AgentSetup.preview(.codex, .setup, on: session)
        try #require(plan.steps.allSatisfy { $0.path.hasPrefix(dir + "/") })
        #expect(plan.steps.map(\.change) == [.create, .add])
        #expect(try await codex() == before)
        var active = 0
        await #expect(throws: BridgeFailure.disconnected) {
            _ = try await plan.apply(on: session) {
                active += 1
                return active < 2
            }
        }
        #expect(try await codex() == before)
        let other = try await SSHSession.connect(to: endpoint, using: login)
        defer { other.close() }
        await #expect(throws: BridgeFailure.disconnected) {
            _ = try await plan.apply(on: other) { true }
        }
        let pi = try await AgentSetup.preview(.pi, .setup, on: session)
        #expect(pi.steps.count == 1)
        let notes = try await plan.apply(on: session) { true }
        #expect(notes.contains("/hooks"))
        let result = try await codex()
        #expect(result.skill == .current && result.hook == .current)
        // Pi shares this skill. The original preview became stale.
        await #expect(throws: BridgeFailure.self) {
            _ = try await pi.apply(on: session) { true }
        }
        let remove = try await AgentSetup.preview(.codex, .remove, on: session)
        #expect(remove.steps.map(\.change) == [.remove, .remove])
        _ = try await remove.apply(on: session) { true }
        let end = try await codex()
        #expect(end.skill == .missing && end.hook == .missing)
    }

    @Test(
        .enabled(
            if: env["MS_TEST_MUX_BIN"].map { FileManager.default.isExecutableFile(atPath: $0 + "/mosh-server") } == true
        )) @MainActor
    func moshRoamingKeepsOrderAndRejectsInputWhileSuspended() async throws {
        let (endpoint, login) = try credentials()
        let first = try await SSHSession.connect(to: endpoint, using: login)
        defer { first.close() }
        let clock = ContinuousClock()
        let start = clock.now
        let shell = """
            stty -echo
            printf 'READY'
            IFS= read -r first
            printf '\\nfirst-%s\\n' "$first"
            IFS= read -r second
            printf '\\nsecond-%s\\n' "$second"
            sleep 0.2
            """
        let pipe = try await MoshPipe.open(on: first, command: shell, columns: 92, rows: 32)
        let timeout = Task {
            try? await Task.sleep(for: .seconds(10))
            if !Task.isCancelled { pipe.close() }
        }
        defer {
            timeout.cancel()
            pipe.close()
        }
        var output = Data()
        var stage = 0
        for try await event in pipe.output {
            guard case .bytes(let bytes) = event else { continue }
            output.append(bytes)
            let text = String(decoding: output, as: UTF8.self)
            if stage == 0, text.contains("READY") {
                print("Mosh • first display \(start.duration(to:clock.now))")
                stage = 1
                for part in ["hé", "llo", "-42", "\r"] { try pipe.writeInput(Data(part.utf8)) }
            } else if stage == 1, text.contains("first-héllo-42") {
                stage = 2
                first.close()
                pipe.setBackground(true)
                #expect(!pipe.active)
                #expect(throws: BridgeFailure.disconnected) { try pipe.writeInput(Data("NEVER".utf8)) }
                let next = try await SSHSession.connect(to: endpoint, using: login)
                defer { next.close() }
                #expect(pipe.matches(next))
                let wake = clock.now
                pipe.setBackground(false)
                for _ in 0..<100 where !pipe.active { try await Task.sleep(for: .milliseconds(10)) }
                #expect(pipe.active)
                print("Mosh • resume \(wake.duration(to:clock.now))")
                pipe.resize(columns: 72, rows: 27, width: 440, height: 350)
                try pipe.writeInput(Data("Duo\r".utf8))
            } else if stage == 2, text.contains("second-Duo") {
                stage = 3
            }
        }
        #expect(stage == 3, "Mosh output \(String(decoding:output,as:UTF8.self).prefix(1500))")
        #expect(!String(decoding: output, as: UTF8.self).contains("NEVER"))
    }

    @Test(
        .enabled(if: env["MS_TEST_MUX_BIN"] != nil && env["MS_TEST_DIR"] != nil),
        arguments: Multiplexer.allCases.filter { program in
            guard let bin = env["MS_TEST_MUX_BIN"] else { return true }
            return program != .herdr || FileManager.default.isExecutableFile(atPath: bin + "/herdr")
        }) @MainActor
    func multiplexerReattach(program: Multiplexer) async throws {
        let (endpoint, login) = try credentials()
        let controller = try await SSHSession.connect(to: endpoint, using: login)
        defer { controller.close() }
        let fixture = try MuxFixture(program)
        do {
            let link = try await SSHSession.connect(to: endpoint, using: login)
            try await fixture.start(on: link, create: true)
            for _ in 0..<24 {
                if try await fixture.list(controller).contains(fixture.sessionName) { break }
                try await Task.sleep(for: .milliseconds(100))
            }
            #expect(try await fixture.list(controller).contains(fixture.sessionName))
            try await link.probe()
            let active = try #require(fixture.pipe)
            #expect(throws: BridgeFailure.overflow) { try active.writeInput(Data(repeating: 65, count: (2 << 20) + 1)) }
            #expect(active.active)
            let tabs = try await fixture.tabs(controller)
            let initial = try #require(tabs.first)
            #expect(initial.active)
            _ = try await controller.run(fixture.prefix + program.select(nil, in: fixture.sessionName))
            try await Task.sleep(for: .milliseconds(220))
            #expect(try await fixture.tabs(controller).count == 2)
            _ = try await controller.run(fixture.prefix + program.select(initial, in: fixture.sessionName))
            link.close()
            await link.waitUntilClosed()
            try await Task.sleep(for: .milliseconds(120))
            let next = try await SSHSession.connect(to: endpoint, using: login)
            defer { next.close() }
            try await fixture.start(on: next, create: false)
            try await Task.sleep(for: .milliseconds(200))
            #expect(fixture.pipe?.active == true)
            let after = try await fixture.tabs(controller)
            #expect(after.count == 2)
            #expect(after.first(where: \.active)?.id == initial.id)
            await fixture.cleanup(controller)
        } catch {
            print(
                "Mux • \(program.rawValue) \(String(decoding:fixture.terminal.prefix(220),as:UTF8.self).debugDescription)"
            )
            await fixture.cleanup(controller)
            throw error
        }
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) func wrongHostRefused() async throws {
        var (endpoint, credential) = try credentials()
        let pinned = endpoint.fingerprints[0]
        endpoint.fingerprints = ["SHA256:bad"]
        do {
            let unexpected = try await SSHSession.connect(to: endpoint, using: credential)
            unexpected.close()
            Issue.record("Connected with a different host key")
        } catch {
            #expect(error as? BridgeFailure == .hostKey(pinned))
        }
    }

    @Test(.enabled(if: env["MS_TEST_SIMULATOR"] != nil && env["MS_TEST_DIR"] != nil)) @MainActor
    func replacementChecksAccountAndKeeperBeforeMovingSubscriptions() async throws {
        let original = try await Link.connect()
        defer { original.stop() }
        let (endpoint, login) = try credentials()
        let account = original.session.account
        #expect(original.session.hasSingleChannel)
        let other = try await original.session.open(.files)
        #expect(!original.session.hasSingleChannel)
        other.close()
        try await original.wait { original.session.hasSingleChannel }
        let greeting = try #require(original.client.greeting)
        let badAccount = SSHSession.Account(user: "another", fingerprint: account.fingerprint)
        await #expect(throws: BridgeFailure.changedDevice) {
            try await PreparedBridge.open(
                routes: [endpoint], credential: login, matching: badAccount, greeting: greeting)
        }
        var bytes = Data("MOONBR01".utf8) + greeting.device + greeting.keeper
        bytes[35] ^= 1
        let replaced = try Greeting(bytes)
        await #expect(throws: BridgeFailure.changedKeeper) {
            try await PreparedBridge.open(routes: [endpoint], credential: login, matching: account, greeting: replaced)
        }
        let activeFile = try await original.session.open(.files)
        defer { activeFile.close() }
        await #expect(throws: BridgeFailure.changedKeeper) {
            try await PreparedBridge.borrowing(original.session, on: endpoint, greeting: replaced)
        }
        #expect(original.client.ready && activeFile.active && original.session.active)
        var unverified = endpoint
        unverified.fingerprints = []
        await #expect(throws: BridgeFailure.changedDevice) {
            try await PreparedBridge.borrowing(original.session, on: unverified, greeting: greeting)
        }
        let borrowed = try await PreparedBridge.borrowing(original.session, on: endpoint, greeting: greeting)
        #expect(borrowed.session === original.session && borrowed.bridge.ready && borrowed.bridge.sentBytes == 9)
        #expect(await original.session.responds(withinMilliseconds: 800))
        #expect(activeFile.active && original.client.ready)
        borrowed.pipe.close()
        try await original.session.probe()
        #expect(activeFile.active && original.client.ready)
        let next = try await PreparedBridge.open(
            routes: [endpoint], credential: login, matching: account, greeting: greeting)
        let bridge = next.bridge
        #expect(original.client.ready && bridge.ready && bridge.unacknowledgedWrites == 0)
        #expect(bridge.sentBytes == 9)  // Only the ping, no focus or input.
        let waiting = try await PreparedBridge.open(
            routes: [endpoint], credential: login, matching: account, greeting: greeting)
        await #expect(throws: BridgeFailure.changedKeeper) {
            try await waiting.refreshed(matching: account, greeting: replaced, afterLossOf: 1)
        }
        #expect(!waiting.session.active)
        let active = try await next.refreshed(matching: account, greeting: greeting, afterLossOf: 1)
        #expect(active.reusedLogin && active.authenticatedMs == 0)
        #expect(active.session === next.session && active.pipe === next.pipe && active.bridge === bridge)
        var sidebar: Sidebar?
        var callbacks = 0
        let runner = Task {
            try await bridge.run(next.pipe, device: greeting.device, keeper: greeting.keeper) { _ in
                callbacks += 1
                try bridge.subscribe(.sidebar) { result in
                    if case .success(.sidebar(let latest)) = result { sidebar = latest }
                }
            }
        }
        defer {
            bridge.close()
            next.session.close()
            runner.cancel()
        }
        try await original.wait { sidebar != nil }
        #expect(callbacks == 1 && sidebar == original.sidebar)
        #expect(bridge.ready && original.client.ready)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func twoViewersTradeSizeOnlyOnInputAndReturnItOnHideOrDisconnect() async throws {
        let phone = try await Link.connect()
        defer { phone.stop() }
        guard case .opened(let id) = try await phone.client.request(.open(["/bin/cat"], "")) else {
            Issue.record("Cannot open a shared terminal")
            return
        }
        try phone.watch(id)
        let desk = try await Link.connect()
        defer { desk.stop() }
        let wide = WindowSize(columns: 164, rows: 57, cellWidth: 9, cellHeight: 17, colors: [0xffffff, 0, 0xaaff00])
        let cover = WindowSize(columns: 45, rows: 27, cellWidth: 24, cellHeight: 45, colors: [0xffffff, 0, 0xaaff00])
        func fitted(_ size: WindowSize) -> Bool {
            phone.grid?.columns == size.columns && phone.grid?.rows == size.rows
        }
        try desk.client.present(id, size: wide, claim: true)
        try await phone.wait { fitted(wide) }
        try phone.client.present(id, size: cover, claim: true)
        try await phone.wait { fitted(cover) }
        try phone.client.present(id, size: nil)
        try await phone.wait { fitted(wide) }
        try phone.client.present(id, size: cover)
        // A completed query on the same connection orders the passive
        // offer before our check. It must leave the desktop in control.
        _ = try await phone.client.request(.text(id))
        #expect(fitted(wide))
        #expect(!phone.client.usesLegacySizing && !desk.client.usesLegacySizing)
        try phone.client.present(id, size: cover, claim: true)
        try await phone.wait { fitted(cover) }
        try desk.client.present(id, size: wide, claim: true)
        try await phone.wait { fitted(wide) }
        desk.stop()
        try await phone.wait { fitted(cover) }
        #expect(try await phone.client.request(.close(id, [])) == .done)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func realBridge() async throws {
        let start = ContinuousClock.now
        let link = try await Link.connect()
        defer { link.stop() }
        let connected = ContinuousClock.now
        let client = link.client
        #expect(link.sidebar?.rows.isEmpty == true)
        guard case .opened(let id) = try await client.request(.open(["/bin/cat"], "")) else {
            Issue.record("Did not open a Terminal")
            return
        }
        try link.watch(id)
        try await link.wait { link.first != nil && link.output.count >= link.snapshot && link.facts[id] != nil }
        #expect(try await client.request(.rename(id, "Build ★")) == .done)
        #expect(try await client.request(.pin(id, true)) == .done)
        #expect(try await client.request(.resize(id, 72, 20, 8, 16, [0xffffff, 0, 0x55aaff])) == .done)
        try await link.wait { link.facts[id]?.name == "Build ★" && link.sidebar?.pins.contains(id) == true }
        let times = try await echoes(link, id)
        #expect(try await client.request(.text(id)) != .text(""))
        guard case .match(let found) = try await client.request(.find(id, "saturn", .init(.max, .max), true)) else {
            Issue.record("Find failed")
            return
        }
        let match = try #require(found)
        #expect(try await client.request(.copy(id, match.first, match.last, 0)) == .text("saturn"))
        guard case .scroll(_, _, let end, _) = try await client.request(.scroll(id, 0)) else {
            Issue.record("No history")
            return
        }
        #expect(end > 0)
        guard case .opened(let other) = try await client.request(.beside(id, .right, "")) else {
            Issue.record("No Split")
            return
        }
        #expect(try await client.request(.divide(id, .right, 440000)) == .done)
        #expect(try await client.request(.balance(id)) == .done)
        #expect(try await client.request(.tab(other, 0)) == .done)
        #expect(try await client.request(.join(other, id, .down)) == .done)
        #expect(try await client.request(.close(other, [])) == .done)
        try await agentConversation(client, parent: id)
        let greeting = try #require(client.greeting)
        link.stop()
        let reconnect = ContinuousClock.now
        let next = try await Link.connect(again: greeting, attach: id)
        defer { next.stop() }
        try await next.wait { next.first != nil && next.output.count >= next.snapshot }
        let restored = ContinuousClock.now
        #expect(next.sidebar?.ordered == [id])
        #expect(next.output.range(of: Data("saturn".utf8)) != nil)
        #expect(try await next.client.request(.close(id, [])) == .done)
        print(
            "timing • SSH to first Sidebar \(connected-start), echo p50 \(times[16]), p95 \(times[30]), new SSH to same screen \(restored-reconnect)"
        )
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil && env["MS_TEST_RELAY"] != nil))
    func delayedFileTransfer() async throws {
        var (endpoint, credential) = try credentials()
        endpoint.port = try #require(Int(env["MS_TEST_RELAY"] ?? ""))
        let session = try await SSHSession.connect(to: endpoint, using: credential)
        defer { session.close() }
        let files = FileManager.default
        let base = URL(fileURLWithPath: try #require(env["MS_TEST_DIR"])).appending(component: UUID().uuidString)
        let remote = base.appending(component: "remote")
        try files.createDirectory(at: remote, withIntermediateDirectories: true)
        defer { try? files.removeItem(at: base) }
        let source = base.appending(component: "local")
        let copy = base.appending(component: "download")
        try Data().write(to: source)
        let file = try FileHandle(forWritingTo: source)
        for byte in UInt8.min...UInt8.max {
            try file.write(contentsOf: Data(repeating: byte, count: 32768))
        }
        try file.write(contentsOf: Data("✓".utf8))
        try file.close()
        let selected = try await FileUpload.inspect(source)
        let sent = ContinuousClock.now
        let path = try await session.upload(selected, folder: remote.path)
        let upload = sent.duration(to: .now)
        let entry = try #require(try await session.files(in: remote.path).1.first)
        #expect(entry.path == path && entry.size == UInt64(selected.size))
        let received = ContinuousClock.now
        try await session.download(entry, to: copy)
        let download = received.duration(to: .now)
        #expect(files.contentsEqual(atPath: source.path, andPath: copy.path))
        print(
            "transfer • \(selected.size) bytes each way, \(env["MS_TEST_LATENCY"] ?? "?") ms RTT, upload \(upload), download \(download)"
        )
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil && env["MS_TEST_RELAY"] != nil)) @MainActor
    func delayedRestore() async throws {
        let port = try #require(Int(env["MS_TEST_RELAY"] ?? ""))
        let link = try await Link.connect()
        defer { link.stop() }
        let greeting = try #require(link.client.greeting)
        guard case .opened(let id) = try await link.client.request(.open(["/bin/cat"], "")) else {
            throw BridgeFailure.malformed
        }
        try link.watch(id)
        try await link.wait { link.first != nil && link.output.count >= link.snapshot }
        let sentinel = Data("single-instance\n".utf8)
        try link.client.write(to: id, sentinel)
        try await link.wait { link.output.range(of: sentinel.dropLast()) != nil }
        func ms(_ interval: Duration) -> Int {
            let c = interval.components
            return Int(c.seconds * 1000 + c.attoseconds / 1_000_000_000_000_000)
        }
        var sequential = [Int]()
        var combined = [Int]()
        for attempt in 0..<5 {
            for early in attempt.isMultiple(of: 2) ? [false, true] : [true, false] {
                let start = ContinuousClock.now
                let test = try await Link.connect(again: greeting, attach: early ? id : nil, relay: port)
                defer { test.stop() }
                if !early { try test.watch(id) }
                try await test.wait { test.first != nil && test.output.count >= test.snapshot }
                let restored = ContinuousClock.now
                let hello = try #require(test.receivedGreeting)
                #expect(test.sidebar?.ordered == [id])
                #expect(test.output.range(of: sentinel.dropLast()) != nil)
                let post = ms(restored - hello)
                if early { combined.append(post) } else { sequential.append(post) }
                print(
                    "restore • \(early ? "combined" : "sequential") SSH-to-screen \(ms(restored-start)) ms, greeting-to-screen \(post) ms"
                )
            }
        }
        #expect(try await link.client.request(.close(id, [])) == .done)
        print(
            "median • \(env["MS_TEST_LATENCY"] ?? "") ms added RTT, post-greeting \(sequential.sorted()[2]) ms sequential vs \(combined.sorted()[2]) ms combined"
        )
    }

    @MainActor private func agentConversation(_ client: Bridge, parent: TerminalID) async throws {
        func result(_ receipt: String, expected: Turn.State) async throws -> Turn {
            for _ in 0..<120 {
                if case .turns(let history) = try await client.request(.history(receipt)),
                    let turn = history.last, turn.state == expected
                {
                    return turn
                }
                try await Task.sleep(for: .milliseconds(40))
            }
            throw BridgeFailure.timeout
        }
        guard case .text(let available) = try await client.request(.programs) else { throw BridgeFailure.malformed }
        #expect(available.contains("orbit-check\tavailable"))
        let msg = Request.ask(
            parent: parent, agent: "orbit-check", model: "", task: false, text: "Ask for a color", key: "first-1")
        guard case .turns(let sent) = try await client.request(msg), let first = sent.first else {
            throw BridgeFailure.malformed
        }
        guard case .turns(let again) = try await client.request(msg) else { throw BridgeFailure.malformed }
        #expect(again.first?.id == first.id)
        let waiting = try await result(first.id, expected: .needsInput)
        #expect(waiting.answer == "Which color?" && !waiting.task)
        guard case .turns(let inbox) = try await client.request(.inbox(parent)) else { throw BridgeFailure.malformed }
        #expect(inbox.contains(waiting))
        let pausedMessage = Request.ask(
            parent: parent, agent: "@\(first.terminal)", model: "", task: true, text: "Wait for color", key: "paused")
        guard case .turns(let pending) = try await client.request(pausedMessage), let paused = pending.first else {
            throw BridgeFailure.malformed
        }
        #expect(paused.state == .paused && paused.task)
        guard case .turns(let removed) = try await client.request(.cancel(parent, paused.id, true)),
            let recalled = removed.first
        else {
            throw BridgeFailure.malformed
        }
        #expect(recalled.state == .cancelled && recalled.question == "Wait for color")
        #expect(recalled.id == paused.id && !recalled.ran)
        await #expect(throws: BridgeFailure.self) { try await client.request(.cancel(parent, first.id, true)) }
        _ = try await client.request(.reply(parent, first.id, "Indigo", "second"))
        let answer = try await result(first.id, expected: .answered)
        #expect(answer.answer.contains("ask") && answer.answer.contains("Indigo"))
        #expect(answer.terminal == first.terminal)
        #expect(try await client.request(.collected(answer.id)) == .turns([]))
        let follow = Request.ask(
            parent: parent, agent: "@\(first.terminal)", model: "", task: true, text: "Confirm", key: "third")
        guard case .turns(let sentAgain) = try await client.request(follow), let second = sentAgain.first else {
            throw BridgeFailure.malformed
        }
        let last = try await result(second.id, expected: .answered)
        #expect(last.answer.contains("assign") && last.task)
        #expect(try await client.request(.close(first.terminal, [])) == .done)

        // From the mobile bridge, a visible tab remains addressable and a
        // human clarification still returns the answer to the opening agent.
        let tab = Request.askTab(
            parent: parent, agent: "orbit-check", model: "", task: true, text: "Ask for a color", key: "tab-one")
        guard case .turns(let initial) = try await client.request(tab), let job = initial.first else {
            throw BridgeFailure.malformed
        }
        let request = try await result(job.id, expected: .needsInput)
        guard case .turns(let overview) = try await client.request(.agentOverview),
            let preview = overview.first(where: { $0.id == job.id })
        else { throw BridgeFailure.malformed }
        #expect(preview.question == request.question && preview.key.isEmpty)
        #expect(!preview.folder.isEmpty && preview.folder == request.folder)
        #expect(preview.task && preview.state == .needsInput)
        #expect(try await client.request(.agentTurn(job.id)) == .turns([request]))
        let respond = Request.humanReply(parent, job.id, "Blue", "user-answered")
        guard case .turns(let reply) = try await client.request(respond), let next = reply.first else {
            throw BridgeFailure.malformed
        }
        let done = try await result(next.id, expected: .answered)
        #expect(done.isUser && done.task && done.terminal == job.terminal && done.unread)
        guard case .turns(let reports) = try await client.request(.inbox(parent)) else { throw BridgeFailure.malformed }
        #expect(reports.contains(done))
        guard case .turns(let repeated) = try await client.request(respond) else { throw BridgeFailure.malformed }
        #expect(repeated.first?.id == done.id)
        await #expect(throws: BridgeFailure.self) {
            try await client.request(.humanReply(parent, job.id, "Red", "second-user"))
        }
        let followUp = Request.continueConversation(
            parent: parent, receipt: done.id, task: false, text: "Check blue", key: "user-next")
        guard case .turns(let continued) = try await client.request(followUp),
            continued.count == 1, let nextTurn = continued.first
        else { throw BridgeFailure.malformed }
        #expect(nextTurn.isUser && !nextTurn.task && nextTurn.parent == parent && nextTurn.terminal == job.terminal)
        #expect(nextTurn.key == "user-next" && nextTurn.question == "Check blue")
        _ = try await result(nextTurn.id, expected: .answered)
        await #expect(throws: BridgeFailure.remote("the conversation has changed")) {
            try await client.request(
                .continueConversation(parent: parent, receipt: done.id, task: true, text: "Stale", key: "user-stale"))
        }
        guard case .turns(let retry) = try await client.request(followUp) else { throw BridgeFailure.malformed }
        #expect(retry.first?.id == nextTurn.id)
        #expect(try await client.request(.close(job.terminal, [])) == .done)
    }

    @MainActor private func echoes(_ link: Link, _ id: TerminalID) async throws -> [Duration] {
        var times = [Duration]()
        for n in 0..<32 {
            let token = Data("saturn-\(n)-✓".utf8)
            let started = ContinuousClock.now
            try link.client.write(to: id, token + Data([13]))
            try await link.wait { link.output.range(of: token) != nil && link.client.unacknowledgedWrites == 0 }
            times.append(ContinuousClock.now - started)
        }
        return times.sorted()
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func terminalAcceptsInputDuringLargeTransfer() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        guard case .opened(let id) = try await link.client.request(.open(["/bin/cat"], "")) else {
            throw BridgeFailure.malformed
        }
        try link.watch(id)
        try await link.wait { link.first != nil && link.output.count >= link.snapshot }
        let data = Data(repeating: 0x42, count: 32 << 20)
        let root = try #require(env["MS_TEST_DIR"])
        let session = link.session
        var sent = 0
        let transfer = Task {
            try await session.upload(data, name: "concurrent.bin", folder: root) { sent = $0 }
        }
        defer { transfer.cancel() }
        try await link.wait { sent > 0 }
        let initial = sent
        let samples = try await echoes(link, id)
        let after = sent
        let path = try await transfer.value
        #expect(sent == data.count)
        let received = try Data(contentsOf: URL(fileURLWithPath: path))
        let identical = received == data
        #expect(identical)
        #expect(try await link.client.request(.close(id, [])) == .done)
        print(
            "timing • 32 terminal echoes concurrent with SFTP from \(initial) to \(after) bytes, p50 \(samples[16]), p95 \(samples[30])"
        )
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil))
    func sftpRoundTrip() async throws {
        let (endpoint, credential) = try credentials()
        let session = try await SSHSession.connect(to: endpoint, using: credential)
        defer { session.close() }
        let dir = try #require(env["MS_TEST_DIR"])
        let (home, _) = try await session.files(in: ".")
        try #require(home == dir)
        let preview = Data("Isolated preview".utf8)
        let uploaded = try await session.upload(preview, name: "Preview.png")
        #expect(uploaded.hasPrefix(dir + "/.moonship-uploads/"))
        #expect(uploaded.hasSuffix("-Preview.png"))
        #expect(try await session.download(uploaded) == preview)
        let name = "Duo's 🛰️ file.bin"
        let bytes = Data((0..<(1_048_576 + 91)).map { UInt8(truncatingIfNeeded: $0) })
        let path = try await session.upload(bytes, name: name, folder: dir)
        let (root, items) = try await session.files(in: dir)
        #expect(root == dir)
        let file = try #require(items.first { $0.name == name })
        #expect(file.size == UInt64(bytes.count))
        #expect(file.path == path)
        #expect(file.permissions.map { $0 & 0o777 } == 0o600)
        let received = try await session.download(path)
        #expect(received == bytes)
        await #expect(throws: BridgeFailure.self) { try await session.upload(Data(), name: name, folder: dir) }
        await #expect(throws: BridgeFailure.overflow) { try await session.download(path, limit: 8) }
        #expect(try Data(contentsOf: URL(fileURLWithPath: path)) == bytes)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil))
    func editFileWithConflictAndPermissionChecks() async throws {
        let (endpoint, key) = try credentials()
        let session = try await SSHSession.connect(to: endpoint, using: key)
        defer { session.close() }
        let dir = try #require(env["MS_TEST_DIR"])
        let root = try await session.makeFolder("Today's draft 🇹🇷", in: dir)
        let fileManager = FileManager.default
        #expect(try fileManager.attributesOfItem(atPath: root)[.posixPermissions] as? Int == 0o700)
        await #expect(throws: BridgeFailure.self) { try await session.makeFolder("../no", in: dir) }
        await #expect(throws: BridgeFailure.self) { try await session.makeFolder(".", in: dir) }
        await #expect(throws: BridgeFailure.self) { try await session.makeFolder("Today's draft 🇹🇷", in: dir) }
        let bytes = Data("line one\r\n".utf8)
        let name = "Duo's file.txt"
        let path = try await session.upload(bytes, name: name, folder: root)
        try fileManager.setAttributes([.posixPermissions: 0o751], ofItemAtPath: path)
        let original = try await session.revision(of: path)
        #expect(original.matches(session))
        #expect(original.bytes == bytes)
        let edited = Data("Merhaba Dünya 🌙\r\n".utf8)
        try await session.replace(original, with: edited)
        let fresh = try await session.revision(of: path)
        #expect(fresh.bytes == edited)
        #expect(fresh.file.permissions.map { $0 & 0o777 } == 0o751)
        await #expect(throws: FileEditIssue.changed) { try await session.replace(original, with: Data()) }
        // Same length and mtime defeat metadata-only conflict checks.
        let replacement = Data(repeating: 65, count: edited.count)
        try replacement.write(to: URL(fileURLWithPath: path))
        let date = try #require(fresh.file.modified)
        try fileManager.setAttributes([.modificationDate: date], ofItemAtPath: path)
        #expect(try await session.revision(of: path).file == fresh.file)
        await #expect(throws: FileEditIssue.changed) { try await session.replace(fresh, with: bytes) }
        #expect(try await session.download(path) == replacement)
        let link = root + "/shortcut"
        try fileManager.createSymbolicLink(atPath: link, withDestinationPath: path)
        await #expect(throws: FileEditIssue.notRegular) { try await session.revision(of: link) }
        await #expect(throws: FileEditIssue.notRegular) { try await session.revision(of: root) }
        try fileManager.setAttributes([.posixPermissions: 0o400], ofItemAtPath: path)
        let readOnly = try await session.revision(of: path)
        await #expect(throws: FileEditIssue.permissions) { try await session.replace(readOnly, with: bytes) }
        let large = try await session.upload(
            Data(repeating: 97, count: RemoteRevision.limit + 1), name: "large", folder: root)
        await #expect(throws: FileEditIssue.tooLarge) { try await session.revision(of: large) }
        #expect(try !fileManager.contentsOfDirectory(atPath: root).contains { $0.hasSuffix(".part") })
        #expect(try await session.download(path) == replacement)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func reopenAPlainProjectAfterItsLastTerminalCloses() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let path = try #require(env["MS_TEST_DIR"]) + "/Ay ışığı"
        try FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: false)
        let client = link.client
        let catalog = try await client.addProject(path)
        let original = try #require(catalog.workspaces.first { $0.folder == path })
        let terminal = try await client.openProject(original.id)
        try await link.wait { link.facts[terminal]?.folder == path }
        #expect(try await client.request(.close(terminal, [])) == .done)
        try await link.wait { link.sidebar?.ordered.contains(terminal) == false }
        let updated = try await client.projects()
        let saved = try #require(updated.workspaces.first { $0.id == original.id })
        #expect(saved.terminals.isEmpty)
        let reopened = try await client.openProject(saved.id)
        try await link.wait { link.facts[reopened]?.folder == path }
        #expect(try await client.request(.close(reopened, [])) == .done)
    }

    @Test(.enabled(if: env["MS_TEST_PROJECTS"] == "1")) @MainActor
    func workspacesOfOneFolderKeepTheirOwnNameTerminalsAndBots() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let path = try #require(env["MS_TEST_DIR"]) + "/Shared"
        try FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: false)
        let catalog = try await client.addProject(path)
        let folder = try #require(catalog.workspaces.first { $0.folder == path })
        // Before 0.16 a folder had one workspace.
        guard catalog.named else { return }
        #expect(!folder.sharesFolder)
        let first = try await client.openProject(folder.id)
        guard case .opened(let second) = try await client.shareProject(folder.id, title: " Reading list ") else {
            throw BridgeFailure.malformed
        }
        try await link.wait { link.facts.values.filter { $0.folder == path }.count == 2 }
        let rows = try await client.projects().workspaces.filter { $0.folder == path }
        #expect(rows.map(\.name) == [folder.name, "Reading list"])
        #expect(rows.map(\.terminals) == [[first], [second]] && rows.allSatisfy(\.sharesFolder))
        #expect(rows.first?.id == folder.id)
        let shared = try #require(rows.last)
        let bots = try await client.addBot(
            in: shared.id, name: "Reader", agent: "local", instructions: "Read the next chapter")
        #expect(bots.bots.first { $0.name == "Reader" }?.workspace == shared.id)
        let moved = try await client.moveProject(shared.id, to: .review)
        #expect(moved.workspaces.filter { $0.folder == path }.map(\.stage) == [.doing, .review])
        // The computer compares names as a person does, and opens nothing.
        await #expect(throws: WorkspaceIssue.conflict) {
            try await client.shareProject(folder.id, title: "reading LIST")
        }
        #expect(link.facts.values.filter { $0.folder == path }.count == 2)
        for terminal in [first, second] {
            #expect(try await client.request(.close(terminal, [])) == .done)
        }
        try await link.wait { link.sidebar?.ordered.contains(second) == false }
        let again = try await client.openProject(shared.id)
        try await link.wait { link.facts[again]?.folder == path }
        let after = try await client.projects().workspaces.filter { $0.folder == path }
        #expect(after.map(\.terminals) == [[], [again]])
        #expect(try await client.request(.close(again, [])) == .done)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func aNewWorkspaceIsCalledAsWrittenAndStartsWhereTheProjectGoesOn() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let path = try #require(env["MS_TEST_DIR"]) + "/Named " + UUID().uuidString
        let commit = "git -c user.name=Test -c user.email=fixture@example.invalid commit -q --allow-empty -m "
        _ = try await link.session.run(
            "git init -q -b main -- " + Shell.quote(path) + " && cd " + Shell.quote(path) + " && " + commit + "First"
                + " && git switch -q -c trial && " + commit + "Second")
        let added = try await client.addProject(path)
        let item = try #require(added.workspaces.first { $0.folder == path })
        let project = try await client.workspaces(in: item, named: added.named)
        #expect(project.bases.first?.name == "trial" && project.bases.first?.current == true)
        #expect(project.bases.filter(\.main).map(\.name) == (added.named ? ["main"] : []))
        let base = try #require(project.bases.first(where: \.main) ?? project.bases.first)
        let title = "Read the docs, twice"
        guard case .opened(let terminal) = try await client.newWorkspace(title, in: project, from: base) else {
            throw BridgeFailure.malformed
        }
        let list = try await client.projects()
        let child = try #require(list.workspaces.first { $0.terminals.contains(terminal) })
        #expect(child.branch == "ms/read-the-docs-twice" && child.root == path)
        #expect(child.name == (added.named ? title : child.branch))
        let names = WorkspaceNames(list.workspaces, root: path)
        #expect(names.problem("read the docs twice", sharing: false) == .conflict)
        let log = try await link.session.run("cd " + Shell.quote(child.folder) + " && git log --format=%s")
        #expect(String(decoding: log, as: UTF8.self) == (added.named ? "First\n" : "Second\nFirst\n"))
        #expect(try await client.request(.close(terminal, [])) == .done)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func aBoardMoveReachesAnotherViewerWithoutAnOpenTerminal() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let path = try #require(env["MS_TEST_DIR"]) + "/Board"
        try FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: false)
        let initial = try await link.client.addProject(path)
        let workspace = try #require(initial.workspaces.first { $0.folder == path })
        #expect(workspace.stage == .doing)
        let other = try await Link.connect(again: link.client.greeting)
        defer { other.stop() }
        try await other.wait { (other.sidebar?.projectsRevision ?? 0) > 0 }
        let version = other.sidebar?.projectsRevision
        let moved = try await link.client.moveProject(workspace.id, to: .review)
        #expect(moved.workspaces.first { $0.id == workspace.id }?.stage == .review)
        try await other.wait { other.sidebar?.projectsRevision != version }
        let saved = try await other.client.projects()
        let current = try #require(saved.workspaces.first { $0.folder == path })
        #expect(current.stage == .review && current.terminals.isEmpty && current.issue.isEmpty)
        let result = try await other.client.forgetProject(current.id)
        #expect(!result.workspaces.contains { $0.folder == path })
        #expect(FileManager.default.fileExists(atPath: path))
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func aProjectSelectionCannotLaunchOnAReplacementConnection() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let path = try #require(env["MS_TEST_DIR"]) + "/Scope"
        try FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: false)
        let catalog = try await link.client.addProject(path)
        let selected = try #require(catalog.workspaces.first { $0.folder == path })
        let other = try await Link.connect(again: link.client.greeting)
        defer { other.stop() }
        await #expect(throws: WorkspaceIssue.changed) {
            try await other.client.openProject(selected.id)
        }
        let current = try await other.client.projects()
        #expect(current.workspaces.first { $0.folder == path }?.terminals.isEmpty == true)
    }

    @MainActor private func githubFixture(_ link: Link) async throws -> ProjectWorkspace {
        let home = try #require(env["MS_TEST_DIR"])
        let executable = try await link.session.run("command -v gh")
        try #require(String(decoding: executable, as: UTF8.self) == home + "/.local/bin/gh\n")
        let path = home + "/GitHub " + UUID().uuidString
        _ = try await link.session.run(
            "git init -q -b main -- " + Shell.quote(path) + " && cd " + Shell.quote(path)
                + " && git remote add origin https://github.com/team/Orbit.git")
        let catalog = try await link.client.addProject(path)
        return try #require(catalog.workspaces.first { $0.folder == path })
    }

    @Test(.enabled(if: env["MS_TEST_PROJECTS"] == "1")) @MainActor
    func stagedCommitChecksTheActualIndexAndSkipsWorkingEdits() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let home = try #require(env["MS_TEST_DIR"])
        try #require(URL(filePath: home).lastPathComponent.hasPrefix(".moonship-check."))
        let path = home + "/Local work " + UUID().uuidString
        let cd = "cd " + Shell.quote(path) + " && "
        _ = try await link.session.run(
            "git init -q -b main -- " + Shell.quote(path) + " && " + cd
                + "git config user.name Test && git config user.email fixture@example.invalid"
                + " && echo first > Guide && git add Guide")
        let project = try await client.addProject(path)
        let row = try #require(project.workspaces.first { $0.folder == path })
        let terminal = try await client.openProject(row.id)
        let first = try await client.previewCommit(terminal: terminal, in: path)
        #expect(first.paths == ["Guide"] && first.head.isEmpty && first.branch == "main")
        let other = try await Link.connect()
        defer { other.stop() }
        await #expect(throws: CommitIssue.changed) {
            try await other.client.commit(first, message: "Wrong link", terminal: terminal, in: path)
        }
        _ = try await link.session.run(cd + "echo second > Guide && git add Guide && echo third > Guide")
        await #expect(throws: CommitIssue.changed) {
            try await client.commit(first, message: "Changed index", terminal: terminal, in: path)
        }
        let review = try await client.previewCommit(terminal: terminal, in: path)
        #expect(review.paths == ["Guide"] && review.head.isEmpty)
        let message = "Add tour guide"
        _ = try await client.commit(review, message: message, terminal: terminal, in: path)
        let result = try await link.session.run(cd + "git log -1 --format=%s && git show HEAD:Guide && cat Guide")
        #expect(String(decoding: result, as: UTF8.self) == "Add tour guide\nsecond\nthird\n")
        await #expect(throws: CommitIssue.changed) {
            try await client.commit(review, message: message, terminal: terminal, in: path)
        }
        #expect(try await client.request(.close(terminal, [])) == .done)
    }

    @Test(.enabled(if: env["MS_TEST_PROJECTS"] == "1")) @MainActor
    func newWorkspaceFromAClosedProjectLinksOnlyTheNewCheckout() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let item = try await githubFixture(link)
        let root = "cd " + Shell.quote(item.folder)
        _ = try await link.session.run(
            root + " && echo initial > App && git add App"
                + " && git -c user.name=Test -c user.email=fixture@example.invalid commit -qm First"
                + " && git branch baseline")
        let tasks = try await client.github(item.id)
        let issue = try #require(tasks.items.first { $0.number == 5 })
        #expect(item.isGit)
        let project = try await client.workspaces(in: item, linking: (issue, tasks))
        let base = try #require(project.bases.first { $0.name == "baseline" })
        let listed = try await client.projects()
        #expect(listed.workspaces.first { $0.id == item.id }?.terminals.isEmpty == true)
        let other = try await Link.connect()
        defer { other.stop() }
        await #expect(throws: WorkspaceIssue.changed) { try await other.client.workspaces(in: item) }
        await #expect(throws: WorkspaceIssue.changed) {
            try await other.client.newWorkspace("Issue 5", in: project, from: base)
        }
        guard case .opened(let terminal) = try await client.newWorkspace("Issue 5", in: project, from: base) else {
            throw BridgeFailure.malformed
        }
        let catalog = try await client.projects()
        let child = try #require(catalog.workspaces.first { $0.terminals.contains(terminal) })
        #expect(child.issue == tasks.reference(issue) && child.branch == "ms/issue-5")
        #expect(catalog.workspaces.first { $0.id == item.id }?.issue.isEmpty == true)
        #expect(try await client.github(item.id).items.contains(issue))
        _ = try await link.session.run(root + " && git remote set-url origin https://github.com/team/Other.git")
        await #expect(throws: WorkspaceIssue.repositoryChanged) {
            try await client.newWorkspace("Stale", in: project, from: base)
        }
        #expect(try await client.request(.close(terminal, [])) == .done)
    }

    @Test(.enabled(if: env["MS_TEST_PROJECTS"] == "1")) @MainActor
    func linkingAnIssueOnTheComputerKeepsGitHubAndBoardStateIndependent() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let item = try await githubFixture(link)
        let tasks = try await client.github(item.id)
        #expect(tasks.repo == "team/Orbit")
        let issue = try #require(tasks.items.first { $0.number == 5 })
        let pr = try #require(tasks.items.first { $0.number == 8 })
        #expect(issue.kind == .issue && issue.state == .open && issue.author == "scout")
        #expect(pr.kind == .pr && pr.state == .draft && pr.url.absoluteString == "https://github.com/team/Orbit/pull/8")
        let linked = try await client.linkProject(issue, in: tasks)
        let card = try #require(linked.workspaces.first { $0.id == item.id })
        #expect(card.issue == "team/Orbit#5" && card.stage == .doing)
        _ = try await client.moveProject(item.id, to: .done)
        let later = try await client.github(item.id)
        #expect(later.items.first { $0.number == 5 }?.state == .open)
        let cleared = try await client.unlinkProject(item.id)
        #expect(cleared.workspaces.first { $0.id == item.id }?.issue == "")
    }

    @Test(.enabled(if: env["MS_TEST_PROJECTS"] == "1")) @MainActor
    func aManualBotRunsStandingInstructionsAndKeepsHistoryWhenItsTerminalCloses() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let home = try #require(env["MS_TEST_DIR"])
        let path = home + "/Notebook"
        try FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: false)
        let catalog = try await client.addProject(path)
        try #require(catalog.agents.contains("local"))
        let item = try #require(catalog.workspaces.first { $0.folder == path })
        let saved = try await client.addBot(
            in: item.id, name: "Scout", agent: "local", instructions: "Read the local notes.")
        let bot = try #require(saved.bots.first { $0.name == "Scout" })
        #expect(bot.workspace == item.id && bot.interval == .manual && bot.status == .idle)
        #expect(bot.terminal == 0 && bot.next == 0)
        let first = try await client.runBot(bot)
        try await link.wait { link.facts[first]?.folder == path }
        let answer = try await botResult(link, id: bot.id, status: .answered)
        #expect(answer.terminal == first)
        #expect(try await client.runBot(answer, message: "Which folder?") == first)
        let updated = try await botResult(link, id: bot.id, status: .answered)
        #expect(updated.terminal == first)
        #expect(try await client.request(.close(first, [])) == .done)
        try await link.wait { link.sidebar?.ordered.contains(first) == false }
        let history = try await client.botHistory(updated)
        #expect(history.map(\.role) == [.user, .assistant, .user, .assistant])
        #expect(history[1].text.contains("The notes are ready."))
        #expect(history.last?.text.contains("Reading Notebook in ask mode.") == true)
    }

    @MainActor private func botResult(_ link: Link, id: ProjectID, status: ProjectBot.Status) async throws -> ProjectBot
    {
        let deadline = ContinuousClock.now + .seconds(6)
        while ContinuousClock.now < deadline {
            let snapshot = try await link.client.projects()
            if let bot = snapshot.bots.first(where: { $0.id == id }), bot.status == status { return bot }
            try await Task.sleep(for: .milliseconds(30))
        }
        throw BridgeFailure.timeout
    }

    @Test(.enabled(if: env["MS_TEST_PROJECTS"] == "1")) @MainActor
    func changingStandingInstructionsPausesAnOptedInSchedule() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let path = try #require(env["MS_TEST_DIR"]) + "/Routine"
        try FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: false)
        let catalog = try await client.addProject(path)
        let item = try #require(catalog.workspaces.first { $0.folder == path })
        let saved = try await client.addBot(
            in: item.id, name: "Reader", agent: "local", instructions: "Read the local notes.")
        let bot = try #require(saved.bots.first { $0.name == "Reader" })
        let planned = try await client.scheduleBot(bot, interval: .daily)
        let active = try #require(planned.bots.first { $0.id == bot.id })
        #expect(active.interval == .daily && active.next > UInt64(Date().timeIntervalSince1970))
        #expect(active.terminal == 0)
        let updated = try await client.editBot(
            active, name: "Reading list", agent: "local", instructions: "Read the local notes. Summarize them.")
        let edited = try #require(updated.bots.first { $0.id == bot.id })
        #expect(edited.interval == .manual && edited.next == 0)
        #expect(edited.name == "Reading list" && edited.instructions.hasSuffix("Summarize them."))
        let result = try await client.removeBot(edited)
        #expect(!result.bots.contains { $0.id == bot.id })
        #expect(result.workspaces.contains { $0.id == item.id })
    }

    @Test(.enabled(if: env["MS_TEST_PROJECTS"] == "1")) @MainActor
    func aStaleBotSnapshotCannotChangeOrRunAnotherViewersEditedBot() async throws {
        let first = try await Link.connect()
        defer { first.stop() }
        let second = try await Link.connect()
        defer { second.stop() }
        let path = try #require(env["MS_TEST_DIR"]) + "/Readings"
        try FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: false)
        let catalog = try await first.client.addProject(path)
        let item = try #require(catalog.workspaces.first { $0.folder == path })
        let saved = try await first.client.addBot(
            in: item.id, name: "Observer", agent: "local", instructions: "Read the local notes.")
        let shown = try #require(saved.bots.first { $0.workspace == item.id })
        let other = try await second.client.projects()
        let editing = try #require(other.bots.first { $0.name == shown.name })
        _ = try await second.client.editBot(editing, name: "Observer", agent: "local", instructions: "Which folder?")
        let changed = BridgeFailure.remote("This bot has changed. Refresh Bots and review it before trying again.")
        await #expect(throws: changed) { try await first.client.scheduleBot(shown, interval: .daily) }
        await #expect(throws: changed) {
            try await first.client.editBot(shown, name: "Edited", agent: "local", instructions: shown.instructions)
        }
        await #expect(throws: changed) { try await first.client.runBot(shown, message: "Which folder?") }
        await #expect(throws: changed) { try await first.client.removeBot(shown) }
        let latest = try await first.client.projects()
        let reviewed = try #require(latest.bots.first { $0.id == shown.id })
        #expect(reviewed.interval == .manual && reviewed.terminal == 0 && reviewed.instructions == "Which folder?")
        #expect(try await first.client.botHistory(reviewed).isEmpty)
        _ = try await first.client.removeBot(reviewed)
    }

    @Test(.enabled(if: env["MS_TEST_PROJECTS"] == "1")) @MainActor
    func aStopReceiptCannotCancelANewerBotTurn() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let path = try #require(env["MS_TEST_DIR"]) + "/Questions"
        try FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: false)
        let catalog = try await client.addProject(path)
        try #require(catalog.agents.contains("orbit-check"))
        let item = try #require(catalog.workspaces.first { $0.folder == path })
        let saved = try await client.addBot(
            in: item.id, name: "Colors", agent: "orbit-check", instructions: "Ask for a color")
        let bot = try #require(saved.bots.first { $0.name == "Colors" })
        let first = try await client.runBot(bot)
        let pending = try await botResult(link, id: bot.id, status: .needsInput)
        #expect(pending.canStop)
        #expect(try await client.runBot(pending, message: "Blue") == first)
        let complete = try await botResult(link, id: bot.id, status: .answered)
        #expect(!complete.canStop)
        _ = try await client.runBot(complete, message: "Wait for cancellation")
        let running = try await botResult(link, id: bot.id, status: .running)
        await #expect(throws: BridgeFailure.self) { try await client.stopBot(pending) }
        _ = try await client.stopBot(running)
        let cancelled = try await botResult(link, id: bot.id, status: .cancelled)
        _ = try await client.runBot(cancelled)
        let waiting = try await botResult(link, id: bot.id, status: .needsInput)
        let dismissed = try await client.stopBot(waiting)
        #expect(dismissed.bots.first { $0.id == bot.id }?.status == .cancelled)
        #expect(try await client.request(.close(first, [])) == .done)
    }

    @Test(.enabled(if: env["MS_TEST_PROJECTS"] == "1")) @MainActor
    func anIssueChangeRequiresTheShownStateAndRejectsPullRequests() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let item = try await githubFixture(link)
        let tasks = try await client.github(item.id)
        let issue = try #require(tasks.items.first { $0.number == 5 })
        let pr = try #require(tasks.items.first { $0.number == 8 })
        await #expect(throws: WorkspaceIssue.changed) {
            try await client.confirmIssueChange(pr, in: tasks)
        }
        try await client.confirmIssueChange(issue, in: tasks)
        let after = try await client.github(item.id)
        let closed = try #require(after.items.first { $0.number == 5 })
        #expect(closed.state == .closed)
        await #expect(throws: BridgeFailure.self) {
            try await client.confirmIssueChange(issue, in: tasks)
        }
        try await client.confirmIssueChange(closed, in: after)
        let restored = try await client.github(item.id)
        #expect(restored.items.first { $0.number == 5 }?.state == .open)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func workspacesOpenInPlaceOrCreateACleanBranchOnTheConnectedComputer() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let dir = try #require(env["MS_TEST_DIR"]) + "/Lunar Project"
        let root = Shell.quote(dir)
        _ = try await link.session.run(
            "git init -q -b main -- " + root + " && cd " + root
                + " && echo initial > App && git add App && git -c user.name=Test -c user.email=fixture@example.invalid commit -qm First && git branch baseline && echo update >> App && git -c user.name=Test -c user.email=fixture@example.invalid commit -qam Update && echo here >> App"
        )
        guard case .opened(let original) = try await client.request(.open(["/bin/cat"], dir)) else {
            throw BridgeFailure.malformed
        }
        try await link.wait { link.facts[original]?.folder == dir }
        await #expect(throws: WorkspaceIssue.changed) {
            try await client.workspaces(terminal: original, in: dir + "/stale")
        }
        let project = try await client.workspaces(terminal: original, in: dir)
        let owner = try #require(project.owner(of: dir))
        #expect(project.name == "Lunar Project" && owner.main && owner.current)
        let base = try #require(project.bases.first { $0.name == "baseline" })
        let name = "Mavi Ay 東京"
        guard case .opened(let other) = try await client.newWorkspace(name, in: project, from: base) else {
            throw BridgeFailure.malformed
        }
        let path = project.destination + "/mavi-ay-東京"
        try await link.wait { link.facts[other]?.folder == path }
        #expect(try await link.session.download(path + "/App") == Data("initial\n".utf8))
        #expect(try await link.session.download(dir + "/App") == Data("initial\nupdate\nhere\n".utf8))
        let refreshed = try await client.workspaces(terminal: other, in: path)
        #expect(refreshed.workspaces.count == 2 && refreshed.conflict("mavi-ay-東京"))
        await #expect(throws: WorkspaceIssue.conflict) { try await client.newWorkspace(name, in: project, from: base) }
        guard case .opened(let another) = try await client.openWorkspace(owner, in: project) else {
            throw BridgeFailure.malformed
        }
        try await link.wait { link.facts[another]?.folder == dir }
        let folders = try await client.workspaceFolders(terminal: original, in: dir, at: .init())
        #expect(folders.rows.contains { $0.name == "Lunar Project" && $0.project })
        let pick = try await client.workspaceFolders(
            terminal: original, in: dir, at: folders.location.inside("Lunar Project"))
        #expect(pick.project && pick.path == dir && pick.location.parent == folders.location)
        guard case .opened(let viaBrowser) = try await client.openFolder(pick) else { throw BridgeFailure.malformed }
        try await link.wait { link.facts[viaBrowser]?.folder == dir }
        for id in [original, other, another, viaBrowser] {
            #expect(try await client.request(.close(id, [])) == .done)
        }
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func projectFileWritesKeepTheTerminalResponsiveAndRespectOtherEdits() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let dir = try #require(env["MS_TEST_DIR"]) + "/Project files"
        _ = try await link.session.run("git init -q -- " + Shell.quote(dir))
        let name = "Orbit 🌖.swift"
        let path = try await link.session.upload(Data("one\r\ntwo\r\n".utf8), name: name, folder: dir)
        _ = try await link.session.run("cd " + Shell.quote(dir) + " && touch .env && ln -s .env link")
        guard case .opened(let id) = try await client.request(.open(["/bin/cat"], dir)) else {
            throw BridgeFailure.malformed
        }
        try link.watch(id)
        try await link.wait { link.facts[id]?.folder == dir && link.first != nil && link.output.count >= link.snapshot }
        let files = try await client.projectFiles(terminal: id, in: dir)
        #expect(files.git && files.root == dir && files.contains(name) && !files.contains(".env"))
        await #expect(throws: ProjectFileIssue.changed) {
            try await client.projectFiles(terminal: id, in: dir + "/changed")
        }
        let original = try await client.openFile(name, in: files)
        #expect(original.editable && original.crlf && original.text == "one\ntwo\n")
        let content = String(repeating: "// Hello 🌎\n", count: 28_000)
        async let saving = client.saveFile(original, text: content)
        let times = try await echoes(link, id)
        let saved = try await saving
        #expect(times.count == 32 && saved.text == content && saved.crlf && saved.revision != original.revision)
        let reopened = try await client.checkFile(saved)
        #expect(reopened.text.utf8.elementsEqual(content.utf8) && reopened.revision == saved.revision)
        _ = try await link.session.run("echo changed > " + Shell.quote(path))
        await #expect(throws: ProjectFileIssue.conflict) { try await client.saveFile(saved, text: "overwritten") }
        #expect(try await client.checkFile(saved).text == "changed\n")
        #expect(try await client.request(.close(id, [])) == .done)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func reviewExactlyTheDisplayedDiffOnOneBridgeStream() async throws {
        let link = try await Link.connect()
        defer { link.stop() }
        let client = link.client
        let dir = try #require(env["MS_TEST_DIR"]) + "/Git review"
        let file = ":(glob)* 🪐.swift"
        _ = try await link.session.run("git init -q -- " + Shell.quote(dir))
        let path = try await link.session.upload(Data("first\n".utf8), name: file, folder: dir)
        guard case .opened(let id) = try await client.request(.open(["/bin/cat"], dir)) else {
            throw BridgeFailure.malformed
        }
        try await link.wait { link.facts[id]?.folder == dir }
        await #expect(throws: BridgeFailure.self) { try await client.repository(terminal: id, in: dir + "/stale") }
        let repo = try await client.repository(terminal: id, in: dir)
        #expect(repo.root == dir && repo.usesBridge && repo.changes.count == 1)
        let selected = try #require(repo.changes.first)
        #expect(selected.path == file && selected.untracked)
        let stale = try await client.preview(selected, in: repo)
        #expect(stale.text.contains("+first\n"))
        _ = try await link.session.run("echo next >> " + Shell.quote(path))
        await #expect(throws: BridgeFailure.self) { try await client.apply(stale) }
        #expect(try await link.session.repository(in: dir).changes.first?.untracked == true)
        let preview = try await client.preview(selected, in: repo)
        #expect(preview.text.contains("+next\n"))
        try await client.apply(preview)
        _ = try await link.session.run("echo later >> " + Shell.quote(path))
        let both = try await client.repository(terminal: id, in: dir)
        #expect(both.changes.count == 2 && Set(both.changes.map(\.id)).count == 2)
        let staged = try #require(both.changes.first { $0.staged })
        let modified = try #require(both.changes.first { $0.modified })
        let work = try await client.preview(modified, in: both)
        #expect(work.text.contains("+later\n"))
        let index = try await client.preview(staged, in: both)
        #expect(!index.text.contains("+later\n"))
        try await client.apply(index)
        #expect(try await link.session.repository(in: dir).changes.first?.untracked == true)
        #expect(try await link.session.download(path) == Data("first\nnext\nlater\n".utf8))
        await #expect(throws: BridgeFailure.self) { try await client.history(terminal: id, in: dir) }
        let commit = "git -c user.name=Test -c user.email=fixture@example.invalid commit -qam "
        _ = try await link.session.run(
            "cd " + Shell.quote(dir) + " && git add -A && " + commit + "Start && git branch base && echo shared >> "
                + Shell.quote(path) + " && " + commit + "Update && echo dirty >> " + Shell.quote(path))
        let menu = try await client.history(terminal: id, in: dir)
        #expect(menu.commits.map(\.name) == ["Update", "Start"])
        let base = try #require(menu.branches.first { $0.name == "base" })
        let first = try #require(menu.commits.last)
        for choice in [first, base] {
            let archive = try await client.compare(choice, terminal: id, in: dir)
            #expect(archive.readOnly && !repo.readOnly)
            let row = try #require(archive.changes.first)
            let patch = try await client.preview(row, in: archive)
            #expect(patch.text.contains("+shared") == choice.isBranch)
            #expect(!patch.text.contains("dirty"))
            await #expect(throws: BridgeFailure.self) { try await client.apply(patch) }
        }
        let current = try await client.repository(terminal: id, in: dir)
        #expect(current.changes.count == 1 && current.changes.first?.modified == true)
        #expect(try await client.request(.close(id, [])) == .done)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil))
    func repositoryWithUnbornBranch() async throws {
        let (endpoint, credential) = try credentials()
        let session = try await SSHSession.connect(to: endpoint, using: credential)
        defer { session.close() }
        let dir = try #require(env["MS_TEST_DIR"]) + "/Studio's work"
        let fileName = ":(glob)* 🪐.swift"
        _ = try await session.run("git init -q -- " + Shell.quote(dir))
        let start = "print(\"Merhaba\")\n"
        let path = try await session.upload(Data(start.utf8), name: fileName, folder: dir)
        let initial = try await session.repository(in: dir)
        let file = try #require(initial.changes.first)
        #expect(initial.root == dir)
        #expect(file.untracked && file.path == fileName)
        #expect(try await session.patch(file, in: initial, staged: false).contains("+print"))
        try await session.setStaged(true, file: file, in: initial)
        _ = try await session.run("echo 'print(42)' >> " + Shell.quote(path))
        let staged = try await session.repository(in: dir)
        let current = try #require(staged.changes.first)
        #expect(current.staged && current.modified)
        #expect(try await session.patch(current, in: staged, staged: true).contains("+print(\"Merhaba\")"))
        #expect(try await session.patch(current, in: staged, staged: false).contains("+print(42)"))
        try await session.setStaged(false, file: current, in: staged)
        #expect(try await session.repository(in: dir).changes == initial.changes)
        #expect(try await session.download(path) == Data((start + "print(42)\n").utf8))
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil), arguments: [false, true]) @MainActor
    func loopbackPreview(ipv6: Bool) async throws {
        let (endpoint, credential) = try credentials()
        let session = try await SSHSession.connect(to: endpoint, using: credential)
        defer { session.close() }
        let fixture = """
            import http.server,socket,time
            class Handler(http.server.BaseHTTPRequestHandler):
                def do_GET(self):
                    if self.path == '/slow':
                        print('accepted')
                        time.sleep(1)
                    self.send_response(200)
                    self.end_headers()
                    self.wfile.write('Moonship ✓'.encode())
            class Local(http.server.HTTPServer):
                address_family = socket.\(ipv6 ? "AF_INET6":"AF_INET")
            server = Local(('\(ipv6 ? "::1":"127.0.0.1")',0),Handler)
            print(server.server_port)
            server.timeout = 10
            for _ in range(4):
                server.handle_request()
            """
        let server = try await session.open(.execute("python3 -I -u -c " + Shell.quote(fixture)))
        defer { server.close() }
        var port: Int?
        for try await event in server.output {
            guard case .bytes(let data) = event else { continue }
            port = Int(String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines))
            break
        }
        let forward = try await PortForward.start(on: session, port: try #require(port), ipv6: ipv6)
        defer { forward.close() }
        #expect(forward.active && (ipv6 || forward.remotePort != forward.localPort))
        let url = try #require(URL(string: "http://127.0.0.1:\(forward.localPort)/"))
        let (content, _) = try await URLSession.shared.data(for: URLRequest(url: url, timeoutInterval: 6))
        #expect(content == Data("Moonship ✓".utf8))
        let first = try await SSHSession.connect(to: endpoint, using: credential)
        defer { first.close() }
        let retained = try await PortForward.start(
            on: first, port: try #require(port), lifetime: .recoverable, ipv6: ipv6)
        defer { retained.close() }
        let before = retained.localPort
        let testURL = try #require(URL(string: "http://127.0.0.1:\(before)/preview"))
        let request = URLRequest(url: testURL, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 4)
        let (page, _) = try await URLSession.shared.data(for: request)
        #expect(page == content)
        let slowURL = try #require(URL(string: "http://127.0.0.1:\(before)/slow"))
        async let slow = URLSession.shared.data(for: URLRequest(url: slowURL, timeoutInterval: 5))
        for try await event in server.output {
            guard case .bytes(let bytes) = event else { continue }
            try #require(String(decoding: bytes, as: UTF8.self).contains("accepted"))
            break
        }
        try await Task.sleep(for: .milliseconds(550))
        #expect(first.hasEstablishedChannels)
        #expect(!first.hasStalledForward)
        let (delayed, _) = try await slow
        #expect(delayed == content)
        first.close()
        await first.waitUntilClosed()
        retained.suspend()
        #expect(!retained.active && retained.localPort == before)
        let second = try await SSHSession.connect(to: endpoint, using: credential)
        defer { second.close() }
        try retained.resume(on: second)
        #expect(retained.active && retained.localPort == before)
        let (after, _) = try await URLSession.shared.data(for: request)
        #expect(after == page)
        retained.close()
        #expect(throws: BridgeFailure.disconnected) { try retained.resume(on: second) }
        #expect(retained.localPort == 0)
        session.close()
        for _ in 0..<30 where forward.localPort != 0 { try await Task.sleep(for: .milliseconds(10)) }
        #expect(!forward.active && forward.localPort == 0)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil), arguments: [true, false])
    func changesRouteWhenTCPClosesOrTimesOut(_ closeEarly: Bool) async throws {
        let (endpoint, credential) = try credentials()
        let controller = try await SSHSession.connect(to: endpoint, using: credential)
        defer { controller.close() }
        // Hold the port without listening, or accept and close immediately.
        // Some TCP stacks silently drop SYNs to a bound port.
        let fixture = """
            import socket,sys
            with socket.socket() as server:
                server.bind(('127.0.0.1',0))
                early = \(closeEarly ? "True":"False")
                if early:
                    server.listen()
                print(server.getsockname()[1])
                if early:
                    server.settimeout(10)
                    for _ in range(5):
                        stream,_ = server.accept()
                        stream.close()
                else:
                    sys.stdin.buffer.read(1)
            """
        let reservation = try await controller.open(.execute("python3 -I -u -c " + Shell.quote(fixture)))
        defer { reservation.close() }
        var primary = endpoint
        for try await event in reservation.output {
            if case .bytes(let data) = event {
                primary.port = try #require(
                    Int(String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)))
                break
            }
        }
        try #require(primary.port != endpoint.port)
        var trials = [Duration]()
        for _ in 0..<5 {
            let start = ContinuousClock.now
            let (session, route) = try await SSHSession.connect(routes: [primary, endpoint], using: credential)
            trials.append(ContinuousClock.now - start)
            #expect(route == endpoint)
            #expect(try await session.run("printf OK") == Data("OK".utf8))
            session.close()
        }
        let scenario = closeEarly ? "early close" : "bound port"
        print("timing • \(scenario) to verified alternate median \(trials.sorted()[2]), trials \(trials)")
        #expect(trials.sorted()[2] < .seconds(3))
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func localCloseDoesNotRequireAnSSHReply() async throws {
        let (endpoint, credential) = try credentials()
        let control = try await SSHSession.connect(to: endpoint, using: credential)
        defer { control.close() }
        // Forward a private test connection until the independent control
        // channel requests silence. Leave both TCP connections open. A
        // bounded lifetime also prevents a broken implementation hanging CI.
        let fixture = """
            import socket, sys, select, time
            with socket.socket() as listener:
                listener.bind(('127.0.0.1', 0))
                listener.listen()
                listener.settimeout(8)
                print(listener.getsockname()[1])
                conn, _ = listener.accept()
                with conn, socket.create_connection(('127.0.0.1', \(endpoint.port)), timeout=8) as peer:
                    while True:
                        ready, _, _ = select.select([conn, peer, sys.stdin], [], [], 8)
                        if not ready:
                            break
                        if sys.stdin in ready:
                            sys.stdin.readline()
                            print("muted")
                            select.select([sys.stdin], [], [], 5)
                            break
                        for source in ready:
                            data = source.recv(65536)
                            if not data:
                                sys.exit(0)
                            (peer if source is conn else conn).sendall(data)
            """
        let relay = try await control.open(.execute("python3 -I -u -c " + Shell.quote(fixture)))
        defer { relay.close() }
        var reader = relay.output.makeAsyncIterator()
        guard case .bytes(let number) = try await reader.next() else { throw BridgeFailure.ended }
        let port = try #require(
            Int(String(decoding: number, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)))
        let link = try await Link.connect(relay: port)
        defer { link.stop() }
        let child = try await SSHSession.connect(to: endpoint, using: credential, via: .jump(link.session))
        defer { child.close() }
        #expect(try await child.run("printf ready") == Data("ready".utf8))
        try await relay.send(Data("stop\n".utf8))
        guard case .bytes(let muted) = try await reader.next() else { throw BridgeFailure.ended }
        #expect(muted == Data("muted\n".utf8))
        let stalled = Task { try await link.session.open(.forward(port: port, ipv6: false)) }
        defer { stalled.cancel() }
        try await Task.sleep(for: .milliseconds(550))
        #expect(link.session.hasEstablishedChannels)
        #expect(link.session.hasStalledForward)
        let probe = ContinuousClock.now
        #expect(!(await link.session.responds(withinMilliseconds: 200)))
        #expect(probe.duration(to: .now) < .seconds(1))
        #expect(link.session.active && link.client.ready && child.active)
        let start = ContinuousClock.now
        link.client.close(BridgeFailure.timeout)
        await link.reader?.value
        let pipeTime = start.duration(to: .now)
        #expect(link.failure as? BridgeFailure == .timeout)
        #expect(pipeTime < .seconds(1))
        child.close()
        let closed = !child.active
        #expect(closed)
        await child.waitUntilClosed()
        let total = start.duration(to: .now)
        #expect(total < .seconds(1))
        stalled.cancel()
        if let opened = try? await stalled.value {
            opened.close()
            Issue.record("A silent, cancelled forward opened")
        }
        #expect(!link.session.hasStalledForward)
        print("timing • local close during silence, Bridge \(pipeTime), including jump \(total)")
        try? await relay.send(Data("done\n".utf8))
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil))
    func changesRouteWhenTCPIsUpButSSHIsSilent() async throws {
        let (endpoint, credential) = try credentials()
        let controller = try await SSHSession.connect(to: endpoint, using: credential)
        defer { controller.close() }
        // A local TCP listener that never sends an SSH banner.
        let fixture = """
            import socket
            with socket.socket() as server:
                server.bind(('127.0.0.1', 0))
                server.listen()
                server.settimeout(10)
                print(server.getsockname()[1])
                conn, _ = server.accept()
                conn.settimeout(10)
                while conn.recv(4096):
                    pass
            """
        let stalled = try await controller.open(.execute("python3 -I -u -c " + Shell.quote(fixture)))
        defer { stalled.close() }
        var primary = endpoint
        for try await event in stalled.output {
            if case .bytes(let data) = event {
                primary.port = try #require(
                    Int(String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)))
                break
            }
        }
        #expect(primary.port != endpoint.port)
        let start = ContinuousClock.now
        let (session, route) = try await SSHSession.connect(routes: [primary, endpoint], using: credential)
        defer { session.close() }
        let elapsed = ContinuousClock.now - start
        print("timing • silent primary to verified alternate \(elapsed)")
        #expect(route == endpoint && elapsed < .seconds(3))
        #expect(try await session.run("printf OK") == Data("OK".utf8))
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func fileBackedTransferPublishesOnlyCompleteCopies() async throws {
        let (endpoint, credential) = try credentials()
        let session = try await SSHSession.connect(to: endpoint, using: credential)
        defer { session.close() }
        let files = FileManager.default
        let root = URL(fileURLWithPath: try #require(env["MS_TEST_DIR"])).appending(component: UUID().uuidString)
        let remote = root.appending(component: "target")
        try files.createDirectory(at: remote, withIntermediateDirectories: true)
        defer { try? files.removeItem(at: root) }
        let source = root.appending(component: "Stüdyo 東京.bin")
        try Data().write(to: source)
        let output = try FileHandle(forWritingTo: source)
        for index in 0..<65 {
            try output.write(contentsOf: Data(repeating: UInt8(index), count: 1 << 20))
        }
        try output.write(contentsOf: Data("✓".utf8))
        try output.close()
        let selected = try await FileUpload.inspect(source)
        #expect(selected.size == (65 << 20) + 3)
        let clock = ContinuousClock.now
        var sent = [Int]()
        let path = try await session.upload(selected, folder: remote.path) { sent.append($0) }
        let uploaded = ContinuousClock.now
        let (_, listed) = try await session.files(in: remote.path)
        let entry = try #require(listed.first)
        #expect(entry.name == selected.name && entry.path == path)
        #expect(sent.sorted() == sent && sent.last == selected.size)
        let final = root.appending(component: "copy.bin")
        let aborted = Task {
            try await session.download(entry, to: final) { offset in
                if offset >= 262_144 { withUnsafeCurrentTask { $0?.cancel() } }
            }
        }
        await #expect(throws: CancellationError.self) { try await aborted.value }
        #expect(!files.fileExists(atPath: final.path))
        var received = [Int]()
        let download = ContinuousClock.now
        try await session.download(entry, to: final) { received.append($0) }
        print(
            "stream • \(selected.size) bytes each way, upload \(clock.duration(to:uploaded)), download \(download.duration(to:.now))"
        )
        #expect(files.contentsEqual(atPath: source.path, andPath: final.path))
        #expect(received.sorted() == received && received.last == selected.size)
        let small = try await session.upload(Data([1, 2, 3]), name: "three", folder: remote.path)
        let other = try #require(try await session.files(in: remote.path).1.first { $0.name == "three" })
        await #expect(throws: (any Error).self) { try await session.download(other, to: final) }
        #expect(files.contentsEqual(atPath: source.path, andPath: final.path))
        try Data([4, 5]).write(to: URL(fileURLWithPath: small))
        await #expect(throws: FileEditIssue.changed) {
            try await session.download(other, to: root.appending(component: "rejected"))
        }
        try Data([1]).write(to: source)
        await #expect(throws: BridgeFailure.self) { try await session.upload(selected, folder: remote.path) }
        #expect(try !files.contentsOfDirectory(atPath: root.path).contains { $0.hasSuffix(".part") })
        #expect(try !files.contentsOfDirectory(atPath: remote.path).contains { $0.hasSuffix(".part") })
        let link = root.appending(component: "link")
        try files.createSymbolicLink(at: link, withDestinationURL: source)
        await #expect(throws: CocoaError.self) { try await FileUpload.inspect(link) }
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil)) @MainActor
    func transferBoundariesAndCancellation() async throws {
        let (endpoint, credential) = try credentials()
        let session = try await SSHSession.connect(to: endpoint, using: credential)
        defer { session.close() }
        let folder = try #require(env["MS_TEST_DIR"]) + "/transfer-" + UUID().uuidString
        try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: false)
        let name = "transfer.bin"
        let data = Data(repeating: 97, count: 3_147_299)
        let interrupted = Task {
            try await session.upload(data, name: name, folder: folder) { offset in
                if offset >= 262_144 { withUnsafeCurrentTask { $0?.cancel() } }
            }
        }
        await #expect(throws: CancellationError.self) { try await interrupted.value }
        #expect(try FileManager.default.contentsOfDirectory(atPath: folder).isEmpty)
        for count in [0, 1, 32767, 32768, 32769, 262144, 262145, data.count] {
            let expected = Data(data.prefix(count))
            var progress = [Int]()
            let path = try await session.upload(expected, name: String(count), folder: folder) { progress.append($0) }
            if count > 0 { #expect(progress.last == count) }
            #expect(progress.sorted() == progress)
            progress = []
            let copy = try await session.download(path, limit: count) { progress.append($0) }
            #expect(progress.last == count)
            #expect(progress.sorted() == progress)
            #expect(copy == expected)
            if count > 0 {
                await #expect(throws: BridgeFailure.overflow) { try await session.download(path, limit: count - 1) }
            }
        }
        let path = try await session.upload(data, name: name, folder: folder)
        await #expect(throws: BridgeFailure.self) { try await session.upload(Data(), name: name, folder: folder) }
        #expect(try Data(contentsOf: URL(fileURLWithPath: path)) == data)
        #expect(try !FileManager.default.contentsOfDirectory(atPath: folder).contains { $0.hasSuffix(".part") })
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil))
    func jumpHostValidatesTheInnerServerAndKeepsOuterAlive() async throws {
        let (endpoint, login) = try credentials()
        let hop = try await SSHSession.connect(to: endpoint, using: login)
        defer { hop.close() }
        var unexpected = endpoint
        unexpected.fingerprints = ["SHA256:wrong"]
        await #expect(throws: BridgeFailure.hostKey(endpoint.fingerprints[0])) {
            try await SSHSession.connect(to: unexpected, using: login, via: .jump(hop))
        }
        let inner = try await SSHSession.connect(to: endpoint, using: login, via: .jump(hop))
        #expect(inner.datagramHost == nil)
        #expect(try await inner.run("printf inner") == Data("inner".utf8))
        inner.close()
        #expect(try await hop.run("printf outer") == Data("outer".utf8))
        let dependent = try await SSHSession.connect(to: endpoint, using: login, via: .jump(hop))
        hop.close()
        for _ in 0..<100 where dependent.active { try await Task.sleep(for: .milliseconds(10)) }
        #expect(!dependent.active)
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil), arguments: [NetworkProxy.Kind.socks5, .http])
    func proxyTransport(kind: NetworkProxy.Kind) async throws {
        let (endpoint, login) = try credentials()
        let controller = try await SSHSession.connect(to: endpoint, using: login)
        defer { controller.close() }
        // This local test fixture only relays to our isolated test SSH server.
        let fixture = #"""
            import select,socket
            s = socket.socket()
            s.bind(('127.0.0.1',0))
            s.listen(1)
            s.settimeout(10)
            print(s.getsockname()[1])
            c, _ = s.accept()
            c.settimeout(10)
            def read(n):
                b = c.recv(n, socket.MSG_WAITALL)
                assert len(b) == n
                return b
            if \#(kind == .socks5 ? "True" : "False"):
                assert read(1) == b'\x05'
                assert 0 in read(read(1)[0])
                c.sendall(b'\x05\x00')
                assert read(4) == b'\x05\x01\x00\x03'
                assert read(read(1)[0]) == b'moonship-test.invalid'
                assert int.from_bytes(read(2),'big') == \#(endpoint.port)
                c.sendall(b'\x05\x00\x00\x01\x7f\x00\x00\x01\x00\x00')
            else:
                b = b''
                while b'\r\n\r\n' not in b and len(b) < 4096: b += read(1)
                assert b.startswith(b'CONNECT moonship-test.invalid:\#(endpoint.port) ')
                c.sendall(b'HTTP/1.1 200 Connection Established\r\n\r\n')
            with socket.create_connection(('127.0.0.1',\#(endpoint.port))) as server:
                peers = {c:server, server:c}
                while True:
                    ready, _, _ = select.select([c,server],[],[],10)
                    if not ready: break
                    for sock in ready:
                        buf = sock.recv(16384)
                        if not buf: raise SystemExit
                        peers[sock].sendall(buf)
            """#
        let server = try await controller.open(.execute("python3 -I -u -c " + Shell.quote(fixture)))
        defer { server.close() }
        var port: Int?
        for try await event in server.output {
            guard case .bytes(let data) = event else { continue }
            port = Int(String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines))
            break
        }
        let settings = try NetworkProxy(kind: kind, host: "127.0.0.1", port: #require(port))
        var destination = endpoint
        destination.host = "moonship-test.invalid"
        let inner = try await SSHSession.connect(to: destination, using: login, via: .proxy(settings))
        defer { inner.close() }
        #expect(inner.datagramHost == nil)
        #expect(try await inner.run("printf proxied") == Data("proxied".utf8))
    }

    @Test(.enabled(if: env["MS_TEST_DIR"] != nil))
    func unavailableProxyDoesNotFallBackToTheReachableHost() async throws {
        let (endpoint, login) = try credentials()
        let controller = try await SSHSession.connect(to: endpoint, using: login)
        defer { controller.close() }
        // Explicitly reject each connection. No other service is contacted.
        let fixture = """
            import socket
            s = socket.socket()
            s.bind(('127.0.0.1',0))
            s.listen()
            s.settimeout(10)
            print(s.getsockname()[1])
            for _ in range(3):
                c, _ = s.accept()
                c.settimeout(5)
                c.recv(2048)
                c.close()
            """
        let server = try await controller.open(.execute("python3 -I -u -c " + Shell.quote(fixture)))
        defer { server.close() }
        var port: Int?
        for try await event in server.output {
            guard case .bytes(let data) = event else { continue }
            port = Int(String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines))
            break
        }
        for kind in NetworkProxy.Kind.allCases {
            let settings = try NetworkProxy(kind: kind, host: "127.0.0.1", port: #require(port))
            do {
                let unexpected = try await SSHSession.connect(to: endpoint, using: login, via: .proxy(settings))
                unexpected.close()
                Issue.record("Direct connection bypassed \(kind)")
            } catch { #expect(controller.active) }
        }
    }

}

@Test(.enabled(if: env["MS_TEST_SIMULATOR"] != nil && env["MS_TEST_DIR"] != nil))
func previewSelectedSimulator() async throws {
    let (endpoint, login) = try credentials()
    let session = try await SSHSession.connect(to: endpoint, using: login)
    defer { session.close() }
    let available = try await session.simulators()
    let sim = try #require(available.first { $0.id.uuidString == env["MS_TEST_SIMULATOR"] })
    let displays = try await sim.displays(on: session)
    let active = try #require(displays.first { $0.active })
    let picture = try await sim.frame(on: session, display: active.id)
    #expect(picture.count > 4096 && picture.starts(with: [255, 216, 255]))
    print("preview • \(sim.name), display \(active.id), \(picture.count) bytes")
}

/// Never send input to an arbitrary booted device. Set these variables
/// only for dedicated throwaway test runtimes.
@Test(.enabled(if: env["MS_TEST_EMULATOR"] != nil && env["MS_TEST_DIR"] != nil))
func interactWithAndroidEmulator() async throws {
    let (endpoint, login) = try credentials()
    let session = try await SSHSession.connect(to: endpoint, using: login)
    defer { session.close() }
    let choices = try await AndroidEmulator.running(on: session)
    let device = try #require(choices.first { $0.id == env["MS_TEST_EMULATOR"] })
    let frame = try await device.frame(on: session)
    #expect(frame.image.count > 4096)
    try await device.send(.home, frame: frame, on: session)
    try await Task.sleep(for: .milliseconds(450))
    let home = try await device.frame(on: session)
    try await device.send(
        .touch(.init(x: 0.5, y: 0.83), .init(x: 0.5, y: 0.19), seconds: 0.24), frame: home, on: session)
    try await Task.sleep(for: .milliseconds(520))
    let changed = try await device.frame(on: session)
    #expect(home.image != changed.image && home.sameDisplay(as: changed))
    try await device.send(.back, frame: changed, on: session)
    print("preview • Android, \(home.image.count) bytes, touch delivered")
}

@Test(.enabled(if: env["MS_TEST_INPUT_SIMULATOR"] != nil && env["MS_TEST_DIR"] != nil))
func interactWithAppleSimulator() async throws {
    let (endpoint, login) = try credentials()
    let session = try await SSHSession.connect(to: endpoint, using: login)
    defer { session.close() }
    let sims = try await session.simulators()
    let sim = try #require(sims.first { $0.id.uuidString == env["MS_TEST_INPUT_SIMULATOR"] && $0.hasHinge })
    try #require(try await sim.supportsTouch(on: session))
    let initial = try await sim.displays(on: session)
    let active = try #require(initial.first { $0.active })
    let other = try #require(initial.first { !$0.active })
    let input = SimulatorAction.touch(.init(x: 0.5, y: 0.78), .init(x: 0.5, y: 0.28), seconds: 0.3)
    try await sim.send(input, display: active, on: session)
    try await sim.send(.posture(active.primary == true ? .book : .closed), display: active, on: session)
    try await Task.sleep(for: .seconds(1))
    let next = try await sim.displays(on: session)
    let current = try #require(next.first { $0.active })
    #expect(current.id == other.id)
    await #expect(throws: BridgeFailure.self) { try await sim.send(input, display: active, on: session) }
    try await sim.send(.rotateRight, display: current, on: session)
    try await Task.sleep(for: .seconds(1))
    let rotated = try await sim.displays(on: session)
    let visible = try #require(rotated.first { $0.active })
    try await sim.send(.posture(active.primary == true ? .closed : .book), display: visible, on: session)
    print("preview • Duo, changed displays and rejected stale gesture")
}
