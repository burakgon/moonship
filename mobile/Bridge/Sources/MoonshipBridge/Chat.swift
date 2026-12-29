import Foundation

/// A JSON value as a chat's lines carry it. Unknown members stay readable.
public enum ChatValue: Sendable, Equatable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([ChatValue])
    case object([String: ChatValue])

    init(_ any: Any) {
        switch any {
        case let value as NSNumber where CFGetTypeID(value) == CFBooleanGetTypeID(): self = .bool(value.boolValue)
        case let value as NSNumber: self = .number(value.doubleValue)
        case var value as String:
            // Told in anything but English, one of the system's is read letter by letter, each time.
            value.makeContiguousUTF8()
            self = .string(value)
        case let value as [Any]: self = .array(value.map(ChatValue.init))
        case let value as [String: Any]: self = .object(value.mapValues(ChatValue.init))
        default: self = .null
        }
    }

    var any: Any {
        switch self {
        case .null: NSNull()
        case .bool(let value): value
        case .number(let value): value
        case .string(let value): value
        case .array(let value): value.map(\.any)
        case .object(let value): value.mapValues(\.any)
        }
    }

    public subscript(key: String) -> ChatValue? {
        if case .object(let object) = self { object[key] } else { nil }
    }
    public var string: String? { if case .string(let value) = self { value } else { nil } }
    public var number: Double? { if case .number(let value) = self { value } else { nil } }
    public var int: Int? { number.flatMap { $0.isFinite && $0 == $0.rounded() ? Int(exactly: $0) : nil } }
    public var bool: Bool? { if case .bool(let value) = self { value } else { nil } }
    public var array: [ChatValue]? { if case .array(let value) = self { value } else { nil } }
    public var object: [String: ChatValue]? { if case .object(let value) = self { value } else { nil } }
    public var strings: [String] { array?.compactMap(\.string) ?? [] }
}

/// Kept on this phone as the JSON it came as.
extension ChatValue: Codable {
    public init(from decoder: Decoder) throws {
        let one = try decoder.singleValueContainer()
        if one.decodeNil() {
            self = .null
        } else if let value = try? one.decode(Bool.self) {
            self = .bool(value)
        } else if let value = try? one.decode(Double.self) {
            self = .number(value)
        } else if let value = try? one.decode(String.self) {
            self = .string(value)
        } else if let value = try? one.decode([ChatValue].self) {
            self = .array(value)
        } else {
            self = .object(try one.decode([String: ChatValue].self))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var one = encoder.singleValueContainer()
        switch self {
        case .null: try one.encodeNil()
        case .bool(let value): try one.encode(value)
        case .number(let value): try one.encode(value)
        case .string(let value): try one.encode(value)
        case .array(let value): try one.encode(value)
        case .object(let value): try one.encode(value)
        }
    }
}

/// One item of a conversation: what was said, done or asked.
public struct ChatItem: Sendable, Equatable, Identifiable {
    public let id: String
    public var kind: String
    public var at: Double
    public var fields: [String: ChatValue]

    public init?(_ value: ChatValue) {
        guard let fields = value.object, let id = fields["id"]?.string, !id.isEmpty, let kind = fields["kind"]?.string
        else { return nil }
        self.id = id
        self.kind = kind
        self.at = fields["at"]?.number ?? 0
        // A member written as null is none: `"turn": null` is an item of no
        // turn (0.29), `"in": null` of no step.
        self.fields = fields.filter { $0.value != .null }
    }

    /// An item from its JSON object, as the program writes it.
    public init?(json: [String: Any]) { self.init(ChatValue(json)) }

    public subscript(key: String) -> ChatValue? { fields[key] }
    public var turn: String? { fields["turn"]?.string }
    public var text: String { fields["text"]?.string ?? "" }
    public var state: String? { fields["state"]?.string }
    /// Still streaming.
    public var open: Bool { fields["open"]?.bool ?? false }
    /// Not over: a question waits for its answer, a message for its turn, or a
    /// step goes on. What stands over the composer tells of these.
    public var unsettled: Bool {
        switch kind {
        case "ask": state == "open"
        case "user": state == "waiting"
        case "step": state == "doing"
        default: false
        }
    }

