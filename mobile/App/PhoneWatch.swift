import CryptoKit
import MoonshipBridge
import SwiftUI
import WatchConnectivity

/// WCSession provides a callback on its serial delegate queue. Hand it
/// once to the main actor that owns the active computer and its UI state.
private final class WatchResponse: @unchecked Sendable {
    let send: (Data) -> Void
    init(_ send: @escaping (Data) -> Void) { self.send = send }
}

@MainActor
final class PhoneWatch: NSObject, WCSessionDelegate {
    static let shared = PhoneWatch()
    static var supported: Bool { WCSession.isSupported() }
    private let inbox = WatchInbox()

    // WatchConnectivity can start coordinated reads even without a request
    // from the watch. Keep it dormant until the user opts in and opens the app.
    private var activating = false
    func activateIfEnabled() {
        guard Preferences.shared.watch, Self.supported, !activating else { return }
        let session = WCSession.default
        guard session.activationState == .notActivated else { return }
        activating = true
        session.delegate = self
        session.activate()
    }

    nonisolated func session(
        _ session: WCSession, activationDidCompleteWith activationState: WCSessionActivationState, error: Error?
    ) {
        Task { @MainActor in self.activating = false }
    }
    nonisolated func sessionDidBecomeInactive(_ session: WCSession) {}
    nonisolated func sessionDidDeactivate(_ session: WCSession) {
        Task { @MainActor in
            self.activating = false
            if UIApplication.shared.applicationState == .active { self.activateIfEnabled() }
        }
    }

    nonisolated func session(
        _ session: WCSession, didReceiveMessageData messageData: Data, replyHandler: @escaping (Data) -> Void
    ) {
        let response = WatchResponse(replyHandler)
        Task { @MainActor in
            guard let call = try? WatchWire.decode(WatchMessage.self, from: messageData), call.valid else {
                response.send(Data())
                return
            }
            let reply = await self.inbox.handle(call) {
                guard Preferences.shared.watch, UIApplication.shared.isProtectedDataAvailable,
                    UIApplication.shared.applicationState == .active,
                    WCSession.default.activationState == .activated,
                    WCSession.default.isWatchAppInstalled
                else { return nil }
                return ProfileWindows.shared.foreground
            }
            response.send((try? WatchWire.encode(reply)) ?? Data())
        }
    }
}

@MainActor
final class WatchInbox {
    typealias RequestHandler = @MainActor (Computer, Request) async throws -> Reply
    private let perform: RequestHandler
    init(perform: @escaping RequestHandler = { host, request in try await host.request(request) }) {
        self.perform = perform
    }
    private var sending = Set<String>()
    private struct Item {
        let activity: WristActivity
        let host: Computer
        let facts: Facts
    }

    private func items(_ fleet: Fleet) -> [Item] {
        var result = [Item]()
        for host in fleet.computers where host.canInteract && host.profile.mode == .moonship {
            for id in host.layout.ordered {
                guard let facts = host.facts[id], facts.exitStatus == nil,
                    let token = Destination.token(profile: host.profile, id: id)
                else { continue }
                let phase: WristActivity.Phase
                switch facts.attentionStatus {
                case "blocked": phase = .waiting
                case "working": phase = .working
                case "done": phase = .done
                case "error": phase = .failed
                default:
                    if !facts.conversation { continue }
                    phase = .idle
                }
                // A PTY title can contain a path or a command. Only show
                // explicit names, protocol-reported agent names or numbers.
                let label = [facts.name, facts.app].first { !$0.isEmpty } ?? "#\(id)"
                let row = WristActivity(
                    id: token, host: WatchWire.clipped(host.profile.name, bytes: 96),
                    label: WatchWire.clipped(label, bytes: 96), phase: phase)
                result.append(.init(activity: row, host: host, facts: facts))
            }
        }
        return result.sorted { $0.activity.phase.priority < $1.activity.phase.priority }
    }

    private func detail(_ turn: Turn, target: String, paused: Bool) -> WristDetail {
        let answer = turn.answer
        let clipped = WatchWire.clipped(answer, bytes: 24 * 1024)
        let mode: WristDetail.Action
        if paused || clipped != answer || turn.shortened {
            mode = .readOnly
        } else if turn.state == .needsInput {
            mode = turn.task ? .clarifyTask : .clarify
        } else if turn.state == .answered {
            mode = .ask
        } else {
            mode = .readOnly
        }
        let phase: WristActivity.Phase
        switch turn.state {
        case .needsInput, .paused: phase = .waiting
        case .answered, .clarified: phase = .done
        case .failed: phase = .failed
        case .cancelled: phase = .idle
        default: phase = .working
        }
        let digest = [target, turn.id, String(turn.state.rawValue), mode.rawValue, answer].joined(separator: "\u{0}")
        return WristDetail(
            target: target, revision: Data(SHA256.hash(data: Data(digest.utf8))).base64EncodedString(),
            message: clipped, phase: phase, shortened: clipped != answer || turn.shortened, action: mode)
    }

