import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

@Suite(.serialized) @MainActor
struct AgentInboxTests {
    @MainActor private final class Fixture {
        var requests = [Request]()
        var output = Reply.done
        var fail = false
        var after: (() -> Void)?
        var addresses = [UUID]()
        func respond(_ host: Computer, _ command: Request) async throws -> Reply {
            requests.append(command)
            addresses.append(host.id)
            after?()
            if fail { throw BridgeFailure.disconnected }
            return output
        }
    }
    private func system() -> Fleet {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        return fleet
    }
    private func host(_ fleet: Fleet, _ label: String = "Studio") -> Computer {
        let host = fleet.add(
            Profile(
                name: label, endpoint: .init(host: "studio.invalid", user: "sam", fingerprints: ["verified"]),
                installation: Data(repeating: 9, count: 16), keeper: Data(repeating: 3, count: 12)))
        host.state = .online
        host.layout.rows = [.terminal(1), .terminal(2)]
        host.layout.inboxRevision = 22
        for n: TerminalID in [1, 2] {
            host.terminals[n] = Terminal(id: n, host: host)
            host.facts[n] = Facts(id: n)
        }
        host.facts[2]?.conversation = true
        host.facts[2]?.app = "pi"
        host.facts[2]?.status = "working"
        return host
    }
    private func turn(
        _ state: Turn.State = .needsInput, id: String = "Q", parent: UInt32 = 1, agent: String = "pi", key: String = "",
        text: String = "Run the layout checks", task: Bool = false
    ) throws -> Turn {
        var data = Data([22])
        func number(_ x: UInt32) { withUnsafeBytes(of: x.littleEndian) { data.append(contentsOf: $0) } }
        func string(_ x: String) {
            number(UInt32(x.utf8.count))
            data.append(contentsOf: x.utf8)
        }
        number(1)
        string(id)
        for n: UInt32 in [2, id == "Q" ? 1 : 2, 1, id == "Q" ? 6 : 7, parent] { number(n) }
        string(agent)
        string("model")
        number(task ? 1 : 0)
        for s in [text, key, "/tmp/Çizim"] { string(s) }
        number(state.rawValue)
        string(state == .needsInput ? "Which platform?" : "Passed")
        guard case .turns(let turns) = try Reply.decode(data), let value = turns.first else {
            throw BridgeFailure.malformed
        }
        return value
    }
    @Test func matchingNumbersOnTwoComputersDoNotMixResultsAndShiftingFocusDoesNotRetarget() async throws {
        let fleet = system()
        let a = host(fleet, "Alpha")
        let b = host(fleet, "Beta")
        let fixture = Fixture()
        let job = try turn()
        fixture.output = .turns([job])
        let box = AgentMailbox(request: fixture.respond)
        for c in [a, b, a, b] { await box.refresh(c, in: fleet) }
        #expect(fixture.requests.count == 2)
        let items = box.items(fleet)
        #expect(items.count == 2 && items[0].id != items[1].id)
        let item = try #require(items.first(where: { $0.matches(CommandSearch("beta çizim pi")) }))
        #expect(item.title == "Which platform?" && item.group == .attention)
        #expect(item.live(fleet) === b)
        fleet.focused = a.id
        #expect(try await box.detail(item, in: fleet) == job)
        let draft = box.draft(item)
        draft.text = "Tablet"
        let key = draft.key()
        fixture.output = .turns([try turn(.running, id: "R", key: key, text: "Tablet")])
        try await box.change(.reply, item: item, turn: job, in: fleet)
        guard case .humanReply(1, "Q", "Tablet", let k) = fixture.requests.last else {
            Issue.record("Expected a reply")
            return
        }
        #expect(
            key == k && fixture.addresses.last == b.id && b.profile.receipts[2] == "R" && a.profile.receipts.isEmpty)
        #expect(!box.hasDraft(item.id))
        #expect(
            !fixture.requests.contains(where: {
                if case .collected = $0 { return true }
                return false
            }))
    }

    @Test func staleIdentityOrAnUnrelatedTaskCannotReceiveTheDraft() async throws {
        let fleet = system()
        let host = host(fleet)
        let fixture = Fixture()
        let box = AgentMailbox(request: fixture.respond)
        let job = try turn()
        let item = InboxEntry(host: host, terminal: 2, turn: job)
        let draft = box.draft(item)
        draft.text = "Go"
        for stranger in [try turn(parent: 8), try turn(agent: "codex"), try turn(task: true), try turn(id: "other")] {
            #expect(!box.canChange(item, stranger, in: fleet))
        }
        #expect(box.canChange(item, job, in: fleet))
        fleet.locked = true
        #expect(!box.canChange(item, job, in: fleet) && box.items(fleet).isEmpty)
        fleet.locked = false
        let old = host.terminals[2]
        host.terminals[2] = Terminal(id: 2, host: host)
        #expect(!box.canChange(item, job, in: fleet))
        host.terminals[2] = old
        host.profile.keeper = Data(repeating: 77, count: 12)
        #expect(!box.canChange(item, job, in: fleet))
        #expect(!box.items(fleet).contains(where: { $0.unsent }))
        do {
            try await box.change(.reply, item: item, turn: job, in: fleet)
            Issue.record("The destination was replaced")
        } catch {}
        #expect(fixture.requests.isEmpty)
        box.forget(host.id)
        #expect(!box.hasDraft(item.id))
    }
    @Test func lostAcknowledgementNeverRetriesItselfAndAChangedReplyGetsANewKey() async throws {
        let fleet = system()
        let host = host(fleet)
        let fixture = Fixture()
        let job = try turn(task: true)
        let box = AgentMailbox(request: fixture.respond)
        let item = InboxEntry(host: host, terminal: 2, turn: job)
        let draft = box.draft(item)
        draft.text = "Ship"
        let first = draft.key()
        fixture.fail = true
        do {
            try await box.change(.reply, item: item, turn: job, in: fleet)
            Issue.record("Expected an unknown delivery state")
        } catch AgentMailbox.Failure.unknown {}
        #expect(fixture.requests.count == 1 && draft.key() == first && !box.sending.contains(item.id))
        draft.text = "Wait"
        let next = draft.key()
        #expect(next != first)
        fixture.fail = false
        fixture.output = .turns([try turn(.running, id: "A", key: next, text: "Wait", task: true)])
        fixture.after = { fleet.locked = true }
        do {
            try await box.change(.reply, item: item, turn: job, in: fleet)
            Issue.record("A delayed acknowledgement crossed the lock screen")
        } catch AgentMailbox.Failure.unknown {}
        #expect(fixture.requests.count == 2 && box.hasDraft(item.id) && host.profile.receipts.isEmpty)
    }

    @Test func aLateSnapshotCannotConsumeOrReopenAResolvedQuestion() async throws {
        let fleet = system()
        let fixture = Fixture()
        let host = host(fleet)
        let box = AgentMailbox(request: fixture.respond)
        let job = try turn()
        fixture.output = .turns([job])
        fixture.after = { host.layout.inboxRevision = 23 }
        await box.refresh(host, in: fleet)
        #expect(!box.items(fleet).contains(where: { $0.turn != nil }))
        fixture.after = nil
        await box.refresh(host, in: fleet)
        let item = try #require(box.items(fleet).first)
        box.draft(item).text = "Keep this copy"
        host.layout.inboxRevision = 24
        fixture.output = .turns([try turn(.answered, id: "R")])
        await box.refresh(host, in: fleet)
        let drafts = box.items(fleet).filter(\.unsent)
        #expect(drafts.count == 1 && drafts.first?.id == item.id)
        let saved = try #require(drafts.first)
        #expect(box.draft(saved).text == "Keep this copy")
        #expect(!box.canChange(saved, job, in: fleet))
        #expect(!box.canChange(item, job, in: fleet))
        let count = fixture.requests.count
        do {
            try await box.change(.reply, item: item, turn: job, in: fleet)
            Issue.record("A stale view sent to a closed conversation")
        } catch AgentMailbox.Failure.changed {}
        #expect(fixture.requests.count == count)
        box.discard(saved.id)
        #expect(box.items(fleet).count == 1)
    }

    @Test func aWorkingProgramCanAskAndOnlyItsCurrentReminderCanBeHidden() async throws {
        let fleet = system()
        let host = host(fleet)
        let fixture = Fixture()
        let box = AgentMailbox(request: fixture.respond)
        host.layout.inboxRevision = 0
        host.facts[2]?.conversation = false
        host.facts[2]?.questions = 3
        host.facts[2]?.questionRevision = 777
        await box.refresh(host, in: fleet)
        #expect(fixture.requests.isEmpty)
        let item = try #require(box.items(fleet).first)
        #expect(item.group == .attention && item.turn == nil)
        #expect(fleet.attention.map(\.facts.id) == [2])
        #expect(CommandSearch("soru pi").score(try #require(item.facts), on: host) != nil)
        #expect(box.canChange(item, nil, in: fleet))
        host.facts[2]?.questionRevision = 778
        #expect(!box.canChange(item, nil, in: fleet))
        host.facts[2]?.status = "blocked"
        host.facts[2]?.kind = "permission"
        let current = try #require(box.items(fleet).first)
        #expect(current.facts?.attentionKind == "permission")
        try await box.change(.dismiss, item: current, turn: nil, in: fleet)
        guard case .dismissQuestions(2, 778) = fixture.requests.first else {
            Issue.record("Wrong request")
            return
        }
        #expect(fixture.requests.count == 1)
    }
    @Test func aFollowUpBelongsToTheTurnThatWasReadAndRequiresExplicitReviewAfterAnotherAnswer() throws {
        let draft = AgentDraft()
        draft.target = 2
        draft.text = "Review this"
        draft.bindQuestion(nil, following: "turn-1")
        let message = AgentDraft.Message(
            parent: 1, program: "@2", model: "", body: draft.text, edits: true, reply: nil, following: "turn-1")
        let request = draft.request(for: message, human: true)
        guard case .continueConversation(1, "turn-1", true, "Review this", let key) = request else {
            Issue.record("A follow-up must carry the last receipt and human authority")
            return
        }
        #expect(!key.isEmpty && draft.last?.key == key)
        #expect(try request.encode() == draft.request(for: message, human: true).encode())
        #expect(!draft.hasMoved(from: nil, following: "turn-1"))
        #expect(draft.hasMoved(from: "turn-1"))
        #expect(draft.hasMoved(from: nil, following: "turn-2"))
        draft.editing = true
        draft.moveHere(nil, following: "turn-2")
        #expect(!draft.editing && draft.last == nil && draft.text == "Review this")
        #expect(!draft.hasMoved(from: nil, following: "turn-2"))
    }

    @Test func aNewTaskCannotTakeOverAnAdviceDraft() throws {
        let d = AgentDraft()
        d.provider = "pi"
        d.target = 2
        d.text = "Only share the plan"
        d.bindQuestion(nil)
        #expect(!d.hasMoved(from: nil))
        d.bindQuestion("q1")
        #expect(d.hasMoved(from: "q1"))
        d.editing = true
        d.moveHere("q1")
        #expect(!d.hasMoved(from: "q1") && !d.editing)
        d.target = 3
        #expect(d.hasMoved(from: "q1") && d.hasMoved(from: nil))
        d.text = ""
        d.bindQuestion(nil)
        d.target = nil
        d.text = "A new request"
        d.bindQuestion(nil)
        d.provider = "claude"
        #expect(d.hasMoved(from: nil))
        d.moveHere(nil)
        #expect(!d.hasMoved(from: nil))
    }

    @Test func deliveryMatchesExactBytesAndPreservesSubsequentEdits() async throws {
        let fleet = system()
        let host = host(fleet)
        let fixture = Fixture()
        let job = try turn()
        let box = AgentMailbox(request: fixture.respond)
        let item = InboxEntry(host: host, terminal: 2, turn: job)
        let draft = box.draft(item)
        let composed = "\u{e9}"
        let decomposed = "e\u{301}"
        draft.text = composed
        let key = draft.key()
        draft.text = decomposed
        let later = draft.key()
        #expect(later != key)
        fixture.output = .turns([try turn(.running, id: "A", key: later, text: composed)])
        do {
            try await box.change(.reply, item: item, turn: job, in: fleet)
            Issue.record("A different response was accepted")
        } catch AgentMailbox.Failure.unknown {}
        #expect(box.hasDraft(item.id))
        fixture.output = .turns([try turn(.running, id: "A", key: later, text: decomposed)])
        fixture.after = { draft.text = "A completely different draft" }
        try await box.change(.reply, item: item, turn: job, in: fleet)
        #expect(box.draft(item).text == "A completely different draft")
        #expect(host.profile.receipts[2] == "A")
        let d = AgentDraft()
        let one = AgentDraft.Message(parent: 1, program: "pi", model: "", body: composed, edits: false, reply: nil)
        _ = d.request(for: one)
        let first = d.last?.key
        _ = d.request(for: .init(parent: 1, program: "pi", model: "", body: decomposed, edits: false, reply: nil))
        #expect(first != d.last?.key)
    }

    @Test func tabPlacementIsPartOfTheDeliveryIdentityAndDraftsNeverBecomeNewTurns() throws {
        let d = AgentDraft()
        d.text = "Draft"
        d.bindQuestion("question1")
        #expect(!d.hasMoved(from: "question1"))
        #expect(d.hasMoved(from: nil) && d.hasMoved(from: "question2"))
        var msg = AgentDraft.Message(parent: 1, program: "pi", model: "", body: "Review", edits: false, reply: nil)
        let a = try d.request(for: msg).encode()
        msg.separate = true
        let b = try d.request(for: msg).encode()
        #expect(a != b && b[5] == 15)
        #expect(try d.request(for: msg).encode() == b)
        let old = Data(#"{"parent":1,"program":"pi","model":"","body":"Review","edits":false}"#.utf8)
        #expect(try JSONDecoder().decode(AgentDraft.Message.self, from: old).separate == nil)
        d.sent()
        #expect(!d.separate && !d.hasMoved(from: nil))
    }
}