    /// Who sent a message the person did not write, as the computer names
    /// it (`chat::sender`): a scheduled task by its name, else its `by`;
    /// none for the person's, nor for words typed into the agent's own
    /// Terminal (`by` "Terminal").
    public var sender: String? {
        guard kind == "user" else { return nil }
        if let name = fields["task"]?["name"]?.string { return "Scheduled task “\(name)”" }
        let by = (fields["by"]?.string ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        return by.isEmpty || by == "Terminal" ? nil : by
    }

    /// Who changes it while it waits (0.50): nothing of the queue goes until they are done.
    public var changing: String? { fields["changing"]?["by"]?.string }
    /// The folder a message was written for, where the conversation works in another by now
    /// (0.50): it goes by its own Send alone.
    public var written: String? { kind == "user" ? fields["for"]?.string.flatMap { $0.isEmpty ? nil : $0 } : nil }
    /// Its files that are still on their way to the computer, and from which device (0.50):
    /// it does not go without them.
    public var awaits: [BeginOrder.Start.Awaited] {
        (fields["awaits"]?.array ?? []).compactMap { one in
            guard let name = one["name"]?.string, !name.isEmpty else { return nil }
            return BeginOrder.Start.Awaited(name: name, from: one["from"]?.string ?? "")
        }
    }

    /// The part of Moonship that gave these words, as its watcher of pull requests does: a client
    /// draws them as Moonship's, never as the person's (`chat::part_of`).
    public var part: String? {
        kind == "user" && fields["task"] == nil && sender == "Pull requests" ? sender : nil
    }
}

/// The program's answer to hello: which chat this is.
public struct ChatHello: Sendable, Equatable {
    public let chat, epoch, agent, name, folder, version: String
    /// The chat it began as a copy of (0.29): a fork, a side question or a
    /// continuation by another agent.
    public var from: ChatFrom? = nil
    /// Whether its folder is in a Git repository, where the program says so.
    public var git: Bool? = nil
    /// How many milliseconds the clock of the program's computer is ahead of this
    /// device's (0.48): what a chat tells as "since then" is counted by that one. 0 where
    /// they differ by less than a second, which is the way here.
    public var ahead: Double = 0
    /// Whether its program tells which files an answer names in plain words (0.48).
    public var paths = false
    /// Whether it finds words in all of the conversation (0.49).
    public var find = false
    /// Whether it gives the pages that an answer shows (0.52).
    public var visuals = false

    init(told line: [String: ChatValue]) {
        self.init(
            chat: line["chat"]?.string ?? "", epoch: line["epoch"]?.string ?? "", agent: line["agent"]?.string ?? "",
            name: line["name"]?.string ?? "", folder: line["folder"]?.string ?? "",
            version: line["version"]?.string ?? "", from: ChatFrom(line["from"]), git: line["git"]?.bool,
            ahead: Self.ahead(line["clock"]?.number), paths: line["paths"]?.bool ?? false,
            find: line["find"]?.bool ?? false, visuals: line["visuals"]?.bool ?? false)
    }

    init(
        chat: String, epoch: String, agent: String, name: String, folder: String, version: String,
        from: ChatFrom? = nil, git: Bool? = nil, ahead: Double = 0, paths: Bool = false, find: Bool = false,
        visuals: Bool = false
    ) {
        (self.chat, self.epoch, self.agent, self.name) = (chat, epoch, agent, name)
        (self.folder, self.version, self.from, self.git) = (folder, version, from, git)
        (self.ahead, self.paths, self.find, self.visuals) = (ahead, paths, find, visuals)
    }

    static func ahead(_ clock: Double?, at now: Date = .now) -> Double {
        guard let clock, clock.isFinite, clock > 0 else { return 0 }
        let ahead = clock - now.timeIntervalSince1970 * 1000
        return abs(ahead) >= 1000 ? ahead : 0
    }
}

/// Where a chat that began as a copy of another came from (0.29).
public struct ChatFrom: Sendable, Equatable {
    public let chat, at, agent, name: String
    /// side, continue, or empty for a fork.
    public let way: String

