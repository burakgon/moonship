import Foundation

/// What lies in a step of a conversation, as a conversation of its own (0.51): what a sub-agent was given, said
/// and did, or one of those that a workflow runs.
public struct ChatWithin: Sendable, Hashable {
    /// The step of the sub-agent, or of the workflow.
    public let step: String
    /// Which of the workflow's.
    public let member: String?

    public init(_ step: String, member: String? = nil) { (self.step, self.member) = (step, member) }
}

/// A session of what lies in a step has no stream of its own: it asks over that of the conversation, and is told
/// what comes to it. Its items are those in the step, as if they were of a turn that is the step; before them
/// stands what the sub-agent was given, and after them its report, where its own last words are not that.
extension ChatSession {
    /// It goes on in the agent's own program, which Moonship reads along with.
    var follows: Bool { greeting["follows"]?.bool == true }

    /// What a sub-agent did there is no item of the conversation: it is read once somebody opens it, here or on
    /// another device, and told to every client. A question of its own is one.
    func lies(_ item: ChatItem) -> Bool { within == nil && follows && item["in"] != nil && item.kind != "ask" }

    /// A step of the conversation or of what lies in its steps, wherever it is known from.
    public func step(_ id: String) -> ChatItem? {
        if let outer { return outer.step(id) }
        return items.last { $0.id == id } ?? inner.values.lazy.compactMap { $0.item(id) }.first
            ?? agents?.all.first { $0.id == id }
    }

    // MARK: Of the conversation

    /// What lies in a step, which is told from now on until `leaves`.
    public func inside(_ place: ChatWithin) -> ChatSession {
        if let outer { return outer.inside(place) }
        if let open = inner[place] { return open }
        let one = ChatSession(terminal: terminal, app: app, by: by, last: last)
        (one.within, one.outer) = (place, self)
        inner[place] = one
        // An own chat may have some of it already.
        for item in items where one.has(item) { one.insert(one.ours(item)) }
        one.stands()
        one.changed = (false, [])
        one.begins()
        return one
    }

    /// Nobody looks at it any more.
    public func leaves(_ place: ChatWithin) {
        guard outer == nil, let one = inner.removeValue(forKey: place) else { return }
        one.asks = UUID()
    }

    /// Somebody looks at it again: what came meanwhile was not told, and is asked for.
    public func returns() {
        guard let outer, let within, outer.inner[within] == nil else { return }
        outer.inner[within] = self
        stands()
        tell()
        begins()
    }

    /// Every sub-agent the conversation had, as its program lists them. An older one knows no such list.
    public func bringAgents() async throws {
        let told = epoch
        let answer = try await request(["do": "agents"], again: false)
        guard epoch == told, let all = answer["agents"]?.array?.compactMap(ChatItem.init) else { return }
        // Those told since are newer.
        let held = Dictionary(items.map { ($0.id, $0) }) { a, _ in a }
        agents = (all.map { held[$0.id] ?? $0 }, answer["more"]?.bool ?? false)
        onChange?()
    }

    /// An item was told anew: what lies in a step takes its own, and the list of sub-agents.
    func hears(_ item: ChatItem) {
        for one in inner.values {
            guard one.has(item) else {
                // Its sub-agent was given more, and went on with it in a later step.
                if item.id != one.within?.step { one.loses([item.id]) }
                continue
            }
            if let at = one.index(of: item.id) { one.items.remove(at: at) }
            one.insert(one.ours(item))
            one.stale.remove(item.id)
            one.changed.all = true
        }
        guard item.kind == "step", item["verb"]?.string == "agent", var all = agents?.all else { return }
        if let at = all.firstIndex(where: { $0.id == item.id }) { all[at] = item } else { all.insert(item, at: 0) }
        agents?.all = all
    }

    /// Words came to an item that lies in a step.
    func growsInner(_ id: String, _ grow: [String: ChatValue]) -> Bool {
        var isInner = false
        for one in inner.values where one.index(of: id) != nil {
            isInner = true
            if let grew = one.grow(grow) { one.changed.grew.insert(grew) }
        }
        return isInner
    }

    // MARK: Of what lies in a step

