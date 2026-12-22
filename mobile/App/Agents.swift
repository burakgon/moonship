import AVFAudio
import MoonshipBridge
import NaturalLanguage
import SwiftUI

struct ModelChoice: Equatable, Identifiable {
    let id, title, standard: String
    let efforts: [String]

    static func parse(_ data: String) -> [Self] {
        var ids = Set<String>()
        return data.split(separator: "\n").compactMap { row in
            let fields = row.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            guard fields.count == 4, !fields[0].isEmpty, ids.insert(fields[0]).inserted else { return nil }
            return Self(
                id: fields[0], title: fields[1], standard: fields[2],
                efforts: fields[3].split(separator: ",").map(String.init))
        }
    }

    func setting(provider: String, level: String) -> String {
        guard efforts.contains(level) else { return id }
        return provider == "agy" ? id + "-" + level + "@" + level : id + "@" + level
    }
}

extension Turn {
    var pending: Bool { state == .running || state == .queued || state == .stopping }
    var label: LocalizedStringKey {
        switch state {
        case .running: "Working"
        case .answered: "Answered"
        case .failed: "Failed"
        case .cancelled: "Stopped"
        case .queued: "Queued"
        case .needsInput: "Needs a reply"
        case .paused: "Paused"
        case .clarified: "Clarified"
        case .stopping: "Stopping"
        }
    }
}

/// Keep the idempotency key for the same unsent request, even if the
/// confirmation was lost while switching networks. Never retry on a timer.
@MainActor @Observable
final class AgentDraft {
    struct Message: Equatable, Codable, Sendable {
        let parent: TerminalID
        let program, model, body: String
        let edits: Bool
        let reply: String?
        // Optional so drafts encrypted by earlier versions still decode.
        var separate: Bool?
        var following: String?
    }
    struct Attempt: Codable, Sendable, Equatable {
        let message: Message
        let key: String
    }
    @ObservationIgnored weak var owner: Terminal?
    var text = "" { didSet { owner?.scheduleDraft(.agent) } }
    var files = [AttachmentReference]() { didSet { owner?.scheduleDraft(.agent) } }
    var body: String {
        ([text] + files.map(\.quoted)).filter { !$0.isEmpty }.joined(separator: "\n")
    }

    var fileQuery: String? {
        let start = text.lastIndex(where: \.isWhitespace).map { text.index(after: $0) } ?? text.startIndex
        let token = text[start...]
        guard token.first == "@", !token.dropFirst().contains("@") else { return nil }
        return String(token.dropFirst())
    }

    func mention(_ file: AttachmentReference, replacing query: String) {
        guard let current = fileQuery, current.utf8.elementsEqual(query.utf8) else { return }
        if let index = files.firstIndex(where: { $0.id == file.id }) {
            files[index] = file
        } else {
            files.append(file)
        }
        text.removeLast(query.count + 1)
    }

    func appendScreen(_ output: String) {
        guard !output.isEmpty else { return }
        if !text.isEmpty && !text.hasSuffix("\n") { text += "\n" }
        text += output + "\n"
    }

    var editing = false
    var separate = false
    var provider = ""
    var model = ""
    var effort = ""
    var target: TerminalID?
    var initialized = false
    struct Returned {
        let question: String
        let task: Bool
    }
    var recalled = [TerminalID: Returned]()

    func restore(_ id: TerminalID, answering: Bool) -> Bool {
        guard !answering, target == id, body.isEmpty, let item = recalled.removeValue(forKey: id) else { return false }
        text = item.question
        editing = item.task
        last = nil
        return true
    }
    var sending = false
    private(set) var last: Attempt?
    // Following a turn and answering a clarification on the very same
    // turn have different permissions. Preserve both identity and intent.
    private struct Recipient: Equatable {
        let terminal: TerminalID?
        let program: String
        let question: String?
        let following: String?
    }
    private var destination: Recipient?
    private func recipient(_ receipt: String?, following: String? = nil) -> Recipient {
        Recipient(terminal: target, program: target == nil ? provider : "", question: receipt, following: following)
    }
    func bindQuestion(_ receipt: String?, following: String? = nil) {
        if body.isEmpty {
            destination = nil
        } else if destination == nil {
            destination = recipient(receipt, following: following)
        }
    }
    func hasMoved(from receipt: String?, following: String? = nil) -> Bool {
        guard !body.isEmpty, let destination else { return false }
        return destination != recipient(receipt, following: following)
    }
    func moveHere(_ receipt: String?, following: String? = nil) {
        destination = recipient(receipt, following: following)
        editing = false
        last = nil
    }