    public init?(_ value: ChatValue?) {
        guard let object = value?.object, let chat = object["chat"]?.string, !chat.isEmpty, chat.utf8.count <= 256
        else { return nil }
        self.chat = chat
        at = object["at"]?.string ?? ""
        agent = object["agent"]?.string ?? ""
        name = object["name"]?.string ?? ""
        way = object["as"]?.string ?? ""
    }
}

/// The chat as a whole: its phase, what waits, what it can do.
public struct ChatState: Sendable, Equatable {
    public let fields: [String: ChatValue]
    public init(json: [String: Any]) { fields = ChatValue(json).object ?? [:] }
    init(fields: [String: ChatValue]) { self.fields = fields }
    public subscript(key: String) -> ChatValue? { fields[key] }
    public var phase: String { fields["phase"]?.string ?? "quiet" }
    public var asks: [String] { fields["asks"]?.strings ?? [] }
    public var queue: [String] { fields["queue"]?.strings ?? [] }
    public var can: Set<String> { Set(fields["can"]?.strings ?? []) }
    public var form: String { fields["form"]?.string ?? "chat" }
    /// Why what waits does not go by itself, in its program's words.
    public var held: String? { waitsFor == nil ? fields["held"]?.string : nil }
    /// The same where the chat says it in its own (0.50).
    public var waitsFor: ChatWait? { fields["held"]?.string.flatMap(ChatWait.init) }
    /// The tokens the conversation holds and may hold (0.29: only where the
    /// agent tells both).
    public var context: (used: Double, of: Double)? {
        guard let used = fields["context"]?["used"]?.number, let of = fields["context"]?["of"]?.number, of > 0,
            used >= 0, used.isFinite, of.isFinite
        else { return nil }
        return (used, of)
    }
    /// How many it holds as it is compacted by itself, where that is set below what it may hold (0.54).
    public var compacts: Double? {
        guard let context, let at = fields["context"]?["compacts"]?.number, at > 0, at.isFinite, at < context.of
        else { return nil }
        return at
    }
    /// What it holds, and what is full for it: where it is compacted, else all it may hold.
    public var fullness: (used: Double, of: Double)? { context.map { ($0.used, compacts ?? $0.of) } }
    /// What the whole conversation used (0.29).
    public var usage: ChatUsage? { fields["usage"].flatMap(ChatUsage.init) }
    /// Sub-agents still at work in the background; 0 for none.
    public var background: Int { max(0, fields["background"]?.int ?? 0) }
    /// It goes on at this time unless someone writes first (0.29), in
    /// milliseconds since 1970.
    public var goOn: Double? { fields["goOn"]?["at"]?.number.flatMap { $0.isFinite && $0 > 0 ? $0 : nil } }
    /// What the agent does now (0.48); none where nothing goes on, where a card says what
    /// is asked, or from an older program.
    public var now: ChatNow? { ChatNow(fields["now"]) }
    /// Since when the conversation is compacted, by its computer's clock, while it is (0.49).
    public var compacting: Double? { fields["compacting"]?.number.flatMap { $0.isFinite && $0 > 0 ? $0 : nil } }
    /// The list of what the agent does, while one stands over the field (0.49).
    public var todos: ChatTodos? { ChatTodos(fields["todos"]) }
    /// Once its folder is there and trusted the agent's own program takes its place in the
    /// Terminal (0.50): until then nothing more is written in it.
    public var becomesTerminal: Bool { fields["then"]?.string == "terminal" }
    /// The repository that is cloned for it, until its folder is there (0.50).
    public var clone: ChatClone? { ChatClone(fields["clone"]) }
    /// The files that it waits for from the computer its project came from (0.50),
    /// each from the folder of that project on.
    public var wants: [String] { (fields["wants"]?.array ?? []).compactMap { $0["path"]?.string } }
    /// It goes on in another folder than it did, while that can be taken back (0.50).
    public var moved: ChatMoved? { ChatMoved(fields["moved"]) }
    /// The folder it works in, where its program tells that as it changes (0.50).
    public var folder: String? { fields["folder"]?.string.flatMap { $0.isEmpty ? nil : $0 } }
}

/// What the messages of a chat wait for, where its program names it by a word (0.50).
public enum ChatWait: String, Sendable {
    /// The repository that is cloned for it, or the yes to its folder.
    case clone, trust
    /// One of them is being changed.
    case edit
    /// They were written for another folder than the conversation works in by now.
    case folder
}

/// The repository that is cloned for a chat (0.50): what is written waits for it.
public struct ChatClone: Sendable, Equatable {
    /// `server/owner/name`.
    public let address: String
    public let folder: String
    /// One number for the whole.
    public let percent: Int?
    /// The server that nothing comes from.
    public let waits: String?
    public let stopping: Bool

    init?(_ value: ChatValue?) {
        guard let value, let address = value["address"]?.string, let folder = value["folder"]?.string
        else { return nil }
        (self.address, self.folder) = (address, folder)
        percent = value["percent"]?.int.map { min(100, max(0, $0)) }
        waits = value["waits"]?.string.flatMap { $0.isEmpty ? nil : $0 }
        stopping = value["stopping"]?.bool ?? false
    }

    public var repository: RepositoryPlace? { RepositoryPlace(origin: address) }
}

extension ChatItem {
    /// The repository that was cloned for the chat, as the note of that says it (0.50).
    public var clone: ChatClone? { self["of"]?.string == "clone" ? ChatClone(self["clone"]) : nil }
    /// It only says what was made for the chat, or where one without a project is: nothing was said in it by that (0.50).
    public var tellsPlace: Bool {
        kind == "note" && ["made", "added", "place", "branch"].contains(self["of"]?.string ?? "")
    }
    /// The question whether a folder is trusted; none of any other card, nor of several folders.
    public var trust: ChatTrust? { ChatTrust(self) }
}

/// The question whether a folder is trusted: where it came from, and what stayed
/// behind of its project on another computer and can be brought to it (0.50).
public struct ChatTrust: Sendable, Equatable {
    public let folder: String
    /// The repository it was cloned from, `server/owner/name`.
    public let address: String?
    /// The conversation made it.
    public let isMade: Bool
    /// The files that stayed behind, in the folder `root` of the computer that whoever
    /// began the work calls `from`.
    public let behind: [PrivateFile]
    public let from, root: String

