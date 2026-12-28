import Foundation

/// A line of the list of a conversation's sub-agents (0.52): one of them, a phase of a workflow, or how many more
/// that has.
public struct ChatAgentRow: Identifiable, Equatable, Sendable {
    public enum What: Equatable, Sendable {
        /// Its step, or one of a workflow's as if it were a step.
        case agent(ChatItem)
        case phase(Phase)
        case more(Int)
    }

    /// Where a workflow stands: how many of the sub-agents that have this part of it are through.
    public struct Phase: Equatable, Sendable {
        /// None for those that are in no phase, where others are.
        public let title: String?
        public let done, of, failed: Int
        /// As a step says it, or "waits".
        public let state: String
        public let isOpen: Bool
    }

    /// Of an agent what a press reads.
    public let id: String
    public let what: What
    /// So many steps in: under who began it.
    public let depth: Int
    /// What it said and did, where that can be read.
    public let opens: ChatWithin?
    /// Which it is of several with one name beside each other, the first that was begun first.
    public let number: Int?
}

public enum ChatAgents {
    /// So many of a phase stand under it before a press brings the others.
    public static let few = 5

    /// These with those that each of them began, and a workflow's in its phases. `all`: every sub-agent that is
    /// known; `turned`: the lines that somebody pressed, which are not as they would be by themselves.
    public static func rows(_ roots: [ChatItem], among all: [ChatItem], turned: Set<String> = []) -> [ChatAgentRow] {
        let inner = Dictionary(grouping: all.filter { $0["in"]?.string != nil }) { $0["in"]?.string ?? "" }
        var rows = [ChatAgentRow](), seen = Set<String>()
        func add(_ steps: [ChatItem], _ depth: Int) {
            let numbers = numbers(steps)
            for step in steps where seen.insert(step.id).inserted {
                rows.append(
                    .init(
                        id: step.id, what: .agent(step), depth: depth,
                        opens: step["agent"]?["opens"]?.bool == true ? .init(step.id) : nil, number: numbers[step.id]))
                phases(step, depth + 1)
                add((inner[step.id] ?? []).sorted { $0.at < $1.at }, depth + 1)
            }
        }
        func phases(_ step: ChatItem, _ depth: Int) {
            guard step["workflow"] != nil else { return }
            let members = Self.all(of: step), titles = Self.titles(step)
            guard !titles.isEmpty else { return add(members, of: step, under: step.id + "/", depth) }
            var parts = titles.indices.map { at in (titles[at], members.filter { $0["phase"]?.int == at }) as (String?, [ChatItem]) }
            let others = members.filter { one in one["phase"]?.int.map(titles.indices.contains) != true }
            if !others.isEmpty { parts.append((nil, others)) }
            for (at, part) in parts.enumerated() {
                let id = step.id + "/" + String(at)
                let state = state(of: part.1)
                // What goes on, or went wrong, is looked at first: a press has the last word.
                let isOpen = ["doing", "failed"].contains(state) != turned.contains(id) && !part.1.isEmpty
                rows.append(
                    .init(
                        id: id,
                        what: .phase(
                            .init(
                                title: part.0, done: part.1.count { ["done", "kept"].contains($0.state) }, of: part.1.count,
                                failed: part.1.count { $0.state == "failed" }, state: state, isOpen: isOpen)),
                        depth: depth, opens: nil, number: nil))
                if isOpen { add(part.1, of: step, under: id + "/", depth + 1) }
            }
        }
        /// Those of a workflow, or of one phase: the first few of many.
        func add(_ members: [ChatItem], of step: ChatItem, under id: String, _ depth: Int) {
            let numbers = numbers(members)
            // What went wrong is looked for first, then what goes on; what is done has least to say.
            let sorted = ["failed", "doing", "waits", "stopped", "kept", "done"].flatMap { state in members.filter { $0.state == state } }
            let few = turned.contains(id + "more") || sorted.count <= Self.few + 1 ? sorted : Array(sorted.prefix(Self.few))
            for one in few { rows.append(row(one, of: step, depth, numbers[one.id])) }
            if few.count < sorted.count {
                rows.append(.init(id: id + "more", what: .more(sorted.count - few.count), depth: depth, opens: nil, number: nil))
            }
        }
        add(roots, 0)
        return rows
    }