    func review(_ draft: SavedDraft) {
        // The editor opens in Ask even when the previous request allowed edits.
        // The user must choose the destination and grant Task again.
        editing = false
        last = draft.attempt?.message.body.utf8.elementsEqual(draft.text.utf8) == true ? draft.attempt : nil
        if let message = last?.message {
            let prior = message.program.hasPrefix("@") ? TerminalID(message.program.dropFirst()) : nil
            destination = Recipient(
                terminal: prior, program: prior == nil ? message.program : "", question: message.reply,
                following: message.following)
        } else {
            destination = nil
        }
        separate = last?.message.separate == true
        files = []
        text = draft.text
    }

    func request(for message: Message, human: Bool = false) -> Request {
        let same = last?.message == message && last?.message.body.utf8.elementsEqual(message.body.utf8) == true
        let key = same ? last?.key ?? UUID().uuidString : UUID().uuidString
        last = Attempt(message: message, key: key)
        owner?.scheduleDraft(.agent, immediate: true)
        if let reply = message.reply {
            if human { return .humanReply(message.parent, reply, message.body, key) }
            return .reply(message.parent, reply, message.body, key)
        }
        if let receipt = message.following {
            return .continueConversation(
                parent: message.parent, receipt: receipt, task: message.edits, text: message.body, key: key)
        }
        if message.separate == true {
            return .askTab(
                parent: message.parent, agent: message.program, model: message.model, task: message.edits,
                text: message.body, key: key)
        }
        return .ask(
            parent: message.parent, agent: message.program, model: message.model,
            task: message.edits, text: message.body, key: key)
    }

    func sent() {
        text = ""
        files = []
        editing = false
        separate = false
        destination = nil
        last = nil
    }
}