    init?(_ item: ChatItem) {
        guard item.kind == "ask", item["trust"]?.bool == true, (item["folders"]?.strings ?? []).count < 2,
            let folder = item["folder"]?.string ?? item["what"]?.string, !folder.isEmpty
        else { return nil }
        self.folder = folder
        address = item["address"]?.string.flatMap { $0.isEmpty ? nil : $0 }
        isMade = item["made"]?.bool == true
        from = item["from"]?.string ?? ""
        root = item["root"]?.string ?? ""
        behind = from.isEmpty || root.isEmpty ? [] : PrivateFile.list(item["private"])
    }
}

/// Where a conversation goes on that was in no project (0.50), and what stayed
/// in the folder it was in.
public struct ChatMoved: Sendable, Equatable {
    /// The folder it works in now, and the one it was in; empty: not told.
    public let folder, from: String
    /// What stayed there: as the computer says it, and the files by name.
    public let left: String
    public let loose: [String]
    public let undo: Bool

    init?(_ value: ChatValue?) {
        guard let folder = value?["folder"]?.string, !folder.isEmpty else { return nil }
        self.folder = folder
        from = value?["from"]?.string ?? ""
        left = value?["left"]?.string ?? ""
        loose = Array((value?["loose"]?.strings ?? []).prefix(100))
        undo = value?["undo"]?.bool ?? false
    }
}

/// What the agent does now, as one line says it (0.48).
public struct ChatNow: Sendable, Equatable {
    /// The whole of what is shown.
    public let text: String
    /// Since when, by its computer's clock, where that is known.
    public let since: Double?
    /// The step or the thought it speaks of.
    public let item: String?
    /// How many sub-agents it waits for; 0 where it speaks of something else.
    public let agents: Int
    /// When it is tried again, by the same clock (0.49): it counts down to that.
    public let until: Double?

    init?(_ value: ChatValue?) {
        guard let text = value?["text"]?.string, !text.isEmpty else { return nil }
        func time(_ key: String) -> Double? { value?[key]?.number.flatMap { $0.isFinite && $0 > 0 ? $0 : nil } }
        self.text = text
        (since, until) = (time("since"), time("until"))
        item = value?["item"]?.string
        agents = max(0, value?["agents"]?.int ?? 0)
    }
}

/// Which list of what the agent does stands now, as its program decides for all that show the
/// chat (0.49): it stays past its turn until the next one, and longer while something of it is
/// left.
public struct ChatTodos: Sendable, Equatable {
    /// The `plan` item that has its steps.
    public let item: String
    public let done, of: Int
    /// The place of the step it is at, and its words; none once all are done.
    public let at: Int?
    public let text: String?

    init?(_ value: ChatValue?) {
        guard let value, let item = value["item"]?.string, let of = value["of"]?.int, of > 0 else { return nil }
        self.item = item
        self.of = of
        done = min(of, max(0, value["done"]?.int ?? 0))
        at = value["at"]?.int.flatMap { (0..<of).contains($0) ? $0 : nil }
        text = value["text"]?.string
    }
}

/// The tokens a conversation used (0.29): read fresh, read from the cache,
/// written; its cost in US dollars only as the agent counts it. Each where
/// the agent tells it: one may tell the cost alone.
public struct ChatUsage: Sendable, Equatable {
    public let input, cached, output, cost: Double?

    init?(_ value: ChatValue) {
        func count(_ key: String) -> Double? {
            value[key]?.number.flatMap { $0.isFinite && $0 >= 0 ? $0 : nil }
        }
        (input, cached, output, cost) = (count("input"), count("cached"), count("output"), count("cost"))
        if input == nil && cached == nil && output == nil && cost == nil { return nil }
    }
}

/// What stands in a chat's field, as a client last wrote it (0.29): kept
/// beside the conversation, so every window and phone finds it.
public struct ChatDraft: Sendable, Equatable {
    public let text: String
    /// When, in milliseconds since 1970, and by whom.
    public let at: Double
    public let by: String
    /// Quotes and files, as the program tells them.
    public let quotes: [ChatValue]
    public let files: [ChatValue]

    public init(text: String, at: Double = 0, by: String = "", quotes: [ChatValue] = [], files: [ChatValue] = []) {
        self.text = text
        self.at = at
        self.by = by
        self.quotes = quotes
        self.files = files
    }

    /// A draft line's member; nil where it is not one.
    init?(_ value: ChatValue) {
        guard let object = value.object, let text = object["text"]?.string, text.utf8.count <= 1 << 20 else { return nil }
        self.init(
            text: text, at: object["at"]?.number ?? 0, by: object["by"]?.string ?? "",
            quotes: object["quotes"]?.array ?? [], files: object["files"]?.array ?? [])
    }

    /// A field emptied: a client lets older words of this chat go.
    public var empty: Bool { text.isEmpty && quotes.isEmpty && files.isEmpty }
}

public enum ChatFailure: Error, Equatable, LocalizedError {
    /// The program's own words, for a person.
    case refused(String)
    /// The same, with what would end by it: asked once more where the person says that it may (0.54).
    case ends(String, [String])
    /// A line that isn't one, or one over 4 MB.
    case malformed
    /// The computer's Moonship has no chats, or this Terminal holds none.
    case none

