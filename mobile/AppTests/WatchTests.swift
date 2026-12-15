import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

@MainActor @Suite(.serialized)
struct WatchTests {
    @MainActor private final class Scenario {
        var current: Reply = .done
        var lock = false
        var writes = [Request]()
    }
    @Test func watchTransferIsBoundedAndVersioned() throws {
        let token = String(repeating: "X", count: 44)
        var message = WatchMessage(action: .respond, target: token, revision: token, body: "Mavi", key: UUID())
        let encoded = try WatchWire.encode(message)
        #expect(try WatchWire.decode(WatchMessage.self, from: encoded).valid)
        message.protocolVersion += 1
        #expect(!message.valid)
        message.protocolVersion = WatchMessage.version
        message.body = " \n "
        #expect(!message.valid)
        message.body = String(repeating: "ü", count: 1025)
        #expect(!message.valid)
        let clipped = WatchWire.clipped(String(repeating: "👋🏽", count: 24000), bytes: 1024)
        #expect(clipped.utf8.count <= 1024 && clipped.hasSuffix("…"))
        #expect(throws: (any Error).self) { try WatchWire.decode(WatchMessage.self, from: Data(count: 49153)) }
        #expect(throws: (any Error).self) { try WatchWire.encode(Data(count: 49153)) }
        let malformed = WatchMessage(action: .read, target: token, body: "do not send")
        #expect(!malformed.valid)
    }

    private func history(
        _ state: Turn.State, answer: String, task: Bool = false, response: (String, String)? = nil, parent: UInt32 = 1
    ) throws -> Reply {
        var data = Data([22])
        func number(_ value: UInt32) { withUnsafeBytes(of: value.littleEndian) { data.append(contentsOf: $0) } }
        func text(_ value: String) {
            number(UInt32(value.utf8.count))
            data.append(contentsOf: value.utf8)
        }
        number(1)
        text(response == nil ? "turn-1" : "turn-2")
        number(2)
        number(response == nil ? 1 : 2)
        number(1)
        number(response == nil ? 4 : 5)
        number(parent)
        text("lab")
        text("")
        number(task ? 1 : 0)
        text(response?.0 ?? "previous question")
        text(response?.1 ?? "request-key")
        text("")
        number(state.rawValue)
        text(answer)
        return try Reply.decode(data)
    }

    private func setup() -> (Fleet, Computer) {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        let host = fleet.add(
            Profile(
                name: "Studio", endpoint: .init(host: "private.invalid", user: "personal"),
                installation: Data(repeating: 1, count: 16), keeper: Data(repeating: 2, count: 12)))
        host.state = .online
        host.layout.rows = [.terminal(1)]
        host.layout.parents[2] = 1
        var parent = Facts(id: 1)
        parent.title = "private title"
        parent.folder = "/secret"
        parent.status = "working"
        host.facts[1] = parent
        var helper = Facts(id: 2)
        helper.conversation = true
        helper.status = "blocked"
        helper.app = "lab"
        helper.message = "private details"
        host.facts[2] = helper
        host.profile.receipts[2] = "turn-1"
        return (fleet, host)
    }

    @Test func watchDoesNotSendToShellOrAChangedConversation() async throws {
        let old = Preferences.shared.watch
        defer { Preferences.shared.watch = old }
        let (fleet, host) = setup()
        let waiting = try history(.needsInput, answer: "Which color?")
        let changed = try history(.needsInput, answer: "New question")
        let task = try history(.needsInput, answer: "Which color?", task: true)
        let completed = try history(.answered, answer: "Mavi")
        let scenario = Scenario()
        scenario.current = waiting
        let inbox = WatchInbox { _, request in
            if case .history = request { return scenario.current }
            scenario.writes.append(request)
            switch request {
            case .reply(_, _, let text, let key), .continueConversation(_, _, _, let text, let key):
                return try self.history(.answered, answer: "Mavi", response: (text, key))
            default: return completed
            }
        }
        Preferences.shared.watch = false
        let list = WatchMessage(action: .list)
        #expect(await inbox.handle(list, active: { fleet }).status == .off)
        Preferences.shared.watch = true
        fleet.locked = true
        #expect(await inbox.handle(list, active: { fleet }).status == .phone)
        fleet.locked = false
        let rows = await inbox.handle(list, active: { fleet })
        #expect(rows.rows.map(\.phase) == [.waiting, .working])
        let wire = try WatchWire.encode(rows)
        for privateText in ["private", "personal", "secret", "turn-1", "request-key"] {
            #expect(wire.range(of: Data(privateText.utf8)) == nil)
        }
        let shell = try #require(rows.rows.last)
        let openShell = WatchMessage(action: .read, target: shell.id)
        #expect(await inbox.handle(openShell, active: { fleet }).status == .unavailable)
        let token = try #require(rows.rows.first?.id)
        let read = WatchMessage(action: .read, target: token)
        let preview = try #require(await inbox.handle(read, active: { fleet }).detail)
        #expect(preview.action == .clarify && preview.phase == .waiting)
        let key = UUID()
        var reply = WatchMessage(action: .respond, target: token, revision: preview.revision, body: "Mavi", key: key)
        scenario.current = changed
        #expect(await inbox.handle(reply, active: { fleet }).status == .changed)
        scenario.current = task
        #expect(await inbox.handle(reply, active: { fleet }).status == .changed)
        #expect(await inbox.handle(read, active: { fleet }).detail?.action == .clarifyTask)
        #expect(scenario.writes.isEmpty)
        scenario.current = waiting
        #expect(await inbox.handle(reply, active: { fleet }).status == .sent)
        guard case .reply(1, "turn-1", "Mavi", key.uuidString) = scenario.writes.first else {
            Issue.record("Wrong destination")
            return
        }
        scenario.current = completed
        #expect(await inbox.handle(reply, active: { fleet }).status == .changed)
        #expect(scenario.writes.count == 1)
        let next = try #require(await inbox.handle(read, active: { fleet }).detail)
        #expect(next.action == .ask && next.phase == .done)
        reply = .init(action: .respond, target: token, revision: next.revision, body: "Review", key: UUID())
        #expect(await inbox.handle(reply, active: { fleet }).status == .sent)
        guard case .continueConversation(1, "turn-1", false, "Review", _) = scenario.writes.last else {
            Issue.record("Unexpected task permission")
            return
        }
        host.profile.keeper = Data(repeating: 9, count: 12)
        #expect(await inbox.handle(reply, active: { fleet }).status == .changed)
        #expect(scenario.writes.count == 2)
    }