/// A tab where agents talk (`moonship ask`). It reads like a conversation
/// and takes an answer or a follow-up. Nothing is sent twice by itself.
struct ConversationTab: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @Environment(\.theme) private var theme
    @State private var history: [Turn] = []
    @State private var parent: TerminalID?
    @State private var revision = UUID()
    @State private var loading = false
    @State private var issue: String?
    @State private var webLink: WebInvitation?
    @FocusState private var composing: Bool

    private var draft: AgentDraft { terminal.agent }
    private var receipt: String? { host.profile.receipts[terminal.id] }
    private var waiting: Turn? { history.last { $0.state == .needsInput } }
    private var following: String? { waiting == nil ? history.last?.id : nil }
    private var ready: Bool {
        guard let parent, !loading, host.canInteract, !history.isEmpty, receipt == history.last?.id else {
            return false
        }
        return history.allSatisfy { $0.terminal == terminal.id && $0.parent == parent }
    }
    private var canSend: Bool {
        ready && !draft.sending && host.terminals[terminal.id] === terminal
            && !draft.body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            && draft.body.utf8.count <= 16384 && !moved
    }
    /// The words were begun before what the agent asked or said last. They
    /// go to it only once the person says so.
    private var moved: Bool { ready && draft.hasMoved(from: waiting?.id, following: following) }
    private func bind() {
        if ready || draft.body.isEmpty { draft.bindQuestion(waiting?.id, following: following) }
    }

    private struct Change: Equatable {
        let receipt: String?
        let status: String?
        let marks: UInt64?
        let revision: UInt64
        let connection: UUID
    }

    var body: some View {
        VStack(spacing: 0) {
            ScrollViewReader { scroll in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 18) {
                        ForEach(history) { turn in message(turn).id(turn.id) }
                        if history.isEmpty {
                            Group {
                                if loading {
                                    ProgressView()
                                } else {
                                    Button("Refresh", systemImage: "arrow.clockwise") { revision = UUID() }
                                }
                            }.frame(maxWidth: .infinity, minHeight: 200)
                        }
                        Color.clear.frame(height: 1).id("end")
                    }.padding(16)
                }
                .scrollDismissesKeyboard(.interactively)
                .defaultScrollAnchor(.bottom)
                .onChange(of: history.last?.id) { scroll.scrollTo("end", anchor: .bottom) }
                .refreshable { revision = UUID() }
            }
            reply
        }
        .background(theme.sheet)
        .webDestinations($webLink)
        .task(id: revision) { await load() }
        .onChange(of: change) { if !draft.sending, phase == .active { revision = UUID() } }
        .onChange(of: draft.body) { bind() }
        .onChange(of: ready) { bind() }
        .recoversDraft(.agent, of: terminal)
        .alert("Moonship", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
    }

    private var change: Change {
        let facts = host.facts[terminal.id]
        return Change(
            receipt: receipt, status: facts?.attentionStatus, marks: facts?.marks,
            revision: host.layout.inboxRevision, connection: host.connectionID)
    }

    private func message(_ turn: Turn) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Spacer(minLength: 40)
                Text(verbatim: turn.question).textSelection(.enabled)
                    .padding(.horizontal, 14).padding(.vertical, 10)
                    .background(theme.tint.opacity(0.14), in: .rect(cornerRadius: 18))
            }
            HStack(spacing: 7) {
                if turn.pending {
                    ProgressView().controlSize(.small)
                } else {
                    Image(systemName: turn.state == .needsInput ? "questionmark.circle.fill" : "sparkle")
                        .foregroundStyle(turn.state == .needsInput ? StatusInk.waiting.color : theme.muted)
                }
                Text(verbatim: turn.agent).fontWeight(.semibold)
                Text(turn.label).foregroundStyle(theme.muted)
            }.font(.subheadline)
            if !turn.answer.isEmpty {
                AgentAnswer(text: turn.answer) { webLink = WebInvitation($0, host: host, terminal: terminal) }
                    .contextMenu {
                        Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = turn.answer }
                        ShareLink(item: turn.answer)
                    }
            }
        }
    }

    private var reply: some View {
        VStack(spacing: Measure.gap) {
            if moved {
                NetLine(
                    .needsYou, text: waiting == nil ? Text("Answered while you wrote") : Text("Asked while you wrote"),
                    textID: "conversation-moved", actionTitle: Text("Use My Words"), actionID: "conversation-use"
                ) {
                    draft.moveHere(waiting?.id, following: following)
                }
            }
            field
        }
        .padding(.horizontal, 12).padding(.vertical, 8)
    }

    private var field: some View {
        HStack(alignment: .bottom, spacing: 8) {
            TextField(
                waiting != nil ? "Answer" : "Reply", text: Binding(get: { draft.text }, set: { draft.text = $0 }),
                axis: .vertical
            )
            .focused($composing).lineLimit(1...6).padding(.horizontal, 14).padding(.vertical, 11)
            .background(.primary.opacity(0.07), in: .rect(cornerRadius: 22))
            .accessibilityIdentifier("conversation-reply")
            Button(action: send) {
                Group {
                    if draft.sending {
                        ProgressView().controlSize(.small)
                    } else {
                        Image(systemName: "arrow.up").font(.headline.weight(.bold)).foregroundStyle(theme.sheet)
                    }
                }.frame(width: 40, height: 40).background(theme.tint.opacity(canSend ? 1 : 0.35), in: .circle)
                    .frame(width: 44, height: 44).contentShape(.rect)
            }
            .buttonStyle(.plain).disabled(!canSend)
            .keyboardShortcut(.return, modifiers: .command)
            .accessibilityLabel("Send").accessibilityIdentifier("conversation-send")
        }
    }

    private func load() async {
        draft.target = terminal.id
        guard phase == .active, host.canInteract else { return }
        let token = revision
        func current() -> Bool { !Task.isCancelled && token == revision }
        loading = true
        defer { if token == revision { loading = false } }
        do {
            if host.layout.inboxRevision != 0, case .turns(let turns) = try await host.request(.agentOverview) {
                guard current() else { return }
                parent = turns.first { $0.terminal == terminal.id }?.parent ?? host.layout.parents[terminal.id]
            } else {
                parent = host.layout.parents[terminal.id]
            }
            guard let receipt, case .turns(let turns) = try await host.request(.history(receipt)), current() else {
                return
            }
            history = turns.filter { $0.terminal == terminal.id }
        } catch {
            if current() { issue = error.localizedDescription }
        }
    }

    private func send() {
        guard canSend, let parent else { return }
        composing = false
        let answering = waiting
        let previous = following
        let body = draft.body
        let edits = answering?.task ?? false
        let request = draft.request(
            for: .init(
                parent: parent, program: "@\(terminal.id)", model: "", body: body, edits: edits,
                reply: answering?.id, separate: nil, following: previous),
            human: host.layout.inboxRevision != 0)
        draft.sending = true
        Task {
            defer { draft.sending = false }
            do {
                guard case .turns(let turns) = try await host.request(request), let turn = turns.first,
                    turn.terminal == terminal.id, turn.question.utf8.elementsEqual(body.utf8)
                else { throw BridgeFailure.malformed }
                if draft.body.utf8.elementsEqual(body.utf8) { draft.sent() }
                if let answering { history.removeAll { $0.id == answering.id } }
                if !history.contains(where: { $0.id == turn.id }) { history.append(turn) }
                revision = UUID()
            } catch BridgeFailure.remote("the conversation has changed") {
                issue = String(localized: "The conversation changed. Review the latest message before sending.")
                revision = UUID()
            } catch {
                issue = error.localizedDescription
                revision = UUID()
            }
        }
    }
}
