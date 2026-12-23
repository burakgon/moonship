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
        case let value as String: self = .string(value)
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
}

/// The program's answer to hello: which chat this is.
public struct ChatHello: Sendable, Equatable {
    public let chat, epoch, agent, name, folder, version: String
    /// The chat it began as a copy of (0.29): a fork, a side question or a
    /// continuation by another agent.
    public var from: ChatFrom? = nil
    /// Whether its folder is in a Git repository, where the program says so.
    public var git: Bool? = nil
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
    public var held: String? { fields["held"]?.string }
    /// The tokens the conversation holds and may hold (0.29: only where the
    /// agent tells both).
    public var context: (used: Double, of: Double)? {
        guard let used = fields["context"]?["used"]?.number, let of = fields["context"]?["of"]?.number, of > 0,
            used >= 0, used.isFinite, of.isFinite
        else { return nil }
        return (used, of)
    }
    /// What the whole conversation used (0.29).
    public var usage: ChatUsage? { fields["usage"].flatMap(ChatUsage.init) }
    /// Sub-agents still at work in the background; 0 for none.
    public var background: Int { max(0, fields["background"]?.int ?? 0) }
    /// It goes on at this time unless someone writes first (0.29), in
    /// milliseconds since 1970.
    public var goOn: Double? { fields["goOn"]?["at"]?.number.flatMap { $0.isFinite && $0 > 0 ? $0 : nil } }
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
    /// A line that isn't one, or one over 4 MB.
    case malformed
    /// The computer's Moonship has no chats, or this Terminal holds none.
    case none