    private func has(_ item: ChatItem) -> Bool {
        item["in"]?.string == within?.step && item["member"]?.string == within?.member && within != nil
    }

    /// As it is told here: of the turn that the step is.
    func ours(_ item: ChatItem) -> ChatItem {
        guard let within else { return item }
        var item = item
        (item.fields["in"], item.fields["turn"]) = (nil, .string(within.step))
        return item
    }

    func loses(_ ids: Set<String>) {
        guard items.contains(where: { ids.contains($0.id) }) else { return }
        items.removeAll { ids.contains($0.id) }
        changed.all = true
    }

    /// The conversation is counted anew: all of it is told anew.
    func beginsAnew() {
        (items, whole, trouble, more, floor) = ([], nil, nil, true, nil)
        changed.all = true
    }

    /// Asks for the end of it, each time its conversation is there again: what came meanwhile was not told.
    public func begins() {
        guard let outer, outer.ready, let within else { return }
        let mine = UUID()
        asks = mine
        stale = Set(items.map(\.id))
        (trouble, begun) = (nil, false)
        Task { [weak self] in
            var problem: String?
            do {
                let page = try await outer.request(Self.page(within, count: 200), again: false)
                guard let self, asks == mine else { return }
                // As the step is told it has the beginning of what it was given, and the end of what it came back with.
                let whole = try? await outer.request(["do": "item", "id": within.step], again: false)
                guard asks == mine else { return }
                self.whole = whole?["item"].flatMap(ChatItem.init) ?? self.whole
                takes(page)
            } catch ChatFailure.refused(let why) {
                problem = why
            } catch { return }
            guard let self, asks == mine else { return }
            trouble = problem
            // Nothing before that is there either: it is asked for once more only where a person asks.
            if problem != nil { (more, floor) = (false, nil) }
            begun = true
            stands()
            onChange?()
        }
    }

    private static func page(_ within: ChatWithin, count: Int, before: String? = nil) -> [String: Any] {
        var line: [String: Any] = ["do": "page", "in": within.step, "count": min(200, max(1, count))]
        line["member"] = within.member
        line["before"] = before
        return line
    }

    /// The end of it, as it was asked for: what was held before and is not told again is gone.
    private func takes(_ page: [String: ChatValue]) {
        let found = (page["items"]?.array ?? []).compactMap(ChatItem.init)
        items.removeAll { stale.contains($0.id) }
        stale = []
        for item in found where index(of: item.id) == nil { insert(ours(item)) }
        more = page["more"]?.bool ?? false
        floor = more ? found.map(\.at).min() : nil
    }

    /// What is before that.
    func olderWithin(_ count: Int) async throws {
        guard let within, more, let from = first?.id else { return }
        let page = try await request(Self.page(within, count: count, before: from), again: false)
        guard first?.id == from else { return }
        let found = (page["items"]?.array ?? []).compactMap(ChatItem.init)
        for item in found where index(of: item.id) == nil { insert(ours(item)) }
        more = page["more"]?.bool ?? false
        floor = more ? found.map(\.at).min() ?? floor : nil
        onChange?()
    }
}

// MARK: How it stands

extension ChatSession {
    /// The step it lies in, with all that was read of it. Of one of a workflow's a step made of what that tells of it.
    public var work: ChatItem? {
        guard let within else { return nil }
        guard var step = outer?.step(within.step) ?? whole else { return nil }
        guard let member = within.member else {
            // As it is told, both are cut.
            if let task = whole?["agent"]?["task"], var agent = step["agent"]?.object {
                agent["task"] = task
                step.fields["agent"] = .object(agent)
            }
            if step["cut"] != nil, let whole, whole.state == step.state, whole["out"] != nil {
                (step.fields["out"], step.fields["cut"]) = (whole["out"], whole["cut"])
            }
            return step
        }
        return step["workflow"]?["members"]?.array?.first { $0["id"]?.string == member }.flatMap { ChatItem(member: $0, of: step) }
    }

