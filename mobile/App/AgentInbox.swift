import Foundation
import MoonshipBridge
import SwiftUI

// The terminal number and even the task id are local to one Keeper.
// Keep a handoff to another network distinct from replacing the computer.
struct InboxDevice: Hashable {
    let id: UUID
    let installation: Data?
    let keeper: Data?
    let user: String

    @MainActor init(_ host: Computer) {
        id = host.id
        installation = host.profile.installation
        keeper = host.profile.keeper
        user = host.profile.endpoint.user
    }
}

struct InboxTarget: Hashable {
    let device: InboxDevice
    let host: ObjectIdentifier
    let connection: UUID

    @MainActor init(_ value: Computer) {
        device = InboxDevice(value)
        host = ObjectIdentifier(value)
        connection = value.connectionID
    }

    @MainActor func resolve(_ fleet: Fleet) -> Computer? {
        guard fleet.started, !fleet.locked, !fleet.finished, !fleet.suspended,
            let current = fleet.computers.first(where: { $0.id == device.id }),
            current.canInteract, current.profile.mode == .moonship,
            self == InboxTarget(current)
        else { return nil }
        return current
    }
}

struct InboxKey: Hashable {
    let device: InboxDevice
    let terminal: TerminalID
    let receipt: String?
}

struct InboxEntry: Identifiable {
    enum Group: Int, CaseIterable, Identifiable {
        case attention, working, results
        var id: Int { rawValue }
        var title: LocalizedStringKey {
            switch self {
            case .attention: "Needs you"
            case .working: "Working"
            case .results: "Results"
            }
        }
    }

    let target: InboxTarget
    let hostName: String
    let facts: Facts?
    let terminalObject: ObjectIdentifier?
    let parentObject: ObjectIdentifier?
    let id: InboxKey
    let turn: Turn?
    var unsent = false

    @MainActor init(host: Computer, terminal: TerminalID, turn: Turn? = nil) {
        target = InboxTarget(host)
        hostName = host.profile.name
        facts = host.facts[terminal]
        terminalObject = host.terminals[terminal].map(ObjectIdentifier.init)
        parentObject = turn.flatMap { host.terminals[$0.parent] }.map(ObjectIdentifier.init)
        id = InboxKey(device: target.device, terminal: terminal, receipt: turn?.id)
        self.turn = turn
    }

    var group: Group {
        if unsent { return .attention }
        if let turn {
            switch turn.state {
            case .needsInput, .paused, .failed: return .attention
            case .running, .queued, .stopping: return .working
            default: return .results
            }
        }
        switch facts?.attentionStatus {
        case "blocked", "error": return .attention
        case "working": return .working
        default: return .results
        }
    }
    var title: String {
        if let turn {
            if turn.state == .needsInput && !turn.answer.isEmpty { return turn.answer }
            return turn.question
        }
        return facts?.displayName ?? "#\(id.terminal)"
    }
    var agent: String {
        if let turn { return AgentSetup.Program(rawValue: turn.agent)?.name ?? turn.agent }
        return facts?.app ?? ""
    }
    var subtitle: String {
        if unsent { return String(localized: "Unsent reply") }
        if let turn {
            if turn.state == .needsInput { return turn.question }
            return turn.answer
        }
        if let facts, facts.questions > 0, facts.attentionKind == "question", facts.status == "working" {
            return String(localized: "Still working. Answer in the terminal.")
        }
        return facts?.message ?? ""
    }
    var color: Color {
        if turn?.state == .failed || (turn == nil && facts?.status == "error" && facts?.questions == 0) {
            return StatusInk.error.color
        }
        switch group {
        case .attention: return StatusInk.waiting.color
        case .working: return StatusInk.working.color
        case .results: return StatusInk.finished.color
        }
    }
    var symbol: String {
        if unsent { return "square.and.pencil" }
        if let facts, turn == nil { return facts.glyph }
        switch turn?.state {
        case .needsInput: return "questionmark.bubble"
        case .paused: return "pause.circle"
        case .queued: return "clock"
        case .failed: return "exclamationmark.triangle"
        case .cancelled, .stopping: return "stop.circle"
        case .running: return "waveform"
        default: return "checkmark.circle"
        }
    }