    @Test func aWatchCanReplyToASeparateTabOnlyWhileItsParentAndReceiptMatch() async throws {
        let old = Preferences.shared.watch
        defer { Preferences.shared.watch = old }
        Preferences.shared.watch = true
        let (fleet, host) = setup()
        host.layout.parents.removeAll()
        host.layout.rows = [.terminal(1), .terminal(2)]
        host.layout.inboxRevision = 44
        host.profile.receipts.removeAll()
        let waiting = try history(.needsInput, answer: "Which branch?", task: true)
        let key = UUID()
        let ack = try history(.running, answer: "", task: true, response: ("feature", key.uuidString))
        let scenario = Scenario()
        scenario.current = waiting
        let inbox = WatchInbox { _, command in
            if case .agentOverview = command { return scenario.current }
            if case .history("turn-1") = command { return waiting }
            scenario.writes.append(command)
            return ack
        }
        let rows = await inbox.handle(.init(action: .list), active: { fleet })
        let token = try #require(rows.rows.first?.id)
        let item = try #require(await inbox.handle(.init(action: .read, target: token), active: { fleet }).detail)
        #expect(item.action == .clarifyTask)
        let reply = WatchMessage(action: .respond, target: token, revision: item.revision, body: "feature", key: key)
        scenario.current = try history(.needsInput, answer: "Which branch?", task: true, parent: 3)
        #expect(await inbox.handle(reply, active: { fleet }).status == .unavailable)
        #expect(scenario.writes.isEmpty)
        scenario.current = waiting
        #expect(await inbox.handle(reply, active: { fleet }).status == .sent)
        guard case .humanReply(1, "turn-1", "feature", key.uuidString) = scenario.writes.first else {
            Issue.record("Expected an explicit human clarification in the original conversation")
            return
        }
        #expect(scenario.writes.count == 1 && host.profile.receipts[2] == "turn-2")
    }

    @Test func lockingDuringVerificationAbortsWatchReplyAndDeliveryIsNeverRetried() async throws {
        let old = Preferences.shared.watch
        defer { Preferences.shared.watch = old }
        Preferences.shared.watch = true
        let (fleet, _) = setup()
        let response = try history(.needsInput, answer: "Which branch?")
        let scenario = Scenario()
        let inbox = WatchInbox { _, command in
            if case .history = command {
                if scenario.lock { fleet.locked = true }
                return response
            }
            scenario.writes.append(command)
            throw BridgeFailure.disconnected
        }
        let rows = await inbox.handle(.init(action: .list), active: { fleet })
        let token = try #require(rows.rows.first?.id)
        let item = try #require(await inbox.handle(.init(action: .read, target: token), active: { fleet }).detail)
        let reply = WatchMessage(action: .respond, target: token, revision: item.revision, body: "feature", key: UUID())
        scenario.lock = true
        #expect(await inbox.handle(reply, active: { fleet }).status != .sent)
        #expect(scenario.writes.count == 0)
        scenario.lock = false
        fleet.locked = false
        #expect(await inbox.handle(reply, active: { fleet }).status == .unknown)
        #expect(scenario.writes.count == 1)
    }
}