    func handle(_ call: WatchMessage, active: () -> Fleet?) async -> WatchResult {
        guard call.valid else { return .status(.unavailable) }
        guard Preferences.shared.watch else { return .status(.off) }
        guard let fleet = active(), !fleet.locked, !fleet.suspended, !fleet.finished, fleet.started else {
            return .status(.phone)
        }
        guard fleet.computers.contains(where: { $0.canInteract && $0.profile.mode == .moonship }) else {
            return .status(.offline)
        }
        let listing = items(fleet)
        if call.action == .list {
            return WatchResult(status: .ok, rows: listing.prefix(64).map(\.activity), more: listing.count > 64)
        }
        guard let token = call.target, let item = listing.first(where: { $0.activity.id == token }) else {
            return .status(.changed)
        }
        let host = item.host
        let id = item.facts.id
        let connection = host.connectionID
        // Only a Moonship Helper can receive a reply. A status reported by
        // a shell is not a request for keyboard input or permission.
        guard item.facts.conversation else { return .status(.unavailable) }
        let attached = host.layout.parents[id]
        let modern = host.layout.inboxRevision != 0
        let device = InboxDevice(host)
        guard attached != nil || modern else { return .status(.unavailable) }
        func matches() -> Bool {
            Preferences.shared.watch && active() === fleet && !fleet.locked && !fleet.suspended && !fleet.finished
                && fleet.computers.contains(where: { $0 === host }) && host.connectionID == connection
                && host.canInteract && host.facts[id]?.conversation == true && host.facts[id]?.exitStatus == nil
                && host.layout.parents[id] == attached && InboxDevice(host) == device
                && Destination.token(profile: host.profile, id: id) == token
        }
        if call.action == .respond {
            guard sending.insert(token).inserted else { return .status(.busy) }
        }
        defer { if call.action == .respond { sending.remove(token) } }
        var attempted = false
        do {
            var receipt = host.profile.receipts[id]
            var opener = attached
            if modern && (opener == nil || receipt == nil) {
                guard case .turns(let turns) = try await perform(host, .agentOverview), matches(),
                    let latest = turns.first(where: { $0.terminal == id }), attached == nil || attached == latest.parent
                else { return .status(.changed) }
                opener = latest.parent
                receipt = latest.id
            }
            guard let parent = opener, let openerFacts = host.facts[parent], openerFacts.exitStatus == nil else {
                return .status(.unavailable)
            }
            if receipt == nil, case .turns(let inbox) = try await perform(host, .inbox(parent)) {
                receipt = inbox.last(where: { $0.terminal == id && $0.parent == parent })?.id
            }
            guard matches(), let receipt, case .turns(let history) = try await perform(host, .history(receipt)),
                matches(), !history.isEmpty, history.allSatisfy({ $0.terminal == id && $0.parent == parent }),
                let turn = history.last(where: { $0.state == .needsInput }) ?? history.last
            else { return .status(.unavailable) }
            let blocked = history.contains { $0.pending || $0.state == .paused }
            let preview = detail(turn, target: token, paused: blocked)
            if call.action == .read { return WatchResult(status: .ok, detail: preview) }
            guard preview.revision == call.revision, preview.action != .readOnly,
                let key = call.key, let body = call.body, matches(), let latest = host.facts[parent],
                latest.exitStatus == nil
            else { return .status(.changed) }
            let request: Request =
                preview.action == .ask
                ? .continueConversation(
                    parent: parent, receipt: turn.id, task: false, text: body, key: key.uuidString)
                : modern
                    ? .humanReply(parent, turn.id, body, key.uuidString) : .reply(parent, turn.id, body, key.uuidString)
            attempted = true
            guard case .turns(let response) = try await perform(host, request),
                response.count == 1, let updated = response.first, updated.terminal == id, updated.parent == parent,
                updated.agent == turn.agent, updated.model == turn.model, updated.depth == turn.depth,
                updated.task == (preview.action == .clarifyTask), updated.folder.utf8.elementsEqual(turn.folder.utf8),
                updated.key == key.uuidString, updated.question.utf8.elementsEqual(body.utf8),
                !updated.id.isEmpty, updated.id != turn.id, updated.number > turn.number,
                updated.isUser || (!modern && preview.action != .ask), matches()
            else { return .status(.unknown) }
            host.profile.receipts[id] = updated.id
            host.changed?()
            return .status(.sent)
        } catch { return .status(attempted ? .unknown : .unavailable) }
    }
}