    func matches(_ search: CommandSearch) -> Bool {
        if search.isEmpty { return true }
        let folder = turn?.folder ?? facts?.folder ?? ""
        let secondary = [agent, subtitle, hostName, "#\(id.terminal)", (folder as NSString).lastPathComponent].joined(
            separator: " ")
        return search.score(title, secondary) != nil
    }

    @MainActor func live(_ fleet: Fleet, parent: Bool = false) -> Computer? {
        guard let host = target.resolve(fleet) else { return nil }
        let terminal = parent ? turn?.parent : id.terminal
        guard let terminal, let live = host.terminals[terminal],
            ObjectIdentifier(live) == (parent ? parentObject : terminalObject),
            let current = host.facts[terminal], current.exitStatus == nil
        else { return nil }
        if !parent && turn != nil && !current.conversation { return nil }
        return host
    }
    func matches(_ full: Turn) -> Bool {
        guard let original = turn else { return false }
        return full.id == original.id && full.terminal == id.terminal && full.parent == original.parent
            && full.task == original.task && full.isUser == original.isUser
            && full.agent == original.agent && full.model == original.model
            && full.folder.utf8.elementsEqual(original.folder.utf8)
            && full.number == original.number && full.depth == original.depth
    }
}

struct InboxObservation: Equatable {
    let target: InboxTarget
    let revision: UInt64
    let available: Bool
    @MainActor init(_ host: Computer) {
        target = InboxTarget(host)
        revision = host.layout.inboxRevision
        available = host.canInteract && host.profile.mode == .moonship
    }
}

@MainActor @Observable
final class InboxDraft {
    let original: InboxEntry
    var text = ""
    private var last: (String, String)?
    init(_ item: InboxEntry) { original = item }
    func key() -> String {
        if let last, last.0.utf8.elementsEqual(text.utf8) { return last.1 }
        let value = UUID().uuidString
        last = (text, value)
        return value
    }
}

/// Window-local. The only persistent state is the existing receipt index.
/// Refreshes are triggered by computer changes while the inbox is visible.
@MainActor @Observable
final class AgentMailbox {
    typealias Send = @MainActor (Computer, Request) async throws -> Reply
    enum Action { case reply, stop, resume, dismiss }
    enum Failure: Error, LocalizedError {
        case changed, offline, unknown, newer
        var errorDescription: String? {
            switch self {
            case .changed: String(localized: "This request changed. Review it again before sending.")
            case .offline: String(localized: "Go back and reopen this item when the computer is connected.")
            case .unknown: String(localized: "Delivery is unconfirmed. Check the conversation before trying again.")
            case .newer: String(localized: "Update Moonship on this computer to use Agent Inbox.")
            }
        }
    }
    private struct Page {
        let anchor: InboxObservation
        let turns: [Turn]
        let latest: [TerminalID: Turn]
    }
    private let request: Send
    private var pages = [UUID: Page]()
    private var drafts = [InboxKey: InboxDraft]()
    private var attempts = [UUID: UUID]()
    private(set) var loading = Set<UUID>()
    private(set) var issues = [UUID: String]()
    private(set) var sending = Set<InboxKey>()
    private(set) var changes = 0

    init(request: @escaping Send = { host, command in try await host.request(command) }) {
        self.request = request
    }
    func clear() {
        pages.removeAll()
        drafts.removeAll()
        attempts.removeAll()
        issues.removeAll()
        loading.removeAll()
        sending.removeAll()
    }
    func forget(_ id: UUID) {
        pages[id] = nil
        attempts[id] = nil
        issues[id] = nil
        loading.remove(id)
        drafts = drafts.filter { $0.key.device.id != id }
        sending = sending.filter { $0.device.id != id }
    }
    func draft(_ item: InboxEntry) -> InboxDraft {
        if let found = drafts[item.id] { return found }
        let made = InboxDraft(item)
        drafts[item.id] = made
        return made
    }
    func hasDraft(_ key: InboxKey) -> Bool { !(drafts[key]?.text.isEmpty ?? true) }
    func discard(_ key: InboxKey) {
        if !sending.contains(key) { drafts[key] = nil }
    }
    func tidy() {
        drafts = drafts.filter { !$0.value.text.isEmpty || sending.contains($0.key) }
    }

