import AVFoundation
import Foundation
import MoonshipBridge
import OSLog
import Testing
import UIKit

@testable import Moonship

@MainActor @Suite(.serialized)
struct EngineTests {
    @Test func menuTintsRemainStableAcrossTerminalUpdates() {
        for theme in [Theme.dark, Theme.light, Theme.oled] {
            let tint = theme.interfaceTint
            for _ in 0..<20 { #expect(theme.interfaceTint == tint) }
        }
        #expect(Theme.dark.interfaceTint != Theme.oled.interfaceTint)
    }
    @Test func canvasCanResolveCachedTintsOnARenderWorker() async {
        for theme in [Theme.dark, Theme.light, Theme.oled] {
            let tint = UIColor(theme.interfaceTint)
            let light = theme.isDark ? Theme.light.actionRGB : theme.actionRGB
            let dark = theme.isDark ? theme.actionRGB : Theme.dark.actionRGB
            let correct = await Task.detached {
                let day = UITraitCollection(userInterfaceStyle: .light)
                let night = UITraitCollection(userInterfaceStyle: .dark)
                return tint.resolvedColor(with: day).isEqual(UIColor(rgb: light))
                    && tint.resolvedColor(with: night).isEqual(UIColor(rgb: dark))
            }.value
            #expect(correct)
        }
    }

    @Test func deliveredCardTargetsTheRightComputerOnce() throws {
        let fleet = Fleet(windows: ProfileWindows())
        let location = URL.temporaryDirectory.appending(path: UUID().uuidString)
        defer {
            fleet.shutdown()
            try? FileManager.default.removeItem(at: location)
        }
        let fingerprint = "SHA256:" + Data(repeating: 51, count: 32).base64EncodedString().dropLast()
        let address = Endpoint(host: "desk.invalid", user: "person", fingerprints: [fingerprint])
        let shell = fleet.add(Profile(name: "Local shell", endpoint: address, mode: .shell))
        let card = Pairing(name: "Desk", endpoint: address, alternate: "desk.local")
        let bytes = try JSONEncoder().encode(card)
        try bytes.write(to: location)
        let paired = try #require(try fleet.importCard(at: location))
        #expect(paired !== shell && paired.profile.mode == .moonship && paired.state == .login)
        #expect(paired.profile.alternate == "desk.local" && fleet.computers.count == 2)
        #expect(try fleet.importCard(at: location) == nil)
        paired.profile.name = "My desk"
        try bytes.write(to: location)
        let duplicate = try fleet.importCard(at: location)
        #expect(duplicate === paired && paired.profile.name == "My desk" && fleet.computers.count == 2)
        try Data("{}".utf8).write(to: location)
        #expect(throws: (any Error).self) { try fleet.importCard(at: location) }
        #expect(FileManager.default.fileExists(atPath: location.path) && fleet.computers.count == 2)
    }

    @Test func computerSearchKeepsDifferentAccountsAndPortsDistinct() {
        var profile = Profile(name: "İstanbul", endpoint: .init(host: "atlas.local", port: 2244, user: "build"))
        profile.alternate = "100.64.0.4"
        profile.bookmarks = [URL(filePath: "/recipient")]
        profile.endpoint.fingerprints = ["SHA256:private"]
        #expect(profile.accountLabel == "build@atlas.local:2244")
        #expect(profile.spokenAccount.contains("build"))
        #expect(profile.spokenAccount.contains("atlas.local"))
        #expect(profile.spokenAccount.hasSuffix("2244"))
        #expect(!profile.spokenAccount.contains("100.64.0.4"))
        #expect(!profile.spokenAccount.contains("private"))
        #expect(CommandSearch("istanbul build 2244").matches(profile))
        #expect(CommandSearch("atlas.local:2244").matches(profile))
        #expect(!CommandSearch("atlas:2233").matches(profile))
        #expect(!CommandSearch("private").matches(profile))
        #expect(!CommandSearch("recipient").matches(profile))
        #expect(!CommandSearch("100.64.0.4").matches(profile))
        profile.endpoint.port = 2233
        #expect(!CommandSearch("istanbul build 2244").matches(profile))
        profile.endpoint.port = 22
        #expect(profile.accountLabel == "build@atlas.local")
        #expect(profile.spokenAccount.hasSuffix("atlas.local"))
        for host in ["2001:db8::3", "[2001:db8::3]"] {
            profile.endpoint = .init(host: host, port: 2202, user: "dev")
            #expect(profile.accountLabel == "dev@[2001:db8::3]:2202")
            #expect(CommandSearch("2001:db8 2202").matches(profile))
        }
    }

    @Test func forwardedPortSearchSeparatesTheRemotePortFromLocalAndLoginPorts() {
        let profile = Profile(name: "İstanbul", endpoint: .init(host: "atlas.local", port: 3000, user: "build"))
        func matches(_ text: String) -> Bool {
            CommandSearch(text).matches(profile, localPort: 30001, remotePort: 8080)
        }
        #expect(matches("istanbul build 3000"))
        #expect(matches("127.0.0.1:30001 8080"))
        #expect(matches("istanbul remote:80 local:300"))
        #expect(matches("BUILD UZAK:8080 YEREL:30001"))
        #expect(!matches("remote:30"))
        #expect(!matches("local:8080"))
        #expect(!matches("uzak:3000"))
        #expect(!matches("yerel:8080"))
        let preview = "Önizleme · project"
        #expect(
            CommandSearch("onizleme remote:80").matches(profile, localPort: 48123, remotePort: 8080, context: preview))
        #expect(
            !CommandSearch("project yerel:8080").matches(profile, localPort: 48123, remotePort: 8080, context: preview))
        #expect(!matches("project"))
    }

    @Test func savedComputerStatusSearchUsesWholeWordsAndOnlyTheVisibleAccount() {
        let profile = Profile(name: "İstanbul", endpoint: .init(host: "atlas.local", port: 2244, user: "build"))
        let host = Computer(profile)
        host.state = .idle
        #expect(CommandSearch("offline 2244").matches(host))
        #expect(CommandSearch("istanbul baglanti kesildi").matches(host))
        #expect(!CommandSearch("connected").matches(host))
        #expect(!CommandSearch("bağlı").matches(host))
        host.state = .online
        #expect(CommandSearch("connected build 2244").matches(host))
        #expect(CommandSearch("bagli atlas").matches(host))
        #expect(!CommandSearch("disconnected").matches(host))
        host.state = .verify("private")
        #expect(CommandSearch("verify atlas").matches(host))
        #expect(!CommandSearch("private").matches(host))
        host.state = .stopped("sensitive")
        #expect(CommandSearch("stopped").matches(host))
        #expect(!CommandSearch("sensitive").matches(host))
        host.state = .replaced
        #expect(CommandSearch("terminalleri incele").matches(host))
    }

    @Test func explicitConnectOpensOnlyTheIntendedAccountAndDoesNotRetryAChangedHost() {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        defer { fleet.shutdown() }
        let studio = Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "test"))
        let first = fleet.add(studio)
        let other = fleet.add(Profile(name: "Studio", endpoint: .init(host: "other.invalid", user: "test")))
        first.state = .online
        fleet.panel = .connections
        fleet.connect(first)
        #expect(fleet.panel == nil)
        #expect(first.online)
        let before = first.connectionID
        other.detail = "Previous connection failed"
        other.disconnect()
        #expect(other.detail == nil)
        other.state = .login
        fleet.connect(other)
        if case .login(let id) = fleet.panel { #expect(id == other.id) } else { Issue.record("Missing login") }
        #expect(fleet.current === other)
        other.state = .verify("pending")
        fleet.connect(other)
        if case .connections = fleet.panel {} else { Issue.record("Must review identity") }
        #expect(other.state == .verify("pending"))
        #expect(first.connectionID == before)
        // A tap already in flight cannot select a newly created replacement.
        fleet.computers.removeAll { $0 === other }
        fleet.show(first)
        fleet.connect(other)
        #expect(fleet.current === first)
        #expect(first.connectionID == before)
    }

    @Test func firstBreakIsImmediateAndUnstableLinksBackOff() {
        var retry = ConnectionRetry()
        #expect(retry.delay(liveFor: .milliseconds(50), jitter: 0) == .zero)
        #expect(retry.delay(liveFor: .milliseconds(50), jitter: 0) == .milliseconds(360))
        #expect(retry.delay(liveFor: nil, jitter: 55) == .milliseconds(775))
        for _ in 0..<200 { _ = retry.delay(liveFor: .milliseconds(150)) }
        #expect(retry.delay(liveFor: nil, jitter: 100) == .seconds(8))
        #expect(retry.delay(liveFor: .seconds(4), jitter: 95) == .zero)
        #expect(retry.delay(liveFor: .milliseconds(5), jitter: 80) == .milliseconds(440))
        #expect(retry.delay(liveFor: nil, outage: .seconds(3), jitter: 0) == .milliseconds(460))
        #expect(retry.delay(liveFor: nil, outage: .seconds(14), jitter: 45) == .milliseconds(1485))
        var capped = retry
        #expect(capped.delay(liveFor: nil, outage: .seconds(14), jitter: 45) == .milliseconds(1545))
        #expect(retry.delay(liveFor: nil, outage: .seconds(32), conserving: true, jitter: 0) == .milliseconds(2880))
        var cold = ConnectionRetry()
        #expect(cold.delay(liveFor: nil, jitter: 0) == .milliseconds(180))
    }

    @Test func aVisibleTerminalKeepsShortDelaysUntilThePortExpires() {
        var retry = ConnectionRetry()
        for _ in 0..<20 { _ = retry.delay(liveFor: nil, jitter: 0) }
        for elapsed in [8, 30, 60, 100, 119] {
            #expect(retry.delay(liveFor: nil, outage: .seconds(elapsed), jitter: 100) == .milliseconds(1600))
        }
        #expect(retry.delay(liveFor: nil, outage: .seconds(120), jitter: 0) == .seconds(8))
        #expect(retry.delay(liveFor: nil, outage: .seconds(29), conserving: true, jitter: 0) == .milliseconds(1500))
        #expect(retry.delay(liveFor: nil, outage: .seconds(30), conserving: true, jitter: 0) == .seconds(8))
        #expect(retry.delay(liveFor: nil, jitter: 0) == .seconds(8))
    }

    @Test func rawShellSearchAndSelectionUseTheLocalEngine() async throws {
        let host = Computer(Profile(name: "Field", endpoint: .init(host: "host.invalid", user: "test"), mode: .shell))
        let t = Terminal(id: 1, host: host)
        let screen = Screen(16, 4)
        t.live = screen
        screen.keepHistory()
        screen.feed(Data("xxXx\r\nİSTANBUL\r\n東京\r\nWraps onto a new line\r\nlast".utf8))
        t.query = "x"
        let newest = try #require(try await t.searchResult(backwards: true, after: nil))
        #expect(newest.index == 1 && newest.total == 4 && newest.first.col == 3)
        let oldest = try #require(try await t.searchResult(backwards: false, after: newest))
        #expect(oldest.index == 4 && oldest.first.col == 0)
        let second = try #require(try await t.searchResult(backwards: false, after: oldest))
        #expect(second.index == 3 && second.first.col == 1)
        let wrapped = try await t.searchResult(backwards: true, after: oldest)
        #expect(wrapped == newest)
        t.query = "X"
        let exact = try #require(try await t.searchResult(backwards: true, after: nil))
        #expect(exact.total == 1 && exact.first.col == 2)
        t.query = "istanbul"
        let city = try #require(try await t.searchResult(backwards: true, after: nil))
        #expect(city.first.row == 1 && city.first.col == 0)
        let copy = try await t.readHistory(.copy(1, city.first, city.last, 0))
        #expect(copy == .text("İSTANBUL"))
        let motion = try await t.readHistory(.motion(1, Position(2, 0), 2, 1, ""))
        #expect(motion == .moved(Position(2, 2), 0))
        let area = try await t.readHistory(.copy(1, Position(0, 0), Position(1, 1), 2))
        #expect(area == .text("xx\nİS"))
        let match = try await t.readHistory(.copyFind(1, city.first, "東京", false))
        guard case .match(let value?) = match else {
            Issue.record("missing wide match")
            return
        }
        #expect(value.first == Position(2, 0) && value.last == Position(2, 3))
        let job = Task { try await t.searchResult(backwards: true, after: nil) }
        job.cancel()
        await #expect(throws: CancellationError.self) { try await job.value }
        t.clearHistory()
        #expect(screen.start == screen.first && !t.showingHistory && t.query.isEmpty)
    }

    @Test func undoCloseCannotEndAReplacementSession() throws {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        let host = fleet.add(Profile(name: "Test", endpoint: .init(host: "host.invalid", user: "tester"), mode: .tmux))
        host.state = .online
        let id = host.shells.add(.init(program: .tmux, session: "notes"))
        host.syncShells()
        fleet.show(host)
        let terminal = try #require(host.selectedTerminal)
        terminal.ready = true
        terminal.draft = "Important work"
        #expect(!fleet.prepareClose(host, id: id, helpers: [id]))
        #expect(!fleet.prepareClose(host, id: id, helpers: [999]))
        #expect(fleet.prepareClose(host, id: id, helpers: []))
        let cancelled = try #require(fleet.pendingClose)
        #expect(!terminal.canType && !terminal.keepsControls)
        try #require(fleet.workspaceKeys().first { $0.shortcut == "⇧⌘T" }).action()
        #expect(fleet.pendingClose == nil && terminal.canType)
        #expect(terminal.draft == "Important work")
        #expect(fleet.prepareClose(host, id: id, helpers: []))
        fleet.finishClose(cancelled)
        #expect(host.selectedTerminal === terminal)
        let pushed = try #require(fleet.pendingClose)
        fleet.scene(.inactive)
        fleet.finishClose(pushed)
        #expect(!terminal.isClosing && host.selectedTerminal === terminal)
        #expect(fleet.prepareClose(host, id: id, helpers: []))
        let old = try #require(fleet.pendingClose)
        host.disconnect()
        host.state = .online
        fleet.finishClose(old)
        #expect(host.selectedTerminal === terminal && !terminal.isClosing)
        #expect(fleet.prepareClose(host, id: id, helpers: []))
        let changed = try #require(fleet.pendingClose)
        host.terminals[id] = Terminal(id: id, host: host)
        fleet.finishClose(changed)
        #expect(host.selectedTerminal !== terminal && host.terminals[id] != nil)
        #expect(fleet.prepareClose(host, id: id, helpers: []))
        let immediate = try #require(fleet.pendingClose)
        fleet.finishClose(immediate)
        #expect(host.layout.ordered.isEmpty && host.terminals[id] == nil)
        fleet.shutdown()
    }

    @Test func independentWindowsShareEditsButNeverDraftsOrLiveSessions() throws {
        let windows = ProfileWindows()
        let a = Fleet(windows: windows)
        let b = Fleet(windows: windows)
        for fleet in [a, b] {
            fleet.started = true
            fleet.locked = false
            windows.attach(fleet)
        }
        var p = Profile(name: "Studio", endpoint: .init(host: "host.invalid", user: "demo"))
        p.keeper = Data(repeating: 1, count: 12)
        let first = a.add(p)
        windows.publish(a)
        let other = try #require(b.computers.first)
        #expect(first !== other)
        for host in [first, other] {
            host.state = .online
            host.layout.rows = [.terminal(1), .terminal(2)]
            for id: TerminalID in [1, 2] { host.terminals[id] = Terminal(id: id, host: host) }
        }
        first.selected = 1
        other.selected = 2
        other.selectedTerminal?.draft = "never share"
        first.profile.bookmarks = [try #require(URL(string: "https://example.invalid/"))]
        first.profile.selected = 1
        windows.publish(a)
        #expect(first.profile.bookmarks == other.profile.bookmarks)
        first.profile.alternate = "second.invalid"
        windows.publish(a)
        #expect(other.online && other.profile.alternate == "second.invalid")
        #expect(first.selected == 1 && other.selected == 2)
        #expect(other.selectedTerminal?.draft == "never share")
        #expect(first.terminals[2]?.draft.isEmpty == true)
        #expect(other.online)
        other.profile.name = "Studio 2"
        windows.publish(b)
        #expect(first.profile.name == "Studio 2")
        #expect(first.online)
        let target = try #require(WorkspaceTarget(p, 1))
        #expect(target.resolves(first.profile))
        first.profile.keeper = Data(repeating: 2, count: 12)
        #expect(!target.resolves(first.profile))
        windows.publish(a)
        #expect(!other.online && other.terminals.isEmpty)
        #expect(first.online)
        a.computers.removeAll()
        windows.publish(a)
        #expect(b.computers.isEmpty)
        b.shutdown()
        b.computers = [other]
        windows.publish(b)
        #expect(a.computers.isEmpty)
        a.shutdown()
        #expect(windows.active == nil)
    }

    @Test func dismissingOneWindowLeavesTheOtherRunning() throws {
        let windows = ProfileWindows()
        let first = Fleet(windows: windows)
        let second = Fleet(windows: windows)
        let p = Profile(name: "Test", endpoint: .init(host: "host.invalid", user: "tester"))
        for fleet in [first, second] {
            fleet.started = true
            windows.attach(fleet)
            let host = fleet.add(p)
            host.state = .online
            host.selected = 42
            host.terminals[42] = Terminal(id: 42, host: host)
            host.selectedTerminal?.ready = true
            host.selectedTerminal?.draft = "work in progress"
        }
        first.shutdown()
        first.shutdown()
        first.scene(.active)
        #expect(first.finished && first.computers.first?.state == .idle)
        #expect(first.computers.first?.selectedTerminal?.ready == false)
        #expect(second.computers.first?.online == true && windows.active === second)
        #expect(second.computers.first?.selectedTerminal?.draft == "work in progress")
        #expect(second.computers.first?.selectedTerminal?.ready == true)
        second.shutdown()
    }

    @Test func readableMessagesKeepCodeAndRemoveUnsafeLinks() async throws {
        let text = """
            ## Notes

            [Local](file:///private/file) [Remote](https://example.org/test) [Command](moonship://open)

            ~~~swift
            func run() {
                print("🌙")
            }
            ~~~

            > Done
            """
        let parts = await AnswerBlock.format(text)
        #expect(parts.count == 4)
        guard parts.count == 4, case .paragraph(let body) = parts[1] else {
            Issue.record("Expected a paragraph in the reply")
            return
        }
        #expect(body.runs.compactMap(\.link).map(\.absoluteString) == ["https://example.org/test"])
        #expect(parts[2] == .code(language: "swift", source: "func run() {\n    print(\"🌙\")\n}"))
        let fence = String(repeating: "\u{60}", count: 3)
        let partial = await AnswerBlock.format(fence + "shell\n  echo ok\n")
        #expect(partial == [.code(language: "shell", source: "  echo ok\n")])
    }

    @Test func tableKeepsEscapesAlignmentAndTheFollowingParagraph() async throws {
        let source = #"""
            | **Test** | Result | Elapsed |
            |:---------|:------:|--------:|
            | A \| B   | 🟢    | 8.3 ms  |
            | [Local](file:///tmp/a) | ✓ | 2.1 ms |
            """#
        let blocks = await AnswerBlock.format("Checks\n" + source + "\nNext")
        guard blocks.count == 3, case .table(let table) = blocks[1] else {
            Issue.record("Expected a table between two paragraphs")
            return
        }
        #expect(table.columns == [.left, .center, .right])
        #expect(table.source == source)
        #expect(table.rows.count == 3)
        #expect(String(table.rows[1][0].characters) == "A | B")
        #expect(table.rows[2][0].runs.allSatisfy { $0.link == nil })
        #expect(blocks.last == .paragraph(AttributedString("Next")))
        let withoutBorders = await AnswerBlock.format("A | B\n:- | --:\n1 | 2")
        guard case .table(let unbordered) = withoutBorders.first else {
            Issue.record("Expected a table without outer separators")
            return
        }
        #expect(unbordered.columns == [.left, .right])
    }

    @Test func keepsLargeOrAmbiguousTablesAsText() async throws {
        let example = "A | B\n-- | --\n"
        let huge = example + String(repeating: "short | long\n", count: 200)
        let invalid = [
            "A | B\n:: | ---\n1 | 2", "a | b\n---\nx | y", huge,
            "~~~txt\n" + example + "1 | 2\n~~~",
        ]
        for text in invalid {
            let blocks = await AnswerBlock.format(text)
            #expect(!blocks.contains { if case .table = $0 { true } else { false } })
        }
    }

    @Test func conversationIndexLocatesPromptsAndAnswers() throws {
        let entries = [
            ConversationEntry(id: "1", prompt: "First 🌙", reply: "No"),
            ConversationEntry(id: "2", prompt: "New", reply: "Türkçe 📱"),
        ]
        #expect(ConversationEntry.search(" ", in: entries).map(\.number) == [2, 1])
        #expect(ConversationEntry.search("🌙", in: entries).map(\.id) == ["1"])
        #expect(ConversationEntry.search("🌙?", in: entries).isEmpty)
        let hit = try #require(ConversationEntry.search(" turkce ", in: entries).first)
        #expect(hit.id == "2")
        #expect(hit.found == "Türkçe")
        #expect(hit.after == " 📱")
    }

    @Test func quoteKeepsParagraphsAndRespectsDraftLimit() {
        let item = ResponseQuote(id: "1", answer: "First\r\n\r\nSecond 🌙")
        #expect(item.fragment(selection: nil, reply: "", existing: "") == "> First\n> \n> Second 🌙\n\n")
        #expect(item.fragment(selection: "🌙", reply: " Hi ", existing: "draft") == "\n\n> 🌙\n\nHi")
        #expect(item.fragment(selection: " ", reply: "", existing: "") == nil)
        #expect(item.fragment(selection: nil, reply: "", existing: String(repeating: "a", count: 16_372)) == nil)
        #expect(item.fragment(selection: nil, reply: String(repeating: "🌙", count: 4096), existing: "") == nil)
    }

    @Test func changingProviderDropsIncompatibleReasoningSettings() {
        let selected = ModelSelection(id: "a", effort: "high")
        #expect(selected.validated(with: []) == ModelSelection())
        let model = ModelChoice(id: "a", title: "A", standard: "", efforts: ["medium"])
        #expect(selected.validated(with: [model]) == ModelSelection(id: "a"))
        let medium = ModelSelection(id: "a", effort: "medium")
        #expect(medium.validated(with: [model]) == medium)
    }

    @Test func controlsRemainReadableWithLowContrastImportedCursors() {
        for theme in [Theme.dark, .oled, .light] {
            for ink in StatusInk.allCases {
                #expect(Theme.contrast(ink.rgb(dark: theme.isDark), theme.background) >= 4.5)
                #expect(Theme.contrast(ink.rgb(dark: theme.isDark), theme.backdropRGB) >= 4.5)
            }
        }
        var custom = Theme.dark
        for n in stride(from: UInt32(0), through: UInt32(255), by: 5) {
            custom.background = n * 0x010101
            custom.cursor = custom.background
            #expect(Theme.contrast(custom.actionRGB, custom.background) >= 4.5)
            #expect(Theme.contrast(custom.mutedRGB, custom.background) >= 4.5)
            #expect(Theme.contrast(custom.actionRGB, custom.backdropRGB) >= 4.5)
        }
    }

    @Test func preservesFileBytesAndRejectsInvalidText() throws {
        for text in ["", "Güneş ☀️\n東京", "a\r\nb\r\n", "X\rY\r", "a\r\nb\n", "e\u{301}"] {
            for prefix in [Data(), Data([239, 187, 191])] {
                let bytes = prefix + Data(text.utf8)
                let source = try SourceText(bytes: bytes)
                #expect(try source.bytes(source.content) == bytes)
            }
        }
        let windows = try SourceText(bytes: Data("a\r\nb\r\n".utf8))
        #expect(windows.content == "a\nb\n")
        #expect(try windows.bytes("a\nb\nc\n") == Data("a\r\nb\r\nc\r\n".utf8))
        #expect(throws: BridgeFailure.self) { try SourceText(bytes: Data([0, 1])) }
        #expect(throws: BridgeFailure.self) { try SourceText(bytes: Data([0xff, 0xfe])) }
        #expect(throws: FileEditIssue.tooLarge) {
            try windows.bytes(String(repeating: "🌙", count: RemoteRevision.limit / 4 + 1))
        }
        #expect(!FileDraft.valid("../etc"))
        #expect(!FileDraft.valid("\n"))
        #expect(FileDraft.valid("🌙.swift"))
    }

    @Test func dividerMovesInnermostBoundaryByFivePoints() throws {
        let row = Pane.split(
            horizontal: true,
            children: [
                .terminal(1),
                .split(
                    horizontal: false,
                    children: [
                        .terminal(2),
                        .split(horizontal: true, children: [.terminal(3), .terminal(4)], weights: [1, 3]),
                    ], weights: [3, 2]),
                .terminal(5),
            ], weights: [1, 3, 1])
        let inner = try #require(row.divider(for: 3, toward: .right))
        #expect(inner.position == 250_000)
        #expect(inner.offset(50_000) == 300_000)
        #expect(inner.offset(-500_000) == 50_000)
        #expect(row.divider(for: 4, toward: .right)?.position == 800_000)
        #expect(row.divider(for: 4, toward: .up)?.position == 600_000)
        #expect(row.divider(for: 3, toward: .left)?.position == 200_000)
        #expect(row.divider(for: 3, toward: .down) == nil)
        #expect(row.divider(for: 78, toward: .left) == nil)
    }

    @Test func recalledPromptsStaySeparateFromAgentRepliesAndEdits() {
        let draft = AgentDraft()
        draft.recalled[7] = .init(question: "Change the tests", task: true)
        draft.target = 6
        #expect(!draft.restore(7, answering: false))
        draft.target = 7
        #expect(!draft.restore(7, answering: true))
        draft.text = "Keep this draft"
        #expect(!draft.restore(7, answering: false))
        #expect(draft.text == "Keep this draft")
        draft.text = ""
        #expect(draft.restore(7, answering: false))
        #expect(draft.editing && draft.text == "Change the tests")
        #expect(draft.recalled.isEmpty)
        #expect(!draft.restore(7, answering: false))
    }

    @Test func commandSearchIsOrderedScopedAndAccentInsensitive() throws {
        #expect(CommandSearch("baglanti ac").score("Bağlantı aç") == 0)
        #expect(CommandSearch("bolme sag").score("Sağ bölmeyi aç") != nil)
        #expect(CommandSearch("ISLEMCI").score("İşlemci") == 0)
        #expect(CommandSearch("äbc X").score("X abc") != nil)
        #expect(CommandSearch("pane below").score("Split down", "split pane below") != nil)
        #expect(CommandSearch("other").score("Split down") == nil)
        #expect(CommandSearch.next(0, by: -1, count: 8) == 7)
        #expect(CommandSearch.next(0, by: 6, count: 2) == 1)
        #expect(CommandSearch.next(0, by: 1, count: 0) == 0)
        let fleet = Fleet()
        fleet.started = true
        fleet.locked = false
        let host = fleet.add(Profile(name: "Dev", endpoint: .init(host: "test.invalid", user: "test")))
        host.state = .online
        host.layout.rows = [.terminal(7)]
        host.terminals[7] = Terminal(id: 7, host: host)
        host.selected = 7
        fleet.show(host)
        #expect(fleet.results("").isEmpty)
        fleet.panel = .commands
        let commands = fleet.results("")
        #expect(Set(commands.map(\.id)).count == commands.count)
        #expect(fleet.results("pane below").first?.shortcut == "⇧⌘D")
        #expect(fleet.results("overview").first?.shortcut == "⌘P")
        #expect(fleet.results("genel bakis").first?.shortcut == "⌘P")
        #expect(fleet.results("SFTP").contains { $0.shortcut == "⌘O" })
        #expect(fleet.results("tailscale").first?.id == "discovery")
        #expect(!commands.contains { $0.id == "forwarded-ports" || $0.id == "servers" })
        host.state = .suspended
        #expect(!fleet.results("").contains { $0.shortcut == "⇧⌘D" })
        fleet.locked = true
        #expect(fleet.results("").isEmpty)
    }

    @Test func terminalSearchCombinesHostFolderAndWaitingStateWithoutChangingOrder() throws {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        let studio = fleet.add(Profile(name: "Stüdyo", endpoint: .init(host: "studio.invalid", user: "test")))
        let mini = fleet.add(Profile(name: "Mini", endpoint: .init(host: "mini.invalid", user: "test")))
        for host in [studio, mini] {
            host.state = .online
            host.layout.rows = [.terminal(70), .terminal(7)]
            for id in host.layout.ordered {
                host.terminals[id] = Terminal(id: id, host: host)
                var facts = Facts(id: id)
                facts.name = "Compile"
                facts.app = "codex"
                facts.folder = "/Projects/Ödeme"
                facts.status = "blocked"
                facts.kind = id == 7 ? "question" : "permission"
                facts.message = "Confirm migration"
                host.facts[id] = facts
            }
        }
        fleet.show(studio)
        fleet.panel = .commands
        let query = "mini odeme codex bekliyor #7"
        let results = fleet.results(query)
        #expect(results.count == 1)
        #expect(results.first?.detail.contains("Mini") == true)
        #expect(OverviewGroup(studio, query: CommandSearch(query)) == nil)
        #expect(OverviewGroup(mini, query: CommandSearch(query))?.terminals == [7])
        #expect(OverviewGroup(studio, query: CommandSearch("waiting studyo"))?.terminals == [70, 7])
        #expect(OverviewGroup(studio, query: CommandSearch("projects")) == nil)
        #expect(OverviewGroup(studio, query: CommandSearch("projects/odeme"))?.terminals == [70, 7])
        #expect(OverviewGroup(studio, query: CommandSearch("soru"))?.terminals == [7])
        #expect(OverviewGroup(studio, query: CommandSearch("izin"))?.terminals == [70])
        #expect(OverviewGroup(mini, query: CommandSearch("migration codex"))?.terminals == [70, 7])
        #expect(OverviewGroup(studio, query: CommandSearch(""))?.terminals == [70, 7])
        #expect(Set(fleet.attention.map(\.id)).count == 4)
        let open = try #require(results.first)
        fleet.panel = nil
        fleet.locked = true
        open.action()
        #expect(fleet.current === studio)
        fleet.locked = false
        open.action()
        #expect(fleet.current === mini && mini.selected == 7)
        fleet.show(studio)
        mini.terminals[7] = Terminal(id: 7, host: mini)
        open.action()
        #expect(fleet.current === studio)
    }

    @Test func sidebarAttentionUsesLiveRowsAndResolvesTheExactComputer() throws {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        let local = fleet.add(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "test")))
        let remote = fleet.add(Profile(name: "Mini", endpoint: .init(host: "mini.invalid", user: "test")))
        for host in [local, remote] {
            host.state = .online
            host.layout.rows = [.terminal(7), .terminal(2), .terminal(5)]
            for id in host.layout.ordered {
                var facts = Facts(id: id)
                facts.name = "Build"
                facts.status = id == 7 ? "done" : "blocked"
                facts.exitStatus = id == 5 ? 1 : nil
                host.facts[id] = facts
                host.terminals[id] = Terminal(id: id, host: host)
            }
            host.layout.unseen = [7]
        }
        fleet.show(local)
        #expect(fleet.attention.map { $0.facts.id } == [2, 2, 7, 7])
        let next = try #require(fleet.workspaceKeys().first { $0.shortcut == "⇧⌘J" })
        next.action()
        #expect(fleet.current === local && local.selected == 2)
        next.action()
        #expect(fleet.current === remote && remote.selected == 2)
        let stale = try #require(fleet.attention.first { $0.host === local })
        local.state = .suspended
        #expect(fleet.attention.count == 2)
        #expect(fleet.activityRows.filter { $0.section == .offline }.count == 2)
        #expect(!fleet.openActivity(stale))
        local.state = .online
        local.terminals[2] = Terminal(id: 2, host: local)
        #expect(!fleet.openActivity(stale))
        #expect(fleet.current === remote)
        local.layout.unseen = []
        local.facts[2]?.status = "working"
        #expect(fleet.attention.allSatisfy { $0.host === remote })
        let locked = try #require(fleet.attention.first)
        fleet.locked = true
        #expect(!fleet.openActivity(locked))
    }

    @Test func connectionHistoryIsBoundedMonotonicAndClearedOnDisconnect() {
        let host = sample()
        let origin = ContinuousClock.now - .seconds(40)
        for i in 0..<19 {
            let instant = origin + .seconds(i)
            host.health.record(.viewerClosed, .ssh, now: instant)
            host.health.record(.viewerClosed, .ssh, now: instant + .milliseconds(100))
        }
        host.health.record(.verified, .direct, duration: 158, now: origin + .seconds(20))
        let events = host.health.events
        #expect(events.count == 16)
        #expect(events.first?.id == 5 && events.last?.id == 20)
        #expect(events.first?.age(at: origin + .seconds(30)) == 26)
        #expect(events.last?.summary(at: origin + .seconds(31)) == "-11s • Direct • verified • 158 ms")
        #expect(Diagnostics.report([host]).contains("Direct • verified • 158 ms"))
        host.disconnect(permanent: false)
        #expect(host.health.events.count == 16)
        host.disconnect()
        #expect(host.health.events.isEmpty)
        #expect(!Diagnostics.report([host]).contains("Recent connection events"))
    }

    @Test func timingReportUsesBoundedSamplesAndOmitsIdentity() throws {
        var samples = TimingSamples()
        #expect(samples.percentile(50) == nil)
        samples.add(.infinity)
        samples.add(.nan)
        samples.add(-13)
        #expect(samples.values.isEmpty)
        for ms in 1...100 { samples.add(Double(ms)) }
        #expect(samples.values.count == TimingSamples.capacity)
        #expect(samples.percentile(0) == nil)
        #expect(samples.percentile(50) == 64)
        #expect(samples.percentile(95) == 97)
        let host = Computer(Profile(name: "Private Office", endpoint: .init(host: "server.private", user: "person")))
        host.facts[1] = Facts(id: 1)
        host.facts[1]?.program = "secret command"
        host.facts[1]?.folder = "/sensitive/directory"
        host.state = .stopped("untrusted error")
        host.detail = "private failure"
        host.firstScreenMs = 31
        host.authenticatedMs = 15
        host.health.lostLink(BridgeFailure.timeout, silenceMs: 738)
        host.health.lostView(BridgeFailure.remote("secret hostname"))
        host.health.stalledInput = 1
        host.record(.inputTimeout)
        host.record(.linkClosed, duration: 175)
        let report = Diagnostics.report([host])
        #expect(report.contains("quiet before last link loss 738 ms") && report.contains("link timeouts=1"))
        #expect(report.contains("receipt timeouts • scroll=0 • input=1"))
        #expect(report.contains("list 31 ms"))
        #expect(report.contains("SSH 15 ms"))
        for secret in [
            "Private", "private", "server.", "person", "untrusted", "sensitive", "secret", host.id.uuidString,
        ] {
            #expect(!report.contains(secret))
        }
        #expect(Bundle.main.url(forResource: "LICENSE", withExtension: nil) != nil)
        #expect(Bundle.main.url(forResource: "Acknowledgements", withExtension: "txt") != nil)
    }

    @Test func keyboardCommandsUseCurrentSelectionOnly() throws {
        let fleet = Fleet()
        fleet.started = true
        fleet.locked = false
        let host = fleet.add(Profile(name: "Keys", endpoint: .init(host: "test.invalid", user: "tester")))
        host.state = .online
        host.layout.rows = [.terminal(3), .terminal(7)]
        for id in [TerminalID(3), 7] { host.terminals[id] = Terminal(id: id, host: host) }
        host.selected = 3
        fleet.show(host)
        let keys = fleet.workspaceKeys()
        #expect(Set(keys.map(\.shortcut)).count == keys.count)
        let second = try #require(keys.first { $0.shortcut == "⌘2" })
        second.action()
        #expect(host.selected == 7)
        fleet.panel = .compose(host.id, 7)
        #expect(fleet.workspaceKeys().isEmpty)
        fleet.panel = nil
        fleet.locked = true
        #expect(fleet.workspaceKeys().isEmpty)
    }

    @Test func attachmentsStayInUnsentDraftUntilSend() throws {
        let reference = try AttachmentReference(name: "d'Art.jpg", path: "/Projects/Today's work/d'Art.jpg")
        #expect(reference.appending(to: "open") == "open '/Projects/Today'\\''s work/d'\\''Art.jpg' ")
        #expect(reference.appending(to: "open ") == reference.appending(to: "open"))
        #expect(throws: BridgeFailure.self) { try AttachmentReference(name: "a", path: "/folder\ncmd") }
        let draft = AgentDraft()
        draft.text = "Review"
        draft.files = [reference]
        #expect(draft.body == "Review\n" + reference.quoted)
        draft.files.removeAll()
        #expect(draft.body == "Review")
        draft.appendScreen("Hello, Duo")
        #expect(draft.body == "Review\nHello, Duo\n")
        draft.files = [reference]
        draft.sent()
        #expect(draft.body.isEmpty && draft.files.isEmpty)
    }

    @Test func attachmentChecksContentAndReadsAnImmutableCopy() async throws {
        let renderer = UIGraphicsImageRenderer(size: CGSize(width: 4, height: 4))
        let png = renderer.pngData { ctx in
            UIColor.systemIndigo.setFill()
            ctx.fill(CGRect(x: 0, y: 0, width: 4, height: 4))
        }
        #expect(try Attachment.image(png, named: "Capture").name == "Capture.png")
        #expect(throws: CocoaError.self) { try Attachment.image(Data("bogus".utf8), named: "photo") }
        let url = FileManager.default.temporaryDirectory.appending(component: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: url) }
        try png.write(to: url)
        let file = try await Attachment.read(url)
        try Data("changed".utf8).write(to: url)
        #expect(file.bytes == png)
    }

    @Test func alertsOnlyNavigateWithinTheSameKeeper() throws {
        let host = sample()
        #expect(Destination.token(profile: host.profile, id: 1) == nil)
        host.profile.keeper = Data(repeating: 1, count: 16)
        let target = try #require(Destination.token(profile: host.profile, id: 1))
        #expect(target != Destination.token(profile: host.profile, id: 2))
        host.profile.keeper = Data(repeating: 2, count: 16)
        #expect(target != Destination.token(profile: host.profile, id: 1))
        #expect(Destination(url: try #require(URL(string: "moonship://activity"))) == .activity)
        #expect(Destination(url: try #require(URL(string: "moonship://terminals"))) == .overview)
        #expect(Destination(url: try #require(URL(string: "moonship://commands"))) == .commands)
        for screen in LaunchScreen.allCases {
            let intent = OpenScreen(screen)
            #expect(Destination(intent.target) == Destination(url: try #require(screen.link)))
        }
        for raw in [
            "moonship://activity/?run=foo", "moonship://run", "moonship://user@activity", "https://activity",
            "moonship://commands?text=anything", "moonship://terminals/1", "moonship://activity#host",
        ] {
            let url = try #require(URL(string: raw))
            #expect(Destination(url: url) == nil)
        }
    }

    @Test func aNotificationFindsTheMatchingActiveWindowBeforeFallingBack() throws {
        let incoming = Incoming()
        let windows = ProfileWindows()
        let first = Fleet(windows: windows)
        let second = Fleet(windows: windows)
        defer {
            first.shutdown()
            second.shutdown()
        }
        for fleet in [first, second] {
            fleet.started = true
            fleet.locked = false
            windows.attach(fleet)
            fleet.scene(.active)
        }
        let host = second.add(sample().profile)
        host.profile.keeper = Data(repeating: 7, count: 16)
        let placeholder = first.add(host.profile)
        placeholder.state = .idle
        let token = try #require(Destination.token(profile: host.profile, id: 18))
        host.state = .dialing
        incoming.destination = .notification(token)
        #expect(!incoming.route(token, in: first, expired: false))
        #expect(incoming.destination == .notification(token) && first.panel == nil)
        host.layout.rows = [.terminal(18)]
        host.terminals[18] = Terminal(id: 18, host: host)
        host.state = .online
        #expect(incoming.route(token, in: first, expired: false))
        #expect(incoming.destination == nil && first.panel == nil && first.current == nil)
        #expect(second.current === host && host.selected == 18)
        #expect(!incoming.route(token, in: second, expired: true))

        // Never reveal a locked or inactive workspace in another scene.
        for locked in [false, true] {
            second.scene(locked ? .active : .inactive)
            second.locked = locked
            incoming.destination = .notification(token)
            #expect(incoming.route(token, in: first, expired: true))
            guard case .activity = first.panel else {
                Issue.record("No foreground match, expected Activity")
                return
            }
            first.panel = nil
        }
    }

    @Test func activityCountsAreStableAcrossTwoWindows() {
        let windows = ProfileWindows()
        let main = Fleet(windows: windows)
        let second = Fleet(windows: windows)
        for fleet in [main, second] {
            fleet.started = true
            fleet.locked = false
            windows.attach(fleet)
        }
        let first = main.add(sample().profile)
        let another = main.add(sample().profile)
        let duplicate = second.add(first.profile)
        let placeholder = second.add(another.profile)
        for host in [first, another, duplicate, placeholder] {
            host.state = .online
            host.layout.rows = [.terminal(7)]
            var info = Facts(id: 7)
            info.status = "working"
            host.facts[7] = info
        }
        duplicate.facts[7]?.status = "blocked"
        placeholder.state = .idle
        duplicate.active(false)
        #expect(main.snapshot == second.snapshot && main.snapshot.online == 2 && second.snapshot.working == 2)
        #expect(windows.leads(main) != windows.leads(second))
        first.active(false)
        main.suspended = true
        duplicate.active(true)
        #expect(windows.leads(second))
        #expect(second.snapshot.waiting == 1 && second.snapshot.working == 1)
        second.shutdown()
        #expect(windows.leads(main) && main.snapshot.online == 2)
        main.shutdown()
    }

    @Test func lockScreenExposesOnlyCountsFromLiveHosts() throws {
        let fleet = Fleet()
        let host = fleet.add(sample().profile)
        host.state = .online
        for (offset, status) in ["working", "blocked", "done", "error", "idle"].enumerated() {
            let id = TerminalID(offset + 1)
            host.layout.rows.append(.terminal(id))
            var facts = Facts(id: id)
            facts.name = "Private title"
            facts.app = "Private program"
            facts.folder = "/Private"
            facts.message = "Private message"
            facts.status = status
            host.facts[id] = facts
        }
        let counts = fleet.snapshot
        #expect(counts.online == 1 && counts.working == 1 && counts.waiting == 2 && counts.finished == 1)
        let payload = try JSONEncoder().encode(counts)
        let object = try #require(JSONSerialization.jsonObject(with: payload) as? [String: Int])
        #expect(Set(object.keys) == ["online", "working", "waiting", "finished"])
        host.state = .suspended
        #expect(fleet.snapshot == FleetActivity.ContentState())
    }

    @MainActor final class CapturePipe: TerminalPipe {
        let output = AsyncThrowingStream<SSHOutput, Error> { $0.finish() }
        var active = true
        var received = [Data]()
        func writeInput(_ data: Data) { received.append(data) }
        func resize(columns: Int, rows: Int, width: Int, height: Int) {}
        func close() { active = false }
    }

    @Test func multilineTextShortcutNeedsApprovalOnAPlainTerminal() throws {
        let host = Computer(Profile(name: "Shell", endpoint: .init(host: "host.invalid", user: "test"), mode: .shell))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        let pipe = CapturePipe()
        host.terminals[1] = terminal
        host.selected = 1
        terminal.rawPipe = pipe
        terminal.ingest(.attached(45, 21, 0))
        terminal.draft = "my draft"
        terminal.run(Shortcut(label: "Two lines", text: "one\rtwo"))
        #expect(pipe.received.isEmpty)
        let request = try #require(terminal.pasteReview)
        #expect(terminal.approvePaste(request))
        #expect(pipe.received == [Data("one\rtwo".utf8)])
        #expect(terminal.draft == "my draft")
    }

    @Test func pasteReviewShowsHiddenLineBreaksAndDirectionMarksWithoutChangingInput() throws {
        let host = Computer(Profile(name: "Shell", endpoint: .init(host: "host.invalid", user: "test"), mode: .shell))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        host.terminals[1] = terminal
        host.selected = 1
        let pipe = CapturePipe()
        terminal.rawPipe = pipe
        terminal.ingest(.attached(45, 21, 0))
        let text = "one\rtwo\r\nthree\nfour\u{202E}abc\u{2066}L"
        terminal.paste(text, source: .clipboard)
        let request = try #require(terminal.pasteReview)
        #expect(request.preview.lines == 4)
        #expect(request.preview.text == "one\ntwo\nthree\nfour⟨U+202E⟩abc⟨U+2066⟩L")
        #expect(pipe.received.isEmpty)
        #expect(request.text.utf8.elementsEqual(text.utf8))
        #expect(terminal.approvePaste(request))
        #expect(pipe.received == [Data("one\rtwo\rthree\rfour\u{202E}abc\u{2066}L".utf8)])
        #expect(!terminal.approvePaste(request))
        terminal.type("\r\n")
        #expect(terminal.pasteReview?.preview.lines == 2)
        #expect(pipe.received.count == 1)
    }

    @Test func approvalCannotFollowAnotherTerminalOrConnectionOrOverwriteANewDraft() throws {
        let host = Computer(Profile(name: "Shell", endpoint: .init(host: "host.invalid", user: "test"), mode: .shell))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        let first = CapturePipe()
        let replacement = CapturePipe()
        host.terminals[1] = terminal
        host.terminals[2] = Terminal(id: 2, host: host)
        host.selected = 1
        terminal.rawPipe = first
        terminal.ingest(.attached(45, 21, 0))
        terminal.draft = "one\ntwo"
        func review() throws -> Terminal.PasteReview {
            #expect(!terminal.paste(terminal.draft, enter: true, source: .draft))
            return try #require(terminal.pasteReview)
        }
        let beforeSwitch = try review()
        host.selected = 2
        host.selected = 1
        #expect(!terminal.approvePaste(beforeSwitch))
        let beforeReconnect = try review()
        terminal.rawPipe = replacement
        #expect(!terminal.approvePaste(beforeReconnect))
        terminal.pasteReview = nil
        let beforeEdit = try review()
        terminal.draft += " edited"
        #expect(!terminal.approvePaste(beforeEdit))
        #expect(first.received.isEmpty && replacement.received.isEmpty)
        #expect(terminal.draft == "one\ntwo edited")
    }

    @Test func backspaceKeepsRepeatingWithoutHoldingTheUsersText() throws {
        let host = Computer(Profile(name: "Shell", endpoint: .init(host: "host.invalid", user: "test"), mode: .shell))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        let pipe = CapturePipe()
        terminal.rawPipe = pipe
        terminal.ingest(.attached(45, 21, 0))
        terminal.keyboard = true
        let input = TerminalInput()
        input.terminal = terminal
        input.enabledForInput = true
        let boundary = try #require(input.text)
        #expect(boundary.utf16.count == 1 && input.selectedRange.location == 1)
        for text in ["ş", "👨‍👩‍👧", "ı", "\u{200B}", "e\u{301}"] {
            input.insertText(text)
            #expect(pipe.received.last == Data(text.utf8))
            #expect(input.text == boundary && input.selectedRange == NSRange(location: 1, length: 0))
        }
        pipe.received.removeAll()
        for _ in 0..<20 { input.deleteBackward() }
        let range = NSValue(range: NSRange(location: 0, length: 1))
        for _ in 0..<7 {
            let accepted = input.textView(input, shouldChangeTextInRanges: [range], replacementText: "")
            #expect(!accepted)
        }
        #expect(pipe.received == Array(repeating: Data([127]), count: 27))
        #expect(input.text == boundary)
        // A live composition is local until committed. Erasing it cannot
        // erase a character from an earlier line in the terminal.
        input.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0))
        input.deleteBackward()
        input.unmarkText()
        #expect(pipe.received.count == 27)
        input.setMarkedText("にほん", selectedRange: NSRange(location: 3, length: 0))
        input.setMarkedText("日本", selectedRange: NSRange(location: 2, length: 0))
        input.unmarkText()
        #expect(pipe.received.count == 28 && pipe.received.last == Data("日本".utf8))
        input.enabledForInput = false
        input.deleteBackward()
        #expect(input.text.isEmpty && pipe.received.count == 28)
        input.enabledForInput = true
        input.deleteBackward()
        #expect(pipe.received.count == 29 && pipe.received.last == Data([127]))
        #expect(StripKey.code(4).repeats)
    }

    @Test func largeScrollbackAnchorsRespectTruncationAndUnsignedLimits() throws {
        let range = try #require(ScrollbackPosition(start: 12_000, top: 12_005, end: 12_020))
        #expect(range.fraction == 0.25)
        #expect(range.row(at: 0) == 12_000 && range.row(at: 0.75) == 12_015)
        #expect(range.row(at: 1.2) == 12_020 && range.row(at: .nan) == 12_005)
        #expect(ScrollbackPosition(start: 9, top: 4, end: 10) == nil)
        #expect(ScrollbackPosition(start: 0, top: 11, end: 10) == nil)
        let huge = try #require(ScrollbackPosition(start: 0, top: 5, end: .max))
        #expect(huge.row(at: 1) == .max && huge.row(at: Double(1).nextDown) < UInt64.max)
        #expect(ScrollbackPosition.shifted(5, by: Int.min) == 0)
        #expect(ScrollbackPosition.shifted(UInt64.max - 1, by: 3) == .max)
        #expect(ScrollbackPosition.shifted(3, by: -1) == 2)
    }

    @Test func promptMarksAreOnlyObservedWhileReceivingLiveTerminalOutput() throws {
        let fleet = Fleet(windows: ProfileWindows())
        defer { fleet.shutdown() }
        let host = fleet.add(Profile(name: "Demo", endpoint: .init(host: "test.invalid", user: "fixture")))
        let terminal = Terminal(id: 10, host: host)
        terminal.ingest(.attached(12, 3, 0))
        terminal.ingest(.numbered(5_000))
        terminal.ingest(.output(Data("\u{1b}]13".utf8)))
        terminal.ingest(.output(Data("3;A\u{7}main\r\n1\r\n2\r\n3\r\n".utf8)))
        let live = try #require(terminal.live)
        #expect(terminal.previousPrompt(before: live.first) == 5_000)
        terminal.ingest(.attached(12, 2, 1))
        terminal.ingest(.numbered(5_003))
        #expect(terminal.previousPrompt(before: live.first) == 5_000)
        terminal.ingest(.output(Data([97])))
        #expect(terminal.previousPrompt(before: 5_003) == 5_000)
        terminal.detach()
        terminal.ingest(.attached(12, 3, 1))
        terminal.ingest(.numbered(5_002))
        terminal.ingest(.output(Data([97])))
        #expect(terminal.previousPrompt(before: 5_002) == nil)
    }

    @Test func movingThroughHistoryNeverSendsKeysToTheActiveProgram() throws {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        let host = fleet.add(
            Profile(name: "Demo", endpoint: .init(host: "test.invalid", user: "fixture"), mode: .shell))
        defer { fleet.shutdown() }
        host.state = .online
        _ = host.shells.add(.init(program: nil, session: ""))
        host.syncShells()
        fleet.show(host)
        let terminal = try #require(host.selectedTerminal)
        let pipe = CapturePipe()
        let screen = Screen(24, 6)
        screen.keepHistory()
        terminal.ready = true
        terminal.live = screen
        terminal.rawPipe = pipe
        let shortcuts = fleet.workspaceKeys()
        func command(_ keys: String) throws {
            try #require(shortcuts.first { $0.shortcut == keys }).action()
        }
        screen.feed(Data((0..<240).map { "row \($0)\r\n" }.joined().utf8))
        try command("⌘↑")
        let top = try #require(terminal.historyPosition)
        #expect(top.top == screen.start && top.end == screen.first && top.fraction == 0)
        #expect(terminal.visible?.transcript.contains("row 0") == true)
        try command("⇧⌘↓")
        #expect(terminal.historyTop == top.start + 4)
        try command("⇧⌘↑")
        #expect(terminal.historyTop == top.start)
        terminal.selectVisibleText()
        #expect(terminal.selection?.1 == CellPoint(row: 5, col: 23))
        terminal.seek(0.50, within: top)
        #expect(terminal.historyTop == top.row(at: 0.50) && terminal.selection == nil)
        let generation = terminal.scrollGeneration
        try command("⌘↓")
        #expect(terminal.visible === screen && terminal.historyPosition == nil)
        #expect(terminal.scrollGeneration != generation)
        let rows = (0..<3).map { index -> UInt64 in
            screen.feed(Data("\u{1b}]133;A\u{7}demo \(index)\r\n".utf8))
            let row = screen.prompt(from: .max, forward: false)
            screen.feed(Data(String(repeating: "test\r\n", count: 8).utf8))
            return row ?? .max
        }
        try command("⌥⇧⌘↑")
        #expect(terminal.historyTop == rows[2])
        try command("⌥⇧⌘↑")
        #expect(terminal.historyTop == rows[1])
        try command("⌥⇧⌘↓")
        #expect(terminal.historyTop == rows[2])
        try command("⌥⇧⌘↓")
        #expect(terminal.historyTop == nil)
        screen.feed(Data("\u{1b}[?1049h".utf8))
        #expect(screen.alternate)
        for key in ["⌘↑", "⇧⌘↓", "⇧⌘↑", "⌥⇧⌘↑", "⌥⇧⌘↓", "⌘↓"] { try command(key) }
        #expect(terminal.visible === screen && terminal.historyPosition == nil)
        #expect(pipe.received.isEmpty)
    }

    @Test func aHardwareShortcutCanOnlySendToTheActivePane() throws {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        let host = fleet.add(
            Profile(name: "Demo", endpoint: .init(host: "test.invalid", user: "fixture"), mode: .shell))
        host.state = .online
        let id = host.shells.add(.init(program: nil, session: ""))
        host.syncShells()
        fleet.show(host)
        let terminal = try #require(host.selectedTerminal)
        #expect(terminal.id == id)
        let pipe = CapturePipe()
        terminal.ready = true
        terminal.live = Screen(20, 8)
        terminal.rawPipe = pipe
        let previous = Preferences.shared.shortcuts
        defer { Preferences.shared.shortcuts = previous }
        var macro = Shortcut(label: "Lab", text: "fixture", enter: true, digit: 4)
        let collision = Shortcut(label: "Conflict", text: "example", digit: 4)
        #expect(macro.conflicts(in: [collision, macro]))
        #expect(!macro.conflicts(in: [macro]))
        Preferences.shared.shortcuts = [macro, collision]
        #expect(!fleet.workspaceKeys().contains { $0.shortcut == "⌃⌘4" })
        Preferences.shared.shortcuts = [macro]
        let review = try #require(fleet.workspaceKeys().first { $0.shortcut == "⌃⌘4" })
        review.action()
        guard case .reviewShortcut(host.id, id, macro.id) = fleet.panel else {
            Issue.record("Missing review")
            return
        }
        #expect(pipe.received.isEmpty)
        macro.runOnKey = true
        Preferences.shared.shortcuts = [macro]
        fleet.panel = .commands
        let match = try #require(fleet.results("Lab").first)
        #expect(match.shortcut == "⌃⌘4" && !match.detail.contains("fixture"))
        fleet.panel = nil
        match.action()
        guard case .reviewShortcut = fleet.panel else {
            Issue.record("Palette bypassed review")
            return
        }
        #expect(pipe.received.isEmpty)
        fleet.panel = nil
        let trigger = try #require(fleet.workspaceKeys().first { $0.shortcut == "⌃⌘4" })
        trigger.action()
        #expect(pipe.received == [Data("fixture\r".utf8)])
        terminal.inputIssue = .unsent
        trigger.action()
        terminal.inputIssue = nil
        fleet.panel = .compose(host.id, id)
        trigger.action()
        fleet.panel = nil
        fleet.locked = true
        trigger.action()
        fleet.locked = false
        terminal.isFinding = true
        trigger.action()
        terminal.isFinding = false
        fleet.suspended = true
        trigger.action()
        fleet.suspended = false
        Preferences.shared.shortcuts = []
        trigger.action()
        #expect(pipe.received.count == 1)
    }

    @Test func shortcutEncodingUsesActiveTerminalModes() throws {
        let screen = Screen(80, 24)
        var shortcut = Shortcut(
            label: "Prefix", text: "",
            sequence: [
                KeyChord(text: "b", modifiers: 4), KeyChord(code: 9),
            ])
        #expect(shortcut.encoded(on: screen) == Data([2, 27, 91, 65]))
        screen.feed(Data("\u{1b}[?1h".utf8))
        #expect(shortcut.encoded(on: screen) == Data([2, 27, 79, 65]))
        shortcut.sequence?.append(KeyChord(text: "too long"))
        #expect(!shortcut.valid && shortcut.encoded(on: screen) == nil)
        var paste = Shortcut(label: "Status", text: "git status")
        paste.enter = true
        #expect(paste.encoded(on: screen) == Data("git status\r".utf8))
    }

    @Test func strokeMatchingKeepsOrientationAndRejectsAmbiguity() throws {
        let defaults = GestureBinding.defaults
        for binding in defaults {
            let path = binding.points.map { CGPoint(x: $0.x * 175 + 28, y: $0.y * 175 + 107) }
            let result = try #require(StrokeMatcher.match(path, against: defaults))
            #expect(result.binding.action == binding.action)
            #expect(result.score > 0.945)
        }
        let line = [CGPoint(x: 8, y: 2), CGPoint(x: 12, y: 2), CGPoint(x: 85, y: 5)]
        #expect(StrokeMatcher.match(line, against: defaults)?.binding.action == .tab)
        #expect(StrokeMatcher.match(line.reversed(), against: defaults)?.binding.action == .escape)
        #expect(StrokeMatcher.match([.zero, .zero], against: defaults) == nil)
        #expect(StrokeMatcher.match([.zero, CGPoint(x: 20, y: 20)], against: defaults) == nil)
        #expect(StrokeMatcher.match([.zero, CGPoint(x: 0, y: 90)], against: defaults) == nil)
        let duplicate = GestureBinding(action: .overview, points: try #require(StrokeMatcher.normalize(line)))
        #expect(StrokeMatcher.match(line, against: defaults + [duplicate]) == nil)
    }

    private func colorSample(_ image: CGImage, x: Int, y: Int) throws -> [UInt8] {
        let bounds = CGRect(x: x, y: y, width: 1, height: 1)
        let sample = try #require(image.cropping(to: bounds))
        var rgba = [UInt8](repeating: 0, count: 4)
        try rgba.withUnsafeMutableBytes { bytes in
            let ctx = try #require(
                CGContext(
                    data: bytes.baseAddress, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
                    space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
            ctx.draw(sample, in: CGRect(x: 0, y: 0, width: 1, height: 1))
        }
        return rgba
    }

    private func referenceImage(_ size: CGSize) -> UIImage {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 2
        return UIGraphicsImageRenderer(size: size, format: format).image { target in
            UIColor.red.setFill()
            target.fill(.init(origin: .zero, size: size))
            UIColor.blue.setFill()
            target.fill(.init(x: 0, y: 0, width: size.width, height: size.height / 5))
        }
    }

    @Test func cancelledDragCannotResumeOnTheSameTouch() {
        var sequence = TouchSequence.ready
        let interrupted = [
            sequence.move(enabled: true), sequence.interrupt(), sequence.interrupt(),
            sequence.move(enabled: true), sequence.finish(),
        ]
        #expect(interrupted == [true, true, false, false, false])
        let disabled = [sequence.move(enabled: false), sequence.move(enabled: true), sequence.finish()]
        #expect(disabled == [false, false, false])
        let next = [sequence.move(enabled: true), sequence.finish(), sequence.finish()]
        #expect(next == [true, true, false])
    }

    @Test func markupUsesTheLargerDrawingAreaAndKeepsBothBarsOffTheHinge() throws {
        let landscape = CGSize(width: 840, height: 580)
        let portrait = CGSize(width: 390, height: 830)
        func fit(_ area: CGSize, _ image: CGSize) -> CGFloat {
            min(area.width / image.width, area.height / image.height)
        }
        for size in [CGSize(width: 320, height: 502), portrait, landscape, CGSize(width: 820, height: 1120)] {
            for image in [landscape, portrait, CGSize(width: 800, height: 800)] {
                let view = MarkupLayout(size: size, image: image, division: nil)
                let bounds = CGRect(origin: .zero, size: size)
                #expect(bounds.contains(view.tools) && bounds.contains(view.actions) && bounds.contains(view.canvas))
                #expect(view.tools.intersection(view.canvas).isEmpty)
                #expect(view.actions.intersection(view.canvas).isEmpty)
                let below = CGSize(width: size.width, height: size.height - 112)
                let side = CGSize(width: size.width - 56, height: size.height - 56)
                #expect(fit(view.canvas.size, image) == max(fit(side, image), fit(below, image)))
            }
        }

        for gap in [CGRect(x: 385, y: 0, width: 20, height: 580), CGRect(x: 0, y: 250, width: 840, height: 20)] {
            let fold = try #require(DisplayDivision(frame: gap, in: landscape, minimum: .init(width: 250, height: 174)))
            let view = MarkupLayout(size: landscape, image: portrait, division: fold)
            for area in [view.canvas, view.actions, view.tools] {
                #expect(!area.intersects(gap))
            }
            #expect(!view.canvas.intersects(view.tools))
            #expect(!view.canvas.intersects(view.actions))
            #expect(view.actions.maxY + 44 <= view.tools.minY)
        }
    }

    @Test func interruptedCoverIsExportedWhileUnfinishedMarksBlockSharing() throws {
        let size = CGSize(width: 100, height: 60)
        let capture = Capture(image: referenceImage(size))
        capture.draw(.init(x: 4, y: 7), in: size)
        capture.finishDrawing(interrupted: true)
        #expect(capture.preview.isEmpty)
        capture.tool = .cover
        capture.draw(.init(x: 25, y: 15), in: size)
        capture.draw(.init(x: 75, y: 45), in: size)
        #expect(capture.preview.count == 1 && capture.marks.isEmpty)
        #expect(throws: CocoaError.self) { try capture.rendered() }
        capture.finishDrawing(interrupted: true)
        capture.finishDrawing()
        #expect(capture.drawing == nil && capture.marks.count == 1)
        let pixels = try #require(try capture.rendered().cgImage)
        #expect(try colorSample(pixels, x: 100, y: 60) == [0, 0, 0, 255])
        capture.undo()
        #expect(capture.preview.isEmpty)
    }

    @Test func aTapOrStraightLineCoversPixelsIncludingAtTheEdges() throws {
        let size = CGSize(width: 100, height: 60)
        let capture = Capture(image: referenceImage(size))
        capture.tool = .cover
        capture.draw(.init(x: 0, y: 0), in: size)
        capture.finishDrawing()
        #expect(capture.marks.count == 1)
        capture.draw(.init(x: 100, y: 60), in: size)
        capture.finishDrawing(interrupted: true)
        capture.draw(.init(x: 88.7, y: 25.2), in: size)
        capture.draw(.init(x: 10.2, y: 25.2), in: size)
        capture.finishDrawing()
        let exported = try #require(try capture.rendered().pngData())
        let pixels = try #require(UIImage(data: exported)?.cgImage)
        for (x, y) in [(0, 0), (199, 119), (20, 50), (90, 50), (177, 50)] {
            #expect(try colorSample(pixels, x: x, y: y) == [0, 0, 0, 255])
        }
        #expect(try colorSample(pixels, x: 100, y: 74) == [255, 0, 0, 255])
        capture.undo()
        #expect(try colorSample(try #require(try capture.rendered().cgImage), x: 90, y: 50) == [255, 0, 0, 255])
        capture.restore()
        #expect(capture.marks.count == 3)
    }

    @Test func everyTouchedPixelInAFractionalCoverIsFullyOpaque() throws {
        let size = CGSize(width: 100, height: 60)
        let capture = Capture(image: referenceImage(size))
        capture.tool = .cover
        capture.draw(.init(x: 72.1, y: 49.05), in: size)
        capture.draw(.init(x: 21.45, y: 11.4), in: size)
        capture.finishDrawing()
        let pixels = try #require(try capture.rendered().cgImage)
        for (x, y) in [(42, 22), (144, 98), (144, 22), (42, 98)] {
            #expect(try colorSample(pixels, x: x, y: y) == [0, 0, 0, 255])
        }
        #expect(try colorSample(pixels, x: 145, y: 80) == [255, 0, 0, 255])
        #expect(capture.summary.contains("cover (42, 22) → (145, 99)"))
    }

    @Test func reviewedPictureKeepsItsNoteAndCoveredPixelsWhileEditingContinues() throws {
        let size = CGSize(width: 100, height: 60)
        let capture = Capture(image: referenceImage(size))
        capture.note = "Ready to share"
        capture.tool = .cover
        capture.draw(.init(x: 25, y: 15), in: size)
        capture.draw(.init(x: 75, y: 45), in: size)
        #expect(throws: CocoaError.self) { try Attachment.picture(capture) }
        capture.finishDrawing()
        let expected = capture.summary
        let picture = try Attachment.picture(capture)
        capture.note = "Private follow-up"
        capture.undo()
        #expect(capture.summary != expected)
        #expect(picture.name == "Preview.png")
        #expect(picture.screenSummary == expected)
        #expect(expected.contains("Ready to share"))
        #expect(expected.contains("cover (50, 30) → (150, 90)"))
        let pixels = try #require(UIImage(data: picture.bytes)?.cgImage)
        #expect(try colorSample(pixels, x: 100, y: 60) == [0, 0, 0, 255])
        #expect(try Attachment.image(picture.bytes, named: "Imported").screenSummary == nil)
    }

    @Test func markupExportsOpaqueRedactionsAndPixelCoordinates() throws {
        let size = CGSize(width: 100, height: 60)
        let capture = Capture(image: referenceImage(size))
        var area = Mark(tool: .cover, color: .red)
        area.add(.init(x: 25, y: 15), size: size)
        area.add(.init(x: 75, y: 45), size: size)
        capture.append(area)
        var pin = Mark(tool: .pin, color: .orange)
        pin.add(.init(x: 105, y: 70), size: size)
        capture.append(pin)
        #expect(capture.summary.contains("cover (50, 30) → (150, 90)"))
        #expect(capture.summary.contains("#1 (199, 119)"))
        capture.undo()
        capture.undo()
        #expect(capture.marks.isEmpty)
        capture.restore()
        capture.restore()
        let exported = try #require(try capture.rendered().pngData())
        let pixels = try #require(UIImage(data: exported)?.cgImage)
        #expect(pixels.width == 200 && pixels.height == 120)
        #expect(try colorSample(pixels, x: 100, y: 60) == [0, 0, 0, 255])
        #expect(try colorSample(pixels, x: 19, y: 70) == [255, 0, 0, 255])
        capture.undo()
        capture.append(area)
        #expect(capture.redo.isEmpty)
    }

    @Test func recordingIsSilentAndKeepsGeometryAcrossOrientationChanges() async throws {
        let clip = try PageClip()
        let first = try #require(referenceImage(.init(width: 160, height: 120)).cgImage)
        let portrait = try #require(referenceImage(.init(width: 120, height: 160)).cgImage)
        let writer = try PageMovie(url: clip.url, width: 320, height: 240)
        for index in 0..<8 {
            try await writer.append(index < 4 ? first : portrait, at: Double(index) / 12)
        }
        let count = try await writer.finish(at: 0.8)
        #expect(count == 8)
        let asset = AVURLAsset(url: clip.url)
        let videos = try await asset.loadTracks(withMediaType: .video)
        let audio = try await asset.loadTracks(withMediaType: .audio)
        #expect(videos.count == 1 && audio.isEmpty)
        let duration = try await asset.load(.duration)
        #expect(abs(duration.seconds - 0.8) < 0.05)
        let generator = AVAssetImageGenerator(asset: asset)
        generator.requestedTimeToleranceBefore = .zero
        generator.requestedTimeToleranceAfter = .zero
        let start = try await generator.image(at: .zero).image
        #expect(start.width == 320 && start.height == 240)
        #expect(try colorSample(start, x: 150, y: 12)[2] > 180)
        #expect(try colorSample(start, x: 150, y: 200)[0] > 180)
        let end = try await generator.image(at: CMTime(seconds: 0.6, preferredTimescale: 600)).image
        #expect(try colorSample(end, x: 12, y: 100)[0] < 36)
        #expect(try colorSample(end, x: 150, y: 100)[0] > 180)
    }

    @Test func viewerCanLoad() {
        let screen = ms_new(80, 24)
        defer { ms_free(screen) }
        let frame = ms_frame(screen)
        #expect(frame.columns == 80 && frame.rows == 24)
    }

    @Test func committedTextAndTerminalModes() {
        let screen = Screen(48, 15)
        screen.feed(Data("\u{1b}[?2004h\u{1b}[?1h\u{1b}[38;2;102;120;255mİstanbul 🪐 かんじ\r\n".utf8))
        #expect(screen.text.contains("İstanbul 🪐 かんじ"))
        #expect(screen.paste("one\ntwo") == Data("\u{1b}[200~one\ntwo\u{1b}[201~".utf8))
        #expect(screen.key(9, 0, "", 0) == Data("\u{1b}OA".utf8))
        #expect(screen.key(0, 4, "c", 0) == Data([3]))
        #expect(screen.key(0, 0, "ğ", 0) == Data("ğ".utf8))
        #expect(screen.key(0, 0, "🧑🏾‍🚀", 0) == Data("🧑🏾‍🚀".utf8))
        screen.feed(Data("\u{1b}[?1049hOTHER\u{1b}[?1049l".utf8))
        #expect(screen.text.contains("İstanbul"))
        #expect(!screen.text.contains("OTHER"))
    }

    private final class PathPipe: BridgePipe {
        let stream = AsyncThrowingStream<SSHOutput, Error>.makeStream()
        var output: AsyncThrowingStream<SSHOutput, Error> { stream.stream }
        private let frames = OSAllocatedUnfairLock(initialState: [Data]())
        var sent: [Data] { frames.withLock { $0 } }
        func write(_ data: Data) { frames.withLock { $0.append(data) } }
        func close() { stream.continuation.finish() }
    }

    private struct ViewerFixture {
        let host: Computer
        let pipe: PathPipe
        let bridge: Bridge
        let terminal: Terminal
        let task: Task<Void, Never>

        @MainActor
        init(_ host: Computer) async throws {
            let pipe = PathPipe()
            let bridge = Bridge(pipe)
            self.pipe = pipe
            self.bridge = bridge
            self.host = host
            terminal = Terminal(id: 1, host: host)
            host.bridge = bridge
            host.showing = true
            host.terminals = [1: terminal, 2: Terminal(id: 2, host: host)]
            host.selected = 1
            host.layout.rows = [.terminal(1), .terminal(2)]
            task = Task { try? await bridge.run(pipe, device: nil, keeper: nil) { _ in } }
            pipe.stream.continuation.yield(.bytes(Data("MOONBR01".utf8) + Data(0..<28)))
            for _ in 0..<150 where !bridge.ready { try await Task.sleep(for: .milliseconds(2)) }
            try #require(bridge.ready)
            host.state = .online
            host.reconcile()
        }
        @MainActor func finish() {
            host.disconnect()
            task.cancel()
        }
        @MainActor func views(_ id: UInt32 = 1) throws -> [UInt8] {
            try requests(.attach(id))
        }
        @MainActor func requests(_ command: Request) throws -> [UInt8] {
            let req = try command.encode()
            return pipe.sent.compactMap { data -> UInt8? in
                guard data.first == 1, data.count >= 18, data.suffix(req.count) == req else { return nil }
                return data[1]
            }
        }
        func receive(_ id: UInt8, _ bytes: [UInt8]? = nil) {
            var packet = Data([3, id, 0, 0, 0, 0, 0, 0, 0])
            if let bytes {
                packet =
                    Data([2, id, 0, 0, 0, UInt8(bytes.count + 4), 0, 0, 0, UInt8(bytes.count), 0, 0, 0]) + Data(bytes)
            }
            pipe.stream.continuation.yield(.bytes(packet))
        }
        func screen(_ id: UInt8, waiting: UInt8 = 0) {
            receive(id, [8, 24, 0, 80, 0, waiting, 0, 0, 0, 0, 0, 0, 0])
        }
        func page(_ stream: UInt8, top: UInt8 = 79, start: UInt8 = 0) {
            func row(_ value: UInt8) -> [UInt8] { [value] + Array(repeating: 0, count: 7) }
            let range = row(top) + row(start) + row(180)
            let text = Array("row \(top)".utf8)
            receive(stream, [11] + range + [UInt8(text.count), 0, 0, 0] + text)
        }
        @MainActor func interactiveFleet() async throws -> Fleet {
            let fleet = Fleet(windows: ProfileWindows())
            fleet.computers = [host]
            fleet.focused = host.id
            fleet.locked = false
            fleet.started = true
            fleet.scene(.active)
            fleet.compactColumn = .detail
            screen(try #require(try views().first))
            try await until { terminal.canType }
            terminal.keyboard = true
            return fleet
        }
        @MainActor func evictReadingPane() async throws {
            screen(try #require(try views().first))
            try await until { terminal.canType }
            terminal.ingest(.output(Data((0..<120).map { "row \($0)\r\n" }.joined().utf8)))
            try #require(terminal.beginPan())
            _ = terminal.pages.move(-18, on: terminal)
            terminal.finishPan()
            try #require(terminal.historyTop == 79)
            weak let screen = terminal.live
            weak let page = terminal.visible
            host.select(2)
            host.trimCache(aggressive: true)
            #expect(screen == nil && page == nil && terminal.visible == nil)
            #expect(!terminal.showingHistory)
        }
        @MainActor func returnToPane(_ text: String = "live") {
            host.select(1)
            terminal.ingest(.attached(80, 24, UInt64(text.utf8.count)))
            terminal.ingest(.numbered(180))
            terminal.ingest(.output(Data(text.utf8)))
        }
        @MainActor func readingRequest(_ count: Int = 1, at top: UInt64 = 79) async throws -> UInt8 {
            try await until { try requests(.scroll(1, top)).count == count }
            return try #require(try requests(.scroll(1, top)).last)
        }
        @MainActor func until(_ condition: () throws -> Bool) async throws {
            for _ in 0..<240 {
                if try condition() { return }
                try await Task.sleep(for: .milliseconds(5))
            }
            try #require(try condition())
        }
    }

    @Test func aLateWorkspaceReplyCannotOverrideAnExplicitReturnToTheOriginalTab() async throws {
        enum Choice: CaseIterable { case tap, keyboard, awayAndBack }
        for choice in Choice.allCases {
            let f = try await ViewerFixture(sample())
            defer { f.finish() }
            let fleet = try await f.interactiveFleet()
            fleet.openWorkspace(on: f.host) { _ in 3 }
            #expect(!f.terminal.canType)
            // Choose before the server can acknowledge the new terminal.
            switch choice {
            case .keyboard: f.host.selectFromKeyboard(1)
            case .tap: fleet.select(f.host, 1)
            case .awayAndBack:
                fleet.select(f.host, 2)
                f.returnToPane()
            }
            #expect(f.terminal.canType)
            try await f.until { f.host.workspaceOpening == nil }
            #expect(fleet.currentTerminal === f.terminal)
        }
    }

    @Test func openingWithoutProjectsCannotSendToThePreviousShellOrOverrideASwitch() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        let fleet = try await f.interactiveFleet()
        f.terminal.firstFolder = "/work"
        let heldPress = f.terminal.keyBarSession
        fleet.newTerminal(on: f.host)
        #expect(!f.terminal.acceptsKeyBar(in: fleet, session: heldPress))
        #expect(!f.terminal.send(Data("x".utf8)))
        #expect(f.terminal.inputIssue == .unsent)
        #expect(f.bridge.unacknowledgedWrites == 0)
        try await f.until { try !f.requests(.open([], "/work")).isEmpty }
        let stream = try #require(try f.requests(.open([], "/work")).first)
        fleet.select(f.host, 2)
        f.receive(stream, [1, 3, 0, 0, 0])
        f.screen(try #require(try f.views(2).first))
        try await f.until {
            f.host.workspaceOpening == nil && (f.host.selected == 3 || f.host.selectedTerminal?.ready == true)
        }
        #expect(f.host.selected == 2)
        #expect(f.host.selectedTerminal?.canType == true)
    }

    @Test func openingALegacySplitWaitsForTheJoinAndHonorsAnExplicitReselection() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        let fleet = try await f.interactiveFleet()
        f.terminal.firstFolder = "/work"
        fleet.split(f.terminal, on: f.host, toward: .right)
        #expect(!f.terminal.canType)
        try await f.until { try !f.requests(.open([], "/work")).isEmpty }
        let open = try #require(try f.requests(.open([], "/work")).first)
        f.receive(open, [1, 3, 0, 0, 0])
        try await f.until { try !f.requests(.join(3, 1, .right)).isEmpty }
        let join = try #require(try f.requests(.join(3, 1, .right)).first)
        #expect(!f.terminal.canType)
        fleet.select(f.host, 1)
        #expect(f.terminal.canType)
        f.receive(join, [3])
        try await f.until { f.host.workspaceOpening == nil }
        #expect(f.host.selected == 1)
    }

    @Test func closingOrLeavingTheWorkspaceCancelsPendingFocus() async throws {
        for closing in [false, true] {
            let f = try await ViewerFixture(sample())
            defer { f.finish() }
            let fleet = try await f.interactiveFleet()
            fleet.openWorkspace(on: f.host) { _ in 3 }
            if closing {
                try #require(fleet.prepareClose(f.host, id: 1, helpers: []))
                fleet.cancelClose()
            } else {
                let other = sample()
                fleet.computers.append(other)
                fleet.show(other)
                fleet.show(f.host)
            }
            try await f.until { f.host.workspaceOpening == nil }
            #expect(f.host.selected == 1)
            #expect(!f.terminal.isClosing)
        }
    }

    @Test func aFailedOpenNeverReplaysInputOrAcceptsReturnAfterDroppedKeys() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        let fleet = try await f.interactiveFleet()
        fleet.openWorkspace(on: f.host) { _ in throw WorkspaceIssue.busy }
        #expect(!f.terminal.send(Data("wrong".utf8)))
        try await f.until { f.host.workspaceOpening == nil }
        #expect(fleet.notice != nil)
        #expect(f.terminal.inputReady && !f.terminal.canType)
        #expect(!f.terminal.send(Data([13])))
        #expect(f.bridge.unacknowledgedWrites == 0)
        f.terminal.resumeTyping()
        #expect(f.terminal.canType)
        #expect(f.bridge.unacknowledgedWrites == 0)
        fleet.openWorkspace(on: f.host) { _ in 3 }
        f.host.disconnect()
        try await f.until { f.host.workspaceOpening == nil }
        #expect(f.host.selected == 1)
        #expect(!f.terminal.canType)
    }

    @Test func evictedPaneReloadsItsReadingRowWithoutRetainingEitherScreen() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        try await f.evictReadingPane()
        f.returnToPane()
        let stream = try await f.readingRequest()
        f.page(stream)
        try await f.until { f.terminal.historyTop == 79 }
        #expect(f.terminal.visible?.text.hasPrefix("row 79") == true)
        #expect(f.terminal.live?.text.hasPrefix("live") == true)
    }

    @Test func anAlternateScreenCancelsAnEvictedReadingRowEvenDuringReload() async throws {
        for pending in [false, true] {
            let f = try await ViewerFixture(sample())
            defer { f.finish() }
            try await f.evictReadingPane()
            let alternate = "\u{1b}[?1049hother"
            if pending {
                f.returnToPane()
                let stream = try await f.readingRequest()
                f.terminal.ingest(.output(Data(alternate.utf8)))
                f.page(stream)
            } else {
                f.returnToPane(alternate)
            }
            try await Task.sleep(for: .milliseconds(40))
            if !pending { #expect(try f.requests(.scroll(1, 79)).isEmpty) }
            #expect(f.terminal.visible?.alternate == true)
            #expect(!f.terminal.showingHistory)
        }
    }

    @Test func anEvictedReadingRowDefersReflowUntilInputCancelsTheReload() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        try await f.evictReadingPane()
        let cover = GridSize(columns: 45, rows: 27, cellWidth: 24, cellHeight: 45, colors: [0, 1, 2])
        f.terminal.grid = cover
        f.returnToPane()
        let stream = try await f.readingRequest()
        let claim = try Request.present(1, cover, claim: true).encode()
        #expect(!f.pipe.sent.contains { $0.suffix(claim.count) == claim })
        #expect(f.terminal.send(Data("x".utf8)))
        #expect(f.pipe.sent.contains { $0.suffix(claim.count) == claim })
        f.page(stream)
        try await Task.sleep(for: .milliseconds(40))
        #expect(!f.terminal.showingHistory)
        #expect(f.terminal.visible?.text.hasPrefix("live") == true)
    }

    @Test func anEarlyReconnectScreenWaitsForTheSidebarBeforeReloadingHistory() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        try await f.evictReadingPane()
        f.host.state = .dialing
        f.host.select(1)
        f.terminal.attach()
        f.terminal.ingest(.attached(80, 24, 0))
        f.terminal.ingest(.numbered(180))
        #expect(try f.requests(.scroll(1, 79)).isEmpty)
        f.host.state = .online
        f.host.reconcile()
        let stream = try await f.readingRequest()
        f.host.reconcile()
        f.page(stream)
        try await f.until { f.terminal.historyTop == 79 }
        #expect(try f.requests(.scroll(1, 79)) == [stream])
    }

    @Test func interruptedHistoryRestoresOnlyTheRowsStillAvailableOnTheKeeper() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        try await f.evictReadingPane()
        f.returnToPane()
        let stale = try await f.readingRequest()
        f.host.select(2)
        f.host.trimCache(aggressive: true)
        f.returnToPane()
        let current = try await f.readingRequest(2)
        f.page(stale)
        f.page(current, top: 121, start: 121)
        try await f.until { f.terminal.historyTop == 121 }
        #expect(f.terminal.visible?.text.hasPrefix("row 121") == true)
        f.host.select(2)
        f.host.trimCache(aggressive: true)
        f.returnToPane()
        let last = try await f.readingRequest(at: 121)
        f.page(last, top: 180, start: 180)
        try await f.until { f.terminal.canSwitchStream }
        #expect(f.terminal.visible?.text.hasPrefix("live") == true)
    }

    @Test func aNewTerminalWithTheSameNumberCannotInheritAnEvictedReadingRow() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        try await f.evictReadingPane()
        f.host.clearWorkspace()
        let replacement = Terminal(id: 1, host: f.host)
        f.host.terminals[1] = replacement
        f.host.layout.rows = [.terminal(1)]
        f.host.select(1)
        replacement.ingest(.attached(80, 24, 3))
        replacement.ingest(.numbered(180))
        replacement.ingest(.output(Data("new".utf8)))
        try await Task.sleep(for: .milliseconds(40))
        #expect(try f.requests(.scroll(1, 79)).isEmpty)
        #expect(replacement.visible?.text.hasPrefix("new") == true)
    }

    @Test func aClosedViewerReopensOnTheSameBridgeWithoutReplayingInput() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        let first = try #require(try f.views().first)
        f.screen(first)
        try await f.until { f.terminal.canType }
        f.terminal.keyboard = true
        let previous = try #require(f.terminal.live)
        previous.feed(Data("\u{1b}[?1002h\u{1b}[?1006h".utf8))
        let hit = GridProjection.Hit(cell: .init(row: 2, col: 1), x: 15, y: 40)
        #expect(f.terminal.sendWheel(1, on: previous, at: hit))
        f.terminal.key(9)
        let writes = f.bridge.unacknowledgedWrites
        #expect(writes == 2)
        f.receive(first)
        try await f.until { !f.terminal.canType }
        #expect(f.terminal.keyboard && f.terminal.live === previous && f.host.online)
        try await f.until { try f.views().count > 1 }
        #expect(try f.views().count == 2)
        #expect(f.host.notice == nil)
        let second = try #require(try f.views().last)
        #expect(second != first)
        f.screen(first)
        f.screen(second, waiting: 3)
        try await Task.sleep(for: .milliseconds(40))
        #expect(!f.terminal.canType && f.terminal.live === previous)
        f.receive(second, [6, 3, 0, 0, 0, 65, 66, 67])
        try await f.until { f.terminal.canType }
        #expect(f.terminal.live !== previous && f.terminal.live?.text.contains("ABC") == true)
        #expect(!f.terminal.sendWheel(1, on: previous, at: hit))
        #expect(f.bridge.unacknowledgedWrites == writes)
        let current = try #require(f.terminal.live)
        current.feed(Data("\u{1b}[?1002h\u{1b}[?1006h".utf8))
        #expect(f.terminal.sendWheel(1, on: current, at: hit))
        f.terminal.key(10)
        #expect(f.bridge.unacknowledgedWrites == writes + 2 && f.bridge.ready && f.host.bridge === f.bridge)
    }

    @Test func leavingDuringRepairNeverReattachesAnInvisiblePanel() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        let first = try #require(try f.views().first)
        f.screen(first)
        try await f.until { f.terminal.canType }
        f.receive(first)
        try await f.until { !f.terminal.canType }
        f.host.select(2)
        let other = try #require(try f.views(2).last)
        f.screen(other)
        let second = try #require(f.host.terminals[2])
        try await f.until { second.canType }
        try await Task.sleep(for: .milliseconds(300))
        #expect(try f.views().count == 1)
        #expect(try f.views(2).count == 1)
        #expect(!f.terminal.canType && second.canType)
        #expect(f.host.notice == nil)
    }

    @Test func finishedProgramsAreNeverOpenedAgainByViewerRepair() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        let first = try #require(try f.views().first)
        f.screen(first)
        try await f.until { f.terminal.canType }
        f.receive(first, [3])
        f.receive(first)
        try await f.until { !f.terminal.canType }
        try await Task.sleep(for: .milliseconds(320))
        #expect(try f.views().count == 1)
        #expect(f.host.notice == nil)
    }

    @Test func repairingOnePaneLeavesTheOtherPaneAndItsPendingWriteAlone() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        f.host.expanded = true
        f.host.roomForPanes = true
        f.host.layout.rows = [.split(horizontal: true, children: [.terminal(1), .terminal(2)], weights: [1, 1])]
        f.host.reconcile()
        let left = try #require(try f.views(1).first)
        let right = try #require(try f.views(2).first)
        let other = try #require(f.host.terminals[2])
        f.screen(left)
        f.screen(right)
        try await f.until { f.terminal.canType && other.canType }
        let previous = other.live
        f.receive(left)
        try await f.until { !f.terminal.canType }
        #expect(other.canType && f.host.online)
        other.key(9)
        #expect(f.bridge.unacknowledgedWrites == 1)
        for _ in 0..<8 { f.host.reconcile() }
        try await f.until { try f.views().count == 2 }
        let repair = try #require(try f.views().last)
        f.screen(repair)
        try await f.until { f.terminal.canType }
        #expect(try f.views(2) == [right])
        #expect(f.host.health.viewerClosures == 1 && f.host.health.repairedViews == 1)
        #expect(f.host.health.events.map(\.kind) == [.viewerClosed, .viewerRepaired])
        #expect((f.host.health.events.last?.duration ?? -1) >= 50)
        #expect(other.live === previous && other.canType && f.bridge.unacknowledgedWrites == 1)
        let report = Diagnostics.report([f.host])
        #expect(report.contains("view closed=1") && report.contains("recovered=1"))
        #expect(report.contains("ready=2") && report.contains("pending writes=1"))
        #expect(!report.contains("studio.invalid") && !report.contains("tester"))
    }

    @Test func serverRefusalRequiresDeliberateRefreshAndDoesNotEraseAnUnconfirmedLine() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        let first = try #require(try f.views().first)
        f.screen(first)
        try await f.until { f.terminal.canType }
        f.terminal.inputIssue = .unconfirmed
        let reason = Array("sensitive refusal".utf8)
        f.receive(first, [4, UInt8(reason.count), 0, 0, 0] + reason)
        try await f.until { f.terminal.needsScreenRefresh }
        for _ in 0..<4 { f.host.reconcile() }
        try await Task.sleep(for: .milliseconds(175))
        #expect(try f.views().count == 1)
        #expect(f.terminal.keepsControls && !f.terminal.canType)
        #expect(!Diagnostics.report([f.host]).contains("sensitive"))
        f.terminal.refreshScreen()
        let fresh = try #require(try f.views().last)
        #expect(fresh != first)
        f.screen(fresh)
        try await f.until { f.terminal.inputReady }
        #expect(f.terminal.inputIssue == .unconfirmed && !f.terminal.canType)
        #expect(f.host.health.viewerFailures == 1 && f.host.health.manualRefreshes == 1)
        #expect(f.host.health.repairedViews == 1 && f.bridge.unacknowledgedWrites == 0)
        f.terminal.resumeTyping()
        #expect(f.terminal.canType)
        f.terminal.refreshScreen()
        #expect(try f.views().count == 2)
    }

    @Test func toolbarInputsBelongToTheExactPresentationThatStartedThePress() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        let fleet = Fleet()
        fleet.computers = [f.host]
        fleet.focused = f.host.id
        fleet.locked = false
        fleet.compactColumn = .detail
        let first = try #require(try f.views().first)
        f.screen(first)
        try await f.until { f.terminal.canType }
        let original = f.terminal.keyBarSession
        #expect(f.terminal.acceptsKeyBar(in: fleet, session: original))
        f.terminal.showsArrowKeys = true
        fleet.panel = .connections
        #expect(!f.terminal.acceptsKeyBar(in: fleet, session: original))
        fleet.panel = nil
        f.receive(first)
        try await f.until { try f.views().count == 2 }
        let fresh = try #require(try f.views().last)
        f.screen(fresh)
        try await f.until { f.terminal.canType }
        #expect(f.terminal.showsArrowKeys)
        #expect(!f.terminal.acceptsKeyBar(in: fleet, session: original))
        let next = f.terminal.keyBarSession
        #expect(f.terminal.acceptsKeyBar(in: fleet, session: next))
        f.host.select(2)
        #expect(!f.terminal.acceptsKeyBar(in: fleet, session: next))
        #expect(f.bridge.unacknowledgedWrites == 0)
    }

    @Test func openingAWorkspaceClaimsOnceWhenItGetsItsFirstMeasurement() async throws {
        let pipe = PathPipe()
        let bridge = Bridge(pipe)
        let host = sample()
        host.showing = true
        host.reconcile()
        let terminal = Terminal(id: 1, host: host)
        host.terminals = [1: terminal]
        host.selected = 1
        host.layout.rows = [.terminal(1)]
        host.bridge = bridge
        let task = Task { try? await bridge.run(pipe, device: nil, keeper: nil) { _ in } }
        defer {
            host.disconnect()
            task.cancel()
        }
        pipe.stream.continuation.yield(.bytes(Data("MOONBR01".utf8) + Data(0..<28)))
        for _ in 0..<100 where !bridge.ready { try await Task.sleep(for: .milliseconds(2)) }
        try #require(bridge.ready)
        host.state = .online
        host.reconcile()
        terminal.ingest(.attached(164, 57, 0))
        let cover = WindowSize(columns: 45, rows: 27, cellWidth: 24, cellHeight: 45, colors: [0, 1, 2])
        let claim = try Request.present(1, cover, claim: true).encode()
        func claims() -> Int { pipe.sent.filter { $0.suffix(claim.count) == claim }.count }
        #expect(claims() == 0)
        terminal.fit(cover)
        #expect(claims() == 1)
        terminal.ingest(.attached(45, 27, 0))
        terminal.ingest(.attached(164, 57, 0))
        for _ in 0..<8 {
            host.showing = true
            host.reconcile()
            terminal.fit(cover)
        }
        #expect(claims() == 1)
        host.showing = false
        host.reconcile()
        host.showing = true
        host.reconcile()
        #expect(claims() == 2)
        host.showing = false
        host.reconcile()
        host.onSelect = { [weak host] in
            host?.showing = true
            host?.reconcile()
        }
        host.select(1)
        #expect(claims() == 3)
        host.select(1)
        #expect(claims() == 4)
        #expect(bridge.unacknowledgedWrites == 0)
    }

    @Test func selectingAPaneClaimsItsSlotBeforeTheFirstKey() async throws {
        let pipe = PathPipe()
        let bridge = Bridge(pipe)
        let host = sample()
        host.state = .online
        host.bridge = bridge
        host.showing = true
        let first = Terminal(id: 1, host: host)
        let second = Terminal(id: 2, host: host)
        let preview = Terminal(id: 3, host: host)
        host.layout.rows = [
            .split(horizontal: true, children: [.terminal(1), .terminal(2)], weights: [1, 1]), .terminal(3),
        ]
        host.terminals = [1: first, 2: second, 3: preview]
        host.selected = 1
        let task = Task { try? await bridge.run(pipe, device: nil, keeper: nil) { _ in } }
        defer {
            host.disconnect()
            task.cancel()
        }
        pipe.stream.continuation.yield(.bytes(Data("MOONBR01".utf8) + Data(0..<28)))
        for _ in 0..<100 where !bridge.ready { try await Task.sleep(for: .milliseconds(2)) }
        try #require(bridge.ready)
        let cover = WindowSize(columns: 45, rows: 27, cellWidth: 24, cellHeight: 45, colors: [0, 1, 2])
        let split = WindowSize(columns: 50, rows: 24, cellWidth: 24, cellHeight: 45, colors: [0, 1, 2])
        let desk = WindowSize(columns: 164, rows: 57, cellWidth: 13, cellHeight: 27, colors: [0, 1, 2])
        first.grid = cover
        second.grid = desk
        host.reconcile()
        first.ingest(.attached(45, 27, 0))
        host.floatTerminal(preview)
        preview.ingest(.attached(164, 57, 0))
        host.selectFromKeyboard(2)
        #expect(second.grid == cover)
        let selection = try Request.present(2, cover, claim: true).encode()
        #expect(pipe.sent.contains { $0.suffix(selection.count) == selection })
        second.ingest(.attached(45, 27, 0))
        let phone = try #require(second.live)
        second.ingest(.attached(164, 57, 0))
        #expect(second.landing === phone && second.live?.columns == 164)
        second.ingest(.attached(45, 27, 0))
        #expect(second.landing == nil && second.live?.columns == 45)
        host.expanded = true
        host.reconcile()
        for pane in [first, second] {
            pane.fit(split)
            pane.ingest(.attached(164, 57, 0))
        }
        host.select(1)
        let frames = pipe.sent
        for id: TerminalID in [1, 2] {
            let claim = try Request.present(id, split, claim: true).encode()
            #expect(frames.filter { $0.suffix(claim.count) == claim }.count == 1)
        }
        #expect(preview.previewOnly && preview.grid == nil)
        #expect(bridge.unacknowledgedWrites == 0)
        let count = pipe.sent.count
        for _ in 0..<8 { host.reconcile() }
        #expect(pipe.sent.count == count)
        host.active(false)
        let released = pipe.sent.count
        first.selectSize()
        #expect(pipe.sent.count == released)
    }

    @Test func pathNotificationsDoNotInterruptTypingOnAnOpenTransport() async throws {
        let pipe = PathPipe()
        let bridge = Bridge(pipe)
        let host = sample()
        host.state = .online
        host.bridge = bridge
        let task = Task { try? await bridge.run(pipe, device: nil, keeper: nil) { _ in } }
        defer {
            host.disconnect()
            task.cancel()
        }
        pipe.stream.continuation.yield(.bytes(Data("MOONBR01".utf8) + Data(0..<28)))
        for _ in 0..<100 where !bridge.ready { try await Task.sleep(for: .milliseconds(2)) }
        try #require(bridge.ready)
        let terminal = Terminal(id: 1, host: host)
        terminal.ingest(.attached(80, 24, 0))
        terminal.keyboard = true
        let input = TerminalInput()
        input.terminal = terminal
        input.enabledForInput = true
        for character in "İstanbul" {
            host.retryIfWaiting()
            input.text = String(character)
            input.textViewDidChange(input)
        }
        #expect(terminal.canType && !terminal.inputRejected && !host.checking)
        #expect(bridge.unacknowledgedWrites == 8)
        host.active(false)
        #expect(!terminal.canType)
        host.active(true)
        #expect(host.checking && !terminal.canType)
        host.retryIfWaiting()
        #expect(host.checking && !terminal.canType)
    }

    @Test func scrollingCannotBlockKeysAndMissedLettersCannotRunAPartialCommand() async throws {
        let pipe = PathPipe()
        let bridge = Bridge(pipe)
        let host = sample()
        host.state = .online
        host.bridge = bridge
        let task = Task { try? await bridge.run(pipe, device: nil, keeper: nil) { _ in } }
        defer {
            host.disconnect()
            task.cancel()
        }
        pipe.stream.continuation.yield(.bytes(Data("MOONBR01".utf8) + Data(0..<28)))
        for _ in 0..<100 where !bridge.ready { try await Task.sleep(for: .milliseconds(2)) }
        try #require(bridge.ready)
        let terminal = Terminal(id: 1, host: host)
        terminal.ingest(.attached(80, 24, 0))
        terminal.keyboard = true
        let grid = try #require(terminal.live)
        grid.feed(Data("\u{1b}[?1002h\u{1b}[?1006h".utf8))
        let hit = GridProjection.Hit(cell: .init(row: 2, col: 1), x: 15, y: 40)
        for _ in 0..<64 { terminal.sendWheel(4, on: grid, at: hit) }
        #expect(terminal.canType && host.notice == nil)
        let pending = bridge.unacknowledgedWrites
        for letter in "İstanbul" { terminal.type(String(letter)) }
        #expect(bridge.unacknowledgedWrites == pending + 8)
        #expect(terminal.canType && host.notice == nil)
        for _ in 0..<56 { terminal.type("b") }
        #expect(terminal.canType && bridge.unacknowledgedWrites == pending + 64)
        terminal.type("c")
        try #require(terminal.inputIssue == .unsent && !terminal.canType && host.notice == nil)
        // Even after the last wheel receipt and one keyboard receipt,
        // a Return must not execute a partial command.
        for _ in 0...pending {
            pipe.stream.continuation.yield(.bytes(Data([2, 1, 0, 0, 0, 5, 0, 0, 0, 1, 0, 0, 0, 3])))
        }
        for _ in 0..<100 where bridge.unacknowledgedWrites > 63 {
            try await Task.sleep(for: .milliseconds(2))
        }
        terminal.type("\r")
        #expect(bridge.unacknowledgedWrites == 63)
        terminal.resumeTyping()
        #expect(terminal.canType && bridge.unacknowledgedWrites == 63)
        terminal.type("c")
        #expect(bridge.unacknowledgedWrites == 64)
    }

    @Test func aSplitResizeSnapshotMustNotBlockTypingOrUnlockANewStream() {
        let host = sample()
        host.state = .online
        let terminal = Terminal(id: 4, host: host)
        terminal.ingest(.attached(80, 24, 4))
        #expect(!terminal.canType)
        terminal.ingest(.output(Data("live".utf8)))
        terminal.keyboard = true
        terminal.ingest(.attached(80, 12, 6))
        terminal.ingest(.output(Data("new".utf8)))
        #expect(terminal.canType && !terminal.ready)
        terminal.rejectInput()
        #expect(!terminal.inputRejected)
        terminal.detach()
        #expect(!terminal.canType)
        terminal.ingest(.attached(80, 12, 4))
        #expect(!terminal.canType)
        terminal.ingest(.output(Data("live".utf8)))
        #expect(terminal.canType)
        terminal.ingest(.attached(32, 18, 6))
        terminal.ingest(.done)
        #expect(!terminal.canType)
    }

    @Test func lastCompleteFrameStaysUntilSnapshotIsReady() {
        let host = sample()
        let terminal = Terminal(id: 1, host: host)
        terminal.ingest(.attached(80, 24, 3))
        terminal.ingest(.output(Data("old".utf8)))
        #expect(terminal.ready && terminal.visible?.text.contains("old") == true)
        terminal.ingest(.attached(48, 13, 6))
        terminal.ingest(.numbered(87))
        terminal.ingest(.output(Data("new".utf8)))
        #expect(!terminal.ready && terminal.visible?.text.contains("old") == true)
        terminal.ingest(.output(Data("est".utf8)))
        #expect(terminal.ready && terminal.visible?.text.contains("newest") == true)
        #expect(terminal.visible?.first == 87)
        terminal.detach()
        #expect(!terminal.canType && terminal.visible?.first == 87)
        #expect(!terminal.send(Data("echo no".utf8)))
    }

    @Test func briefInterruptionHoldsFocusButNeverStoresTypedBytes() {
        let host = sample()
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        terminal.ingest(.attached(80, 24, 3))
        terminal.ingest(.output(Data("abc".utf8)))
        terminal.keyboard = true
        terminal.draft = "Review before sending"
        terminal.detach()
        host.state = .suspended
        #expect(terminal.keepsControls && !terminal.canType && terminal.keyboard)
        let input = TerminalInput()
        input.terminal = terminal
        input.holdsFocus = true
        input.enabledForInput = false
        input.text = "never replay\n"
        input.textViewDidChange(input)
        #expect(input.text.isEmpty && terminal.inputRejected)
        #expect(terminal.draft == "Review before sending")
        #expect(terminal.visible?.text.contains("abc") == true)
        host.state = .replaced
        #expect(!terminal.keepsControls && !terminal.canType)
        host.state = .online
        terminal.ingest(.attached(80, 24, 0))
        #expect(terminal.keepsControls && terminal.inputReady && !terminal.canType)
        #expect(!terminal.send(Data("suffix\r".utf8)))
        terminal.resumeTyping()
        #expect(terminal.canType)
        #expect(terminal.visible?.text.contains("never replay") == false)
    }

    @Test func overlappingCanvasesDoNotLoseOutputDuringFold() {
        let host = sample()
        let t = Terminal(id: 1, host: host)
        let outer = NSObject()
        let inner = NSObject()
        var a = 0
        var b = 0
        t.observe(outer) { a += 1 }
        t.ingest(.attached(50, 12, 0))
        t.observe(inner) { b += 1 }
        t.observe(outer, nil)
        let start = (a, b)
        t.ingest(.output(Data("after".utf8)))
        #expect(a == start.0)
        #expect(b == start.1 + 1)
        t.observe(inner, nil)
    }

    @Test func cancelsAStaleSelectionOnResizing() {
        let host = sample()
        let t = Terminal(id: 2, host: host)
        t.ingest(.attached(80, 24, 0))
        t.selection = (.init(row: 22, col: 1), .init(row: 23, col: 26))
        t.draft = "Keep this draft"
        t.ingest(.attached(50, 12, 0))
        #expect(t.selection == nil && t.draft == "Keep this draft")
        t.detach()
        t.purgeScreen()
        #expect(t.visible == nil && t.draft == "Keep this draft")
    }

    @Test func localDivisionAccountsForASidebarAndRotation() throws {
        let minimum = CGSize(width: 145, height: 116)
        let size = CGSize(width: 680, height: 505)
        let book = try #require(
            DisplayDivision(
                frame: CGRect(x: 208, y: -72, width: 2, height: 669),
                margins: .init(top: 0, leading: 7, bottom: 0, trailing: 9), in: size, minimum: minimum))
        #expect(book.horizontal && book.dock(leading: false) == .right)
        #expect(book.length(first: true) == 201 && book.start(first: false) == 219)
        #expect(book.length(first: false) == 461)
        let tabletop = try #require(
            DisplayDivision(frame: CGRect(x: -4, y: 339, width: 696, height: 0), in: size, minimum: minimum))
        #expect(!tabletop.horizontal && tabletop.dock(leading: true) == .top)
        #expect(tabletop.length(first: true) == 335 && tabletop.length(first: false) == 162)
        for frame in [
            CGRect.null, .infinite, .zero, CGRect(x: 32, y: 0, width: 5, height: 500),
            CGRect(x: 200, y: 700, width: 1, height: 700),
        ] {
            #expect(DisplayDivision(frame: frame, in: size, minimum: minimum) == nil)
        }
    }

    @Test func scrollingAndTappingUndoTheGridScaleForSGRPixelInput() throws {
        let projection = GridProjection(
            CGRect(x: 8, y: 4, width: 400, height: 200), cell: CGSize(width: 10, height: 20), columns: 80, rows: 20)
        #expect(projection.ratio == 0.5)
        let hit = try #require(projection.hit(CGPoint(x: 56, y: 41), scale: 3))
        #expect(hit.cell == CellPoint(row: 3, col: 9))
        #expect(hit.x == 288 && hit.y == 222)
        let screen = Screen(80, 20)
        screen.feed(Data("\u{1b}[?1000h\u{1b}[?1016h".utf8))
        #expect(screen.mouse(0, hit.cell, hit.x, hit.y) == Data("\u{1b}[<0;289;223M".utf8))
        #expect(screen.mouse(3, hit.cell, hit.x, hit.y) == Data("\u{1b}[<64;289;223M".utf8))
        let outside = try #require(projection.hit(CGPoint(x: 450, y: 320), scale: 3))
        #expect(outside.cell == CellPoint(row: 19, col: 79) && outside.x == 2399 && outside.y == 1199)
        #expect(projection.hit(CGPoint(x: 0, y: CGFloat.nan), scale: 1) == nil)
    }

    @Test func resizingWhileReadingKeepsTheCommandAndAppliesOnlyTheLastSizeOnReturn() async throws {
        let host = Computer(Profile(name: "Local", endpoint: .init(host: "host.invalid", user: "test"), mode: .shell))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        let screen = Screen(24, 6)
        screen.keepHistory()
        terminal.live = screen
        terminal.ready = true
        let pipe = CapturePipe()
        terminal.rawPipe = pipe
        screen.feed(Data("\u{1b}]133;A\u{7}begin\r\none\r\ntwo\r\n\u{1b}]133;A\u{7}next\r\n".utf8))
        screen.feed(Data(String(repeating: "test\r\n", count: 16).utf8))
        func resize(_ width: UInt16) {
            terminal.fit(.init(columns: width, rows: 7, cellWidth: 12, cellHeight: 24, colors: []))
        }
        resize(40)
        terminal.jumpPrompt(forward: false)
        #expect(terminal.historyTop == 3)
        try await Task.sleep(for: .milliseconds(100))
        resize(20)
        resize(36)
        try await Task.sleep(for: .milliseconds(100))
        #expect(terminal.grid?.columns == 36 && screen.columns == 24)
        #expect(terminal.visible?.transcript.contains("next") == true)
        terminal.jumpPrompt(forward: false)
        #expect(terminal.historyTop == 0)
        terminal.bottom()
        for _ in 0..<30 where screen.columns != 36 { try await Task.sleep(for: .milliseconds(15)) }
        #expect(terminal.visible === screen && screen.columns == 36 && screen.rows == 7)
        #expect(pipe.received.isEmpty)
    }

    @Test func tapLinksAcrossBothEdgesOfAScrolledViewport() throws {
        let host = Computer(Profile(name: "Local", endpoint: .init(host: "host.invalid", user: "test"), mode: .tmux))
        let t = Terminal(id: 1, host: host)
        let screen = Screen(14, 3)
        screen.keepHistory()
        t.ready = true
        t.live = screen
        let url = "https://a.example/a/b/file?part=main%20view&ok=1#home"
        screen.feed(Data(("\r\n" + url + "\r\n").utf8))
        // A live terminal also has rows above the visible grid.
        #expect(t.pages.link(.init(row: 0, col: 1), in: screen, live: screen) == url)
        screen.feed(Data("\r\n".utf8))
        t.scroll(lines: -2)
        let middle = try #require(t.visible)
        #expect(t.historyTop == 2)
        for i in 0..<3 {
            #expect(t.pages.link(.init(row: UInt16(i), col: 1), in: middle, live: screen) == url)
        }
        t.earliestOutput()
        let first = try #require(t.visible)
        #expect(t.pages.link(.init(row: 1, col: 1), in: first, live: screen) == url)
        #expect(t.pages.link(.init(row: 0, col: 0), in: first, live: screen).isEmpty)
    }

    @MainActor private struct WheelSession {
        let fleet = Fleet(windows: ProfileWindows())
        let terminal: Terminal
        let pipe = CapturePipe()
        let screen = Screen(24, 6)
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: 2)
        let area = CGRect(x: 8, y: 4, width: 280, height: 132)
        let canvas = UIView()
        let surface = ScrollSurface()

        init() throws {
            fleet.started = true
            fleet.locked = false
            let host = fleet.add(
                Profile(name: "Demo", endpoint: .init(host: "test.invalid", user: "fixture"), mode: .shell))
            host.state = .online
            host.latency = 300
            _ = host.shells.add(.init(program: nil, session: ""))
            host.syncShells()
            fleet.show(host)
            terminal = try #require(host.selectedTerminal)
            terminal.ready = true
            terminal.live = screen
            terminal.rawPipe = pipe
            canvas.frame = area
        }

        func start() -> ProgramScroll? {
            let point = GridProjection.Hit(cell: .init(row: 1, col: 2), x: 49, y: 37)
            return ProgramScroll(
                terminal, grid: screen, hit: point, painter: painter, area: area, scale: 2, rowHeight: 18)
        }

        func display(_ wheel: ProgramScroll, after seconds: Double = 0) -> Bool {
            wheel.frame(
                on: canvas, surface: surface, terminal: terminal, dt: 1 / 60, now: CACurrentMediaTime() + seconds)
        }
    }

    @Test func onlyInlineAntigravityUsesHistoryForTrackedTouchDrags() {
        let screen = Screen(32, 8)
        var facts = Facts(id: 1)
        facts.program = "/bin/agy"
        #expect(!screen.routesPanToProgram(facts, direct: true))
        screen.feed(Data("\u{1b}[?1002h\u{1b}[?1006h".utf8))
        #expect(!screen.routesPanToProgram(facts, direct: true))
        #expect(screen.routesPanToProgram(facts, direct: false))
        #expect(!screen.mouse(0, .init(row: 2, col: 1), 10, 8).isEmpty)
        facts.app = "codex"
        #expect(screen.routesPanToProgram(facts, direct: true))
        facts.program = "zsh"
        facts.app = "antigravity"
        #expect(!screen.routesPanToProgram(facts, direct: true))
        screen.feed(Data("\u{1b}[?1049h".utf8))
        #expect(screen.routesPanToProgram(facts, direct: true))
        screen.feed(Data("\u{1b}[?1049l\u{1b}[?1002l".utf8))
        #expect(!screen.routesPanToProgram(facts, direct: true))
        #expect(!screen.routesPanToProgram(facts, direct: false))
    }

    @Test func wheelStopsAtAModeChangeAndDoesNotBecomeKeyboardInput() throws {
        let view = try WheelSession()
        defer { view.fleet.shutdown() }
        let terminal = view.terminal
        #expect(view.start() == nil)
        view.screen.feed(Data("\u{1B}[?1049h\u{1B}[?1002h\u{1B}[?1006h".utf8))
        try #require(view.screen.tracksMouse && view.screen.alternate)
        let wheel = try #require(view.start())
        #expect(wheel.valid(for: terminal, painter: view.painter, area: view.area))
        #expect(wheel.move(8, terminal: terminal))
        #expect(view.pipe.received == [Data("\u{1b}[<64;3;2M".utf8)])
        #expect(wheel.valid(for: terminal, painter: view.painter, area: view.area))
        #expect(!wheel.valid(for: terminal, painter: view.painter, area: view.area.insetBy(dx: 0, dy: 3)))
        view.screen.feed(Data("\u{1b}[?1002l".utf8))
        #expect(!view.screen.tracksMouse && view.screen.alternate)
        #expect(!wheel.valid(for: terminal, painter: view.painter, area: view.area))
        #expect(!wheel.move(65, terminal: terminal))
        #expect(view.pipe.received.count == 1)
        view.screen.feed(Data("\u{1b}[?1002h".utf8))
        let another = try #require(view.start())
        terminal.type("a")
        #expect(!another.valid(for: terminal, painter: view.painter, area: view.area))
        let last = try #require(view.start())
        terminal.stopMomentum()
        #expect(!last.valid(for: terminal, painter: view.painter, area: view.area))
        #expect(view.pipe.received.count == 2)
    }

    @Test func shortWheelCorrectionsDoNotStartASecondScrollWhenThePromptRepaints() throws {
        for speed in [420.0, 2400, 8800] {
            let view = try WheelSession()
            defer { view.fleet.shutdown() }
            view.screen.feed(
                Data("\u{1B}[?1049h\u{1B}[?1002h\u{1B}[?1006hA\r\nB\r\nC\r\nQuestion\r\nAnswer\r\nEnter".utf8))
            let wheel = try #require(view.start())
            #expect(view.display(wheel))
            for step in [8.0, 5, 4] { #expect(wheel.move(step, terminal: view.terminal)) }
            wheel.release(speed: speed)
            view.screen.feed(Data("\u{1B}[H@\r\nA\r\nB\r\nQuestion\r\nAnswer\r\nEnter".utf8))
            wheel.outputChanged()
            for i in 1...90 {
                if !view.display(wheel, after: Double(i) / 60) { break }
            }
            #expect(view.pipe.received == [Data("\u{1b}[<64;3;2M".utf8)])
        }
    }

    @Test func aFlingNeedsTravelAndAScrollableRegion() {
        for sign: CGFloat in [-1, 1] {
            for distance: CGFloat in [0, 5, 17, 32, 36] {
                #expect(ScrollRelease.speed(sign * 7500, displacement: sign * distance, row: 15) == 0)
            }
            #expect(ScrollRelease.speed(sign * 2000, displacement: -sign * 160, row: 18) == 0)
            #expect(ScrollRelease.speed(sign * 140, displacement: sign * 180, row: 18) == 0)
            #expect(ScrollRelease.speed(sign * 1400, displacement: sign * 280, row: 18) == sign * 1400)
        }
        #expect(ScrollRelease.coastLimit(rows: 5, row: 18, viewport: 540) == 0)
        #expect(ScrollRelease.coastLimit(rows: 10, row: 18, viewport: 540) == 180)
        #expect(ScrollRelease.coastLimit(rows: 80, row: 18, viewport: 540) == 1620)
        #expect(ScrollRelease.speed(.infinity, displacement: 100, row: 18) == 0)
        #expect(ScrollRelease.speed(1234, displacement: .nan, row: 18) == 0)
    }

    @Test func aSlowWheelReplyDoesNotExposeTheBackingStoreOrSendExtraInput() throws {
        let view = try WheelSession()
        defer { view.fleet.shutdown() }
        view.screen.feed(Data("\u{1B}[?1002h\u{1B}[?1006h".utf8))
        let wheel = try #require(view.start())
        #expect(view.display(wheel))
        #expect(wheel.presenting)
        #expect(view.canvas.layer.sublayers?.isEmpty == false)
        #expect(wheel.move(8, terminal: view.terminal))
        wheel.release(speed: 1900)
        let ended = try #require((1...60).first { !view.display(wheel, after: Double($0) / 60) })
        #expect(ended > 19)
        #expect(view.pipe.received.count == 1)
    }

    @Test func touchStopsNewWheelInputEvenWhenTheFirstReplyIsLate() throws {
        let view = try WheelSession()
        defer { view.fleet.shutdown() }
        view.screen.feed(Data("\u{1B}[?1002h\u{1B}[?1006hA\r\nB\r\nC\r\nD\r\nE\r\nF".utf8))
        let wheel = try #require(view.start())
        #expect(view.display(wheel))
        #expect(wheel.move(8, terminal: view.terminal))
        wheel.release(speed: 1900)
        #expect(wheel.stopSending())
        view.screen.feed(Data("\u{1B}[H@\r\nA\r\nB\r\nC\r\nD\r\nE".utf8))
        wheel.outputChanged()
        #expect(view.display(wheel, after: 0.30))
        let ended = try #require((1...45).first { !view.display(wheel, after: 0.30 + Double($0) / 60) })
        #expect(ended > 1)
        #expect(view.pipe.received.count == 1)
    }

    @Test func restingAtTheEndOfADragDoesNotTurnIntoAFling() {
        var release = VerticalRelease()
        #expect(!release.held(y: 0, at: 1))
        release.sample(y: 7, at: 1)
        release.sample(y: 80, at: 1.15)
        release.sample(y: 81, at: 1.25)
        #expect(!release.held(y: 80, at: 1.19))
        #expect(release.held(y: 80.8, at: 1.26))
        #expect(!release.held(y: 84, at: 1.31))
        release.sample(y: 83, at: 1.30)
        #expect(!release.held(y: 83, at: 1.34))
    }

    @Test func aNewDragCanMoveTheLastVerifiedRowsBeforeTheNextReply() throws {
        let view = try WheelSession()
        defer { view.fleet.shutdown() }
        view.screen.feed(Data("\u{1B}[?1002h\u{1B}[?1006hA\r\nB\r\nC\r\nQuestion\r\nAnswer\r\nEnter".utf8))
        let first = try #require(view.start())
        #expect(first.move(18, terminal: view.terminal))
        view.screen.feed(Data("\u{1B}[H@\r\nA\r\nB\r\nQuestion\r\nAnswer\r\nEnter".utf8))
        first.outputChanged()
        first.release(speed: 0)
        for tick in 1...70 { if !view.display(first, after: Double(tick) / 60) { break } }
        let band = try #require(first.settledBand)
        let next = try #require(view.start())
        next.use(band)
        #expect(next.move(3, terminal: view.terminal))
        #expect(view.display(next))
        #expect(abs(next.displayedOffset - 1.0 / 6) < 0.001)
        #expect(view.pipe.received.count == 1)
        let expired = try #require(view.start())
        expired.use(band, now: CACurrentMediaTime() + 5)
        #expect(expired.move(3, terminal: view.terminal))
        #expect(view.display(expired))
        #expect(expired.displayedOffset == 0)
        view.terminal.stopMomentum()
        let cancelled = try #require(view.start())
        cancelled.use(band)
        #expect(cancelled.move(3, terminal: view.terminal))
        #expect(view.display(cancelled))
        #expect(cancelled.displayedOffset == 0)
        view.screen.resize(25, 7)
        #expect(!cancelled.valid(for: view.terminal, painter: view.painter, area: view.area))
    }

    @Test func aSecondDragStartsOnTheVisibleRowsAndKeepsTheWheelBudget() throws {
        let view = try WheelSession()
        defer { view.fleet.shutdown() }
        view.screen.feed(Data("\u{1B}[?1002h\u{1B}[?1006hA\r\nB\r\nC\r\nD\r\nE\r\nF".utf8))
        let wheel = try #require(view.start())
        #expect(view.display(wheel))
        #expect(wheel.move(100, terminal: view.terminal))
        wheel.release(speed: 0)
        view.screen.feed(Data("\u{1B}[H@\r\n0\r\nA\r\nB\r\nC\r\nD".utf8))
        wheel.outputChanged()
        #expect(view.display(wheel, after: 0.30))
        #expect(wheel.stopSending())
        let visible = wheel.displayedOffset
        try #require(visible < -1)
        let hit = GridProjection.Hit(cell: .init(row: 3, col: 5), x: 90, y: 65)
        #expect(wheel.continueDrag(at: hit))
        #expect(view.display(wheel))
        #expect(abs(wheel.displayedOffset - visible) < 0.01)
        #expect(wheel.move(4.5, terminal: view.terminal))
        #expect(view.display(wheel))
        #expect(abs(wheel.displayedOffset - visible - 0.25) < 0.01)
        #expect(wheel.move(900, terminal: view.terminal))
        #expect(view.pipe.received.count == 2)
        #expect(view.pipe.received[1] == Data(String(repeating: "\u{1b}[<64;6;4M", count: 4).utf8))
        wheel.release(speed: 0)
        for tick in 1...60 { if !view.display(wheel, after: 0.4 + Double(tick) / 60) { break } }
        #expect(view.pipe.received.count == 2)
    }

    @Test func delayedWheelDragPacesFullRowsWithoutSlowingPreciseMovement() {
        for sign in [1, -1] {
            for rate in [60.0, 120.0] {
                var frames = WheelFrames<Int>()
                var latest = 0
                var prior: CGFloat = 0
                var biggest: CGFloat = 0
                var moves = 0
                let dt = 1 / rate
                let s = CGFloat(sign)
                for tick in 0..<Int(0.9 * rate) {
                    if tick % Int(0.075 * rate) == 0 && abs(latest) < 16 {
                        frames.accept(latest, shift: 2 * sign, rows: 20)
                        latest += 2 * sign
                    }
                    frames.position(finger: 0, coasting: false, latency: 0.30, dt: dt)
                    let position = CGFloat(latest) + frames.offset
                    let step = (position - prior) * s
                    biggest = max(biggest, step)
                    #expect(step >= -0.0001)
                    #expect(position * s <= CGFloat(abs(latest)))
                    if step > 0.01 { moves += 1 }
                    prior = position
                }
                #expect(biggest <= 36 * dt)
                #expect(moves >= Int(rate * 0.4))
                #expect(abs(prior - 16 * s) < 0.01)
                frames.position(finger: -0.1 * s, coasting: false, latency: 0.30, dt: dt)
                #expect(abs(frames.offset + 0.1 * s) < 0.001)
            }
        }
    }

    @Test func aFastFirstReplyOnWiFiCannotSkipFourRowsInOneDisplayTick() {
        for sign in [1, -1] {
            for rate in [60.0, 120.0] {
                var frames = WheelFrames<Int>()
                frames.accept(0, shift: 4 * sign, rows: 24)
                var prior: CGFloat = 0
                var biggest: CGFloat = 0
                for i in 0..<Int(rate / 4) {
                    frames.position(finger: 0, coasting: i > 1, latency: 0.012, dt: 1 / rate)
                    let next = (CGFloat(4 * sign) + frames.offset) * CGFloat(sign)
                    biggest = max(biggest, next - prior)
                    #expect(next >= prior)
                    prior = next
                }
                #expect(biggest <= 55 / rate)
                #expect(prior == 4)
            }
        }
    }

    @Test func reverseWheelKeepsTheOlderRowsUntilTheLiveGridCatchesUp() throws {
        for sign in [1, -1] {
            var frames = WheelFrames<Int>()
            let s = CGFloat(sign)
            frames.accept(0, shift: 4 * sign, rows: 12)
            frames.position(finger: -3.0 * s, coasting: false, latency: 0, dt: 1 / 60)
            // The visible view is at row 1. The app has shown row 4
            // and now moves back to 3. The latest two grids alone
            // would force a jump forward even as the finger moves back.
            for next in [3, 2, 1] {
                frames.accept((next + 1) * sign, shift: -sign, rows: 12)
                frames.position(finger: CGFloat(1 - next) * s, coasting: false, latency: 0.3, dt: 1 / 60)
                let position = CGFloat(next) * s + frames.offset
                #expect(abs(position - s) < 0.001)
                let old = try #require(frames.previous)
                #expect(abs(CGFloat(old) + frames.previousOffset - position) < 0.001)
                #expect(frames.offset * frames.previousOffset <= 0.001)
            }
        }
    }

    @Test func aLateHistoryPageCatchesUpGraduallyAtEitherRefreshRate() {
        for rate in [60.0, 120.0] {
            var remaining: CGFloat = 48
            for _ in 0..<Int(rate * 0.6) {
                let moved = HistoryPages.recover(-remaining, rows: 32, seconds: 1 / rate)
                #expect(moved <= 0 && moved >= -192 / rate)
                remaining += moved
                #expect(remaining >= 0)
            }
            #expect(remaining == 0)
        }
        #expect(HistoryPages.recover(34, rows: 60, seconds: 0) == 0)
    }

    @Test func aHalfRowSurvivesReleaseAndAnImmediateSecondDrag() throws {
        let host = Computer(Profile(name: "Test", endpoint: .init(host: "host.invalid", user: "test"), mode: .shell))
        let t = Terminal(id: 1, host: host)
        let screen = Screen(40, 8)
        screen.keepHistory()
        t.ready = true
        t.live = screen
        screen.feed(Data((0..<80).map { "https://example.org/\($0)\r\n" }.joined().utf8))
        let start = screen.first
        try #require(t.beginPan())
        _ = t.pages.move(-3.25, on: t)
        let offsets = t.pages.slices.map(\.offset)
        t.finishPan()
        let visible = try #require(t.visible)
        #expect(t.pages.parked && t.pages.slices.map(\.offset) == offsets)
        #expect(t.pages.rowAdjustment == -0.25)
        let here = CellPoint(row: 0, col: 5)
        #expect(t.pages.link(here, in: visible, live: screen, visualRow: 0.1) == "https://example.org/\(start - 4)")
        #expect(t.pages.link(here, in: visible, live: screen, visualRow: 0.7) == "https://example.org/\(start - 3)")
        try #require(t.beginPan())
        #expect(t.pages.slices.map(\.offset) == offsets)
        _ = t.pages.move(3, on: t)
        t.finishPan()
        #expect(t.pages.parked && t.showingHistory)
        try #require(t.beginPan())
        _ = t.pages.move(0.25, on: t)
        t.finishPan()
        #expect(!t.pages.presenting && !t.showingHistory)
    }

    @Test func scrollingAProgramLeavesThePromptAndStatusRowsInPlace() {
        let a: [Substring] = ["Title", "First", "", "Second", "", "Third", "", "Fourth", "Status", "Input"]
        let b: [Substring] = ["Title", "", "First", "", "Second", "", "Third", "", "Status", "Input"]
        #expect(RowTranslation.measure(a, b, direction: 1) == .init(rows: 1..<8, distance: 1))
        #expect(RowTranslation.measure(b, a, direction: -1) == .init(rows: 1..<8, distance: -1))
        #expect(RowTranslation.measure(b, a, direction: 1) == nil)
        #expect(RowTranslation.measure(a, a, direction: -1) == nil)
        var menu = a
        menu[3] = "selected"
        menu[5] = "updated"
        #expect(RowTranslation.measure(menu, a, direction: -1) == nil)
    }

    @Test func wheelRepliesKeepTheFingerOnTheSameText() {
        var travel = WheelTravel()
        #expect(travel.advance(0.15) == 0)
        #expect(travel.advance(0.25) == 1)
        let before = travel.offset
        travel.accept(1)
        #expect(abs(before - travel.offset - 1) < 0.0001)
        #expect(travel.pending == 0)
        #expect(travel.advance(0.15) == 0)
        #expect(travel.advance(-0.2) == -1)
        travel.accept(-1)
        #expect(abs(travel.offset - 0.35) < 0.0001)
        for _ in 0..<100 {
            _ = travel.advance(2)
            travel.constrain()
        }
        #expect(travel.pending == 8)
        #expect(travel.offset < 2)
        #expect(travel.advance(-0.3) == -1)
        #expect(travel.pending == -1)
    }

    @Test func lateRowsCoastWithoutRevealingAGapOrInventingOutput() throws {
        for sign in [-1, 1] {
            for rate in [60.0, 120.0] {
                var deck = WheelFrames<Int>()
                var latest = 0
                var previous: CGFloat = 0
                var stalls = 0
                let dt = 1 / rate
                for tick in 0..<Int(2.4 * rate) {
                    if tick % Int(0.3 * rate) == 0 && abs(latest) < 32 {
                        for _ in 0..<4 {
                            deck.accept(latest, shift: 2 * sign, rows: 22)
                            latest += 2 * sign
                        }
                    }
                    deck.position(finger: 0, coasting: true, latency: 0.3, dt: dt)
                    let position = CGFloat(latest) + deck.offset
                    let delta = (position - previous) * CGFloat(sign)
                    #expect(delta >= -0.0001 && delta < 28 * dt)
                    #expect(abs(position) <= CGFloat(abs(latest)))
                    let old = try #require(deck.previous)
                    #expect(abs(CGFloat(old) + deck.previousOffset - position) < 0.0001)
                    #expect(deck.previousOffset * CGFloat(sign) >= 0)
                    #expect(abs(old - latest) < 22)
                    if tick < Int(rate) && delta == 0 { stalls += 1 }
                    previous = position
                }
                #expect(stalls == 0)
                #expect(abs(previous - CGFloat(latest)) < 0.01)
                deck.accept(latest, shift: -sign, rows: 22)
                #expect(deck.previous == latest)
                deck.position(finger: 0.25, coasting: false, latency: 0.3, dt: dt)
                #expect(deck.offset == 0.25)
                deck.position(finger: -0.18, coasting: true, latency: 0.012, dt: dt)
                #expect(deck.offset == -0.18)
            }
        }
    }

    @Test func inertiaIntegratesTimeRatherThanFrameCount() {
        func distances(_ frames: Int) -> CGFloat {
            var motion = ScrollVelocity(speed: 1600)
            var travel: CGFloat = 0
            for _ in 0..<frames { travel += motion.travel(seconds: 1 / Double(frames)) }
            return travel
        }
        #expect(abs(distances(120) - distances(60)) < 0.001)
        #expect(abs(distances(30) - distances(120)) < 0.001)
        var motion = ScrollVelocity(speed: -2350)
        let first = motion.travel(seconds: 0.016)
        let second = motion.travel(seconds: 0.016)
        #expect(first < second && second < 0 && motion.speed > -2350)
        #expect(motion.travel(seconds: .nan) == 0)
        #expect(ScrollVelocity(speed: .infinity).speed == 0)
    }

    @Test func localScrollMovesLessThanARowAndFreezesWhileOutputArrives() throws {
        let host = Computer(Profile(name: "Local", endpoint: .init(host: "host.invalid", user: "test"), mode: .tmux))
        let t = Terminal(id: 1, host: host)
        let screen = Screen(20, 8)
        screen.keepHistory()
        t.ready = true
        t.live = screen
        screen.feed(Data((0..<95).map { "row \($0)\r\n" }.joined().utf8))
        let start = screen.first
        try #require(t.beginPan())
        let strip = t.pages
        #expect(strip.move(-0.25, on: t) == -0.25)
        #expect(strip.slices.map(\.offset) == [-7.75, 0.25])
        #expect(!t.showingHistory)
        let previous = strip.slices.map { $0.screen.text }
        screen.feed(Data("next line\r\n".utf8))
        #expect(strip.slices.map { $0.screen.text } == previous)
        for _ in 0..<8 { _ = strip.move(-3.625, on: t) }
        #expect(strip.top == start - 29)
        #expect(strip.slices.count == 2)
        for _ in 0..<2 { _ = strip.move(1.5, on: t) }
        t.finishPan()
        #expect(t.historyTop == start - 26)
        #expect(t.visible?.text.hasPrefix("row \(start-26)") == true)
        #expect(!strip.active)
        try #require(t.beginPan())
        for _ in 0..<18 { _ = strip.move(-7.625, on: t) }
        t.finishPan()
        #expect(t.historyTop == 0 && t.visible?.text.hasPrefix("row 0") == true)
        try #require(t.beginPan())
        for _ in 0..<20 { _ = strip.move(7.5, on: t) }
        t.finishPan()
        #expect(!t.showingHistory && !strip.active)
        #expect(t.visible === screen && screen.text.contains("next line"))
        try #require(t.beginPan())
        _ = strip.move(-3.5, on: t)
        t.bottom()
        #expect(!strip.active && t.visible === screen)
        screen.feed(Data("\u{1B}[?1049h".utf8))
        #expect(!t.beginPan())
    }

    @Test func resizingLocalShellInvalidatesStaleCellsButKeepsDraft() throws {
        let host = Computer(Profile(name: "Local", endpoint: .init(host: "host.invalid", user: "test"), mode: .tmux))
        let t = Terminal(id: 1, host: host)
        let screen = Screen(20, 5)
        screen.keepHistory()
        t.live = screen
        screen.feed(Data(String(repeating: "output\r\n", count: 30).utf8))
        t.scroll(lines: -12)
        t.selection = (.init(row: 1, col: 4), .init(row: 3, col: 9))
        t.draft = "not sent"
        t.resizeLocalScreen(20, 5)
        #expect(t.selection != nil)
        t.resizeLocalScreen(12, 3)
        #expect(t.visible?.columns == 12 && t.visible?.rows == 3 && t.showingHistory)
        #expect(t.selection == nil && t.draft == "not sent")
    }

    @Test func hiddenDetailDoesNotMarkAnAgentAsViewed() {
        let windows = ProfileWindows()
        let fleet = Fleet(windows: windows)
        fleet.locked = false
        fleet.started = true
        windows.attach(fleet)
        let host = fleet.add(sample().profile)
        host.state = .online
        host.terminals[1] = Terminal(id: 1, host: host)
        host.selected = 1
        fleet.show(host)
        #expect(windows.isViewing(host.id, 1) && host.visible == [1])
        fleet.compactColumn = .sidebar
        #expect(!windows.isViewing(host.id, 1) && !host.showing && host.visible.isEmpty)
        #expect(host.selected == 1)
        fleet.resize(true)
        #expect(windows.isViewing(host.id, 1) && host.showing)
        fleet.shutdown()
    }

    @Test func sizeUsesVisibleBoundsAndDoesNotOverflow() {
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: 3)
        for width in [0, 1, 50, 320, 382, 466, 669, 951, 1200, 70000] {
            let fit = painter.fit(CGRect(x: 0, y: 0, width: width, height: 320), scale: 3)
            #expect((2...1024).contains(fit.columns) && fit.rows > 0)
            if width > 50 { #expect(Double(fit.columns) * painter.cell.width <= Double(width)) }
        }
        let split = Pane.split(horizontal: true, children: [.terminal(1), .terminal(2)], weights: [1, 1])
        #expect(split.needsFullWidth(669, advance: painter.cell.width))
        #expect(!split.needsFullWidth(951, advance: painter.cell.width))
    }

    @Test func longHistoryAndHighRateOutput() {
        let s = Screen(84, 25)
        s.keepHistory()
        let line = Data("ESC \u{1b}[31mTürkçe\u{1b}[0m • 日本語 • 👨‍👩‍👧‍👧\r\n".utf8)
        var batch = Data()
        for _ in 0..<8000 { batch.append(line) }
        let start = ContinuousClock.now
        s.feed(batch)
        let elapsed = ContinuousClock.now - start
        print("history • \(batch.count) bytes in \(elapsed)")
        #expect(s.first >= 7900 && s.start <= s.first)
        let other = Screen(s.columns, s.rows)
        other.feed(s.viewport(s.first - 100))
        #expect(other.text.contains("Türkçe"))
    }

    @Test func localSuggestionsAreOriginsOnlyAndNewestFirst() {
        let output = """
            http://localhost:9001
            0.0.0.0:9002 http://[::]:9003/
            https://[::1]:9004/auth?key=private
            💬 http://127.0.0.1:9002#abc
            (HTTP://LOCALHOST:9005/a)
            """
        #expect(
            LocalPreview.suggestions(in: output).map(\.origin) == [
                "http://localhost:9005", "http://localhost:9002", "https://localhost:9004", "http://localhost:9003",
            ])
        let unsafe = """
            127.0.0.1:0 localhost:65536 0.0.0.0:123456 [::1]:65x
            http://evil.localhost:998 http://foo@localhost:1234
            https://mobile.test/path/localhost:9300?to=http://localhost:5123
            file://localhost:6432 http://localhost:8001@example.com
            """
        #expect(LocalPreview.suggestions(in: unsafe).isEmpty)
    }

    @Test func wrappedOriginInVisibleTerminal() {
        let screen = Screen(12, 6)
        screen.feed(Data("http://localhost:4321/path?secret".utf8))
        let output = screen.copy(.init(row: 0, col: 0), .init(row: 5, col: 11))
        #expect(LocalPreview.suggestions(in: output).map(\.origin) == ["http://localhost:4321"])
    }

    @Test func simulatorTouchesStayInsideImageCoordinates() {
        let size = CGSize(width: 244, height: 462)
        #expect(TouchSurface.normalized(.init(x: 122, y: 231), in: size) == .init(x: 0.5, y: 0.5))
        #expect(TouchSurface.normalized(.init(x: 244, y: 462), in: size) == .init(x: 1, y: 1))
        #expect(TouchSurface.normalized(.zero, in: .zero) == nil)
        #expect(TouchSurface.normalized(.init(x: -1, y: 50), in: size) == nil)
        #expect(TouchSurface.normalized(.init(x: 240, y: 463), in: size) == nil)
    }

    @Test func boxAndBlockCellsMeetAtFractionalAdvances() throws {
        for density: CGFloat in [2, 3] {
            let screen = Screen(8, 4)
            screen.feed(Data("\u{1b}[38;2;255;255;255m████▀▄▌▐\r\n───────┐\r\n       │".utf8))
            let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: density)
            let cell = painter.cell
            let rect = CGRect(x: 0, y: 0, width: cell.width * 8, height: cell.height * 4)
            let format = UIGraphicsImageRendererFormat()
            format.scale = density
            format.opaque = true
            let image = UIGraphicsImageRenderer(bounds: rect, format: format).image { output in
                _ = painter.draw(
                    screen, in: rect, using: output.cgContext, selection: nil, match: nil,
                    cursor: false, scale: density)
            }
            let pixels = try #require(image.cgImage)
            func value(_ x: CGFloat, _ y: CGFloat) throws -> UInt8 {
                try colorSample(pixels, x: Int(x * cell.width * density), y: Int(y * cell.height * density))[0]
            }
            let fills = try (1..<Int(4 * cell.width * density) - 1).map { x in
                try colorSample(pixels, x: x, y: 1)[0]
            }
            #expect(fills.min() == 255)
            #expect(try value(4.5, 0.2) == 255)
            #expect(try value(4.5, 0.8) < 40)
            #expect(try value(5.5, 0.2) < 40)
            #expect(try value(5.5, 0.8) == 255)
            #expect(try value(6.2, 0.4) == 255)
            #expect(try value(6.8, 0.4) < 40)
            #expect(try value(7.2, 0.4) < 40)
            #expect(try value(7.8, 0.4) == 255)
            let connected = try (1..<Int(7 * cell.width * density)).map { x in
                try colorSample(pixels, x: x, y: Int(1.5 * cell.height * density))[0]
            }
            #expect((connected.min() ?? 0) > 230)
        }
    }

    @Test func drawingBusyAnsiAndUnicodeGrid() throws {
        let screen = Screen(100, 30)
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: 3)
        let line =
            "  \u{1b}[32m✔\u{1b}[0m  \u{1b}[1;34mMoonship • İstanbul\u{1b}[0m  Türkçe 日本語 • 👨‍👩‍👧‍👧 \u{1b}[33m5.50 s\u{1b}[0m"
        for i in 1...30 { screen.feed(Data("\u{1b}[\(i);1H\(line) \(i)".utf8)) }
        let rect = CGRect(x: 0, y: 0, width: painter.cell.width * 100, height: painter.cell.height * 30)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 3
        format.opaque = true
        let renderer = UIGraphicsImageRenderer(bounds: rect, format: format)
        var times = [Double]()
        let image = renderer.image { context in
            for _ in 0..<30 {
                let start = CACurrentMediaTime()
                let caret = painter.draw(
                    screen, in: rect, using: context.cgContext, selection: nil, match: nil, cursor: true, scale: 3)
                times.append((CACurrentMediaTime() - start) * 1000)
                #expect(rect.intersects(caret))
            }
        }
        #expect(image.size.width > 700)
        let sorted = times.sorted()
        print("draw ANSI • 3x 100x30 p50 \(sorted[15]) ms, p95 \(sorted[28]) ms")
    }

    @Test func pricedCommandsAreNeverImplicitlyDuplicated() throws {
        let draft = AgentDraft()
        let first = AgentDraft.Message(
            parent: 1, program: "orbit-check", model: "", body: "Hello", edits: false, reply: nil)
        let a = try draft.request(for: first).encode()
        #expect(try draft.request(for: first).encode() == a)
        draft.sent()
        #expect(try draft.request(for: first).encode() != a)
        let choices = ModelChoice.parse("m\tModel\thigh\tlow,high\nbad\nm\tDuplicate\t\t")
        #expect(choices.count == 1)
        #expect(choices[0].setting(provider: "agy", level: "high") == "m-high@high")
        #expect(choices[0].setting(provider: "codex", level: "low") == "m@low")
        #expect(choices[0].setting(provider: "codex", level: "unavailable") == "m")
    }

    @Test func loopbackRequiresAnExplicitTunnel() throws {
        let browser = Browser()
        browser.visit("localhost:8080/demo?a=x#two")
        #expect(browser.pages.isEmpty)
        let site = try #require(browser.pending)
        #expect(site.loopback && site.port == 8080)
        #expect(try site.via(60701).absoluteString == "http://127.0.0.1:60701/demo?a=x#two")
        #expect(try Site("5173").loopback)
        #expect(try Site("http://127.1/path").loopback)
        #expect(try Site("http://2130706433/path").loopback)
        #expect(try Site("http://[::ffff:127.0.0.1]/path").loopback)
        #expect(try !Site("127.example.org").loopback)
        #expect(try Site("localhost.example.org").url.scheme == "https")
        #expect(try Site("http://[::1]:8888").loopback)
        #expect(try !Site("example.org").loopback)
        for url in ["file:///etc/hosts", "ssh://a", "http://u:p@localhost:8080/", "https://localhost:99999"] {
            #expect(throws: BridgeFailure.self) { try Site(url) }
        }
    }

    @Test func savedTabsStripSecretsAndValidateBeforeTunnelling() async throws {
        let original = try Site("localhost:8000/project?id=private#token").url
        let safe = try SavedPage(url: original, zoom: 1.25, viewport: 390, desktop: true, includeParameters: false)
        #expect(safe.url.absoluteString == "http://localhost:8000/project")
        #expect(try SavedPage(url: original, includeParameters: true).url == original)
        #expect(throws: BridgeFailure.self) { try SavedPage(url: original, viewport: -1, includeParameters: false) }
        #expect(throws: BridgeFailure.self) { try SavedPage(url: URL(filePath: "/invalid"), includeParameters: false) }
        let group = SavedTabs(name: "UI", pages: [safe, safe], selection: 1, dock: .top, share: 0.42)
        #expect(group.portList == "8000")
        let bytes = try JSONEncoder().encode(group)
        #expect(!String(decoding: bytes, as: UTF8.self).contains("private"))
        #expect(try JSONDecoder().decode(SavedTabs.self, from: bytes) == group)
        let browser = Browser()
        browser.restore(group, on: nil)
        await browser.job?.value
        #expect(browser.failure != nil && browser.pages.isEmpty && !browser.loading)
        let host = sample()
        let first = Terminal(id: 1, host: host)
        let second = Terminal(id: 2, host: host)
        host.terminals = [1: first, 2: second]
        host.selected = 1
        host.browser.open(original)
        #expect(first.browser.pending != nil)
        host.selected = 2
        #expect(host.browser.pending == nil)
        host.disconnect()
        #expect(first.browser.pending == nil)
    }

    @Test func previewProtectsTheTerminalOnCompactDisplays() {
        #expect(!DockSize.fits(.right, in: .init(width: 390, height: 620)))
        #expect(DockSize.placement(.right, in: .init(width: 390, height: 620)) == .bottom)
        #expect(DockSize.placement(.top, in: .init(width: 780, height: 390)) == .right)
        #expect(DockSize.placement(.top, in: .init(width: 390, height: 620)) == .top)
        #expect(DockSize.fits(.bottom, in: .init(width: 390, height: 620)))
        #expect(!DockSize.fits(.bottom, in: .init(width: 390, height: 240)))
        #expect(DockSize.fits(.right, in: .init(width: 850, height: 480)))
        for width in [635.0, 720, 951, 1194] {
            for movement in [-3000.0, -200, 0, 250, 4000] {
                let split = DockSize(length: width, share: 0.48, movement: movement, leading: false, horizontal: true)
                #expect(split.preview >= 292)
                #expect(width - split.preview - 9 >= 292)
            }
        }
    }

    @Test func pairingReviewReusesOnlyTheMatchingAccountAndPinnedIdentity() throws {
        let fleet = Fleet(windows: ProfileWindows())
        defer { fleet.shutdown() }
        let key = "SHA256:" + String(repeating: "A", count: 43)
        let address = Endpoint(host: "desk.invalid", user: "dev", fingerprints: [key])
        var card = Pairing(name: "Studio", endpoint: address, alternate: "studio.local")
        // Scanning or inspecting a card alone never adds or connects a computer.
        if case .new = fleet.pairingMatch(card) {} else { Issue.record("expected a new profile") }
        #expect(fleet.computers.isEmpty)
        try fleet.acceptPairing(card)
        let saved = try #require(fleet.current)
        #expect(fleet.computers.count == 1 && saved.state == .login)
        if case .login(let id) = fleet.panel { #expect(id == saved.id) } else { Issue.record("sign-in missing") }
        saved.profile.name = "Work"
        saved.profile.selected = 42
        var repeatCard = card
        repeatCard.name = "New name"
        repeatCard.endpoint.host = "STUDIO.local"
        repeatCard.endpoint.fingerprints.append("SHA256:" + String(repeating: "B", count: 42) + "A")
        try fleet.acceptPairing(repeatCard)
        #expect(fleet.computers.count == 1 && fleet.current === saved)
        #expect(saved.profile.endpoint == address && saved.profile.name == "Work" && saved.profile.selected == 42)
        card.endpoint.fingerprints = ["SHA256:" + String(repeating: "B", count: 42) + "A"]
        #expect(throws: BridgeFailure.self) { try fleet.acceptPairing(card) }
        #expect(fleet.computers.count == 1 && saved.profile.endpoint == address)
        card.endpoint.user = "other"
        try fleet.acceptPairing(card)
        #expect(fleet.computers.count == 2 && fleet.current !== saved)
        #expect(fleet.current?.profile.endpoint.user == "other")
    }

    @Test func pairingCanAddAnExplicitFallbackWithoutReplacingCredentialsOrOpeningAnotherComputer() throws {
        let fleet = Fleet(windows: ProfileWindows())
        defer { fleet.shutdown() }
        let key = "SHA256:" + String(repeating: "A", count: 43)
        var primary = Endpoint(host: "192.0.2.15", user: "alex", fingerprints: [key])
        let tail = "198.51.100.5"
        let both = Pairing(name: "Studio", endpoint: primary, alternate: tail)
        var original = primary
        original.host = tail
        let known = fleet.add(Profile(name: "Work", endpoint: original))
        known.state = .online
        known.profile.selected = 21
        let old = known.profile
        let choice = try #require(fleet.pairingRoute(both))
        #expect(choice.computer == known.id && choice.address == primary.host)
        try fleet.acceptPairing(both)
        #expect(fleet.current === known && fleet.computers.count == 1)
        #expect(known.online && known.profile == old)
        try fleet.acceptPairing(both, adding: choice)
        #expect(known.profile.alternate == primary.host && known.profile.endpoint == original)
        #expect(known.connectionAddresses == [original, primary])
        #expect(known.profile.selected == 21 && known.online && fleet.pairingRoute(both) == nil)
        #expect(throws: BridgeFailure.self) { try fleet.acceptPairing(both, adding: choice) }
        known.profile.alternate = "manual.invalid"
        try fleet.acceptPairing(both)
        #expect(known.profile.alternate == "manual.invalid" && fleet.computers.count == 1)
        known.profile.alternate = ""
        let other = fleet.add(Profile(name: "Office", endpoint: primary))
        #expect(fleet.pairingRoute(both) == nil)
        try fleet.acceptPairing(both)
        #expect(fleet.current === other)
        primary.fingerprints = ["SHA256:" + String(repeating: "B", count: 42) + "A"]
        other.profile.endpoint = primary
        #expect(throws: BridgeFailure.self) { try fleet.acceptPairing(both) }
        #expect(throws: BridgeFailure.self) { try fleet.acceptPairing(both, adding: choice) }
        #expect(known.profile == old && known.online)
    }

    @Test func pairingDoesNotAcceptDisguisedNamesOrUnboundedCodes() throws {
        let address = Endpoint(
            host: "studio.invalid", user: "dev", fingerprints: ["SHA256:" + String(repeating: "A", count: 43)])
        let card = Pairing(name: "Studio", endpoint: address)
        for value in ["\u{202e}oidutS", "Mac\nStudio", "   ", String(repeating: "x", count: 128)] {
            var bad = card
            bad.name = value
            #expect(throws: BridgeFailure.self) { try Pairing.decode(JSONEncoder().encode(bad)) }
        }
        var bad = card
        bad.endpoint.host = "work\u{202d}station"
        #expect(throws: BridgeFailure.self) { try Pairing.decode(JSONEncoder().encode(bad)) }
        bad = card
        bad.endpoint.fingerprints = Array(repeating: address.fingerprints[0], count: 13)
        #expect(throws: BridgeFailure.self) { try Pairing.decode(JSONEncoder().encode(bad)) }
        #expect(throws: BridgeFailure.self) { try Pairing.decode(Data(repeating: 65, count: 8192)) }
        #expect(throws: BridgeFailure.self) { try Pairing.decode(Data("https://example.invalid/".utf8)) }
    }

    @Test func pairingContainsPublicIdentityOnly() throws {
        let key = "SHA256:" + String(repeating: "A", count: 43)
        let card = Pairing(
            name: "Demo", endpoint: Endpoint(host: "100.64.0.1", user: "me", fingerprints: [key]),
            alternate: "studio.local")
        let data = try JSONEncoder().encode(card)
        #expect(try Pairing.decode(data) == card)
        #expect(!String(decoding: data, as: UTF8.self).contains("password"))
        var bad = card
        bad.alternate = "foo@bar"
        #expect(throws: BridgeFailure.self) { try Pairing.decode(JSONEncoder().encode(bad)) }
        bad = card
        for malformed in [[], [key, key], [String(key.dropLast()) + "B"], [key + "="]] {
            bad.endpoint.fingerprints = malformed
            #expect(throws: BridgeFailure.self) { try Pairing.decode(JSONEncoder().encode(bad)) }
        }
        var p = Profile(name: card.name, endpoint: card.endpoint, alternate: card.alternate ?? "")
        #expect(p.routes.count == 2 && p.routes[1].fingerprints == p.routes[0].fingerprints)
        p.selected = 8
        p.receipts[8] = "receipt"
        p.keeper = Data([1])
        p.installation = Data([2])
        p.forgetSession()
        #expect(p.selected == nil && p.receipts.isEmpty && p.keeper == nil && p.installation == Data([2]))
    }

    @Test func rawLayoutRetainsNamedSessionsOnly() throws {
        var local = ShellLayout()
        let a = local.add(.init(program: .tmux, session: "work"))
        let b = local.add(.init(program: .zellij, session: "docs"), beside: a, side: .right)
        let c = local.add(.init(program: nil, session: ""), beside: a, side: .up)
        #expect(local.sidebar.ordered == [c, a, b])
        local.edit(.divide(a, .right, 660000))
        local.edit(.rename(b, "Reference"))
        local.edit(.pin(b, true))
        let model = try #require(local.resumable)
        #expect(model.sidebar.ordered == [a, b])
        #expect(
            model.rows == [
                .split(horizontal: true, children: [.terminal(a), .terminal(b)], weights: [660000, 340000])
            ])
        #expect(model.targets[b]?.title == "Reference")
        #expect(try JSONDecoder().decode(ShellLayout.self, from: JSONEncoder().encode(model)) == model)
        local.edit(.tab(a, 1))
        local.edit(.move(b, 1))
        local.edit(.join(c, a, .down))
        #expect(local.sidebar.ordered == [b, a, c])
        local.edit(.close(b, []))
        #expect(local.targets[b] == nil && local.pins.isEmpty)
        #expect(local.resumable?.sidebar.ordered == [a])
    }

    @Test func missingJumpHostIsNotADirectRoute() async {
        let host = sample()
        host.profile.route = .jump(UUID())
        await #expect(throws: BridgeFailure.self) { try await host.connectionRoute() }
        host.profile.route = .jump(host.id)
        #expect(!host.profile.canSave)
        host.profile.route = .proxy(NetworkProxy(host: "", port: -1))
        #expect(!host.profile.canSave)
        host.profile.route = nil
        host.profile.mode = .tmux
        host.profile.firstSession = "--help"
        #expect(!host.profile.canSave)
        host.profile.firstSession = "İstanbul"
        #expect(host.profile.canSave)
    }

    @Test func keychainRoundTrip() throws {
        let key = "test." + UUID().uuidString
        defer { try? Vault.delete(key) }
        let original = try Credential.generate()
        try Vault.save(original, key)
        #expect(try Vault.read(Credential.self, key)?.publicKey == original.publicKey)
        try Vault.delete(key)
        #expect(try Vault.read(Credential.self, key) == nil)
    }

    private func sample() -> Computer {
        Computer(Profile(name: "Studio", endpoint: Endpoint(host: "studio.invalid", user: "tester")))
    }
}