    public var errorDescription: String? {
        switch self {
        case .refused(let words): words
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
    public private(set) var hello: ChatHello?
    /// In the program's order, by `at`.
    public private(set) var items: [ChatItem] = []
    public private(set) var state: ChatState?
    /// What stands in the field, as a client last wrote it (0.29); nil where
    /// none was told.
    public private(set) var draft: ChatDraft?
    /// Everything up to `n` of `epoch` is held.
    public private(set) var n = 0
    public private(set) var epoch: String?
    /// The first part after hello has come.
    public private(set) var ready = false
    public private(set) var connected = false
    /// Older items than the first held may exist.
    public private(set) var more = true
    /// The last words a request was refused with, where the program names
    /// what helps there: "terminal", to show the agent's own Terminal, or
    /// "set-up", what the agent needs of Moonship's first.
    public private(set) var refusal: (why: String, offer: String)?
    public var onChange: (() -> Void)?
    public var onFailure: ((Error) -> Void)?

    private let app: String
    public let by: String
    private let last: Int
    /// The session of a conversation that goes on in its Terminal. What is
    /// asked is meant for it: should the Terminal show another by the time
    /// it comes there, it is refused (0.19.1).
    public var meant: String?

    private weak var bridge: Bridge?
    private var stream: UInt32?
    private var buffer = Data()
    private var requests:
        [String: (line: [String: Any], again: Bool, done: CheckedContinuation<[String: ChatValue], Error>)] = [:]
    private var order: [String] = []
    private var refetching = Set<String>()

    public init(terminal: TerminalID, app: String, by: String, last: Int = 40) {
        self.terminal = terminal
        self.app = app
        self.by = by
        self.last = min(500, max(1, last))
    }

    public func item(_ id: String) -> ChatItem? { items.first { $0.id == id } }

    /// The keys of requests with no answer yet, in the order they were made:
    /// they go again when the stream opens.
    public var waiting: [String] { order }

    /// Opens the chat's stream and says hello; what this side held is named
    /// with `since`, and requests that had no answer go again with their keys.
    public func connect(_ bridge: Bridge) throws {
        disconnect()
        self.bridge = bridge
        connected = true
        ready = false
        stream = try bridge.openChat(terminal) { [weak self] result in
            self?.received(result)
        }
        var hello: [String: Any] = ["hello": 1, "app": app, "by": by, "last": last]
        if let epoch { hello["since"] = ["epoch": epoch, "n": n] }
        write(hello)
        for key in order { if let request = requests[key] { write(request.line) } }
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
    }

    /// The requests with no answer yet are given up: each ends in `error`,
    /// and none goes again.
    public func giveUp(_ error: Error) {
        let waiting = requests.values
        requests = [:]
        order = []
        for request in waiting { request.done.resume(throwing: error) }
    }

    /// Asks the program; the answer's members, or its words as an error.
    /// The same key again does nothing twice and gives the same answer. One
    /// without an answer goes again over the next connection, but where it
    /// holds for this one alone (`again` false): then it ends with it.
    @discardableResult
    public func request(
        _ line: [String: Any], key: String = UUID().uuidString, again: Bool = true
    ) async throws -> [String: ChatValue] {
        guard again || connected else { throw CancellationError() }
        let line = asking(line, key: key)
        return try await withCheckedThrowingContinuation { done in
            if let earlier = requests[key] {
                earlier.done.resume(throwing: CancellationError())
            } else {
                order.append(key)
            }
            requests[key] = (line, again, done)
            if connected { write(line) }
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

    /// Older items before the first held, into place.
    public func older(count: Int = 40) async throws {
        var line: [String: Any] = ["do": "page", "count": min(200, max(1, count))]
        if let first = items.first?.id { line["before"] = first }
        let answer = try await request(line)
        let page = (answer["items"]?.array ?? []).compactMap(ChatItem.init)
        more = answer["more"]?.bool ?? false
        for item in page where index(of: item.id) == nil { insert(item) }
        onChange?()
    }

    // MARK: Reading

    private func received(_ result: Result<Reply, Error>) {
        switch result {
        case .success(.chat(let bytes)):
            buffer.append(bytes)
            while let end = buffer.firstIndex(of: 10) {
                let line = buffer[buffer.startIndex..<end]
                buffer.removeSubrange(buffer.startIndex...end)
                guard !line.isEmpty else { continue }
                guard let object = try? JSONSerialization.jsonObject(with: line) as? [String: Any] else {
                    fail(ChatFailure.malformed)
                    return
                }
                apply(ChatValue(object).object ?? [:])
                if stream == nil { return }
            }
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

    /// One line: members in the order the contract tells them.
    func apply(_ line: [String: ChatValue]) {
        // The answer to no request: this Terminal holds no chat, and the
        // stream ends.
        if line["error"] != nil, line["re"] == nil {
            fail(ChatFailure.none)
            return
        }
        if line["hello"] != nil {
            let hello = ChatHello(
                chat: line["chat"]?.string ?? "", epoch: line["epoch"]?.string ?? "",
                agent: line["agent"]?.string ?? "",
                name: line["name"]?.string ?? "", folder: line["folder"]?.string ?? "",
                version: line["version"]?.string ?? "", from: ChatFrom(line["from"]), git: line["git"]?.bool)
            // Another epoch: another numbering; what was held goes.
            if hello.epoch != epoch {
                items = []
                n = 0
                more = true
            }
            // Told after every hello by a program that has one.
            draft = nil
            epoch = hello.epoch
            self.hello = hello
        }
        if let gone = line["gone"]?.strings, !gone.isEmpty {
            let ids = Set(gone)
            items.removeAll { ids.contains($0.id) }
        }
        for value in line["set"]?.array ?? [] {
            guard let item = ChatItem(value) else { continue }
            if let at = index(of: item.id) { items.remove(at: at) }
            insert(item)
        }
        if let grow = line["grow"]?.object { self.grow(grow) }
        if let draft = line["draft"].flatMap(ChatDraft.init) { self.draft = draft }
        if let state = line["state"]?.object { self.state = ChatState(fields: state) }
        if let number = line["n"]?.int { n = max(n, number) }
        if line["ready"]?.bool == true { ready = true }
        if let key = line["re"]?.string, let request = requests.removeValue(forKey: key) {
            order.removeAll { $0 == key }
            if let words = line["error"]?.string {
                if let offer = line["offer"]?.string { refusal = (words, offer) }
                request.done.resume(throwing: ChatFailure.refused(words))
            } else {
                request.done.resume(returning: line)
            }
            // A part of a picture is for who asked: the conversation is as it was.
            if line["data"] != nil { return }
        }
        onChange?()
    }

    private func index(of id: String) -> Int? { items.firstIndex { $0.id == id } }

    /// Into place by `at`; equal ones keep the order they came in.
    private func insert(_ item: ChatItem) {
        let at = items.firstIndex { $0.at > item.at } ?? items.endIndex
        items.insert(item, at: at)
    }

    /// Text appended where this side holds exactly `from` UTF-16 units;
    /// otherwise the whole item is asked for again.
    private func grow(_ grow: [String: ChatValue]) {
        guard let id = grow["id"]?.string, let at = index(of: id) else { return }
        let member = grow["out"] != nil ? "out" : "text"
        guard let more = grow[member]?.string else { return }
        let held = items[at].fields[member]?.string ?? ""
        if held.utf16.count == grow["from"]?.int ?? held.utf16.count {
            items[at].fields[member] = .string(held + more)
            return
        }
        refetch(id)
    }

    private func refetch(_ id: String) {
        guard refetching.insert(id).inserted else { return }
        Task { [weak self] in
            defer { self?.refetching.remove(id) }
            guard let self, let answer = try? await request(["do": "item", "id": id]),
                let item = answer["item"].flatMap(ChatItem.init)
            else { return }
            if let at = index(of: item.id) { items.remove(at: at) }
            insert(item)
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