    func refresh(_ host: Computer, in fleet: Fleet, force: Bool = false) async {
        let anchor = InboxObservation(host)
        let id = host.id
        guard anchor.available, anchor.target.resolve(fleet) === host else {
            attempts[id] = nil
            pages[id] = nil
            loading.remove(id)
            issues[id] = nil
            return
        }
        if !force, pages[id]?.anchor == anchor && issues[id] == nil { return }
        let ticket = UUID()
        attempts[id] = ticket
        issues[id] = nil
        guard anchor.revision != 0 else {
            pages[id] = nil
            loading.remove(id)
            return
        }
        loading.insert(id)
        defer { if attempts[id] == ticket { loading.remove(id) } }
        do {
            guard case .turns(let turns) = try await request(host, .agentOverview),
                turns.allSatisfy({ !$0.id.isEmpty && $0.parent > 0 && $0.terminal > 0 && $0.key.isEmpty }),
                Set(turns.map(\.id)).count == turns.count
            else { throw BridgeFailure.malformed }
            guard !Task.isCancelled, attempts[id] == ticket, anchor == InboxObservation(host),
                anchor.target.resolve(fleet) === host
            else { return }
            // The overview is newest first. Keep only a reference to the
            // current subject per terminal for the sidebar and tabs.
            let latest = Dictionary(turns.map { ($0.terminal, $0) }, uniquingKeysWith: { first, _ in first })
            pages[id] = Page(anchor: anchor, turns: turns, latest: latest)
        } catch {
            guard !Task.isCancelled, attempts[id] == ticket, anchor == InboxObservation(host),
                anchor.target.resolve(fleet) === host
            else { return }
            pages[id] = nil
            issues[id] = error.localizedDescription
        }
    }
    func latest(on host: Computer, for id: TerminalID) -> Turn? {
        guard host.canInteract, host.facts[id]?.conversation == true,
            let page = pages[host.id], page.anchor.target == InboxTarget(host)
        else { return nil }
        return page.latest[id]
    }

    func title(on host: Computer, for facts: Facts) -> String {
        guard facts.name.isEmpty, let turn = latest(on: host, for: facts.id),
            let line = turn.question.split(whereSeparator: \.isNewline).first
        else { return facts.displayName }
        return ReviewSource.visible(String(line.prefix(120)))
    }

    func items(_ fleet: Fleet) -> [InboxEntry] {
        var entries = [InboxEntry]()
        guard fleet.started, !fleet.locked, !fleet.finished, !fleet.suspended else { return [] }
        for host in fleet.computers where host.profile.mode == .moonship {
            let snapshot = InboxObservation(host)
            if snapshot.available {
                let page = pages[host.id]
                let turns = page?.anchor.target == snapshot.target && snapshot.revision != 0 ? page?.turns ?? [] : []
                let managed = Set(turns.map(\.terminal))
                for turn in turns { entries.append(InboxEntry(host: host, terminal: turn.terminal, turn: turn)) }
                for id in host.layout.ordered where !managed.contains(id) {
                    guard let facts = host.facts[id], facts.exitStatus == nil,
                        ["blocked", "error", "working", "done"].contains(facts.attentionStatus) || facts.conversation
                    else { continue }
                    entries.append(InboxEntry(host: host, terminal: id))
                }
            }
            for draft in drafts.values
            where draft.original.id.device == snapshot.target.device
                && !draft.text.isEmpty && !sending.contains(draft.original.id)
                && !entries.contains(where: { $0.id == draft.original.id })
            {
                var item = draft.original
                item.unsent = true
                entries.append(item)
            }
        }
        return entries.sorted { $0.group.rawValue < $1.group.rawValue }
    }

