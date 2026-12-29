import AVFoundation
import Foundation
import MoonshipBridge
import OSLog
import SwiftUI
import Testing
import UIKit

@testable import Moonship

@MainActor @Suite(.serialized)
struct EngineTests {
    @Test func anInkIsResolvedOnARenderWorkerToo() async {
        let ink = UIColor(Ink.hover)
        let correct = await Task.detached {
            let day = UITraitCollection(userInterfaceStyle: .light)
            let night = UITraitCollection(userInterfaceStyle: .dark)
            return ink.resolvedColor(with: day).isEqual(UIColor(rgb: 0xe9ebf0))
                && ink.resolvedColor(with: night).isEqual(UIColor(rgb: 0x1a1a1d))
        }.value
        #expect(correct)
    }

    @Test func anAccountIsNamedByWhatTellsItFromOthers() {
        var profile = Profile(name: "İstanbul", endpoint: .init(host: "atlas.local", port: 2244, user: "build"))
        profile.alternate = "100.64.0.4"
        profile.endpoint.fingerprints = ["SHA256:private"]
        #expect(profile.accountLabel == "build@atlas.local:2244")
        #expect(profile.spokenAccount.contains("build"))
        #expect(profile.spokenAccount.contains("atlas.local"))
        #expect(profile.spokenAccount.hasSuffix("2244"))
        #expect(!profile.spokenAccount.contains("100.64.0.4"))
        #expect(!profile.spokenAccount.contains("private"))
        profile.endpoint.port = 22
        #expect(profile.accountLabel == "build@atlas.local")
        #expect(profile.spokenAccount.hasSuffix("atlas.local"))
        for host in ["2001:db8::3", "[2001:db8::3]"] {
            profile.endpoint = .init(host: host, port: 2202, user: "dev")
            #expect(profile.accountLabel == "dev@[2001:db8::3]:2202")
        }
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
        guard case .connection(let id) = fleet.panel else {
            Issue.record("Must review identity")
            return
        }
        #expect(id == other.id)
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
        // Undo, on the notice the close shows.
        fleet.cancelClose()
        #expect(fleet.pendingClose == nil && terminal.canType)
        #expect(terminal.draft == "Important work")
        #expect(fleet.prepareClose(host, id: id, helpers: []))
        fleet.finishClose(cancelled)
        #expect(host.selectedTerminal === terminal)
        let pushed = try #require(fleet.pendingClose)
        // A look away, as at Control Center, only waits.
        fleet.scene(.inactive)
        #expect(fleet.pendingClose === pushed && terminal.isClosing)
        fleet.cancelClose()
        #expect(!terminal.isClosing && host.selectedTerminal === terminal && fleet.unclosed == nil)
        #expect(fleet.prepareClose(host, id: id, helpers: []))
        let old = try #require(fleet.pendingClose)
        host.disconnect()
        host.state = .online
        fleet.finishClose(old)
        #expect(host.selectedTerminal === terminal && !terminal.isClosing && fleet.unclosed != nil)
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
        first.profile.selected = 1
        windows.publish(a)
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

    @Test func changingProviderDropsIncompatibleReasoningSettings() {
        let selected = ModelSelection(id: "a", effort: "high")
        #expect(selected.validated(with: []) == ModelSelection())
        let model = ModelChoice(id: "a", title: "A", standard: "", efforts: ["medium"])
        #expect(selected.validated(with: [model]) == ModelSelection(id: "a"))
        let medium = ModelSelection(id: "a", effort: "medium")
        #expect(medium.validated(with: [model]) == medium)
    }

    @Test func controlsRemainReadableWithLowContrastImportedCursors() {
        var custom = Theme.dark
        for n in stride(from: UInt32(0), through: UInt32(255), by: 5) {
            custom.background = n * 0x010101
            custom.cursor = custom.background
            #expect(Theme.contrast(custom.actionRGB, custom.background) >= 4.5)
            #expect(Theme.contrast(custom.mutedRGB, custom.background) >= 4.5)
            #expect(Theme.contrast(custom.actionRGB, custom.backdropRGB) >= 4.5)
        }
    }

    /// What is written in an ink for words is legible on a page and on a card
    /// in every look, and in the light one in a field too.
    @Test func wordsAreLegibleOnWhatTheyStandOn() {
        func rgb(_ color: Color, dark: Bool) -> UInt32 {
            var red: CGFloat = 0
            var green: CGFloat = 0
            var blue: CGFloat = 0
            UIColor(color).resolvedColor(with: UITraitCollection(userInterfaceStyle: dark ? .dark : .light))
                .getRed(&red, green: &green, blue: &blue, alpha: nil)
            return [red, green, blue].reduce(0) { $0 << 8 | UInt32(($1 * 255).rounded()) }
        }
        for theme in [Theme.dark, .oled, .light] {
            for plane in theme.isDark ? [Plane.ground, .raised] : [.ground, .raised, .field] {
                let ground = rgb(theme.plane(plane), dark: theme.isDark)
                for ink in [Ink.secondary, Ink.waitingText, Ink.failedText, Ink.added] {
                    let words = rgb(ink, dark: theme.isDark)
                    #expect(Theme.contrast(words, ground) >= 4.4, "\(theme.name), \(plane)")
                }
            }
        }
    }

    /// The same of the system's own rows, those of a page and the lighter ones
    /// of a sheet, where what an empty field asks for is written too.
    @Test func wordsAreLegibleOnTheSystemsRows() {
        for style in [UIUserInterfaceStyle.light, .dark] {
            for level in [UIUserInterfaceLevel.base, .elevated] {
                let traits = UITraitCollection {
                    $0.userInterfaceStyle = style
                    $0.userInterfaceLevel = level
                }
                func rgb(_ color: UIColor) -> UInt32 {
                    var (red, green, blue) = (CGFloat.zero, CGFloat.zero, CGFloat.zero)
                    color.resolvedColor(with: traits).getRed(&red, green: &green, blue: &blue, alpha: nil)
                    return [red, green, blue].reduce(0) { $0 << 8 | UInt32(($1 * 255).rounded()) }
                }
                let row = rgb(.secondarySystemGroupedBackground)
                for ink in [Ink.secondary, Ink.tertiary, Ink.waitingText, Ink.failedText, Ink.added] {
                    #expect(
                        Theme.contrast(rgb(UIColor(ink)), row) >= 4.4,
                        "\(style == .dark ? "dark" : "light"), \(level == .elevated ? "a sheet" : "a page")")
                }
            }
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
        #expect(throws: NotText.self) { try SourceText(bytes: Data([0, 1])) }
        #expect(throws: NotText.self) { try SourceText(bytes: Data([0xff, 0xfe])) }
        #expect(throws: FileEditIssue.tooLarge) {
            try windows.bytes(String(repeating: "🌙", count: RemoteRevision.limit / 4 + 1))
        }
        #expect(!FileName.valid("../etc"))
        #expect(!FileName.valid("\n"))
        #expect(FileName.valid("🌙.swift"))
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
        fleet.panel = .copyMode(host.id, 7)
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
            first.compactColumn = .detail
            #expect(incoming.route(token, in: first, expired: true))
            // No match in the foreground: the list, where every agent is.
            #expect(first.panel == nil && first.compactColumn == .sidebar)
        }
    }

    @MainActor final class CapturePipe: TerminalPipe {
        let output = AsyncThrowingStream<SSHOutput, Error> { $0.finish() }
        var active = true
        var received = [Data]()
        func writeInput(_ data: Data) { received.append(data) }
        func resize(columns: Int, rows: Int, width: Int, height: Int) {}
        func close() { active = false }
    }

    /// A shell without bracketed paste, in front and ready for keys.
    private func shell() -> (Computer, Terminal, CapturePipe) {
        let host = Computer(Profile(name: "Shell", endpoint: .init(host: "host.invalid", user: "test"), mode: .shell))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        let pipe = CapturePipe()
        host.terminals[1] = terminal
        host.selected = 1
        terminal.rawPipe = pipe
        terminal.ingest(.attached(45, 21, 0))
        return (host, terminal, pipe)
    }

    @Test func aHeldKeyGoesOnWithTheModifierItWentDownWith() throws {
        let (host, terminal, pipe) = shell()
        terminal.modifiers = 4
        for action: UInt8 in [0, 1, 1] { terminal.key(8, action: action) }
        #expect(terminal.modifiers == 0)
        terminal.key(8)
        terminal.modifiers = 4
        terminal.locked = 4
        terminal.key(0, text: "a")
        terminal.key(0, text: "b")
        let word = Data("\u{1b}[1;5C".utf8)
        #expect(pipe.received == [word, word, word, Data("\u{1b}[C".utf8), Data([1]), Data([2])])
        withExtendedLifetime(host) {}
    }

    @Test func handedWordsWaitInTheFieldAndCountAsWrittenOnlyOnceSent() throws {
        let (host, terminal, pipe) = shell()
        terminal.draft = "my draft"
        var written = 0
        // Each line break would be a Return here, so nothing is typed yet.
        #expect(terminal.paste("one\rtwo") { written += 1 })
        #expect(terminal.composing && terminal.draft == "my draft\none\rtwo")
        #expect(!terminal.canInsertDraft && !terminal.sendDraft(enter: false))
        #expect(pipe.received.isEmpty && written == 0)
        #expect(terminal.sendDraft(enter: true))
        #expect(pipe.received == [Data("my draft\rone\rtwo\r".utf8)] && written == 1)
        #expect(!terminal.composing && terminal.draft.isEmpty)
        #expect(!terminal.sendDraft(enter: true) && pipe.received.count == 1 && written == 1)
        // Words that are taken away again count as written for nobody.
        #expect(terminal.paste("three\nfour") { written += 1 })
        terminal.draft = ""
        terminal.draft = "other"
        #expect(terminal.sendDraft(enter: false))
        #expect(pipe.received.last == Data("other".utf8) && written == 1)
        // One line goes in as it is, and counts at once.
        #expect(terminal.paste("five") { written += 1 })
        #expect(pipe.received.last == Data("five".utf8) && written == 2 && !terminal.composing)
        // Nothing can take them: neither the program nor the field.
        host.state = .dialing
        #expect(!terminal.paste("six\nseven") { written += 1 } && !terminal.paste("eight") { written += 1 })
        #expect(!terminal.composing && terminal.draft.isEmpty && written == 2)
    }

    @Test func whatFindFoundIsReadOnAsFindIsPutAway() async throws {
        let (host, terminal, _) = shell()
        defer { withExtendedLifetime(host) {} }
        terminal.live?.keepHistory()
        terminal.ingest(.output(Data((0..<120).map { "row \($0) of it" }.joined(separator: "\r\n").utf8)))
        func found(_ words: String) async throws {
            terminal.isFinding = true
            terminal.query = words
            terminal.find(fresh: true)
            for _ in 0..<200 where terminal.match == nil { try await Task.sleep(for: .milliseconds(10)) }
            #expect(terminal.showingHistory && terminal.match != nil)
        }
        try await found("row 40 ")
        let top = terminal.historyTop
        terminal.endFind(staying: true)
        // The field goes, and says once more that it is empty.
        terminal.find(fresh: true)
        #expect(!terminal.isFinding && terminal.match == nil && terminal.historyTop == top && top == 30)
        // What is typed goes to the last row.
        terminal.type("a")
        #expect(!terminal.showingHistory)
        // Another page over the Terminal puts Find away and leaves the history.
        try await found("row 40 ")
        terminal.endFind()
        #expect(!terminal.showingHistory)
    }

    @Test func severalPastedLinesWaitToBeReadAndRunNothing() throws {
        let (host, terminal, pipe) = shell()
        defer { withExtendedLifetime(host) {} }
        let text = "one\rtwo\r\nthree\nfour\u{202E}abc\u{2066}L"
        #expect(terminal.paste(text, source: .clipboard))
        #expect(terminal.composing && terminal.draft.utf8.elementsEqual(text.utf8))
        #expect(pipe.received.isEmpty)
        #expect(HiddenCharacters.count(in: terminal.draft) == 2)
        #expect(HiddenCharacters.removed(from: text) == "one\rtwo\r\nthree\nfourabcL")
        #expect(HiddenCharacters.count(in: "ş 👨‍👩‍👧 \t\r\n") == 0 && HiddenCharacters.count(in: "a\u{1b}[31m\u{2028}") == 2)
        // What is sent is what was pasted, with the one Return that was pressed.
        #expect(terminal.sendDraft(enter: true))
        #expect(pipe.received == [Data("one\rtwo\rthree\rfour\u{202E}abc\u{2066}L\r".utf8)])
        // A line break by itself is the key.
        terminal.type("\r\n")
        #expect(pipe.received.last == Data("\r".utf8) && !terminal.composing)
        // One copied line leaves the Return at its end to the person.
        #expect(terminal.paste("git status\n", source: .clipboard))
        #expect(pipe.received.last == Data("git status".utf8) && !terminal.composing)
        // One with something in it that does not show waits as several do.
        let given = pipe.received.count
        #expect(terminal.paste("git \u{202E}status", source: .clipboard))
        #expect(terminal.composing && terminal.draft == "git \u{202E}status" && pipe.received.count == given)
        terminal.draft = ""
        terminal.closeCompose()
        #expect(terminal.paste("git \u{202E}status") && !terminal.composing)
        #expect(pipe.received.count == given + 1)
        #expect(!terminal.paste("\n", source: .clipboard))
        pipe.received.removeAll()

        // A program that takes several lines as one paste gets them so. From
        // the clipboard they are read first there too.
        terminal.ingest(.output(Data("\u{1b}[?2004h".utf8)))
        #expect(terminal.paste("one\ntwo"))
        #expect(pipe.received == [Data("\u{1b}[200~one\ntwo\u{1b}[201~".utf8)] && !terminal.composing)
        #expect(terminal.paste("three\nfour\n", source: .clipboard))
        #expect(terminal.composing && terminal.draft == "three\nfour" && pipe.received.count == 1)
        #expect(terminal.takesLines && terminal.canInsertDraft)
        #expect(terminal.sendDraft(enter: false))
        #expect(pipe.received.last == Data("\u{1b}[200~three\nfour\u{1b}[201~".utf8))
        terminal.draft = "five\n"
        terminal.openCompose()
        #expect(terminal.sendDraft(enter: true))
        #expect(pipe.received.last == Data("\u{1b}[200~five\u{1b}[201~\r".utf8))
    }

    @Test func insertFollowsWhetherTheProgramTakesSeveralLinesAsOne() async throws {
        let (host, terminal, _) = shell()
        defer { withExtendedLifetime(host) {} }
        terminal.openCompose()
        terminal.draft = "one\ntwo"
        #expect(!terminal.takesLines && !terminal.canInsertDraft)
        func waits(for wanted: Bool) async throws {
            for _ in 0..<100 where terminal.takesLines != wanted { try await Task.sleep(for: .milliseconds(20)) }
            #expect(terminal.takesLines == wanted && terminal.canInsertDraft == wanted)
        }
        terminal.ingest(.output(Data("\u{1b}[?2004h".utf8)))
        try await waits(for: true)
        terminal.ingest(.output(Data("\u{1b}[?2004l".utf8)))
        // Asked in the moment before it is known, it is read again.
        #expect(!terminal.sendDraft(enter: false) && terminal.draft == "one\ntwo")
        try await waits(for: false)
        terminal.draft = "one\n"
        #expect(terminal.canInsertDraft)
    }

    /// A tap on the screen of a program that takes the mouse is the
    /// program's: full screen has the keyboard's key then.
    @Test func whetherTheProgramTakesTheTapsIsFollowed() {
        let (host, terminal, _) = shell()
        defer { withExtendedLifetime(host) {} }
        #expect(!terminal.takesTaps)
        terminal.ingest(.output(Data("\u{1b}[?1002h\u{1b}[?1006h".utf8)))
        #expect(terminal.takesTaps)
        terminal.ingest(.output(Data("\u{1b}[?1002l".utf8)))
        #expect(!terminal.takesTaps)
    }

    @Test func composedWordsStayWithTheirTerminalAndWaitForItsConnection() throws {
        let (host, terminal, first) = shell()
        host.terminals[2] = Terminal(id: 2, host: host)
        terminal.keyboard = true
        #expect(terminal.takesKeys)
        terminal.openCompose()
        #expect(terminal.composing && terminal.keyboard && !terminal.takesKeys && terminal.hasFoot)
        terminal.draft = "one\ntwo"
        host.selected = 2
        #expect(!terminal.hasFoot && terminal.composing)
        #expect(host.terminals[2]?.composing == false && host.terminals[2]?.draft == "")
        host.selected = 1
        #expect(terminal.hasFoot)
        // While its computer is away the field stays and nothing is sent.
        host.state = .dialing
        #expect(terminal.hasFoot && !terminal.canInsertDraft && !terminal.sendDraft(enter: true))
        #expect(terminal.composing && terminal.draft == "one\ntwo" && first.received.isEmpty)
        let replacement = CapturePipe()
        terminal.rawPipe = replacement
        host.state = .online
        #expect(terminal.sendDraft(enter: true))
        #expect(first.received.isEmpty && replacement.received == [Data("one\rtwo\r".utf8)])
        // Closing the field keeps what is in it.
        terminal.openCompose()
        terminal.draft = "later"
        terminal.closeCompose()
        #expect(!terminal.composing && terminal.draft == "later")
        terminal.openCompose()
        #expect(terminal.draft == "later")
    }

    @Test func marksStayOnTheirWordsWhenTheKeyboardChangesTheHeight() throws {
        let terminal = Terminal(id: 1, host: sample())
        func show(_ lines: Range<Int>, columns: UInt16 = 12, said: String = "line") {
            let text = lines.map { "\(said) \($0)" }.joined(separator: "\r\n")
            terminal.ingest(.attached(columns, UInt16(lines.count), UInt64(text.utf8.count)))
            terminal.ingest(.numbered(UInt64(lines.lowerBound)))
            terminal.ingest(.output(Data(text.utf8)))
        }
        func mark(_ first: (Int, Int), _ last: (Int, Int)) -> TerminalMark {
            TerminalMark(first: .init(row: first.0, col: first.1), last: .init(row: last.0, col: last.1))
        }
        func words() -> String? { terminal.selection.flatMap(terminal.words) }
        show(0..<6)
        terminal.selection = mark((4, 0), (5, 3))
        #expect(words() == "line 4\nline")
        show(2..<6)
        #expect(terminal.selection == mark((4, 0), (5, 3)) && words() == "line 4\nline")
        show(0..<6)
        #expect(words() == "line 4\nline")
        // Another width sets the lines anew, and other words are not the marked ones.
        show(0..<6, columns: 14)
        #expect(terminal.selection == nil)
        terminal.selection = mark((4, 0), (4, 3))
        show(2..<6, columns: 14, said: "else")
        #expect(terminal.selection == nil)
        // Those above the top of a shorter screen stay marked, and only the computer has them.
        show(0..<6)
        terminal.selection = mark((1, 0), (4, 3))
        show(2..<6)
        #expect(terminal.selection == mark((1, 0), (4, 3)) && words() == nil)
    }

    /// A finger marks the words that the computer would, and the rows of a
    /// program's text are copied as they were seen.
    @Test func aWordAndTheRowsOfAProgramAreReadCellByCell() {
        let screen = Screen(24, 3)
        screen.feed(Data("  say \"日本 go\" (a-b.c)\r\nsecond  \r\n│ x".utf8))
        let rows = GridPainter(theme: .dark, type: TypeSettings(), scale: 2).rows(of: screen).map(\.ink.cells)
        #expect(rows[0].count == 24 && rows[0][7] == "日" && rows[0][8] == nil)
        func word(_ row: Int, _ col: Int) -> ClosedRange<Int> { TerminalMark.Cells.word(rows[row], at: col) }
        #expect(word(0, 3) == 2...4 && word(0, 1) == 1...1 && word(0, 6) == 6...6)
        // Either half of a wide character is that.
        #expect(word(0, 8) == 7...10 && TerminalMark.Cells.character(rows[0], at: 8) == 7...8)
        #expect(word(0, 18) == 17...21 && word(2, 0) == 0...0)
        let mark = TerminalMark(text: .scrolled, first: .init(row: 10, col: 7), last: .init(row: 12, col: 2))
        #expect(mark.words([10: rows[0], 11: rows[1], 12: rows[2]]) == "日本 go\" (a-b.c)\nsecond\n│ x")
    }

    /// ⌘3 chooses a tab also while the one in front is still coming, or keeps
    /// a key back that was not sent: its field takes what would be typed.
    @Test func theWindowsShortcutsPassATerminalThatCannotBeTypedIn() {
        final class Key: UIKey {
            let code: UIKeyboardHIDUsage, flags: UIKeyModifierFlags
            init(_ code: UIKeyboardHIDUsage, _ flags: UIKeyModifierFlags) {
                (self.code, self.flags) = (code, flags)
                super.init()
            }
            required init?(coder: NSCoder) { nil }
            override var keyCode: UIKeyboardHIDUsage { code }
            override var modifierFlags: UIKeyModifierFlags { flags }
            override var characters: String { "" }
            override var charactersIgnoringModifiers: String { "" }
        }
        final class Press: UIPress {
            let made: UIKey
            init(_ key: UIKey) {
                made = key
                super.init()
            }
            override var key: UIKey? { made }
        }
        final class Window: UIView {
            var reached = 0
            override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
                reached += presses.count
            }
        }
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "host.invalid", user: "test")))
        let terminal = Terminal(id: 1, host: host)
        terminal.keyboard = true
        let input = TerminalInput()
        let window = Window()
        input.terminal = terminal
        window.addSubview(input)
        func press(_ code: UIKeyboardHIDUsage, _ flags: UIKeyModifierFlags = []) {
            input.pressesBegan([Press(Key(code, flags))], with: nil)
        }
        #expect(!terminal.canType && terminal.pendingOpen == nil)
        press(.keyboardLeftGUI, .command)
        press(.keyboard3, .command)
        press(.keyboardLeftShift, .shift)
        press(.keyboardCloseBracket, [.command, .shift])
        #expect(window.reached == 4 && terminal.inputIssue == nil)
        press(.keyboardA)
        #expect(window.reached == 4 && terminal.inputIssue == .unsent)
        press(.keyboard1, .command)
        #expect(window.reached == 5)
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

    /// The computer sends a Terminal's screen anew where the phone has come behind what
    /// its program draws. Who scrolls that goes on over the new one, but not where it is
    /// of another size, another screen of the program, or of a new connection.
    @Test func aScreenThatComesAnewIsToldOf() throws {
        let fleet = Fleet(windows: ProfileWindows())
        defer { fleet.shutdown() }
        let host = fleet.add(Profile(name: "Demo", endpoint: .init(host: "test.invalid", user: "fixture")))
        let terminal = Terminal(id: 10, host: host)
        var told = [(before: Screen, next: Screen)]()
        terminal.onAnew = { told.append(($0, $1)) }
        let program = "\u{1b}[?1049h\u{1b}[?1002h\u{1b}[?1006h"
        func comes(_ text: String, rows: UInt16 = 6) {
            let bytes = Data(text.utf8)
            terminal.ingest(.attached(20, rows, UInt64(bytes.count)))
            terminal.ingest(.output(bytes))
        }
        comes(program + "one")
        #expect(told.isEmpty)
        let first = try #require(terminal.live)
        comes(program + "two")
        #expect(told.count == 1 && told.last?.before === first && told.last?.next === terminal.live)
        #expect(terminal.live !== first)
        comes(program + "lower", rows: 5)
        comes(program + "as before")
        comes("without a mouse")
        comes(program + "with it")
        #expect(told.count == 1)
        comes(program + "again")
        #expect(told.count == 2)
        terminal.detach()
        comes(program + "a new connection")
        #expect(told.count == 2)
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
        let marked = try #require(terminal.selection)
        #expect(marked.last == .init(row: Int(top.start) + 5, col: 23))
        // It belongs to its rows, wherever the history is read.
        terminal.seek(0.50, within: top)
        #expect(terminal.historyTop == top.row(at: 0.50) && terminal.selection == marked)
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

    /// What is above the screen of Claude Code is asked for as that has come to rest, and not once
    /// more while it shows the same.
    @Test func whatIsAboveAScreenIsAskedForAsItStands() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        _ = try await f.interactiveFleet()
        func rows(_ from: Int, at first: Int, _ count: Int) -> String {
            "\u{1b}[\(first);1H" + (from..<from + count).map { "w\($0)" }.joined(separator: "\r\n")
        }
        f.terminal.ingest(.output(Data(rows(60, at: 1, 20).utf8)))
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: 2)
        let above = RowsAbove()
        let request = Request.above(1, 512)
        func look() {
            above.look { f.terminal.live.map { (f.terminal, painter, $0) } }
        }
        look()
        #expect(try f.requests(request).isEmpty)
        try await f.until { try f.requests(request).count == 1 }
        // It ends with the rows that are on the screen, and has others above them.
        let text = Array((rows(52, at: 481, 28)).utf8)
        f.receive(
            try #require(try f.requests(request).first), [28, 0, 2, 80, 0, UInt8(text.count), 0, 0, 0] + text)
        try await f.until { above.rows(of: f.terminal, painter, columns: 80) != nil }
        let known = try #require(above.rows(of: f.terminal, painter, columns: 80))
        let grid = painter.rows(of: try #require(f.terminal.live))
        #expect(known.count == 512 && !above.isWhole)
        #expect(ReelText.fits(known, grid))
        #expect(above.rows(of: f.terminal, painter, columns: 79) == nil)
        look()
        try await Task.sleep(for: .seconds(0.8))
        #expect(try f.requests(request).count == 1)
        above.forget()
        #expect(above.rows(of: f.terminal, painter, columns: 80) == nil)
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

    /// The computer had it back while it was left, and laid its lines anew: they are laid for this phone once more, and
    /// what was read is as far down among them as it was.
    @Test func anEvictedReadingRowComesBackInThisPhonesSize() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        try await f.evictReadingPane()
        let cover = GridSize(columns: 45, rows: 27, cellWidth: 24, cellHeight: 45, colors: [0, 1, 2])
        f.terminal.grid = cover
        let claim = try Request.present(1, cover, claim: true).encode()
        f.returnToPane()
        #expect(f.pipe.sent.contains { $0.suffix(claim.count) == claim })
        try await Task.sleep(for: .milliseconds(40))
        #expect(try f.requests(.scroll(1, 79)).isEmpty)
        f.terminal.ingest(.attached(45, 27, 4))
        f.terminal.ingest(.numbered(180))
        f.terminal.ingest(.output(Data("live".utf8)))
        // It was row 79 of 97.
        let stream = try await f.readingRequest(at: 147)
        // Input goes to its end, whatever comes of that yet.
        #expect(f.terminal.send(Data("x".utf8)))
        f.page(stream, top: 147)
        try await Task.sleep(for: .milliseconds(40))
        #expect(!f.terminal.showingHistory)
        #expect(f.terminal.visible?.text.hasPrefix("live") == true)
    }

    /// Its size may never come, as from a computer that keeps another viewer's: what was read is found in that one then.
    @Test func anEvictedReadingRowDoesNotWaitForEverForThisPhonesSize() async throws {
        let f = try await ViewerFixture(sample())
        defer { f.finish() }
        try await f.evictReadingPane()
        f.terminal.grid = GridSize(columns: 45, rows: 27, cellWidth: 24, cellHeight: 45, colors: [0, 1, 2])
        f.returnToPane()
        let stream = try await f.readingRequest()
        f.page(stream)
        try await f.until { f.terminal.historyTop == 79 }
        #expect(f.terminal.visible?.text.hasPrefix("row 79") == true)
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
        host.selectFromKeyboard(2)
        #expect(second.grid == cover)
        let selection = try Request.present(2, cover, claim: true).encode()
        #expect(pipe.sent.contains { $0.suffix(selection.count) == selection })
        second.ingest(.attached(45, 27, 0))
        let phone = try #require(second.live)
        second.ingest(.attached(164, 57, 0))
        #expect(second.shown === phone && second.live?.columns == 164)
        second.ingest(.attached(45, 27, 0))
        #expect(second.shown === second.live && second.live?.columns == 45)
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
        #expect(preview.grid == nil)
        #expect(bridge.unacknowledgedWrites == 0)
        let count = pipe.sent.count
        for _ in 0..<8 { host.reconcile() }
        #expect(pipe.sent.count == count)
        host.active(false)
        let released = pipe.sent.count
        first.comes()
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
        t.selection = TerminalMark(first: .init(row: 22, col: 1), last: .init(row: 23, col: 26))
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
        #expect(book.horizontal)
        #expect(book.length(first: true) == 201 && book.start(first: false) == 219)
        #expect(book.length(first: false) == 461)
        let tabletop = try #require(
            DisplayDivision(frame: CGRect(x: -4, y: 339, width: 696, height: 0), in: size, minimum: minimum))
        #expect(!tabletop.horizontal)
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

    @MainActor struct WheelSession {
        let fleet = Fleet(windows: ProfileWindows())
        let terminal: Terminal
        let pipe = CapturePipe()
        var screen: Screen
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: 2)
        let area: CGRect
        let canvas = UIView()
        let surface = ReelSurface()
        let pictures = RowPictures()

        init(columns: UInt16 = 24, rows: UInt16 = 6, width: CGFloat = 280, height: CGFloat = 132) throws {
            screen = Screen(columns, rows)
            area = CGRect(x: 8, y: 4, width: width, height: height)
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

        func start(_ memory: ProgramScroll.Memory? = nil) -> ProgramScroll? {
            let point = GridProjection.Hit(cell: .init(row: 1, col: 2), x: 49, y: 37)
            return ProgramScroll(
                terminal, grid: screen, hit: point, painter: painter, area: area, rowHeight: 18, memory: memory)
        }

        /// The next frame of the display, `time` on its clock. False once the
        /// program's own screen comes back.
        func display(_ wheel: ProgramScroll, at time: Double) -> Bool {
            guard wheel.frame(terminal: terminal, dt: 1 / 60, now: time) else { return false }
            wheel.show(on: canvas, surface: surface, pictures: pictures, scale: 2, caret: false, until: 0)
            return true
        }
    }

    /// iOS has the signs that Claude Code writes before its messages as emoji first.
    @Test func aSignIsTextAsLongAsNothingSaysOtherwise() {
        #expect(GridPainter.asText("⏺") == "⏺\u{FE0E}" && GridPainter.asText("⏸") == "⏸\u{FE0E}")
        for other in ["a", "1", "#", "✅", "⏵", "⏺\u{FE0F}", "ab"] { #expect(GridPainter.asText(other) == nil, "\(other)") }
        let screen = Screen(20, 2)
        screen.feed(Data("\u{1B}[38;2;10;200;10m⏺\u{1B}[0mword".utf8))
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: 3)
        let row = painter.rows(of: screen)[0]
        guard let image = painter.picture(of: row.ink, caret: false, scale: 3, ratio: 1) else {
            Issue.record("no picture")
            return
        }
        // It has the color that the program gave it, all of it, and none of it is outside of its cell.
        let cell = Int(painter.cell.width * 3)
        var (green, others) = (0, 0)
        let (bytes, step) = (image.dataProvider?.data as Data? ?? Data(), image.bytesPerRow)
        for y in 0..<image.height {
            for x in 0..<cell {
                let at = y * step + x * 4
                let (b, g, r) = (Int(bytes[at]), Int(bytes[at + 1]), Int(bytes[at + 2]))
                if g > 150, r < 60, b < 60 { green += 1 } else if r > 120 || b > 120 { others += 1 }
            }
        }
        #expect(green > cell * cell / 4 && others == 0, "\(green), \(others)")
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
        wheel.move(8)
        #expect(view.display(wheel, at: 1))
        #expect(view.pipe.received == [Data("\u{1b}[<64;3;2M".utf8)])
        #expect(wheel.valid(for: terminal, painter: view.painter, area: view.area))
        #expect(!wheel.valid(for: terminal, painter: view.painter, area: view.area.insetBy(dx: 0, dy: 3)))
        view.screen.feed(Data("\u{1b}[?1002l".utf8))
        #expect(!view.screen.tracksMouse && view.screen.alternate)
        #expect(!wheel.valid(for: terminal, painter: view.painter, area: view.area))
        wheel.move(65)
        #expect(!view.display(wheel, at: 1.1))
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

    @Test func aProgramThatDoesNotAnswerGetsNoMoreThanTheFingersRows() throws {
        let view = try WheelSession()
        defer { view.fleet.shutdown() }
        view.screen.feed(Data("\u{1B}[?1002h\u{1B}[?1006h".utf8))
        let wheel = try #require(view.start())
        #expect(view.display(wheel, at: 1))
        // Nothing is laid over the program's own screen that shows the same.
        #expect(!wheel.shows && !view.surface.shows)
        wheel.move(8)
        #expect(view.display(wheel, at: 1.02))
        wheel.release(speed: 1900, now: 1.03)
        let ended = try #require((1...60).first { !view.display(wheel, at: 1.03 + Double($0) / 60) })
        #expect(ended > 5)
        #expect(view.pipe.received.count == 1)
        #expect(wheel.place == 0 && wheel.memory == nil)
    }

    @Test func quickFlicksOverAMenuAreGivenWhole() throws {
        let view = try WheelSession()
        defer { view.fleet.shutdown() }
        // Its mark goes from row to row, the words stay.
        func menu(_ mark: Int) -> Data {
            let rows = (0..<6).map { $0 == mark ? "\u{1B}[7mRow \($0)\u{1B}[0m" : "Row \($0)" }
            return Data(("\u{1B}[H" + rows.joined(separator: "\r\n")).utf8)
        }
        view.screen.feed(Data("\u{1B}[?1002h\u{1B}[?1006h".utf8) + menu(5))
        let notch = Data("\u{1B}[<64;3;2M".utf8)
        func notches() -> Int { view.pipe.received.reduce(0) { $0 + $1.count } / notch.count }
        let wheel = try #require(view.start())
        // One is over before a frame, and another before the first answer.
        wheel.move(40)
        wheel.release(speed: 1200, now: 1)
        #expect(view.display(wheel, at: 1.01) && notches() == 1)
        wheel.hold(now: 1.05)
        wheel.resume(at: GridProjection.Hit(cell: .init(row: 1, col: 2), x: 49, y: 37))
        wheel.move(40)
        #expect(view.display(wheel, at: 1.06))
        wheel.release(speed: 1200, now: 1.07)
        #expect(view.display(wheel, at: 1.08) && notches() == 1)
        view.screen.feed(menu(4))
        wheel.outputChanged(now: 1.3)
        #expect(view.display(wheel, at: 1.31))
        // The finger went 4.4 rows in all.
        #expect(notches() == 4)
        view.screen.feed(menu(1))
        wheel.outputChanged(now: 1.6)
        _ = try #require((1...180).first { !view.display(wheel, at: 1.6 + Double($0) / 60) })
        #expect(notches() == 4 && wheel.place == 0)
        #expect(view.pipe.received.allSatisfy { $0.starts(with: notch) })
    }

    @Test func aFlickBetweenTwoFramesScrollsAProgramThatIsNotKnownYet() throws {
        let view = try WheelSession()
        defer { view.fleet.shutdown() }
        view.screen.feed(Data("\u{1B}[?1002h\u{1B}[?1006hA\r\nB\r\nC\r\nD\r\nE\r\nF".utf8))
        let wheel = try #require(view.start())
        wheel.move(60)
        wheel.release(speed: 1900, now: 1)
        #expect(view.display(wheel, at: 1.01) && view.pipe.received.count == 1)
        view.screen.feed(Data("\u{1B}[H@\r\nA\r\nB\r\nC\r\nD\r\nE".utf8))
        wheel.outputChanged(now: 1.05)
        for tick in 1...6 { #expect(view.display(wheel, at: 1.05 + Double(tick) / 60)) }
        // It glides on, and the program is asked for more.
        #expect(wheel.place > 0.5 && view.pipe.received.count > 1)
    }

    @Test func aFingerHoldsTheTextEvenWhereAnAnswerIsLate() throws {
        let view = try WheelSession()
        defer { view.fleet.shutdown() }
        view.screen.feed(Data("\u{1B}[?1002h\u{1B}[?1006hA\r\nB\r\nC\r\nD\r\nE\r\nF".utf8))
        let wheel = try #require(view.start())
        wheel.move(18)
        #expect(view.display(wheel, at: 1))
        view.screen.feed(Data("\u{1B}[H@\r\nA\r\nB\r\nC\r\nD\r\nE".utf8))
        wheel.outputChanged(now: 1.05)
        for tick in 1...5 { #expect(view.display(wheel, at: 1.05 + Double(tick) / 60)) }
        wheel.release(speed: 1900, now: 1.15)
        for tick in 1...3 { #expect(view.display(wheel, at: 1.15 + Double(tick) / 60)) }
        wheel.hold(now: 1.2)
        let place = wheel.place
        #expect(place > 0.5)
        view.screen.feed(Data("\u{1B}[H=\r\n@\r\nA\r\nB\r\nC\r\nD".utf8))
        wheel.outputChanged(now: 1.25)
        for tick in 1...30 {
            #expect(view.display(wheel, at: 1.25 + Double(tick) / 60))
            #expect(abs(wheel.place - place) < 0.001)
        }
        // The finger goes on from there, at the cell that it is on.
        wheel.resume(at: GridProjection.Hit(cell: .init(row: 3, col: 5), x: 90, y: 65))
        wheel.move(4.5)
        #expect(view.display(wheel, at: 2))
        #expect(abs(wheel.place - place - 0.25) < 0.001)
        // Only a touch: it comes to rest on a row, and the program is called back to it.
        wheel.hold(now: 2.1)
        wheel.letGo(now: 2.2)
        let sent = view.pipe.received.count
        let called = try #require(
            (1...60).first { view.display(wheel, at: 2.2 + Double($0) / 60) && view.pipe.received.count > sent })
        view.screen.feed(Data("\u{1B}[H@\r\nA\r\nB\r\nC\r\nD\r\nE".utf8))
        wheel.outputChanged(now: 2.21 + Double(called) / 60)
        _ = try #require((1...60).first { !view.display(wheel, at: 2.2 + Double(called + $0) / 60) })
        #expect(abs(wheel.place - wheel.place.rounded()) < 0.006)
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

    @Test func aNewDragMovesTheRowsOfTheLastOneBeforeTheNextReply() throws {
        let view = try WheelSession()
        defer { view.fleet.shutdown() }
        view.screen.feed(Data("\u{1B}[?1002h\u{1B}[?1006hA\r\nB\r\nC\r\nD\r\nAnswer\r\nEnter".utf8))
        let first = try #require(view.start())
        first.move(18)
        #expect(view.display(first, at: 1))
        view.screen.feed(Data("\u{1B}[H@\r\nA\r\nB\r\nC\r\nAnswer\r\nEnter".utf8))
        first.outputChanged(now: 1.02)
        for tick in 1...12 { #expect(view.display(first, at: 1.02 + Double(tick) / 60)) }
        first.release(speed: 0, now: 1.3)
        _ = try #require((1...90).first { !view.display(first, at: 1.3 + Double($0) / 60) })
        let memory = try #require(first.memory)
        let next = try #require(view.start(memory))
        // Back to a row that was seen: it needs no answer.
        next.move(-3)
        #expect(view.display(next, at: 3))
        #expect(abs(next.place - first.place.rounded() + 1.0 / 6) < 0.001 && next.shows)
        let anew = try #require(view.start())
        anew.move(-3)
        #expect(view.display(anew, at: 3))
        #expect(anew.place == 0 && !anew.shows)
        view.screen.resize(25, 7)
        #expect(!next.valid(for: view.terminal, painter: view.painter, area: view.area))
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
        t.selection = TerminalMark(first: .init(row: 1, col: 4), last: .init(row: 3, col: 9))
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

    /// As Claude Code shows its pictures: fit in the middle of a box of cells,
    /// each cell its own part, and nothing else is drawn there.
    @Test func anImageIsDrawnOnTheCellsPrintedForIt() throws {
        let rows = ["\u{305}", "\u{30d}"]
        let columns = ["\u{305}", "\u{30d}", "\u{30e}", "\u{310}"]
        func cells(_ row: Int, from: Int) -> String {
            columns[from...].map { "\u{10eeee}" + rows[row] + $0 }.joined()
        }
        // Red over blue, in a box of four columns and two rows.
        let pixels = Data([255, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 255])
        let screen = Screen(8, 5)
        screen.feed(Data("\u{1b}_Ga=T,U=1,i=7,f=24,s=2,v=2,c=4,r=2,q=2;\(pixels.base64EncodedString())\u{1b}\\".utf8))
        // Its second row above, without the first column; its first two rows below that.
        screen.feed(Data("\u{1b}[38;5;7m\u{1b}[1;1H\(cells(1, from: 1))\u{1b}[4;1H\(cells(0, from: 0))".utf8))
        let painter = GridPainter(theme: .dark, type: TypeSettings(), scale: 2)
        let cell = painter.cell
        let rect = CGRect(x: 0, y: 0, width: cell.width * 8, height: cell.height * 5)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 2
        format.opaque = true
        let image = UIGraphicsImageRenderer(bounds: rect, format: format).image { output in
            _ = painter.draw(
                screen, in: rect, using: output.cgContext, match: nil, cursor: false, scale: 2)
        }
        let drawn = try #require(image.cgImage)
        func value(_ col: CGFloat, _ row: CGFloat) throws -> [UInt8] {
            try colorSample(drawn, x: Int(col * cell.width * 2), y: Int(row * cell.height * 2))
        }
        let ground = try value(7.5, 2.5)
        #expect(try value(1, 0.5) == [0, 0, 255, 255])
        #expect(try value(2, 3.4) == [255, 0, 0, 255])
        for (col, row) in [(3.5, 0.5), (4.5, 3.4), (2, 1.5), (2, 4.5)] as [(CGFloat, CGFloat)] {
            #expect(try value(col, row) == ground)
        }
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
                    screen, in: rect, using: output.cgContext, match: nil,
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
                    screen, in: rect, using: context.cgContext, match: nil, cursor: true, scale: 3)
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
        #expect(choices.map(\.title) == ["Model"] && choices.first?.efforts == ["low", "high"])
    }

    @Test func thePagesOfTheComputerItselfAreKnown() throws {
        let site = try Site("localhost:8080/demo?a=x#two")
        #expect(site.isOwn && Site.own(site.url) == OwnPort(8080))
        #expect(Site.at(60701, site.url).absoluteString == "http://localhost:60701/demo?a=x#two")
        #expect(try Site("5173").isOwn)
        #expect(try Site("http://127.1/path").isOwn)
        #expect(try Site("http://2130706433/path").isOwn)
        #expect(try Site("http://[::ffff:127.0.0.1]/path").isOwn)
        #expect(try !Site("127.example.org").isOwn)
        #expect(try Site("localhost.example.org").url.scheme == "https")
        #expect(try Site("http://[::1]:8888").isOwn)
        #expect(Site.own(try Site("http://[::1]:8888").url) == OwnPort(8888, ipv6: true))
        #expect(try !Site("example.org").isOwn)
        for url in ["file:///etc/hosts", "ssh://a", "http://u:p@localhost:8080/", "https://localhost:99999"] {
            #expect(throws: BridgeFailure.self) { try Site(url) }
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
        let saved = try fleet.acceptPairing(card)
        #expect(fleet.current === saved)
        #expect(fleet.computers.count == 1 && saved.state == .login)
        // Its sign-in is the next step of the sheet that asked: nothing else opens.
        #expect(fleet.panel == nil)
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
        var old = known.profile
        let choice = try #require(fleet.pairingRoute(both))
        #expect(choice.computer == known.id && choice.address == primary.host)
        try fleet.acceptPairing(both)
        #expect(fleet.current === known && fleet.computers.count == 1)
        // That a person added it is all that is new, and is told there.
        old.phone = Acquaintance(joins: true)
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
        p.keeper = Data([1])
        p.installation = Data([2])
        p.forgetSession()
        #expect(p.selected == nil && p.keeper == nil && p.installation == Data([2]))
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