    /// After anything of its conversation, of its step or of itself was told.
    func stands() {
        guard let outer, let within else { return }
        func set<T: Equatable>(_ path: ReferenceWritableKeyPath<ChatSession, T>, _ value: T) {
            guard self[keyPath: path] != value else { return }
            self[keyPath: path] = value
            changed.all = true
        }
        // What is found in it is found in the conversation: not here.
        var told = outer.hello
        told?.find = false
        set(\.hello, told)
        set(\.epoch, outer.epoch)
        set(\.connected, outer.connected)
        set(\.ready, outer.ready && begun)
        let step = work
        let works = step?.state == "doing"
        let asks = (outer.state?.asks ?? []).filter { id in outer.items.last { $0.id == id }?["in"]?.string == within.step }
        var state: [String: ChatValue] = [
            "phase": .string(!works ? "quiet" : asks.isEmpty ? "working" : "asking"), "asks": .array(asks.map { .string($0) }),
        ]
        if works, asks.isEmpty, begun {
            var now = step?["does"]?.object ?? [:]
            if now["text"]?.string?.isEmpty != false { now = ["text": .string("Working"), "since": step?["began"] ?? .null] }
            now["item"] = (items.last { $0.kind == "step" && $0.state == "doing" }?.id).map { .string($0) }
            state["now"] = .object(now)
        }
        set(\.state, ChatState(fields: state))
        makes(step)
    }

    /// What it was given, the turn that it is, and what it came back with: made of its step.
    private func makes(_ step: ChatItem?) {
        guard let step, let within else { return }
        let own = items.filter { !Self.isMade($0.id, within) }
        var made = [ChatItem]()
        func make(_ id: String, _ kind: String, at: Double, _ fields: [String: ChatValue]) {
            let base: [String: ChatValue] = ["id": .string(id), "kind": .string(kind), "at": .number(at)]
            if let item = ChatItem(.object(base.merging(fields) { a, _ in a })) { made.append(item) }
        }
        let task = Self.trimmed(step["agent"]?["task"]?.string)
        if !task.isEmpty, !own.contains(where: { $0.kind == "user" && Self.trimmed($0.text) == task }) {
            make(
                Self.given(within), "user", at: step.at - 1e-7,
                ["text": .string(task), "by": .string(hello.map(\.name).flatMap { $0.isEmpty ? nil : $0 } ?? "Agent")])
        }
        let isOver = !["doing", "waits"].contains(step.state)
        var turn: [String: ChatValue] = ["began": step["began"] ?? .number(0)]
        if isOver {
            turn["end"] = .string(["failed", "stopped"].contains(step.state) ? step.state ?? "" : "done")
            turn["ms"] = step["ms"]
        }
        make(within.step, "turn", at: step.at, turn)
        let end = max(own.last?.at ?? step.at, step.at)
        if isOver, step.state != "stopped" {
            // Its report is what it said last, where all that is here.
            let said = Self.trimmed(own.last { $0.kind == "text" }?.text)
            let report = Self.trimmed(step["out"]?.string ?? (said.isEmpty ? step["came"]?.string : nil))
            let why = Self.trimmed(step["why"]?.string)
            if step.state == "failed" {
                let words = why.isEmpty ? report : why
                if !words.isEmpty {
                    make(
                        Self.end(within), "note", at: end + 1e-7,
                        ["turn": .string(within.step), "tone": .string("bad"), "text": .string(words)])
                }
            } else if !report.isEmpty, !said.hasSuffix(report), begun, trouble == nil || own.isEmpty {
                make(Self.end(within), "text", at: end + 1e-7, ["turn": .string(within.step), "text": .string(report)])
            }
        }
        guard items.filter({ Self.isMade($0.id, within) }) != made else { return }
        items.removeAll { Self.isMade($0.id, within) }
        for item in made { insert(item) }
        changed.all = true
    }

    private static func given(_ within: ChatWithin) -> String { within.step + "-given" }
    private static func end(_ within: ChatWithin) -> String { within.step + "-end" }
    private static func isMade(_ id: String, _ within: ChatWithin) -> Bool {
        [within.step, given(within), end(within)].contains(id)
    }
    private static func trimmed(_ words: String?) -> String { (words ?? "").trimmingCharacters(in: .whitespacesAndNewlines) }
}