    func detail(_ item: InboxEntry, in fleet: Fleet) async throws -> Turn {
        guard !item.unsent, let host = item.target.resolve(fleet), let id = item.id.receipt else {
            throw Failure.offline
        }
        guard case .turns(let turns) = try await request(host, .agentTurn(id)), turns.count == 1,
            let turn = turns.first, item.matches(turn)
        else { throw Failure.changed }
        guard !Task.isCancelled, item.target.resolve(fleet) === host else { throw Failure.offline }
        return turn
    }
    func canChange(_ item: InboxEntry, _ full: Turn?, in fleet: Fleet) -> Bool {
        guard !item.unsent, !sending.contains(item.id), let host = item.live(fleet) else { return false }
        if let full {
            guard item.matches(full), item.live(fleet, parent: true) === host else { return false }
            // A sibling window can finish the question while its detail is visible.
            // A stale row must not be actionable once the overview has advanced.
            if let page = pages[host.id], page.anchor == InboxObservation(host) {
                guard let row = page.turns.first(where: { $0.id == full.id }),
                    item.matches(row), row.state == full.state
                else { return false }
            }
            return true
        }
        guard item.turn == nil, let facts = item.facts, facts.questions > 0, facts.questionRevision != 0 else {
            return false
        }
        return host.facts[item.id.terminal]?.questionRevision == facts.questionRevision
    }

    @discardableResult func change(_ action: Action, item: InboxEntry, turn: Turn?, in fleet: Fleet) async throws
        -> InboxKey?
    {
        guard canChange(item, turn, in: fleet), let host = item.target.resolve(fleet) else { throw Failure.changed }
        let id = item.id
        let command: Request
        let outgoing = drafts[id]
        let text = outgoing?.text ?? ""
        let key: String? = action == .reply ? outgoing?.key() : nil
        switch action {
        case .dismiss:
            guard turn == nil, let revision = item.facts?.questionRevision else { throw Failure.changed }
            command = .dismissQuestions(id.terminal, revision)
        case .reply:
            guard let turn, turn.state == .needsInput, let key,
                !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                text.utf8.count <= 16384
            else { throw Failure.changed }
            command = .humanReply(turn.parent, turn.id, text, key)
        case .stop:
            guard let turn, [.running, .paused, .needsInput, .queued].contains(turn.state) else {
                throw Failure.changed
            }
            command = .cancel(turn.parent, turn.id, turn.state == .queued || turn.state == .paused)
        case .resume:
            guard let turn, turn.state == .paused else { throw Failure.changed }
            command = .resume(turn.parent, turn.id)
        }
        sending.insert(id)
        defer {
            sending.remove(id)
            changes &+= 1
        }
        do {
            let reply = try await request(host, command)
            guard item.target.resolve(fleet) === host else { throw Failure.unknown }
            var delivery: InboxKey?
            switch (action, reply) {
            case (.dismiss, .done): break
            case (.reply, .turns(let turns)):
                guard let turn, turns.count == 1, let next = turns.first, next.parent == turn.parent,
                    next.isUser, next.terminal == turn.terminal, next.number > turn.number, next.depth == turn.depth,
                    next.task == turn.task, next.agent == turn.agent, next.model == turn.model,
                    next.folder.utf8.elementsEqual(turn.folder.utf8), next.question.utf8.elementsEqual(text.utf8),
                    next.key == key, !next.id.isEmpty, next.id != turn.id
                else { throw Failure.unknown }
                if drafts[id] === outgoing && outgoing?.text.utf8.elementsEqual(text.utf8) == true { drafts[id] = nil }
                delivery = InboxKey(device: id.device, terminal: id.terminal, receipt: next.id)
                host.profile.receipts[id.terminal] = next.id
                host.changed?()
            case (.stop, .turns(let turns)), (.resume, .turns(let turns)):
                guard turns.count == 1, let result = turns.first, item.matches(result) else { throw Failure.unknown }
            default: throw Failure.unknown
            }
            pages[host.id] = nil
            return delivery
        } catch BridgeFailure.remote(let reason) {
            if reason == "malformed request" { throw Failure.newer }
            throw Failure.changed
        } catch { throw Failure.unknown }
    }
}

/// Read one bounded set of consultation summaries per active connection
/// and revision, including tabs opened elsewhere. A shell needs no read.
struct ConversationUpdates: View {
    let fleet: Fleet
    @Environment(\.scenePhase) private var phase

    var body: some View {
        if phase == .active && !fleet.locked && !fleet.suspended {
            ForEach(fleet.computers) { host in
                if host.canInteract && host.layout.inboxRevision != 0
                    && host.facts.values.contains(where: \.conversation)
                {
                    Color.clear.task(id: InboxObservation(host)) {
                        await fleet.mailbox.refresh(host, in: fleet)
                    }
                }
            }
        }
    }
}