extension AgentInboxTests {
    @Test func aFoldCannotReplaceTheReadersLastGestureWithAZeroLengthPage() {
        var saved = AgentFormScroll()
        let cover = AgentFormScroll.Layout(width: 340, height: 570, content: 2050)
        let book = AgentFormScroll.Layout(width: 410, height: 540, content: 1560)
        let flat = AgentFormScroll.Layout(width: 640, height: 790, content: 780)
        #expect(saved.offset(in: cover) == nil)
        saved.remember(y: 1110, in: cover)
        for _ in 0..<8 {
            #expect(saved.offset(in: book) == 765)
            saved.remember(y: 0, in: flat)
            #expect(saved.offset(in: flat) == nil)
            #expect(saved.offset(in: cover) == 1110)
        }
        saved.remember(y: 5000, in: book)
        #expect(saved.offset(in: cover) == 1480)
        saved.remember(y: -32, in: cover)
        #expect(saved.offset(in: book) == 0)
    }

    @Test func aTabRequestBindsHostFolderAndPermissionChoicesEvenWhenTheResponseIsLost() throws {
        let fleet = system()
        let first = host(fleet)
        let second = host(fleet, "Desk")
        first.selected = 1
        second.selected = 1
        fleet.focused = first.id
        first.facts[1]?.folder = "/work/caf\u{e9}"
        let item = try #require(first.terminals[1])
        var selection = AgentTabSelection(first, item)
        #expect(selection.current(fleet))
        #expect(selection.begin(in: fleet) == nil)
        selection.choose(.codex)
        selection.browser = true
        selection.review = true
        selection.questions = true
        #expect(selection.command == "moonship mcp --browser --review")
        selection.choose(.opencode)
        #expect(!selection.browser && !selection.questions && !selection.review)
        #expect(selection.command == "moonship mcp")
        selection.questions = true
        selection.review = true
        #expect(selection.command == "moonship mcp --review")
        let sentCandidate = selection.begin(in: fleet)
        let sent = try #require(sentCandidate)
        #expect(!sent.questions && !sent.browser && sent.review && sent.agent == .opencode)
        selection.choose(.claude)
        selection.browser = true
        let retryCandidate = selection.begin(in: fleet)
        let retry = try #require(retryCandidate)
        #expect(try Request.agentTab(sent).encode() == Request.agentTab(retry).encode())
        fleet.focused = second.id
        #expect(!selection.current(fleet) && selection.begin(in: fleet) == nil)
        fleet.focused = first.id
        first.selected = 2
        #expect(!selection.current(fleet))
        first.selected = 1
        first.facts[1]?.folder = "/work/cafe\u{301}"
        #expect(item.facts.folder == sent.folder)
        #expect(!selection.current(fleet))
        first.facts[1]?.folder = sent.folder
        selection.rejected()
        selection.choose(.pi)
        let replacementCandidate = selection.begin(in: fleet)
        let replacement = try #require(replacementCandidate)
        #expect(replacement.key != sent.key && replacement.agent == .pi && !replacement.browser && !replacement.review)
        first.terminals[1] = Terminal(id: 1, host: first)
        #expect(!selection.current(fleet))
    }

    @Test func aNewAgentTabNeedsTheOriginalComputerAccountAndAnUnlockedScreen() throws {
        let fleet = system()
        let computer = host(fleet)
        fleet.focused = computer.id
        computer.selected = 1
        let item = try #require(computer.terminals[1])
        #expect(!AgentTabSelection(computer, item).current(fleet))
        computer.facts[1]?.folder = "/work/atlas"
        var selection = AgentTabSelection(computer, item)
        selection.choose(.claude)
        #expect(selection.current(fleet))
        fleet.locked = true
        #expect(selection.begin(in: fleet) == nil)
        fleet.locked = false
        let original = computer.profile.keeper
        computer.profile.keeper = Data(repeating: 9, count: 12)
        #expect(selection.begin(in: fleet) == nil)
        computer.profile.keeper = original
        #expect(selection.current(fleet))
        computer.profile.endpoint.user = "other"
        #expect(selection.begin(in: fleet) == nil)
    }
}
