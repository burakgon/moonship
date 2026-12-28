import Foundation

/// The last of a conversation as a device keeps it, to be read before its computer answers. It is held as
/// its program told it, with the count that brought it so far: what changed since is told on top.
public struct ChatKept: Sendable {
    /// So much of one is kept, the newest of it.
    public static let items = 500, bytes = 4 << 20
    /// So much of that is for what goes with the newest, however old it is.
    static let beside = bytes / 8

    /// When all of it was here last.
    public private(set) var at: Date
    /// What its program said hello with, and how the conversation stood.
    let hello: [String: ChatValue], state: [String: ChatValue]?
    public let n: Int
    /// How far the clock of its computer was ahead: the hello is read again long after it was said.
    let ahead: Double
    let floor: Double?
    let more, folds: Bool
    let left: [String: Int]
    public let items: [ChatItem]

    init(
        at: Date, hello: [String: ChatValue], state: [String: ChatValue]?, n: Int, ahead: Double, floor: Double?,
        more: Bool, folds: Bool, left: [String: Int], items: [ChatItem]
    ) {
        (self.at, self.hello, self.state, self.n, self.ahead) = (at, hello, state, n, ahead)
        (self.floor, self.more, self.folds, self.left, self.items) = (floor, more, folds, left, items)
    }

    /// As it is written: a line of all that is no item, and one for each of those. None where not even the
    /// newest has room. With the newest goes what they are in, a turn or a step, and what waits, however
    /// old; what lies between is asked for as somebody goes up to it.
    public func written() -> Data? {
        var (from, size) = (items.count, 0)
        var lines = [Data]()
        /// False where there is no room for it: that is as it was then.
        func add(_ item: ChatItem, upTo most: Int = Self.bytes) -> Bool {
            guard let line = Self.line(item.fields.mapValues(\.any)) else { return true }
            guard size + line.count + 1 <= most else { return false }
            size += line.count + 1
            lines.append(line)
            return true
        }
        while from > 0, items.count - from < Self.items,
            add(items[from - 1], upTo: Self.bytes - (from == items.count ? 0 : Self.beside))
        {
            from -= 1
        }
        guard from < items.count else { return nil }
        var holds = Set((state?["asks"]?.strings ?? []) + (state?["queue"]?.strings ?? []))
        func lies(_ item: ChatItem) { holds.formUnion([item.turn, item["in"]?.string].compactMap(\.self)) }
        items[from...].forEach(lies)
        for item in items[..<from].reversed() where holds.contains(item.id) || item.unsettled {
            // The conversation stands there without one that has no room.
            guard add(item) else { continue }
            lies(item)
        }
        let told = Set(items[from...].map(\.id)).union(holds)
        var head: [String: Any] = [
            "kept": 1, "at": at.timeIntervalSince1970, "hello": hello.mapValues(\.any), "n": n, "ahead": ahead,
            "more": more || from > 0, "folds": folds, "left": left.filter { told.contains($0.key) },
        ]
        if let state { head["state"] = state.mapValues(\.any) }
        if let floor = from > 0 ? max(items[from].at, floor ?? 0) : floor { head["floor"] = floor }
        guard let first = Self.line(head) else { return nil }
        return Data(([first] + lines.reversed()).joined(separator: [10]))
    }

    private static func line(_ object: [String: Any]) -> Data? {
        try? JSONSerialization.data(withJSONObject: object, options: [.withoutEscapingSlashes])
    }

    /// The same where it is known that nothing changed until then.
    public func known(until date: Date) -> Self {
        var kept = self
        kept.at = max(at, date)
        return kept
    }

    /// None where it is not one, or in a form that this app does not read any more.
    public init?(_ data: Data) {
        let lines = data.split(separator: 10)
        func read(_ line: Data) -> [String: ChatValue]? {
            (try? JSONSerialization.jsonObject(with: line)).flatMap { ChatValue($0).object }
        }
        guard let head = lines.first.flatMap(read), head["kept"]?.int == 1, let at = head["at"]?.number,
            let hello = head["hello"]?.object, let n = head["n"]?.int, hello["epoch"]?.string?.isEmpty == false
        else { return nil }
        var items = [ChatItem]()
        for line in lines.dropFirst() {
            guard let item = read(line).flatMap({ ChatItem(.object($0)) }) else { return nil }
            items.append(item)
        }
        guard !items.isEmpty else { return nil }
        self.init(
            at: Date(timeIntervalSince1970: at), hello: hello, state: head["state"]?.object, n: n,
            ahead: head["ahead"]?.number ?? 0, floor: head["floor"]?.number, more: head["more"]?.bool ?? true,
            folds: head["folds"]?.bool ?? false, left: (head["left"]?.object ?? [:]).compactMapValues(\.int), items: items)
    }
}

extension ChatState {
    /// How a conversation stood, without what went on then: nobody knows whether it still does, and what was
    /// asked may have been answered since.
    public var atRest: ChatState {
        let gone = ["now", "going", "compacting", "asks", "goOn", "clone", "wants", "signin", "limit", "usedUp"]
        var fields = fields.filter { !gone.contains($0.key) }
        fields["phase"] = .string("quiet")
        return ChatState(fields: fields)
    }
}