    public var errorDescription: String? {
        switch self {
        case .refused(let words), .ends(let words, _): words
        case .malformed: String(localized: "The chat sent something this app can’t read.")
        case .none: String(localized: "This Terminal holds no chat.")
        }
    }
}

/// A client of one chat's program (`moonship chat`), over a Bridge: hello and
/// `since`, items, growth with its check, older pages, and requests with keys,
/// which are sent again with the same key after a lost connection.
@MainActor
public final class ChatSession {
    public let terminal: TerminalID
    public internal(set) var hello: ChatHello?
    /// In the program's order, by `at`.
    public internal(set) var items: [ChatItem] = []
    public internal(set) var state: ChatState?
    /// What stands in the field, as a client last wrote it (0.29); nil where
    /// none was told.
    public private(set) var draft: ChatDraft?
    /// Everything up to `n` of `epoch` is held.
    public private(set) var n = 0
    public internal(set) var epoch: String?
    /// The first part after hello has come.
    public internal(set) var ready = false
    public internal(set) var connected = false
    /// The place (`at`) of the first item of the part held without a gap up to
    /// the end. Before it lie those that came alone: a question still open, the
    /// turn of items held, the step of a sub-agent they are in. What is between
    /// them and this part is not held. None until a first part is here whole.
    public internal(set) var floor: Double?
    /// Something lies before `floor`; taken to be so until a first part or a
    /// page says.
    public internal(set) var more = true
    /// Finished turns are asked for folded (0.48): what is said in them and what
    /// stays in sight of one; the rest once it is opened (`whole(turn:)`).
    public var folded = true
    /// The program tells them so, and says of each part where it begins.
    public private(set) var folds = false
    /// The turns told folded, each with the number of its steps: what else is in
    /// them is not held.
    public private(set) var left: [String: Int] = [:]
    /// The last words a request was refused with, where the program names
    /// what helps there: "terminal", to show the agent's own Terminal, or
    /// "set-up", what the agent needs of Moonship's first.
    public private(set) var refusal: (why: String, offer: String)?
    /// Once for all the lines that came together.
    public var onChange: (() -> Void)?
    /// Nothing but more words came to these items, all else is as it was; `onChange` where nobody asks.
    public var onGrowth: ((Set<String>) -> Void)?
    public var onFailure: ((Error) -> Void)?

    let app: String
    public let by: String
    let last: Int
    /// The session of a conversation that goes on in its Terminal. What is
    /// asked is meant for it: should the Terminal show another by the time
    /// it comes there, it is refused (0.19.1).
    public var meant: String?

    private weak var bridge: Bridge?
    private var stream: UInt32?
    /// What came of a line that has no end yet, as far as it was looked through for one.
    private var buffer = Data()
    /// What the lines read since it was told last changed.
    var changed = (all: false, grew: Set<String>())
    private(set) var requests:
        [String: (line: [String: Any], again: Bool, done: CheckedContinuation<[String: ChatValue], Error>)] = [:]
    private var order: [String] = []
    /// Those of them that went over a connection already: they may have arrived.
    public private(set) var went = Set<String>()
    private var refetching = Set<String>()
    /// Items that grew and are not held: each was asked for whole once.
    private var passed = Set<String>()
    /// The first part of this epoch is still coming: the next `ready` ends it.
    private var beginning = true
    /// What its program said hello with, as it said it.
    private(set) var greeting: [String: ChatValue] = [:]
    /// What lies in a step is a conversation of its own to who opens it (0.52, `ChatWithin`): which one of
    /// another this is, and that, over which it asks and is told; and those that stand open of this one.
    public internal(set) var within: ChatWithin?
    weak var outer: ChatSession?
    var inner: [ChatWithin: ChatSession] = [:]
    /// The step it lies in with all that is in it; what was asked for last, whether that came, or why not; and what
    /// was here before that and was not told again.
    var whole: ChatItem?
    var asks = UUID()
    var begun = false
    public internal(set) var trouble: String?
    var stale = Set<String>()
    /// The steps of all sub-agents, once they were asked for, the newest first; whether there were more.
    public internal(set) var agents: (all: [ChatItem], more: Bool)?

    public init(terminal: TerminalID, app: String, by: String, last: Int = 40) {
        self.terminal = terminal
        self.app = app
        self.by = by
        self.last = min(500, max(1, last))
    }

    public func item(_ id: String) -> ChatItem? { items.first { $0.id == id } }
    /// The folder the conversation works in, by what its program said last.
    public var folder: String? {
        state?.folder ?? state?.moved?.folder ?? hello.flatMap { $0.folder.isEmpty ? nil : $0.folder }
    }
    /// Whether all that came after it is held, and so all that is in it.
    public func follows(_ item: ChatItem) -> Bool { floor.map { item.at >= $0 } ?? true }
    /// Whether a finished turn is asked for to have all that is in it: it was told
    /// folded, or began before the part held without a gap, which begins in it.
    public func lacks(_ turn: ChatItem) -> Bool {
        left[turn.id] != nil || folds && turn["end"] != nil && !follows(turn) && first?.turn == turn.id
    }
    /// The first item held without a gap up to the end: a page is asked for from
    /// here. From the first held, all between a turn told anew and the last items
    /// would never come.
    public var first: ChatItem? { items.first(where: follows) }