    /// All that a workflow runs, in the order of its phases.
    public static func members(_ step: ChatItem) -> [ChatAgentRow] {
        let members = Self.all(of: step), phases = Self.titles(step).indices
        let numbers = numbers(members)
        let sorted = phases.flatMap { at in members.filter { $0["phase"]?.int == at } }
        return (sorted + members.filter { $0["phase"]?.int.map(phases.contains) != true }).map { row($0, of: step, 0, numbers[$0.id]) }
    }

    private static func all(of step: ChatItem) -> [ChatItem] {
        (step["workflow"]?["members"]?.array ?? []).compactMap { ChatItem(member: $0, of: step) }
    }

    private static func titles(_ step: ChatItem) -> [String] {
        (step["workflow"]?["phases"]?.array ?? []).map { $0["title"]?.string ?? "" }
    }

    private static func row(_ one: ChatItem, of step: ChatItem, _ depth: Int, _ number: Int?) -> ChatAgentRow {
        .init(
            id: one.id, what: .agent(one), depth: depth,
            opens: one["agent"]?["opens"]?.bool == true ? .init(step.id, member: one["member"]?.string) : nil, number: number)
    }

    /// How a phase stands by those that are in it.
    static func state(of members: [ChatItem]) -> String {
        let states = Set(members.map { $0.state ?? "" })
        if states.isSubset(of: ["waits"]) { return "waits" }
        if states.contains("doing") { return "doing" }
        if states.contains("failed") { return "failed" }
        if states.isSubset(of: ["done", "kept"]) { return "done" }
        // Some are through and others wait: it goes on.
        return states.contains("waits") ? "doing" : "stopped"
    }

    /// Those with one name beside each other are told apart by the order they were begun in.
    private static func numbers(_ steps: [ChatItem]) -> [String: Int] {
        var numbers = [String: Int]()
        for (name, same) in Dictionary(grouping: steps, by: name) where same.count > 1 && !name.isEmpty {
            for (at, one) in same.sorted(by: { ($0.at, $0.id) < ($1.at, $1.id) }).enumerated() { numbers[one.id] = at + 1 }
        }
        return numbers
    }

    /// The words it goes by: what it was given, on one line.
    public static func name(_ step: ChatItem) -> String {
        let words = step["about"]?.string ?? step["what"]?.string ?? ""
        return words.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }.first { !$0.isEmpty } ?? ""
    }

    /// So many of these work now; of a workflow so many as work in it.
    public static func working(_ steps: [ChatItem]) -> Int {
        steps.reduce(0) { sum, step in
            guard step.state == "doing" else { return sum }
            let members = step["workflow"]?["members"]?.array ?? []
            return sum + max(1, members.count { $0["state"]?.string == "doing" })
        }
    }

    /// Those that nobody of them began: at work first, then those that ended, in each the newest first. One whose
    /// own is not known stands among them.
    public static func roots(_ all: [ChatItem]) -> (working: [ChatItem], ended: [ChatItem]) {
        let ids = Set(all.map(\.id))
        let roots = all.filter { $0["in"]?.string.map(ids.contains) != true }.sorted { $0.at > $1.at }
        return (roots.filter { $0.state == "doing" }, roots.filter { $0.state != "doing" })
    }
}

extension ChatItem {
    /// One of those that a workflow runs, as the step of a sub-agent: what the workflow tells of it, in the words of a
    /// step.
    public init?(member one: ChatValue, of step: ChatItem) {
        guard let member = one["id"]?.string, !member.isEmpty else { return nil }
        var fields: [String: ChatValue] = [
            "id": .string(step.id + "/m/" + member), "member": .string(member), "kind": .string("step"), "verb": .string("agent"),
            "title": .string("Asking a sub-agent"), "at": .number(step.at), "what": one["label"] ?? .string(""),
        ]
        for name in ["began", "ms", "came", "phase", "tries"] { fields[name] = one[name] }
        // What waits for its turn, or was kept from an earlier run, has a word of its own.
        let state = one["state"]?.string ?? ""
        fields["state"] = .string(["doing", "failed", "stopped", "waits", "kept"].contains(state) ? state : "done")
        fields["agent"] = .object((one.object ?? [:]).filter { ["model", "effort", "tokens", "uses", "task", "type", "opens"].contains($0.key) })
        self.init(.object(fields))
    }
}
