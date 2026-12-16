import MoonshipBridge
import SwiftUI

/// One chat as the app shows it: the session on the computer's Bridge, kept
/// connected while the tab exists, and its items laid out in rows.
@MainActor @Observable
final class ChatFeed {
    let terminal: TerminalID
    private(set) var items: [ChatItem] = []
    private(set) var state: ChatState?
    private(set) var hello: ChatHello?
    private(set) var ready = false
    private(set) var more = true
    /// Why the chat can't be read now, in words.
    private(set) var problem: String?
    /// Turns a person opened, and folded rows of steps they opened.
    var opened = Set<String>()
    /// Answers this device gave that came second: "MacBook answered it already."
    var said: [String: String] = [:]
    /// What is being written in the composer.
    var draft = ""
    /// Messages written here that the chat hasn't taken yet.
    var outbox: [ChatOutbox.Entry] = []
    /// Why the last message wasn't taken, in the chat's words.
    var problemWithSend: String?
    /// What this phone kept from before the app closed was sent again.
    @ObservationIgnored var resumed = false

    @ObservationIgnored private var openSteps = false
    @ObservationIgnored let session: ChatSession
    @ObservationIgnored private weak var bridge: Bridge?
    @ObservationIgnored private var retry: Task<Void, Never>?
    private(set) var paging = false
    /// Older items were just put above: the next growth of the content is theirs.
    @ObservationIgnored var prepended = false

    init(terminal: TerminalID) {
        self.terminal = terminal
        #if DEBUG
            // Pictures: -MoonshipTestOpenSteps opens every step as it comes.
            openSteps = ProcessInfo.processInfo.arguments.contains("-MoonshipTestOpenSteps")
        #endif
        session = ChatSession(terminal: terminal, app: "iphone " + Diagnostics.version, by: UIDevice.current.name)
        session.onChange = { [weak self] in self?.sync() }
        session.onFailure = { [weak self] error in self?.lost(error) }
    }

    /// Follows the computer's Bridge: a new one after a reconnection opens
    /// the chat again, with what was held.
    func attach(_ bridge: Bridge?) {
        guard bridge !== self.bridge else { return }
        self.bridge = bridge
        retry?.cancel()
        guard let bridge else {
            session.disconnect()
            return
        }
        do {
            try session.connect(bridge)
            problem = nil
        } catch { lost(error) }
    }

    func detach() {
        retry?.cancel()
        session.disconnect()
        bridge = nil
    }

    /// Older items, once, while some may exist.
    func loadOlder() {
        guard more, !paging, ready else { return }
        paging = true
        Task {
            defer { paging = false }
            try? await session.older()
            prepended = true
            sync()
        }
    }

    private func sync() {
        if openSteps { opened.formUnion(session.items.filter { $0.kind == "step" }.map(\.id)) }
        items = session.items
        state = session.state
        hello = session.hello
        ready = session.ready
        more = session.more
    }

    private func lost(_ error: Error) {
        sync()
        if let failure = error as? ChatFailure, case .none = failure {
            problem = failure.localizedDescription
            return
        }
        problem = nil
        // The stream ended under a live Bridge: open it again after a moment.
        retry?.cancel()
        retry = Task { [weak self] in
            try? await Task.sleep(for: .seconds(1))
            guard !Task.isCancelled, let self, let bridge = self.bridge else { return }
            try? self.session.connect(bridge)
        }
    }

    // MARK: Rows

    /// What the feed draws, in order.
    enum Row: Identifiable {
        case user(ChatItem)
        /// A turn's head: "Worked for 1 m 12 s ›", open or folded.
        case turn(ChatItem, open: Bool)
        case text(ChatItem)
        case thought(ChatItem)
        /// Steps in a row: those folded into one line, "Read 3 files, ran 2
        /// commands ›", then the ones shown.
        case steps(id: String, folded: [ChatItem], shown: [ChatItem])
        case note(ChatItem)
        case ask(ChatItem)
        /// "4 files +42 −7" under a finished turn.
        case files(ChatItem)

        var id: String {
            switch self {
            case .user(let item), .text(let item), .thought(let item), .note(let item), .ask(let item):
                item.id
            case .turn(let item, _): "turn-" + item.id
            case .steps(let id, _, _): "steps-" + id
            case .files(let item): "files-" + item.id
            }
        }
    }

    /// The feed in rows: a finished turn folds to its head and its last
    /// words; a running one shows what comes, with steps beyond the last
    /// three of a row folded. Messages waiting in the queue stand above the
    /// composer, not here.
    var rows: [Row] { Self.rows(items, state: state, opened: opened) }