    /// The keys of requests with no answer yet, in the order they were made:
    /// they go again when the stream opens.
    public var waiting: [String] { order }

    /// Opens the chat's stream and says hello; what this side held is named
    /// with `since`, and requests that had no answer go again with their keys.
    public func connect(_ bridge: Bridge) throws {
        disconnect()
        self.bridge = bridge
        // One whose computer has not greeted yet has none to give: what is asked waits for the stream then.
        stream = try bridge.openChat(terminal) { [weak self] result in
            self?.received(result)
        }
        connected = true
        // With the last items come the turns and the sub-agents' steps they are in
        // (0.41.1).
        var hello: [String: Any] = ["hello": 1, "app": app, "by": by, "last": last, "around": true]
        if folded { hello["folded"] = true }
        if let epoch { hello["since"] = ["epoch": epoch, "n": n] }
        write(hello)
        for key in order { if let request = requests[key] { write(request.line) } }
        went = Set(order)
    }

    /// What is here now, to be kept on this device: with `at`, when all of it was. None before the
    /// first part is here.
    public func kept(at: Date) -> ChatKept? {
        guard let hello, epoch != nil, !beginning, !items.isEmpty else { return nil }
        return ChatKept(
            at: at, hello: greeting, state: state?.fields, n: n, ahead: hello.ahead, floor: floor, more: more,
            folds: folds, left: left, items: items)
    }

    /// What this device kept stands here until its program says what changed since. False where something
    /// was told already, which is newer.
    public func begin(with kept: ChatKept) -> Bool {
        guard epoch == nil, stream == nil else { return false }
        (greeting, epoch, n) = (kept.hello, kept.hello["epoch"]?.string, kept.n)
        var hello = ChatHello(told: kept.hello)
        hello.ahead = kept.ahead
        self.hello = hello
        (items, state) = (kept.items, kept.state.map(ChatState.init(fields:)))
        (floor, more, left, folds, beginning) = (kept.floor, kept.more, kept.left, kept.folds, false)
        onChange?()
        return true
    }

    /// What stands here is of another conversation than the one that is to be opened.
    public func forget() {
        (hello, greeting, epoch, n) = (nil, [:], nil, 0)
        (items, state, draft, agents) = ([], nil, nil, nil)
        (floor, more, left, folds, beginning) = (nil, true, [:], false, true)
        onChange?()
    }

    public func disconnect() {
        if let stream, let bridge { bridge.discard(stream) }
        stream = nil
        buffer = Data()
        connected = false
        ready = false
        // What was for this connection alone ends with it.
        for key in order where requests[key]?.again == false {
            requests.removeValue(forKey: key)?.done.resume(throwing: CancellationError())
        }
        order.removeAll { requests[$0] == nil }
        tellInner()
    }

    /// The requests with no answer yet are given up: each ends in `error`,
    /// and none goes again.
    public func giveUp(_ error: Error) {
        let waiting = requests.values
        requests = [:]
        order = []
        for request in waiting { request.done.resume(throwing: error) }
    }

    /// What waits for its answer under `key`, and under those begun with it, is asked no more.
    public func drop(_ key: String) {
        for one in order where one == key || one.hasPrefix(key + "-") {
            requests.removeValue(forKey: one)?.done.resume(throwing: CancellationError())
        }
        order.removeAll { requests[$0] == nil }
    }

    /// Asks the program; the answer's members, or its words as an error.
    /// The same key again does nothing twice and gives the same answer. One
    /// without an answer goes again over the next connection, but where it
    /// holds for this one alone (`again` false): then it ends with it.
    @discardableResult
    public func request(
        _ line: [String: Any], key: String = UUID().uuidString, again: Bool = true
    ) async throws -> [String: ChatValue] {
        if within != nil {
            guard let outer else { throw CancellationError() }
            return try await outer.request(line, key: key, again: again)
        }
        guard again || connected else { throw CancellationError() }
        let line = asking(line, key: key)
        return try await withCheckedThrowingContinuation { done in
            if let earlier = requests[key] {
                earlier.done.resume(throwing: CancellationError())
            } else {
                order.append(key)
            }
            requests[key] = (line, again, done)
            if connected {
                write(line)
                went.insert(key)
            }
        }
    }

    /// A request as it goes, also when it goes again: with its key, and the
    /// conversation it is meant for.
    func asking(_ line: [String: Any], key: String) -> [String: Any] {
        var line = line
        line["key"] = key
        line["for"] = meant
        return line
    }

