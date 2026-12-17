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
    /// Why an answer did not go, by the card that still waits for one.
    var refused: [String: String] = [:]
    /// What is being written in the composer.
    var draft = ""
    /// Messages written here that the chat hasn't taken yet.
    var outbox: [ChatOutbox.Entry] = []
    /// Why the last message wasn't taken, in the chat's words.
    var problemWithSend: String?
    /// What this phone kept from before the app closed was sent again.
    @ObservationIgnored var resumed = false
    /// The agent's name, as the chat's hello gives it: "Claude Code".
    var agentName: String { hello.map(\.name).flatMap { $0.isEmpty ? nil : $0 } ?? String(localized: "The agent") }
    /// The Terminal holds no conversation to show any more: a followed one
    /// ended, or its Terminal shows none.
    private(set) var gone = false
    /// Whether the computer still names the conversation that is followed
    /// here; none for a chat of its own.
    @ObservationIgnored var followed: () -> Bool? = { nil }
    /// The computer said that there is none, and is asked once more: what
    /// shows it may only be starting.
    @ObservationIgnored private var denied = false
    /// Shows the Terminal in place of a followed conversation: what the feed
    /// can't show is answered there.
    @ObservationIgnored var showTerminal: () -> Void = {}

    /// The pictures of the conversation, as far as they are on this phone.
    @ObservationIgnored let shelf: ChatShelf
    /// The one that was pressed, until it is shown.
    var looking: ChatPicture?

    @ObservationIgnored private var openSteps = false
    @ObservationIgnored let session: ChatSession
    @ObservationIgnored private weak var bridge: Bridge?
    @ObservationIgnored private var retry: Task<Void, Never>?
    private(set) var paging = false

    init(terminal: TerminalID) {
        self.terminal = terminal
        #if DEBUG
            // Pictures: -MoonshipTestOpenSteps opens every step as it comes.
            openSteps = ProcessInfo.processInfo.arguments.contains("-MoonshipTestOpenSteps")
        #endif
        let session = ChatSession(terminal: terminal, app: "iphone " + Diagnostics.version, by: UIDevice.current.name)
        self.session = session
        shelf = ChatShelf { picture, from in
            let answer = try await session.request(["do": "picture", "id": picture.item, "n": picture.n, "from": from])
            guard let data = answer["data"]?.string.flatMap({ Data(base64Encoded: $0) }) else {
                throw ChatFailure.malformed
            }
            return (data, answer["bytes"]?.int ?? 0, answer["type"]?.string ?? "")
        }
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
            gone = false
            denied = false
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
            sync()
        }
    }

    /// An answer did not count: a card that still stands says why, one
    /// answered meanwhile says by whom.
    func refuse(_ id: String, _ words: String) {
        if session.items.first(where: { $0.id == id })?.state == "open" { refused[id] = words } else { said[id] = words }
    }

    /// Shows a picture large.
    func look(at picture: ChatPicture) { looking = picture }

    private func sync() {
        // The ids of another conversation may be those of this one.
        if let hello, session.hello?.chat != hello.chat { shelf.clear() }
        if openSteps { opened.formUnion(session.items.filter { $0.kind == "step" }.map(\.id)) }
        items = session.items
        state = session.state
        hello = session.hello
        ready = session.ready
        more = session.more
        if ready { denied = false }
    }

    private func lost(_ error: Error) {
        sync()
        let none = error as? ChatFailure == ChatFailure.none
        // A chat of its own comes back, as after an update. One that was
        // followed is over.
        if let named = followed(), !named || none && denied {
            problem = ChatFailure.none.localizedDescription
            gone = true
            return
        }
        denied = none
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
        /// A turn's head: "Worked for 1 m 12 s ›", open or folded, with the
        /// pictures folded away.
        case turn(ChatItem, open: Bool, pictures: [ChatPicture])
        case text(ChatItem)
        case thought(ChatItem)
        /// Steps in a row: those folded into one line, "Read 3 files, ran 2
        /// commands ›", then the ones shown. What is inside one, a
        /// sub-agent's work, comes after it and names it as `in`.
        case steps(id: String, folded: [ChatItem], shown: [ChatItem])
        case note(ChatItem)
        case ask(ChatItem)
        /// Under a finished turn: "4 files +42 −7", and the button that
        /// copies its last words.
        case foot(ChatItem, words: ChatItem?)

        var id: String {
            switch self {
            case .user(let item), .text(let item), .thought(let item), .note(let item), .ask(let item):
                item.id
            case .turn(let item, _, _): "turn-" + item.id
            case .steps(let id, _, _): "steps-" + id
            case .foot(let item, _): "foot-" + item.id
            }
        }
    }

    /// The feed in rows: a finished turn folds to its head, its last words
    /// and what it left running in the background; a running one shows what
    /// comes, with steps beyond the last three of a row folded. Messages
    /// waiting in the queue stand above the composer, not here.
    var rows: [Row] { Self.rows(items, state: state, opened: opened) }

    /// What a feed shows of what it holds: while older items may come, a
    /// turn a page cut in two waits for its head. Shown, its rows would fold
    /// as the head came, under what is being read. All of it when nothing
    /// else is held: a turn longer than the pages held.
    static func whole(_ items: [ChatItem], more: Bool) -> ArraySlice<ChatItem> {
        guard more, let start = items.firstIndex(where: { $0.turn == nil && $0["in"] == nil }) else {
            return items[...]
        }
        return items[start...]
    }

    static func rows(_ all: [ChatItem], state: ChatState?, opened: Set<String>) -> [Row] {
        var rows = [Row]()
        // What is inside a step, by that step, apart from the rest.
        var inside = [String: [ChatItem]]()
        var items = [ChatItem]()
        items.reserveCapacity(all.count)
        for item in all {
            if let step = item["in"]?.string { inside[step, default: []].append(item) } else { items.append(item) }
        }
        let turns = Dictionary(items.filter { $0.kind == "turn" }.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        // Of each turn its last words, what it left running, and whether it
        // did anything but answer.
        var lastWords = [String: String]()
        var pictures = [String: [ChatPicture]]()
        for item in all where item.kind == "step" {
            guard let turn = item.turn, item["pictures"] != nil else { continue }
            pictures[turn, default: []] += ChatPicture.of(item)
        }
        var running = [String: [ChatItem]]()
        var worked = Set<String>()
        for item in items {
            guard let turn = item.turn else { continue }
            if item.kind == "text" { lastWords[turn] = item.id }
            if item.kind == "step" && item.state == "doing" { running[turn, default: []].append(item) }
            if item.kind != "text" && item.kind != "user" && !quick(item) && !ChatAsk.decided(item) { worked.insert(turn) }
        }
        /// A step and, under it, a sub-agent's work in it: all of it once
        /// opened, the last step while it goes on.
        func lines(_ step: ChatItem) -> [ChatItem] {
            let work = inside[step.id] ?? []
            if opened.contains(step.id) { return [step] + work.flatMap(lines) }
            guard step.state == "doing", let last = work.last(where: { $0.kind == "step" }) else { return [step] }
            return [step] + lines(last)
        }
        /// What stays under a finished turn's last words.
        func foot(_ turn: ChatItem, words: ChatItem? = nil) {
            let files = (turn["files"]?.int ?? 0) > 0
            var words = words
            if !opened.contains(turn.id), let left = running[turn.id] {
                rows.append(.steps(id: left[0].id, folded: [], shown: left.flatMap(lines)))
                // Alone under a step, the button would be that step's.
                if !files { words = nil }
            }
            if files || words != nil { rows.append(.foot(turn, words: words)) }
        }
        var steps = [ChatItem]()
        // A step whose approval is still open isn't drawn as running: the card is it.
        let asking = Set(items.filter { $0.kind == "ask" && $0.state == "open" }.compactMap { $0["step"]?.string })
        func flushSteps(open: Bool) {
            guard !steps.isEmpty else { return }
            defer { steps = [] }
            let id = steps[0].id
            if !open && steps.count > 3 && !opened.contains("fold-" + id) {
                rows.append(.steps(id: id, folded: Array(steps.dropLast(3)), shown: steps.suffix(3).flatMap(lines)))
            } else {
                rows.append(.steps(id: id, folded: [], shown: steps.flatMap(lines)))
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
                // One that did nothing but answer has no head.
                if item["end"]?.string != "done" || worked.contains(item.id) || opened.contains(item.id) {
                    let open = item["end"] == nil || opened.contains(item.id)
                    rows.append(.turn(item, open: open, pictures: open ? [] : pictures[item.id] ?? []))
                }
                if item["end"]?.string != nil, lastWords[item.id] == nil, !opened.contains(item.id) { foot(item) }
            case _ where folded:
                // Folded: only what the person decided, the turn's last words, its failure and its files.
                if ChatAsk.decided(item) { rows.append(.ask(item)) }
                if item.kind == "text", lastWords[turn?.id ?? ""] == item.id { rows.append(.text(item)) }
                if item.kind == "note", turn?["end"]?.string == "failed" { rows.append(.note(item)) }
            case "text": rows.append(.text(item))
            case "thought":
                // While a turn runs, a finished thought under five seconds is no line of its own.
                if !(quick(item) && turn != nil && !finished) { rows.append(.thought(item)) }
            case "step":
                if !(item.state == "doing" && asking.contains(item.id)) { steps.append(item) }
            case "plan": break
            case "note": rows.append(.note(item))
            case "ask": rows.append(.ask(item))
            default:
                if item["title"]?.string != nil { rows.append(.note(item)) }
            }
            if let turn, finished, item.id == lastWords[turn.id] {
                flushSteps(open: false)
                foot(turn, words: item)
            }
        }
        flushSteps(open: state?.phase == "working")
        return rows
    }

    /// A finished thought of under five seconds: no work of its own.
    private static func quick(_ item: ChatItem) -> Bool {
        item.kind == "thought" && !item.open && (item["ms"]?.int ?? 0) < 5000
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

    /// Whether its turn goes on through a change of form: its agent's own
    /// program joins the conversation where it is, as Codex's does.
    var keepsItsTurn: Bool { state?.can.contains("terminal") == true }

    /// Goes on as the agent's own program in the Terminal ("terminal") or
    /// back as a chat. A turn that runs is stopped first, as on the desktop,
    /// unless it goes on through it.
    func continueAs(_ form: String) {
        Task {
            do {
                if form == "terminal" && busy && !keepsItsTurn {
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

    /// Whether the chat it holds goes on through a change of form, a turn
    /// and all.
    var chatFeedKeepsItsTurn: Bool { chatID != nil && chatFeed().keepsItsTurn }
}