    static func rows(_ items: [ChatItem], state: ChatState?, opened: Set<String>) -> [Row] {
        var rows = [Row]()
        let turns = Dictionary(items.filter { $0.kind == "turn" }.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        var lastWords = [String: String]()
        for item in items where item.kind == "text" {
            if let turn = item.turn { lastWords[turn] = item.id }
        }
        var steps = [ChatItem]()
        // A step whose approval is still open isn't drawn as running: the card is it.
        let asking = Set(items.filter { $0.kind == "ask" && $0.state == "open" }.compactMap { $0["step"]?.string })
        func flushSteps(open: Bool) {
            guard !steps.isEmpty else { return }
            defer { steps = [] }
            let id = steps[0].id
            if !open && steps.count > 3 && !opened.contains("fold-" + id) {
                rows.append(.steps(id: id, folded: Array(steps.dropLast(3)), shown: Array(steps.suffix(3))))
            } else {
                rows.append(.steps(id: id, folded: [], shown: steps))
            }
        }
        for item in items {
            if item.kind == "user", item.state == "waiting" { continue }
            let turn = item.turn.flatMap { turns[$0] }
            let finished = turn?["end"]?.string != nil
            let folded = finished && !opened.contains(turn?.id ?? "")
            if item.kind != "step" { flushSteps(open: false) }
            switch item.kind {
            case "user": rows.append(.user(item))
            case "turn":
                rows.append(.turn(item, open: item["end"] == nil || opened.contains(item.id)))
            case _ where folded:
                // Folded: only the turn's last words, its failure and its files.
                if item.kind == "text", lastWords[turn?.id ?? ""] == item.id { rows.append(.text(item)) }
                if item.kind == "note", turn?["end"]?.string == "failed" { rows.append(.note(item)) }
            case "text": rows.append(.text(item))
            case "thought":
                // While a turn runs, a finished thought under five seconds is no line of its own.
                let quick = !item.open && (item["ms"]?.int ?? 0) < 5000
                if !(quick && turn != nil && !finished) { rows.append(.thought(item)) }
            case "step":
                if !(item.state == "doing" && asking.contains(item.id)) { steps.append(item) }
            case "plan": break
            case "note": rows.append(.note(item))
            case "ask": rows.append(.ask(item))
            default:
                if item["title"]?.string != nil { rows.append(.note(item)) }
            }
            if let turn, finished, item.id == lastWords[turn.id] ?? "", (turn["files"]?.int ?? 0) > 0 {
                rows.append(.files(turn))
            }
        }
        flushSteps(open: state?.phase == "working")
        return rows
    }

    /// The plan of the running turn, over the composer.
    var plan: ChatItem? {
        let running = Set(items.filter { $0.kind == "turn" && $0["end"] == nil }.map(\.id))
        return items.last { $0.kind == "plan" && running.contains($0.turn ?? "") }
    }

    /// Waiting messages, in the order they will go.
    var queued: [ChatItem] {
        let order = state?.queue ?? []
        return order.compactMap { id in items.first { $0.id == id } }
    }
}

extension ChatFeed {
    /// Busy with a turn, as the desktop counts it: a running turn, or a
    /// phase that ends in one.
    var busy: Bool {
        items.contains { $0.kind == "turn" && $0["end"] == nil }
            || ["working", "asking", "compacting", "stopping", "starting"].contains(state?.phase ?? "")
    }

    /// Goes on as the agent's own program in the Terminal ("terminal") or
    /// back as a chat. A turn that runs is stopped first, as on the desktop.
    func continueAs(_ form: String) {
        Task {
            do {
                if form == "terminal" && busy {
                    try await session.request(["do": "stop"])
                    for _ in 0..<100 where busy { try await Task.sleep(for: .milliseconds(100)) }
                }
                try await session.request(["do": "form", "form": form])
            } catch ChatFailure.refused(let words) {
                problemWithSend = words
            } catch {}
        }
    }
}

extension Terminal {
    /// The chat this Terminal's program holds, as the computer names it.
    var chatID: String? { host?.layout.chats[id] }

    /// The form of the chat it holds: "chat" covers the Terminal, "terminal"
    /// shows the agent's own program in it. Until the chat says, a chat.
    var chatForm: String? {
        guard chatID != nil else { return nil }
        return chatFeed().state?.form ?? "chat"
    }
}