    /// Older items before `first`, into place.
    public func older(count: Int = 40) async throws {
        if within != nil { return try await olderWithin(count) }
        var line: [String: Any] = ["do": "page", "count": min(200, max(1, count))]
        if folded { line["folded"] = true }
        let from = first?.id
        if let from { line["before"] = from }
        let answer = try await request(line)
        // Asked again on the next connection it may be of an epoch before: what it
        // brings does not reach to where this part begins.
        guard first?.id == from else { return }
        let page = (answer["items"]?.array ?? []).compactMap(ChatItem.init)
        for item in page where index(of: item.id) == nil { insert(item) }
        // Told folded, the first of them may be turns that began long before it.
        if let part = answer["part"] {
            take(part)
        } else if let least = page.map(\.at).min() {
            floor = min(least, floor ?? least)
        }
        more = answer["more"]?.bool ?? false
        onChange?()
    }

    /// All of a turn that was told folded, into place at once. The program tells the
    /// last of it first, as much at a time as one answer has room for.
    public func whole(turn: String, with others: [String] = []) async throws {
        var line: [String: Any] = ["do": "page", "turn": turn, "count": 200]
        // Those that are one with it come with it (0.51): only a program that tells of such knows this.
        let turns = Set(others).union([turn])
        if turns.count > 1 { line["group"] = true }
        var (found, told) = ([ChatItem](), epoch)
        while true {
            let answer = try await request(line)
            // The conversation began anew: it may have the same turn.
            if epoch != told {
                (found, told, line["before"]) = ([], epoch, nil)
                continue
            }
            let page = (answer["items"]?.array ?? []).compactMap(ChatItem.init)
            found += page
            guard answer["more"]?.bool == true, let first = page.first else { break }
            line["before"] = first.id
        }
        // Gone meanwhile, as they went back to before it.
        guard let head = item(turn) else { return }
        for item in found where index(of: item.id) == nil { insert(item) }
        for turn in turns { left[turn] = nil }
        // The part held without a gap began in it: now it begins with it.
        if let floor, let begins = first?.turn, turns.contains(begins) { self.floor = min(floor, item(begins)?.at ?? head.at) }
        onChange?()
    }

    /// What a first part or a page says of itself: from where on it is told without
    /// a gap, and which turns are told folded.
    private func take(_ part: ChatValue) {
        folds = true
        if let from = part["from"]?.number { floor = min(from, floor ?? from) }
        for (turn, steps) in part["left"]?.object ?? [:] { left[turn] = steps.int ?? 0 }
    }

    // MARK: Reading

    private func received(_ result: Result<Reply, Error>) {
        switch result {
        case .success(.chat(let bytes)):
            defer { tell() }
            var rest = bytes[...]
            while let end = rest.firstIndex(of: 10) {
                let line = buffer + rest[..<end]
                buffer = Data()
                rest = rest[(end + 1)...]
                guard !line.isEmpty else { continue }
                guard let object = try? JSONSerialization.jsonObject(with: line) as? [String: Any] else {
                    fail(ChatFailure.malformed)
                    return
                }
                read(ChatValue(object).object ?? [:])
                if stream == nil { return }
            }
            buffer.append(rest)
            if buffer.count > 4 << 20 { fail(ChatFailure.malformed) }
        case .success: fail(ChatFailure.malformed)
        case .failure(let error):
            // A host before 0.18 ends the stream at once, with nothing.
            fail(ready || hello != nil ? error : (error as? BridgeFailure == .ended ? ChatFailure.none : error))
        }
    }

    /// The stream is over; requests without an answer wait for the next one.
    private func fail(_ error: Error) {
        let had = connected
        disconnect()
        if had { onFailure?(error) }
        onChange?()
    }

    func apply(_ line: [String: ChatValue]) {
        read(line)
        tell()
    }

    func tell() {
        let (all, grew) = changed
        changed = (false, [])
        if all || !grew.isEmpty && onGrowth == nil { onChange?() } else if !grew.isEmpty { onGrowth?(grew) }
        tellInner()
    }

    /// What lies in its steps hears of what it was told of itself, and of how the whole stands.
    private func tellInner() {
        for one in inner.values {
            one.stands()
            one.tell()
        }
    }

    /// One line: members in the order the contract tells them.
    private func read(_ line: [String: ChatValue]) {
        // The answer to no request: this Terminal holds no chat, and the
        // stream ends.
        if line["error"] != nil, line["re"] == nil {
            fail(ChatFailure.none)
            return
        }
        if line["hello"] != nil {
            greeting = line.filter { $0.key != "part" }
            let hello = ChatHello(told: line)
            // Another epoch: another numbering; what was held goes.
            if hello.epoch != epoch {
                items = []
                n = 0
                (floor, more, beginning) = (nil, true, true)
                (folds, left) = (false, [:])
                (passed, agents) = ([], nil)
                for one in inner.values { one.beginsAnew() }
            }
            if let part = line["part"] {
                take(part)
                more = part["more"]?.bool ?? false
            }
            // Told after every hello by a program that has one.
            draft = nil
            epoch = hello.epoch
            self.hello = hello
        }
        if let gone = line["gone"]?.strings, !gone.isEmpty {
            let ids = Set(gone)
            items.removeAll { ids.contains($0.id) }
            for one in inner.values { one.loses(ids) }
        }
        for value in line["set"]?.array ?? [] {
            guard let item = ChatItem(value) else { continue }
            hears(item)
            guard !passes(item) else { continue }
            if let at = index(of: item.id) { items.remove(at: at) }
            insert(item)
        }
        if let grow = line["grow"]?.object {
            let grew = self.grow(grow)
            if line.keys.allSatisfy({ $0 == "grow" || $0 == "n" }) {
                if let number = line["n"]?.int { n = max(n, number) }
                if let grew { changed.grew.insert(grew) }
                return
            }
        }
        if let draft = line["draft"].flatMap(ChatDraft.init) { self.draft = draft }
        if let state = line["state"]?.object { self.state = ChatState(fields: state) }
        if let number = line["n"]?.int { n = max(n, number) }
        if line["ready"]?.bool == true {
            // It brought the last items, and those they came in or the state
            // names, which can be far older. Fewer than were asked for are all
            // there are, unless its first line said which part it is.
            if beginning, !folds {
                floor = items.isEmpty ? nil : items[max(0, items.count - last)].at
                more = items.count >= last
            }
            beginning = false
            ready = true
            for one in inner.values { one.begins() }
        }
        if let key = line["re"]?.string, let request = requests.removeValue(forKey: key) {
            order.removeAll { $0 == key }
            if let words = line["error"]?.string {
                if let offer = line["offer"]?.string { refusal = (words, offer) }
                let ends = line["ends"]?.strings ?? []
                request.done.resume(throwing: ends.isEmpty ? ChatFailure.refused(words) : .ends(words, ends))
            } else {
                request.done.resume(returning: line)
            }
            // A part of a picture is for who asked: the conversation is as it was.
            if line["data"] != nil { return }
        }
        changed.all = true
    }

    /// Looked for from the end on: what is told anew is nearly always near it.
    func index(of id: String) -> Int? { items.lastIndex { $0.id == id } }

    /// Whether an item told anew is from before the part held without a gap and
    /// nothing here asks for it: a page brings it as it is then. In front of that
    /// part it would stand as if nothing lay between. Not in the first part, which
    /// tells the turns its items came in before them.
    private func passes(_ item: ChatItem) -> Bool {
        lies(item) || !beginning && more && !follows(item) && !item.unsettled && index(of: item.id) == nil
            && !items.contains { $0.turn == item.id || $0["in"]?.string == item.id }
    }

    /// Into place by `at`; equal ones keep the order they came in.
    func insert(_ item: ChatItem) {
        // The first that comes later.
        var (at, end) = (items.startIndex, items.endIndex)
        while at < end {
            let middle = (at + end) / 2
            if items[middle].at > item.at { end = middle } else { at = middle + 1 }
        }
        items.insert(item, at: at)
        // Nothing lies before the part held: what is put in at the very front is of it.
        if !more, let floor { self.floor = min(floor, item.at) }
    }

    /// Text appended where this side holds exactly `from` UTF-16 units;
    /// otherwise the whole item is asked for again. The item that grew.
    func grow(_ grow: [String: ChatValue]) -> String? {
        guard let id = grow["id"]?.string else { return nil }
        let isInner = growsInner(id, grow)
        guard let at = index(of: id) else {
            guard !isInner, within == nil else { return nil }
            // One from before the part held is looked at once: it goes on, or comes
            // with its page.
            if passed.insert(id).inserted { refetch(id) }
            return nil
        }
        let member = grow["out"] != nil ? "out" : "text"
        guard let more = grow[member]?.string else { return nil }
        let held = items[at].fields[member]?.string ?? ""
        if held.utf16.count == grow["from"]?.int ?? held.utf16.count {
            items[at].fields[member] = .string(held + more)
            return id
        }
        refetch(id)
        return nil
    }

    private func refetch(_ id: String) {
        guard refetching.insert(id).inserted else { return }
        Task { [weak self] in
            defer { self?.refetching.remove(id) }
            guard let self, let answer = try? await request(["do": "item", "id": id]),
                let item = answer["item"].flatMap(ChatItem.init)
            else { return }
            if within == nil { hears(item) }
            guard !passes(item) else { return tellInner() }
            if let at = index(of: item.id) { items.remove(at: at) }
            insert(ours(item))
            onChange?()
        }
    }

    private func write(_ line: [String: Any]) {
        guard let stream, let bridge,
            var data = try? JSONSerialization.data(withJSONObject: line, options: [.withoutEscapingSlashes])
        else { return }
        data.append(10)
        bridge.sendChat(data, on: stream)
    }
}
